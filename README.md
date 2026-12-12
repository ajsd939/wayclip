# WayClip

A Linux Wayland gaming clipper utility built with **Rust**, **Tauri v2**, and **React**.

WayClip keeps a rolling replay buffer (default 30 seconds) in RAM via `gpu-screen-recorder` and lets you save instant highlights or record manual clips using configurable shortcuts, the system tray, or the UI.

## Features

- **First-Run Setup Wizard**: Configure capture source, audio inputs, hotkeys, replay length, and clip storage folder.
- **30s RAM Replay Buffer**: Keeps the last 15s–120s in RAM (`-replay-storage ram`) and flushes to disk on demand (`SIGUSR1`).
- **Manual Recording**: Start and stop full recordings directly to disk.
- **Runs Quietly in System Tray**: Automatically registers `~/.config/autostart/wayclip.desktop` (`--background`) so it starts hidden in the tray at login.
- **Wayland Global Hotkeys**: Uses `org.freedesktop.portal.GlobalShortcuts` (`zbus`), with optional `/dev/input/event*` (`evdev`) support and CLI triggers (`--trigger save-replay`, `--trigger toggle-record`, `--trigger toggle-replay`).
- **Clip Gallery**: Generates cached video frame thumbnails with `ffmpeg` and opens clips directly in your system's video player.

## Requirements

- Linux (Wayland)
- [`gpu-screen-recorder`](https://git.dec05eba.com/gpu-screen-recorder/about/)
- `ffmpeg` (optional, for clip frame thumbnails)

## Usage (AppImage)

1. Download `WayClip_0.1.0_amd64.AppImage` from the [Releases](https://github.com/ajsd939/wayclip/releases) page.
2. Make it executable and launch it:
   ```bash
   chmod +x WayClip_0.1.0_amd64.AppImage
   ./WayClip_0.1.0_amd64.AppImage
   ```
3. Complete the walkthrough setup to choose your hotkeys, audio, and clip directory.

## Development

```bash
npm install
npm run tauri dev
```

To build the AppImage locally:

```bash
npm run tauri build
```
