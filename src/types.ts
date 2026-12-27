export type RemoteButton =
  | "Up"
  | "Down"
  | "Left"
  | "Right"
  | "Select"
  | "Back"
  | "Voice"
  | "Home"
  | "Mute"
  | "YouTube"
  | "Netflix"
  | "Power"
  | "Input"
  | "VolumeUp"
  | "VolumeDown";

export type VoiceMode = "HoldToTalk" | "HandsFreeToggle";

export type ThemeMode = "System" | "Light" | "Dark";

export type LanguageMode = "Auto" | "ZhCn" | "ZhTw" | "En" | "Ja";

export type UpdateChannel = "Stable" | "Rolling";

export type UpdateStatus = "UpToDate" | "UpdateAvailable" | "NoRelease";

export interface AppBuildInfo {
  version: string;
  git_sha: string;
  channel: string;
  build_time: string;
}

export interface UpdateCheckResult {
  status: UpdateStatus;
  channel: UpdateChannel;
  current_version: string;
  current_sha: string;
  latest_version?: string | null;
  latest_sha?: string | null;
  tag_name?: string | null;
  published_at?: string | null;
  release_url?: string | null;
  download_url?: string | null;
  asset_name?: string | null;
}

export type ImeHotkeyMode = "Hold" | "Tap";

export type InterceptionStatus = "Active" | "PendingReboot" | "NotInstalled";

export type AudioPreference =
  | "Auto"
  | "Steam"
  | "VbCable"
  | { Custom: string };

export type MediaAction =
  | "PlayPause"
  | "NextTrack"
  | "PrevTrack"
  | "Stop"
  | "VolumeUp"
  | "VolumeDown"
  | "VolumeMute";

export type MouseAction =
  | "LeftClick"
  | "RightClick"
  | "MiddleClick"
  | "ScrollUp"
  | "ScrollDown"
  | "MoveUp"
  | "MoveDown"
  | "MoveLeft"
  | "MoveRight";

export type MappingAction =
  | { type: "Passthrough" }
  | { type: "VoiceTrigger"; combo_hotkey?: string[] | null }
  | { type: "KeyCombo"; keys: string[] }
  | { type: "Media"; kind: MediaAction }
  | { type: "Mouse"; kind: MouseAction }
  | { type: "LaunchApp"; path: string; args?: string }
  | { type: "OpenUrl"; url: string }
  | { type: "RunCommand"; command: string };

export type LongPressBehavior =
  | { mode: "None" }
  | { mode: "Repeat"; delay_ms: number; interval_ms: number }
  | { mode: "Action"; threshold_ms: number; action: MappingAction };

export interface ButtonMapping {
  intercept: boolean;
  action: MappingAction;
  custom_hid_usage?: [number, number] | null;
  long_press?: LongPressBehavior;
}

export interface AppConfig {
  wizard_completed: boolean;
  voice_mode: VoiceMode;
  max_handsfree_secs: number;
  play_voice_cues: boolean;
  screen_glow_enabled: boolean;
  voice_enhance: boolean;
  auto_start: boolean;
  silent_start: boolean;
  theme_mode: ThemeMode;
  language: LanguageMode;
  update_channel: UpdateChannel;
  voice_gain: number;
  monitor_enabled: boolean;
  ime_hotkey?: string[] | null;
  ime_hotkey_mode: ImeHotkeyMode;
  audio_preference: AudioPreference;
  last_remote_id?: string | null;
  last_remote_name?: string | null;
  mappings: Record<RemoteButton, ButtonMapping>;
}

export type VirtualMicKind = "Steam" | "VbCable" | "Other";

export interface AudioDeviceInfo {
  id: string;
  name: string;
  kind: VirtualMicKind;
}

export interface VirtualMicStatus {
  recommended_id?: string | null;
  steam_device?: AudioDeviceInfo | null;
  vbcable_device?: AudioDeviceInfo | null;
  active_id?: string | null;
  all_output_devices: AudioDeviceInfo[];
}

export interface DiscoveredRemote {
  id: string;
  name: string;
  address: number;
  paired: boolean;
  rssi?: number | null;
}

export interface RemoteStatus {
  connected: boolean;
  connecting: boolean;
  device_id?: string | null;
  name?: string | null;
  battery?: number | null;
  error?: string | null;
}

export interface VoiceStateEvent {
  active: boolean;
  hands_free: boolean;
  level: number;
}

export interface RemoteButtonEvent {
  button?: RemoteButton | null;
  pressed: boolean;
  raw_usage_page: number;
  raw_usage_id: number;
  intercepted: boolean;
  action_triggered: boolean;
  long_press?: boolean;
}

export interface AppSnapshot {
  config: AppConfig;
  audio: VirtualMicStatus;
  remote: RemoteStatus;
  needs_admin: boolean;
  interception_status: InterceptionStatus;
  build: AppBuildInfo;
}
