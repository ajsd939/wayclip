use crate::config::{config_dir, log_event, portal_token_path, AppConfig};
use chrono::Local;
use nix::sys::signal::{kill, Signal};
use nix::unistd::Pid;
use serde::Serialize;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
pub struct SystemHealth {
    pub wayland_display: Option<String>,
    pub desktop_env: Option<String>,
    pub has_gpu_screen_recorder: bool,
    pub has_ffmpeg: bool,
    pub has_global_shortcuts_portal: bool,
    pub gpu_screen_recorder_version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CaptureTarget {
    pub id: String,
    pub label: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CaptureState {
    pub replay_active: bool,
    pub recording_active: bool,
    pub recording_started_at: Option<u64>,
    pub current_record_file: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Default)]
pub struct CaptureInner {
    pub replay_pid: Option<u32>,
    pub record_pid: Option<u32>,
    pub recording_started_at: Option<u64>,
    pub current_record_file: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Clone, Default)]
pub struct CaptureManager {
    pub inner: Arc<Mutex<CaptureInner>>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn command_exists(bin: &str) -> bool {
    Command::new("which")
        .arg(bin)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub async fn check_system_health() -> SystemHealth {
    let wayland_display = std::env::var("WAYLAND_DISPLAY").ok().filter(|s| !s.is_empty());
    let desktop_env = std::env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .filter(|s| !s.is_empty());

    let has_gsr = command_exists("gpu-screen-recorder");
    let has_ffmpeg = command_exists("ffmpeg");

    let gsr_version = if has_gsr {
        Command::new("gpu-screen-recorder")
            .arg("--version")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    } else {
        None
    };

    let has_global_shortcuts_portal = crate::hotkeys::is_global_shortcuts_available().await;

    SystemHealth {
        wayland_display,
        desktop_env,
        has_gpu_screen_recorder: has_gsr,
        has_ffmpeg,
        has_global_shortcuts_portal,
        gpu_screen_recorder_version: gsr_version,
    }
}

pub fn list_capture_targets() -> Vec<CaptureTarget> {
    let mut targets = vec![
        CaptureTarget {
            id: "portal".to_string(),
            label: "Wayland Window / Screen (Portal — remembers choice)".to_string(),
            kind: "portal".to_string(),
        },
        CaptureTarget {
            id: "screen".to_string(),
            label: "Primary Monitor (Direct)".to_string(),
            kind: "screen".to_string(),
        },
    ];

    if let Ok(out) = Command::new("gpu-screen-recorder")
        .arg("--list-monitors")
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let parts: Vec<&str> = trimmed.split('|').collect();
                let id = parts[0].trim().to_string();
                let label = if parts.len() > 1 {
                    format!("Monitor: {} ({})", id, parts[1].trim())
                } else {
                    format!("Monitor: {id}")
                };
                targets.push(CaptureTarget {
                    id,
                    label,
                    kind: "monitor".to_string(),
                });
            }
        }
    }

    targets
}

fn build_common_args(cfg: &AppConfig) -> Vec<String> {
    let mut args = vec![
        "-w".to_string(),
        cfg.capture_source.clone(),
        "-c".to_string(),
        cfg.container.clone(),
        "-f".to_string(),
        cfg.fps.to_string(),
        "-q".to_string(),
        cfg.quality.clone(),
        "-k".to_string(),
        cfg.codec.clone(),
        "-fallback-cpu-encoding".to_string(),
        "yes".to_string(),
    ];

    if cfg.capture_source == "portal" {
        let _ = fs::create_dir_all(config_dir());
        args.push("-restore-portal-session".to_string());
        args.push("yes".to_string());
        args.push("-portal-session-token-filepath".to_string());
        args.push(portal_token_path().to_string_lossy().to_string());
    }

    match cfg.audio_mode.as_str() {
        "both" => {
            args.push("-a".to_string());
            args.push("default_output|default_input".to_string());
        }
        "desktop" => {
            args.push("-a".to_string());
            args.push("default_output".to_string());
        }
        "mic" => {
            args.push("-a".to_string());
            args.push("default_input".to_string());
        }
        _ => {}
    }

    args
}

