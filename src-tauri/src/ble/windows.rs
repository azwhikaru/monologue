//! Windows WinRT BLE backend for Google G9N9N (Chromecast Remote).
//! Uses `BluetoothLEDevice` + `DeviceInformation` so already-paired remotes
//! are discovered immediately even when not actively advertising.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::{GUID, HSTRING};
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
    BluetoothLEScanningMode,
};
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue,
    GattCommunicationStatus, GattDeviceService, GattOpenStatus, GattSharingMode,
    GattValueChangedEventArgs, GattWriteOption,
};
use windows::Devices::Bluetooth::{
    BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
};
use windows::Devices::Enumeration::{
    DeviceAccessStatus, DeviceInformation, DevicePairingKinds, DevicePairingRequestedEventArgs,
};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use crate::audio::adpcm::{rms_level, AdpcmDecoder, AdpcmMode};
use crate::audio::enhance::VoiceEnhancer;
use crate::audio::sink::{apply_gain_soft_clip, play_speaker_cue};
use crate::ble::atvv::{
    AtvvDirective, AtvvStateMachine, ATVV_CHAR_CTL_UUID, ATVV_CHAR_RX_UUID, ATVV_CHAR_TX_UUID,
    ATVV_SERVICE_UUID, BATTERY_LEVEL_CHAR_UUID, BATTERY_SERVICE_UUID,
};
use crate::ble::{BleBackend, BleCallbacks, DiscoveredRemote, RemoteStatus, VoiceStateEvent};
use crate::config::{ImeHotkeyMode, VoiceMode};
use crate::input::actions::{execute_key_combo, press_ime_hotkey, release_all_held_ime_keys};

enum WorkerMsg {
    Connect(String, VoiceMode),
    Disconnect,
    SetVoiceMode(VoiceMode),
    VoiceButton(bool),
    ToggleManual,
    CtlPacket(Vec<u8>),
    AudioPacket(Vec<u8>),
    ConnectionChanged(bool),
}

pub struct WindowsBleBackend {
    tx: mpsc::Sender<WorkerMsg>,
    status: Arc<Mutex<RemoteStatus>>,
}

impl WindowsBleBackend {
    pub fn new(callbacks: BleCallbacks) -> Self {
        let (tx, rx) = mpsc::channel::<WorkerMsg>();
        let status = Arc::new(Mutex::new(RemoteStatus::default()));
        let status_clone = Arc::clone(&status);
        let worker_tx = tx.clone();

        std::thread::Builder::new()
            .name("monologue-ble".into())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                run_ble_worker(rx, worker_tx, status_clone, callbacks);
            })
            .expect("spawn ble worker");

        Self { tx, status }
    }
}

impl BleBackend for WindowsBleBackend {
    fn scan(&self) -> Result<Vec<DiscoveredRemote>, String> {
        scan_g9n9n_devices()
    }

    fn connect(&self, device_id: String, voice_mode: VoiceMode) -> Result<(), String> {
        self.tx
            .send(WorkerMsg::Connect(device_id, voice_mode))
            .map_err(|e| e.to_string())
    }

    fn disconnect(&self) -> Result<(), String> {
        self.tx
            .send(WorkerMsg::Disconnect)
            .map_err(|e| e.to_string())
    }

    fn set_voice_mode(&self, mode: VoiceMode) {
        let _ = self.tx.send(WorkerMsg::SetVoiceMode(mode));
    }

    fn on_voice_button(&self, pressed: bool) {
        let _ = self.tx.send(WorkerMsg::VoiceButton(pressed));
    }

    fn toggle_mic_manual(&self) {
        let _ = self.tx.send(WorkerMsg::ToggleManual);
    }

    fn status(&self) -> RemoteStatus {
        self.status.lock().unwrap().clone()
    }
}

fn parse_guid(uuid_str: &str) -> GUID {
    let u = uuid::Uuid::parse_str(uuid_str).expect("valid UUID constant");
    GUID::from_u128(u.as_u128())
}

fn looks_like_g9n9n(name: &str, id: &str) -> bool {
    let n = name.to_lowercase();
    let i = id.to_lowercase();
    n.contains("chromecast")
        || n.contains("g9n9n")
        || n.contains("google tv")
        || (i.contains("18d1") && i.contains("9450"))
}

