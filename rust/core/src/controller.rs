//! Controller transport selection, report state, and automatic USB probe parking.
use crate::device_status::esp_timer_get_time;
mod sdk;
use crate::exclusive::Critical;
use core::{
    ffi::c_char,
    sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::SeqCst},
};
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Transport {
    Ble = 0,
    Usb = 1,
    Wired = 2,
}

impl TryFrom<u32> for Transport {
    type Error = ();
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Ble),
            1 => Ok(Self::Usb),
            2 => Ok(Self::Wired),
            _ => Err(()),
        }
    }
}

fn active() -> Transport {
    Transport::try_from(ACTIVE.load(SeqCst)).unwrap_or(Transport::Ble)
}
fn saved() -> Transport {
    Transport::try_from(SAVED.load(SeqCst)).unwrap_or(Transport::Ble)
}
const INVALID_STATE: i32 = 0x103;
const NOT_SUPPORTED: i32 = 0x106;
const TIMEOUT: i32 = 0x107;
const PROBE_US: i64 = 2_000_000;
static SAVED: AtomicU32 = AtomicU32::new(Transport::Ble as u32);
static ACTIVE: AtomicU32 = AtomicU32::new(Transport::Ble as u32);
static RUNNING: AtomicBool = AtomicBool::new(false);
static CONSOLE: AtomicBool = AtomicBool::new(false);
static BLUETOOTH: AtomicBool = AtomicBool::new(false);
static PARKED: AtomicBool = AtomicBool::new(false);
static IGNORE_DP: AtomicBool = AtomicBool::new(false);
static PLUG_WAKE: AtomicBool = AtomicBool::new(false);
static USB_MASK: AtomicU8 = AtomicU8::new(0);
static USB_SEEN: AtomicBool = AtomicBool::new(false);
static USB_REPORTS: AtomicU32 = AtomicU32::new(0);
// The menu/application task owns the USB lifecycle and its probe deadline.
static PROBE_UNTIL: Critical<i64> = Critical::new(0);
unsafe extern "C" {
    fn ble_gamepad_start() -> i32;
    fn ble_gamepad_stop() -> i32;
    fn ble_gamepad_connected() -> bool;
    fn ble_gamepad_raw() -> u8;
    fn ble_gamepad_reports() -> u32;
    fn wired_pad_start() -> i32;
    fn wired_pad_active() -> bool;
    fn wired_pad_mask() -> u8;
    fn wired_pad_reports() -> u32;
    fn input_watch_wake();
    fn usb_gamepad_stop() -> i32;
    fn usb_gamepad_running() -> bool;
    fn usb_detect_begin() -> i32;
    fn usb_detect_end();
    fn usb_detect_plugged() -> bool;
    fn usb_detect_wakeup(on: bool) -> i32;
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_transport_name(transport: u32) -> *const c_char {
    match Transport::try_from(transport).unwrap_or(Transport::Ble) {
        Transport::Usb => c"usb".as_ptr(),
        Transport::Wired => c"wired".as_ptr(),
        _ => c"ble".as_ptr(),
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_controller_usb_report(mask: u8) {
    USB_MASK.store(mask, SeqCst);
    USB_SEEN.store(true, SeqCst);
    USB_REPORTS.fetch_add(1, SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_controller_usb_disconnected() {
    USB_MASK.store(0, SeqCst);
    USB_SEEN.store(false, SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_bluetooth_started() -> bool {
    BLUETOOTH.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_connected() -> bool {
    if sdk::diagnostic() >= 0 {
        return true;
    }
    let active = active();
    if !RUNNING.load(SeqCst) || (active == Transport::Usb && CONSOLE.load(SeqCst)) {
        return false;
    }
    match active {
        // SAFETY: The running wired driver exposes its active flag by value.
        Transport::Wired => unsafe { wired_pad_active() },
        // SAFETY: The USB running predicate needs no handle and does not read the report buffer.
        Transport::Usb => (unsafe { usb_gamepad_running() }) && USB_SEEN.load(SeqCst),
        // SAFETY: The selected BLE transport publishes connection status independently of report data.
        Transport::Ble => unsafe { ble_gamepad_connected() },
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_remote_connected() -> bool {
    active() != Transport::Wired && controller_connected()
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_raw() -> u8 {
    let simulated = sdk::diagnostic();
    if simulated >= 0 {
        return simulated as u8;
    }
    if !controller_connected() {
        return 0;
    }
    match active() {
        // SAFETY: The connected wired driver returns its current mask by value.
        Transport::Wired => unsafe { wired_pad_mask() },
        Transport::Usb => USB_MASK.load(SeqCst),
        // SAFETY: The BLE getter copies the latest mask without lending its report storage.
        Transport::Ble => unsafe { ble_gamepad_raw() },
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_reports() -> u32 {
    match active() {
        // SAFETY: The wired report counter is a scalar snapshot and requires no caller buffer.
        Transport::Wired => unsafe { wired_pad_reports() },
        Transport::Usb => USB_REPORTS.load(SeqCst),
        // SAFETY: The BLE driver returns a scalar count even when no report has arrived.
        Transport::Ble => unsafe { ble_gamepad_reports() },
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_status() -> u32 {
    let active = active();
    if active == Transport::Usb && CONSOLE.load(SeqCst) {
        return 6;
    }
    if active == Transport::Wired {
        return 7;
    }
    let base = if active == Transport::Usb { 3 } else { 0 };
    base + if !controller_running() {
        0
    } else if controller_connected() {
        2
    } else {
        1
    }
}

mod transport;
pub use transport::{
    controller_load, controller_needs_restart, controller_request_console, controller_running,
    controller_save, controller_saved, controller_select, controller_start, controller_toggle_usb,
    controller_transport,
};
use transport::{start_and_log, stop_transport};
mod parking;
use parking::attach;
pub use parking::{
    controller_host_running, controller_menu_deadline, controller_menu_service, controller_parked,
    controller_plug_pending, controller_plug_wakeup, controller_wake,
};
