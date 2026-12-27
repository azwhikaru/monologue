pub mod audio;
pub mod ble;
pub mod config;
pub mod input;
pub mod remote;
pub mod updater;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, State, Theme, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};

use crate::audio::devices::{detect_virtual_mics, VirtualMicStatus};
use crate::audio::sink::{MonitorSink, VirtualMicSink};
use crate::ble::{
    create_backend, BleBackend, BleCallbacks, DiscoveredRemote, RemoteStatus, VoiceStateEvent,
};
use crate::config::{
    AppConfig, AudioPreference, ButtonMapping, ImeHotkeyMode, LanguageMode, ThemeMode,
    UpdateChannel, VoiceMode,
};
use crate::input::actions::{release_all_held_ime_keys, stop_cursor_movement};
use crate::input::{
    install_interception, interception_status, needs_admin, start_listener, sync_intercept_mask,
    uninstall_interception, InputContext, InterceptionStatus,
};
use crate::remote::buttons::{default_mappings, RemoteButton};
use crate::updater::{current_build_info, AppBuildInfo, UpdateCheckResult};

pub struct TrayMenuItems {
    pub show: MenuItem<tauri::Wry>,
    pub mode_ptt: MenuItem<tauri::Wry>,
    pub mode_hf: MenuItem<tauri::Wry>,
    pub quit: MenuItem<tauri::Wry>,
}

fn tray_labels(locale: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match locale {
        "zh-TW" => ("顯示視窗", "按住說話", "免持開關", "結束"),
        "en" => ("Show Window", "Hold to Talk", "Hands-free", "Quit"),
        "ja" => ("ウィンドウを表示", "押して話す", "ハンズフリー", "終了"),
        _ => ("显示窗口", "按住说话", "免提开关", "退出"),
    }
}

fn apply_tray_locale(state: &SharedState, locale: &str) {
    let (show_txt, ptt_txt, hf_txt, quit_txt) = tray_labels(locale);
    if let Ok(guard) = state.tray_items.lock() {
        if let Some(ref items) = *guard {
            let _ = items.show.set_text(show_txt);
            let _ = items.mode_ptt.set_text(ptt_txt);
            let _ = items.mode_hf.set_text(hf_txt);
            let _ = items.quit.set_text(quit_txt);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub config: AppConfig,
    pub audio: VirtualMicStatus,
    pub remote: RemoteStatus,
    pub needs_admin: bool,
    pub interception_status: InterceptionStatus,
    pub build: AppBuildInfo,
}

pub struct SharedState {
    pub config: Mutex<AppConfig>,
    pub mappings: Arc<RwLock<HashMap<RemoteButton, ButtonMapping>>>,
    pub sink: Arc<Mutex<VirtualMicSink>>,
    pub monitor: Arc<Mutex<MonitorSink>>,
    pub voice_gain_bits: Arc<AtomicU32>,
    pub ime_hotkey: Arc<RwLock<Option<Vec<String>>>>,
    pub ime_hotkey_mode: Arc<RwLock<ImeHotkeyMode>>,
    pub ble: Arc<dyn BleBackend>,
    pub play_cues: Arc<AtomicBool>,
    pub voice_enhance: Arc<AtomicBool>,
    pub screen_glow_enabled: Arc<AtomicBool>,
    pub max_handsfree_secs: Arc<AtomicU64>,
    pub learn_mode: Arc<AtomicBool>,
    pub tray_items: Mutex<Option<TrayMenuItems>>,
}

#[cfg(target_os = "windows")]
fn sync_autostart_registry(enabled: bool) -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    let mut hkey = HKEY::default();
    let open_err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if open_err.0 != 0 {
        return Err(format!("打开注册表失败: {:?}", open_err));
    }

    let result = if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let value = format!("\"{}\" --autostart", exe.display());
        let wide = HSTRING::from(value);
        let slice = wide.as_wide();
        let mut buf: Vec<u16> = Vec::with_capacity(slice.len() + 1);
        buf.extend_from_slice(slice);
        buf.push(0);
        let bytes = unsafe {
            std::slice::from_raw_parts(buf.as_ptr() as *const u8, buf.len() * std::mem::size_of::<u16>())
        };
        let err = unsafe { RegSetValueExW(hkey, w!("Monologue"), 0, REG_SZ, Some(bytes)) };
        if err.0 != 0 {
            Err(format!("写入自启项失败: {:?}", err))
        } else {
            Ok(())
        }
    } else {
        let err = unsafe { RegDeleteValueW(hkey, w!("Monologue")) };
        if err.0 == 0 || err == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("移除自启项失败: {:?}", err))
        }
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    result
}

