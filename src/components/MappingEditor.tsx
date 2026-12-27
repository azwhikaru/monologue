import React, { useEffect, useState } from "react";
import { X, Radio, Keyboard, Volume2, Mouse, Mic, AppWindow, Globe, Terminal } from "lucide-react";
import type {
  ButtonMapping,
  ImeHotkeyMode,
  LongPressBehavior,
  MappingAction,
  MediaAction,
  MouseAction,
  RemoteButton,
  RemoteButtonEvent,
} from "../types";
import { useI18n } from "../i18n";
import { HotkeyRecorder } from "./HotkeyRecorder";

interface MappingEditorProps {
  button: RemoteButton;
  mapping: ButtonMapping;
  lastRawEvent: RemoteButtonEvent | null;
  imeHotkey?: string[] | null;
  imeHotkeyMode: ImeHotkeyMode;
  onChangeImeHotkey: (keys: string[] | null, mode: ImeHotkeyMode) => void;
  onSave: (button: RemoteButton, mapping: ButtonMapping) => void;
  onClose: () => void;
  onLearnModeChange: (enabled: boolean) => void;
}

type ActionTab = MappingAction["type"];

const TAB_DEFS: { id: ActionTab; icon: React.ReactNode }[] = [
  { id: "Passthrough", icon: <Radio className="h-3.5 w-3.5" /> },
  { id: "KeyCombo", icon: <Keyboard className="h-3.5 w-3.5" /> },
  { id: "Media", icon: <Volume2 className="h-3.5 w-3.5" /> },
  { id: "Mouse", icon: <Mouse className="h-3.5 w-3.5" /> },
  { id: "VoiceTrigger", icon: <Mic className="h-3.5 w-3.5" /> },
  { id: "LaunchApp", icon: <AppWindow className="h-3.5 w-3.5" /> },
  { id: "OpenUrl", icon: <Globe className="h-3.5 w-3.5" /> },
  { id: "RunCommand", icon: <Terminal className="h-3.5 w-3.5" /> },
];

const LONG_PRESS_TAB_DEFS = TAB_DEFS.filter(
  (t) => t.id !== "Passthrough" && t.id !== "VoiceTrigger"
);

const MEDIA_KEYS: MediaAction[] = [
  "PlayPause",
  "NextTrack",
  "PrevTrack",
  "Stop",
  "VolumeUp",
  "VolumeDown",
  "VolumeMute",
];

const MOUSE_KEYS: MouseAction[] = [
  "LeftClick",
  "RightClick",
  "MiddleClick",
  "ScrollUp",
  "ScrollDown",
  "MoveUp",
  "MoveDown",
  "MoveLeft",
  "MoveRight",
];

const REPEAT_DELAYS = [250, 350, 500];
const LONG_THRESHOLDS = [300, 450, 650, 1000];

const CURSOR_MOVE_ACTIONS = new Set<MouseAction>([
  "MoveUp",
  "MoveDown",
  "MoveLeft",
  "MoveRight",
]);

function isContinuousAction(action: MappingAction): boolean {
  if (action.type === "VoiceTrigger") return true;
  if (action.type === "Mouse" && CURSOR_MOVE_ACTIONS.has(action.kind)) return true;
  return false;
}

function defaultActionForType(type: ActionTab, current: MappingAction): MappingAction {
  switch (type) {
    case "Passthrough":
      return { type: "Passthrough" };
    case "KeyCombo":
      return current.type === "KeyCombo" ? current : { type: "KeyCombo", keys: [] };
    case "Media":
      return current.type === "Media" ? current : { type: "Media", kind: "PlayPause" };
    case "Mouse":
      return current.type === "Mouse" ? current : { type: "Mouse", kind: "LeftClick" };
    case "VoiceTrigger":
      return current.type === "VoiceTrigger"
        ? current
        : { type: "VoiceTrigger", combo_hotkey: null };
    case "LaunchApp":
      return current.type === "LaunchApp"
        ? current
        : { type: "LaunchApp", path: "", args: "" };
    case "OpenUrl":
      return current.type === "OpenUrl" ? current : { type: "OpenUrl", url: "" };
    case "RunCommand":
      return current.type === "RunCommand" ? current : { type: "RunCommand", command: "" };
  }
}

