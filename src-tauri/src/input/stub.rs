//! Stub HID listener for non-Windows platforms (macOS IOKit / Linux evdev hooks).

use crate::input::InputContext;

pub fn start_stub_listener(_ctx: InputContext) {}