#[cfg(not(target_os = "windows"))]
fn sync_autostart_registry(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
fn apply_glow_ex_style(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, SetWindowLongW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let next =
            ex | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0;
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
    }
}

fn create_glow_window(app: &AppHandle) {
    if app.get_webview_window("glow").is_some() {
        return;
    }
    let builder = WebviewWindowBuilder::new(app, "glow", WebviewUrl::App("index.html".into()))
        .title("Monologue Glow")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .resizable(false);

    match builder.build() {
        Ok(w) => {
            let _ = w.set_ignore_cursor_events(true);
            #[cfg(target_os = "windows")]
            if let Ok(raw_hwnd) = w.hwnd() {
                apply_glow_ex_style(windows::Win32::Foundation::HWND(raw_hwnd.0));
            }
            log::info!("Created screen glow overlay window");
        }
        Err(e) => {
            log::warn!("Failed to create glow overlay window: {e}");
        }
    }
}

fn show_glow_on_active_monitor(app: &AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(w) = app_clone.get_webview_window("glow") else {
            return;
        };
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Graphics::Gdi::{
                GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
            };
            use windows::Win32::UI::WindowsAndMessaging::{
                GetForegroundWindow, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE,
                SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
            };

            let Ok(raw_hwnd) = w.hwnd() else {
                return;
            };
            let hwnd = windows::Win32::Foundation::HWND(raw_hwnd.0);
            apply_glow_ex_style(hwnd);

            let fg = unsafe { GetForegroundWindow() };
            let hmon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
                let r = mi.rcMonitor;
                let width = r.right - r.left;
                let height = r.bottom - r.top;
                let _ = unsafe {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        r.left,
                        r.top,
                        width,
                        height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    )
                };
            }
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = w.show();
        }
    });
}

fn hide_glow_window(app: &AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(w) = app_clone.get_webview_window("glow") else {
            return;
        };
        #[cfg(target_os = "windows")]
        if let Ok(raw_hwnd) = w.hwnd() {
            use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
            unsafe {
                let _ = ShowWindow(windows::Win32::Foundation::HWND(raw_hwnd.0), SW_HIDE);
            }
            return;
        }
        let _ = w.hide();
    });
}

fn apply_window_theme(app: &AppHandle, theme: ThemeMode) {
    if let Some(window) = app.get_webview_window("main") {
        let target = match theme {
            ThemeMode::System => None,
            ThemeMode::Light => Some(Theme::Light),
            ThemeMode::Dark => Some(Theme::Dark),
        };
        if let Err(e) = window.set_theme(target) {
            log::warn!("Failed to set window theme: {e}");
        }
    }
}

fn ensure_audio_sink_open(state: &SharedState) -> VirtualMicStatus {
    let pref = state.config.lock().unwrap().audio_preference.clone();
    let status = detect_virtual_mics(&pref);
    if let Some(ref target) = status.active_id {
        if let Err(e) = state.sink.lock().unwrap().open(target) {
            log::warn!("Failed to open audio sink {target}: {e}");
        }
    }
    status
}

#[tauri::command]
fn get_app_state(state: State<'_, Arc<SharedState>>) -> AppSnapshot {
    let audio = ensure_audio_sink_open(&state);
    AppSnapshot {
        config: state.config.lock().unwrap().clone(),
        audio,
        remote: state.ble.status(),
        needs_admin: needs_admin(),
        interception_status: interception_status(),
        build: current_build_info(),
    }
}

