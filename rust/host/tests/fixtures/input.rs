//! Published wiring, saved mappings and unplug behavior for both remote transports.
use crate::{fake_ble_gamepad::*, fake_screen::*, fake_usb_gamepad::*, firmware::controller::*};
use std::ffi::{CStr, c_char, c_void};
const BLE: u8 = 0;
const USB: u8 = 1;
const DOWN: u8 = 128;
const DEFAULT: [u8; 8] = [DOWN, 32, 64, 16, 4, 2, 1, 8];
const REMAPPED: [u8; 8] = [DOWN, 16, 32, 64, 2, 1, 8, 4];
const SAVED: [u8; 8] = [0x20, 0x10, 0x80, 0x40, 0x02, 0x04, 0x08, 0x01];
const SPACE: *const c_char = c"gamepad".as_ptr();
const KEY: *const c_char = c"buttons".as_ptr();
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
    fn host_nvs_find(space: *const c_char, key: *const c_char) -> *const c_void;
    fn host_log_count(message: *const c_char) -> u32;
    static mut host_nvs_commits: u32;
    fn input_buttons() -> u8;
    fn input_load_mapping(handle: u32);
    fn input_connected() -> bool;
    fn input_mapping_valid() -> bool;
    fn input_report_count() -> u32;
    fn input_wait_controller() -> bool;
}
fn open(transport: u8) -> u32 {
    let mut handle = 0;
    // SAFETY: Reset this scenario's emulated storage before opening the mapping namespace.
    unsafe {
        host_fakes_reset();
        host_nvs_seed(SPACE, c"controller".as_ptr(), 1, &transport, 1);
        fake_usb_reset();
        fake_screen_message_ok = true;
        fake_screen_messages = 0;
        assert_eq!(nvs_open(SPACE, 1, &mut handle), 0);
    }
    controller_load(handle);
    assert_eq!(controller_start(), 0);
    handle
}
fn mapping(handle: u32, bytes: &[u8]) {
    // SAFETY: The namespace keys are terminated and bytes spans the entire seed payload.
    unsafe {
        host_nvs_seed(SPACE, KEY, 3, bytes.as_ptr(), bytes.len());
        input_load_mapping(handle);
    }
}
fn wiring(expected: [u8; 8]) {
    let check = |mask, value| {
        if controller_transport() == u32::from(USB) {
            fake_usb_report(mask)
        } else {
            // SAFETY: The test thread sets the simulated BLE byte before checking mapped inputs.
            unsafe {
                fake_ble_raw = mask;
            }
        }
        assert_eq!(unsafe { input_buttons() }, value);
    };
    for (gpio, button) in expected.into_iter().enumerate() {
        check(1 << gpio, button)
    }
    check(255, 255);
    check(0, 0);
}
fn published() {
    let handle = open(BLE);
    // SAFETY: The host NVS handle remains open for the mapping read.
    unsafe {
        input_load_mapping(handle);
    }
    wiring(DEFAULT);
    // SAFETY: The scenario alone updates the fake input source while checking the published mapping.
    unsafe {
        assert!(
            input_mapping_valid() && host_nvs_commits == 0 && host_nvs_find(SPACE, KEY).is_null()
        );
        assert_eq!(host_log_count(c"published controller wiring".as_ptr()), 1);
    }
}
fn usb() {
    let handle = open(USB);
    assert_eq!(controller_transport(), u32::from(USB));
    mapping(handle, &SAVED);
    // SAFETY: No connection worker runs while this test samples disconnected inputs.
    unsafe {
        assert!(!input_connected() && input_buttons() == 0);
        wiring(REMAPPED);
        fake_usb_report(1);
        assert!(input_connected() && input_buttons() == DOWN && input_report_count() > 0);
        fake_usb_unplug();
        assert!(!input_connected() && input_buttons() == 0);
        fake_usb_unplug();
        assert_eq!(input_buttons(), 0);
    }
}
extern "C" fn disconnected() -> bool {
    false
}
fn wait() {
    let handle = open(BLE);
    // SAFETY: The local handle remains valid through mapping reload and inspection.
    unsafe {
        input_load_mapping(handle);
        assert!(input_wait_controller() && fake_screen_messages == 0);
        fake_ble_connected = Some(disconnected);
        fake_screen_message_ok = false;
        assert!(!input_wait_controller() && fake_screen_messages == 1);
        assert_eq!(controller_select(u32::from(USB)), 0);
        fake_screen_messages = 0;
        assert!(!input_wait_controller() && fake_screen_messages == 1);
        fake_usb_report(0);
        assert!(input_wait_controller() && fake_screen_messages == 1);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The runner supplies a terminated case name at the checked argument index.
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"default" => published(),
        b"saved" => {
            mapping(open(BLE), &SAVED);
            wiring(REMAPPED);
            assert_eq!(
                unsafe { host_log_count(c"published controller wiring".as_ptr()) },
                0
            );
        }
        b"fallback" => {
            let handle = open(BLE);
            mapping(handle, &[1, 1, 4, 8, 16, 32, 64, 128]);
            wiring(DEFAULT);
            mapping(handle, &[0x40, 0x20, 0x10]);
            wiring(DEFAULT);
        }
        b"usb" => usb(),
        b"wait" => wait(),
        _ => panic!("unknown input scenario"),
    }
    0
}
