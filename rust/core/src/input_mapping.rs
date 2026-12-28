//! Controller connection and calibration UI; hardware sampling is provided by input.c.
use core::ffi::{c_char, c_int};

unsafe extern "C" {
    fn controller_connected() -> bool;
    fn controller_wake();
    fn controller_transport() -> u32;
    fn controller_raw() -> u8;
    fn input_hardware_event() -> u32;
    fn screen_message(
        title: *const c_char,
        first: *const c_char,
        second: *const c_char,
        footer: *const c_char,
    ) -> bool;
    fn screen_prompt(title: *const c_char, first: *const c_char) -> bool;
    fn screen_service() -> c_int;
    fn inkboy_input_delay(milliseconds: u32);
    fn inkboy_input_mapping_release() -> bool;
    fn inkboy_input_commit_mapping(candidate: *const u8) -> bool;
    fn inkboy_input_log_wait(step: u32, name: *const c_char);
    fn inkboy_input_log_button(name: *const c_char, raw: u8);
}
const BACK: u32 = 4;
const USB: u32 = 1;

#[unsafe(no_mangle)]
pub extern "C" fn input_wait_controller() -> bool {
    if unsafe { controller_connected() } {
        return true;
    }
    unsafe {
        controller_wake();
    }
    let usb = unsafe { controller_transport() } == USB;
    if !unsafe {
        screen_message(
            c"ON / CONNECT".as_ptr(),
            if usb {
                c"PLUG IN THE USB CONTROLLER".as_ptr()
            } else {
                c"TURN ON ESP32 GAMEPAD".as_ptr()
            },
            if usb {
                c"CONNECTING OVER USB".as_ptr()
            } else {
                c"CONNECTING AUTOMATICALLY".as_ptr()
            },
            c"HOLD PWR TO RETURN".as_ptr(),
        )
    } {
        return false;
    }
    while !unsafe { controller_connected() } {
        if unsafe { input_hardware_event() } >= BACK {
            return false;
        }
        unsafe {
            screen_service();
            inkboy_input_delay(20);
        }
    }
    true
}
/// # Safety
/// Mapping must contain eight readable button values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_mapping_valid(mapping: *const [u8; 8]) -> bool {
    let mut used = 0;
    for &button in unsafe { &*mapping } {
        if !button.is_power_of_two() || used & button != 0 {
            return false;
        }
        used |= button;
    }
    used == 255
}
fn commit_mapping(candidate: &[u8; 8]) -> bool {
    if !unsafe { inkboy_input_commit_mapping(candidate.as_ptr()) } {
        unsafe {
            screen_message(
                c"SETUP ERROR".as_ptr(),
                c"CANNOT SAVE BUTTON MAPPING".as_ptr(),
                c"PREVIOUS MAPPING KEPT".as_ptr(),
                c"".as_ptr(),
            );
        }
        return false;
    }
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn input_calibrate() -> bool {
    let names = [
        c"PRESS UP",
        c"PRESS DOWN",
        c"PRESS LEFT",
        c"PRESS RIGHT",
        c"PRESS A",
        c"PRESS B",
        c"PRESS START",
        c"PRESS SELECT",
    ];
    let order = [6, 7, 5, 4, 0, 1, 3, 2];
    let mut candidate = [0; 8];
    let mut used = 0;
    for (step, (name, index)) in names.into_iter().zip(order).enumerate() {
        if !input_wait_controller() || !unsafe { inkboy_input_mapping_release() } {
            return false;
        }
        if !unsafe { screen_prompt(name.as_ptr(), c"PRESS ONE CONTROLLER BUTTON".as_ptr()) } {
            return false;
        }
        unsafe {
            inkboy_input_log_wait(step as u32, name.as_ptr());
        }
        loop {
            if !unsafe { controller_connected() }
                || unsafe { input_hardware_event() } >= BACK
                || unsafe { screen_service() } < 0
            {
                return false;
            }
            let raw = unsafe { controller_raw() };
            if raw.is_power_of_two() && raw & used == 0 {
                candidate[index] = raw;
                used |= raw;
                unsafe {
                    inkboy_input_log_button(name.as_ptr(), raw);
                }
                if !unsafe { inkboy_input_mapping_release() } {
                    return false;
                }
                break;
            }
            unsafe {
                inkboy_input_delay(20);
            }
        }
    }
    commit_mapping(&candidate)
}