#[tauri::command]
fn save_config(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    mut config: AppConfig,
) -> Result<(), String> {
    config.voice_gain = config.voice_gain.clamp(0.5, 4.0);
    config.ime_hotkey = config.ime_hotkey.filter(|k| !k.is_empty());

    state.play_cues.store(config.play_voice_cues, Ordering::Relaxed);
    state
        .voice_enhance
        .store(config.voice_enhance, Ordering::Relaxed);
    state
        .screen_glow_enabled
        .store(config.screen_glow_enabled, Ordering::Relaxed);
    let _ = sync_autostart_registry(config.auto_start);
    if !config.screen_glow_enabled {
        let _ = app.emit_to(
            "glow",
            "voice-state",
            VoiceStateEvent {
                active: false,
                hands_free: false,
                level: 0.0,
            },
        );
        hide_glow_window(&app);
    }
    state
        .max_handsfree_secs
        .store(config.max_handsfree_secs, Ordering::Relaxed);
    state
        .voice_gain_bits
        .store(config.voice_gain.to_bits(), Ordering::Relaxed);
    release_all_held_ime_keys();
    crate::input::hold::cancel_all();
    *state.ime_hotkey.write().unwrap() = config.ime_hotkey.clone();
    *state.ime_hotkey_mode.write().unwrap() = config.ime_hotkey_mode;
    *state.mappings.write().unwrap() = config.mappings.clone();
    sync_intercept_mask(&config.mappings);
    state.ble.set_voice_mode(config.voice_mode);

    if let Err(e) = state.monitor.lock().unwrap().set_enabled(config.monitor_enabled) {
        log::warn!("Monitor sync failed: {e}");
        config.monitor_enabled = false;
    }
    apply_window_theme(&app, config.theme_mode);

    config.save().map_err(|e| e.to_string())?;
    *state.config.lock().unwrap() = config;
    let _ = ensure_audio_sink_open(&state);
    Ok(())
}

#[tauri::command]
fn complete_wizard(state: State<'_, Arc<SharedState>>) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.wizard_completed = true;
    cfg.save().map_err(|e| e.to_string())
}

#[tauri::command]
fn detect_audio_devices(state: State<'_, Arc<SharedState>>) -> VirtualMicStatus {
    ensure_audio_sink_open(&state)
}

#[tauri::command]
fn select_audio_device(
    state: State<'_, Arc<SharedState>>,
    preference: AudioPreference,
) -> Result<VirtualMicStatus, String> {
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.audio_preference = preference;
        cfg.save().map_err(|e| e.to_string())?;
    }
    Ok(ensure_audio_sink_open(&state))
}

#[tauri::command]
fn test_audio_output(state: State<'_, Arc<SharedState>>) -> Result<(), String> {
    let audio = ensure_audio_sink_open(&state);
    if audio.active_id.is_none() {
        return Err("未检测到虚拟麦克风".into());
    }
    state.sink.lock().unwrap().play_test_tone();
    Ok(())
}

#[tauri::command]
fn scan_remotes(state: State<'_, Arc<SharedState>>) -> Result<Vec<DiscoveredRemote>, String> {
    state.ble.scan()
}

#[tauri::command]
fn connect_remote(
    state: State<'_, Arc<SharedState>>,
    device_id: String,
    device_name: Option<String>,
) -> Result<(), String> {
    let mode = {
        let mut cfg = state.config.lock().unwrap();
        cfg.last_remote_id = Some(device_id.clone());
        if let Some(n) = device_name {
            cfg.last_remote_name = Some(n);
        }
        let _ = cfg.save();
        cfg.voice_mode
    };
    state.ble.connect(device_id, mode)
}

#[tauri::command]
fn disconnect_remote(state: State<'_, Arc<SharedState>>) -> Result<(), String> {
    state.ble.disconnect()
}

#[tauri::command]
fn set_voice_mode(state: State<'_, Arc<SharedState>>, mode: VoiceMode) -> Result<(), String> {
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.voice_mode = mode;
        cfg.save().map_err(|e| e.to_string())?;
    }
    state.ble.set_voice_mode(mode);
    Ok(())
}

#[tauri::command]
fn set_button_mapping(
    state: State<'_, Arc<SharedState>>,
    button: RemoteButton,
    mapping: ButtonMapping,
) -> Result<(), String> {
    crate::input::hold::cancel_all();
    let snapshot = {
        let mut w = state.mappings.write().unwrap();
        w.insert(button, mapping.clone());
        w.clone()
    };
    sync_intercept_mask(&snapshot);
    let mut cfg = state.config.lock().unwrap();
    cfg.mappings.insert(button, mapping);
    cfg.save().map_err(|e| e.to_string())
}

