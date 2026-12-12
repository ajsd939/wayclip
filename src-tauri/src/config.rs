use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub onboarding_completed: bool,
    pub clip_directory: String,
    pub replay_duration_secs: u32,
    pub fps: u32,
    pub quality: String,
    pub codec: String,
    pub container: String,
    pub capture_source: String,
    pub audio_mode: String,
    pub hotkey_toggle_record: String,
    pub hotkey_save_replay: String,
    pub hotkey_toggle_replay: String,
    pub auto_arm_replay: bool,
    pub minimize_to_tray: bool,
    pub show_notifications: bool,
    pub start_on_boot: bool,
    pub replay_storage: String,
    pub filename_prefix: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        let base_video = dirs::video_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join("Videos")))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let default_clips = base_video.join("WayClip");

        Self {
            onboarding_completed: false,
            clip_directory: default_clips.to_string_lossy().to_string(),
            replay_duration_secs: 30,
            fps: 60,
            quality: "very_high".to_string(),
            codec: "h264".to_string(),
            container: "mp4".to_string(),
            capture_source: "portal".to_string(),
            audio_mode: "both".to_string(),
            hotkey_toggle_record: "Super+Shift+R".to_string(),
            hotkey_save_replay: "Super+Shift+S".to_string(),
            hotkey_toggle_replay: "Super+Shift+B".to_string(),
            auto_arm_replay: true,
            minimize_to_tray: true,
            show_notifications: true,
            start_on_boot: true,
            replay_storage: "ram".to_string(),
            filename_prefix: "WayClip".to_string(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("wayclip")
}

pub fn config_file_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn portal_token_path() -> PathBuf {
    config_dir().join("portal_token")
}

pub fn ipc_socket_path() -> PathBuf {
    dirs::runtime_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("wayclip.sock")
}

pub fn load_config() -> AppConfig {
    let path = config_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let dir = config_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create config dir: {e}"))?;
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;
    fs::write(config_file_path(), json).map_err(|e| format!("Failed to write config: {e}"))?;
    let _ = sync_autostart(cfg.start_on_boot);
    Ok(())
}

pub fn sync_autostart(enabled: bool) -> Result<(), String> {
    let autostart_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("autostart");
    let desktop_path = autostart_dir.join("wayclip.desktop");

    if !enabled {
        if desktop_path.exists() {
            fs::remove_file(&desktop_path)
                .map_err(|e| format!("Failed to remove autostart entry: {e}"))?;
        }
        return Ok(());
    }

    fs::create_dir_all(&autostart_dir)
        .map_err(|e| format!("Failed to create autostart dir: {e}"))?;

    let exe_path = std::env::var("APPIMAGE")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| "wayclip".to_string());

    let desktop_entry = format!(
        "[Desktop Entry]\nType=Application\nName=WayClip\nComment=Wayland Gaming Clipper\nExec=\"{exe_path}\" --background\nTerminal=false\nCategories=AudioVideo;Video;Utility;\nX-GNOME-Autostart-enabled=true\n"
    );

    fs::write(&desktop_path, desktop_entry)
        .map_err(|e| format!("Failed to write autostart entry: {e}"))?;
    Ok(())
}

pub fn log_event(category: &str, message: &str) {
    let dir = config_dir();
    let _ = fs::create_dir_all(&dir);
    let log_path = dir.join("wayclip.log");
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("[{ts}] [{category}] {message}\n");
    eprint!("{line}");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = file.write_all(line.as_bytes());
    }
}