pub fn scan_g9n9n_devices() -> Result<Vec<DiscoveredRemote>, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let mut found: HashMap<String, DiscoveredRemote> = HashMap::new();

    // 1. Enumerate already-paired BLE devices (covers connected & sleeping G9N9N remotes)
    if let Ok(selector) = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true) {
        if let Ok(op) = DeviceInformation::FindAllAsyncAqsFilter(&selector) {
            if let Ok(infos) = op.get() {
                let count = infos.Size().unwrap_or(0);
                for idx in 0..count {
                    if let Ok(info) = infos.GetAt(idx) {
                        let name = info.Name().map(|s| s.to_string()).unwrap_or_default();
                        let id = info.Id().map(|s| s.to_string()).unwrap_or_default();
                        if looks_like_g9n9n(&name, &id) {
                            let address = BluetoothLEDevice::FromIdAsync(&HSTRING::from(&id))
                                .and_then(|o| o.get())
                                .and_then(|d| d.BluetoothAddress())
                                .unwrap_or(0);
                            found.insert(
                                id.clone(),
                                DiscoveredRemote {
                                    id,
                                    name: if name.is_empty() {
                                        "Chromecast Remote".into()
                                    } else {
                                        name
                                    },
                                    address,
                                    paired: true,
                                    rssi: None,
                                },
                            );
                        }
                    }
                }
            }
        }
    }

    // 2. Brief active BLE advertisement scan to catch unpaired remotes in pairing mode
    let adv_map: Arc<Mutex<HashMap<u64, (String, i16)>>> = Arc::new(Mutex::new(HashMap::new()));
    let adv_map_cb = Arc::clone(&adv_map);
    let atvv_guid = parse_guid(ATVV_SERVICE_UUID);

    if let Ok(watcher) = BluetoothLEAdvertisementWatcher::new() {
        let _ = watcher.SetScanningMode(BluetoothLEScanningMode::Active);
        let handler = TypedEventHandler::<
            BluetoothLEAdvertisementWatcher,
            BluetoothLEAdvertisementReceivedEventArgs,
        >::new(move |_, args| {
            if let Some(args) = args.as_ref() {
                let addr = args.BluetoothAddress().unwrap_or(0);
                let rssi = args.RawSignalStrengthInDBm().unwrap_or(0);
                if let Ok(adv) = args.Advertisement() {
                    let local_name = adv.LocalName().map(|s| s.to_string()).unwrap_or_default();
                    let mut has_atvv = false;
                    if let Ok(uuids) = adv.ServiceUuids() {
                        for i in 0..uuids.Size().unwrap_or(0) {
                            if let Ok(g) = uuids.GetAt(i) {
                                if g == atvv_guid {
                                    has_atvv = true;
                                    break;
                                }
                            }
                        }
                    }
                    if has_atvv || looks_like_g9n9n(&local_name, "") {
                        let mut m = adv_map_cb.lock().unwrap();
                        let entry = m.entry(addr).or_insert_with(|| {
                            (
                                if local_name.is_empty() {
                                    "Chromecast Remote".into()
                                } else {
                                    local_name.clone()
                                },
                                rssi,
                            )
                        });
                        if !local_name.is_empty() {
                            entry.0 = local_name;
                        }
                        entry.1 = rssi;
                    }
                }
            }
            Ok(())
        });
        if watcher.Received(&handler).is_ok() && watcher.Start().is_ok() {
            std::thread::sleep(Duration::from_millis(1600));
            let _ = watcher.Stop();
        }
    }

    let adv_entries = adv_map.lock().unwrap().clone();
    for (addr, (name, rssi)) in adv_entries {
        if let Some(existing) = found.values_mut().find(|r| r.address == addr && addr != 0) {
            existing.rssi = Some(rssi);
            continue;
        }
        if let Ok(op) = BluetoothLEDevice::FromBluetoothAddressAsync(addr) {
            if let Ok(dev) = op.get() {
                let id = dev.DeviceId().map(|s| s.to_string()).unwrap_or_default();
                if !id.is_empty() && !found.contains_key(&id) {
                    found.insert(
                        id.clone(),
                        DiscoveredRemote {
                            id,
                            name,
                            address: addr,
                            paired: false,
                            rssi: Some(rssi),
                        },
                    );
                }
            }
        }
    }

    let mut list: Vec<DiscoveredRemote> = found.into_values().collect();
    // Paired remotes first, then strongest RSSI
    list.sort_by(|a, b| {
        b.paired
            .cmp(&a.paired)
            .then_with(|| b.rssi.unwrap_or(-120).cmp(&a.rssi.unwrap_or(-120)))
    });
    Ok(list)
}

