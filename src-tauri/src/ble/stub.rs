//! Stub BLE backend for non-Windows platforms (macOS CoreBluetooth / Linux BlueZ hooks).

use std::sync::{Arc, Mutex};

use crate::ble::{BleBackend, BleCallbacks, DiscoveredRemote, RemoteStatus};
use crate::config::VoiceMode;

pub struct StubBleBackend {
    status: Arc<Mutex<RemoteStatus>>,
    _callbacks: BleCallbacks,
}

impl StubBleBackend {
    pub fn new(callbacks: BleCallbacks) -> Self {
        Self {
            status: Arc::new(Mutex::new(RemoteStatus::default())),
            _callbacks: callbacks,
        }
    }
}

impl BleBackend for StubBleBackend {
    fn scan(&self) -> Result<Vec<DiscoveredRemote>, String> {
        Ok(vec![])
    }

    fn connect(&self, _device_id: String, _voice_mode: VoiceMode) -> Result<(), String> {
        Err("platform BLE backend not yet implemented".into())
    }

    fn disconnect(&self) -> Result<(), String> {
        Ok(())
    }

    fn set_voice_mode(&self, _mode: VoiceMode) {}
    fn on_voice_button(&self, _pressed: bool) {}
    fn toggle_mic_manual(&self) {}

    fn status(&self) -> RemoteStatus {
        self.status.lock().unwrap().clone()
    }
}
