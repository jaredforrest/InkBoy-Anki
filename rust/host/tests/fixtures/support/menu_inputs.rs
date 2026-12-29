use super::*;
pub(super) const BLE_WAIT: u32 = 1;
pub(super) const BLE_CONNECTED: u32 = 2;
pub(super) const USB_OFF: u32 = 3;
pub(super) const USB_WAIT: u32 = 4;
pub(super) const USB_CONNECTED: u32 = 5;
pub(super) const USB_PC: u32 = 6;
pub(super) const WIRED_CONNECTED: u32 = 7;
pub(super) static mut STATUS: u32 = BLE_WAIT;
pub(super) static mut FLIP_TO: u32 = 0;
pub(super) static mut PARKED: bool = false;
pub(super) static mut SERVICES: u32 = 0;
pub(super) static mut FLIP_AT: u32 = 0;
pub(super) static mut PROBE_DEADLINE: i64 = i64::MAX;
pub(super) static mut INPUT_STEP: u32 = 0;
pub(super) static mut BACK_AFTER: u32 = 0;
pub(super) static mut IDLE_BACK: bool = false;

#[unsafe(no_mangle)]
pub extern "C" fn controller_status() -> u32 {
    unsafe { STATUS }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_menu_service() -> bool {
    unsafe {
        SERVICES += 1;
        if SERVICES != FLIP_AT {
            return false;
        }
        STATUS = FLIP_TO;
        true
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_menu_deadline() -> i64 {
    unsafe { PROBE_DEADLINE }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_parked() -> bool {
    unsafe { PARKED }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_remote_connected() -> bool {
    unsafe {
        STATUS != WIRED_CONNECTED && fake_input_connected.is_none_or(|is_connected| is_connected())
    }
}
pub(super) extern "C" fn boot_event() -> u32 {
    unsafe {
        INPUT_STEP += 1;
        if SCENARIO == 10 {
            return if IDLE_BACK || fake_input_waits + fake_menu_idle_calls >= BACK_AFTER {
                4
            } else {
                0
            };
        }
        assert!(INPUT_STEP < 1000);
        match (SCENARIO, INPUT_STEP) {
            (7, _) => 4,
            (8, _) => 2,
            (5 | 9, 1) => 1,
            (6, 2) => 3,
            (5 | 6 | 9, _) => 2,
            (0, 2..=4) => 1,
            (0, 5) | (2, 3) | (4, 200) => 2,
            _ => 0,
        }
    }
}
pub(super) extern "C" fn buttons() -> u8 {
    match unsafe { (SCENARIO, INPUT_STEP) } {
        (1, 1..) => 2,
        (4, 1..=100) | (2, 2) => 64,
        _ => 0,
    }
}
