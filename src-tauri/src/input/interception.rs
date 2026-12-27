//! Optional zero-DLL client for the official `oblitum/Interception` kernel keyboard driver.
//! Sends hardware-origin scan code events via `\\.\interception00..09` (`IOCTL_WRITE`) so
//! Windows does not attach `LLKHF_INJECTED`, while never calling `IOCTL_SET_FILTER`.

use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Threading::{
    CreateEventW, GetExitCodeProcess, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

use crate::input::InterceptionStatus;

const INTERCEPTION_ZIP_URL: &str =
    "https://github.com/oblitum/Interception/releases/latest/download/Interception.zip";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const FILE_DEVICE_UNKNOWN: u32 = 0x0000_0022;
const METHOD_BUFFERED: u32 = 0;
const FILE_ANY_ACCESS: u32 = 0;

const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}

const IOCTL_SET_EVENT: u32 = ctl_code(FILE_DEVICE_UNKNOWN, 0x810, METHOD_BUFFERED, FILE_ANY_ACCESS);
const IOCTL_WRITE: u32 = ctl_code(FILE_DEVICE_UNKNOWN, 0x820, METHOD_BUFFERED, FILE_ANY_ACCESS);
const IOCTL_GET_HARDWARE_ID: u32 =
    ctl_code(FILE_DEVICE_UNKNOWN, 0x880, METHOD_BUFFERED, FILE_ANY_ACCESS);

const INTERCEPTION_MAX_KEYBOARD: usize = 10;

pub const KEY_DOWN: u16 = 0x00;
pub const KEY_UP: u16 = 0x01;
pub const KEY_E0: u16 = 0x02;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyboardInputData {
    pub unit_id: u16,
    pub make_code: u16,
    pub flags: u16,
    pub reserved: u16,
    pub extra_information: u32,
}

pub fn build_keyboard_input(scan: u16, extended: bool, key_up: bool) -> KeyboardInputData {
    let mut flags = if key_up { KEY_UP } else { KEY_DOWN };
    if extended {
        flags |= KEY_E0;
    }
    KeyboardInputData {
        unit_id: 0,
        make_code: scan & 0xFF,
        flags,
        reserved: 0,
        extra_information: 0,
    }
}

struct InterceptionKeyboard {
    handle: HANDLE,
    event: HANDLE,
    slot: usize,
    hwid: String,
}

unsafe impl Send for InterceptionKeyboard {}

impl Drop for InterceptionKeyboard {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_invalid() {
                let _ = CloseHandle(self.handle);
            }
            if !self.event.is_invalid() {
                let _ = CloseHandle(self.event);
            }
        }
    }
}

impl InterceptionKeyboard {
    fn open_slot(slot: usize) -> Option<Self> {
        let path = format!(r"\\.\interception{:02}", slot);
        let handle = unsafe {
            CreateFileW(
                &HSTRING::from(&path),
                GENERIC_READ.0,
                FILE_SHARE_MODE(0),
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
            .ok()?
        };

        let event = match unsafe { CreateEventW(None, true, false, None) } {
            Ok(ev) => ev,
            Err(_) => {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return None;
            }
        };

        // Matches oblitum/Interception's exact 2-HANDLE zero-padded array payload
        let zero_padded_handle: [HANDLE; 2] = [event, HANDLE::default()];
        let mut returned = 0u32;
        let event_ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_SET_EVENT,
                Some(zero_padded_handle.as_ptr() as *const c_void),
                std::mem::size_of::<[HANDLE; 2]>() as u32,
                None,
                0,
                Some(&mut returned),
                None,
            )
            .is_ok()
        };
        if !event_ok {
            unsafe {
                let _ = CloseHandle(event);
                let _ = CloseHandle(handle);
            }
            return None;
        }

        let mut buf = [0u16; 256];
        let mut hwid_bytes = 0u32;
        let hwid_ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_GET_HARDWARE_ID,
                None,
                0,
                Some(buf.as_mut_ptr() as *mut c_void),
                (buf.len() * std::mem::size_of::<u16>()) as u32,
                Some(&mut hwid_bytes),
                None,
            )
            .is_ok()
        };
        let hwid = if hwid_ok && hwid_bytes > 0 {
            let max_u16 = (hwid_bytes as usize / 2).min(buf.len());
            let end = buf[..max_u16]
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(max_u16);
            String::from_utf16_lossy(&buf[..end])
        } else {
            String::new()
        };

        Some(Self {
            handle,
            event,
            slot,
            hwid,
        })
    }

    fn write(&self, data: &KeyboardInputData) -> bool {
        let mut written = 0u32;
        let expected = std::mem::size_of::<KeyboardInputData>() as u32;
        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_WRITE,
                Some(data as *const _ as *const c_void),
                expected,
                None,
                0,
                Some(&mut written),
                None,
            )
            .is_ok()
        };
        ok && written >= expected
    }
}

