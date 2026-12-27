import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Plus, X } from "lucide-react";
import { eventCodeToKeyToken } from "../utils/labels";
import { useI18n } from "../i18n";

interface HotkeyRecordEvent {
  token: string;
  is_modifier: boolean;
  pressed: boolean;
}

interface HotkeyRecorderProps {
  value?: string[] | null;
  onChange: (keys: string[] | null) => void;
  placeholder?: string;
  compact?: boolean;
}

const MODIFIER_TOKENS = new Set([
  "LCtrl",
  "RCtrl",
  "Ctrl",
  "LShift",
  "RShift",
  "Shift",
  "LAlt",
  "RAlt",
  "Alt",
  "LWin",
  "RWin",
  "Win",
]);

const QUICK_MODIFIERS: { label: string; token: string; group: string[] }[] = [
  { label: "Win", token: "LWin", group: ["LWin", "RWin", "Win"] },
  { label: "Ctrl", token: "LCtrl", group: ["LCtrl", "RCtrl", "Ctrl"] },
  { label: "Alt", token: "LAlt", group: ["LAlt", "RAlt", "Alt"] },
  { label: "Shift", token: "LShift", group: ["LShift", "RShift", "Shift"] },
];

function mergeComboKeys(base: string[], added: string[]): string[] {
  const seen = new Set<string>();
  const mods: string[] = [];
  const mains: string[] = [];
  for (const key of [...base, ...added]) {
    if (!key || seen.has(key)) continue;
    seen.add(key);
    if (MODIFIER_TOKENS.has(key)) mods.push(key);
    else mains.push(key);
  }
  return [...mods, ...mains];
}