struct ActiveConnection {
    _device: BluetoothLEDevice,
    _service: GattDeviceService,
    tx_char: GattCharacteristic,
    _rx_char: GattCharacteristic,
    _ctl_char: GattCharacteristic,
    _rx_token: i64,
    _ctl_token: i64,
    _status_token: i64,
}

impl Drop for ActiveConnection {
    fn drop(&mut self) {
        let _ = self._service.Close();
        let _ = self._device.Close();
    }
}

fn find_chars_by_uuid_async(
    svc: &GattDeviceService,
    cache_mode: BluetoothCacheMode,
    tx_guid: GUID,
    rx_guid: GUID,
    ctl_guid: GUID,
) -> Result<(GattCharacteristic, GattCharacteristic, GattCharacteristic), String> {
    let find_one = |g: GUID, label: &str| -> Result<GattCharacteristic, String> {
        let res = svc
            .GetCharacteristicsForUuidWithCacheModeAsync(g, cache_mode)
            .map_err(|e| format!("query {label}: {e}"))?
            .get()
            .map_err(|e| format!("await {label}: {e}"))?;
        let st = res.Status().map_err(|e| e.to_string())?;
        if st != GattCommunicationStatus::Success {
            return Err(format!("{label} status {st:?}"));
        }
        let list = res.Characteristics().map_err(|e| e.to_string())?;
        if list.Size().unwrap_or(0) == 0 {
            return Err(format!("{label} empty"));
        }
        list.GetAt(0).map_err(|e| format!("get {label}: {e}"))
    };
    let tx = find_one(tx_guid, "TX")?;
    let rx = find_one(rx_guid, "RX")?;
    let ctl = find_one(ctl_guid, "CTL")?;
    Ok((tx, rx, ctl))
}

fn resolve_atvv_chars(
    device: &BluetoothLEDevice,
    cache_mode: BluetoothCacheMode,
) -> Result<(GattDeviceService, GattCharacteristic, GattCharacteristic, GattCharacteristic), String>
{
    let atvv_svc_guid = parse_guid(ATVV_SERVICE_UUID);
    let svcs_res = device
        .GetGattServicesForUuidWithCacheModeAsync(atvv_svc_guid, cache_mode)
        .map_err(|e| format!("query ATVV service: {e}"))?
        .get()
        .map_err(|e| format!("await ATVV service: {e}"))?;

    if svcs_res.Status().map_err(|e| e.to_string())? != GattCommunicationStatus::Success {
        return Err(format!("ATVV service status {:?}", svcs_res.Status().ok()));
    }
    let svcs = svcs_res.Services().map_err(|e| e.to_string())?;
    let svc_count = svcs.Size().unwrap_or(0);
    if svc_count == 0 {
        return Err("ATVV service not present".into());
    }
    let svc = svcs.GetAt(0).map_err(|e| format!("get ATVV service: {e}"))?;
    for i in 1..svc_count {
        if let Ok(extra) = svcs.GetAt(i) {
            let _ = extra.Close();
        }
    }

    let svc_access = svc.RequestAccessAsync().and_then(|o| o.get());
    let open_status = svc
        .OpenAsync(GattSharingMode::SharedReadAndWrite)
        .and_then(|o| o.get());
    if !matches!(svc_access, Ok(DeviceAccessStatus::Allowed))
        || !matches!(
            open_status,
            Ok(GattOpenStatus::Success) | Ok(GattOpenStatus::AlreadyOpened)
        )
    {
        log::info!(
            "ATVV service access={svc_access:?} open={open_status:?} (mode={cache_mode:?})"
        );
    }

    let tx_guid = parse_guid(ATVV_CHAR_TX_UUID);
    let rx_guid = parse_guid(ATVV_CHAR_RX_UUID);
    let ctl_guid = parse_guid(ATVV_CHAR_CTL_UUID);

    // Strategy A: fetch all characteristics in one call
    let err_a = match svc
        .GetCharacteristicsWithCacheModeAsync(cache_mode)
        .and_then(|o| o.get())
    {
        Ok(chrs_res) if chrs_res.Status().ok() == Some(GattCommunicationStatus::Success) => {
            if let Ok(chrs) = chrs_res.Characteristics() {
                let mut tx_char = None;
                let mut rx_char = None;
                let mut ctl_char = None;
                let count = chrs.Size().unwrap_or(0);
                for i in 0..count {
                    if let Ok(c) = chrs.GetAt(i) {
                        if let Ok(u) = c.Uuid() {
                            if u == tx_guid {
                                tx_char = Some(c);
                            } else if u == rx_guid {
                                rx_char = Some(c);
                            } else if u == ctl_guid {
                                ctl_char = Some(c);
                            }
                        }
                    }
                }
                if let (Some(tx), Some(rx), Some(ctl)) = (tx_char, rx_char, ctl_char) {
                    return Ok((svc, tx, rx, ctl));
                }
                format!("all-chars incomplete (count={count})")
            } else {
                "all-chars list error".into()
            }
        }
        Ok(chrs_res) => format!("all-chars status {:?}", chrs_res.Status().ok()),
        Err(e) => format!("all-chars call error: {e}"),
    };

    // Strategy B: per-UUID async query
    let err_b = match find_chars_by_uuid_async(&svc, cache_mode, tx_guid, rx_guid, ctl_guid) {
        Ok((tx, rx, ctl)) => return Ok((svc, tx, rx, ctl)),
        Err(e) => e,
    };

    let _ = svc.Close();
    Err(format!("{err_a} | {err_b}"))
}

