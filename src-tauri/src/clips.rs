use crate::config::config_dir;
use serde::Serialize;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize)]
pub struct ClipInfo {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_ts: u64,
    pub extension: String,
    pub thumbnail_data_url: Option<String>,
}

fn encode_base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn run_ffmpeg_thumb(clip_path: &Path, thumb_path: &Path, seek: &str) -> bool {
    Command::new("ffmpeg")
        .args([
            "-y",
            "-ss",
            seek,
            "-i",
            &clip_path.to_string_lossy(),
            "-vframes",
            "1",
            "-vf",
            "scale=480:-1",
            "-q:v",
            "5",
            &thumb_path.to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn ensure_thumbnail_data_url(clip_path: &Path, modified_ts: u64) -> Option<String> {
    let thumbs_dir = config_dir().join("thumbs");
    let _ = fs::create_dir_all(&thumbs_dir);

    let mut hasher = DefaultHasher::new();
    clip_path.to_string_lossy().hash(&mut hasher);
    modified_ts.hash(&mut hasher);
    let thumb_path = thumbs_dir.join(format!("{:x}.jpg", hasher.finish()));

    if !thumb_path.exists() {
        let ok = run_ffmpeg_thumb(clip_path, &thumb_path, "00:00:01")
            || run_ffmpeg_thumb(clip_path, &thumb_path, "00:00:00");
        if !ok {
            return None;
        }
    }

    let bytes = fs::read(&thumb_path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(format!("data:image/jpeg;base64,{}", encode_base64(&bytes)))
}

pub fn list_clips(dir_path: &str) -> Result<Vec<ClipInfo>, String> {
    let dir = Path::new(dir_path);
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let entries = fs::read_dir(dir).map_err(|e| format!("Failed to read clips directory: {e}"))?;
    let mut clips = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default();

        if !matches!(ext.as_str(), "mp4" | "mkv" | "webm") {
            continue;
        }

        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };

        let modified_ts = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("clip")
            .to_string();

        let thumbnail_data_url = ensure_thumbnail_data_url(&path, modified_ts);

        clips.push(ClipInfo {
            name,
            path: path.to_string_lossy().to_string(),
            size_bytes: meta.len(),
            modified_ts,
            extension: ext,
            thumbnail_data_url,
        });
    }

    clips.sort_by(|a, b| b.modified_ts.cmp(&a.modified_ts));
    Ok(clips)
}

pub fn delete_clip(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err("Clip file does not exist".to_string());
    }
    fs::remove_file(p).map_err(|e| format!("Failed to delete clip: {e}"))
}

pub fn rename_clip(path: &str, new_name: &str) -> Result<String, String> {
    let old_path = Path::new(path);
    if !old_path.exists() {
        return Err("Clip file does not exist".to_string());
    }
    let clean_name = new_name.trim();
    if clean_name.is_empty() || clean_name.contains('/') || clean_name.contains('\\') {
        return Err("Invalid clip filename".to_string());
    }

    let parent = old_path
        .parent()
        .ok_or_else(|| "Invalid file path".to_string())?;
    let ext = old_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4");

    let final_name = if clean_name.ends_with(&format!(".{ext}")) {
        clean_name.to_string()
    } else {
        format!("{clean_name}.{ext}")
    };

    let new_path: PathBuf = parent.join(final_name);
    if new_path.exists() {
        return Err("A clip with that name already exists".to_string());
    }

    fs::rename(old_path, &new_path).map_err(|e| format!("Failed to rename clip: {e}"))?;
    Ok(new_path.to_string_lossy().to_string())
}

pub fn open_folder(dir_path: &str) -> Result<(), String> {
    let p = Path::new(dir_path);
    if !p.exists() {
        fs::create_dir_all(p).map_err(|e| format!("Failed to create clips folder: {e}"))?;
    }
    Command::new("xdg-open")
        .arg(dir_path)
        .spawn()
        .map_err(|e| format!("Failed to open folder: {e}"))?;
    Ok(())
}

pub fn open_clip(path: &str) -> Result<(), String> {
    if !Path::new(path).exists() {
        return Err("Clip file does not exist".to_string());
    }
    Command::new("xdg-open")
        .arg(path)
        .spawn()
        .map_err(|e| format!("Failed to open clip in player: {e}"))?;
    Ok(())
}
