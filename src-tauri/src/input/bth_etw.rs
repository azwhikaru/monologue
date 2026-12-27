//! Real-time `Microsoft-Windows-BTH-BTHPORT` ETW sniffer for G9N9N HID-over-GATT notifications.
//! Captures ATT Handle Value Notifications (`0x1B` on L2CAP CID `0x0004`) directly from the
//! Windows Bluetooth stack when Windows' built-in HOGP driver drops G9N9N REV 0110 reports.
//! Uses a 4KB single buffer + `EVENT_TRACE_CONTROL_FLUSH` (every 25ms AND on-demand from ATVV)
//! to eliminate Windows ETW's default 1-second flush delay.

use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use windows::core::{w, GUID, PWSTR};
use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
use windows::Win32::System::Diagnostics::Etw::{
    CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW,
    CONTROLTRACE_HANDLE, EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_RECORD,
    EVENT_TRACE_CONTROL_FLUSH, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW,
    EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE,
    PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, WNODE_FLAG_TRACED_GUID,
};

use crate::input::windows_hid::on_etw_hid_payload;

/// `{8A1F9517-3A8C-4A9E-A018-4F17A200F277}` — `Microsoft-Windows-BTH-BTHPORT`
const BTHPORT_GUID: GUID = GUID::from_u128(0x8a1f9517_3a8c_4a9e_a018_4f17a200f277);
/// Enable Channel 16 (HCI, `0x8000...`) and Channel 17 (`Read HCI Packet`, `0x4000...`).
const BTHPORT_KEYWORDS: u64 = 0xC000_0000_0000_0000;
const SESSION_NAME_STR: &str = "MonologueBthEtw";

const INVALID_PROCESSTRACE_HANDLE: u64 = u64::MAX;

static HID_HANDLE_START: AtomicU16 = AtomicU16::new(0x0020);
static HID_HANDLE_END: AtomicU16 = AtomicU16::new(0x002B);
static ETW_NEEDS_ADMIN: AtomicBool = AtomicBool::new(false);
static ETW_ACTIVE: AtomicBool = AtomicBool::new(false);
static ETW_SESSION_HANDLE: AtomicU64 = AtomicU64::new(0);
static ETW_STARTED: OnceLock<Arc<()>> = OnceLock::new();

pub fn set_hid_handle_range(start: u16, end: u16) {
    if start > 0 && end >= start {
        HID_HANDLE_START.store(start, Ordering::Release);
        HID_HANDLE_END.store(end, Ordering::Release);
        log::info!("Updated G9N9N HID ATT handle range: 0x{start:04X}..=0x{end:04X}");
    }
}

pub fn etw_needs_admin() -> bool {
    ETW_NEEDS_ADMIN.load(Ordering::Acquire)
}

pub fn etw_is_active() -> bool {
    ETW_ACTIVE.load(Ordering::Acquire)
}

/// Immediately flush the active ETW session buffer to minimize button highlight latency.
pub fn flush_now() {
    if !ETW_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let handle_val = ETW_SESSION_HANDLE.load(Ordering::Acquire);
    if handle_val == 0 {
        return;
    }
    let props_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
    let mut prop_buf = vec![0u8; props_size + 1024];
    let props = build_session_properties(&mut prop_buf, false);
    unsafe {
        let _ = ControlTraceW(
            CONTROLTRACE_HANDLE { Value: handle_val },
            w!("MonologueBthEtw"),
            props,
            EVENT_TRACE_CONTROL_FLUSH,
        );
    }
}

/// Pure-logic parser for an L2CAP ATT Handle Value Notification (`0x1B` on CID `0x0004`)
/// embedded inside a `Microsoft-Windows-BTH-BTHPORT` ETW event payload.
/// Returns `(att_handle, value_bytes)` if matched.
pub fn parse_bthport_att_notification(data: &[u8]) -> Option<(u16, &[u8])> {
    if data.len() < 7 {
        return None;
    }

    let mut fallback: Option<(u16, &[u8])> = None;

    for pos in 0..=data.len().saturating_sub(7) {
        let l2cap_len = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
        let cid = u16::from_le_bytes([data[pos + 2], data[pos + 3]]);

        if cid != 0x0004 || !(4..=32).contains(&l2cap_len) {
            continue;
        }
        if pos + 4 + l2cap_len != data.len() {
            continue;
        }
        if data[pos + 4] != 0x1B {
            continue;
        }

        let att_handle = u16::from_le_bytes([data[pos + 5], data[pos + 6]]);
        let value = &data[pos + 7..pos + 4 + l2cap_len];

        // Prefer exact HCI ACL length header match immediately preceding L2CAP length
        if pos >= 2 {
            let acl_len = u16::from_le_bytes([data[pos - 2], data[pos - 1]]) as usize;
            if acl_len == l2cap_len + 4 {
                return Some((att_handle, value));
            }
        }
        if fallback.is_none() {
            fallback = Some((att_handle, value));
        }
    }

    fallback
}