fn write_gatt_bytes(ch: &GattCharacteristic, bytes: &[u8]) {
    let Ok(writer) = DataWriter::new() else {
        return;
    };
    if writer.WriteBytes(bytes).is_err() {
        return;
    }
    let Ok(buf) = writer.DetachBuffer() else {
        return;
    };
    let res = ch
        .WriteValueWithOptionAsync(&buf, GattWriteOption::WriteWithoutResponse)
        .and_then(|o| o.get());
    if res.is_err() {
        let _ = ch
            .WriteValueWithOptionAsync(&buf, GattWriteOption::WriteWithResponse)
            .and_then(|o| o.get());
    }
}

fn read_battery_level(dev: &BluetoothLEDevice) -> Option<u8> {
    let svc_guid = parse_guid(BATTERY_SERVICE_UUID);
    let chr_guid = parse_guid(BATTERY_LEVEL_CHAR_UUID);
    let svcs = dev.GetGattServicesForUuidAsync(svc_guid).ok()?.get().ok()?;
    if svcs.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let svc = svcs.Services().ok()?.GetAt(0).ok()?;
    let battery = (|| -> Option<u8> {
        let chrs = svc.GetCharacteristicsForUuidAsync(chr_guid).ok()?.get().ok()?;
        if chrs.Status().ok()? != GattCommunicationStatus::Success {
            return None;
        }
        let chr = chrs.Characteristics().ok()?.GetAt(0).ok()?;
        let val = chr.ReadValueAsync().ok()?.get().ok()?;
        if val.Status().ok()? != GattCommunicationStatus::Success {
            return None;
        }
        let buf = val.Value().ok()?;
        let reader = DataReader::FromBuffer(&buf).ok()?;
        let len = reader.UnconsumedBufferLength().ok()?;
        if len == 0 {
            return None;
        }
        reader.ReadByte().ok()
    })();
    let _ = svc.Close();
    battery
}

