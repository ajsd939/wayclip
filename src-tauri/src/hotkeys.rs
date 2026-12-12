use crate::capture::CaptureManager;
use crate::config::{ipc_socket_path, load_config, log_event, AppConfig};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::UnixListener;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream, Proxy};

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize)]
pub struct HotkeyStatus {
    pub portal_connected: bool,
    pub ipc_socket: String,
    pub message: String,
}

#[derive(Default)]
struct PortalState {
    conn: Option<Connection>,
    session_path: Option<OwnedObjectPath>,
    listener_task: Option<JoinHandle<()>>,
}

static PORTAL_STATE: std::sync::OnceLock<Arc<Mutex<PortalState>>> = std::sync::OnceLock::new();

fn portal_state() -> &'static Arc<Mutex<PortalState>> {
    PORTAL_STATE.get_or_init(|| Arc::new(Mutex::new(PortalState::default())))
}

fn next_token(prefix: &str) -> String {
    let id = TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("wayclip_{prefix}_{id}")
}

fn map_xkb_keysym(key: &str) -> String {
    match key {
        "~" => "asciitilde".to_string(),
        "`" => "grave".to_string(),
        "!" => "exclam".to_string(),
        "@" => "at".to_string(),
        "#" => "numbersign".to_string(),
        "$" => "dollar".to_string(),
        "%" => "percent".to_string(),
        "^" => "asciicircum".to_string(),
        "&" => "ampersand".to_string(),
        "*" => "asterisk".to_string(),
        "(" => "parenleft".to_string(),
        ")" => "parenright".to_string(),
        "-" => "minus".to_string(),
        "_" => "underscore".to_string(),
        "=" => "equal".to_string(),
        "+" => "plus".to_string(),
        "[" => "bracketleft".to_string(),
        "]" => "bracketright".to_string(),
        ";" => "semicolon".to_string(),
        "'" => "apostrophe".to_string(),
        "," => "comma".to_string(),
        "." => "period".to_string(),
        "/" => "slash".to_string(),
        "\\" => "backslash".to_string(),
        "Space" | " " => "space".to_string(),
        other => other.to_string(),
    }
}

/// Converts UI shortcut strings like "Super+Shift+S" or "Ctrl+~" into XDG GlobalShortcuts
/// preferred_trigger format ("LOGO+SHIFT+S", "CTRL+asciitilde").
pub fn to_xdg_trigger(shortcut: &str) -> String {
    let parts: Vec<&str> = shortcut
        .split('+')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    if parts.is_empty() {
        return String::new();
    }

    let mut out = Vec::with_capacity(parts.len());
    for (i, part) in parts.iter().enumerate() {
        let is_last = i == parts.len() - 1;
        if !is_last {
            match part.to_lowercase().as_str() {
                "super" | "meta" | "win" | "logo" => out.push("LOGO".to_string()),
                "ctrl" | "control" => out.push("CTRL".to_string()),
                "shift" => out.push("SHIFT".to_string()),
                "alt" => out.push("ALT".to_string()),
                other => out.push(other.to_uppercase()),
            }
        } else {
            out.push(map_xkb_keysym(part));
        }
    }
    out.join("+")
}

pub async fn is_global_shortcuts_available() -> bool {
    let Ok(conn) = Connection::session().await else {
        return false;
    };
    let Ok(proxy) = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.GlobalShortcuts",
    )
    .await
    else {
        return false;
    };
    proxy.get_property::<u32>("version").await.is_ok()
}

pub fn handle_trigger_action(app: &AppHandle, capture: &CaptureManager, action: &str) {
    let cfg = load_config();
    log_event("hotkeys", &format!("Dispatching trigger action: {action}"));
    match action {
        "save_replay" | "save-replay" => {
            if let Err(err) = capture.save_replay(app, &cfg) {
                let _ = app.emit("capture-error", err);
            }
        }
        "toggle_record" | "toggle-record" => {
            let state = capture.state();
            let res = if state.recording_active {
                capture.stop_recording(app).map(|_| ())
            } else {
                capture.start_recording(app, &cfg).map(|_| ())
            };
            if let Err(err) = res {
                let _ = app.emit("capture-error", err);
            }
        }
        "toggle_replay" | "toggle-replay" => {
            let state = capture.state();
            let res = if state.replay_active {
                capture.stop_replay(app).map(|_| ())
            } else {
                capture.start_replay(app, &cfg).map(|_| ())
            };
            if let Err(err) = res {
                let _ = app.emit("capture-error", err);
            }
        }
        _ => {}
    }
}

