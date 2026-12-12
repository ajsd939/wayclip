pub mod capture;
pub mod clips;
pub mod config;
pub mod hotkeys;

use capture::{CaptureManager, CaptureState, CaptureTarget, SystemHealth};
use clips::ClipInfo;
use config::{load_config, log_event, save_config, AppConfig};
use hotkeys::{register_portal_shortcuts, spawn_ipc_listener, HotkeyStatus};
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};

pub struct AppState {
    pub capture: CaptureManager,
    pub hotkey_status: Mutex<HotkeyStatus>,
}

#[tauri::command]
fn get_config() -> AppConfig {
    load_config()
}

#[tauri::command]
async fn update_config(
    app: AppHandle,
    state: State<'_, AppState>,
    new_config: AppConfig,
) -> Result<AppConfig, String> {
    save_config(&new_config)?;
    let status =
        register_portal_shortcuts(app.clone(), state.capture.clone(), new_config.clone()).await;
    *state.hotkey_status.lock().unwrap() = status;

    // Restart replay buffer if active (or auto-arm enabled) so new audio/duration/source take effect
    let cap_state = state.capture.state();
    if cap_state.replay_active {
        let _ = state.capture.stop_replay(&app);
        let _ = state.capture.start_replay(&app, &new_config);
    } else if new_config.onboarding_completed && new_config.auto_arm_replay {
        let _ = state.capture.start_replay(&app, &new_config);
    }

    Ok(new_config)
}

#[tauri::command]
async fn get_system_health() -> SystemHealth {
    capture::check_system_health().await
}

#[tauri::command]
fn get_capture_targets() -> Vec<CaptureTarget> {
    capture::list_capture_targets()
}

#[tauri::command]
fn get_capture_state(state: State<'_, AppState>) -> CaptureState {
    state.capture.state()
}

#[tauri::command]
fn start_replay(app: AppHandle, state: State<'_, AppState>) -> Result<CaptureState, String> {
    let cfg = load_config();
    state.capture.start_replay(&app, &cfg)
}

#[tauri::command]
fn stop_replay(app: AppHandle, state: State<'_, AppState>) -> Result<CaptureState, String> {
    state.capture.stop_replay(&app)
}

#[tauri::command]
fn save_replay(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let cfg = load_config();
    state.capture.save_replay(&app, &cfg)
}

#[tauri::command]
fn start_recording(app: AppHandle, state: State<'_, AppState>) -> Result<CaptureState, String> {
    let cfg = load_config();
    state.capture.start_recording(&app, &cfg)
}

#[tauri::command]
fn stop_recording(app: AppHandle, state: State<'_, AppState>) -> Result<CaptureState, String> {
    state.capture.stop_recording(&app)
}

#[tauri::command]
fn list_clips() -> Result<Vec<ClipInfo>, String> {
    let cfg = load_config();
    clips::list_clips(&cfg.clip_directory)
}

#[tauri::command]
fn delete_clip(path: String) -> Result<(), String> {
    clips::delete_clip(&path)
}

#[tauri::command]
fn rename_clip(path: String, new_name: String) -> Result<String, String> {
    clips::rename_clip(&path, &new_name)
}

#[tauri::command]
fn open_clips_folder() -> Result<(), String> {
    let cfg = load_config();
    clips::open_folder(&cfg.clip_directory)
}

#[tauri::command]
fn open_clip(path: String) -> Result<(), String> {
    clips::open_clip(&path)
}

#[tauri::command]
async fn register_shortcuts(app: AppHandle, state: State<'_, AppState>) -> Result<HotkeyStatus, String> {
    let cfg = load_config();
    let status = register_portal_shortcuts(app, state.capture.clone(), cfg).await;
    *state.hotkey_status.lock().unwrap() = status.clone();
    Ok(status)
}

#[tauri::command]
fn get_hotkey_status(state: State<'_, AppState>) -> HotkeyStatus {
    state.hotkey_status.lock().unwrap().clone()
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn run() {
    let capture = CaptureManager::default();
    let initial_hotkey_status = HotkeyStatus {
        portal_connected: false,
        ipc_socket: config::ipc_socket_path().to_string_lossy().to_string(),
        message: "Initializing global shortcuts...".to_string(),
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(AppState {
            capture: capture.clone(),
            hotkey_status: Mutex::new(initial_hotkey_status),
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let cap = app.state::<AppState>().capture.clone();
            let start_hidden = std::env::args().any(|a| a == "--background");
            let initial_cfg = load_config();
            let _ = config::sync_autostart(initial_cfg.start_on_boot);
            if start_hidden && initial_cfg.onboarding_completed {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }

            // Build system tray menu
            let save_item = MenuItem::with_id(app, "save_replay", "Save Replay Clip", true, None::<&str>)?;
            let rec_item = MenuItem::with_id(app, "toggle_record", "Start / Stop Recording", true, None::<&str>)?;
            let open_item = MenuItem::with_id(app, "open", "Open WayClip", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit WayClip", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&save_item, &rec_item, &open_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("WayClip — Wayland Gaming Clipper")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "save_replay" => {
                        let st = app.state::<AppState>();
                        hotkeys::handle_trigger_action(app, &st.capture, "save_replay");
                    }
                    "toggle_record" => {
                        let st = app.state::<AppState>();
                        hotkeys::handle_trigger_action(app, &st.capture, "toggle_record");
                    }
                    "open" => show_main_window(app),
                    "quit" => {
                        let st = app.state::<AppState>();
                        st.capture.shutdown_all();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app)?;

            // Start IPC socket listener and evdev global listener (if readable)
            spawn_ipc_listener(handle.clone(), cap.clone());
            hotkeys::spawn_evdev_listener(handle.clone(), cap.clone());

            // Register portal global shortcuts and optionally auto-arm replay buffer
            tauri::async_runtime::spawn(async move {
                let cfg = load_config();
                let status = register_portal_shortcuts(handle.clone(), cap.clone(), cfg.clone()).await;
                log_event(
                    "hotkeys",
                    &format!("connected={} message={}", status.portal_connected, status.message),
                );
                if let Some(st) = handle.try_state::<AppState>() {
                    *st.hotkey_status.lock().unwrap() = status.clone();
                }
                let _ = handle.emit("hotkey-status", status);
                if cfg.onboarding_completed && cfg.auto_arm_replay {
                    let _ = cap.start_replay(&handle, &cfg);
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let cfg = load_config();
                if cfg.onboarding_completed && cfg.minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            update_config,
            get_system_health,
            get_capture_targets,
            get_capture_state,
            start_replay,
            stop_replay,
            save_replay,
            start_recording,
            stop_recording,
            list_clips,
            delete_clip,
            rename_clip,
            open_clips_folder,
            open_clip,
            register_shortcuts,
            get_hotkey_status
        ])
        .build(tauri::generate_context!())
        .expect("error while building WayClip");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            if let Some(st) = app_handle.try_state::<AppState>() {
                st.capture.shutdown_all();
            }
        }
    });
}
