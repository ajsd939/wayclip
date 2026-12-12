import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Clapperboard,
  Film,
  FolderOpen,
  Play,
  RefreshCw,
  RotateCcw,
  Save,
  Settings,
  Square,
  Trash2,
} from "lucide-react";
import type {
  AppConfig,
  CaptureState,
  CaptureTarget,
  ClipInfo,
  HotkeyStatus,
} from "../types";
import { HotkeyInput } from "./HotkeyInput";

interface DashboardProps {
  config: AppConfig;
  captureState: CaptureState;
  hotkeyStatus: HotkeyStatus | null;
  targets: CaptureTarget[];
  clips: ClipInfo[];
  onSaveConfig: (cfg: AppConfig) => Promise<void>;
  onStartReplay: () => Promise<void>;
  onStopReplay: () => Promise<void>;
  onSaveReplay: () => Promise<void>;
  onStartRecording: () => Promise<void>;
  onStopRecording: () => Promise<void>;
  onRefreshClips: () => Promise<void>;
  onDeleteClip: (path: string) => Promise<void>;
  onOpenFolder: () => Promise<void>;
  onOpenClip: (path: string) => Promise<void>;
  onRerunWizard: () => void;
  onRebindHotkeys: () => Promise<void>;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const mb = bytes / (1024 * 1024);
  if (mb < 1024) return `${mb.toFixed(1)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}

function formatTime(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function formatClipTimestamp(unixSecs: number): string {
  const date = new Date(unixSecs * 1000);
  const now = new Date();
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const yesterdayStart = todayStart - 86_400_000;

  const hh = String(date.getHours()).padStart(2, "0");
  const mm = String(date.getMinutes()).padStart(2, "0");
  const timePart = `${hh}:${mm}`;

  if (date.getTime() >= todayStart) {
    return `Today, ${timePart}`;
  }
  if (date.getTime() >= yesterdayStart) {
    return `Yesterday, ${timePart}`;
  }
  const month = date.toLocaleString(undefined, { month: "short" });
  return `${month} ${date.getDate()}, ${timePart}`;
}

export function Dashboard({
  config,
  captureState,
  targets,
  clips,
  onSaveConfig,
  onStartReplay,
  onStopReplay,
  onSaveReplay,
  onStartRecording,
  onStopRecording,
  onRefreshClips,
  onDeleteClip,
  onOpenFolder,
  onOpenClip,
  onRerunWizard,
}: DashboardProps) {
  const [tab, setTab] = useState<"clips" | "settings">("clips");
  const [draft, setDraft] = useState<AppConfig>(config);
  const [savingSettings, setSavingSettings] = useState(false);
  const [elapsed, setElapsed] = useState(0);

  useEffect(() => {
    setDraft(config);
  }, [config]);

  useEffect(() => {
    if (!captureState.recording_active || !captureState.recording_started_at) {
      setElapsed(0);
      return;
    }
    const update = () => {
      const now = Math.floor(Date.now() / 1000);
      setElapsed(Math.max(0, now - (captureState.recording_started_at || now)));
    };
    update();
    const id = setInterval(update, 1000);
    return () => clearInterval(id);
  }, [captureState.recording_active, captureState.recording_started_at]);

  const pickDirectory = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath: draft.clip_directory,
      title: "Select Clips Folder",
    });
    if (typeof selected === "string" && selected.trim()) {
      setDraft((prev) => ({ ...prev, clip_directory: selected }));
    }
  };

  const handleSaveSettings = async () => {
    setSavingSettings(true);
    try {
      await onSaveConfig(draft);
    } finally {
      setSavingSettings(false);
    }
  };

  const statusText = captureState.recording_active
    ? `Recording ${formatTime(elapsed)}`
    : captureState.replay_active
      ? `Recording last ${config.replay_duration_secs}s`
      : "Paused";

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand">
          <div className="brand-icon">
            <Clapperboard size={16} />
          </div>
          <span className="brand-title">WayClip</span>
          <span className="brand-status">{statusText}</span>
        </div>

        <nav className="nav-tabs">
          <button
            type="button"
            className={`nav-tab ${tab === "clips" ? "active" : ""}`}
            onClick={() => setTab("clips")}
          >
            <Film size={15} /> Clips ({clips.length})
          </button>
          <button
            type="button"
            className={`nav-tab ${tab === "settings" ? "active" : ""}`}
            onClick={() => setTab("settings")}
          >
            <Settings size={15} /> Settings
          </button>
        </nav>
      </header>

      <main className="main-content">
        <section className="toolbar">
          <button
            type="button"
            className="btn btn-primary"
            disabled={!captureState.replay_active}
            onClick={onSaveReplay}
          >
            Save Replay
            <span className="kbd">{config.hotkey_save_replay}</span>
          </button>

          {captureState.recording_active ? (
            <button type="button" className="btn" onClick={onStopRecording}>
              <Square size={14} /> Stop Recording ({formatTime(elapsed)})
            </button>
          ) : (
            <button type="button" className="btn" onClick={onStartRecording}>
              Start Recording
              <span className="kbd">{config.hotkey_toggle_record}</span>
            </button>
          )}

          {captureState.replay_active ? (
            <button type="button" className="btn" onClick={onStopReplay}>
              Pause
            </button>
          ) : (
            <button type="button" className="btn" onClick={onStartReplay}>
              Resume
            </button>
          )}
        </section>

        {tab === "clips" && (
          <section style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            <div className="section-header">
              <h2 className="section-title">Saved Clips</h2>
              <div style={{ display: "flex", gap: 6 }}>
                <button type="button" className="btn btn-flat" onClick={onRefreshClips}>
                  <RefreshCw size={14} /> Refresh
                </button>
                <button type="button" className="btn btn-flat" onClick={onOpenFolder}>
                  <FolderOpen size={14} /> Open Folder
                </button>
              </div>
            </div>

            {clips.length === 0 ? (
              <div className="surface" style={{ textAlign: "center", padding: "48px 20px" }}>
                <p style={{ fontWeight: 500, fontSize: "0.95rem" }}>No clips yet</p>
                <p style={{ color: "var(--text-secondary)", fontSize: "0.85rem", marginTop: 6 }}>
                  Press <span className="kbd">{config.hotkey_save_replay}</span> to save a replay or
                  start a recording.
                </p>
              </div>
            ) : (
              <div className="clips-grid">
                {clips.map((clip) => (
                  <div key={clip.path} className="clip-card">
                    <button
                      type="button"
                      className="clip-thumb-btn"
                      onClick={() => onOpenClip(clip.path)}
                    >
                      {clip.thumbnail_data_url ? (
                        <img
                          className="clip-thumb-img"
                          src={clip.thumbnail_data_url}
                          alt=""
                          loading="lazy"
                        />
                      ) : null}
                      <span className="clip-play-overlay">
                        <span className="clip-play-circle">
                          <Play size={18} fill="currentColor" style={{ marginLeft: 2 }} />
                        </span>
                      </span>
                    </button>

                    <div className="clip-footer">
                      <div style={{ minWidth: 0 }}>
                        <div className="clip-title">{formatClipTimestamp(clip.modified_ts)}</div>
                        <div className="clip-meta">{formatBytes(clip.size_bytes)}</div>
                      </div>

                      <button
                        type="button"
                        className="clip-delete-btn"
                        onClick={() => onDeleteClip(clip.path)}
                        title="Delete clip"
                      >
                        <Trash2 size={15} />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>
        )}

        {tab === "settings" && (
          <section className="surface" style={{ display: "flex", flexDirection: "column", gap: 20 }}>
            <div className="section-header">
              <h2 className="section-title">Settings</h2>
              <button type="button" className="btn btn-flat" onClick={onRerunWizard}>
                <RotateCcw size={14} /> Run Setup Again
              </button>
            </div>

            <div className="grid-2">
              <HotkeyInput
                label="Save Replay"
                value={draft.hotkey_save_replay}
                onChange={(val) => setDraft({ ...draft, hotkey_save_replay: val })}
              />
              <HotkeyInput
                label="Start / Stop Recording"
                value={draft.hotkey_toggle_record}
                onChange={(val) => setDraft({ ...draft, hotkey_toggle_record: val })}
              />
              <HotkeyInput
                label="Pause / Resume Replay"
                value={draft.hotkey_toggle_replay}
                onChange={(val) => setDraft({ ...draft, hotkey_toggle_replay: val })}
              />

              <div className="field">
                <label>Replay Length</label>
                <select
                  className="select"
                  value={draft.replay_duration_secs}
                  onChange={(e) =>
                    setDraft({ ...draft, replay_duration_secs: Number(e.target.value) })
                  }
                >
                  <option value={15}>15 seconds</option>
                  <option value={30}>30 seconds</option>
                  <option value={60}>60 seconds</option>
                  <option value={90}>90 seconds</option>
                  <option value={120}>120 seconds</option>
                </select>
              </div>

              <div className="field">
                <label>Capture Source</label>
                <select
                  className="select"
                  value={draft.capture_source}
                  onChange={(e) => setDraft({ ...draft, capture_source: e.target.value })}
                >
                  {targets.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.label}
                    </option>
                  ))}
                </select>
              </div>

              <div className="field">
                <label>Audio</label>
                <select
                  className="select"
                  value={draft.audio_mode}
                  onChange={(e) => setDraft({ ...draft, audio_mode: e.target.value })}
                >
                  <option value="both">System Audio + Microphone</option>
                  <option value="desktop">System Audio Only</option>
                  <option value="mic">Microphone Only</option>
                  <option value="none">Muted</option>
                </select>
              </div>

              <div className="field">
                <label>Frame Rate &amp; Quality</label>
                <div style={{ display: "flex", gap: 8 }}>
                  <select
                    className="select"
                    value={draft.fps}
                    onChange={(e) => setDraft({ ...draft, fps: Number(e.target.value) })}
                  >
                    <option value={30}>30 FPS</option>
                    <option value={60}>60 FPS</option>
                    <option value={120}>120 FPS</option>
                  </select>
                  <select
                    className="select"
                    value={draft.quality}
                    onChange={(e) => setDraft({ ...draft, quality: e.target.value })}
                  >
                    <option value="medium">Medium</option>
                    <option value="high">High</option>
                    <option value="very_high">Very High</option>
                    <option value="ultra">Ultra</option>
                  </select>
                </div>
              </div>

              <div className="field">
                <label>Format</label>
                <div style={{ display: "flex", gap: 8 }}>
                  <select
                    className="select"
                    value={draft.codec}
                    onChange={(e) => setDraft({ ...draft, codec: e.target.value })}
                  >
                    <option value="h264">H.264</option>
                    <option value="hevc">HEVC</option>
                    <option value="av1">AV1</option>
                  </select>
                  <select
                    className="select"
                    value={draft.container}
                    onChange={(e) => setDraft({ ...draft, container: e.target.value })}
                  >
                    <option value="mp4">MP4</option>
                    <option value="mkv">MKV</option>
                  </select>
                </div>
              </div>
            </div>

            <div className="field">
              <label>Clips Folder</label>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="input"
                  value={draft.clip_directory}
                  onChange={(e) => setDraft({ ...draft, clip_directory: e.target.value })}
                />
                <button type="button" className="btn" onClick={pickDirectory}>
                  <FolderOpen size={15} /> Browse
                </button>
              </div>
            </div>

            <div style={{ display: "flex", flexWrap: "wrap", gap: 18 }}>
              <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: "0.875rem" }}>
                <input
                  type="checkbox"
                  checked={draft.auto_arm_replay}
                  onChange={(e) => setDraft({ ...draft, auto_arm_replay: e.target.checked })}
                />
                Start replay buffer on launch
              </label>
              <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: "0.875rem" }}>
                <input
                  type="checkbox"
                  checked={draft.minimize_to_tray}
                  onChange={(e) => setDraft({ ...draft, minimize_to_tray: e.target.checked })}
                />
                Minimize to tray on close
              </label>
              <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: "0.875rem" }}>
                <input
                  type="checkbox"
                  checked={draft.start_on_boot}
                  onChange={(e) => setDraft({ ...draft, start_on_boot: e.target.checked })}
                />
                Start quietly in system tray on login
              </label>
              <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: "0.875rem" }}>
                <input
                  type="checkbox"
                  checked={draft.show_notifications}
                  onChange={(e) => setDraft({ ...draft, show_notifications: e.target.checked })}
                />
                Desktop notifications
              </label>
            </div>

            <div style={{ display: "flex", justifyContent: "flex-end" }}>
              <button
                type="button"
                className="btn btn-primary"
                disabled={savingSettings}
                onClick={handleSaveSettings}
              >
                <Save size={15} /> {savingSettings ? "Saving..." : "Save Settings"}
              </button>
            </div>
          </section>
        )}
      </main>
    </div>
  );
}