pub fn spawn_ipc_listener(app: AppHandle, capture: CaptureManager) {
    tauri::async_runtime::spawn(async move {
        let sock_path = ipc_socket_path();
        let _ = std::fs::remove_file(&sock_path);
        let Ok(listener) = UnixListener::bind(&sock_path) else {
            log_event("ipc", "Failed to bind IPC socket");
            return;
        };
        log_event("ipc", &format!("Listening on {}", sock_path.display()));

        loop {
            if let Ok((stream, _)) = listener.accept().await {
                let app_c = app.clone();
                let cap_c = capture.clone();
                tauri::async_runtime::spawn(async move {
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    if reader.read_line(&mut line).await.is_ok() {
                        let cmd = line.trim();
                        if !cmd.is_empty() {
                            handle_trigger_action(&app_c, &cap_c, cmd);
                        }
                    }
                });
            }
        }
    });
}

fn keycode_to_name(code: u16) -> Option<&'static str> {
    match code {
        1 => Some("escape"),
        2 => Some("1"),
        3 => Some("2"),
        4 => Some("3"),
        5 => Some("4"),
        6 => Some("5"),
        7 => Some("6"),
        8 => Some("7"),
        9 => Some("8"),
        10 => Some("9"),
        11 => Some("0"),
        12 => Some("-"),
        13 => Some("="),
        14 => Some("backspace"),
        15 => Some("tab"),
        16 => Some("q"),
        17 => Some("w"),
        18 => Some("e"),
        19 => Some("r"),
        20 => Some("t"),
        21 => Some("y"),
        22 => Some("u"),
        23 => Some("i"),
        24 => Some("o"),
        25 => Some("p"),
        26 => Some("["),
        27 => Some("]"),
        28 => Some("enter"),
        30 => Some("a"),
        31 => Some("s"),
        32 => Some("d"),
        33 => Some("f"),
        34 => Some("g"),
        35 => Some("h"),
        36 => Some("j"),
        37 => Some("k"),
        38 => Some("l"),
        39 => Some(";"),
        40 => Some("'"),
        41 => Some("`"),
        43 => Some("\\"),
        44 => Some("z"),
        45 => Some("x"),
        46 => Some("c"),
        47 => Some("v"),
        48 => Some("b"),
        49 => Some("n"),
        50 => Some("m"),
        51 => Some(","),
        52 => Some("."),
        53 => Some("/"),
        57 => Some("space"),
        59 => Some("f1"),
        60 => Some("f2"),
        61 => Some("f3"),
        62 => Some("f4"),
        63 => Some("f5"),
        64 => Some("f6"),
        65 => Some("f7"),
        66 => Some("f8"),
        67 => Some("f9"),
        68 => Some("f10"),
        87 => Some("f11"),
        88 => Some("f12"),
        _ => None,
    }
}

fn match_evdev_combo(pressed_keys: &HashSet<u16>, trigger_code: u16, combo: &str) -> bool {
    if combo.trim().is_empty() {
        return false;
    }
    let parts: Vec<String> = combo
        .split('+')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return false;
    }

    let key = &parts[parts.len() - 1];
    let Some(pressed_name) = keycode_to_name(trigger_code) else {
        return false;
    };

    let key_matches = if key == "~" || key == "`" {
        pressed_name == "`"
    } else {
        pressed_name == key.as_str()
    };
    if !key_matches {
        return false;
    }

    let need_ctrl = parts.iter().any(|p| p == "ctrl" || p == "control");
    let need_shift = parts.iter().any(|p| p == "shift") || key == "~";
    let need_alt = parts.iter().any(|p| p == "alt");
    let need_super = parts.iter().any(|p| p == "super" || p == "meta" || p == "win");

    let has_ctrl = pressed_keys.contains(&29) || pressed_keys.contains(&97);
    let has_shift = pressed_keys.contains(&42) || pressed_keys.contains(&54);
    let has_alt = pressed_keys.contains(&56) || pressed_keys.contains(&100);
    let has_super = pressed_keys.contains(&125) || pressed_keys.contains(&126);

    has_ctrl == need_ctrl && has_shift == need_shift && has_alt == need_alt && has_super == need_super
}

