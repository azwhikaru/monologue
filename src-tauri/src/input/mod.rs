pub mod actions;
pub mod hold;

#[cfg(target_os = "windows")]
pub mod bth_etw;

#[cfg(target_os = "windows")]
pub mod interception;

#[cfg(target_os = "windows")]
pub mod windows_hid;

#[cfg(not(target_os = "windows"))]
pub mod stub;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::config::ButtonMapping;
use crate::remote::buttons::RemoteButton;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InterceptionStatus {
    Active,
    PendingReboot,
    NotInstalled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyRecordEvent {
    pub token: String,
    pub is_modifier: bool,
    pub pressed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteButtonEvent {
    pub button: Option<RemoteButton>,
    pub pressed: bool,
    pub raw_usage_page: u16,
    pub raw_usage_id: u16,
    pub intercepted: bool,
    pub action_triggered: bool,
    #[serde(default)]
    pub long_press: bool,
}

pub struct InputContext {
    pub mappings: Arc<RwLock<HashMap<RemoteButton, ButtonMapping>>>,
    pub on_button_event: Arc<dyn Fn(RemoteButtonEvent) + Send + Sync>,
    pub on_voice_button: Arc<dyn Fn(bool) + Send + Sync>,
    pub on_hotkey_record: Arc<dyn Fn(HotkeyRecordEvent) + Send + Sync>,
    pub learn_mode: Arc<std::sync::atomic::AtomicBool>,
}

/// Start the platform-native G9N9N HID listener and selective key interceptor.
#[cfg(target_os = "windows")]
pub fn start_listener(ctx: InputContext) {
    windows_hid::start_windows_hid_listener(ctx);
}

#[cfg(not(target_os = "windows"))]
pub fn start_listener(ctx: InputContext) {
    stub::start_stub_listener(ctx);
}

/// Refresh the lock-free key interception mask immediately after mappings change.
#[cfg(target_os = "windows")]
pub fn sync_intercept_mask(mappings: &HashMap<RemoteButton, ButtonMapping>) {
    windows_hid::sync_intercept_mask(mappings);
}

#[cfg(not(target_os = "windows"))]
pub fn sync_intercept_mask(_mappings: &HashMap<RemoteButton, ButtonMapping>) {}

#[cfg(target_os = "windows")]
pub fn set_hid_handle_range(start: u16, end: u16) {
    bth_etw::set_hid_handle_range(start, end);
}

#[cfg(not(target_os = "windows"))]
pub fn set_hid_handle_range(_start: u16, _end: u16) {}

#[cfg(target_os = "windows")]
pub fn needs_admin() -> bool {
    bth_etw::etw_needs_admin()
}

#[cfg(not(target_os = "windows"))]
pub fn needs_admin() -> bool {
    false
}

/// Immediately flush the ETW buffer on Windows to minimize button highlight latency.
#[cfg(target_os = "windows")]
pub fn flush_etw_now() {
    bth_etw::flush_now();
}

#[cfg(not(target_os = "windows"))]
pub fn flush_etw_now() {}

/// Probe optional hardware keyboard injection driver (Interception on Windows).
#[cfg(target_os = "windows")]
pub fn init_hardware_keyboard() {
    interception::init();
}

#[cfg(not(target_os = "windows"))]
pub fn init_hardware_keyboard() {}

#[cfg(target_os = "windows")]
pub fn interception_status() -> InterceptionStatus {
    interception::driver_status()
}

#[cfg(not(target_os = "windows"))]
pub fn interception_status() -> InterceptionStatus {
    InterceptionStatus::NotInstalled
}

#[cfg(target_os = "windows")]
pub fn install_interception() -> Result<InterceptionStatus, String> {
    interception::install_driver()
}

#[cfg(not(target_os = "windows"))]
pub fn install_interception() -> Result<InterceptionStatus, String> {
    Err("仅支持 Windows".into())
}

#[cfg(target_os = "windows")]
pub fn uninstall_interception() -> Result<InterceptionStatus, String> {
    interception::uninstall_driver()
}

#[cfg(not(target_os = "windows"))]
pub fn uninstall_interception() -> Result<InterceptionStatus, String> {
    Err("仅支持 Windows".into())
}

/// Enable or disable native low-level keyboard capture during hotkey recording.
#[cfg(target_os = "windows")]
pub fn set_hotkey_recording(enabled: bool) -> bool {
    windows_hid::set_hotkey_recording(enabled)
}

#[cfg(not(target_os = "windows"))]
pub fn set_hotkey_recording(_enabled: bool) -> bool {
    false
}

/// Register the main window HWND so low-level hotkey recording can verify foreground ownership.
#[cfg(target_os = "windows")]
pub fn set_main_window_hwnd(hwnd: isize) {
    windows_hid::set_main_window_hwnd(hwnd);
}

#[cfg(not(target_os = "windows"))]
pub fn set_main_window_hwnd(_hwnd: isize) {}
