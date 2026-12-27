use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::config::{ButtonMapping, LongPressBehavior, MappingAction, MediaAction};

/// All 15 physical buttons on the Google G9N9N Chromecast voice remote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RemoteButton {
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
    Voice,
    Home,
    Mute,
    YouTube,
    Netflix,
    Power,
    Input,
    VolumeUp,
    VolumeDown,
}

impl RemoteButton {
    pub const ALL: [RemoteButton; 15] = [
        RemoteButton::Up,
        RemoteButton::Down,
        RemoteButton::Left,
        RemoteButton::Right,
        RemoteButton::Select,
        RemoteButton::Back,
        RemoteButton::Voice,
        RemoteButton::Home,
        RemoteButton::Mute,
        RemoteButton::YouTube,
        RemoteButton::Netflix,
        RemoteButton::Power,
        RemoteButton::Input,
        RemoteButton::VolumeUp,
        RemoteButton::VolumeDown,
    ];

    /// Default HID Consumer Page (0x0C) usage IDs observed on G9N9N remotes.
    /// Users can also learn/override any button's (usage_page, usage_id) in config.
    pub fn default_consumer_usages(self) -> &'static [u16] {
        match self {
            RemoteButton::Up => &[0x0042],
            RemoteButton::Down => &[0x0043],
            RemoteButton::Left => &[0x0044],
            RemoteButton::Right => &[0x0045],
            RemoteButton::Select => &[0x0041],
            RemoteButton::Back => &[0x0224],
            RemoteButton::Voice => &[0x0221],
            RemoteButton::Home => &[0x0223],
            RemoteButton::Mute => &[0x00E2],
            RemoteButton::VolumeUp => &[0x00E9],
            RemoteButton::VolumeDown => &[0x00EA],
            // Verified G9N9N REV 0110 Consumer Page (0x0C) usages + common variants
            RemoteButton::YouTube => &[0x0077, 0x01A2, 0x0056],
            RemoteButton::Netflix => &[0x0078, 0x019F, 0x01A3, 0x0057],
            RemoteButton::Power => &[0x019E, 0x0030],
            RemoteButton::Input => &[0x0089, 0x0079, 0x01BB, 0x004F, 0x00B8],
        }
    }

    /// Windows Virtual Key codes exclusively emitted by HID Consumer Control (0x0C).
    /// Excludes standard keyboard keys (arrows, Enter) so the user's main keyboard is never affected.
    pub fn consumer_vk_codes(self) -> &'static [u32] {
        match self {
            RemoteButton::Back => &[0xA6],       // VK_BROWSER_BACK
            RemoteButton::Voice => &[0xAA],      // VK_BROWSER_SEARCH
            RemoteButton::Home => &[0xAC],       // VK_BROWSER_HOME
            RemoteButton::Mute => &[0xAD],       // VK_VOLUME_MUTE
            RemoteButton::VolumeDown => &[0xAE], // VK_VOLUME_DOWN
            RemoteButton::VolumeUp => &[0xAF],   // VK_VOLUME_UP
            _ => &[],
        }
    }

    /// Standard Windows Virtual Key codes that may be emitted alongside HID reports.
    pub fn associated_vk_codes(self) -> &'static [u32] {
        match self {
            RemoteButton::Up => &[0x26],         // VK_UP
            RemoteButton::Down => &[0x28],       // VK_DOWN
            RemoteButton::Left => &[0x25],       // VK_LEFT
            RemoteButton::Right => &[0x27],      // VK_RIGHT
            RemoteButton::Select => &[0x0D],     // VK_RETURN
            RemoteButton::Back => &[0xA6, 0x1B], // VK_BROWSER_BACK, VK_ESCAPE
            RemoteButton::Voice => &[0xAA],      // VK_BROWSER_SEARCH
            RemoteButton::Home => &[0xAC],       // VK_BROWSER_HOME
            RemoteButton::Mute => &[0xAD],       // VK_VOLUME_MUTE
            RemoteButton::VolumeUp => &[0xAF],   // VK_VOLUME_UP
            RemoteButton::VolumeDown => &[0xAE], // VK_VOLUME_DOWN
            _ => &[],
        }
    }
}

