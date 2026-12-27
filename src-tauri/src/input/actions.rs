use enigo::{Button, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::config::{MappingAction, MediaAction, MouseAction};

static INJECT_EPOCH: OnceLock<Instant> = OnceLock::new();
static OWN_INJECTING: AtomicUsize = AtomicUsize::new(0);
static OWN_INJECT_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static CURSOR_DIR_MASK: AtomicU8 = AtomicU8::new(0);
static CURSOR_THREAD_RUNNING: AtomicBool = AtomicBool::new(false);
#[cfg(not(target_os = "windows"))]
static HELD_IME_KEYS: OnceLock<Mutex<Vec<Key>>> = OnceLock::new();
#[cfg(target_os = "windows")]
static HELD_WIN_IME_KEYS: OnceLock<Mutex<Vec<WinKeySpec>>> = OnceLock::new();

fn now_ms() -> u64 {
    let epoch = INJECT_EPOCH.get_or_init(Instant::now);
    epoch.elapsed().as_millis() as u64
}

struct InjectGuard;

impl InjectGuard {
    fn enter() -> Self {
        OWN_INJECTING.fetch_add(1, Ordering::AcqRel);
        OWN_INJECT_UNTIL_MS.store(now_ms() + 40, Ordering::Release);
        Self
    }
}

impl Drop for InjectGuard {
    fn drop(&mut self) {
        OWN_INJECT_UNTIL_MS.store(now_ms() + 30, Ordering::Release);
        OWN_INJECTING.fetch_sub(1, Ordering::AcqRel);
    }
}

fn is_within_inject_window(active_count: usize, until_ms: u64, now_ms: u64) -> bool {
    active_count > 0 || (until_ms != 0 && now_ms <= until_ms)
}

/// Returns true while Monologue itself is injecting synthetic keys (plus a brief tail window)
/// so the low-level hook never blocks our own mapped actions.
pub fn is_own_injecting() -> bool {
    let active = OWN_INJECTING.load(Ordering::Acquire);
    let until = OWN_INJECT_UNTIL_MS.load(Ordering::Acquire);
    if active > 0 {
        return true;
    }
    until != 0 && is_within_inject_window(0, until, now_ms())
}

pub fn execute_action(action: &MappingAction) {
    match action {
        MappingAction::Passthrough | MappingAction::VoiceTrigger { .. } => {}
        MappingAction::KeyCombo { keys } => execute_key_combo(keys),
        MappingAction::Media { kind } => execute_media(*kind),
        MappingAction::Mouse { kind } => execute_mouse(*kind),
        MappingAction::LaunchApp { path, args } => {
            if path.trim().is_empty() {
                return;
            }
            let mut cmd = Command::new(path.trim());
            if !args.trim().is_empty() {
                for arg in split_simple_args(args) {
                    cmd.arg(arg);
                }
            }
            if let Err(e) = cmd.spawn() {
                log::warn!("LaunchApp failed ({path}): {e}");
            }
        }
        MappingAction::OpenUrl { url } => {
            let trimmed = url.trim();
            if trimmed.is_empty() {
                return;
            }
            #[cfg(target_os = "windows")]
            {
                let _ = Command::new("cmd")
                    .args(["/C", "start", "", trimmed])
                    .spawn();
            }
            #[cfg(target_os = "macos")]
            {
                let _ = Command::new("open").arg(trimmed).spawn();
            }
            #[cfg(target_os = "linux")]
            {
                let _ = Command::new("xdg-open").arg(trimmed).spawn();
            }
        }
        MappingAction::RunCommand { command } => {
            let trimmed = command.trim();
            if trimmed.is_empty() {
                return;
            }
            #[cfg(target_os = "windows")]
            {
                let _ = Command::new("cmd").args(["/C", trimmed]).spawn();
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = Command::new("sh").args(["-c", trimmed]).spawn();
            }
        }
    }
}

#[cfg(any(not(target_os = "windows"), test))]
fn is_modifier_key(k: Key) -> bool {
    match k {
        Key::Control
        | Key::LControl
        | Key::RControl
        | Key::Shift
        | Key::LShift
        | Key::RShift
        | Key::Alt
        | Key::Meta => true,
        #[cfg(target_os = "windows")]
        Key::LMenu | Key::RMenu | Key::LWin | Key::RWin => true,
        #[cfg(target_os = "macos")]
        Key::Option | Key::ROption | Key::RCommand => true,
        _ => false,
    }
}

#[cfg(target_os = "windows")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WinKeySpec {
    vk: u16,
    scan: u16,
    extended: bool,
    is_modifier: bool,
}

