use super::*;
const BLE: u8 = 0;
const USB: u8 = 1;
const WIRED: u8 = 2;
fn choose(value: u8) {
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", value as i32);
    if value == USB {
        push("USB CONTROLLER", 1);
    }
    push("CONTROLLER", -1);
    finish();
}
fn restarted(value: u8) {
    assert_eq!(RESTARTS.load(Relaxed), 1);
    assert_eq!(saved(c"controller"), value);
    assert_eq!(notices(), 0);
}
pub fn wired() {
    start();
    choose(WIRED);
    restarted(WIRED);
    boot(Some(WIRED), 1);
    assert_eq!(controller_transport(), WIRED as u32);
    assert_eq!(unsafe { fake_ble_starts }, 0);
    choose(BLE);
    restarted(BLE);
    boot(Some(WIRED), 1);
    choose(USB);
    restarted(USB);
    assert_eq!(unsafe { fake_usb_starts }, 0);
    start();
    RESTART_FAILS.store(true, Relaxed);
    choose(WIRED);
    RESTART_FAILS.store(false, Relaxed);
    assert_eq!(RESTARTS.load(Relaxed), 0);
    assert_ne!(controller_saved(), WIRED as u32);
}
pub fn fallback() {
    CHECK_LABEL.store(true, Relaxed);
    CHECK_SELECTION.store(true, Relaxed);
    boot(Some(WIRED), 0);
    assert_eq!(controller_transport(), BLE as u32);
    assert_eq!(controller_saved(), WIRED as u32);
    choose(BLE);
    assert!(!CHECK_LABEL.load(Relaxed) && !CHECK_SELECTION.load(Relaxed));
    assert_eq!(controller_saved(), BLE as u32);
    restarted(BLE);
    boot(Some(WIRED), 0);
    choose(WIRED);
    assert_eq!(RESTARTS.load(Relaxed), 1);
    assert_eq!(controller_saved(), WIRED as u32);
}
pub fn switch() {
    start();
    push("SETTINGS", 1);
    for confirm in [-1, 1] {
        push("CONTROLLER", 0);
        push("CONNECTION", 1);
        push("USB CONTROLLER", confirm);
        push("CONTROLLER", 1);
    }
    push("CONTROLLER", 0);
    push("CONNECTION", 0);
    push("CONTROLLER", -1);
    finish();
    assert_eq!(
        unsafe {
            (
                fake_input_remaps,
                fake_usb_starts,
                fake_usb_stops,
                fake_ble_starts,
            )
        },
        (2, 1, 1, 2)
    );
    assert_eq!(controller_transport(), BLE as u32);
    assert_eq!(saved(c"controller"), BLE);
    assert_eq!(notices(), 0);
}
fn retained(transport: u8) {
    assert_eq!(notices(), 1);
    assert_eq!(controller_transport(), transport as u32);
    assert!(controller_running());
}
pub fn failures() {
    start();
    assert_eq!(controller_select(USB as u32), 0);
    // SAFETY: Set the virtual USB retry budget before the menu requests a transport switch.
    unsafe {
        fake_usb_stop_timeouts = 3;
    }
    choose(BLE);
    retained(USB);
    assert_eq!(unsafe { fake_ble_starts }, 1);
    start();
    // SAFETY: This scenario alone controls the simulated NVS write result.
    unsafe {
        host_nvs_set_error = -1;
    }
    choose(USB);
    retained(BLE);
    assert_eq!(unsafe { fake_usb_starts }, 0);
}
pub fn usb_failure() {
    start();
    // SAFETY: The startup error is installed before the synchronous USB selection attempt.
    unsafe {
        fake_usb_start_error = -1;
    }
    choose(USB);
    retained(BLE);
    assert!(unsafe { fake_ble_started });
}