/// Starts a background evdev listener on readable `/dev/input/event*` devices (if user has permission).
/// Works globally even when minimized to tray or inside fullscreen Wayland games.
pub fn spawn_evdev_listener(app: AppHandle, capture: CaptureManager) {
    std::thread::spawn(move || {
        let Ok(entries) = std::fs::read_dir("/dev/input") else {
            return;
        };

        let mut files = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("event") {
                if let Ok(file) = File::open(entry.path()) {
                    files.push(file);
                }
            }
        }

        if files.is_empty() {
            log_event("evdev", "No readable /dev/input/event* devices (using portal/in-app hotkeys)");
            return;
        }

        log_event("evdev", &format!("Listening globally on {} input devices", files.len()));
        let shared_pressed = Arc::new(Mutex::new(HashSet::<u16>::new()));

        for mut file in files {
            let app_c = app.clone();
            let cap_c = capture.clone();
            let pressed_c = shared_pressed.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 24];
                while file.read_exact(&mut buf).is_ok() {
                    let type_ = u16::from_ne_bytes([buf[16], buf[17]]);
                    let code = u16::from_ne_bytes([buf[18], buf[19]]);
                    let value = i32::from_ne_bytes([buf[20], buf[21], buf[22], buf[23]]);

                    if type_ != 1 {
                        continue;
                    }

                    let mut set = pressed_c.lock().unwrap();
                    if value == 0 {
                        set.remove(&code);
                        continue;
                    }
                    if value == 1 {
                        set.insert(code);
                        let cfg = load_config();
                        if match_evdev_combo(&set, code, &cfg.hotkey_save_replay) {
                            drop(set);
                            handle_trigger_action(&app_c, &cap_c, "save_replay");
                        } else if match_evdev_combo(&set, code, &cfg.hotkey_toggle_record) {
                            drop(set);
                            handle_trigger_action(&app_c, &cap_c, "toggle_record");
                        } else if match_evdev_combo(&set, code, &cfg.hotkey_toggle_replay) {
                            drop(set);
                            handle_trigger_action(&app_c, &cap_c, "toggle_replay");
                        }
                    }
                }
            });
        }
    });
}

async fn wait_for_portal_response(
    stream: &mut MessageStream,
    expected_path: &OwnedObjectPath,
    timeout_secs: u64,
) -> Result<(u32, HashMap<String, OwnedValue>), String> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err("Timed out waiting for portal response".to_string());
        }
        let remaining = deadline - now;
        match tokio::time::timeout(remaining, futures_next(stream)).await {
            Ok(Some(Ok(msg))) => {
                if msg.header().path().map(|p| p.as_str()) == Some(expected_path.as_str()) {
                    return msg
                        .body()
                        .deserialize::<(u32, HashMap<String, OwnedValue>)>()
                        .map_err(|e| format!("Invalid portal response payload: {e}"));
                }
            }
            Ok(Some(Err(e))) => return Err(format!("D-Bus stream error: {e}")),
            Ok(None) => return Err("D-Bus stream closed".to_string()),
            Err(_) => return Err("Timed out waiting for portal response".to_string()),
        }
    }
}

