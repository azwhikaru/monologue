//! Pure-logic Android TV Voice over BLE (ATVV) protocol state machine.
//! Completely platform-independent so Windows, macOS, and Linux share identical logic.

use std::time::{Duration, Instant};

use crate::audio::adpcm::AdpcmMode;
use crate::config::VoiceMode;

pub const ATVV_SERVICE_UUID: &str = "ab5e0001-5a21-4f05-bc7d-af01f617b664";
pub const ATVV_CHAR_TX_UUID: &str = "ab5e0002-5a21-4f05-bc7d-af01f617b664";
pub const ATVV_CHAR_RX_UUID: &str = "ab5e0003-5a21-4f05-bc7d-af01f617b664";
pub const ATVV_CHAR_CTL_UUID: &str = "ab5e0004-5a21-4f05-bc7d-af01f617b664";

pub const BATTERY_SERVICE_UUID: &str = "0000180f-0000-1000-8000-00805f9b34fb";
pub const BATTERY_LEVEL_CHAR_UUID: &str = "00002a19-0000-1000-8000-00805f9b34fb";

// ATVV Control Opcodes (Remote -> Host on CTL)
pub const CTL_AUDIO_STOP: u8 = 0x00;
pub const CTL_AUDIO_START: u8 = 0x04;
pub const CTL_START_SEARCH: u8 = 0x08;
pub const CTL_AUDIO_SYNC: u8 = 0x0A;
pub const CTL_CAPS_RESP: u8 = 0x0B;

// ATVV Commands (Host -> Remote on TX)
pub const CMD_GET_CAPS: [u8; 5] = [0x0A, 0x01, 0x00, 0x00, 0x03];
pub const CMD_MIC_CLOSE: [u8; 1] = [0x0D];