interface ActionDetailsEditorProps {
  action: MappingAction;
  onChange: (next: MappingAction) => void;
  compact?: boolean;
}

const ActionDetailsEditor: React.FC<ActionDetailsEditorProps> = ({
  action,
  onChange,
  compact = false,
}) => {
  const { t, mediaLabel, mouseLabel } = useI18n();

  if (action.type === "KeyCombo") {
    return (
      <HotkeyRecorder
        compact={compact}
        value={action.keys}
        placeholder={t.hotkey.clickToRecord}
        onChange={(keys) => onChange({ type: "KeyCombo", keys: keys ?? [] })}
      />
    );
  }

  if (action.type === "Media") {
    return (
      <div className="grid grid-cols-2 gap-1.5">
        {MEDIA_KEYS.map((k) => {
          const active = action.kind === k;
          return (
            <button
              key={k}
              type="button"
              onClick={() => onChange({ type: "Media", kind: k })}
              className={[
                "rounded-xl border px-3 py-2 text-[12.5px] font-medium transition cursor-pointer",
                active
                  ? "border-blue-600 bg-blue-50 text-blue-700 dark:border-blue-500 dark:bg-blue-500/15 dark:text-blue-300"
                  : "border-slate-200 bg-white text-slate-700 hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-800/60 dark:text-slate-200 dark:hover:bg-slate-800",
              ].join(" ")}
            >
              {mediaLabel(k)}
            </button>
          );
        })}
      </div>
    );
  }

  if (action.type === "Mouse") {
    return (
      <div className="grid grid-cols-2 gap-1.5">
        {MOUSE_KEYS.map((k) => {
          const active = action.kind === k;
          return (
            <button
              key={k}
              type="button"
              onClick={() => onChange({ type: "Mouse", kind: k })}
              className={[
                "rounded-xl border px-3 py-2 text-[12.5px] font-medium transition cursor-pointer",
                active
                  ? "border-blue-600 bg-blue-50 text-blue-700 dark:border-blue-500 dark:bg-blue-500/15 dark:text-blue-300"
                  : "border-slate-200 bg-white text-slate-700 hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-800/60 dark:text-slate-200 dark:hover:bg-slate-800",
              ].join(" ")}
            >
              {mouseLabel(k)}
            </button>
          );
        })}
      </div>
    );
  }

  if (action.type === "LaunchApp") {
    return (
      <div className="space-y-2.5">
        <input
          type="text"
          value={action.path}
          placeholder="C:\Program Files\...\app.exe"
          onChange={(e) =>
            onChange({
              type: "LaunchApp",
              path: e.target.value,
              args: action.args || "",
            })
          }
          className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2.5 text-[13px] text-slate-900 outline-none focus:border-blue-500 focus:bg-white dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100 dark:placeholder:text-slate-500 dark:focus:bg-slate-900"
        />
        <input
          type="text"
          value={action.args || ""}
          placeholder={t.editor.argsPlaceholder}
          onChange={(e) =>
            onChange({
              type: "LaunchApp",
              path: action.path,
              args: e.target.value,
            })
          }
          className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2.5 text-[13px] text-slate-900 outline-none focus:border-blue-500 focus:bg-white dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100 dark:placeholder:text-slate-500 dark:focus:bg-slate-900"
        />
      </div>
    );
  }

  if (action.type === "OpenUrl") {
    return (
      <input
        type="text"
        value={action.url}
        placeholder="https://"
        onChange={(e) => onChange({ type: "OpenUrl", url: e.target.value })}
        className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2.5 text-[13px] text-slate-900 outline-none focus:border-blue-500 focus:bg-white dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100 dark:placeholder:text-slate-500 dark:focus:bg-slate-900"
      />
    );
  }

  if (action.type === "RunCommand") {
    return (
      <input
        type="text"
        value={action.command}
        placeholder={t.editor.commandPlaceholder}
        onChange={(e) => onChange({ type: "RunCommand", command: e.target.value })}
        className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2.5 font-mono text-[12.5px] text-slate-900 outline-none focus:border-blue-500 focus:bg-white dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100 dark:placeholder:text-slate-500 dark:focus:bg-slate-900"
      />
    );
  }

  return null;
};