fn ensure_activated_listener(
    app: AppHandle,
    capture: CaptureManager,
    conn: Connection,
    session_path: OwnedObjectPath,
) {
    let mut ps = portal_state().lock().unwrap();
    if let Some(old_task) = ps.listener_task.take() {
        old_task.abort();
    }

    let handle = tauri::async_runtime::spawn(async move {
        let Ok(rule) = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.portal.GlobalShortcuts")
            .and_then(|b| b.member("Activated"))
        else {
            return;
        };

        let Ok(mut stream) = MessageStream::for_match_rule(rule.build(), &conn, Some(64)).await
        else {
            log_event("hotkeys", "Failed to subscribe to Activated signal");
            return;
        };

        log_event("hotkeys", "Listening continuously for Activated portal signals");
        while let Some(Ok(msg)) = futures_next(&mut stream).await {
            if let Ok((sess, shortcut_id, _ts, _opts)) = msg
                .body()
                .deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>()
            {
                if sess == session_path {
                    log_event("hotkeys", &format!("Portal shortcut activated: {shortcut_id}"));
                    handle_trigger_action(&app, &capture, &shortcut_id);
                }
            }
        }
    });
    ps.listener_task = Some(handle);
}

pub async fn register_portal_shortcuts(
    app: AppHandle,
    capture: CaptureManager,
    cfg: AppConfig,
) -> HotkeyStatus {
    let sock_str = ipc_socket_path().to_string_lossy().to_string();
    log_event("hotkeys", "Attempting GlobalShortcuts portal registration");

    let existing_conn = { portal_state().lock().unwrap().conn.clone() };
    let conn = match existing_conn {
        Some(c) => c,
        None => match Connection::session().await {
            Ok(c) => {
                portal_state().lock().unwrap().conn = Some(c.clone());
                c
            }
            Err(e) => {
                let msg = format!("Could not connect to session D-Bus: {e}");
                log_event("hotkeys", &msg);
                return HotkeyStatus {
                    portal_connected: false,
                    ipc_socket: sock_str,
                    message: msg,
                };
            }
        },
    };

    let Ok(proxy) = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.GlobalShortcuts",
    )
    .await
    else {
        let msg = "GlobalShortcuts portal unavailable".to_string();
        log_event("hotkeys", &msg);
        return HotkeyStatus {
            portal_connected: false,
            ipc_socket: sock_str,
            message: msg,
        };
    };

    if proxy.get_property::<u32>("version").await.is_err() {
        let msg = "Compositor does not expose GlobalShortcuts portal".to_string();
        log_event("hotkeys", &msg);
        return HotkeyStatus {
            portal_connected: false,
            ipc_socket: sock_str,
            message: msg,
        };
    }

    let Ok(resp_rule) = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")
        .and_then(|b| b.member("Response"))
    else {
        return HotkeyStatus {
            portal_connected: false,
            ipc_socket: sock_str,
            message: "Failed to build D-Bus Response match rule".to_string(),
        };
    };

    let Ok(mut resp_stream) = MessageStream::for_match_rule(resp_rule.build(), &conn, Some(16)).await
    else {
        return HotkeyStatus {
            portal_connected: false,
            ipc_socket: sock_str,
            message: "Failed to subscribe to portal Request::Response".to_string(),
        };
    };

    let existing_session = { portal_state().lock().unwrap().session_path.clone() };
    let session_path = if let Some(sp) = existing_session {
        sp
    } else {
        let handle_token = next_token("req");
        let session_token = next_token("sess");
        let mut opts: HashMap<&str, Value<'_>> = HashMap::new();
        opts.insert("handle_token", Value::from(handle_token.as_str()));
        opts.insert("session_handle_token", Value::from(session_token.as_str()));

        let req_path: OwnedObjectPath = match proxy.call("CreateSession", &(opts,)).await {
            Ok(p) => p,
            Err(e) => {
                let msg = format!("Portal CreateSession failed: {e}");
                log_event("hotkeys", &msg);
                return HotkeyStatus {
                    portal_connected: false,
                    ipc_socket: sock_str,
                    message: msg,
                };
            }
        };

        match wait_for_portal_response(&mut resp_stream, &req_path, 5).await {
            Ok((0, results)) => {
                let mut found = None;
                if let Some(val) = results.get("session_handle") {
                    if let Ok(s) = String::try_from(val.clone()) {
                        found = OwnedObjectPath::try_from(s).ok();
                    } else if let Ok(p) = OwnedObjectPath::try_from(val.clone()) {
                        found = Some(p);
                    }
                }
                match found {
                    Some(p) => {
                        portal_state().lock().unwrap().session_path = Some(p.clone());
                        p
                    }
                    None => {
                        let msg = "GlobalShortcuts session_handle missing in portal response".to_string();
                        log_event("hotkeys", &msg);
                        return HotkeyStatus {
                            portal_connected: false,
                            ipc_socket: sock_str,
                            message: msg,
                        };
                    }
                }
            }
            Ok((code, _)) => {
                let msg = format!("Portal CreateSession rejected (code {code})");
                log_event("hotkeys", &msg);
                return HotkeyStatus {
                    portal_connected: false,
                    ipc_socket: sock_str,
                    message: msg,
                };
            }
            Err(e) => {
                log_event("hotkeys", &e);
                return HotkeyStatus {
                    portal_connected: false,
                    ipc_socket: sock_str,
                    message: e,
                };
            }
        }
    };

    // Always attach the Activated listener as soon as we have a valid session
    ensure_activated_listener(app.clone(), capture.clone(), conn.clone(), session_path.clone());

    let save_trigger = to_xdg_trigger(&cfg.hotkey_save_replay);
    let rec_trigger = to_xdg_trigger(&cfg.hotkey_toggle_record);
    let buf_trigger = to_xdg_trigger(&cfg.hotkey_toggle_replay);

    let mut s1_props: HashMap<&str, Value<'_>> = HashMap::new();
    s1_props.insert("description", Value::from("Save Replay Clip"));
    if !save_trigger.is_empty() {
        s1_props.insert("preferred_trigger", Value::from(save_trigger.as_str()));
    }

    let mut s2_props: HashMap<&str, Value<'_>> = HashMap::new();
    s2_props.insert("description", Value::from("Start / Stop Clip Recording"));
    if !rec_trigger.is_empty() {
        s2_props.insert("preferred_trigger", Value::from(rec_trigger.as_str()));
    }

    let mut s3_props: HashMap<&str, Value<'_>> = HashMap::new();
    s3_props.insert("description", Value::from("Arm / Disarm Replay Buffer"));
    if !buf_trigger.is_empty() {
        s3_props.insert("preferred_trigger", Value::from(buf_trigger.as_str()));
    }

    let shortcuts: Vec<(&str, HashMap<&str, Value<'_>>)> = vec![
        ("save_replay", s1_props),
        ("toggle_record", s2_props),
        ("toggle_replay", s3_props),
    ];

    let bind_token = next_token("bind");
    let mut bind_opts: HashMap<&str, Value<'_>> = HashMap::new();
    bind_opts.insert("handle_token", Value::from(bind_token.as_str()));

    let bind_req_path: OwnedObjectPath = match proxy
        .call("BindShortcuts", &(session_path.clone(), shortcuts, "", bind_opts))
        .await
    {
        Ok(p) => p,
        Err(e) => {
            let msg = format!("BindShortcuts failed: {e}");
            log_event("hotkeys", &msg);
            return HotkeyStatus {
                portal_connected: false,
                ipc_socket: sock_str,
                message: msg,
            };
        }
    };

    match wait_for_portal_response(&mut resp_stream, &bind_req_path, 30).await {
        Ok((0, _)) => {}
        Ok((code, _)) => {
            let msg = if code == 1 {
                "Shortcut binding cancelled in portal dialog".to_string()
            } else {
                format!("BindShortcuts returned response code {code}")
            };
            log_event("hotkeys", &msg);
            return HotkeyStatus {
                portal_connected: false,
                ipc_socket: sock_str,
                message: msg,
            };
        }
        Err(e) => {
            let msg = format!("BindShortcuts failed: {e}");
            log_event("hotkeys", &msg);
            return HotkeyStatus {
                portal_connected: false,
                ipc_socket: sock_str,
                message: msg,
            };
        }
    }

    log_event("hotkeys", "GlobalShortcuts portal active and listening");
    HotkeyStatus {
        portal_connected: true,
        ipc_socket: sock_str,
        message: "GlobalShortcuts portal active".to_string(),
    }
}

async fn futures_next(stream: &mut MessageStream) -> Option<zbus::Result<zbus::Message>> {
    use std::future::poll_fn;
    use std::pin::Pin;
    use zbus::export::futures_core::Stream;

    poll_fn(|cx| Pin::new(&mut *stream).poll_next(cx)).await
}
