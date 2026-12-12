export interface AppConfig {
  onboarding_completed: boolean;
  clip_directory: string;
  replay_duration_secs: number;
  fps: number;
  quality: string;
  codec: string;
  container: string;
  capture_source: string;
  audio_mode: string;
  hotkey_toggle_record: string;
  hotkey_save_replay: string;
  hotkey_toggle_replay: string;
  auto_arm_replay: boolean;
  minimize_to_tray: boolean;
  show_notifications: boolean;
  start_on_boot: boolean;
  replay_storage: string;
  filename_prefix: string;
}

export interface SystemHealth {
  wayland_display: string | null;
  desktop_env: string | null;
  has_gpu_screen_recorder: boolean;
  has_ffmpeg: boolean;
  has_global_shortcuts_portal: boolean;
  gpu_screen_recorder_version: string | null;
}

export interface CaptureTarget {
  id: string;
  label: string;
  kind: string;
}

export interface CaptureState {
  replay_active: boolean;
  recording_active: boolean;
  recording_started_at: number | null;
  current_record_file: string | null;
  last_error: string | null;
}

export interface ClipInfo {
  name: string;
  path: string;
  size_bytes: number;
  modified_ts: number;
  extension: string;
  thumbnail_data_url: string | null;
}

export interface HotkeyStatus {
  portal_connected: boolean;
  ipc_socket: string;
  message: string;
}
