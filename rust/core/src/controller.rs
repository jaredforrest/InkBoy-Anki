//! Controller transport selection, report state, and automatic USB probe parking.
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
    fn inkboy_controller_usb_start() -> i32;
    fn inkboy_controller_load(settings: u32) -> u8;
    fn inkboy_controller_save(transport: u8) -> i32;
    fn inkboy_controller_log(transport: u32, error: i32, warning: bool);
    fn inkboy_controller_log_access(serial: bool, error: i32);
    fn inkboy_controller_log_park(error: i32, after_probe: bool, ignore: bool);
    fn inkboy_controller_diagnostic() -> i32;
    fn inkboy_controller_watch(on: bool);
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
    fn esp_timer_get_time() -> i64;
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
fn start_transport(transport: Transport) -> i32 {
    if transport == Transport::Ble {
        BLUETOOTH.store(true, SeqCst);
        return unsafe { ble_gamepad_start() };
    }
    if transport == Transport::Wired {
        let error = unsafe { wired_pad_start() };
        if error == 0 {
            unsafe {
                input_watch_wake();
            }
        }
        return error;
    }
    if CONSOLE.load(SeqCst) {
        return 0;
    }
    let error = unsafe { inkboy_controller_usb_start() };
    if error == 0 {
        let deadline = unsafe { esp_timer_get_time() } + PROBE_US;
        PROBE_UNTIL.with(|until| *until = deadline);
    }
    error
}
fn stop_transport(transport: Transport) -> i32 {
    if transport == Transport::Ble {
        return unsafe { ble_gamepad_stop() };
    }
    if transport == Transport::Wired {
        return NOT_SUPPORTED;
    }
    let mut error = TIMEOUT;
    for _ in 0..3 {
        if error != TIMEOUT {
            break;
        }
        error = unsafe { usb_gamepad_stop() };
    }
    if error == 0 {
        inkboy_controller_usb_disconnected();
    }
    error
}
fn start_and_log(transport: Transport) -> i32 {
    let error = start_transport(transport);
    RUNNING.store(error == 0, SeqCst);
    if error == 0 {
        ACTIVE.store(transport as u32, SeqCst);
    }
    unsafe {
        inkboy_controller_log(transport as u32, error, false);
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_save(transport: u32) -> i32 {
    let Ok(transport) = Transport::try_from(transport) else {
        return 0x102;
    };
    save_transport(transport)
}
fn save_transport(transport: Transport) -> i32 {
    let error = unsafe { inkboy_controller_save(transport as u8) };
    if error == 0 {
        SAVED.store(transport as u32, SeqCst);
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_load(settings: u32) {
    let stored = unsafe { inkboy_controller_load(settings) };
    let saved = Transport::try_from(u32::from(stored)).unwrap_or(Transport::Ble);
    CONSOLE.store(false, SeqCst);
    SAVED.store(saved as u32, SeqCst);
    ACTIVE.store(saved as u32, SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_transport() -> u32 {
    active() as u32
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_saved() -> u32 {
    saved() as u32
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_running() -> bool {
    RUNNING.load(SeqCst) || PARKED.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_start() -> i32 {
    let saved = saved();
    let error = start_and_log(saved);
    if error != 0 && saved != Transport::Ble {
        start_and_log(Transport::Ble)
    } else {
        error
    }
}
fn attach() {
    if !PARKED.load(SeqCst) {
        return;
    }
    unsafe {
        inkboy_controller_watch(false);
        usb_detect_end();
    }
    PARKED.store(false, SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_wake() {
    if PARKED.load(SeqCst) {
        attach();
        start_and_log(Transport::Usb);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_needs_restart(transport: u32) -> bool {
    match Transport::try_from(transport) {
        Ok(value) => needs_restart(value),
        Err(()) => true,
    }
}
fn needs_restart(transport: Transport) -> bool {
    (transport == Transport::Wired) != (saved() == Transport::Wired)
        || (transport == Transport::Wired && active() != transport)
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_select(transport: u32) -> i32 {
    let Ok(transport) = Transport::try_from(transport) else {
        return 0x102;
    };
    controller_wake();
    let previous = active();
    if needs_restart(transport) {
        return INVALID_STATE;
    }
    if transport == previous && RUNNING.load(SeqCst) {
        return if transport == saved() {
            0
        } else {
            save_transport(transport)
        };
    }
    let error = if RUNNING.load(SeqCst) {
        stop_transport(previous)
    } else {
        0
    };
    if error != 0 {
        unsafe {
            inkboy_controller_log(transport as u32, error, true);
        }
        return error;
    }
    RUNNING.store(false, SeqCst);
    let mut error = save_transport(transport);
    if error == 0 {
        CONSOLE.store(false, SeqCst);
        error = start_and_log(transport);
    }
    if error != 0 {
        save_transport(previous);
        start_and_log(previous);
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_request_console() {
    CONSOLE.store(true, SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_toggle_usb() -> i32 {
    if active() != Transport::Usb {
        return 0;
    }
    let error = if PARKED.load(SeqCst) {
        attach();
        RUNNING.store(true, SeqCst);
        CONSOLE.store(true, SeqCst);
        0
    } else if !CONSOLE.load(SeqCst) {
        let error = stop_transport(Transport::Usb);
        if error == 0 {
            CONSOLE.store(true, SeqCst);
        }
        error
    } else {
        CONSOLE.store(false, SeqCst);
        let error = start_transport(Transport::Usb);
        if error != 0 {
            CONSOLE.store(!unsafe { usb_gamepad_running() }, SeqCst);
        }
        error
    };
    unsafe {
        inkboy_controller_log_access(CONSOLE.load(SeqCst), error);
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_bluetooth_started() -> bool {
    BLUETOOTH.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_connected() -> bool {
    if unsafe { inkboy_controller_diagnostic() } >= 0 {
        return true;
    }
    let active = active();
    if !RUNNING.load(SeqCst) || (active == Transport::Usb && CONSOLE.load(SeqCst)) {
        return false;
    }
    match active {
        Transport::Wired => unsafe { wired_pad_active() },
        Transport::Usb => (unsafe { usb_gamepad_running() }) && USB_SEEN.load(SeqCst),
        Transport::Ble => unsafe { ble_gamepad_connected() },
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_remote_connected() -> bool {
    active() != Transport::Wired && controller_connected()
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_raw() -> u8 {
    let simulated = unsafe { inkboy_controller_diagnostic() };
    if simulated >= 0 {
        return simulated as u8;
    }
    if !controller_connected() {
        return 0;
    }
    match active() {
        Transport::Wired => unsafe { wired_pad_mask() },
        Transport::Usb => USB_MASK.load(SeqCst),
        Transport::Ble => unsafe { ble_gamepad_raw() },
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_reports() -> u32 {
    match active() {
        Transport::Wired => unsafe { wired_pad_reports() },
        Transport::Usb => USB_REPORTS.load(SeqCst),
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
fn detecting() -> bool {
    active() == Transport::Usb && !CONSOLE.load(SeqCst)
}
fn park(after_probe: bool) -> bool {
    let mut error = stop_transport(Transport::Usb);
    if error == 0 {
        RUNNING.store(false, SeqCst);
        error = unsafe { usb_detect_begin() };
        if error != 0 {
            start_and_log(Transport::Usb);
        }
    }
    if error != 0 {
        PROBE_UNTIL.with(|until| *until = i64::MAX);
    } else {
        PARKED.store(true, SeqCst);
        let ignore = after_probe && unsafe { usb_detect_plugged() };
        IGNORE_DP.store(ignore, SeqCst);
        if !ignore {
            unsafe {
                inkboy_controller_watch(true);
            }
        }
    }
    unsafe {
        inkboy_controller_log_park(error, after_probe, IGNORE_DP.load(SeqCst));
    }
    error == 0
}
fn probe() {
    attach();
    if start_and_log(Transport::Usb) != 0 && unsafe { usb_detect_begin() } == 0 {
        PARKED.store(true, SeqCst);
        IGNORE_DP.store(true, SeqCst);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_menu_service() -> bool {
    if !detecting() {
        return false;
    }
    if !PARKED.load(SeqCst) {
        if !RUNNING.load(SeqCst) {
            return false;
        }
        if controller_connected() {
            PROBE_UNTIL.with(|until| *until = 0);
            return false;
        }
        let deadline = PROBE_UNTIL.with(|until| *until);
        if unsafe { esp_timer_get_time() } < deadline || !park(deadline != 0) {
            return false;
        }
        if IGNORE_DP.load(SeqCst) || !unsafe { usb_detect_plugged() } {
            return true;
        }
    } else if IGNORE_DP.load(SeqCst) {
        if !unsafe { usb_detect_plugged() } {
            IGNORE_DP.store(false, SeqCst);
            unsafe {
                inkboy_controller_watch(true);
            }
        }
        return false;
    } else if !unsafe { usb_detect_plugged() } {
        unsafe {
            inkboy_controller_watch(true);
        }
        return false;
    }
    probe();
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_menu_deadline() -> i64 {
    if detecting() && RUNNING.load(SeqCst) && !controller_connected() {
        PROBE_UNTIL.with(|until| *until)
    } else {
        i64::MAX
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_parked() -> bool {
    PARKED.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_plug_pending() -> bool {
    controller_parked()
        && detecting()
        && (unsafe { usb_detect_plugged() } != IGNORE_DP.load(SeqCst))
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_host_running() -> bool {
    unsafe { usb_gamepad_running() }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_plug_wakeup(enable: bool) -> i32 {
    if !enable {
        if !PLUG_WAKE.swap(false, SeqCst) {
            return 0;
        }
        return unsafe { usb_detect_wakeup(false) };
    }
    if !controller_parked() || IGNORE_DP.load(SeqCst) || !detecting() {
        return 0;
    }
    let error = unsafe { usb_detect_wakeup(true) };
    PLUG_WAKE.store(error == 0, SeqCst);
    error
}