unsafe extern "system" fn etw_event_callback(record: *mut EVENT_RECORD) {
    let Some(ev) = record.as_ref() else {
        return;
    };
    let event_id = ev.EventHeader.EventDescriptor.Id;
    // Skip outgoing host -> remote HCI writes (Event ID 263)
    if event_id == 263 {
        return;
    }
    if ev.UserData.is_null() || ev.UserDataLength == 0 {
        return;
    }
    let slice = std::slice::from_raw_parts(ev.UserData as *const u8, ev.UserDataLength as usize);
    let Some((att_handle, value)) = parse_bthport_att_notification(slice) else {
        return;
    };

    // Ignore ATVV service handles (0x0038..=0x0040)
    if (0x0038..=0x0040).contains(&att_handle) {
        return;
    }

    let start = HID_HANDLE_START.load(Ordering::Acquire);
    let end = HID_HANDLE_END.load(Ordering::Acquire);
    if !(start..=end).contains(&att_handle) {
        log::info!(
            "ETW ATT notif (outside HID range 0x{start:04X}..=0x{end:04X}): id={event_id} handle=0x{att_handle:04X} value={value:02X?}"
        );
        return;
    }

    log::info!("ETW ATT HID id={event_id} handle=0x{att_handle:04X} value={value:02X?}");
    on_etw_hid_payload(value);
}

fn build_session_properties(
    buf: &mut [u8],
    no_per_cpu_buffering: bool,
) -> *mut EVENT_TRACE_PROPERTIES {
    buf.fill(0);
    let props_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
    let props = buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    let mut mode = EVENT_TRACE_REAL_TIME_MODE;
    if no_per_cpu_buffering {
        mode |= EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING;
    }
    unsafe {
        (*props).Wnode.BufferSize = buf.len() as u32;
        (*props).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*props).Wnode.ClientContext = 1; // QPC clock
        (*props).BufferSize = 4; // 4 KB minimum for lowest latency
        (*props).MinimumBuffers = 2;
        (*props).MaximumBuffers = 16;
        (*props).FlushTimer = 1;
        (*props).LogFileMode = mode;
        (*props).LoggerNameOffset = props_size as u32;
    }
    props
}

