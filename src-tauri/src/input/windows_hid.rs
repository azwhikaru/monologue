//! Windows G9N9N HID listener and selective key interceptor.
//! Primary input reader opens the G9N9N HID interface directly via `CreateFileW` +
//! overlapped `ReadFile` + `HidP_GetUsagesEx` (immune to `HWND_MESSAGE` / WebView2
//! Raw Input background quirks). A hidden `WS_POPUP` Raw Input window handles device
//! arrival/removal notifications and keyboard-collection fallbacks, while a lock-free
//! `WH_KEYBOARD_LL` hook intercepts Consumer Control keys immediately.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{w, HSTRING};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_GetCaps, HidP_GetUsages, HidP_GetUsagesEx,
    HidP_Input, HIDP_CAPS, PHIDP_PREPARSED_DATA, USAGE_AND_PAGE,
};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_IO_PENDING, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThreadId, ResetEvent};
use windows::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList, RegisterRawInputDevices,
    HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICELIST, RAWINPUTHEADER, RIDEV_DEVNOTIFY,
    RIDEV_INPUTSINK, RIDI_DEVICENAME, RIDI_DEVICEINFO, RIDI_PREPARSEDDATA, RID_DEVICE_INFO,
    RID_INPUT, RIM_TYPEHID, RIM_TYPEKEYBOARD,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetAncestor,
    GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, PostThreadMessageW, RegisterClassW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, GA_ROOTOWNER, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_APP, WM_INPUT, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WNDCLASSW, WS_POPUP,
};

use crate::config::{ButtonMapping, MappingAction};
use crate::input::actions::{execute_action, is_own_injecting};
use crate::input::bth_etw::start_bth_etw_listener;
use crate::input::{HotkeyRecordEvent, InputContext, RemoteButtonEvent};
use crate::remote::buttons::{
    build_consumer_vk_mask, consumer_vk_bit, resolve_hid_usage, RemoteButton,
};

const G9N9N_VID: u32 = 0x18D1;
const G9N9N_PID: u32 = 0x9450;
const SUPPRESSION_WINDOW: Duration = Duration::from_millis(65);
const HIDP_STATUS_SUCCESS: u32 = 0x0011_0000;
const HIDP_STATUS_USAGE_NOT_FOUND: u32 = 0xC011_0004;
const WM_INPUT_DEVICE_CHANGE: u32 = 0x00FE;
const WM_REINSTALL_HOOK: u32 = WM_APP + 1;
const GIDC_ARRIVAL: usize = 1;
const GIDC_REMOVAL: usize = 2;

static GLOBAL_SUPPRESS: OnceLock<Arc<Mutex<HashMap<u32, Instant>>>> = OnceLock::new();
static GLOBAL_CTX: OnceLock<Arc<InputContext>> = OnceLock::new();
static GLOBAL_HELD: OnceLock<Arc<Mutex<HashMap<(isize, u16), HashSet<u16>>>>> = OnceLock::new();
static GLOBAL_DEVICE_CACHE: OnceLock<Arc<Mutex<HashMap<isize, bool>>>> = OnceLock::new();
static CACHED_PREPARSED: OnceLock<Arc<Mutex<Option<(Vec<u8>, usize)>>>> = OnceLock::new();
static ETW_PREV_HELD: OnceLock<Arc<Mutex<HashSet<(u16, u16)>>>> = OnceLock::new();
static LAST_EDGE_DEDUP: OnceLock<Arc<Mutex<Option<(u16, u16, bool, Instant)>>>> = OnceLock::new();
static INTERCEPT_CONSUMER_MASK: AtomicU64 = AtomicU64::new(0);
static G9N9N_ATTACHED: AtomicBool = AtomicBool::new(false);
static DIRECT_HID_ACTIVE: AtomicBool = AtomicBool::new(false);
static HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);
static HOTKEY_RECORDING: AtomicBool = AtomicBool::new(false);
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static KBHOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static CAPTURED_VKS: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];
static RAW_RECORD_HELD: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];
static HOTKEY_RECORD_TX: OnceLock<std::sync::mpsc::Sender<HotkeyRecordMsg>> = OnceLock::new();

enum HotkeyRecordMsg {
    Key {
        ev: HotkeyRecordEvent,
        source: &'static str,
    },
    DebugSkip {
        vk: u32,
        scan: u32,
        flags: u32,
        reason: &'static str,
        fg: isize,
        main: isize,
        fg_pid: u32,
        own_pid: u32,
    },
}

pub fn set_main_window_hwnd(hwnd: isize) {
    MAIN_HWND.store(hwnd, Ordering::Release);
}

pub fn set_hotkey_recording(enabled: bool) -> bool {
    HOTKEY_RECORDING.store(enabled, Ordering::Release);
    if enabled {
        for slot in &RAW_RECORD_HELD {
            slot.store(false, Ordering::Release);
        }
        let tid = KBHOOK_THREAD_ID.load(Ordering::Acquire);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_REINSTALL_HOOK, WPARAM(0), LPARAM(0));
            }
        }
    }
    let hook_active = HOOK_ACTIVE.load(Ordering::Acquire);
    let active = enabled && hook_active;
    log::info!("Hotkey recording: enabled={enabled} hook_active={hook_active}");
    active
}

pub fn resolve_raw_keyboard_vk(vkey: u16, make_code: u16, flags: u16) -> Option<u32> {
    if vkey == 0 || vkey == 0xFF {
        return None;
    }
    let is_e0 = (flags & 0x02) != 0;
    match vkey {
        0x11 => Some(if is_e0 { 0xA3 } else { 0xA2 }),
        0x12 => Some(if is_e0 { 0xA5 } else { 0xA4 }),
        0x10 => Some(if make_code == 0x36 { 0xA1 } else { 0xA0 }),
        v if v < 256 => Some(v as u32),
        _ => None,
    }
}

fn check_own_window_foreground() -> (bool, isize, isize, u32, u32) {
    unsafe {
        let fg = GetForegroundWindow();
        let main = MAIN_HWND.load(Ordering::Acquire);
        let own_pid = std::process::id();
        if fg.0.is_null() {
            return (false, 0, main, 0, own_pid);
        }
        let mut fg_pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        let root_owner = GetAncestor(fg, GA_ROOTOWNER).0 as isize;
        let matched =
            (main != 0 && (fg.0 as isize == main || root_owner == main)) || fg_pid == own_pid;
        (matched, fg.0 as isize, main, fg_pid, own_pid)
    }
}

