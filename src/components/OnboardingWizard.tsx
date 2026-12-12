import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Check,
  AlertCircle,
  FolderOpen,
  ArrowRight,
  ArrowLeft,
} from "lucide-react";
import type { AppConfig, CaptureTarget, SystemHealth } from "../types";
import { HotkeyInput } from "./HotkeyInput";

interface OnboardingWizardProps {
  initialConfig: AppConfig;
  health: SystemHealth | null;
  targets: CaptureTarget[];
  onFinish: (cfg: AppConfig) => Promise<void>;
}

const STEPS = [
  { id: 0, title: "System" },
  { id: 1, title: "Capture" },
  { id: 2, title: "Hotkeys" },
  { id: 3, title: "Storage" },
  { id: 4, title: "Ready" },
];

export function OnboardingWizard({
  initialConfig,
  health,
  targets,
  onFinish,
}: OnboardingWizardProps) {
  const [step, setStep] = useState(0);
  const [cfg, setCfg] = useState<AppConfig>(initialConfig);
  const [saving, setSaving] = useState(false);

  const pickDirectory = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath: cfg.clip_directory,
      title: "Choose where WayClip stores your clips",
    });
    if (typeof selected === "string" && selected.trim()) {
      setCfg((prev) => ({ ...prev, clip_directory: selected }));
    }
  };

  const handleComplete = async () => {
    setSaving(true);
    try {
      await onFinish({ ...cfg, onboarding_completed: true });
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="wizard-wrap">
      <div>
        <h1 style={{ fontSize: "1.4rem", fontWeight: 700, letterSpacing: "-0.01em" }}>
          WayClip Setup
        </h1>
        <p style={{ color: "var(--text-secondary)", marginTop: 4, fontSize: "0.9rem" }}>
          Configure your capture preferences, hotkeys, and clips folder.
        </p>
      </div>

      <div className="wizard-steps">
        {STEPS.map((s) => (
          <div
            key={s.id}
            className={`wizard-step ${step === s.id ? "active" : step > s.id ? "done" : ""}`}
          >
            <span className="step-num">{step > s.id ? "✓" : s.id + 1}</span>
            <span>{s.title}</span>
          </div>
        ))}
      </div>

      <div className="surface" style={{ display: "flex", flexDirection: "column", gap: 18 }}>
        {step === 0 && (
          <>
            <h2 style={{ fontSize: "1.05rem", fontWeight: 600 }}>System Check</h2>
            <div style={{ display: "flex", flexDirection: "column", gap: 10, fontSize: "0.9rem" }}>
              <div style={{ display: "flex", justifyContent: "space-between", padding: "8px 0", borderBottom: "1px solid var(--border)" }}>
                <span>Display Session</span>
                <span style={{ color: "var(--text-secondary)", display: "inline-flex", alignItems: "center", gap: 6 }}>
                  {health?.wayland_display ? <Check size={15} /> : <AlertCircle size={15} />}
                  {health?.wayland_display ? "Wayland" : "Not detected"}
                </span>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between", padding: "8px 0", borderBottom: "1px solid var(--border)" }}>
                <span>Screen Recorder</span>
                <span style={{ color: "var(--text-secondary)", display: "inline-flex", alignItems: "center", gap: 6 }}>
                  {health?.has_gpu_screen_recorder ? <Check size={15} /> : <AlertCircle size={15} />}
                  {health?.has_gpu_screen_recorder ? "Available" : "Missing"}
                </span>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between", padding: "8px 0", borderBottom: "1px solid var(--border)" }}>
                <span>Global Shortcuts</span>
                <span style={{ color: "var(--text-secondary)", display: "inline-flex", alignItems: "center", gap: 6 }}>
                  {health?.has_global_shortcuts_portal ? <Check size={15} /> : <AlertCircle size={15} />}
                  {health?.has_global_shortcuts_portal ? "Supported" : "Tray / In-app"}
                </span>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between", padding: "8px 0" }}>
                <span>Thumbnails</span>
                <span style={{ color: "var(--text-secondary)", display: "inline-flex", alignItems: "center", gap: 6 }}>
                  {health?.has_ffmpeg ? <Check size={15} /> : <AlertCircle size={15} />}
                  {health?.has_ffmpeg ? "Available" : "Optional"}
                </span>
              </div>
            </div>
          </>
        )}

        {step === 1 && (
          <>
            <h2 style={{ fontSize: "1.05rem", fontWeight: 600 }}>Capture &amp; Audio</h2>
            <div className="grid-2">
              <div className="field">
                <label>Capture Source</label>
                <select
                  className="select"
                  value={cfg.capture_source}
                  onChange={(e) => setCfg({ ...cfg, capture_source: e.target.value })}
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
                  value={cfg.audio_mode}
                  onChange={(e) => setCfg({ ...cfg, audio_mode: e.target.value })}
                >
                  <option value="both">System Audio + Microphone</option>
                  <option value="desktop">System Audio Only</option>
                  <option value="mic">Microphone Only</option>
                  <option value="none">Muted</option>
                </select>
              </div>

              <div className="field">
                <label>Frame Rate</label>
                <select
                  className="select"
                  value={cfg.fps}
                  onChange={(e) => setCfg({ ...cfg, fps: Number(e.target.value) })}
                >
                  <option value={30}>30 FPS</option>
                  <option value={60}>60 FPS</option>
                  <option value={120}>120 FPS</option>
                </select>
              </div>

              <div className="field">
                <label>Quality</label>
                <select
                  className="select"
                  value={cfg.quality}
                  onChange={(e) => setCfg({ ...cfg, quality: e.target.value })}
                >
                  <option value="medium">Medium</option>
                  <option value="high">High</option>
                  <option value="very_high">Very High</option>
                  <option value="ultra">Ultra</option>
                </select>
              </div>
            </div>
          </>
        )}

        {step === 2 && (
          <>
            <h2 style={{ fontSize: "1.05rem", fontWeight: 600 }}>Hotkeys</h2>
            <HotkeyInput
              label="Save Replay"
              description={`Saves the last ${cfg.replay_duration_secs} seconds`}
              value={cfg.hotkey_save_replay}
              onChange={(val) => setCfg({ ...cfg, hotkey_save_replay: val })}
            />

            <HotkeyInput
              label="Start / Stop Recording"
              description="Toggles manual recording"
              value={cfg.hotkey_toggle_record}
              onChange={(val) => setCfg({ ...cfg, hotkey_toggle_record: val })}
            />

            <HotkeyInput
              label="Pause / Resume Replay"
              description="Toggles background replay buffer"
              value={cfg.hotkey_toggle_replay}
              onChange={(val) => setCfg({ ...cfg, hotkey_toggle_replay: val })}
            />

            <div className="field">
              <label>Replay Length</label>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                {[15, 30, 60, 90, 120].map((secs) => (
                  <button
                    key={secs}
                    type="button"
                    className={`btn ${cfg.replay_duration_secs === secs ? "btn-primary" : ""}`}
                    onClick={() => setCfg({ ...cfg, replay_duration_secs: secs })}
                  >
                    {secs}s
                  </button>
                ))}
              </div>
            </div>
          </>
        )}

        {step === 3 && (
          <>
            <h2 style={{ fontSize: "1.05rem", fontWeight: 600 }}>Clips Storage</h2>
            <div className="field">
              <label>Clips Folder</label>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="input"
                  value={cfg.clip_directory}
                  onChange={(e) => setCfg({ ...cfg, clip_directory: e.target.value })}
                />
                <button type="button" className="btn" onClick={pickDirectory}>
                  <FolderOpen size={15} /> Browse
                </button>
              </div>
            </div>

            <div className="grid-2">
              <div className="field">
                <label>Filename Prefix</label>
                <input
                  className="input"
                  value={cfg.filename_prefix}
                  onChange={(e) => setCfg({ ...cfg, filename_prefix: e.target.value })}
                />
              </div>

              <div className="field">
                <label>Format</label>
                <select
                  className="select"
                  value={cfg.container}
                  onChange={(e) => setCfg({ ...cfg, container: e.target.value })}
                >
                  <option value="mp4">MP4</option>
                  <option value="mkv">MKV</option>
                </select>
              </div>
            </div>

            <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: "0.875rem", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={cfg.auto_arm_replay}
                onChange={(e) => setCfg({ ...cfg, auto_arm_replay: e.target.checked })}
              />
              Start {cfg.replay_duration_secs}s replay buffer on launch
            </label>
            <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: "0.875rem", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={cfg.start_on_boot}
                onChange={(e) => setCfg({ ...cfg, start_on_boot: e.target.checked })}
              />
              Start quietly in system tray on login
            </label>
          </>
        )}

        {step === 4 && (
          <>
            <h2 style={{ fontSize: "1.05rem", fontWeight: 600 }}>Ready</h2>
            <div style={{ display: "grid", gap: 10, fontSize: "0.875rem", color: "var(--text-secondary)" }}>
              <div>
                <strong style={{ color: "var(--text-primary)" }}>Capture:</strong> {cfg.fps} FPS · {cfg.quality}
              </div>
              <div>
                <strong style={{ color: "var(--text-primary)" }}>Save {cfg.replay_duration_secs}s Replay:</strong>{" "}
                <span className="kbd">{cfg.hotkey_save_replay}</span>
              </div>
              <div>
                <strong style={{ color: "var(--text-primary)" }}>Start / Stop Recording:</strong>{" "}
                <span className="kbd">{cfg.hotkey_toggle_record}</span>
              </div>
            </div>
          </>
        )}

        <div style={{ display: "flex", justifyContent: "space-between", marginTop: 6 }}>
          <button
            type="button"
            className="btn"
            disabled={step === 0}
            onClick={() => setStep((s) => Math.max(0, s - 1))}
          >
            <ArrowLeft size={15} /> Back
          </button>

          {step < STEPS.length - 1 ? (
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => setStep((s) => Math.min(STEPS.length - 1, s + 1))}
            >
              Next <ArrowRight size={15} />
            </button>
          ) : (
            <button
              type="button"
              className="btn btn-primary"
              disabled={saving}
              onClick={handleComplete}
            >
              {saving ? "Saving..." : "Finish"}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