impl CaptureManager {
    pub fn state(&self) -> CaptureState {
        let inner = self.inner.lock().unwrap();
        CaptureState {
            replay_active: inner.replay_pid.is_some(),
            recording_active: inner.record_pid.is_some(),
            recording_started_at: inner.recording_started_at,
            current_record_file: inner.current_record_file.clone(),
            last_error: inner.last_error.clone(),
        }
    }

    pub fn emit_state(&self, app: &AppHandle) {
        let _ = app.emit("capture-state", self.state());
    }

    pub fn start_replay(&self, app: &AppHandle, cfg: &AppConfig) -> Result<CaptureState, String> {
        {
            let inner = self.inner.lock().unwrap();
            if inner.replay_pid.is_some() {
                return Ok(CaptureState {
                    replay_active: true,
                    recording_active: inner.record_pid.is_some(),
                    recording_started_at: inner.recording_started_at,
                    current_record_file: inner.current_record_file.clone(),
                    last_error: inner.last_error.clone(),
                });
            }
        }

        fs::create_dir_all(&cfg.clip_directory)
            .map_err(|e| format!("Failed to create clip directory: {e}"))?;

        let mut args = build_common_args(cfg);
        args.push("-r".to_string());
        args.push(cfg.replay_duration_secs.to_string());
        args.push("-replay-storage".to_string());
        args.push(cfg.replay_storage.clone());
        args.push("-o".to_string());
        args.push(cfg.clip_directory.clone());

        log_event(
            "capture",
            &format!(
                "Starting replay buffer ({}s in {}): gpu-screen-recorder {}",
                cfg.replay_duration_secs,
                cfg.replay_storage,
                args.join(" ")
            ),
        );

        let child = Command::new("gpu-screen-recorder")
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to start gpu-screen-recorder: {e}"))?;

        let pid = child.id();
        {
            let mut inner = self.inner.lock().unwrap();
            inner.replay_pid = Some(pid);
            inner.last_error = None;
        }

        let mgr = self.clone();
        let app_c = app.clone();
        std::thread::spawn(move || {
            let out = child.wait_with_output();
            let mut err_msg: Option<String> = None;
            if let Ok(output) = out {
                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    let msg = if stderr.is_empty() {
                        format!("Replay buffer exited with status {}", output.status)
                    } else {
                        stderr
                    };
                    log_event("capture", &format!("Replay buffer error: {msg}"));
                    err_msg = Some(msg);
                }
            }

            {
                let mut inner = mgr.inner.lock().unwrap();
                if inner.replay_pid == Some(pid) {
                    inner.replay_pid = None;
                }
                if let Some(ref e) = err_msg {
                    inner.last_error = Some(e.clone());
                }
            }
            if let Some(e) = err_msg {
                let _ = app_c.emit("capture-error", e);
            }
            mgr.emit_state(&app_c);
        });