fn open_atvv_connection(
    device_id: &str,
    worker_tx: mpsc::Sender<WorkerMsg>,
) -> Result<(ActiveConnection, String, Option<u8>), String> {
    // Ensure device is paired first
    let info = DeviceInformation::CreateFromIdAsync(&HSTRING::from(device_id))
        .map_err(|e| format!("create device info: {e}"))?
        .get()
        .map_err(|e| format!("get device info: {e}"))?;

    if let Ok(pairing) = info.Pairing() {
        if !pairing.IsPaired().unwrap_or(false) && pairing.CanPair().unwrap_or(false) {
            if let Ok(custom) = pairing.Custom() {
                let handler = TypedEventHandler::<
                    windows::Devices::Enumeration::DeviceInformationCustomPairing,
                    DevicePairingRequestedEventArgs,
                >::new(|_, args| {
                    if let Some(a) = args.as_ref() {
                        let _ = a.Accept();
                    }
                    Ok(())
                });
                let _ = custom.PairingRequested(&handler);
                let _ = custom
                    .PairAsync(DevicePairingKinds::ConfirmOnly)
                    .and_then(|o| o.get());
            }
        }
    }

    let device = BluetoothLEDevice::FromIdAsync(&HSTRING::from(device_id))
        .map_err(|e| format!("open BLE device: {e}"))?
        .get()
        .map_err(|e| format!("get BLE device: {e}"))?;

    let name = device
        .Name()
        .map(|s| s.to_string())
        .unwrap_or_else(|_| "Chromecast Remote".into());
    let dev_access = device.RequestAccessAsync().and_then(|o| o.get());
    if !matches!(dev_access, Ok(DeviceAccessStatus::Allowed)) {
        log::info!("BLE device access={dev_access:?}");
    }
    let battery = read_battery_level(&device);

    // Dynamically discover Service 0x1812 ATT handle range so BthPort ETW targets exact HID reports
    if let Ok(all_svcs_op) = device.GetGattServicesAsync() {
        if let Ok(all_svcs_res) = all_svcs_op.get() {
            if all_svcs_res.Status().ok() == Some(GattCommunicationStatus::Success) {
                if let Ok(list) = all_svcs_res.Services() {
                    let count = list.Size().unwrap_or(0);
                    let mut handles: Vec<(u16, GUID)> = Vec::with_capacity(count as usize);
                    for i in 0..count {
                        if let Ok(s) = list.GetAt(i) {
                            if let (Ok(h), Ok(u)) = (s.AttributeHandle(), s.Uuid()) {
                                handles.push((h, u));
                            }
                            let _ = s.Close();
                        }
                    }
                    handles.sort_by_key(|(h, _)| *h);
                    let hid_svc_guid = parse_guid("00001812-0000-1000-8000-00805f9b34fb");
                    if let Some(pos) = handles.iter().position(|(_, u)| *u == hid_svc_guid) {
                        let start = handles[pos].0.saturating_add(1);
                        let end = handles
                            .get(pos + 1)
                            .map(|(h, _)| h.saturating_sub(1))
                            .unwrap_or(0x002B);
                        crate::input::set_hid_handle_range(start, end);
                    }
                }
            }
        }
    }

    let (svc, tx_char, rx_char, ctl_char) =
        match resolve_atvv_chars(&device, BluetoothCacheMode::Cached) {
            Ok(found) => found,
            Err(err) => {
                log::warn!("ATVV cached discovery incomplete ({err}), retrying Uncached");
                std::thread::sleep(Duration::from_millis(150));
                match resolve_atvv_chars(&device, BluetoothCacheMode::Uncached) {
                    Ok(found) => found,
                    Err(err2) => {
                        log::warn!("ATVV Uncached retry 1 failed ({err2}), retrying once more");
                        std::thread::sleep(Duration::from_millis(350));
                        resolve_atvv_chars(&device, BluetoothCacheMode::Uncached).map_err(|err3| {
                            log::warn!("ATVV Uncached retry 2 failed: {err3}");
                            "遥控器未响应，请按任意键唤醒后重试".to_string()
                        })?
                    }
                }
            }
        };

    // Subscribe to RX (audio stream)
    let tx_audio = worker_tx.clone();
    let rx_handler = TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
        move |_, args| {
            if let Some(a) = args.as_ref() {
                if let Ok(buf) = a.CharacteristicValue() {
                    if let Ok(reader) = DataReader::FromBuffer(&buf) {
                        if let Ok(len) = reader.UnconsumedBufferLength() {
                            let mut bytes = vec![0u8; len as usize];
                            if reader.ReadBytes(&mut bytes).is_ok() {
                                let _ = tx_audio.send(WorkerMsg::AudioPacket(bytes));
                            }
                        }
                    }
                }
            }
            Ok(())
        },
    );
    let rx_token = rx_char
        .ValueChanged(&rx_handler)
        .map_err(|e| e.to_string())?
        .Value;

    let _ = rx_char
        .WriteClientCharacteristicConfigurationDescriptorAsync(
            GattClientCharacteristicConfigurationDescriptorValue::Notify,
        )
        .and_then(|o| o.get());

    // Subscribe to CTL (control events)
    let tx_ctl = worker_tx.clone();
    let ctl_handler = TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
        move |_, args| {
            if let Some(a) = args.as_ref() {
                if let Ok(buf) = a.CharacteristicValue() {
                    if let Ok(reader) = DataReader::FromBuffer(&buf) {
                        if let Ok(len) = reader.UnconsumedBufferLength() {
                            let mut bytes = vec![0u8; len as usize];
                            if reader.ReadBytes(&mut bytes).is_ok() {
                                let _ = tx_ctl.send(WorkerMsg::CtlPacket(bytes));
                            }
                        }
                    }
                }
            }
            Ok(())
        },
    );
    let ctl_token = ctl_char
        .ValueChanged(&ctl_handler)
        .map_err(|e| e.to_string())?
        .Value;

    let _ = ctl_char
        .WriteClientCharacteristicConfigurationDescriptorAsync(
            GattClientCharacteristicConfigurationDescriptorValue::Notify,
        )
        .and_then(|o| o.get());

    // Monitor connection state changes
    let tx_status = worker_tx;
    let status_handler = TypedEventHandler::<BluetoothLEDevice, windows::core::IInspectable>::new(
        move |sender, _| {
            if let Some(dev) = sender.as_ref() {
                let connected = dev
                    .ConnectionStatus()
                    .map(|s| s == BluetoothConnectionStatus::Connected)
                    .unwrap_or(false);
                let _ = tx_status.send(WorkerMsg::ConnectionChanged(connected));
            }
            Ok(())
        },
    );
    let status_token = device
        .ConnectionStatusChanged(&status_handler)
        .map_err(|e| e.to_string())?
        .Value;

    Ok((
        ActiveConnection {
            _device: device,
            _service: svc,
            tx_char,
            _rx_char: rx_char,
            _ctl_char: ctl_char,
            _rx_token: rx_token,
            _ctl_token: ctl_token,
            _status_token: status_token,
        },
        name,
        battery,
    ))
}

