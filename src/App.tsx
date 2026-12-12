import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { OnboardingWizard } from "./components/OnboardingWizard";
import { Dashboard } from "./components/Dashboard";
import type {
  AppConfig,
  CaptureState,
  CaptureTarget,
  ClipInfo,
  HotkeyStatus,
  SystemHealth,
} from "./types";

export function App() {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [health, setHealth] = useState<SystemHealth | null>(null);
  const [targets, setTargets] = useState<CaptureTarget[]>([]);
  const [captureState, setCaptureState] = useState<CaptureState>({
    replay_active: false,
    recording_active: false,
    recording_started_at: null,
    current_record_file: null,
    last_error: null,
  });
  const [hotkeyStatus, setHotkeyStatus] = useState<HotkeyStatus | null>(null);
  const [clips, setClips] = useState<ClipInfo[]>([]);
  const [forceWizard, setForceWizard] = useState(false);
  const [toast, setToast] = useState<{ text: string; isError?: boolean } | null>(null);

  const showToast = useCallback((text: string, isError = false) => {
    setToast({ text, isError });
    setTimeout(() => setToast(null), 4000);
  }, []);

  const notifyUser = useCallback(async (title: string, body: string) => {
    try {
      let granted = await isPermissionGranted();
      if (!granted) {
        const perm = await requestPermission();
        granted = perm === "granted";
      }
      if (granted) {
        sendNotification({ title, body });
      }
    } catch {
      // Notifications are optional on some Wayland setups
    }
  }, []);

  const refreshClips = useCallback(async () => {
    try {
      const list = await invoke<ClipInfo[]>("list_clips");
      setClips(list);
    } catch (e) {
      showToast(String(e), true);
    }
  }, [showToast]);

  useEffect(() => {
    async function init() {
      try {
        const [cfg, sysHealth, capTargets, capState, hkStatus, clipList] = await Promise.all([
          invoke<AppConfig>("get_config"),
          invoke<SystemHealth>("get_system_health"),
          invoke<CaptureTarget[]>("get_capture_targets"),
          invoke<CaptureState>("get_capture_state"),
          invoke<HotkeyStatus>("get_hotkey_status"),
          invoke<ClipInfo[]>("list_clips"),
        ]);
        setConfig(cfg);
        setHealth(sysHealth);
        setTargets(capTargets);
        setCaptureState(capState);
        setHotkeyStatus(hkStatus);
        setClips(clipList);
      } catch (e) {
        showToast(`Failed to initialize: ${e}`, true);
      }
    }
    init();
  }, [showToast]);

  useEffect(() => {
    const unlistenState = listen<CaptureState>("capture-state", (e) => {
      setCaptureState(e.payload);
    });

    const unlistenSaved = listen<{ kind: string; duration_secs?: number }>(
      "clip-saved",
      (e) => {
        const msg =
          e.payload.kind === "replay"
            ? `Saved ${e.payload.duration_secs ?? 30}s replay clip!`
            : "Clip recording saved!";
        showToast(msg);
        if (config?.show_notifications) {
          notifyUser("WayClip", msg);
        }
        // Delay slightly so gpu-screen-recorder finishes flushing file headers
        setTimeout(() => {
          refreshClips();
        }, 700);
      }
    );

    const unlistenErr = listen<string>("capture-error", (e) => {
      showToast(e.payload, true);
    });

    const unlistenHotkey = listen<HotkeyStatus>("hotkey-status", (e) => {
      setHotkeyStatus(e.payload);
    });

    return () => {
      unlistenState.then((fn) => fn());
      unlistenSaved.then((fn) => fn());
      unlistenErr.then((fn) => fn());
      unlistenHotkey.then((fn) => fn());
    };
  }, [config?.show_notifications, notifyUser, refreshClips, showToast]);

  const handleFinishWizard = async (nextCfg: AppConfig) => {
    try {
      const saved = await invoke<AppConfig>("update_config", { newConfig: nextCfg });
      setConfig(saved);
      setForceWizard(false);
      const hk = await invoke<HotkeyStatus>("get_hotkey_status");
      setHotkeyStatus(hk);
      if (saved.auto_arm_replay) {
        const st = await invoke<CaptureState>("start_replay");
        setCaptureState(st);
      }
      await refreshClips();
      showToast("Setup complete! WayClip is ready.");
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleSaveConfig = async (nextCfg: AppConfig) => {
    try {
      const saved = await invoke<AppConfig>("update_config", { newConfig: nextCfg });
      setConfig(saved);
      const hk = await invoke<HotkeyStatus>("get_hotkey_status");
      setHotkeyStatus(hk);
      await refreshClips();
      showToast("Settings saved");
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const runAction = async (fn: () => Promise<unknown>, successMsg?: string) => {
    try {
      await fn();
      if (successMsg) showToast(successMsg);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  useEffect(() => {
    if (!config || !config.onboarding_completed || forceWizard) return;

    const matchCombo = (e: KeyboardEvent, combo: string) => {
      if (!combo) return false;
      const parts = combo.split("+").map((p) => p.trim().toLowerCase());
      const key = parts[parts.length - 1];
      const needSuper = parts.includes("super") || parts.includes("meta");
      const needCtrl = parts.includes("ctrl") || parts.includes("control");
      const needAlt = parts.includes("alt");
      const needShift = parts.includes("shift");

      if (e.metaKey !== needSuper || e.ctrlKey !== needCtrl || e.altKey !== needAlt || e.shiftKey !== needShift) {
        return false;
      }
      const pressed = e.key === " " ? "space" : e.key.toLowerCase();
      return pressed === key;
    };

    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "SELECT" ||
          target.tagName === "TEXTAREA" ||
          target.closest(".listening"))
      ) {
        return;
      }

      if (matchCombo(e, config.hotkey_save_replay)) {
        e.preventDefault();
        invoke("save_replay").catch((err) => showToast(String(err), true));
      } else if (matchCombo(e, config.hotkey_toggle_record)) {
        e.preventDefault();
        const cmd = captureState.recording_active ? "stop_recording" : "start_recording";
        invoke<CaptureState>(cmd)
          .then(setCaptureState)
          .catch((err) => showToast(String(err), true));
      } else if (matchCombo(e, config.hotkey_toggle_replay)) {
        e.preventDefault();
        const cmd = captureState.replay_active ? "stop_replay" : "start_replay";
        invoke<CaptureState>(cmd)
          .then(setCaptureState)
          .catch((err) => showToast(String(err), true));
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [config, forceWizard, captureState.recording_active, captureState.replay_active, showToast]);

  if (!config) {
    return (
      <div style={{ display: "grid", placeItems: "center", minHeight: "100vh", color: "var(--text-secondary)" }}>
        Loading WayClip...
      </div>
    );
  }

  return (
    <>
      {!config.onboarding_completed || forceWizard ? (
        <OnboardingWizard
          initialConfig={config}
          health={health}
          targets={targets}
          onFinish={handleFinishWizard}
        />
      ) : (
        <Dashboard
          config={config}
          captureState={captureState}
          hotkeyStatus={hotkeyStatus}
          targets={targets}
          clips={clips}
          onSaveConfig={handleSaveConfig}
          onStartReplay={() =>
            runAction(async () => {
              const st = await invoke<CaptureState>("start_replay");
              setCaptureState(st);
            }, `Replay buffer armed (${config.replay_duration_secs}s)`)
          }
          onStopReplay={() =>
            runAction(async () => {
              const st = await invoke<CaptureState>("stop_replay");
              setCaptureState(st);
            }, "Replay buffer disarmed")
          }
          onSaveReplay={() => runAction(() => invoke("save_replay"))}
          onStartRecording={() =>
            runAction(async () => {
              const st = await invoke<CaptureState>("start_recording");
              setCaptureState(st);
            }, "Clip recording started")
          }
          onStopRecording={() =>
            runAction(async () => {
              const st = await invoke<CaptureState>("stop_recording");
              setCaptureState(st);
            })
          }
          onRefreshClips={refreshClips}
          onDeleteClip={(path) =>
            runAction(async () => {
              await invoke("delete_clip", { path });
              await refreshClips();
            }, "Clip deleted")
          }
          onOpenFolder={() => runAction(() => invoke("open_clips_folder"))}
          onOpenClip={(path) => runAction(() => invoke("open_clip", { path }))}
          onRerunWizard={() => setForceWizard(true)}
          onRebindHotkeys={() =>
            runAction(async () => {
              const hk = await invoke<HotkeyStatus>("register_shortcuts");
              setHotkeyStatus(hk);
              showToast(hk.message, !hk.portal_connected);
            })
          }
        />
      )}

      {toast && (
        <div className={`toast ${toast.isError ? "error" : ""}`}>{toast.text}</div>
      )}
    </>
  );
}
export default App;