export const MappingEditor: React.FC<MappingEditorProps> = ({
  button,
  mapping,
  lastRawEvent,
  imeHotkey,
  imeHotkeyMode,
  onChangeImeHotkey,
  onSave,
  onClose,
  onLearnModeChange,
}) => {
  const { t, buttonLabel } = useI18n();
  const [draft, setDraft] = useState<ButtonMapping>(() => ({
    ...mapping,
    long_press: mapping.long_press ?? { mode: "None" },
  }));
  const [capturingRemote, setCapturingRemote] = useState(false);
  const [captureSuccess, setCaptureSuccess] = useState(false);

  const repeatSpeeds = [
    { label: t.editor.speedSlow, intervalMs: 180 },
    { label: t.editor.speedMedium, intervalMs: 90 },
    { label: t.editor.speedFast, intervalMs: 45 },
  ];

  useEffect(() => {
    setDraft({
      ...mapping,
      long_press: mapping.long_press ?? { mode: "None" },
    });
    setCapturingRemote(false);
    setCaptureSuccess(false);
    onLearnModeChange(false);
  }, [button, mapping, onLearnModeChange]);

  // Cleanup learn mode on unmount
  useEffect(() => {
    return () => {
      onLearnModeChange(false);
    };
  }, [onLearnModeChange]);

  // Learn raw button code from physical remote
  useEffect(() => {
    if (!capturingRemote || !lastRawEvent || !lastRawEvent.pressed) return;
    setDraft((prev) => ({
      ...prev,
      custom_hid_usage: [lastRawEvent.raw_usage_page, lastRawEvent.raw_usage_id],
    }));
    setCapturingRemote(false);
    setCaptureSuccess(true);
    onLearnModeChange(false);
    const timer = window.setTimeout(() => setCaptureSuccess(false), 1800);
    return () => window.clearTimeout(timer);
  }, [capturingRemote, lastRawEvent, onLearnModeChange]);

  const switchActionType = (type: ActionTab) => {
    const next = defaultActionForType(type, draft.action);
    setDraft((prev) => ({
      ...prev,
      intercept: type === "Passthrough" ? false : true,
      action: next,
      long_press: isContinuousAction(next)
        ? { mode: "None" }
        : (prev.long_press ?? { mode: "None" }),
    }));
  };

  const updatePrimaryAction = (next: MappingAction) => {
    setDraft((prev) => ({
      ...prev,
      intercept: next.type === "Passthrough" ? prev.intercept : true,
      action: next,
      long_press: isContinuousAction(next)
        ? { mode: "None" }
        : (prev.long_press ?? { mode: "None" }),
    }));
  };

  const longPress: LongPressBehavior = draft.long_press ?? { mode: "None" };

  const switchLongPressMode = (mode: LongPressBehavior["mode"]) => {
    if (mode === "None") {
      setDraft((prev) => ({ ...prev, long_press: { mode: "None" } }));
    } else if (mode === "Repeat") {
      setDraft((prev) => ({
        ...prev,
        long_press:
          prev.long_press?.mode === "Repeat"
            ? prev.long_press
            : { mode: "Repeat", delay_ms: 350, interval_ms: 90 },
      }));
    } else {
      setDraft((prev) => ({
        ...prev,
        long_press:
          prev.long_press?.mode === "Action"
            ? prev.long_press
            : {
                mode: "Action",
                threshold_ms: 450,
                action: { type: "KeyCombo", keys: [] },
              },
      }));
    }
  };

  const toggleCapture = () => {
    const next = !capturingRemote;
    setCapturingRemote(next);
    onLearnModeChange(next);
  };

  const handleSave = () => {
    onSave(button, {
      ...draft,
      long_press: isContinuousAction(draft.action)
        ? { mode: "None" }
        : (draft.long_press ?? { mode: "None" }),
    });
    onClose();
  };

  const showLongPress = !isContinuousAction(draft.action);

  return (
    <div className="fixed inset-y-0 right-0 z-40 flex w-[340px] flex-col border-l border-slate-200 bg-white shadow-2xl shadow-slate-900/10 dark:border-slate-800 dark:bg-slate-900 dark:shadow-black/50">
      {/* Header */}
      <div className="flex items-center justify-between border-b border-slate-100 px-5 py-4 dark:border-slate-800">
        <div className="flex items-center gap-2.5">
          <span className="h-2.5 w-2.5 rounded-full bg-blue-600 dark:bg-blue-500" />
          <h2 className="text-[15px] font-semibold text-slate-900 dark:text-slate-100">
            {buttonLabel(button)}
          </h2>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="rounded-lg p-1.5 text-slate-400 transition hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200 cursor-pointer"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      {/* Body */}
      <div className="flex-1 space-y-5 overflow-y-auto px-5 py-5">
        {/* Action Type Grid */}
        <div className="grid grid-cols-4 gap-1.5">
          {TAB_DEFS.map((tab) => {
            const active = draft.action.type === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => switchActionType(tab.id)}
                className={[
                  "flex flex-col items-center justify-center gap-1 rounded-xl border py-2.5 text-[11.5px] font-medium transition cursor-pointer",
                  active
                    ? "border-slate-900 bg-slate-900 text-white dark:border-slate-100 dark:bg-slate-100 dark:text-slate-900"
                    : "border-slate-200 bg-slate-50/60 text-slate-600 hover:bg-slate-100 dark:border-slate-800 dark:bg-slate-800/60 dark:text-slate-300 dark:hover:bg-slate-800",
                ].join(" ")}
              >
                {tab.icon}
                <span>{t.editor.tabs[tab.id]}</span>
              </button>
            );
          })}
        </div>

        {/* Action Details */}
        {draft.action.type === "VoiceTrigger" ? (
          <div className="space-y-2.5">
            <div className="text-[12px] font-medium text-slate-500 dark:text-slate-400">
              {t.settings.imeHotkey}
            </div>
            <HotkeyRecorder
              value={imeHotkey}
              onChange={(keys) => onChangeImeHotkey(keys, imeHotkeyMode)}
            />
            <div className="grid grid-cols-2 gap-1 rounded-xl bg-slate-100 p-0.5 dark:bg-slate-800">
              <button
                type="button"
                onClick={() => onChangeImeHotkey(imeHotkey ?? null, "Hold")}
                className={[
                  "rounded-lg py-1.5 text-[12px] font-semibold transition cursor-pointer",
                  imeHotkeyMode === "Hold"
                    ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                    : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
                ].join(" ")}
              >
                {t.settings.imeHold}
              </button>
              <button
                type="button"
                onClick={() => onChangeImeHotkey(imeHotkey ?? null, "Tap")}
                className={[
                  "rounded-lg py-1.5 text-[12px] font-semibold transition cursor-pointer",
                  imeHotkeyMode === "Tap"
                    ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                    : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
                ].join(" ")}
              >
                {t.settings.imeTap}
              </button>
            </div>
          </div>
        ) : (
          <ActionDetailsEditor action={draft.action} onChange={updatePrimaryAction} />
        )}

        {/* Long-press Section */}
        {showLongPress && (
          <div className="space-y-3 border-t border-slate-100 pt-4 dark:border-slate-800">
            <div className="text-[12px] font-medium text-slate-500 dark:text-slate-400">
              {t.editor.longPress}
            </div>
            <div className="grid grid-cols-3 gap-1 rounded-xl bg-slate-100 p-0.5 dark:bg-slate-800">
              {(
                [
                  { mode: "None", label: t.editor.lpOff },
                  { mode: "Repeat", label: t.editor.lpRepeat },
                  { mode: "Action", label: t.editor.lpAction },
                ] as { mode: LongPressBehavior["mode"]; label: string }[]
              ).map((opt) => {
                const active = longPress.mode === opt.mode;
                return (
                  <button
                    key={opt.mode}
                    type="button"
                    onClick={() => switchLongPressMode(opt.mode)}
                    className={[
                      "rounded-lg py-1.5 text-[12px] font-semibold transition cursor-pointer",
                      active
                        ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                        : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
                    ].join(" ")}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>

            {longPress.mode === "Repeat" && (
              <div className="space-y-2.5">
                <div className="flex items-center justify-between gap-3">
                  <span className="shrink-0 text-[12px] font-medium text-slate-500 dark:text-slate-400">
                    {t.editor.speed}
                  </span>
                  <div className="grid flex-1 grid-cols-3 gap-1 rounded-xl bg-slate-100 p-0.5 dark:bg-slate-800">
                    {repeatSpeeds.map((opt) => {
                      const active = longPress.interval_ms === opt.intervalMs;
                      return (
                        <button
                          key={opt.intervalMs}
                          type="button"
                          onClick={() =>
                            setDraft((p) => ({
                              ...p,
                              long_press: {
                                mode: "Repeat",
                                delay_ms: longPress.delay_ms,
                                interval_ms: opt.intervalMs,
                              },
                            }))
                          }
                          className={[
                            "rounded-lg py-1 text-[11.5px] font-semibold transition cursor-pointer",
                            active
                              ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                              : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
                          ].join(" ")}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="flex items-center justify-between gap-3">
                  <span className="shrink-0 text-[12px] font-medium text-slate-500 dark:text-slate-400">
                    {t.editor.delay}
                  </span>
                  <div className="grid flex-1 grid-cols-3 gap-1 rounded-xl bg-slate-100 p-0.5 dark:bg-slate-800">
                    {REPEAT_DELAYS.map((ms) => {
                      const active = longPress.delay_ms === ms;
                      return (
                        <button
                          key={ms}
                          type="button"
                          onClick={() =>
                            setDraft((p) => ({
                              ...p,
                              long_press: {
                                mode: "Repeat",
                                delay_ms: ms,
                                interval_ms: longPress.interval_ms,
                              },
                            }))
                          }
                          className={[
                            "rounded-lg py-1 text-[11.5px] font-semibold tabular-nums transition cursor-pointer",
                            active
                              ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                              : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
                          ].join(" ")}
                        >
                          {ms}ms
                        </button>
                      );
                    })}
                  </div>
                </div>
              </div>
            )}

            {longPress.mode === "Action" && (
              <div className="space-y-3">
                <div className="flex items-center justify-between gap-3">
                  <span className="shrink-0 text-[12px] font-medium text-slate-500 dark:text-slate-400">
                    {t.editor.duration}
                  </span>
                  <div className="grid flex-1 grid-cols-4 gap-1 rounded-xl bg-slate-100 p-0.5 dark:bg-slate-800">
                    {LONG_THRESHOLDS.map((ms) => {
                      const active = longPress.threshold_ms === ms;
                      return (
                        <button
                          key={ms}
                          type="button"
                          onClick={() =>
                            setDraft((p) => ({
                              ...p,
                              long_press: {
                                mode: "Action",
                                threshold_ms: ms,
                                action: longPress.action,
                              },
                            }))
                          }
                          className={[
                            "rounded-lg py-1 text-[11px] font-semibold tabular-nums transition cursor-pointer",
                            active
                              ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                              : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
                          ].join(" ")}
                        >
                          {ms}ms
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="grid grid-cols-3 gap-1.5">
                  {LONG_PRESS_TAB_DEFS.map((tab) => {
                    const active = longPress.action.type === tab.id;
                    return (
                      <button
                        key={tab.id}
                        type="button"
                        onClick={() =>
                          setDraft((p) => ({
                            ...p,
                            long_press: {
                              mode: "Action",
                              threshold_ms: longPress.threshold_ms,
                              action: defaultActionForType(tab.id, longPress.action),
                            },
                          }))
                        }
                        className={[
                          "flex items-center justify-center gap-1.5 rounded-xl border py-2 text-[11.5px] font-medium transition cursor-pointer",
                          active
                            ? "border-slate-900 bg-slate-900 text-white dark:border-slate-100 dark:bg-slate-100 dark:text-slate-900"
                            : "border-slate-200 bg-slate-50/60 text-slate-600 hover:bg-slate-100 dark:border-slate-800 dark:bg-slate-800/60 dark:text-slate-300 dark:hover:bg-slate-800",
                        ].join(" ")}
                      >
                        {tab.icon}
                        <span>{t.editor.tabs[tab.id]}</span>
                      </button>
                    );
                  })}
                </div>

                <ActionDetailsEditor
                  action={longPress.action}
                  onChange={(nextAction) =>
                    setDraft((p) => ({
                      ...p,
                      long_press: {
                        mode: "Action",
                        threshold_ms: longPress.threshold_ms,
                        action: nextAction,
                      },
                    }))
                  }
                />
              </div>
            )}
          </div>
        )}

        {/* Intercept Toggle */}
        <label className="flex cursor-pointer items-center justify-between rounded-xl border border-slate-200 px-3.5 py-2.5 dark:border-slate-800 dark:bg-slate-800/40">
          <span className="text-[13px] font-medium text-slate-700 dark:text-slate-200">
            {t.editor.interceptOriginal}
          </span>
          <input
            type="checkbox"
            checked={draft.intercept}
            onChange={(e) => setDraft((p) => ({ ...p, intercept: e.target.checked }))}
            className="h-4 w-4 accent-blue-600"
          />
        </label>

        {/* Re-learn button trigger */}
        <div className="pt-2 border-t border-slate-100 dark:border-slate-800">
          <div className="flex items-center justify-between gap-2">
            <button
              type="button"
              onClick={toggleCapture}
              className={[
                "flex-1 rounded-xl border px-3 py-2 text-[12.5px] font-medium transition cursor-pointer",
                captureSuccess
                  ? "border-emerald-300 bg-emerald-50 text-emerald-700 dark:border-emerald-700 dark:bg-emerald-950/60 dark:text-emerald-300"
                  : capturingRemote
                    ? "border-blue-500 bg-blue-50 text-blue-700 dark:border-blue-400 dark:bg-blue-500/15 dark:text-blue-300"
                    : "border-slate-200 bg-white text-slate-600 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300 dark:hover:bg-slate-700",
              ].join(" ")}
            >
              {captureSuccess
                ? t.editor.buttonUpdated
                : capturingRemote
                  ? t.editor.pressRemoteButton
                  : t.editor.relearnButton}
            </button>
            {draft.custom_hid_usage && (
              <button
                type="button"
                onClick={() => setDraft((p) => ({ ...p, custom_hid_usage: null }))}
                className="rounded-xl border border-slate-200 px-3 py-2 text-[12px] text-slate-500 hover:bg-slate-50 dark:border-slate-700 dark:text-slate-400 dark:hover:bg-slate-800 cursor-pointer"
              >
                {t.common.reset}
              </button>
            )}
          </div>
        </div>
      </div>

      {/* Footer */}
      <div className="flex items-center gap-2 border-t border-slate-100 px-5 py-3.5 dark:border-slate-800">
        <button
          type="button"
          onClick={onClose}
          className="flex-1 rounded-xl border border-slate-200 py-2.5 text-[13px] font-medium text-slate-700 transition hover:bg-slate-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800 cursor-pointer"
        >
          {t.common.cancel}
        </button>
        <button
          type="button"
          onClick={handleSave}
          className="flex-1 rounded-xl bg-slate-900 py-2.5 text-[13px] font-semibold text-white transition hover:bg-slate-800 dark:bg-slate-100 dark:text-slate-900 dark:hover:bg-white cursor-pointer"
        >
          {t.common.save}
        </button>
      </div>
    </div>
  );
};