fn open_best_keyboard() -> Option<InterceptionKeyboard> {
    let mut fallback_nonempty: Option<InterceptionKeyboard> = None;
    let mut fallback_slot0: Option<InterceptionKeyboard> = None;

    for slot in 0..INTERCEPTION_MAX_KEYBOARD {
        let Some(kb) = InterceptionKeyboard::open_slot(slot) else {
            if slot == 0 {
                return None;
            }
            continue;
        };

        if !kb.hwid.is_empty() {
            let lower = kb.hwid.to_lowercase();
            let is_g9n9n = lower.contains("18d1") && lower.contains("9450");
            if !is_g9n9n {
                return Some(kb);
            }
            if fallback_nonempty.is_none() {
                fallback_nonempty = Some(kb);
                continue;
            }
        } else if slot == 0 && fallback_slot0.is_none() {
            fallback_slot0 = Some(kb);
            continue;
        }
        // Any unused `kb` drops cleanly here, closing both handles
    }

    fallback_nonempty.or(fallback_slot0)
}

static INTERCEPTION: OnceLock<Mutex<Option<InterceptionKeyboard>>> = OnceLock::new();

fn store() -> &'static Mutex<Option<InterceptionKeyboard>> {
    INTERCEPTION.get_or_init(|| {
        let kb = open_best_keyboard();
        if let Some(ref k) = kb {
            log::info!(
                "Interception hardware keyboard active (slot=interception{:02}, hwid={})",
                k.slot,
                if k.hwid.is_empty() { "<empty>" } else { &k.hwid }
            );
        } else {
            log::info!("Interception driver not detected; using SendInput");
        }
        Mutex::new(kb)
    })
}

pub fn init() {
    let _ = store();
}

pub fn is_available() -> bool {
    store().lock().unwrap().is_some()
}

pub fn send_hardware_key(scan: u16, extended: bool, key_up: bool) -> bool {
    let data = build_keyboard_input(scan, extended, key_up);
    let mut guard = store().lock().unwrap();

    if let Some(ref kb) = *guard {
        if kb.write(&data) {
            return true;
        }
        log::warn!(
            "Interception write failed on slot {:02}, reopening driver handle",
            kb.slot
        );
    } else {
        return false;
    }

    // Reopen once in case the selected keyboard device was replugged
    *guard = None;
    let reopened = open_best_keyboard();
    if let Some(ref kb) = reopened {
        let ok = kb.write(&data);
        if ok {
            log::info!(
                "Interception hardware keyboard reconnected (slot=interception{:02})",
                kb.slot
            );
            *guard = reopened;
            return true;
        }
    }
    false
}

fn installer_paths() -> (PathBuf, PathBuf, PathBuf) {
    let base = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("monologue")
        .join("drivers");
    let zip = base.join("Interception.zip");
    let exe = base
        .join("Interception")
        .join("command line installer")
        .join("install-interception.exe");
    (base, zip, exe)
}

fn driver_files_present() -> bool {
    Path::new(r"C:\Windows\System32\drivers\keyboard.sys").exists()
        && Path::new(r"C:\Windows\System32\drivers\mouse.sys").exists()
}

fn compute_status(active: bool, on_disk: bool) -> InterceptionStatus {
    match (active, on_disk) {
        (true, true) => InterceptionStatus::Active,
        (false, false) => InterceptionStatus::NotInstalled,
        _ => InterceptionStatus::PendingReboot,
    }
}

pub fn driver_status() -> InterceptionStatus {
    compute_status(is_available(), driver_files_present())
}

fn ensure_installer_downloaded() -> Result<PathBuf, String> {
    let (base, zip, exe) = installer_paths();
    if exe.is_file() && exe.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(exe);
    }

    std::fs::create_dir_all(&base).map_err(|e| format!("创建目录失败: {e}"))?;

    log::info!("Downloading Interception installer from {INTERCEPTION_ZIP_URL}");
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; \
         Invoke-WebRequest -Uri '{}' -OutFile $env:MONOLOGUE_ZIP -UseBasicParsing -TimeoutSec 30; \
         Expand-Archive -Path $env:MONOLOGUE_ZIP -DestinationPath $env:MONOLOGUE_DEST -Force",
        INTERCEPTION_ZIP_URL
    );

    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .env("MONOLOGUE_ZIP", &zip)
        .env("MONOLOGUE_DEST", &base)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| {
            log::warn!("Failed to launch PowerShell for Interception download: {e}");
            "下载失败，请检查网络连接".to_string()
        })?;

    if !output.status.success() || !exe.is_file() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        log::warn!(
            "Interception download/extract failed (code={:?}): {}",
            output.status.code(),
            stderr.trim()
        );
        return Err("下载失败，请检查网络连接".into());
    }

    log::info!("Interception installer ready at {}", exe.display());
    Ok(exe)
}