#[cfg(target_os = "windows")]
fn map_vk_to_scan(vk: u16) -> u16 {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_VSC_EX};
    unsafe { (MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) & 0xFF) as u16 }
}

#[cfg(target_os = "windows")]
fn parse_win_key(raw: &str) -> Option<WinKeySpec> {
    let k = raw.trim().to_lowercase();
    let spec = |vk: u16, scan: u16, extended: bool, is_modifier: bool| {
        Some(WinKeySpec {
            vk,
            scan,
            extended,
            is_modifier,
        })
    };
    match k.as_str() {
        "lctrl" | "leftctrl" | "controlleft" | "ctrl" | "control" => spec(0xA2, 0x1D, false, true),
        "rctrl" | "rightctrl" | "controlright" => spec(0xA3, 0x1D, true, true),
        "lshift" | "leftshift" | "shiftleft" | "shift" => spec(0xA0, 0x2A, false, true),
        "rshift" | "rightshift" | "shiftright" => spec(0xA1, 0x36, false, true),
        "lalt" | "leftalt" | "altleft" | "alt" => spec(0xA4, 0x38, false, true),
        "ralt" | "rightalt" | "altright" => spec(0xA5, 0x38, true, true),
        "lwin" | "leftwin" | "metaleft" | "win" | "meta" | "super" | "cmd" => {
            spec(0x5B, 0x5B, true, true)
        }
        "rwin" | "rightwin" | "metaright" => spec(0x5C, 0x5C, true, true),
        "capslock" | "caps" => spec(0x14, 0x3A, false, false),
        "enter" | "return" => spec(0x0D, 0x1C, false, false),
        "esc" | "escape" => spec(0x1B, 0x01, false, false),
        "space" => spec(0x20, 0x39, false, false),
        "tab" => spec(0x09, 0x0F, false, false),
        "backspace" => spec(0x08, 0x0E, false, false),
        "delete" | "del" => spec(0x2E, 0x53, true, false),
        "insert" | "ins" => spec(0x2D, 0x52, true, false),
        "printscreen" | "prtsc" => spec(0x2C, 0x37, true, false),
        "up" | "arrowup" => spec(0x26, 0x48, true, false),
        "down" | "arrowdown" => spec(0x28, 0x50, true, false),
        "left" | "arrowleft" => spec(0x25, 0x4B, true, false),
        "right" | "arrowright" => spec(0x27, 0x4D, true, false),
        "home" => spec(0x24, 0x47, true, false),
        "end" => spec(0x23, 0x4F, true, false),
        "pageup" => spec(0x21, 0x49, true, false),
        "pagedown" => spec(0x22, 0x51, true, false),
        "backquote" | "grave" | "`" => spec(0xC0, 0x29, false, false),
        "-" => spec(0xBD, map_vk_to_scan(0xBD), false, false),
        "=" => spec(0xBB, map_vk_to_scan(0xBB), false, false),
        "[" => spec(0xDB, map_vk_to_scan(0xDB), false, false),
        "]" => spec(0xDD, map_vk_to_scan(0xDD), false, false),
        "\\" => spec(0xDC, map_vk_to_scan(0xDC), false, false),
        ";" => spec(0xBA, map_vk_to_scan(0xBA), false, false),
        "'" => spec(0xDE, map_vk_to_scan(0xDE), false, false),
        "," => spec(0xBC, map_vk_to_scan(0xBC), false, false),
        "." => spec(0xBE, map_vk_to_scan(0xBE), false, false),
        "/" => spec(0xBF, map_vk_to_scan(0xBF), false, false),
        s if s.starts_with('f') && s.len() <= 3 => {
            let n: u16 = s[1..].parse().ok()?;
            if (1..=12).contains(&n) {
                let vk = 0x70 + (n - 1);
                spec(vk, map_vk_to_scan(vk), false, false)
            } else {
                None
            }
        }
        s if s.len() == 1 => {
            let ch = s.chars().next()?;
            if ch.is_ascii_alphabetic() {
                let vk = ch.to_ascii_uppercase() as u16;
                spec(vk, map_vk_to_scan(vk), false, false)
            } else if ch.is_ascii_digit() {
                let vk = ch as u16;
                spec(vk, map_vk_to_scan(vk), false, false)
            } else {
                None
            }
        }
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn send_win_key(spec: WinKeySpec, key_up: bool) -> (&'static str, u32) {
    if spec.scan != 0
        && crate::input::interception::send_hardware_key(spec.scan & 0xFF, spec.extended, key_up)
    {
        return ("interception", 1);
    }

    use windows::Win32::Foundation::GetLastError;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    };

    let mut flags = KEYBD_EVENT_FLAGS(0);
    if spec.extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if key_up {
        flags |= KEYEVENTF_KEYUP;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(spec.vk),
                wScan: spec.scan & 0xFF,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
    if sent == 0 {
        let err = unsafe { GetLastError() };
        log::warn!(
            "SendInput failed for vk=0x{:02X} scan=0x{:02X} ext={} up={}: {:?}",
            spec.vk,
            spec.scan & 0xFF,
            spec.extended,
            key_up,
            err
        );
    }
    ("sendinput", sent)
}

#[cfg(target_os = "windows")]
pub fn execute_key_combo(keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    let parsed: Vec<WinKeySpec> = keys.iter().filter_map(|k| parse_win_key(k)).collect();
    if parsed.is_empty() {
        return;
    }
    let (modifiers, mains): (Vec<WinKeySpec>, Vec<WinKeySpec>) =
        parsed.into_iter().partition(|k| k.is_modifier);

    let has_combo = !modifiers.is_empty() && !mains.is_empty();
    let _guard = InjectGuard::enter();
    for m in &modifiers {
        send_win_key(*m, false);
    }
    if has_combo {
        std::thread::sleep(Duration::from_millis(12));
    }
    for k in &mains {
        send_win_key(*k, false);
        send_win_key(*k, true);
    }
    if has_combo {
        std::thread::sleep(Duration::from_millis(12));
    }
    for m in modifiers.iter().rev() {
        send_win_key(*m, true);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn execute_key_combo(keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    let Ok(mut enigo) = Enigo::new(&Settings::default()) else {
        log::warn!("Failed to initialize Enigo");
        return;
    };

    let parsed: Vec<Key> = keys.iter().filter_map(|k| parse_key(k)).collect();
    if parsed.is_empty() {
        return;
    }

    let _guard = InjectGuard::enter();

    let (modifiers, mains): (Vec<Key>, Vec<Key>) =
        parsed.into_iter().partition(|k| is_modifier_key(*k));

    for m in &modifiers {
        let _ = enigo.key(*m, Direction::Press);
    }
    for k in &mains {
        let _ = enigo.key(*k, Direction::Click);
    }
    if mains.is_empty() {
        // Standalone modifier tap (e.g. Win key alone)
        for m in modifiers.iter().rev() {
            let _ = enigo.key(*m, Direction::Release);
        }
        return;
    }
    for m in modifiers.iter().rev() {
        let _ = enigo.key(*m, Direction::Release);
    }
}

/// Press and hold an IME hotkey while voice input is active.
#[cfg(target_os = "windows")]
pub fn press_ime_hotkey(keys: &[String]) {
    release_all_held_ime_keys();
    if keys.is_empty() {
        return;
    }
    let parsed: Vec<WinKeySpec> = keys.iter().filter_map(|k| parse_win_key(k)).collect();
    if parsed.is_empty() {
        return;
    }
    let (modifiers, mains): (Vec<WinKeySpec>, Vec<WinKeySpec>) =
        parsed.into_iter().partition(|k| k.is_modifier);
    let mut ordered = modifiers;
    ordered.extend(mains);

    let _guard = InjectGuard::enter();
    for k in &ordered {
        let (via, sent) = send_win_key(*k, false);
        log::info!(
            "IME hotkey pressed: via={via} vk=0x{:02X} scan=0x{:02X} ext={} sent={}",
            k.vk,
            k.scan & 0xFF,
            k.extended,
            sent
        );
    }
    let store = HELD_WIN_IME_KEYS.get_or_init(|| Mutex::new(Vec::new()));
    *store.lock().unwrap() = ordered;
}

/// Press and hold an IME hotkey while voice input is active.
/// Uses `release_keys_when_dropped: false` so keys remain held after `Enigo` drops.
#[cfg(not(target_os = "windows"))]
pub fn press_ime_hotkey(keys: &[String]) {
    release_all_held_ime_keys();
    if keys.is_empty() {
        return;
    }
    let parsed: Vec<Key> = keys.iter().filter_map(|k| parse_key(k)).collect();
    if parsed.is_empty() {
        return;
    }
    let (modifiers, mains): (Vec<Key>, Vec<Key>) =
        parsed.into_iter().partition(|k| is_modifier_key(*k));
    let mut ordered = modifiers;
    ordered.extend(mains);

    let settings = Settings {
        release_keys_when_dropped: false,
        ..Settings::default()
    };
    let Ok(mut enigo) = Enigo::new(&settings) else {
        log::warn!("Failed to initialize Enigo for IME hotkey press");
        return;
    };

    let _guard = InjectGuard::enter();
    for k in &ordered {
        let _ = enigo.key(*k, Direction::Press);
    }
    log::info!("IME hotkey pressed: {:?}", ordered);
    let store = HELD_IME_KEYS.get_or_init(|| Mutex::new(Vec::new()));
    *store.lock().unwrap() = ordered;
}

/// Release any currently held IME hotkey in reverse press order.
#[cfg(target_os = "windows")]
pub fn release_all_held_ime_keys() {
    let Some(store) = HELD_WIN_IME_KEYS.get() else {
        return;
    };
    let held: Vec<WinKeySpec> = {
        let mut guard = store.lock().unwrap();
        std::mem::take(&mut *guard)
    };
    if held.is_empty() {
        return;
    }

    let _guard = InjectGuard::enter();
    for k in held.iter().rev() {
        let (via, sent) = send_win_key(*k, true);
        log::info!(
            "IME hotkey released: via={via} vk=0x{:02X} scan=0x{:02X} ext={} sent={}",
            k.vk,
            k.scan & 0xFF,
            k.extended,
            sent
        );
    }
}

/// Release any currently held IME hotkey in reverse press order.
#[cfg(not(target_os = "windows"))]
pub fn release_all_held_ime_keys() {
    let Some(store) = HELD_IME_KEYS.get() else {
        return;
    };
    let held: Vec<Key> = {
        let mut guard = store.lock().unwrap();
        std::mem::take(&mut *guard)
    };
    if held.is_empty() {
        return;
    }

    let settings = Settings {
        release_keys_when_dropped: false,
        ..Settings::default()
    };
    let Ok(mut enigo) = Enigo::new(&settings) else {
        log::warn!("Failed to initialize Enigo for IME hotkey release");
        return;
    };

    let _guard = InjectGuard::enter();
    for k in held.iter().rev() {
        let _ = enigo.key(*k, Direction::Release);
    }
    log::info!("IME hotkey released");
}

fn execute_media(kind: MediaAction) {
    let Ok(mut enigo) = Enigo::new(&Settings::default()) else {
        return;
    };
    let key = match kind {
        MediaAction::PlayPause => Key::MediaPlayPause,
        MediaAction::NextTrack => Key::MediaNextTrack,
        MediaAction::PrevTrack => Key::MediaPrevTrack,
        MediaAction::Stop => Key::MediaStop,
        MediaAction::VolumeUp => Key::VolumeUp,
        MediaAction::VolumeDown => Key::VolumeDown,
        MediaAction::VolumeMute => Key::VolumeMute,
    };
    let _guard = InjectGuard::enter();
    let _ = enigo.key(key, Direction::Click);
}

pub fn is_cursor_move(kind: MouseAction) -> bool {
    matches!(
        kind,
        MouseAction::MoveUp
            | MouseAction::MoveDown
            | MouseAction::MoveLeft
            | MouseAction::MoveRight
    )
}

fn cursor_dir_bit(kind: MouseAction) -> u8 {
    match kind {
        MouseAction::MoveUp => 1,
        MouseAction::MoveDown => 2,
        MouseAction::MoveLeft => 4,
        MouseAction::MoveRight => 8,
        _ => 0,
    }
}

fn move_mouse_relative(dx: i32, dy: i32) {
    if dx == 0 && dy == 0 {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT,
        };
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        unsafe {
            let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(mut enigo) = Enigo::new(&Settings::default()) {
            let _ = enigo.move_mouse(dx, dy, enigo::Coordinate::Rel);
        }
    }
}

pub fn stop_cursor_movement() {
    CURSOR_DIR_MASK.store(0, Ordering::Release);
}

pub fn set_cursor_direction(kind: MouseAction, pressed: bool) {
    let bit = cursor_dir_bit(kind);
    if bit == 0 {
        return;
    }
    if !pressed {
        CURSOR_DIR_MASK.fetch_and(!bit, Ordering::AcqRel);
        return;
    }

    CURSOR_DIR_MASK.fetch_or(bit, Ordering::AcqRel);
    // Immediate snappy initial nudge
    let (ix, iy) = match kind {
        MouseAction::MoveUp => (0, -8),
        MouseAction::MoveDown => (0, 8),
        MouseAction::MoveLeft => (-8, 0),
        MouseAction::MoveRight => (8, 0),
        _ => (0, 0),
    };
    move_mouse_relative(ix, iy);

    if CURSOR_THREAD_RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let _ = std::thread::Builder::new()
            .name("monologue-cursor".into())
            .spawn(|| {
                let start = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(16));
                    let mask = CURSOR_DIR_MASK.load(Ordering::Acquire);
                    if mask == 0 {
                        CURSOR_THREAD_RUNNING.store(false, Ordering::Release);
                        // Avoid race if a key was pressed right as we exited
                        if CURSOR_DIR_MASK.load(Ordering::Acquire) != 0
                            && CURSOR_THREAD_RUNNING
                                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                                .is_ok()
                        {
                            continue;
                        }
                        break;
                    }
                    let elapsed = start.elapsed().as_secs_f32();
                    let t = (elapsed / 0.45).clamp(0.0, 1.0);
                    let speed = (6.0 + 12.0 * t).round() as i32;
                    let mut dx = 0i32;
                    let mut dy = 0i32;
                    if (mask & 1) != 0 {
                        dy -= speed;
                    }
                    if (mask & 2) != 0 {
                        dy += speed;
                    }
                    if (mask & 4) != 0 {
                        dx -= speed;
                    }
                    if (mask & 8) != 0 {
                        dx += speed;
                    }
                    move_mouse_relative(dx, dy);
                }
            });
    }
}

fn execute_mouse(kind: MouseAction) {
    let Ok(mut enigo) = Enigo::new(&Settings::default()) else {
        return;
    };
    match kind {
        MouseAction::LeftClick => {
            let _ = enigo.button(Button::Left, Direction::Click);
        }
        MouseAction::RightClick => {
            let _ = enigo.button(Button::Right, Direction::Click);
        }
        MouseAction::MiddleClick => {
            let _ = enigo.button(Button::Middle, Direction::Click);
        }
        MouseAction::ScrollUp => {
            let _ = enigo.scroll(-3, enigo::Axis::Vertical);
        }
        MouseAction::ScrollDown => {
            let _ = enigo.scroll(3, enigo::Axis::Vertical);
        }
        MouseAction::MoveUp => move_mouse_relative(0, -16),
        MouseAction::MoveDown => move_mouse_relative(0, 16),
        MouseAction::MoveLeft => move_mouse_relative(-16, 0),
        MouseAction::MoveRight => move_mouse_relative(16, 0),
    }
}

#[cfg(any(not(target_os = "windows"), test))]
fn parse_key(raw: &str) -> Option<Key> {
    let k = raw.trim();
    match k.to_lowercase().as_str() {
        "ctrl" | "control" => Some(Key::Control),
        "lctrl" | "leftctrl" | "controlleft" => Some(Key::LControl),
        "rctrl" | "rightctrl" | "controlright" => Some(Key::RControl),
        "shift" => Some(Key::Shift),
        "lshift" | "leftshift" | "shiftleft" => Some(Key::LShift),
        "rshift" | "rightshift" | "shiftright" => Some(Key::RShift),
        "alt" => Some(Key::Alt),
        "lalt" | "leftalt" | "altleft" => {
            #[cfg(target_os = "windows")]
            {
                Some(Key::LMenu)
            }
            #[cfg(target_os = "macos")]
            {
                Some(Key::Option)
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                Some(Key::Alt)
            }
        }
        "ralt" | "rightalt" | "altright" => {
            #[cfg(target_os = "windows")]
            {
                Some(Key::RMenu)
            }
            #[cfg(target_os = "macos")]
            {
                Some(Key::ROption)
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                Some(Key::Alt)
            }
        }
        "win" | "meta" | "super" | "cmd" => Some(Key::Meta),
        "lwin" | "leftwin" | "metaleft" => {
            #[cfg(target_os = "windows")]
            {
                Some(Key::LWin)
            }
            #[cfg(not(target_os = "windows"))]
            {
                Some(Key::Meta)
            }
        }
        "rwin" | "rightwin" | "metaright" => {
            #[cfg(target_os = "windows")]
            {
                Some(Key::RWin)
            }
            #[cfg(target_os = "macos")]
            {
                Some(Key::RCommand)
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                Some(Key::Meta)
            }
        }
        "capslock" | "caps" => Some(Key::CapsLock),
        "backquote" | "grave" => Some(Key::Unicode('`')),
        "enter" | "return" => Some(Key::Return),
        "esc" | "escape" => Some(Key::Escape),
        "space" => Some(Key::Space),
        "tab" => Some(Key::Tab),
        "backspace" => Some(Key::Backspace),
        "delete" | "del" => Some(Key::Delete),
        "up" | "arrowup" => Some(Key::UpArrow),
        "down" | "arrowdown" => Some(Key::DownArrow),
        "left" | "arrowleft" => Some(Key::LeftArrow),
        "right" | "arrowright" => Some(Key::RightArrow),
        "home" => Some(Key::Home),
        "end" => Some(Key::End),
        "pageup" => Some(Key::PageUp),
        "pagedown" => Some(Key::PageDown),
        "f1" => Some(Key::F1),
        "f2" => Some(Key::F2),
        "f3" => Some(Key::F3),
        "f4" => Some(Key::F4),
        "f5" => Some(Key::F5),
        "f6" => Some(Key::F6),
        "f7" => Some(Key::F7),
        "f8" => Some(Key::F8),
        "f9" => Some(Key::F9),
        "f10" => Some(Key::F10),
        "f11" => Some(Key::F11),
        "f12" => Some(Key::F12),
        s if s.chars().count() == 1 => {
            let ch = s.chars().next()?;
            Some(Key::Unicode(ch))
        }
        _ => None,
    }
}

fn split_simple_args(input: &str) -> Vec<String> {
    input
        .split_whitespace()
        .map(|s| s.trim_matches('"').to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_inject_guard_marks_active_window() {
        let _guard = InjectGuard::enter();
        assert!(is_own_injecting());
        drop(_guard);
        assert!(is_own_injecting()); // brief tail window stays active
    }

    #[test]
    fn parses_left_right_modifiers_and_ime_keys() {
        let ralt = parse_key("RAlt").expect("RAlt");
        let rctrl = parse_key("RCtrl").expect("RCtrl");
        let lwin = parse_key("LWin").expect("LWin");
        let caps = parse_key("CapsLock").expect("CapsLock");
        let f2 = parse_key("F2").expect("F2");

        assert!(is_modifier_key(ralt));
        assert!(is_modifier_key(rctrl));
        assert!(is_modifier_key(lwin));
        assert!(!is_modifier_key(caps));
        assert!(!is_modifier_key(f2));
        assert_eq!(caps, Key::CapsLock);
        assert_eq!(f2, Key::F2);
        assert_eq!(parse_key("backquote"), Some(Key::Unicode('`')));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn parses_win_key_specs_with_masked_scan_codes() {
        assert_eq!(
            parse_win_key("RAlt"),
            Some(WinKeySpec {
                vk: 0xA5,
                scan: 0x38,
                extended: true,
                is_modifier: true,
            })
        );
        assert_eq!(
            parse_win_key("LAlt"),
            Some(WinKeySpec {
                vk: 0xA4,
                scan: 0x38,
                extended: false,
                is_modifier: true,
            })
        );
        assert_eq!(
            parse_win_key("RCtrl"),
            Some(WinKeySpec {
                vk: 0xA3,
                scan: 0x1D,
                extended: true,
                is_modifier: true,
            })
        );
        assert_eq!(
            parse_win_key("LWin"),
            Some(WinKeySpec {
                vk: 0x5B,
                scan: 0x5B,
                extended: true,
                is_modifier: true,
            })
        );
        assert_eq!(
            parse_win_key("RShift"),
            Some(WinKeySpec {
                vk: 0xA1,
                scan: 0x36,
                extended: false,
                is_modifier: true,
            })
        );
        assert_eq!(
            parse_win_key("CapsLock"),
            Some(WinKeySpec {
                vk: 0x14,
                scan: 0x3A,
                extended: false,
                is_modifier: false,
            })
        );
        let f2 = parse_win_key("F2").expect("F2");
        assert_eq!(f2.vk, 0x71);
        assert!(f2.scan <= 0xFF);
        assert!(!f2.extended);
        assert!(!f2.is_modifier);
        let h = parse_win_key("H").expect("H");
        assert_eq!(h.vk, b'H' as u16);
        assert!(h.scan <= 0xFF);
        assert!(!h.extended);
        assert!(!h.is_modifier);
    }

    #[test]
    fn inject_window_false_before_first_injection() {
        assert!(!is_within_inject_window(0, 0, 0));
        assert!(is_within_inject_window(0, 40, 0));
        assert!(!is_within_inject_window(0, 40, 41));
        assert!(is_within_inject_window(1, 0, 0));
    }
}
