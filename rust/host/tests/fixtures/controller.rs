//! One transport transition per isolated host process.
#[path = "support/controller_boot.rs"]
mod startup;
use crate::{fake_ble_gamepad::*, fake_usb_gamepad::*, firmware::controller::*};
use std::ffi::{CStr, c_char};
const BLE: u32 = 0;
const USB: u32 = 1;
const TIMEOUT: i32 = 0x107;
const SPACE: *const c_char = c"gamepad".as_ptr();
const KEY: *const c_char = c"controller".as_ptr();
unsafe extern "C" {
    fn host_fakes_reset();
    fn host_nvs_seed(
        space: *const c_char,
        key: *const c_char,
        kind: i32,
        value: *const u8,
        len: usize,
    );
    fn nvs_open(space: *const c_char, mode: i32, out: *mut u32) -> i32;
    fn host_nvs_u8(space: *const c_char, key: *const c_char) -> u8;
    fn host_log_count(message: *const c_char) -> u32;
    fn host_trace_position(event: *const c_char) -> i32;
    fn host_trace_clear();
    static mut host_nvs_set_error: i32;
}
fn boot(saved: Option<u8>) {
    // Each case runs synchronously with its own process-local fakes.
    // SAFETY: The host owns its fake transports and resets them before the first selection.
    unsafe {
        host_fakes_reset();
        fake_usb_reset();
        fake_ble_started = false;
        fake_ble_starts = 0;
        fake_ble_stops = 0;
        fake_ble_start_error = 0;
        fake_ble_stop_error = 0;
        if let Some(value) = saved {
            host_nvs_seed(SPACE, KEY, 1, &value, 1)
        }
        let mut handle = 0;
        assert_eq!(nvs_open(SPACE, 1, &mut handle), 0);
        controller_load(handle);
    }
}
fn saved() -> u32 {
    // SAFETY: Both NVS keys are static terminated strings and the emulated store is idle.
    unsafe { host_nvs_u8(SPACE, KEY).into() }
}
fn logged(line: &CStr) {
    assert_eq!(unsafe { host_log_count(line.as_ptr()) }, 1)
}
fn usb() {
    boot(Some(1));
    assert_eq!(controller_start(), 0);
}
fn switch(to: u32, stop: &CStr, start: &CStr) {
    boot(Some((1 - to) as u8));
    assert_eq!(controller_start(), 0);
    // SAFETY: Clear only this scenario's trace before the next synchronous selection.
    unsafe { host_trace_clear() };
    assert_eq!(controller_select(to), 0);
    // SAFETY: Both borrowed C trace keys remain alive for the ordered lookup.
    let at = unsafe { host_trace_position(stop.as_ptr()) };
    assert!(at >= 0 && at < unsafe { host_trace_position(start.as_ptr()) });
    assert_eq!(unsafe { fake_ble_started }, to == BLE);
    assert_eq!(usb_gamepad_running(), to == USB);
    assert!(controller_running() && controller_transport() == to && saved() == to);
}
fn retries() {
    usb();
    // SAFETY: The scenario sets the USB timeout count before initiating the switch.
    unsafe { fake_usb_stop_timeouts = 2 };
    assert_eq!(controller_select(BLE), 0);
    assert!(unsafe { fake_usb_stops == 3 && fake_ble_started });
    usb();
    // SAFETY: No USB worker mutates the injected retry budget during the test.
    unsafe { fake_usb_stop_timeouts = 5 };
    assert_eq!(controller_select(BLE), TIMEOUT);
    assert!(unsafe { fake_usb_stops == 3 && fake_ble_starts == 0 });
    assert!(controller_running() && controller_transport() == USB && saved() == USB);
    logged(c"PLAYER_CONTROLLER,transport,ble,result,ESP_ERR");
    // SAFETY: Restore completion on the same thread that exhausted the retry budget.
    unsafe { fake_usb_stop_timeouts = 0 };
    assert!(controller_select(BLE) == 0 && unsafe { fake_ble_started });
}
fn start_failure() {
    boot(None);
    assert_eq!(controller_start(), 0);
    // SAFETY: The USB start result is scripted before invoking the controller.
    unsafe { fake_usb_start_error = -1 };
    assert_eq!(controller_select(USB), -1);
    assert!(controller_running() && controller_transport() == BLE && saved() == BLE);
    assert!(unsafe { fake_ble_started && fake_ble_starts == 2 });
    // SAFETY: Set the BLE failure on the only thread driving transport fallback.
    unsafe { fake_ble_start_error = -1 };
    assert_eq!(controller_select(USB), -1);
    assert!(
        !controller_running() && !controller_connected() && controller_raw() == 0 && saved() == BLE
    );
    // SAFETY: Restore mock start results between synchronous controller operations.
    unsafe {
        fake_ble_start_error = 0;
        fake_usb_start_error = 0;
    }
    assert!(controller_select(BLE) == 0 && controller_running() && unsafe { fake_ble_started });
}
fn console() {
    use std::{
        ffi::c_void,
        ptr::{fn_addr_eq, null_mut},
    };
    type Logger = unsafe extern "C" fn(*const c_char, *mut c_void) -> i32;
    unsafe extern "C" {
        fn esp_log_set_vprintf(logger: Logger) -> Logger;
    }
    extern "C" fn sentinel(_: *const c_char, _: *mut c_void) -> i32 {
        42
    }
    boot(Some(1));
    // SAFETY: The static sentinel has the logger ABI and this host process owns its logger.
    let original = unsafe { esp_log_set_vprintf(sentinel) };
    assert_eq!(controller_start(), 0);
    // SAFETY: The same sentinel remains callable while capturing the installed callback.
    let during = unsafe { esp_log_set_vprintf(sentinel) };
    assert!(!fn_addr_eq(during, sentinel as Logger) && !fn_addr_eq(during, original));
    assert_eq!(unsafe { during(c"lost %d".as_ptr(), null_mut()) }, 0);
    // SAFETY: Restore the live C callback returned by the fake logger exchange.
    unsafe {
        esp_log_set_vprintf(during);
    }
    fake_usb_release_console();
    assert_eq!(controller_select(BLE), 0);
    assert!(fn_addr_eq(
        unsafe { esp_log_set_vprintf(original) },
        sentinel as Logger
    ));
}
fn reports() {
    usb();
    assert!(!controller_connected() && controller_raw() == 0 && controller_reports() == 0);
    for (mask, count) in [(0x41, 1), (0, 2)] {
        fake_usb_report(mask);
        assert!(
            controller_connected() && controller_raw() == mask && controller_reports() == count
        );
    }
    fake_usb_report(0x80);
    fake_usb_unplug();
    fake_usb_unplug();
    assert!(!controller_connected() && controller_raw() == 0);
    fake_usb_report(8);
    assert!(controller_connected() && controller_raw() == 8);
    assert!(controller_select(BLE) == 0 && controller_raw() == 0);
    // SAFETY: This fixture supplies the raw button byte before polling the controller.
    unsafe { fake_ble_raw = 0x22 };
    assert!(controller_connected() && controller_raw() == 0x22);
}
fn toggle() {
    usb();
    fake_usb_report(1);
    assert!(controller_connected() && controller_status() == 5);
    let before = saved();
    assert!(controller_toggle_usb() == 0 && !usb_gamepad_running() && !controller_connected());
    assert!(controller_transport() == USB && controller_running() && controller_status() == 6);
    assert!(saved() == before && unsafe { fake_ble_starts == 0 });
    assert!(controller_toggle_usb() == 0 && usb_gamepad_running() && controller_status() == 4);
    fake_usb_report(2);
    assert!(controller_raw() == 2 && saved() == before);
    // SAFETY: Inject retries into the idle USB fake before requesting the toggle.
    unsafe { fake_usb_stop_timeouts = 3 };
    assert!(controller_toggle_usb() == TIMEOUT && usb_gamepad_running());
    // SAFETY: The test thread clears retries before trying the toggle again.
    unsafe { fake_usb_stop_timeouts = 0 };
    assert!(controller_toggle_usb() == 0 && !usb_gamepad_running());
    assert!(controller_select(BLE) == 0 && unsafe { fake_ble_started });
    assert!(controller_toggle_usb() == 0 && unsafe { fake_ble_started } && !usb_gamepad_running());
}
#[unsafe(no_mangle)]
pub extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The host runner provides a terminated argument in the checked argv slot.
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"manual_toggle" => toggle(),
        b"boot_console" => startup::boot_console(),
        b"saved_ble" => startup::saved_ble(),
        b"saved_usb" => startup::saved_usb(),
        b"range" => startup::range(),
        b"fallback" => startup::fallback(),
        b"ble_to_usb" => startup::ble_to_usb(),
        b"usb_to_ble" => startup::usb_to_ble(),
        b"stop_timeout" => retries(),
        b"start_failure" => start_failure(),
        b"save_failure" => startup::save_failure(),
        b"console" => console(),
        b"reports" => reports(),
        _ => panic!("unknown controller case"),
    }
    0
}