/// Resolve a raw HID `(usage_page, usage_id)` pair to a `RemoteButton`, checking
/// user-learned overrides first, then falling back to default G9N9N mappings.
pub fn resolve_hid_usage(
    usage_page: u16,
    usage_id: u16,
    mappings: &HashMap<RemoteButton, ButtonMapping>,
) -> Option<RemoteButton> {
    // 1. Learned custom overrides take top priority
    for (btn, mapping) in mappings {
        if mapping.custom_hid_usage == Some((usage_page, usage_id)) {
            return Some(*btn);
        }
    }

    // 2. Standard Consumer Control page (0x0C)
    if usage_page == 0x0C {
        for btn in RemoteButton::ALL {
            if btn.default_consumer_usages().contains(&usage_id) {
                return Some(btn);
            }
        }
    }

    // 3. Generic Desktop Keyboard page (0x07) fallbacks for D-pad / Enter / Esc
    if usage_page == 0x07 {
        return match usage_id {
            0x52 => Some(RemoteButton::Up),
            0x51 => Some(RemoteButton::Down),
            0x50 => Some(RemoteButton::Left),
            0x4F => Some(RemoteButton::Right),
            0x28 | 0x58 => Some(RemoteButton::Select),
            0x29 => Some(RemoteButton::Back),
            0x4A => Some(RemoteButton::Home),
            0x7F => Some(RemoteButton::Mute),
            0x80 => Some(RemoteButton::VolumeUp),
            0x81 => Some(RemoteButton::VolumeDown),
            _ => None,
        };
    }

    None
}

/// Map a Consumer-exclusive VK (`0x80..=0xBF`) to a bit in a 64-bit lock-free mask.
pub fn consumer_vk_bit(vk: u32) -> Option<u64> {
    if (0x80..=0xBF).contains(&vk) {
        Some(1u64 << (vk - 0x80))
    } else {
        None
    }
}

/// Build a lock-free bitmask of Consumer Control VKs that should be intercepted.
pub fn build_consumer_vk_mask(mappings: &HashMap<RemoteButton, ButtonMapping>) -> u64 {
    let mut mask = 0u64;
    for (&btn, mapping) in mappings {
        if mapping.intercept {
            for &vk in btn.consumer_vk_codes() {
                if let Some(bit) = consumer_vk_bit(vk) {
                    mask |= bit;
                }
            }
        }
    }
    mask
}

/// Sensible out-of-the-box button mappings for G9N9N.
pub fn default_mappings() -> HashMap<RemoteButton, ButtonMapping> {
    let mut map = HashMap::new();
    for btn in RemoteButton::ALL {
        let (intercept, action) = match btn {
            RemoteButton::Voice => (true, MappingAction::VoiceTrigger { combo_hotkey: None }),
            RemoteButton::Up => (
                true,
                MappingAction::KeyCombo {
                    keys: vec!["ArrowUp".into()],
                },
            ),
            RemoteButton::Down => (
                true,
                MappingAction::KeyCombo {
                    keys: vec!["ArrowDown".into()],
                },
            ),
            RemoteButton::Left => (
                true,
                MappingAction::KeyCombo {
                    keys: vec!["ArrowLeft".into()],
                },
            ),
            RemoteButton::Right => (
                true,
                MappingAction::KeyCombo {
                    keys: vec!["ArrowRight".into()],
                },
            ),
            RemoteButton::Select => (
                true,
                MappingAction::KeyCombo {
                    keys: vec!["Enter".into()],
                },
            ),
            RemoteButton::Back => (
                true,
                MappingAction::KeyCombo {
                    keys: vec!["Escape".into()],
                },
            ),
            RemoteButton::Home => (
                true,
                MappingAction::KeyCombo {
                    keys: vec!["LWin".into()],
                },
            ),
            RemoteButton::Mute => (
                true,
                MappingAction::Media {
                    kind: MediaAction::VolumeMute,
                },
            ),
            RemoteButton::VolumeUp => (
                true,
                MappingAction::Media {
                    kind: MediaAction::VolumeUp,
                },
            ),
            RemoteButton::VolumeDown => (
                true,
                MappingAction::Media {
                    kind: MediaAction::VolumeDown,
                },
            ),
            RemoteButton::YouTube => (
                true,
                MappingAction::Media {
                    kind: MediaAction::PlayPause,
                },
            ),
            RemoteButton::Netflix => (
                true,
                MappingAction::Media {
                    kind: MediaAction::NextTrack,
                },
            ),
            RemoteButton::Input => (
                true,
                MappingAction::KeyCombo {
                    keys: vec!["LAlt".into(), "Tab".into()],
                },
            ),
            RemoteButton::Power => (true, MappingAction::Passthrough),
        };
        let long_press = match btn {
            RemoteButton::Up
            | RemoteButton::Down
            | RemoteButton::Left
            | RemoteButton::Right => LongPressBehavior::Repeat {
                delay_ms: 350,
                interval_ms: 90,
            },
            RemoteButton::VolumeUp | RemoteButton::VolumeDown => LongPressBehavior::Repeat {
                delay_ms: 300,
                interval_ms: 100,
            },
            _ => LongPressBehavior::None,
        };
        map.insert(
            btn,
            ButtonMapping {
                intercept,
                action,
                custom_hid_usage: None,
                long_press,
            },
        );
    }
    map
}
