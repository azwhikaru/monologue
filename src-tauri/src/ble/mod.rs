pub mod atvv;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(not(target_os = "windows"))]
pub mod stub;

use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::audio::sink::{MonitorSink, VirtualMicSink};
use crate::config::{ImeHotkeyMode, VoiceMode};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredRemote {
    pub id: String,
    pub name: String,
    pub address: u64,
    pub paired: bool,
    pub rssi: Option<i16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteStatus {
    pub connected: bool,
    pub connecting: bool,
    pub device_id: Option<String>,
    pub name: Option<String>,
    pub battery: Option<u8>,
    pub error: Option<String>,
}

impl Default for RemoteStatus {
    fn default() -> Self {
        Self {
            connected: false,
            connecting: false,
            device_id: None,
            name: None,
            battery: None,
            error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceStateEvent {
    pub active: bool,
    pub hands_free: bool,
    pub level: f32,
}

#[derive(Clone)]
pub struct BleCallbacks {
    pub on_status: Arc<dyn Fn(RemoteStatus) + Send + Sync>,
    pub on_voice_state: Arc<dyn Fn(VoiceStateEvent) + Send + Sync>,
    pub sink: Arc<std::sync::Mutex<VirtualMicSink>>,
    pub monitor: Arc<std::sync::Mutex<MonitorSink>>,
    pub voice_gain_bits: Arc<std::sync::atomic::AtomicU32>,
    pub ime_hotkey: Arc<std::sync::RwLock<Option<Vec<String>>>>,
    pub ime_hotkey_mode: Arc<std::sync::RwLock<ImeHotkeyMode>>,
    pub play_cues: Arc<std::sync::atomic::AtomicBool>,
    pub voice_enhance: Arc<std::sync::atomic::AtomicBool>,
    pub max_handsfree_secs: Arc<std::sync::atomic::AtomicU64>,
}

pub trait BleBackend: Send + Sync {
    fn scan(&self) -> Result<Vec<DiscoveredRemote>, String>;
    fn connect(&self, device_id: String, voice_mode: VoiceMode) -> Result<(), String>;
    fn disconnect(&self) -> Result<(), String>;
    fn set_voice_mode(&self, mode: VoiceMode);
    fn on_voice_button(&self, pressed: bool);
    fn toggle_mic_manual(&self);
    fn status(&self) -> RemoteStatus;
}

#[cfg(target_os = "windows")]
pub fn create_backend(callbacks: BleCallbacks) -> Arc<dyn BleBackend> {
    Arc::new(windows::WindowsBleBackend::new(callbacks))
}

#[cfg(not(target_os = "windows"))]
pub fn create_backend(callbacks: BleCallbacks) -> Arc<dyn BleBackend> {
    Arc::new(stub::StubBleBackend::new(callbacks))
}