fn run_installer(exe_path: &Path, arg: &str) -> Result<(), String> {
    if !crate::input::needs_admin() {
        let output = Command::new(exe_path)
            .arg(arg)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("启动安装程序失败: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        log::info!(
            "install-interception.exe {arg} exited {:?}: {} {}",
            output.status.code(),
            stdout.trim(),
            stderr.trim()
        );
        if !output.status.success() {
            return Err("安装程序执行失败".into());
        }
        return Ok(());
    }

    // Request UAC elevation for the official installer
    let exe_h = HSTRING::from(exe_path.as_os_str());
    let arg_h = HSTRING::from(arg);
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(w!("runas").as_ptr()),
        lpFile: PCWSTR(exe_h.as_ptr()),
        lpParameters: PCWSTR(arg_h.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    if let Err(err) = unsafe { ShellExecuteExW(&mut sei) } {
        let code = err.code().0 as u32;
        log::warn!("ShellExecuteExW runas failed: 0x{code:08X} ({err})");
        if code == ERROR_CANCELLED.0 || code == 0x8007_04C7 {
            return Err("已取消授权".into());
        }
        return Err("启动安装程序失败".into());
    }

    let hproc = sei.hProcess;
    if !hproc.is_invalid() && !hproc.0.is_null() {
        unsafe {
            let _ = WaitForSingleObject(hproc, 60_000);
            let mut exit_code = 1u32;
            let got = GetExitCodeProcess(hproc, &mut exit_code).is_ok();
            let _ = CloseHandle(hproc);
            log::info!("Elevated install-interception.exe {arg} exit_code={exit_code} (ok={got})");
            if !got || exit_code != 0 {
                return Err("安装程序执行失败".into());
            }
        }
    }
    Ok(())
}

pub fn install_driver() -> Result<InterceptionStatus, String> {
    let exe = ensure_installer_downloaded()?;
    run_installer(&exe, "/install")?;
    let st = driver_status();
    log::info!("Interception driver install finished (status={st:?})");
    Ok(st)
}

pub fn uninstall_driver() -> Result<InterceptionStatus, String> {
    let exe = ensure_installer_downloaded()?;
    run_installer(&exe, "/uninstall")?;
    let st = driver_status();
    log::info!("Interception driver uninstall finished (status={st:?})");
    Ok(st)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_codes_and_struct_layout_match_driver() {
        assert_eq!(std::mem::size_of::<KeyboardInputData>(), 12);
        assert_eq!(IOCTL_SET_EVENT, 0x0022_2040);
        assert_eq!(IOCTL_WRITE, 0x0022_2080);
        assert_eq!(IOCTL_GET_HARDWARE_ID, 0x0022_2200);
    }

    #[test]
    fn builds_extended_and_standard_keyboard_strokes() {
        let ralt_down = build_keyboard_input(0x38, true, false);
        assert_eq!(ralt_down.make_code, 0x38);
        assert_eq!(ralt_down.flags, KEY_E0);

        let ralt_up = build_keyboard_input(0x38, true, true);
        assert_eq!(ralt_up.make_code, 0x38);
        assert_eq!(ralt_up.flags, KEY_E0 | KEY_UP);

        let lalt_down = build_keyboard_input(0x38, false, false);
        assert_eq!(lalt_down.make_code, 0x38);
        assert_eq!(lalt_down.flags, KEY_DOWN);
    }

    #[test]
    fn computes_driver_status_and_installer_path() {
        assert_eq!(compute_status(true, true), InterceptionStatus::Active);
        assert_eq!(compute_status(false, true), InterceptionStatus::PendingReboot);
        assert_eq!(compute_status(true, false), InterceptionStatus::PendingReboot);
        assert_eq!(compute_status(false, false), InterceptionStatus::NotInstalled);

        let (_base, zip, exe) = installer_paths();
        assert!(zip.ends_with("Interception.zip"));
        assert!(exe.ends_with(Path::new("Interception").join("command line installer").join("install-interception.exe")));
    }
}
