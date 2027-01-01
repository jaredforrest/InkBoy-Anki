//! Single-threaded fake for one isolated host regression process.
unsafe extern "C" {
    fn host_trace(format: *const std::ffi::c_char, ...);
}
#[unsafe(no_mangle)]
pub static mut fake_ble_connected: Option<extern "C" fn() -> bool> = None;
#[unsafe(no_mangle)]
pub static mut fake_ble_raw: u8 = 0;
#[unsafe(no_mangle)]
pub static mut fake_ble_start_error: i32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_ble_stop_error: i32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_ble_starts: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_ble_stops: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_ble_started: bool = false;
#[unsafe(no_mangle)]
pub extern "C" fn ble_gamepad_start() -> i32 {
    // SAFETY: The start trace has no conversions and this scenario alone mutates BLE counters.
    unsafe {
        host_trace(c"ble_start".as_ptr());
        fake_ble_starts += 1;
        if fake_ble_start_error == 0 {
            fake_ble_started = true;
        }
        fake_ble_start_error
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn ble_gamepad_stop() -> i32 {
    // SAFETY: The stop trace is a C literal and the synchronous fake owns the BLE state.
    unsafe {
        host_trace(c"ble_stop".as_ptr());
        fake_ble_stops += 1;
        if fake_ble_stop_error == 0 {
            fake_ble_started = false;
        }
        fake_ble_stop_error
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn ble_gamepad_connected() -> bool {
    // SAFETY: The connection hook is copied on its installing thread before dispatch.
    unsafe { fake_ble_started && fake_ble_connected.is_none_or(|f| f()) }
}
#[unsafe(no_mangle)]
pub extern "C" fn ble_gamepad_raw() -> u8 {
    // SAFETY: No concurrent radio updates the fixture's button byte.
    unsafe { fake_ble_raw }
}
#[unsafe(no_mangle)]
pub extern "C" fn ble_gamepad_reports() -> u32 {
    0
}