#[tauri::command]
fn reset_mappings(state: State<'_, Arc<SharedState>>) -> Result<HashMap<RemoteButton, ButtonMapping>, String> {
    crate::input::hold::cancel_all();
    let defaults = default_mappings();
    *state.mappings.write().unwrap() = defaults.clone();
    sync_intercept_mask(&defaults);
    let mut cfg = state.config.lock().unwrap();
    cfg.mappings = defaults.clone();
    cfg.save().map_err(|e| e.to_string())?;
    Ok(defaults)
}

#[tauri::command]
fn update_settings(
    state: State<'_, Arc<SharedState>>,
    play_voice_cues: bool,
    max_handsfree_secs: u64,
) -> Result<(), String> {
    state.play_cues.store(play_voice_cues, Ordering::Relaxed);
    state
        .max_handsfree_secs
        .store(max_handsfree_secs, Ordering::Relaxed);
    let mut cfg = state.config.lock().unwrap();
    cfg.play_voice_cues = play_voice_cues;
    cfg.max_handsfree_secs = max_handsfree_secs;
    cfg.save().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_voice_gain(state: State<'_, Arc<SharedState>>, gain: f32) -> Result<f32, String> {
    let clamped = gain.clamp(0.5, 4.0);
    state
        .voice_gain_bits
        .store(clamped.to_bits(), Ordering::Relaxed);
    let mut cfg = state.config.lock().unwrap();
    cfg.voice_gain = clamped;
    cfg.save().map_err(|e| e.to_string())?;
    Ok(clamped)
}

#[tauri::command]
fn set_monitor_enabled(state: State<'_, Arc<SharedState>>, enabled: bool) -> Result<bool, String> {
    let active = state.monitor.lock().unwrap().set_enabled(enabled)?.is_some();
    let mut cfg = state.config.lock().unwrap();
    cfg.monitor_enabled = active;
    cfg.save().map_err(|e| e.to_string())?;
    Ok(active)
}

#[tauri::command]
fn set_ime_hotkey(
    state: State<'_, Arc<SharedState>>,
    keys: Option<Vec<String>>,
    mode: ImeHotkeyMode,
) -> Result<(), String> {
    let normalized = keys.filter(|k| !k.is_empty());
    release_all_held_ime_keys();
    *state.ime_hotkey.write().unwrap() = normalized.clone();
    *state.ime_hotkey_mode.write().unwrap() = mode;
    let mut cfg = state.config.lock().unwrap();
    cfg.ime_hotkey = normalized;
    cfg.ime_hotkey_mode = mode;
    cfg.save().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_theme_mode(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    theme: ThemeMode,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.theme_mode = theme;
    cfg.save().map_err(|e| e.to_string())?;
    apply_window_theme(&app, theme);
    Ok(())
}

#[tauri::command]
fn set_language(
    state: State<'_, Arc<SharedState>>,
    language: LanguageMode,
    resolved_locale: String,
) -> Result<(), String> {
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.language = language;
        cfg.save().map_err(|e| e.to_string())?;
    }
    apply_tray_locale(&state, &resolved_locale);
    Ok(())
}

#[tauri::command]
fn sync_tray_locale(state: State<'_, Arc<SharedState>>, locale: String) {
    apply_tray_locale(&state, &locale);
}

#[tauri::command]
fn set_update_channel(
    state: State<'_, Arc<SharedState>>,
    channel: UpdateChannel,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.update_channel = channel;
    cfg.save().map_err(|e| e.to_string())
}

#[tauri::command]
async fn check_for_updates(
    state: State<'_, Arc<SharedState>>,
    channel: Option<UpdateChannel>,
) -> Result<UpdateCheckResult, String> {
    let target = channel.unwrap_or_else(|| state.config.lock().unwrap().update_channel);
    tauri::async_runtime::spawn_blocking(move || crate::updater::check_for_updates(target))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    download_url: Option<String>,
    release_url: Option<String>,
    asset_name: Option<String>,
) -> Result<(), String> {
    if let Some(url) = download_url.filter(|u| !u.trim().is_empty()) {
        let name = asset_name.clone();
        tauri::async_runtime::spawn_blocking(move || {
            crate::updater::download_and_launch_installer(&url, name.as_deref())
        })
        .await
        .map_err(|e| e.to_string())??;

        #[cfg(target_os = "windows")]
        {
            crate::input::set_hotkey_recording(false);
            crate::input::hold::cancel_all();
            stop_cursor_movement();
            release_all_held_ime_keys();
            let _ = state.ble.disconnect();
            let app_clone = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                app_clone.exit(0);
            });
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (app, state);
        }
        return Ok(());
    }

    if let Some(page) = release_url.filter(|u| !u.trim().is_empty()) {
        #[cfg(target_os = "windows")]
        {
            use windows::core::{w, HSTRING};
            use windows::Win32::UI::Shell::ShellExecuteW;
            use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
            let h = HSTRING::from(page.as_str());
            unsafe {
                let _ = ShellExecuteW(None, w!("open"), &h, None, None, SW_SHOWNORMAL);
            }
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(&page).spawn();
        }
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("xdg-open").arg(&page).spawn();
        }
        return Ok(());
    }

    Err("no update url".into())
}