        self.emit_state(app);
        Ok(self.state())
    }

    pub fn stop_replay(&self, app: &AppHandle) -> Result<CaptureState, String> {
        let pid_opt = {
            let mut inner = self.inner.lock().unwrap();
            inner.replay_pid.take()
        };

        if let Some(pid) = pid_opt {
            log_event("capture", &format!("Stopping replay buffer (pid {pid})"));
            let _ = kill(Pid::from_raw(pid as i32), Signal::SIGINT);
        }

        self.emit_state(app);
        Ok(self.state())
    }

    pub fn save_replay(&self, app: &AppHandle, cfg: &AppConfig) -> Result<(), String> {
        let pid_opt = {
            let inner = self.inner.lock().unwrap();
            inner.replay_pid
        };

        let pid = pid_opt.ok_or_else(|| {
            "Replay buffer is not armed. Arm the replay buffer first.".to_string()
        })?;

        log_event(
            "capture",
            &format!(
                "Saving {}s replay buffer (pid {pid}) to {}",
                cfg.replay_duration_secs, cfg.clip_directory
            ),
        );
        kill(Pid::from_raw(pid as i32), Signal::SIGUSR1)
            .map_err(|e| format!("Failed to signal replay save: {e}"))?;

        let _ = app.emit(
            "clip-saved",
            serde_json::json!({
                "kind": "replay",
                "duration_secs": cfg.replay_duration_secs,
                "directory": cfg.clip_directory,
            }),
        );

        Ok(())
    }

    pub fn start_recording(&self, app: &AppHandle, cfg: &AppConfig) -> Result<CaptureState, String> {
        {
            let inner = self.inner.lock().unwrap();
            if inner.record_pid.is_some() {
                return Err("Recording is already in progress".to_string());
            }
        }

        fs::create_dir_all(&cfg.clip_directory)
            .map_err(|e| format!("Failed to create clip directory: {e}"))?;

        let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
        let filename = format!("{}_{}.{}", cfg.filename_prefix, timestamp, cfg.container);
        let output_path = Path::new(&cfg.clip_directory)
            .join(&filename)
            .to_string_lossy()
            .to_string();

        let mut args = build_common_args(cfg);
        args.push("-o".to_string());
        args.push(output_path.clone());

        log_event(
            "capture",
            &format!(
                "Starting manual recording to {output_path}: gpu-screen-recorder {}",
                args.join(" ")
            ),
        );

        let child = Command::new("gpu-screen-recorder")
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to start recording: {e}"))?;

        let pid = child.id();
        {
            let mut inner = self.inner.lock().unwrap();
            inner.record_pid = Some(pid);
            inner.recording_started_at = Some(now_secs());
            inner.current_record_file = Some(output_path);
            inner.last_error = None;
        }

        let mgr = self.clone();
        let app_c = app.clone();
        std::thread::spawn(move || {
            let out = child.wait_with_output();
            let mut err_msg: Option<String> = None;
            if let Ok(output) = out {
                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    let msg = if stderr.is_empty() {
                        format!("Recording exited with status {}", output.status)
                    } else {
                        stderr
                    };
                    log_event("capture", &format!("Recording error: {msg}"));
                    err_msg = Some(msg);
                }
            }

            {
                let mut inner = mgr.inner.lock().unwrap();
                if inner.record_pid == Some(pid) {
                    inner.record_pid = None;
                    inner.recording_started_at = None;
                    inner.current_record_file = None;
                }
                if let Some(ref e) = err_msg {
                    inner.last_error = Some(e.clone());
                }
            }
            if let Some(e) = err_msg {
                let _ = app_c.emit("capture-error", e);
            }
            mgr.emit_state(&app_c);
        });

        self.emit_state(app);
        Ok(self.state())
    }

    pub fn stop_recording(&self, app: &AppHandle) -> Result<CaptureState, String> {
        let (pid_opt, output_file) = {
            let mut inner = self.inner.lock().unwrap();
            let file = inner.current_record_file.take();
            inner.recording_started_at = None;
            (inner.record_pid.take(), file)
        };

        if let Some(pid) = pid_opt {
            log_event("capture", &format!("Stopping manual recording (pid {pid})"));
            let _ = kill(Pid::from_raw(pid as i32), Signal::SIGINT);
        }

        if let Some(path) = output_file {
            let _ = app.emit(
                "clip-saved",
                serde_json::json!({
                    "kind": "recording",
                    "path": path,
                }),
            );
        }

        self.emit_state(app);
        Ok(self.state())
    }

    pub fn shutdown_all(&self) {
        let (replay_opt, record_opt) = {
            let mut inner = self.inner.lock().unwrap();
            (inner.replay_pid.take(), inner.record_pid.take())
        };
        if let Some(pid) = replay_opt {
            let _ = kill(Pid::from_raw(pid as i32), Signal::SIGINT);
        }
        if let Some(pid) = record_opt {
            let _ = kill(Pid::from_raw(pid as i32), Signal::SIGINT);
        }
    }
}