pub fn vk_to_record_token(vk: u32) -> Option<(&'static str, bool)> {
    const LETTERS: [&str; 26] = [
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
        "S", "T", "U", "V", "W", "X", "Y", "Z",
    ];
    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    const FKEYS: [&str; 12] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ];

    match vk {
        0xA2 | 0x11 => Some(("LCtrl", true)),
        0xA3 => Some(("RCtrl", true)),
        0xA0 | 0x10 => Some(("LShift", true)),
        0xA1 => Some(("RShift", true)),
        0xA4 | 0x12 => Some(("LAlt", true)),
        0xA5 => Some(("RAlt", true)),
        0x5B => Some(("LWin", true)),
        0x5C => Some(("RWin", true)),
        0x41..=0x5A => Some((LETTERS[(vk - 0x41) as usize], false)),
        0x30..=0x39 => Some((DIGITS[(vk - 0x30) as usize], false)),
        0x60..=0x69 => Some((DIGITS[(vk - 0x60) as usize], false)),
        0x70..=0x7B => Some((FKEYS[(vk - 0x70) as usize], false)),
        0x14 => Some(("CapsLock", false)),
        0x0D => Some(("Enter", false)),
        0x1B => Some(("Escape", false)),
        0x20 => Some(("Space", false)),
        0x09 => Some(("Tab", false)),
        0x08 => Some(("Backspace", false)),
        0x2E => Some(("Delete", false)),
        0x2D => Some(("Insert", false)),
        0x2C => Some(("PrintScreen", false)),
        0x26 => Some(("ArrowUp", false)),
        0x28 => Some(("ArrowDown", false)),
        0x25 => Some(("ArrowLeft", false)),
        0x27 => Some(("ArrowRight", false)),
        0x24 => Some(("Home", false)),
        0x23 => Some(("End", false)),
        0x21 => Some(("PageUp", false)),
        0x22 => Some(("PageDown", false)),
        0xC0 => Some(("`", false)),
        0xBD => Some(("-", false)),
        0xBB => Some(("=", false)),
        0xDB => Some(("[", false)),
        0xDD => Some(("]", false)),
        0xDC => Some(("\\", false)),
        0xBA => Some((";", false)),
        0xDE => Some(("'", false)),
        0xBC => Some((",", false)),
        0xBE => Some((".", false)),
        0xBF => Some(("/", false)),
        _ => None,
    }
}

/// Match G9N9N by VID/PID or by Windows device interface path.
/// Handles both BLE HOGP (`VID&0118D1_PID&9450`, `VID&0218D1_PID&9450`) and USB (`VID_18D1&PID_9450`).
pub fn is_g9n9n_match(vendor_id: u32, product_id: u32, device_path: &str) -> bool {
    if vendor_id == G9N9N_VID && product_id == G9N9N_PID {
        return true;
    }
    let lower = device_path.to_lowercase();
    lower.contains("vid&0118d1_pid&9450")
        || lower.contains("vid&0218d1_pid&9450")
        || lower.contains("vid_18d1&pid_9450")
        || (lower.contains("18d1") && lower.contains("9450"))
}

pub fn sync_intercept_mask(mappings: &HashMap<RemoteButton, ButtonMapping>) {
    let mask = build_consumer_vk_mask(mappings);
    INTERCEPT_CONSUMER_MASK.store(mask, Ordering::Release);
    log::info!("Updated consumer VK intercept mask: 0x{mask:016X}");
}

pub fn is_hook_active() -> bool {
    HOOK_ACTIVE.load(Ordering::Relaxed)
}

fn should_block_consumer_vk(vk: u32, mask: u64, attached: bool, own_injecting: bool) -> bool {
    if !attached || own_injecting {
        return false;
    }
    consumer_vk_bit(vk).map(|b| (mask & b) != 0).unwrap_or(false)
}

fn get_raw_device_path(handle: HANDLE) -> String {
    let mut name_buf = vec![0u16; 512];
    let mut name_len = name_buf.len() as u32;
    unsafe {
        let written = GetRawInputDeviceInfoW(
            handle,
            RIDI_DEVICENAME,
            Some(name_buf.as_mut_ptr() as *mut c_void),
            &mut name_len,
        );
        if written != u32::MAX && written > 0 {
            String::from_utf16_lossy(&name_buf[..written.min(name_buf.len() as u32) as usize])
                .trim_end_matches('\0')
                .to_string()
        } else {
            String::new()
        }
    }
}