pub fn cmd_mic_open(mode: u8) -> [u8; 2] {
    [0x0C, mode]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtvvDirective {
    None,
    SendCommand(Vec<u8>),
    MicOpened,
    MicClosed,
    SendAndOpen(Vec<u8>),
    SendAndClose(Vec<u8>),
}

#[derive(Debug, Clone)]
pub struct AtvvStateMachine {
    pub voice_mode: VoiceMode,
    pub mic_active: bool,
    pub hands_free_active: bool,
    pub sample_rate: u32,
    pub adpcm_mode: AdpcmMode,
    pub atvv_version_major: u8,
    pub atvv_version_minor: u8,
    pub max_handsfree_secs: u64,
    session_started_at: Option<Instant>,
    open_codec_byte: u8,
}

impl AtvvStateMachine {
    pub fn new(voice_mode: VoiceMode, max_handsfree_secs: u64) -> Self {
        Self {
            voice_mode,
            mic_active: false,
            hands_free_active: false,
            sample_rate: 16_000,
            adpcm_mode: AdpcmMode::FramedV04,
            atvv_version_major: 0,
            atvv_version_minor: 4,
            max_handsfree_secs,
            session_started_at: None,
            open_codec_byte: 0x01, // ADPCM 16kHz default
        }
    }

    pub fn set_voice_mode(&mut self, mode: VoiceMode) -> AtvvDirective {
        self.voice_mode = mode;
        if mode == VoiceMode::HoldToTalk && self.hands_free_active {
            self.hands_free_active = false;
            self.mic_active = false;
            self.session_started_at = None;
            return AtvvDirective::SendAndClose(CMD_MIC_CLOSE.to_vec());
        }
        AtvvDirective::None
    }

    pub fn on_connected(&mut self) -> Vec<u8> {
        self.mic_active = false;
        self.hands_free_active = false;
        self.session_started_at = None;
        CMD_GET_CAPS.to_vec()
    }

    pub fn on_disconnected(&mut self) {
        self.mic_active = false;
        self.hands_free_active = false;
        self.session_started_at = None;
    }

    pub fn on_voice_button(&mut self, pressed: bool, now: Instant) -> AtvvDirective {
        match self.voice_mode {
            VoiceMode::HoldToTalk => {
                if pressed {
                    self.start_mic(now, false)
                } else if self.mic_active {
                    self.stop_mic()
                } else {
                    AtvvDirective::None
                }
            }
            VoiceMode::HandsFreeToggle => {
                // Only toggle on key-down; ignore key-up
                if !pressed {
                    return AtvvDirective::None;
                }
                if self.hands_free_active || self.mic_active {
                    self.stop_mic()
                } else {
                    self.start_mic(now, true)
                }
            }
        }
    }

    pub fn toggle_manual(&mut self, now: Instant) -> AtvvDirective {
        if self.mic_active || self.hands_free_active {
            self.stop_mic()
        } else {
            let hf = self.voice_mode == VoiceMode::HandsFreeToggle;
            self.start_mic(now, hf)
        }
    }

    pub fn on_ctl_packet(&mut self, data: &[u8], now: Instant) -> AtvvDirective {
        let Some(&opcode) = data.first() else {
            return AtvvDirective::None;
        };
        match opcode {
            CTL_CAPS_RESP => {
                // [0x0B, ver_major, ver_minor, codec_hi, codec_lo, ...]
                if data.len() >= 3 {
                    self.atvv_version_major = data[1];
                    self.atvv_version_minor = data[2];
                    if self.atvv_version_major >= 1 {
                        self.adpcm_mode = AdpcmMode::Headerless;
                        self.sample_rate = 16_000;
                        self.open_codec_byte = 0x00;
                    } else {
                        self.adpcm_mode = AdpcmMode::FramedV04;
                        // Check supported codec bitmask if present
                        if data.len() >= 5 {
                            let codecs = u16::from_be_bytes([data[3], data[4]]);
                            if (codecs & 0x02) != 0 {
                                self.sample_rate = 16_000;
                                self.open_codec_byte = 0x02;
                            } else {
                                self.sample_rate = 8_000;
                                self.open_codec_byte = 0x01;
                            }
                        }
                    }
                }
                AtvvDirective::None
            }
            CTL_START_SEARCH => {
                if self.voice_mode == VoiceMode::HandsFreeToggle {
                    if self.hands_free_active {
                        self.stop_mic()
                    } else {
                        self.start_mic(now, true)
                    }
                } else if !self.mic_active {
                    self.start_mic(now, false)
                } else {
                    AtvvDirective::None
                }
            }
            CTL_AUDIO_START => {
                self.mic_active = true;
                if self.session_started_at.is_none() {
                    self.session_started_at = Some(now);
                }
                AtvvDirective::MicOpened
            }
            CTL_AUDIO_STOP => {
                // Ignore spurious/idle AUDIO_STOP packets (e.g., G9N9N REV 0110 sends [00, 02] on button presses)
                if !self.mic_active && !self.hands_free_active {
                    return AtvvDirective::None;
                }
                // In hands-free mode, G9N9N firmware may stop automatically after ~15-30s.
                // Seamlessly reopen the microphone until the user taps Voice again or max duration hits.
                if self.hands_free_active {
                    let within_limit = self
                        .session_started_at
                        .map(|t| now.duration_since(t) < Duration::from_secs(self.max_handsfree_secs))
                        .unwrap_or(false);
                    if within_limit {
                        return AtvvDirective::SendCommand(cmd_mic_open(self.open_codec_byte).to_vec());
                    }
                }
                self.mic_active = false;
                self.hands_free_active = false;
                self.session_started_at = None;
                AtvvDirective::MicClosed
            }
            CTL_AUDIO_SYNC => AtvvDirective::None,
            _ => AtvvDirective::None,
        }
    }

    fn start_mic(&mut self, now: Instant, hands_free: bool) -> AtvvDirective {
        self.mic_active = true;
        self.hands_free_active = hands_free;
        self.session_started_at = Some(now);
        AtvvDirective::SendAndOpen(cmd_mic_open(self.open_codec_byte).to_vec())
    }

    fn stop_mic(&mut self) -> AtvvDirective {
        self.mic_active = false;
        self.hands_free_active = false;
        self.session_started_at = None;
        AtvvDirective::SendAndClose(CMD_MIC_CLOSE.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_to_talk_opens_on_press_and_closes_on_release() {
        let mut sm = AtvvStateMachine::new(VoiceMode::HoldToTalk, 300);
        let t0 = Instant::now();

        let d1 = sm.on_voice_button(true, t0);
        assert!(matches!(d1, AtvvDirective::SendAndOpen(_)));
        assert!(sm.mic_active);
        assert!(!sm.hands_free_active);

        let d2 = sm.on_voice_button(false, t0 + Duration::from_millis(500));
        assert!(matches!(d2, AtvvDirective::SendAndClose(_)));
        assert!(!sm.mic_active);
    }

    #[test]
    fn hands_free_toggles_and_reopens_on_firmware_timeout() {
        let mut sm = AtvvStateMachine::new(VoiceMode::HandsFreeToggle, 60);
        let t0 = Instant::now();

        // First press opens hands-free
        assert!(matches!(sm.on_voice_button(true, t0), AtvvDirective::SendAndOpen(_)));
        assert!(sm.hands_free_active);

        // Release does NOT close
        assert_eq!(sm.on_voice_button(false, t0 + Duration::from_millis(120)), AtvvDirective::None);
        assert!(sm.mic_active);

        // Firmware AUDIO_STOP at 15s -> auto-reopen
        let reopen = sm.on_ctl_packet(&[CTL_AUDIO_STOP], t0 + Duration::from_secs(15));
        assert!(matches!(reopen, AtvvDirective::SendCommand(ref b) if b[0] == 0x0C));
        assert!(sm.hands_free_active);

        // Firmware AUDIO_STOP past max duration (61s) -> close
        let close_timeout = sm.on_ctl_packet(&[CTL_AUDIO_STOP], t0 + Duration::from_secs(61));
        assert_eq!(close_timeout, AtvvDirective::MicClosed);
        assert!(!sm.hands_free_active);
        assert!(!sm.mic_active);

        // Toggle open then second press closes
        assert!(matches!(sm.on_voice_button(true, t0 + Duration::from_secs(70)), AtvvDirective::SendAndOpen(_)));
        assert!(matches!(sm.on_voice_button(true, t0 + Duration::from_secs(75)), AtvvDirective::SendAndClose(_)));
        assert!(!sm.mic_active);
    }

    #[test]
    fn caps_resp_updates_version_and_adpcm_mode() {
        let mut sm = AtvvStateMachine::new(VoiceMode::HoldToTalk, 300);
        sm.on_ctl_packet(&[CTL_CAPS_RESP, 1, 0, 0, 0x03], Instant::now());
        assert_eq!(sm.adpcm_mode, AdpcmMode::Headerless);
        assert_eq!(sm.atvv_version_major, 1);
        assert_eq!(sm.sample_rate, 16_000);
    }

    #[test]
    fn audio_stop_when_idle_is_noop() {
        let mut sm = AtvvStateMachine::new(VoiceMode::HoldToTalk, 300);
        assert_eq!(
            sm.on_ctl_packet(&[CTL_AUDIO_STOP, 0x02], Instant::now()),
            AtvvDirective::None
        );
        assert!(!sm.mic_active);
        assert!(!sm.hands_free_active);
    }
}