#[tauri::command]
fn set_screen_glow_enabled(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    enabled: bool,
) -> Result<(), String> {
    state.screen_glow_enabled.store(enabled, Ordering::Relaxed);
    if !enabled {
        let _ = app.emit_to(
            "glow",
            "voice-state",
            VoiceStateEvent {
                active: false,
                hands_free: false,
                level: 0.0,
            },
        );
        hide_glow_window(&app);
    }
    let mut cfg = state.config.lock().unwrap();
    cfg.screen_glow_enabled = enabled;
    cfg.save().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_voice_enhance(state: State<'_, Arc<SharedState>>, enabled: bool) -> Result<(), String> {
    state.voice_enhance.store(enabled, Ordering::Relaxed);
    let mut cfg = state.config.lock().unwrap();
    cfg.voice_enhance = enabled;
    cfg.save().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_autostart(
    state: State<'_, Arc<SharedState>>,
    auto_start: bool,
    silent_start: bool,
) -> Result<(), String> {
    sync_autostart_registry(auto_start)?;
    let mut cfg = state.config.lock().unwrap();
    cfg.auto_start = auto_start;
    cfg.silent_start = silent_start;
    cfg.save().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_learn_mode(state: State<'_, Arc<SharedState>>, enabled: bool) {
    if enabled {
        crate::input::hold::cancel_all();
    }
    state.learn_mode.store(enabled, Ordering::Relaxed);
}

#[tauri::command]
fn set_hotkey_recording(enabled: bool) -> bool {
    crate::input::set_hotkey_recording(enabled)
}

#[tauri::command]
fn toggle_mic_manual(state: State<'_, Arc<SharedState>>) {
    state.ble.toggle_mic_manual();
}

#[tauri::command]
fn get_interception_status() -> InterceptionStatus {
    interception_status()
}

#[tauri::command]
async fn install_interception_driver() -> Result<InterceptionStatus, String> {
    tauri::async_runtime::spawn_blocking(install_interception)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn uninstall_interception_driver() -> Result<InterceptionStatus, String> {
    tauri::async_runtime::spawn_blocking(uninstall_interception)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn relaunch_as_admin(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows::core::{w, HSTRING};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_h = HSTRING::from(exe.as_os_str());
        let res = unsafe {
            ShellExecuteW(None, w!("runas"), &exe_h, None, None, SW_SHOWNORMAL)
        };
        if (res.0 as isize) <= 32 {
            return Err("elevation cancelled".into());
        }
        app.exit(0);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
    }
    Ok(())
}

fn setup_tray(app: &AppHandle, shared: Arc<SharedState>) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "显示窗口", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let mode_ptt = MenuItem::with_id(app, "mode_ptt", "按住说话", true, None::<&str>)?;
    let mode_hf = MenuItem::with_id(app, "mode_hf", "免提开关", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

    *shared.tray_items.lock().unwrap() = Some(TrayMenuItems {
        show: show_item.clone(),
        mode_ptt: mode_ptt.clone(),
        mode_hf: mode_hf.clone(),
        quit: quit_item.clone(),
    });

    let menu = Menu::with_items(app, &[&show_item, &sep1, &mode_ptt, &mode_hf, &sep2, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("Monologue")
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "mode_ptt" => {
                let mut cfg = shared.config.lock().unwrap();
                cfg.voice_mode = VoiceMode::HoldToTalk;
                let _ = cfg.save();
                shared.ble.set_voice_mode(VoiceMode::HoldToTalk);
                let _ = app.emit("voice-mode-changed", VoiceMode::HoldToTalk);
            }
            "mode_hf" => {
                let mut cfg = shared.config.lock().unwrap();
                cfg.voice_mode = VoiceMode::HandsFreeToggle;
                let _ = cfg.save();
                shared.ble.set_voice_mode(VoiceMode::HandsFreeToggle);
                let _ = app.emit("voice-mode-changed", VoiceMode::HandsFreeToggle);
            }
            "quit" => {
                crate::input::set_hotkey_recording(false);
                crate::input::hold::cancel_all();
                stop_cursor_movement();
                release_all_held_ime_keys();
                if let Some(glow) = app.get_webview_window("glow") {
                    let _ = glow.close();
                }
                let _ = shared.ble.disconnect();
                std::thread::sleep(std::time::Duration::from_millis(80));
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

struct FileAndStderrLogger {
    file: Option<Mutex<File>>,
}

impl log::Log for FileAndStderrLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!("[{}] [{}] {}\n", record.level(), record.target(), record.args());
        let _ = std::io::stderr().write_all(line.as_bytes());
        if let Some(ref f) = self.file {
            if let Ok(mut guard) = f.lock() {
                let _ = guard.write_all(line.as_bytes());
                let _ = guard.flush();
            }
        }
    }

    fn flush(&self) {
        if let Some(ref f) = self.file {
            if let Ok(mut guard) = f.lock() {
                let _ = guard.flush();
            }
        }
    }
}

fn init_logger() {
    let log_path = dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("monologue")
        .join("monologue.log");
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let file = File::create(&log_path).ok().map(Mutex::new);
    let logger = Box::new(FileAndStderrLogger { file });
    if log::set_boxed_logger(logger).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    log::info!("Monologue started (log: {})", log_path.display());
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logger();

    let cfg = AppConfig::load();
    let mappings = Arc::new(RwLock::new(cfg.mappings.clone()));
    let sink = Arc::new(Mutex::new(VirtualMicSink::new()));
    let monitor = Arc::new(Mutex::new(MonitorSink::new()));
    let voice_gain_bits = Arc::new(AtomicU32::new(cfg.voice_gain.clamp(0.5, 4.0).to_bits()));
    let ime_hotkey = Arc::new(RwLock::new(cfg.ime_hotkey.clone().filter(|k| !k.is_empty())));
    let ime_hotkey_mode = Arc::new(RwLock::new(cfg.ime_hotkey_mode));
    let play_cues = Arc::new(AtomicBool::new(cfg.play_voice_cues));
    let voice_enhance = Arc::new(AtomicBool::new(cfg.voice_enhance));
    let screen_glow_enabled = Arc::new(AtomicBool::new(cfg.screen_glow_enabled));
    let max_handsfree_secs = Arc::new(AtomicU64::new(cfg.max_handsfree_secs));
    let learn_mode = Arc::new(AtomicBool::new(false));
    let last_remote_id = cfg.last_remote_id.clone();
    let initial_mode = cfg.voice_mode;
    let initial_theme = cfg.theme_mode;
    let initial_monitor = cfg.monitor_enabled;
    let initial_auto_start = cfg.auto_start;
    let initial_silent_start = cfg.silent_start;

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            apply_window_theme(&handle, initial_theme);

            let status_handle = handle.clone();
            let voice_handle = handle.clone();
            let glow_enabled_cb = Arc::clone(&screen_glow_enabled);
            let glow_visible = Arc::new(AtomicBool::new(false));
            let glow_gen = Arc::new(AtomicU64::new(0));
            let callbacks = BleCallbacks {
                on_status: Arc::new(move |st: RemoteStatus| {
                    let _ = status_handle.emit("remote-status", st);
                }),
                on_voice_state: Arc::new(move |vs: VoiceStateEvent| {
                    let _ = voice_handle.emit("voice-state", vs.clone());
                    if vs.active && glow_enabled_cb.load(Ordering::Relaxed) {
                        glow_gen.fetch_add(1, Ordering::AcqRel);
                        if !glow_visible.swap(true, Ordering::AcqRel) {
                            show_glow_on_active_monitor(&voice_handle);
                        }
                    } else if !vs.active && glow_visible.swap(false, Ordering::AcqRel) {
                        let my_gen = glow_gen.fetch_add(1, Ordering::AcqRel) + 1;
                        let gen_ref = Arc::clone(&glow_gen);
                        let h = voice_handle.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(320));
                            if gen_ref.load(Ordering::Acquire) == my_gen {
                                hide_glow_window(&h);
                            }
                        });
                    }
                }),
                sink: Arc::clone(&sink),
                monitor: Arc::clone(&monitor),
                voice_gain_bits: Arc::clone(&voice_gain_bits),
                ime_hotkey: Arc::clone(&ime_hotkey),
                ime_hotkey_mode: Arc::clone(&ime_hotkey_mode),
                play_cues: Arc::clone(&play_cues),
                voice_enhance: Arc::clone(&voice_enhance),
                max_handsfree_secs: Arc::clone(&max_handsfree_secs),
            };
            let ble = create_backend(callbacks);

            let shared = Arc::new(SharedState {
                config: Mutex::new(cfg),
                mappings: Arc::clone(&mappings),
                sink: Arc::clone(&sink),
                monitor: Arc::clone(&monitor),
                voice_gain_bits,
                ime_hotkey,
                ime_hotkey_mode,
                ble: Arc::clone(&ble),
                play_cues,
                voice_enhance,
                screen_glow_enabled,
                max_handsfree_secs,
                learn_mode: Arc::clone(&learn_mode),
                tray_items: Mutex::new(None),
            });

            // Register managed state BEFORE creating any secondary webview or pumping messages
            app.manage(Arc::clone(&shared));

            if initial_auto_start {
                if let Err(e) = sync_autostart_registry(true) {
                    log::warn!("Failed to refresh autostart registry entry: {e}");
                }
            }

            let launched_by_autostart = std::env::args().any(|a| a == "--autostart" || a == "--silent");
            if let Some(w) = handle.get_webview_window("main") {
                #[cfg(target_os = "windows")]
                if let Ok(raw_hwnd) = w.hwnd() {
                    crate::input::set_main_window_hwnd(raw_hwnd.0 as isize);
                }
                if !(launched_by_autostart && initial_silent_start) {
                    let _ = w.show();
                    let _ = w.set_focus();
                } else {
                    log::info!("Started silently to system tray");
                }
            }

            if initial_monitor {
                if let Err(e) = monitor.lock().unwrap().set_enabled(true) {
                    log::warn!("Failed to start monitor on boot: {e}");
                }
            }

            create_glow_window(&handle);

            // Open virtual microphone sink immediately on startup
            let _ = ensure_audio_sink_open(&shared);

            // Probe optional hardware keyboard injection driver (Interception on Windows)
            crate::input::init_hardware_keyboard();

            // Start native HID listener & selective interceptor
            let btn_handle = handle.clone();
            let hk_handle = handle.clone();
            let ble_for_voice = Arc::clone(&ble);
            start_listener(InputContext {
                mappings: Arc::clone(&mappings),
                on_button_event: Arc::new(move |ev| {
                    let _ = btn_handle.emit("remote-button", ev);
                }),
                on_voice_button: Arc::new(move |pressed| {
                    ble_for_voice.on_voice_button(pressed);
                }),
                on_hotkey_record: Arc::new(move |ev| {
                    if let Err(e) = hk_handle.emit("hotkey-record-key", ev) {
                        log::warn!("Failed to emit hotkey-record-key: {e}");
                    }
                }),
                learn_mode,
            });

            // Auto-reconnect last remote in background if available
            if let Some(id) = last_remote_id {
                let _ = ble.connect(id, initial_mode);
            }

            let _ = setup_tray(&handle, Arc::clone(&shared));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                crate::input::set_hotkey_recording(false);
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            save_config,
            complete_wizard,
            detect_audio_devices,
            select_audio_device,
            test_audio_output,
            scan_remotes,
            connect_remote,
            disconnect_remote,
            set_voice_mode,
            set_button_mapping,
            reset_mappings,
            update_settings,
            set_voice_gain,
            set_monitor_enabled,
            set_ime_hotkey,
            set_theme_mode,
            set_language,
            sync_tray_locale,
            set_update_channel,
            check_for_updates,
            install_update,
            set_screen_glow_enabled,
            set_voice_enhance,
            set_autostart,
            set_learn_mode,
            set_hotkey_recording,
            toggle_mic_manual,
            get_interception_status,
            install_interception_driver,
            uninstall_interception_driver,
            relaunch_as_admin,
        ])
        .run(tauri::generate_context!())
        .expect("error while running monologue");
}
