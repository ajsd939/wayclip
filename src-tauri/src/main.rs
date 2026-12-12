#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::Write;
use std::os::unix::net::UnixStream;

fn main() {
    // Prevent WebKitGTK DMA-BUF / GL compositing from freezing or turning grey on Wayland+NVIDIA resize
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() {
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }

    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--trigger") {
        if let Some(action) = args.get(pos + 1) {
            let sock = wayclip_lib::config::ipc_socket_path();
            match UnixStream::connect(&sock) {
                Ok(mut stream) => {
                    let _ = writeln!(stream, "{action}");
                    return;
                }
                Err(e) => {
                    eprintln!("WayClip is not running ({e})");
                    std::process::exit(1);
                }
            }
        }
    }

    wayclip_lib::run()
}
