use super::*;
pub(super) static mut PROMPTS: u32 = 0;
pub(super) static mut CANCEL_STEP: u32 = 0;
pub(super) static mut CONSOLE_REQUESTS: u32 = 0;
static mut RAW_PENDING: bool = false;
pub(super) fn sample(pin: usize, level: i32, delay: i64) {
    unsafe {
        host_gpio_level[pin] = level;
        host_clock_us += delay;
        input_sample_hardware();
    }
}
pub(super) fn tap(pin: usize, expected: u32) {
    sample(pin, 0, 1);
    sample(pin, 0, 29999);
    assert_eq!(unsafe { input_hardware_event() }, 0);
    sample(pin, 0, 1);
    sample(pin, 1, 100000);
    sample(pin, 1, 30000);
    assert_eq!(unsafe { input_hardware_event() }, expected);
    assert_eq!(unsafe { input_hardware_event() }, 0);
}
pub(super) fn hold(pin: usize, expected: u32) {
    sample(pin, 0, 1);
    sample(pin, 0, 30000);
    sample(pin, 0, 699999);
    assert_eq!(unsafe { input_hardware_event() }, 0);
    sample(pin, 0, 1);
    assert_eq!(unsafe { input_hardware_event() }, expected);
    sample(pin, 0, 1000000);
    sample(pin, 1, 1);
    sample(pin, 1, 30000);
    assert_eq!(unsafe { input_hardware_event() }, 0);
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_raw() -> u8 {
    unsafe {
        if !RAW_PENDING {
            return 0;
        }
        RAW_PENDING = false;
        1 << (PROMPTS - 1)
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_connected() -> bool {
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_reports() -> u32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_toggle_usb() -> i32 {
    unsafe {
        CONSOLE_REQUESTS += 1;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_transport() -> u32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_wake() {}
type Text = *const c_char;
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_message(_: *mut u8, title: Text, _: Text, _: Text, _: Text) {
    unsafe {
        if CStr::from_ptr(title).to_bytes().starts_with(b"PRESS ") {
            PROMPTS += 1;
            RAW_PENDING = true;
            if PROMPTS == CANCEL_STEP {
                // Consume two Back checks, then queue one for cancellation.
                hold(18, BACK);
                hold(18, BACK);
                sample(18, 0, 1);
                sample(18, 0, 30000);
                sample(18, 0, 700000);
            }
        }
    }
}
