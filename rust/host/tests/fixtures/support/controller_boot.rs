use super::*;
pub(super) fn boot_console() {
    boot(Some(1));
    controller_request_console();
    assert_eq!(controller_start(), 0);
    assert!(
        !usb_gamepad_running()
            && controller_running()
            && controller_transport() == USB
            && saved() == USB
    );
    assert!(controller_toggle_usb() == 0 && usb_gamepad_running());
}
pub(super) fn saved_ble() {
    boot(None);
    assert!(controller_transport() == BLE && controller_start() == 0);
    assert!(controller_running() && unsafe { fake_ble_started && fake_usb_starts == 0 });
    logged(c"PLAYER_CONTROLLER,transport,ble,result,ESP_OK");
}
pub(super) fn saved_usb() {
    boot(Some(1));
    assert!(controller_transport() == USB && controller_start() == 0);
    assert!(controller_running() && usb_gamepad_running() && unsafe { fake_ble_starts == 0 });
    logged(c"PLAYER_CONTROLLER,transport,usb,result,ESP_OK");
}
pub(super) fn range() {
    boot(Some(3));
    assert!(
        controller_transport() == BLE && controller_start() == 0 && unsafe { fake_ble_started }
    );
}
pub(super) fn fallback() {
    boot(Some(1));
    // SAFETY: Set the start result on the fixture thread before booting the USB fake.
    unsafe { fake_usb_start_error = -1 };
    assert_eq!(controller_start(), 0);
    assert!(
        controller_transport() == BLE
            && unsafe { fake_ble_started }
            && controller_running()
            && saved() == USB
    );
    logged(c"PLAYER_CONTROLLER,transport,usb,result,ESP_ERR");
    assert!(controller_select(BLE) == 0 && saved() == BLE);
    assert!(unsafe { fake_ble_starts == 1 && fake_ble_stops == 0 });
}
pub(super) fn ble_to_usb() {
    switch(USB, c"ble_stop", c"usb_start");
    logged(c"PLAYER_CONTROLLER,transport,usb,result,ESP_OK");
    assert_eq!(controller_select(USB), 0);
    assert!(unsafe { fake_usb_starts == 1 && fake_ble_stops == 1 });
}
pub(super) fn usb_to_ble() {
    switch(BLE, c"usb_stop", c"ble_start");
    logged(c"PLAYER_CONTROLLER,transport,ble,result,ESP_OK");
}
pub(super) fn save_failure() {
    boot(None);
    assert_eq!(controller_start(), 0);
    // SAFETY: Set the host storage error before the synchronous transport selection.
    unsafe { host_nvs_set_error = -1 };
    assert_eq!(controller_select(USB), -1);
    assert!(
        unsafe { fake_usb_starts == 0 && fake_ble_started }
            && controller_running()
            && controller_transport() == BLE
    );
}