fn find_g9n9n_hid_paths() -> Vec<String> {
    let mut paths = Vec::new();
    unsafe {
        let mut count = 0u32;
        let item_size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
        if GetRawInputDeviceList(None, &mut count, item_size) == u32::MAX || count == 0 {
            return paths;
        }
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
        let written = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, item_size);
        if written == u32::MAX {
            return paths;
        }
        for item in &list[..written as usize] {
            if item.dwType != RIM_TYPEHID {
                continue;
            }
            let path = get_raw_device_path(item.hDevice);
            let mut vid = 0u32;
            let mut pid = 0u32;
            let mut info = RID_DEVICE_INFO::default();
            info.cbSize = std::mem::size_of::<RID_DEVICE_INFO>() as u32;
            let mut info_size = info.cbSize;
            if GetRawInputDeviceInfoW(
                item.hDevice,
                RIDI_DEVICEINFO,
                Some(&mut info as *mut _ as *mut c_void),
                &mut info_size,
            ) != u32::MAX
                && info.dwType == RIM_TYPEHID
            {
                vid = info.Anonymous.hid.dwVendorId;
                pid = info.Anonymous.hid.dwProductId;
            }
            if is_g9n9n_match(vid, pid, &path) && !path.is_empty() && !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

fn check_raw_device_is_g9n9n(hdevice: isize) -> bool {
    let cache = GLOBAL_DEVICE_CACHE.get_or_init(|| Arc::new(Mutex::new(HashMap::new())));
    if let Some(&hit) = cache.lock().unwrap().get(&hdevice) {
        return hit;
    }

    let handle = HANDLE(hdevice as *mut c_void);
    let mut vid = 0u32;
    let mut pid = 0u32;
    let mut info = RID_DEVICE_INFO::default();
    info.cbSize = std::mem::size_of::<RID_DEVICE_INFO>() as u32;
    let mut info_size = info.cbSize;
    unsafe {
        if GetRawInputDeviceInfoW(
            handle,
            RIDI_DEVICEINFO,
            Some(&mut info as *mut _ as *mut c_void),
            &mut info_size,
        ) != u32::MAX
            && info.dwType == RIM_TYPEHID
        {
            vid = info.Anonymous.hid.dwVendorId;
            pid = info.Anonymous.hid.dwProductId;
        }
    }

    let path = get_raw_device_path(handle);
    let matched = is_g9n9n_match(vid, pid, &path);
    cache.lock().unwrap().insert(hdevice, matched);
    if matched {
        G9N9N_ATTACHED.store(true, Ordering::Release);
        log::info!("Detected G9N9N Raw Input device: {path} (VID={vid:04X}, PID={pid:04X})");
    }
    matched
}

fn scan_attached_g9n9n() {
    let paths = find_g9n9n_hid_paths();
    let found = !paths.is_empty();
    G9N9N_ATTACHED.store(found, Ordering::Release);
    log::info!("G9N9N attached status: {found} (paths={})", paths.len());
}

fn cache_preparsed_from_raw_list() {
    unsafe {
        let mut count = 0u32;
        let item_size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
        if GetRawInputDeviceList(None, &mut count, item_size) == u32::MAX || count == 0 {
            return;
        }
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
        let written = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, item_size);
        if written == u32::MAX {
            return;
        }
        for item in &list[..written as usize] {
            if item.dwType != RIM_TYPEHID {
                continue;
            }
            if !check_raw_device_is_g9n9n(item.hDevice.0 as isize) {
                continue;
            }
            let mut pp_size = 0u32;
            if GetRawInputDeviceInfoW(item.hDevice, RIDI_PREPARSEDDATA, None, &mut pp_size)
                == u32::MAX
                || pp_size == 0
            {
                continue;
            }
            let mut pp_buf = vec![0u8; pp_size as usize];
            if GetRawInputDeviceInfoW(
                item.hDevice,
                RIDI_PREPARSEDDATA,
                Some(pp_buf.as_mut_ptr() as *mut c_void),
                &mut pp_size,
            ) == u32::MAX
            {
                continue;
            }
            let pp_data = PHIDP_PREPARSED_DATA(pp_buf.as_mut_ptr() as isize);
            let mut caps = HIDP_CAPS::default();
            if (HidP_GetCaps(pp_data, &mut caps).0 as u32) == HIDP_STATUS_SUCCESS {
                let in_len = (caps.InputReportByteLength as usize).max(3);
                let store = CACHED_PREPARSED.get_or_init(|| Arc::new(Mutex::new(None)));
                *store.lock().unwrap() = Some((pp_buf, in_len));
                log::info!("Cached G9N9N preparsed data for ETW decode (InLen={in_len})");
                break;
            }
        }
    }
}

/// Map verified G9N9N REV 0110 ATT HID index bytes (`0x01..=0x11`) to Consumer Page (0x0C) usages.
pub fn decode_g9n9n_indexed_bytes(value: &[u8]) -> HashSet<(u16, u16)> {
    let mut set = HashSet::new();
    for &b in value {
        let usage = match b {
            0x01 => Some(0x019E), // Power
            0x02 => Some(0x00CD), // Play/Pause
            0x03 => Some(0x0042), // Up
            0x04 => Some(0x0043), // Down
            0x05 => Some(0x0044), // Left
            0x06 => Some(0x0045), // Right
            0x07 => Some(0x0041), // Select
            0x08 => Some(0x00E2), // Mute
            0x09 => Some(0x0221), // Voice
            0x0A => Some(0x0223), // Home
            0x0B => Some(0x0224), // Back
            0x0C => Some(0x00E9), // VolumeUp
            0x0D => Some(0x00EA), // VolumeDown
            0x0E => Some(0x0077), // YouTube
            0x0F => Some(0x0078), // Netflix
            0x10 => Some(0x0079), // Input
            0x11 => Some(0x0089), // Input (G9N9N REV 0110)
            _ => None,
        };
        if let Some(u) = usage {
            set.insert((0x000C, u));
        }
    }
    set
}

fn decode_report_with_pp(pp_buf: &mut [u8], report: &mut [u8], out: &mut HashSet<(u16, u16)>) -> bool {
    let pp_data = PHIDP_PREPARSED_DATA(pp_buf.as_mut_ptr() as isize);
    let mut list = vec![USAGE_AND_PAGE::default(); 32];
    let mut len = list.len() as u32;
    let st = unsafe {
        HidP_GetUsagesEx(HidP_Input, 0, list.as_mut_ptr(), &mut len, pp_data, report)
    }
    .0 as u32;
    if st == HIDP_STATUS_SUCCESS {
        for u in &list[..len as usize] {
            out.insert((u.UsagePage, u.Usage));
        }
        true
    } else {
        st == HIDP_STATUS_USAGE_NOT_FOUND
    }
}

/// Decode an ATT HID report value arriving from `BthPort` ETW and dispatch press/release edges.
pub fn on_etw_hid_payload(value: &[u8]) {
    let Some(ctx) = GLOBAL_CTX.get() else {
        return;
    };

    let mut now_held: HashSet<(u16, u16)> = HashSet::new();
    let all_zero = value.iter().all(|&b| b == 0);

    if !all_zero {
        if let Some(store) = CACHED_PREPARSED.get() {
            if let Some((mut pp_buf, in_len)) = store.lock().unwrap().clone() {
                let payload_cap = in_len.saturating_sub(1);
                if value.len() == in_len && value[0] == 0x01 {
                    let mut report = value.to_vec();
                    decode_report_with_pp(&mut pp_buf, &mut report, &mut now_held);
                } else if payload_cap >= 2 && value.len() >= payload_cap {
                    // Handle 8-byte G9N9N ATT payloads ([idx, 0, 0, 0, 0, 0, 0, 0]) using 3-byte Report ID 1 format
                    let mut report = vec![0x01, value[0], value[1]];
                    if in_len > 3 {
                        report.resize(in_len, 0);
                    }
                    decode_report_with_pp(&mut pp_buf, &mut report, &mut now_held);

                    // Support simultaneous extra held keys in bytes [2..]
                    for &extra in &value[2..] {
                        if extra != 0 {
                            let mut extra_report = vec![0x01, extra, 0x00];
                            if in_len > 3 {
                                extra_report.resize(in_len, 0);
                            }
                            decode_report_with_pp(&mut pp_buf, &mut extra_report, &mut now_held);
                        }
                    }
                }
            }
        }

        // Fallback 1: verified G9N9N REV 0110 index byte table
        if now_held.is_empty() {
            now_held = decode_g9n9n_indexed_bytes(value);
        }

        // Fallback 2: direct 16-bit LE Consumer Control usage on page 0x0C
        if now_held.is_empty() && value.len() == 2 {
            let code = u16::from_le_bytes([value[0], value[1]]);
            if code != 0 {
                now_held.insert((0x0C, code));
            }
        }
    }

    let prev_store = ETW_PREV_HELD.get_or_init(|| Arc::new(Mutex::new(HashSet::new())));
    let (pressed_list, released_list) = {
        let mut prev = prev_store.lock().unwrap();
        let pressed: Vec<(u16, u16)> = now_held.difference(&prev).copied().collect();
        let released: Vec<(u16, u16)> = prev.difference(&now_held).copied().collect();
        *prev = now_held;
        (pressed, released)
    };

    let mappings = ctx.mappings.read().unwrap().clone();
    for (up, uid) in pressed_list {
        let btn = resolve_hid_usage(up, uid, &mappings);
        dispatch_button_edge(ctx, btn, true, up, uid);
    }
    for (up, uid) in released_list {
        let btn = resolve_hid_usage(up, uid, &mappings);
        dispatch_button_edge(ctx, btn, false, up, uid);
    }
}

fn mark_suppressed(button: RemoteButton) {
    let map = GLOBAL_SUPPRESS.get_or_init(|| Arc::new(Mutex::new(HashMap::new())));
    let mut guard = map.lock().unwrap();
    let deadline = Instant::now() + SUPPRESSION_WINDOW;
    for &vk in button.associated_vk_codes() {
        guard.insert(vk, deadline);
    }
}

fn dispatch_button_edge(
    ctx: &InputContext,
    button: Option<RemoteButton>,
    pressed: bool,
    usage_page: u16,
    usage_id: u16,
) {
    let mut mapping = button.and_then(|btn| ctx.mappings.read().unwrap().get(&btn).cloned());
    // Deduplicate identical edge arriving from both Direct HID and ETW within 15ms
    let dedup = LAST_EDGE_DEDUP.get_or_init(|| Arc::new(Mutex::new(None)));
    {
        let mut last = dedup.lock().unwrap();
        let now = Instant::now();
        if let Some((prev_up, prev_uid, prev_pressed, prev_t)) = *last {
            if prev_up == usage_page
                && prev_uid == usage_id
                && prev_pressed == pressed
                && now.duration_since(prev_t) < Duration::from_millis(15)
            {
                return;
            }
        }
        *last = Some((usage_page, usage_id, pressed, now));
    }
    let mapping = mapping.take();
    let learning = ctx.learn_mode.load(Ordering::Relaxed);
    let intercepted = mapping.as_ref().map(|m| m.intercept).unwrap_or(false);
    let action_triggered = !learning
        && pressed
        && mapping
            .as_ref()
            .map(|m| !matches!(m.action, MappingAction::Passthrough))
            .unwrap_or(false);

    log::info!(
        "G9N9N button {:?} pressed={} usage=(0x{:04X},0x{:04X}) intercept={} action_triggered={}",
        button,
        pressed,
        usage_page,
        usage_id,
        intercepted,
        action_triggered
    );

    (ctx.on_button_event)(RemoteButtonEvent {
        button,
        pressed,
        raw_usage_page: usage_page,
        raw_usage_id: usage_id,
        intercepted,
        action_triggered,
        long_press: false,
    });

    if learning {
        return;
    }

    let (Some(btn), Some(mapping)) = (button, mapping) else {
        return;
    };

    if mapping.intercept && pressed {
        mark_suppressed(btn);
    }

    let on_voice = Arc::clone(&ctx.on_voice_button);
    let on_btn = Arc::clone(&ctx.on_button_event);
    crate::input::hold::handle_button_edge(
        btn,
        pressed,
        &mapping,
        |action, _is_long| {
            std::thread::spawn(move || execute_action(&action));
        },
        move |p| on_voice(p),
        move |long_btn| {
            on_btn(RemoteButtonEvent {
                button: Some(long_btn),
                pressed: true,
                raw_usage_page: usage_page,
                raw_usage_id: usage_id,
                intercepted,
                action_triggered: true,
                long_press: true,
            });
        },
    );
}

/// Direct overlapped `CreateFileW` + `ReadFile` + `HidP_GetUsagesEx` reader loop.
fn run_direct_hid_reader(ctx: Arc<InputContext>) {
    loop {
        let paths = find_g9n9n_hid_paths();
        let Some(path) = paths.into_iter().next() else {
            DIRECT_HID_ACTIVE.store(false, Ordering::Release);
            G9N9N_ATTACHED.store(false, Ordering::Release);
            std::thread::sleep(Duration::from_millis(1000));
            continue;
        };

        G9N9N_ATTACHED.store(true, Ordering::Release);
        let handle = unsafe {
            CreateFileW(
                &HSTRING::from(&path),
                FILE_GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            )
        };

        let handle = match handle {
            Ok(h) if !h.is_invalid() => h,
            Ok(_) => {
                log::warn!("Direct HID CreateFileW returned invalid handle for {path}");
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            }
            Err(e) => {
                log::warn!("Direct HID CreateFileW failed for {path}: {e}");
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            }
        };

        let mut pp_data = PHIDP_PREPARSED_DATA::default();
        if !unsafe { HidD_GetPreparsedData(handle, &mut pp_data) }.as_bool() {
            log::warn!("HidD_GetPreparsedData failed for {path}");
            unsafe {
                let _ = CloseHandle(handle);
            }
            std::thread::sleep(Duration::from_millis(1000));
            continue;
        }

        let mut caps = HIDP_CAPS::default();
        let caps_status = unsafe { HidP_GetCaps(pp_data, &mut caps) }.0 as u32;
        if caps_status != HIDP_STATUS_SUCCESS {
            log::warn!("HidP_GetCaps failed (0x{caps_status:08X}) for {path}");
            unsafe {
                let _ = HidD_FreePreparsedData(pp_data);
                let _ = CloseHandle(handle);
            }
            std::thread::sleep(Duration::from_millis(1000));
            continue;
        }

        let in_len = (caps.InputReportByteLength as usize).max(3);
        let Ok(event) = (unsafe { CreateEventW(None, true, false, None) }) else {
            log::warn!("CreateEventW failed for direct HID reader");
            unsafe {
                let _ = HidD_FreePreparsedData(pp_data);
                let _ = CloseHandle(handle);
            }
            std::thread::sleep(Duration::from_millis(1000));
            continue;
        };

        DIRECT_HID_ACTIVE.store(true, Ordering::Release);
        log::info!(
            "Direct HID reader active: {path} (UP=0x{:04X}, U=0x{:04X}, InLen={in_len})",
            caps.UsagePage,
            caps.Usage
        );

        let mut prev_held: HashSet<(u16, u16)> = HashSet::new();
        let mut buf = vec![0u8; in_len];

        loop {
            buf.fill(0);
            let mut overlapped = OVERLAPPED {
                hEvent: event,
                ..Default::default()
            };
            unsafe {
                let _ = ResetEvent(event);
            }

            let read_res = unsafe { ReadFile(handle, Some(&mut buf), None, Some(&mut overlapped)) };
            let bytes_read = match read_res {
                Ok(()) => {
                    let mut n = 0u32;
                    let _ = unsafe { GetOverlappedResult(handle, &overlapped, &mut n, false) };
                    n
                }
                Err(_) => {
                    let err = unsafe { GetLastError() };
                    if err == ERROR_IO_PENDING {
                        let mut n = 0u32;
                        match unsafe { GetOverlappedResult(handle, &overlapped, &mut n, true) } {
                            Ok(()) => n,
                            Err(e) => {
                                log::warn!("Direct HID GetOverlappedResult stopped: {e}");
                                break;
                            }
                        }
                    } else {
                        log::warn!("Direct HID ReadFile stopped: err={}", err.0);
                        break;
                    }
                }
            };

            if bytes_read == 0 {
                continue;
            }

            let slice = &buf[..in_len.min(bytes_read as usize)];
            log::info!("G9N9N HID report ({bytes_read}B): {:02X?}", slice);

            let mut list = vec![USAGE_AND_PAGE::default(); 32];
            let mut len = list.len() as u32;
            let st = unsafe {
                HidP_GetUsagesEx(HidP_Input, 0, list.as_mut_ptr(), &mut len, pp_data, &buf[..in_len])
            }
            .0 as u32;

            let now_held: HashSet<(u16, u16)> = if st == HIDP_STATUS_SUCCESS {
                list[..len as usize]
                    .iter()
                    .map(|u| (u.UsagePage, u.Usage))
                    .collect()
            } else if st == HIDP_STATUS_USAGE_NOT_FOUND {
                HashSet::new()
            } else {
                log::warn!("HidP_GetUsagesEx unexpected status: 0x{st:08X}");
                continue;
            };

            let pressed_list: Vec<(u16, u16)> = now_held.difference(&prev_held).copied().collect();
            let released_list: Vec<(u16, u16)> = prev_held.difference(&now_held).copied().collect();
            prev_held = now_held;

            let mappings = ctx.mappings.read().unwrap().clone();
            for (up, uid) in pressed_list {
                let btn = resolve_hid_usage(up, uid, &mappings);
                dispatch_button_edge(&ctx, btn, true, up, uid);
            }
            for (up, uid) in released_list {
                let btn = resolve_hid_usage(up, uid, &mappings);
                dispatch_button_edge(&ctx, btn, false, up, uid);
            }
        }

        DIRECT_HID_ACTIVE.store(false, Ordering::Release);
        unsafe {
            let _ = CloseHandle(event);
            let _ = HidD_FreePreparsedData(pp_data);
            let _ = CloseHandle(handle);
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
}

fn vk_to_usage(vk: u32) -> Option<(u16, u16)> {
    match vk {
        0x26 => Some((0x07, 0x52)),   // Up
        0x28 => Some((0x07, 0x51)),   // Down
        0x25 => Some((0x07, 0x50)),   // Left
        0x27 => Some((0x07, 0x4F)),   // Right
        0x0D => Some((0x07, 0x28)),   // Select / Enter
        0x1B => Some((0x07, 0x29)),   // Back / Esc
        0xA6 => Some((0x0C, 0x0224)), // Browser Back
        0xAA => Some((0x0C, 0x0221)), // Browser Search (Voice)
        0xAC => Some((0x0C, 0x0223)), // Browser Home
        0xAD => Some((0x0C, 0x00E2)), // Volume Mute
        0xAE => Some((0x0C, 0x00EA)), // Volume Down
        0xAF => Some((0x0C, 0x00E9)), // Volume Up
        _ => None,
    }
}

fn handle_hid_raw(hdevice: isize, raw_hid_ptr: *const u8, size_hid: usize, count: usize) {
    let Some(ctx) = GLOBAL_CTX.get() else {
        return;
    };
    let handle = HANDLE(hdevice as *mut c_void);

    let mut pp_size = 0u32;
    unsafe {
        if GetRawInputDeviceInfoW(handle, RIDI_PREPARSEDDATA, None, &mut pp_size) == u32::MAX
            || pp_size == 0
        {
            return;
        }
    }
    let mut pp_buf = vec![0u8; pp_size as usize];
    unsafe {
        if GetRawInputDeviceInfoW(
            handle,
            RIDI_PREPARSEDDATA,
            Some(pp_buf.as_mut_ptr() as *mut c_void),
            &mut pp_size,
        ) == u32::MAX
        {
            return;
        }
    }
    let pp_data = PHIDP_PREPARSED_DATA(pp_buf.as_mut_ptr() as isize);

    let mut caps = HIDP_CAPS::default();
    if (unsafe { HidP_GetCaps(pp_data, &mut caps) }.0 as u32) != HIDP_STATUS_SUCCESS {
        return;
    }

    let usage_page = caps.UsagePage;
    let held_map = GLOBAL_HELD.get_or_init(|| Arc::new(Mutex::new(HashMap::new())));

    for i in 0..count {
        let report_slice = unsafe {
            std::slice::from_raw_parts_mut(raw_hid_ptr.add(i * size_hid) as *mut u8, size_hid)
        };
        let mut usages = vec![0u16; 32];
        let mut usage_count = usages.len() as u32;
        let status = unsafe {
            HidP_GetUsages(
                HidP_Input,
                usage_page,
                0,
                usages.as_mut_ptr(),
                &mut usage_count,
                pp_data,
                report_slice,
            )
        }
        .0 as u32;

        let now_held: HashSet<u16> = if status == HIDP_STATUS_SUCCESS {
            usages[..usage_count as usize].iter().copied().collect()
        } else if status == HIDP_STATUS_USAGE_NOT_FOUND {
            HashSet::new()
        } else {
            continue;
        };

        let (pressed_list, released_list) = {
            let mut guard = held_map.lock().unwrap();
            let prev = guard.entry((hdevice, usage_page)).or_default();
            let pressed: Vec<u16> = now_held.difference(prev).copied().collect();
            let released: Vec<u16> = prev.difference(&now_held).copied().collect();
            *prev = now_held;
            (pressed, released)
        };

        let mappings = ctx.mappings.read().unwrap().clone();
        for usage in pressed_list {
            let btn = resolve_hid_usage(usage_page, usage, &mappings);
            dispatch_button_edge(ctx, btn, true, usage_page, usage);
        }
        for usage in released_list {
            let btn = resolve_hid_usage(usage_page, usage, &mappings);
            dispatch_button_edge(ctx, btn, false, usage_page, usage);
        }
    }
}

unsafe extern "system" fn raw_input_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_INPUT_DEVICE_CHANGE {
        if wparam.0 == GIDC_ARRIVAL {
            if check_raw_device_is_g9n9n(lparam.0) {
                G9N9N_ATTACHED.store(true, Ordering::Release);
            }
        } else if wparam.0 == GIDC_REMOVAL {
            if let Some(cache) = GLOBAL_DEVICE_CACHE.get() {
                cache.lock().unwrap().remove(&lparam.0);
            }
            scan_attached_g9n9n();
        }
        return LRESULT(0);
    }

    if msg == WM_INPUT {
        let mut size = 0u32;
        let header_size = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        if GetRawInputData(
            HRAWINPUT(lparam.0 as *mut c_void),
            RID_INPUT,
            None,
            &mut size,
            header_size,
        ) != u32::MAX
            && size > 0
        {
            let mut buf = vec![0u64; (size as usize + 7) / 8];
            let read = GetRawInputData(
                HRAWINPUT(lparam.0 as *mut c_void),
                RID_INPUT,
                Some(buf.as_mut_ptr() as *mut c_void),
                &mut size,
                header_size,
            );
            if read != u32::MAX {
                let raw = &*(buf.as_ptr() as *const RAWINPUT);
                let hdevice = raw.header.hDevice.0 as isize;
                if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                    let kb = &raw.data.keyboard;
                    let is_down = (kb.Flags & 0x01) == 0;
                    if HOTKEY_RECORDING.load(Ordering::Acquire) && !is_own_injecting() {
                        if let Some(vk) = resolve_raw_keyboard_vk(kb.VKey, kb.MakeCode, kb.Flags) {
                            let vk_idx = vk as usize;
                            if let Some((token, is_modifier)) = vk_to_record_token(vk) {
                                if is_down {
                                    if !CAPTURED_VKS[vk_idx].load(Ordering::Acquire)
                                        && !RAW_RECORD_HELD[vk_idx].swap(true, Ordering::AcqRel)
                                    {
                                        if let Some(tx) = HOTKEY_RECORD_TX.get() {
                                            let _ = tx.send(HotkeyRecordMsg::Key {
                                                ev: HotkeyRecordEvent {
                                                    token: token.to_string(),
                                                    is_modifier,
                                                    pressed: true,
                                                },
                                                source: "rawinput",
                                            });
                                        }
                                    }
                                } else if RAW_RECORD_HELD[vk_idx].swap(false, Ordering::AcqRel) {
                                    if let Some(tx) = HOTKEY_RECORD_TX.get() {
                                        let _ = tx.send(HotkeyRecordMsg::Key {
                                            ev: HotkeyRecordEvent {
                                                token: token.to_string(),
                                                is_modifier,
                                                pressed: false,
                                            },
                                            source: "rawinput",
                                        });
                                    }
                                }
                            }
                        }
                    } else if !is_down {
                        if let Some(vk) = resolve_raw_keyboard_vk(kb.VKey, kb.MakeCode, kb.Flags) {
                            RAW_RECORD_HELD[vk as usize].store(false, Ordering::Release);
                        }
                    }
                }
                if check_raw_device_is_g9n9n(hdevice) {
                    if raw.header.dwType == RIM_TYPEHID.0 {
                        // Only fall back to Raw Input HID when direct overlapped reader is inactive
                        if !DIRECT_HID_ACTIVE.load(Ordering::Acquire) {
                            let hid = &raw.data.hid;
                            let data_ptr = hid.bRawData.as_ptr();
                            handle_hid_raw(
                                hdevice,
                                data_ptr,
                                hid.dwSizeHid as usize,
                                hid.dwCount as usize,
                            );
                        }
                    } else if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                        if let Some(ctx) = GLOBAL_CTX.get() {
                            let kb = &raw.data.keyboard;
                            let pressed = (kb.Flags & 1) == 0;
                            if let Some((up, uid)) = vk_to_usage(kb.VKey as u32) {
                                let mappings = ctx.mappings.read().unwrap().clone();
                                let btn = resolve_hid_usage(up, uid, &mappings);
                                dispatch_button_edge(ctx, btn, pressed, up, uid);
                            }
                        }
                    }
                }
            }
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn keyboard_ll_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        if msg == WM_KEYDOWN || msg == WM_KEYUP || msg == WM_SYSKEYDOWN || msg == WM_SYSKEYUP {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let own = is_own_injecting();

            if !own {
                let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let vk = kb.vkCode as usize;
                if vk < 256 {
                    if HOTKEY_RECORDING.load(Ordering::Acquire) {
                        let (is_fg, fg, main, fg_pid, own_pid) = check_own_window_foreground();
                        if !is_fg {
                            if is_down {
                                if let Some(tx) = HOTKEY_RECORD_TX.get() {
                                    let _ = tx.send(HotkeyRecordMsg::DebugSkip {
                                        vk: kb.vkCode,
                                        scan: kb.scanCode,
                                        flags: kb.flags.0,
                                        reason: "not_foreground",
                                        fg,
                                        main,
                                        fg_pid,
                                        own_pid,
                                    });
                                }
                            }
                        } else if let Some((token, is_modifier)) = vk_to_record_token(kb.vkCode) {
                            if is_down {
                                let was_down = CAPTURED_VKS[vk].swap(true, Ordering::AcqRel);
                                if !was_down {
                                    if let Some(tx) = HOTKEY_RECORD_TX.get() {
                                        let _ = tx.send(HotkeyRecordMsg::Key {
                                            ev: HotkeyRecordEvent {
                                                token: token.to_string(),
                                                is_modifier,
                                                pressed: true,
                                            },
                                            source: "llhook",
                                        });
                                    }
                                }
                                return LRESULT(1);
                            } else {
                                CAPTURED_VKS[vk].store(false, Ordering::Release);
                                if let Some(tx) = HOTKEY_RECORD_TX.get() {
                                    let _ = tx.send(HotkeyRecordMsg::Key {
                                        ev: HotkeyRecordEvent {
                                            token: token.to_string(),
                                            is_modifier,
                                            pressed: false,
                                        },
                                        source: "llhook",
                                    });
                                }
                                return LRESULT(1);
                            }
                        } else if is_down {
                            if let Some(tx) = HOTKEY_RECORD_TX.get() {
                                let _ = tx.send(HotkeyRecordMsg::DebugSkip {
                                    vk: kb.vkCode,
                                    scan: kb.scanCode,
                                    flags: kb.flags.0,
                                    reason: "unmapped_vk",
                                    fg,
                                    main,
                                    fg_pid,
                                    own_pid,
                                });
                            }
                        }
                    }

                    // Drain trailing repeats / release edges for keys captured while recording
                    if is_down {
                        if CAPTURED_VKS[vk].load(Ordering::Acquire) {
                            return LRESULT(1);
                        }
                    } else if CAPTURED_VKS[vk].swap(false, Ordering::AcqRel) {
                        return LRESULT(1);
                    }
                }
            }

            let mask = INTERCEPT_CONSUMER_MASK.load(Ordering::Acquire);
            let attached = G9N9N_ATTACHED.load(Ordering::Acquire);
            let block = should_block_consumer_vk(kb.vkCode, mask, attached, own);

            if own {
                log::info!(
                    "LLHook (own) msg=0x{:04X} VK=0x{:02X} scan=0x{:02X} flags=0x{:02X} extra=0x{:X}",
                    msg,
                    kb.vkCode,
                    kb.scanCode,
                    kb.flags.0,
                    kb.dwExtraInfo
                );
            }

            if (0xA6..=0xB3).contains(&kb.vkCode) {
                log::info!(
                    "LLHook VK=0x{:02X} flags=0x{:02X} attached={} own={} mask=0x{:X} -> block={}",
                    kb.vkCode,
                    kb.flags.0,
                    attached,
                    own,
                    mask,
                    block
                );
            }

            if block {
                return LRESULT(1);
            }

            if !own && (kb.flags.0 & LLKHF_INJECTED.0) == 0 {
                if let Some(map) = GLOBAL_SUPPRESS.get() {
                    let should_block = {
                        let mut guard = map.lock().unwrap();
                        if let Some(&deadline) = guard.get(&kb.vkCode) {
                            if Instant::now() <= deadline {
                                true
                            } else {
                                guard.remove(&kb.vkCode);
                                false
                            }
                        } else {
                            false
                        }
                    };
                    if should_block {
                        return LRESULT(1);
                    }
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

pub fn start_windows_hid_listener(ctx: InputContext) {
    sync_intercept_mask(&ctx.mappings.read().unwrap());

    let ctx = Arc::new(ctx);
    let _ = GLOBAL_CTX.set(Arc::clone(&ctx));
    let _ = GLOBAL_SUPPRESS.set(Arc::new(Mutex::new(HashMap::new())));
    let _ = GLOBAL_HELD.set(Arc::new(Mutex::new(HashMap::new())));
    let _ = GLOBAL_DEVICE_CACHE.set(Arc::new(Mutex::new(HashMap::new())));

    let (hk_tx, hk_rx) = std::sync::mpsc::channel::<HotkeyRecordMsg>();
    let _ = HOTKEY_RECORD_TX.set(hk_tx);
    let ctx_hk = Arc::clone(&ctx);
    let _ = std::thread::Builder::new()
        .name("monologue-hotkey-record".into())
        .spawn(move || {
            while let Ok(msg) = hk_rx.recv() {
                match msg {
                    HotkeyRecordMsg::Key { ev, source } => {
                        log::info!(
                            "Hotkey record key ({source}): token={} mod={} pressed={}",
                            ev.token,
                            ev.is_modifier,
                            ev.pressed
                        );
                        (ctx_hk.on_hotkey_record)(ev);
                    }
                    HotkeyRecordMsg::DebugSkip {
                        vk,
                        scan,
                        flags,
                        reason,
                        fg,
                        main,
                        fg_pid,
                        own_pid,
                    } => {
                        log::info!(
                            "Hotkey record skipped ({reason}): vk=0x{vk:02X} scan=0x{scan:02X} flags=0x{flags:02X} fg=0x{fg:X} main=0x{main:X} fg_pid={fg_pid} own_pid={own_pid}"
                        );
                    }
                }
            }
        });

    scan_attached_g9n9n();
    cache_preparsed_from_raw_list();
    start_bth_etw_listener();

    // Thread 1: Direct overlapped CreateFileW + ReadFile HID reader (primary when OS delivers HID)
    let ctx_direct = Arc::clone(&ctx);
    let _ = std::thread::Builder::new()
        .name("monologue-hid-direct".into())
        .spawn(move || run_direct_hid_reader(ctx_direct));

    // Thread 2: Hidden WS_POPUP Raw Input window (device arrival/removal + fallback)
    let _ = std::thread::Builder::new()
        .name("monologue-rawinput".into())
        .spawn(|| unsafe {
            let hmod = GetModuleHandleW(None).unwrap_or_default();
            let hinst = HINSTANCE(hmod.0);
            let class_name = w!("MonologueRawInputWindow");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(raw_input_wnd_proc),
                hInstance: hinst,
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let Ok(hwnd) = CreateWindowExW(
                Default::default(),
                class_name,
                w!("MonologueInput"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                hinst,
                None,
            ) else {
                log::error!("Failed to create hidden WS_POPUP window for Raw Input");
                return;
            };

            let devices = [
                RAWINPUTDEVICE {
                    usUsagePage: 0x0C,
                    usUsage: 0x01,
                    dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
                    hwndTarget: hwnd,
                },
                RAWINPUTDEVICE {
                    usUsagePage: 0x01,
                    usUsage: 0x06,
                    dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
                    hwndTarget: hwnd,
                },
            ];
            if let Err(e) = RegisterRawInputDevices(
                &devices,
                std::mem::size_of::<RAWINPUTDEVICE>() as u32,
            ) {
                log::warn!("RegisterRawInputDevices core failed: {e}");
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });

    // Thread 3: Dedicated low-level keyboard hook for selective suppression
    let _ = std::thread::Builder::new()
        .name("monologue-kbhook".into())
        .spawn(|| unsafe {
            let tid = GetCurrentThreadId();
            KBHOOK_THREAD_ID.store(tid, Ordering::Release);

            let hmod = GetModuleHandleW(None).unwrap_or_default();
            let mut hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_ll_proc), hmod, 0)
            {
                Ok(h) => {
                    HOOK_ACTIVE.store(true, Ordering::Release);
                    log::info!("WH_KEYBOARD_LL hook installed");
                    Some(h)
                }
                Err(e) => {
                    HOOK_ACTIVE.store(false, Ordering::Release);
                    log::error!("Failed to install WH_KEYBOARD_LL hook: {e}");
                    None
                }
            };

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_REINSTALL_HOOK {
                    if let Some(old) = hook.take() {
                        let _ = UnhookWindowsHookEx(old);
                    }
                    match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_ll_proc), hmod, 0) {
                        Ok(h) => {
                            hook = Some(h);
                            HOOK_ACTIVE.store(true, Ordering::Release);
                            log::info!("WH_KEYBOARD_LL hook promoted to top of chain");
                        }
                        Err(e) => {
                            HOOK_ACTIVE.store(false, Ordering::Release);
                            log::error!("Failed to reinstall WH_KEYBOARD_LL hook: {e}");
                        }
                    }
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if let Some(old) = hook.take() {
                let _ = UnhookWindowsHookEx(old);
            }
            KBHOOK_THREAD_ID.store(0, Ordering::Release);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::buttons::default_mappings;

    #[test]
    fn matches_ble_hogp_and_usb_g9n9n_paths() {
        assert!(is_g9n9n_match(
            0,
            0,
            r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&0118d1_PID&9450_REV&0110_475451786a4b#b&235e8976&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
        ));
        assert!(is_g9n9n_match(0x18D1, 0x9450, ""));
        assert!(is_g9n9n_match(0, 0, r"\\?\HID#VID_18D1&PID_9450#123"));
        assert!(!is_g9n9n_match(0x046D, 0xC52B, r"\\?\HID#VID_046D&PID_C52B#123"));
    }

    #[test]
    fn resolves_rev_0110_input_and_power_usages() {
        let mappings = default_mappings();
        assert_eq!(resolve_hid_usage(0x0C, 0x0079, &mappings), Some(RemoteButton::Input));
        assert_eq!(resolve_hid_usage(0x0C, 0x0089, &mappings), Some(RemoteButton::Input));
        assert_eq!(resolve_hid_usage(0x0C, 0x019E, &mappings), Some(RemoteButton::Power));
        assert_eq!(resolve_hid_usage(0x0C, 0x0077, &mappings), Some(RemoteButton::YouTube));
        assert_eq!(resolve_hid_usage(0x0C, 0x0078, &mappings), Some(RemoteButton::Netflix));
    }

    #[test]
    fn consumer_vk_mask_blocks_only_intercepted_consumer_keys() {
        let mut mappings = default_mappings();
        mappings.get_mut(&RemoteButton::VolumeUp).unwrap().intercept = true;
        mappings.get_mut(&RemoteButton::VolumeDown).unwrap().intercept = false;
        mappings.get_mut(&RemoteButton::Back).unwrap().intercept = true;
        mappings.get_mut(&RemoteButton::Up).unwrap().intercept = true;
        let mask = build_consumer_vk_mask(&mappings);

        assert!(should_block_consumer_vk(0xAF, mask, true, false));
        assert!(should_block_consumer_vk(0xA6, mask, true, false));
        assert!(!should_block_consumer_vk(0xAE, mask, true, false));
        assert!(!should_block_consumer_vk(0x26, mask, true, false));
        assert!(!should_block_consumer_vk(0xAF, mask, false, false));
        assert!(!should_block_consumer_vk(0xAF, mask, true, true));
    }

    #[test]
    fn decodes_8_byte_etw_g9n9n_reports() {
        let mappings = default_mappings();
        let cases = [
            (0x01u8, Some(RemoteButton::Power)),
            (0x03u8, Some(RemoteButton::Up)),
            (0x04, Some(RemoteButton::Down)),
            (0x05, Some(RemoteButton::Left)),
            (0x06, Some(RemoteButton::Right)),
            (0x07, Some(RemoteButton::Select)),
            (0x08, Some(RemoteButton::Mute)),
            (0x09, Some(RemoteButton::Voice)),
            (0x0A, Some(RemoteButton::Home)),
            (0x0B, Some(RemoteButton::Back)),
            (0x0C, Some(RemoteButton::VolumeUp)),
            (0x0D, Some(RemoteButton::VolumeDown)),
            (0x0E, Some(RemoteButton::YouTube)),
            (0x0F, Some(RemoteButton::Netflix)),
            (0x10, Some(RemoteButton::Input)),
            (0x11, Some(RemoteButton::Input)),
        ];

        for (idx, expected) in cases {
            let report = [idx, 0, 0, 0, 0, 0, 0, 0];
            let held = decode_g9n9n_indexed_bytes(&report);
            assert_eq!(held.len(), 1, "index 0x{idx:02X}");
            let &(up, uid) = held.iter().next().unwrap();
            assert_eq!(resolve_hid_usage(up, uid, &mappings), expected, "index 0x{idx:02X}");
        }

        assert!(decode_g9n9n_indexed_bytes(&[0; 8]).is_empty());
    }

    #[test]
    fn vk_to_record_token_maps_win_modifiers_and_keys() {
        assert_eq!(vk_to_record_token(0x5B), Some(("LWin", true)));
        assert_eq!(vk_to_record_token(0x5C), Some(("RWin", true)));
        assert_eq!(vk_to_record_token(0xA2), Some(("LCtrl", true)));
        assert_eq!(vk_to_record_token(0xA5), Some(("RAlt", true)));
        assert_eq!(vk_to_record_token(0x48), Some(("H", false)));
        assert_eq!(vk_to_record_token(0x1B), Some(("Escape", false)));
        assert_eq!(vk_to_record_token(0x2C), Some(("PrintScreen", false)));
        assert_eq!(vk_to_record_token(0x7B), Some(("F12", false)));
        assert_eq!(vk_to_record_token(0xAF), None);
    }

    #[test]
    fn resolves_raw_keyboard_left_right_modifiers() {
        assert_eq!(resolve_raw_keyboard_vk(0x11, 0x1D, 0x00), Some(0xA2)); // LCtrl
        assert_eq!(resolve_raw_keyboard_vk(0x11, 0x1D, 0x02), Some(0xA3)); // RCtrl
        assert_eq!(resolve_raw_keyboard_vk(0x12, 0x38, 0x00), Some(0xA4)); // LAlt
        assert_eq!(resolve_raw_keyboard_vk(0x12, 0x38, 0x02), Some(0xA5)); // RAlt
        assert_eq!(resolve_raw_keyboard_vk(0x10, 0x2A, 0x00), Some(0xA0)); // LShift
        assert_eq!(resolve_raw_keyboard_vk(0x10, 0x36, 0x00), Some(0xA1)); // RShift
        assert_eq!(resolve_raw_keyboard_vk(0x5B, 0x5B, 0x02), Some(0x5B)); // LWin
        assert_eq!(resolve_raw_keyboard_vk(0x09, 0x0F, 0x00), Some(0x09)); // Tab
        assert_eq!(resolve_raw_keyboard_vk(0xFF, 0x00, 0x00), None);
    }
}
