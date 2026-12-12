import { useEffect, useState } from "react";
import { Keyboard } from "lucide-react";

interface HotkeyInputProps {
  label: string;
  description?: string;
  value: string;
  onChange: (next: string) => void;
}

const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta", "Super"]);

function normalizeKey(e: KeyboardEvent): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;

  const mods: string[] = [];
  if (e.metaKey) mods.push("Super");
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");

  let key = e.key;
  if (key === " ") key = "Space";
  else if (key.length === 1) key = key.toUpperCase();

  return [...mods, key].join("+");
}

export function HotkeyInput({ label, description, value, onChange }: HotkeyInputProps) {
  const [listening, setListening] = useState(false);

  useEffect(() => {
    if (!listening) return;

    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.key === "Escape") {
        setListening(false);
        return;
      }

      const combo = normalizeKey(e);
      if (combo) {
        onChange(combo);
        setListening(false);
      }
    };

    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [listening, onChange]);

  return (
    <div className="field">
      <label>{label}</label>
      <button
        type="button"
        className={`hotkey-box ${listening ? "listening" : ""}`}
        onClick={() => setListening((prev) => !prev)}
      >
        <span style={{ display: "flex", alignItems: "center", gap: 8, color: "var(--text-secondary)", fontSize: "0.85rem" }}>
          <Keyboard size={16} />
          {listening ? "Press key combination (Esc to cancel)..." : description || "Click to bind shortcut"}
        </span>
        <span className="kbd">{listening ? "..." : value || "Unbound"}</span>
      </button>
    </div>
  );
}