export const HotkeyRecorder: React.FC<HotkeyRecorderProps> = ({
  value,
  onChange,
  placeholder,
  compact = false,
}) => {
  const { t, formatHotkey } = useI18n();
  const [recordMode, setRecordMode] = useState<"replace" | "append" | null>(null);
  const recording = recordMode !== null;
  const [preview, setPreview] = useState<string[]>([]);
  const heldModsRef = useRef<string[]>([]);
  const peakModsRef = useRef<string[]>([]);
  const committedRef = useRef(false);
  const lastEdgeRef = useRef<{ token: string; pressed: boolean; at: number } | null>(null);
  const blurTimerRef = useRef<number | null>(null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  const valueRef = useRef(value);
  valueRef.current = value;
  const recordModeRef = useRef(recordMode);
  recordModeRef.current = recordMode;

  useEffect(() => {
    if (!recording) {
      if (blurTimerRef.current != null) {
        window.clearTimeout(blurTimerRef.current);
        blurTimerRef.current = null;
      }
      heldModsRef.current = [];
      peakModsRef.current = [];
      committedRef.current = false;
      lastEdgeRef.current = null;
      setPreview([]);
      return;
    }

    const clearBlurTimer = () => {
      if (blurTimerRef.current != null) {
        window.clearTimeout(blurTimerRef.current);
        blurTimerRef.current = null;
      }
    };

    const commitCombo = (combo: string[]) => {
      clearBlurTimer();
      committedRef.current = true;
      const finalCombo =
        recordModeRef.current === "append"
          ? mergeComboKeys(valueRef.current ?? [], combo)
          : combo;
      onChangeRef.current(finalCombo);
      setRecordMode(null);
    };

    const handleKeyEdge = (token: string, isModifier: boolean, pressed: boolean) => {
      const now = performance.now();
      const last = lastEdgeRef.current;
      if (last && last.token === token && last.pressed === pressed && now - last.at < 40) {
        return;
      }
      lastEdgeRef.current = { token, pressed, at: now };

      if (pressed) {
        if (token === "Escape" && heldModsRef.current.length === 0) {
          clearBlurTimer();
          setRecordMode(null);
          return;
        }

        if (isModifier) {
          if (!heldModsRef.current.includes(token)) {
            heldModsRef.current = [...heldModsRef.current, token];
          }
          if (heldModsRef.current.length >= peakModsRef.current.length) {
            peakModsRef.current = [...heldModsRef.current];
          }
          setPreview([...heldModsRef.current]);
          return;
        }

        commitCombo([...heldModsRef.current, token]);
        return;
      }

      if (!isModifier) return;

      if (!committedRef.current && peakModsRef.current.length > 0) {
        commitCombo([...peakModsRef.current]);
        return;
      }

      heldModsRef.current = heldModsRef.current.filter((m) => m !== token);
      setPreview([...heldModsRef.current]);
    };

    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;

      const parsed = eventCodeToKeyToken(e);
      if (!parsed) return;
      handleKeyEdge(parsed.token, parsed.isModifier, true);
    };

    const onKeyUp = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      const parsed = eventCodeToKeyToken(e);
      if (!parsed) return;
      handleKeyEdge(parsed.token, parsed.isModifier, false);
    };

    const onBlur = () => {
      clearBlurTimer();
      const delay = heldModsRef.current.length > 0 ? 250 : 120;
      blurTimerRef.current = window.setTimeout(() => {
        blurTimerRef.current = null;
        setRecordMode(null);
      }, delay);
    };

    let cancelled = false;
    let unlistenFn: (() => void) | null = null;

    (async () => {
      try {
        const unlisten = await listen<HotkeyRecordEvent>("hotkey-record-key", (e) => {
          const ev = e.payload;
          handleKeyEdge(ev.token, ev.is_modifier, ev.pressed);
        });
        if (cancelled) {
          unlisten();
          return;
        }
        unlistenFn = unlisten;

        await invoke<boolean>("set_hotkey_recording", { enabled: true });
        if (cancelled) {
          invoke("set_hotkey_recording", { enabled: false }).catch(() => {});
          unlisten();
          unlistenFn = null;
        }
      } catch {
        // Fall back to DOM key listeners
      }
    })();

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("blur", onBlur);
    return () => {
      cancelled = true;
      clearBlurTimer();
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("blur", onBlur);
      if (unlistenFn) unlistenFn();
      invoke("set_hotkey_recording", { enabled: false }).catch(() => {});
    };
  }, [recording]);

  const toggleModifier = (token: string, group: string[]) => {
    setRecordMode(null);
    const current = value ?? [];
    const hasAny = current.some((k) => group.includes(k));
    if (hasAny) {
      const next = current.filter((k) => !group.includes(k));
      onChange(next.length > 0 ? next : null);
    } else {
      onChange(mergeComboKeys(current, [token]));
    }
  };

  const display =
    recordMode === "append" && value && value.length > 0
      ? `${formatHotkey(value)} + ${preview.length > 0 ? `${formatHotkey(preview)} ...` : "..."}`
      : recordMode === "replace"
        ? preview.length > 0
          ? `${formatHotkey(preview)} ...`
          : t.hotkey.pressKey
        : value && value.length > 0
          ? formatHotkey(value)
          : (placeholder ?? t.hotkey.clickToSet);

  const iconBtnSize = compact ? "h-9 w-9" : "h-11 w-11";

  return (
    <div className="space-y-2">
      <div className="flex items-center gap-1.5">
        <button
          type="button"
          onClick={() => setRecordMode((m) => (m ? null : "replace"))}
          className={[
            "flex flex-1 items-center justify-center rounded-xl border font-medium transition cursor-pointer",
            compact ? "h-9 px-2.5 text-[12px]" : "h-11 px-3 text-[13px]",
            recording
              ? "border-blue-500 bg-blue-50 text-blue-700 ring-2 ring-blue-500/20 dark:border-blue-400 dark:bg-blue-500/15 dark:text-blue-300"
              : value && value.length > 0
                ? "border-slate-200 bg-slate-50 text-slate-900 hover:border-slate-300 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100 dark:hover:border-slate-600"
                : "border-slate-200 bg-slate-50 text-slate-500 hover:border-slate-300 hover:text-slate-700 dark:border-slate-700 dark:bg-slate-800/70 dark:text-slate-400 dark:hover:border-slate-600 dark:hover:text-slate-200",
          ].join(" ")}
        >
          <span className="truncate">{display}</span>
        </button>
        {value && value.length > 0 && !recording && (
          <>
            <button
              type="button"
              title={t.hotkey.appendKey}
              onClick={() => setRecordMode("append")}
              className={[
                "flex shrink-0 items-center justify-center rounded-xl border border-slate-200 bg-white text-slate-400 transition hover:bg-slate-50 hover:text-slate-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-400 dark:hover:bg-slate-700 dark:hover:text-slate-200 cursor-pointer",
                iconBtnSize,
              ].join(" ")}
            >
              <Plus className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              title={t.hotkey.clear}
              onClick={() => onChange(null)}
              className={[
                "flex shrink-0 items-center justify-center rounded-xl border border-slate-200 bg-white text-slate-400 transition hover:bg-slate-50 hover:text-slate-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-400 dark:hover:bg-slate-700 dark:hover:text-slate-200 cursor-pointer",
                iconBtnSize,
              ].join(" ")}
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </>
        )}
      </div>

      {!compact && (
        <div className="grid grid-cols-4 gap-1.5">
          {QUICK_MODIFIERS.map((mod) => {
            const active = Boolean(value?.some((k) => mod.group.includes(k)));
            return (
              <button
                key={mod.label}
                type="button"
                onClick={() => toggleModifier(mod.token, mod.group)}
                className={[
                  "rounded-lg border py-1.5 text-[11.5px] font-semibold transition cursor-pointer",
                  active
                    ? "border-blue-500 bg-blue-50 text-blue-700 dark:border-blue-400 dark:bg-blue-500/15 dark:text-blue-300"
                    : "border-slate-200 bg-white text-slate-500 hover:border-slate-300 hover:text-slate-800 dark:border-slate-700 dark:bg-slate-800/70 dark:text-slate-400 dark:hover:border-slate-600 dark:hover:text-slate-200",
                ].join(" ")}
              >
                {mod.label}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
};