pub fn start_bth_etw_listener() {
    if ETW_STARTED.set(Arc::new(())).is_err() {
        return;
    }

    let _ = std::thread::Builder::new()
        .name("monologue-bth-etw".into())
        .spawn(|| unsafe {
            let props_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
            let total_size = props_size + 1024;
            let mut prop_buf = vec![0u8; total_size];
            let session_name = w!("MonologueBthEtw");

            // Clean up any leftover session with the same name from a prior run
            let stop_props = build_session_properties(&mut prop_buf, false);
            let _ = ControlTraceW(
                CONTROLTRACE_HANDLE::default(),
                session_name,
                stop_props,
                EVENT_TRACE_CONTROL_STOP,
            );

            // Try low-latency single-buffer mode first; fall back if rejected on this OS build
            let mut session_handle = CONTROLTRACE_HANDLE::default();
            let mut use_no_per_cpu = true;
            let mut err = StartTraceW(
                &mut session_handle,
                session_name,
                build_session_properties(&mut prop_buf, true),
            );
            if err.0 != 0 && err.0 != ERROR_ACCESS_DENIED.0 {
                log::warn!(
                    "StartTraceW with NO_PER_PROCESSOR_BUFFERING failed (err={}), retrying default buffering",
                    err.0
                );
                use_no_per_cpu = false;
                err = StartTraceW(
                    &mut session_handle,
                    session_name,
                    build_session_properties(&mut prop_buf, false),
                );
            }

            if err.0 == ERROR_ACCESS_DENIED.0 {
                ETW_NEEDS_ADMIN.store(true, Ordering::Release);
                ETW_ACTIVE.store(false, Ordering::Release);
                log::warn!("BthPort ETW requires administrator privileges");
                return;
            }
            if err.0 != 0 {
                ETW_ACTIVE.store(false, Ordering::Release);
                log::warn!("BthPort ETW StartTraceW failed: err={}", err.0);
                return;
            }

            let enable_err = EnableTraceEx2(
                session_handle,
                &BTHPORT_GUID,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                5, // TRACE_LEVEL_VERBOSE
                BTHPORT_KEYWORDS,
                0,
                0,
                None,
            );
            if enable_err.0 != 0 {
                log::warn!("BthPort ETW EnableTraceEx2 failed: err={}", enable_err.0);
                let _ = ControlTraceW(
                    session_handle,
                    session_name,
                    build_session_properties(&mut prop_buf, false),
                    EVENT_TRACE_CONTROL_STOP,
                );
                return;
            }

            ETW_SESSION_HANDLE.store(session_handle.Value, Ordering::Release);
            ETW_NEEDS_ADMIN.store(false, Ordering::Release);
            ETW_ACTIVE.store(true, Ordering::Release);
            log::info!(
                "BthPort ETW active (session={SESSION_NAME_STR}, buf=4KB, no_per_cpu={use_no_per_cpu}, flush=25ms, keywords=0x{BTHPORT_KEYWORDS:016X})"
            );

            // Lightweight background flusher guarantees <=25ms latency for press and release edges
            let _ = std::thread::Builder::new()
                .name("monologue-bth-flush".into())
                .spawn(|| {
                    while ETW_ACTIVE.load(Ordering::Acquire) {
                        std::thread::sleep(Duration::from_millis(25));
                        flush_now();
                    }
                });

            let mut logger_name_w: Vec<u16> =
                SESSION_NAME_STR.encode_utf16().chain(Some(0)).collect();
            let mut logfile = EVENT_TRACE_LOGFILEW::default();
            logfile.LoggerName = PWSTR(logger_name_w.as_mut_ptr());
            logfile.Anonymous1.ProcessTraceMode =
                PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            logfile.Anonymous2.EventRecordCallback = Some(etw_event_callback);

            let trace_handle = OpenTraceW(&mut logfile);
            if trace_handle.Value == INVALID_PROCESSTRACE_HANDLE {
                ETW_ACTIVE.store(false, Ordering::Release);
                ETW_SESSION_HANDLE.store(0, Ordering::Release);
                log::warn!("BthPort ETW OpenTraceW failed");
                let _ = ControlTraceW(
                    session_handle,
                    session_name,
                    build_session_properties(&mut prop_buf, false),
                    EVENT_TRACE_CONTROL_STOP,
                );
                return;
            }

            let proc_err = ProcessTrace(&[trace_handle], None, None);
            log::info!("BthPort ETW ProcessTrace exited: err={}", proc_err.0);
            ETW_ACTIVE.store(false, Ordering::Release);
            ETW_SESSION_HANDLE.store(0, Ordering::Release);
            let _ = CloseTrace(trace_handle);
            let _ = ControlTraceW(
                session_handle,
                session_name,
                build_session_properties(&mut prop_buf, false),
                EVENT_TRACE_CONTROL_STOP,
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_h4_prefixed_att_notification() {
        let pkt = [
            0x02, 0x40, 0x00, 0x09, 0x00, 0x05, 0x00, 0x04, 0x00, 0x1B, 0x24, 0x00, 0x42, 0x00,
        ];
        let parsed = parse_bthport_att_notification(&pkt);
        assert_eq!(parsed, Some((0x0024, &[0x42, 0x00][..])));
    }

    #[test]
    fn parses_raw_acl_and_prefixed_frames() {
        let pkt = [
            0xAA, 0xBB, 0xCC, 0xDD, 0x09, 0x00, 0x05, 0x00, 0x04, 0x00, 0x1B, 0x27, 0x00, 0x00,
            0x00,
        ];
        assert_eq!(
            parse_bthport_att_notification(&pkt),
            Some((0x0027, &[0x00, 0x00][..]))
        );
    }

    #[test]
    fn rejects_invalid_cid_opcode_and_truncated() {
        let bad_cid = [
            0x02, 0x40, 0x00, 0x09, 0x00, 0x05, 0x00, 0x05, 0x00, 0x1B, 0x24, 0x00, 0x42, 0x00,
        ];
        assert_eq!(parse_bthport_att_notification(&bad_cid), None);

        let bad_op = [
            0x02, 0x40, 0x00, 0x09, 0x00, 0x05, 0x00, 0x04, 0x00, 0x1D, 0x24, 0x00, 0x42, 0x00,
        ];
        assert_eq!(parse_bthport_att_notification(&bad_op), None);

        let trunc = [0x02, 0x40, 0x00, 0x09, 0x00, 0x05, 0x00, 0x04, 0x00, 0x1B, 0x24];
        assert_eq!(parse_bthport_att_notification(&trunc), None);
    }
}