struct ImeSessionState {
    active: bool,
    tapped_keys: Option<Vec<String>>,
}

fn on_voice_session_start(ime_state: &mut ImeSessionState, callbacks: &BleCallbacks) {
    if ime_state.active {
        return;
    }
    ime_state.active = true;
    let keys = callbacks.ime_hotkey.read().unwrap().clone();
    let mode = *callbacks.ime_hotkey_mode.read().unwrap();
    if let Some(keys) = keys {
        if !keys.is_empty() {
            match mode {
                ImeHotkeyMode::Hold => press_ime_hotkey(&keys),
                ImeHotkeyMode::Tap => {
                    execute_key_combo(&keys);
                    ime_state.tapped_keys = Some(keys);
                }
            }
        }
    }
}

fn on_voice_session_stop(ime_state: &mut ImeSessionState) {
    release_all_held_ime_keys();
    ime_state.active = false;
    if let Some(keys) = ime_state.tapped_keys.take() {
        execute_key_combo(&keys);
    }
}

fn apply_directive(
    directive: AtvvDirective,
    conn: &Option<ActiveConnection>,
    decoder: &mut AdpcmDecoder,
    enhancer: &mut VoiceEnhancer,
    sm: &AtvvStateMachine,
    ime_state: &mut ImeSessionState,
    callbacks: &BleCallbacks,
) {
    match directive {
        AtvvDirective::None => {}
        AtvvDirective::SendCommand(cmd) => {
            if let Some(c) = conn {
                write_gatt_bytes(&c.tx_char, &cmd);
            }
        }
        AtvvDirective::MicOpened => {
            decoder.set_mode(sm.adpcm_mode);
            decoder.reset();
            enhancer.set_sample_rate(sm.sample_rate);
            enhancer.reset();
            if callbacks.play_cues.load(Ordering::Relaxed) {
                play_speaker_cue(&callbacks.monitor, true);
            }
            on_voice_session_start(ime_state, callbacks);
            (callbacks.on_voice_state)(VoiceStateEvent {
                active: true,
                hands_free: sm.hands_free_active,
                level: 0.0,
            });
        }
        AtvvDirective::MicClosed => {
            decoder.reset();
            enhancer.reset();
            callbacks.sink.lock().unwrap().clear_voice_buffer();
            callbacks.monitor.lock().unwrap().clear_voice_buffer();
            on_voice_session_stop(ime_state);
            if callbacks.play_cues.load(Ordering::Relaxed) {
                play_speaker_cue(&callbacks.monitor, false);
            }
            (callbacks.on_voice_state)(VoiceStateEvent {
                active: false,
                hands_free: false,
                level: 0.0,
            });
        }
        AtvvDirective::SendAndOpen(cmd) => {
            decoder.set_mode(sm.adpcm_mode);
            decoder.reset();
            enhancer.set_sample_rate(sm.sample_rate);
            enhancer.reset();
            if let Some(c) = conn {
                write_gatt_bytes(&c.tx_char, &cmd);
            }
            if callbacks.play_cues.load(Ordering::Relaxed) {
                play_speaker_cue(&callbacks.monitor, true);
            }
            on_voice_session_start(ime_state, callbacks);
            (callbacks.on_voice_state)(VoiceStateEvent {
                active: true,
                hands_free: sm.hands_free_active,
                level: 0.0,
            });
        }
        AtvvDirective::SendAndClose(cmd) => {
            if let Some(c) = conn {
                write_gatt_bytes(&c.tx_char, &cmd);
            }
            decoder.reset();
            enhancer.reset();
            callbacks.sink.lock().unwrap().clear_voice_buffer();
            callbacks.monitor.lock().unwrap().clear_voice_buffer();
            on_voice_session_stop(ime_state);
            if callbacks.play_cues.load(Ordering::Relaxed) {
                play_speaker_cue(&callbacks.monitor, false);
            }
            (callbacks.on_voice_state)(VoiceStateEvent {
                active: false,
                hands_free: false,
                level: 0.0,
            });
        }
    }
}

