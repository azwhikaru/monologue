import type { MappingAction, MediaAction, MouseAction, RemoteButton } from "../types";

export const BUTTON_LABELS: Record<RemoteButton, string> = {
  Up: "方向上",
  Down: "方向下",
  Left: "方向左",
  Right: "方向右",
  Select: "确认",
  Back: "返回",
  Voice: "语音",
  Home: "主页",
  Mute: "静音",
  YouTube: "YouTube",
  Netflix: "Netflix",
  Power: "电源",
  Input: "信号源",
  VolumeUp: "音量 +",
  VolumeDown: "音量 -",
};

export const MEDIA_LABELS: Record<MediaAction, string> = {
  PlayPause: "播放 / 暂停",
  NextTrack: "下一曲",
  PrevTrack: "上一曲",
  Stop: "停止",
  VolumeUp: "音量 +",
  VolumeDown: "音量 -",
  VolumeMute: "静音",
};

export const MOUSE_LABELS: Record<MouseAction, string> = {
  LeftClick: "左键点击",
  RightClick: "右键点击",
  MiddleClick: "中键点击",
  ScrollUp: "向上滚动",
  ScrollDown: "向下滚动",
  MoveUp: "光标上移",
  MoveDown: "光标下移",
  MoveLeft: "光标左移",
  MoveRight: "光标右移",
};

export function summarizeAction(action: MappingAction): string {
  switch (action.type) {
    case "Passthrough":
      return "默认";
    case "VoiceTrigger":
      return action.combo_hotkey && action.combo_hotkey.length > 0
        ? `语音 + ${action.combo_hotkey.join("+")}`
        : "语音输入";
    case "KeyCombo":
      return action.keys.length > 0 ? formatHotkey(action.keys) : "未设置";
    case "Media":
      return MEDIA_LABELS[action.kind];
    case "Mouse":
      return MOUSE_LABELS[action.kind];
    case "LaunchApp": {
      if (!action.path) return "启动程序";
      const parts = action.path.split(/[\\/]/);
      return parts[parts.length - 1] || action.path;
    }
    case "OpenUrl":
      try {
        return new URL(action.url).hostname || "打开网址";
      } catch {
        return action.url || "打开网址";
      }
    case "RunCommand":
      return action.command ? action.command.slice(0, 16) : "执行命令";
  }
}

export function formatAudioDeviceLabel(name?: string | null): string {
  if (!name) return "未检测到";
  const lower = name.toLowerCase();
  if (lower.includes("steam streaming microphone")) {
    return "Steam Streaming Mic";
  }
  if (lower.includes("cable input") || lower.includes("vb-audio")) {
    return "VB-CABLE";
  }
  return name.length > 26 ? name.slice(0, 24) + "…" : name;
}

const KEY_DISPLAY_LABELS: Record<string, string> = {
  LCtrl: "左 Ctrl",
  RCtrl: "右 Ctrl",
  Ctrl: "Ctrl",
  LShift: "左 Shift",
  RShift: "右 Shift",
  Shift: "Shift",
  LAlt: "左 Alt",
  RAlt: "右 Alt",
  Alt: "Alt",
  LWin: "左 Win",
  RWin: "右 Win",
  Win: "Win",
  CapsLock: "CapsLock",
  Space: "Space",
  Backquote: "`",
  Enter: "Enter",
  Escape: "Esc",
  Tab: "Tab",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  PrintScreen: "PrtSc",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
};

export function formatHotkey(keys?: string[] | null): string {
  if (!keys || keys.length === 0) return "";
  return keys.map((k) => KEY_DISPLAY_LABELS[k] ?? k).join(" + ");
}

const CODE_TO_MODIFIER: Record<string, string> = {
  ControlLeft: "LCtrl",
  ControlRight: "RCtrl",
  ShiftLeft: "LShift",
  ShiftRight: "RShift",
  AltLeft: "LAlt",
  AltRight: "RAlt",
  MetaLeft: "LWin",
  MetaRight: "RWin",
};

const CODE_TO_SPECIAL: Record<string, string> = {
  CapsLock: "CapsLock",
  Space: "Space",
  Backquote: "`",
  Enter: "Enter",
  Escape: "Escape",
  Tab: "Tab",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  PrintScreen: "PrintScreen",
  ArrowUp: "ArrowUp",
  ArrowDown: "ArrowDown",
  ArrowLeft: "ArrowLeft",
  ArrowRight: "ArrowRight",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
};

export function eventCodeToKeyToken(
  e: KeyboardEvent
): { token: string; isModifier: boolean } | null {
  const mod = CODE_TO_MODIFIER[e.code];
  if (mod) return { token: mod, isModifier: true };

  if (CODE_TO_SPECIAL[e.code]) {
    return { token: CODE_TO_SPECIAL[e.code], isModifier: false };
  }
  if (/^F([1-9]|1[0-2])$/.test(e.code)) {
    return { token: e.code, isModifier: false };
  }
  if (/^Key[A-Z]$/.test(e.code)) {
    return { token: e.code.slice(3), isModifier: false };
  }
  if (/^Digit[0-9]$/.test(e.code)) {
    return { token: e.code.slice(5), isModifier: false };
  }
  if (e.key.length === 1 && e.key !== " ") {
    return { token: e.key.toUpperCase(), isModifier: false };
  }
  return null;
}
