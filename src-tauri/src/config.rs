use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::remote::buttons::{default_mappings, RemoteButton};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceMode {
    HoldToTalk,
    HandsFreeToggle,
}

impl Default for VoiceMode {
    fn default() -> Self {
        Self::HoldToTalk
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImeHotkeyMode {
    Hold,
    Tap,
}

impl Default for ImeHotkeyMode {
    fn default() -> Self {
        Self::Hold
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanguageMode {
    Auto,
    ZhCn,
    ZhTw,
    En,
    Ja,
}

impl Default for LanguageMode {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateChannel {
    Stable,
    Rolling,
}

impl Default for UpdateChannel {
    fn default() -> Self {
        Self::Stable
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioPreference {
    Auto,
    Steam,
    VbCable,
    Custom(String),
}

impl Default for AudioPreference {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaAction {
    PlayPause,
    NextTrack,
    PrevTrack,
    Stop,
    VolumeUp,
    VolumeDown,
    VolumeMute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseAction {
    LeftClick,
    RightClick,
    MiddleClick,
    ScrollUp,
    ScrollDown,
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum MappingAction {
    Passthrough,
    VoiceTrigger {
        #[serde(default)]
        combo_hotkey: Option<Vec<String>>,
    },
    KeyCombo {
        keys: Vec<String>,
    },
    Media {
        kind: MediaAction,
    },
    Mouse {
        kind: MouseAction,
    },
    LaunchApp {
        path: String,
        #[serde(default)]
        args: String,
    },
    OpenUrl {
        url: String,
    },
    RunCommand {
        command: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode")]
pub enum LongPressBehavior {
    None,
    Repeat {
        #[serde(default = "default_repeat_delay_ms")]
        delay_ms: u64,
        #[serde(default = "default_repeat_interval_ms")]
        interval_ms: u64,
    },
    Action {
        #[serde(default = "default_long_press_ms")]
        threshold_ms: u64,
        action: MappingAction,
    },
}

impl Default for LongPressBehavior {
    fn default() -> Self {
        Self::None
    }
}

fn default_repeat_delay_ms() -> u64 {
    350
}

fn default_repeat_interval_ms() -> u64 {
    90
}

fn default_long_press_ms() -> u64 {
    450
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonMapping {
    pub intercept: bool,
    pub action: MappingAction,
    #[serde(default)]
    pub custom_hid_usage: Option<(u16, u16)>,
    #[serde(default)]
    pub long_press: LongPressBehavior,
}

pub const CURRENT_CONFIG_VERSION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub config_version: u32,
    #[serde(default)]
    pub wizard_completed: bool,
    #[serde(default)]
    pub voice_mode: VoiceMode,
    #[serde(default = "default_max_handsfree")]
    pub max_handsfree_secs: u64,
    #[serde(default = "default_true")]
    pub play_voice_cues: bool,
    #[serde(default = "default_true")]
    pub screen_glow_enabled: bool,
    #[serde(default = "default_true")]
    pub voice_enhance: bool,
    #[serde(default)]
    pub auto_start: bool,
    #[serde(default)]
    pub silent_start: bool,
    #[serde(default)]
    pub theme_mode: ThemeMode,
    #[serde(default)]
    pub language: LanguageMode,
    #[serde(default)]
    pub update_channel: UpdateChannel,
    #[serde(default = "default_voice_gain")]
    pub voice_gain: f32,
    #[serde(default)]
    pub monitor_enabled: bool,
    #[serde(default)]
    pub ime_hotkey: Option<Vec<String>>,
    #[serde(default)]
    pub ime_hotkey_mode: ImeHotkeyMode,
    #[serde(default)]
    pub audio_preference: AudioPreference,
    #[serde(default)]
    pub last_remote_id: Option<String>,
    #[serde(default)]
    pub last_remote_name: Option<String>,
    #[serde(default = "default_mappings")]
    pub mappings: HashMap<RemoteButton, ButtonMapping>,
}

fn default_max_handsfree() -> u64 {
    300
}

fn default_true() -> bool {
    true
}

fn default_voice_gain() -> f32 {
    1.0
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: CURRENT_CONFIG_VERSION,
            wizard_completed: false,
            voice_mode: VoiceMode::HoldToTalk,
            max_handsfree_secs: default_max_handsfree(),
            play_voice_cues: true,
            screen_glow_enabled: true,
            voice_enhance: true,
            auto_start: false,
            silent_start: false,
            theme_mode: ThemeMode::System,
            language: LanguageMode::Auto,
            update_channel: UpdateChannel::Stable,
            voice_gain: default_voice_gain(),
            monitor_enabled: false,
            ime_hotkey: None,
            ime_hotkey_mode: ImeHotkeyMode::Hold,
            audio_preference: AudioPreference::Auto,
            last_remote_id: None,
            last_remote_name: None,
            mappings: default_mappings(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("monologue").join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        match fs::read_to_string(&path) {
            Ok(content) => match serde_json::from_str::<AppConfig>(&content) {
                Ok(mut cfg) => {
                    // Ensure any newly added buttons exist in the mapping table
                    let defaults = default_mappings();
                    let mut migrated = false;
                    if cfg.config_version < CURRENT_CONFIG_VERSION {
                        for (btn, def_map) in defaults {
                            match cfg.mappings.get_mut(&btn) {
                                None => {
                                    cfg.mappings.insert(btn, def_map);
                                }
                                Some(existing) => {
                                    if matches!(existing.action, MappingAction::Passthrough)
                                        && existing.custom_hid_usage.is_none()
                                        && !matches!(def_map.action, MappingAction::Passthrough)
                                    {
                                        *existing = def_map;
                                    }
                                }
                            }
                        }
                        cfg.config_version = CURRENT_CONFIG_VERSION;
                        migrated = true;
                    } else {
                        for (btn, def_map) in defaults {
                            cfg.mappings.entry(btn).or_insert(def_map);
                        }
                    }
                    cfg.voice_gain = cfg.voice_gain.clamp(0.5, 4.0);
                    if cfg.ime_hotkey.is_none() {
                        if let Some(voice_map) = cfg.mappings.get(&RemoteButton::Voice) {
                            if let MappingAction::VoiceTrigger {
                                combo_hotkey: Some(keys),
                            } = &voice_map.action
                            {
                                if !keys.is_empty() {
                                    cfg.ime_hotkey = Some(keys.clone());
                                }
                            }
                        }
                    }
                    if migrated {
                        let _ = cfg.save();
                    }
                    cfg
                }
                Err(err) => {
                    log::warn!("Invalid config file ({err}), falling back to defaults");
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip() {
        let mut cfg = AppConfig::default();
        cfg.wizard_completed = true;
        cfg.voice_mode = VoiceMode::HandsFreeToggle;
        cfg.screen_glow_enabled = false;
        cfg.voice_enhance = false;
        cfg.auto_start = true;
        cfg.silent_start = true;
        cfg.theme_mode = ThemeMode::Dark;
        cfg.language = LanguageMode::Ja;
        cfg.update_channel = UpdateChannel::Rolling;
        cfg.voice_gain = 1.8;
        cfg.monitor_enabled = true;
        cfg.ime_hotkey = Some(vec!["RAlt".into()]);
        cfg.ime_hotkey_mode = ImeHotkeyMode::Tap;
        cfg.audio_preference = AudioPreference::VbCable;
        cfg.mappings.insert(
            RemoteButton::Up,
            ButtonMapping {
                intercept: true,
                action: MappingAction::Mouse {
                    kind: MouseAction::MoveUp,
                },
                custom_hid_usage: None,
                long_press: LongPressBehavior::None,
            },
        );
        cfg.mappings.insert(
            RemoteButton::Netflix,
            ButtonMapping {
                intercept: true,
                action: MappingAction::KeyCombo {
                    keys: vec!["Ctrl".into(), "Alt".into(), "N".into()],
                },
                custom_hid_usage: Some((0x0C, 0x0078)),
                long_press: LongPressBehavior::Action {
                    threshold_ms: 500,
                    action: MappingAction::Media {
                        kind: MediaAction::PrevTrack,
                    },
                },
            },
        );
        cfg.mappings.insert(
            RemoteButton::VolumeUp,
            ButtonMapping {
                intercept: true,
                action: MappingAction::Media {
                    kind: MediaAction::VolumeUp,
                },
                custom_hid_usage: None,
                long_press: LongPressBehavior::Repeat {
                    delay_ms: 300,
                    interval_ms: 80,
                },
            },
        );

        let serialized = serde_json::to_string(&cfg).expect("serialize");
        let deserialized: AppConfig = serde_json::from_str(&serialized).expect("deserialize");
        assert!(deserialized.wizard_completed);
        assert_eq!(deserialized.voice_mode, VoiceMode::HandsFreeToggle);
        assert!(!deserialized.screen_glow_enabled);
        assert!(!deserialized.voice_enhance);
        assert!(deserialized.auto_start);
        assert!(deserialized.silent_start);
        assert_eq!(
            deserialized.mappings.get(&RemoteButton::Up).unwrap().action,
            MappingAction::Mouse {
                kind: MouseAction::MoveUp
            }
        );
        assert_eq!(
            deserialized.mappings.get(&RemoteButton::Up).unwrap().long_press,
            LongPressBehavior::None
        );
        assert_eq!(
            deserialized.mappings.get(&RemoteButton::Netflix).unwrap().long_press,
            LongPressBehavior::Action {
                threshold_ms: 500,
                action: MappingAction::Media {
                    kind: MediaAction::PrevTrack,
                },
            }
        );
        assert_eq!(
            deserialized.mappings.get(&RemoteButton::VolumeUp).unwrap().long_press,
            LongPressBehavior::Repeat {
                delay_ms: 300,
                interval_ms: 80,
            }
        );

        // Legacy ButtonMapping JSON without `long_press` field defaults to None
        let legacy_json = r#"{"intercept":true,"action":{"type":"Passthrough"},"custom_hid_usage":null}"#;
        let legacy: ButtonMapping = serde_json::from_str(legacy_json).expect("legacy");
        assert_eq!(legacy.long_press, LongPressBehavior::None);
        assert_eq!(deserialized.theme_mode, ThemeMode::Dark);
        assert_eq!(deserialized.language, LanguageMode::Ja);
        assert_eq!(deserialized.update_channel, UpdateChannel::Rolling);
        assert!((deserialized.voice_gain - 1.8).abs() < 0.001);
        assert!(deserialized.monitor_enabled);
        assert_eq!(deserialized.ime_hotkey, Some(vec!["RAlt".into()]));
        assert_eq!(deserialized.ime_hotkey_mode, ImeHotkeyMode::Tap);
        assert_eq!(deserialized.audio_preference, AudioPreference::VbCable);
        assert_eq!(
            deserialized.mappings.get(&RemoteButton::Netflix).unwrap().custom_hid_usage,
            Some((0x0C, 0x0078))
        );
    }
}