fn run_ble_worker(
    rx: mpsc::Receiver<WorkerMsg>,
    worker_tx: mpsc::Sender<WorkerMsg>,
    status: Arc<Mutex<RemoteStatus>>,
    callbacks: BleCallbacks,
) {
    let mut conn: Option<ActiveConnection> = None;
    let mut sm = AtvvStateMachine::new(
        VoiceMode::HoldToTalk,
        callbacks.max_handsfree_secs.load(Ordering::Relaxed),
    );
    let mut decoder = AdpcmDecoder::new(AdpcmMode::FramedV04);
    let mut enhancer = VoiceEnhancer::new(16_000);
    let mut ime_state = ImeSessionState {
        active: false,
        tapped_keys: None,
    };
    let mut last_level_emit = Instant::now();
    let mut logged_first_audio = false;

    let update_status = |st: RemoteStatus| {
        *status.lock().unwrap() = st.clone();
        (callbacks.on_status)(st);
    };

    while let Ok(msg) = rx.recv() {
        sm.max_handsfree_secs = callbacks.max_handsfree_secs.load(Ordering::Relaxed);
        match msg {
            WorkerMsg::Connect(device_id, voice_mode) => {
                sm.voice_mode = voice_mode;
                update_status(RemoteStatus {
                    connected: false,
                    connecting: true,
                    device_id: Some(device_id.clone()),
                    name: None,
                    battery: None,
                    error: None,
                });

                conn = None;
                match open_atvv_connection(&device_id, worker_tx.clone()) {
                    Ok((active, name, battery)) => {
                        let init_cmd = sm.on_connected();
                        write_gatt_bytes(&active.tx_char, &init_cmd);
                        conn = Some(active);
                        update_status(RemoteStatus {
                            connected: true,
                            connecting: false,
                            device_id: Some(device_id),
                            name: Some(name),
                            battery,
                            error: None,
                        });
                    }
                    Err(err) => {
                        log::warn!("BLE connect failed: {err}");
                        update_status(RemoteStatus {
                            connected: false,
                            connecting: false,
                            device_id: Some(device_id),
                            name: None,
                            battery: None,
                            error: Some(err),
                        });
                    }
                }
            }
            WorkerMsg::Disconnect => {
                conn = None;
                sm.on_disconnected();
                logged_first_audio = false;
                decoder.reset();
                enhancer.reset();
                callbacks.sink.lock().unwrap().clear_voice_buffer();
                callbacks.monitor.lock().unwrap().clear_voice_buffer();
                on_voice_session_stop(&mut ime_state);
                (callbacks.on_voice_state)(VoiceStateEvent {
                    active: false,
                    hands_free: false,
                    level: 0.0,
                });
                update_status(RemoteStatus::default());
            }
            WorkerMsg::SetVoiceMode(mode) => {
                let d = sm.set_voice_mode(mode);
                apply_directive(d, &conn, &mut decoder, &mut enhancer, &sm, &mut ime_state, &callbacks);
            }
            WorkerMsg::VoiceButton(pressed) => {
                let d = sm.on_voice_button(pressed, Instant::now());
                apply_directive(d, &conn, &mut decoder, &mut enhancer, &sm, &mut ime_state, &callbacks);
            }
            WorkerMsg::ToggleManual => {
                let d = sm.toggle_manual(Instant::now());
                apply_directive(d, &conn, &mut decoder, &mut enhancer, &sm, &mut ime_state, &callbacks);
            }
            WorkerMsg::CtlPacket(bytes) => {
                // Flush BthPort ETW immediately when ATVV signals activity (~3ms from button press)
                crate::input::flush_etw_now();
                log::info!("ATVV CTL packet ({}B): {:02X?}", bytes.len(), bytes);
                let d = sm.on_ctl_packet(&bytes, Instant::now());
                if matches!(d, AtvvDirective::MicOpened | AtvvDirective::SendAndOpen(_)) {
                    logged_first_audio = false;
                }
                decoder.set_mode(sm.adpcm_mode);
                apply_directive(d, &conn, &mut decoder, &mut enhancer, &sm, &mut ime_state, &callbacks);
            }
            WorkerMsg::AudioPacket(bytes) => {
                let mut pcm = decoder.push_chunk(&bytes);
                if !pcm.is_empty() {
                    if !logged_first_audio {
                        logged_first_audio = true;
                        log::info!(
                            "ATVV audio streaming (first chunk: {} PCM samples @ {}Hz)",
                            pcm.len(),
                            sm.sample_rate
                        );
                    }
                    if callbacks.voice_enhance.load(Ordering::Relaxed) {
                        enhancer.set_sample_rate(sm.sample_rate);
                        enhancer.process(&mut pcm);
                    }
                    let gain = f32::from_bits(callbacks.voice_gain_bits.load(Ordering::Relaxed));
                    apply_gain_soft_clip(&mut pcm, gain);
                    let level = rms_level(&pcm);
                    callbacks.sink.lock().unwrap().push_pcm(&pcm, sm.sample_rate);
                    callbacks.monitor.lock().unwrap().push_pcm(&pcm, sm.sample_rate);
                    if last_level_emit.elapsed() >= Duration::from_millis(45) {
                        last_level_emit = Instant::now();
                        (callbacks.on_voice_state)(VoiceStateEvent {
                            active: sm.mic_active,
                            hands_free: sm.hands_free_active,
                            level,
                        });
                    }
                }
            }
            WorkerMsg::ConnectionChanged(connected) => {
                let mut current = status.lock().unwrap().clone();
                if current.connected != connected {
                    current.connected = connected;
                    current.connecting = false;
                    if !connected {
                        sm.on_disconnected();
                        logged_first_audio = false;
                        decoder.reset();
                        enhancer.reset();
                        callbacks.sink.lock().unwrap().clear_voice_buffer();
                        callbacks.monitor.lock().unwrap().clear_voice_buffer();
                        on_voice_session_stop(&mut ime_state);
                        (callbacks.on_voice_state)(VoiceStateEvent {
                            active: false,
                            hands_free: false,
                            level: 0.0,
                        });
                    } else if let Some(c) = &conn {
                        let init_cmd = sm.on_connected();
                        write_gatt_bytes(&c.tx_char, &init_cmd);
                    }
                    update_status(current);
                }
            }
        }
    }
}
