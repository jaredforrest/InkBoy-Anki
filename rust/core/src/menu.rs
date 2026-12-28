//! Menu navigation and reviewable scheduling of the existing hardware services.
use core::{
    ffi::{CStr, c_char, c_int, c_uint, c_void},
    mem, ptr, slice,
};

const INPUT_NEXT: u32 = 1;
const INPUT_SELECT: u32 = 2;
const INPUT_PREVIOUS: u32 = 3;
const INPUT_BACK: u32 = 4;
const INPUT_PC: u32 = 5;
const BTN_A: u8 = 1;
const BTN_B: u8 = 2;
const BTN_START: u8 = 8;
const BTN_RIGHT: u8 = 16;
const BTN_LEFT: u8 = 32;
const BTN_UP: u8 = 64;
const BTN_DOWN: u8 = 128;
const BLE_WAIT: u32 = 1;
const USB_WAIT: u32 = 4;
const USB_PC: u32 = 6;
const PC_AWAKE_US: i64 = 10_000_000;

unsafe extern "C" {
    fn controller_remote_connected() -> bool;
    fn controller_status() -> c_uint;
    fn controller_parked() -> bool;
    fn controller_menu_service() -> bool;
    fn controller_menu_deadline() -> i64;
    fn input_buttons() -> u8;
    fn input_hardware_event() -> c_uint;
    fn input_wait(deadline: i64);
    fn input_wait_release();
    fn input_clear_events();
    fn esp_timer_get_time() -> i64;
    fn screen_failed() -> bool;
    fn screen_panel() -> *mut u8;
    fn screen_draw_value_menu(
        frame: *mut u8,
        value: *const c_char,
        items: *const *const c_char,
        selected: c_uint,
    );
    fn screen_draw_menu(
        frame: *mut u8,
        title: *const c_char,
        subtitle: *const c_char,
        items: *const *const c_char,
        count: c_uint,
        selected: c_uint,
    );
    fn screen_draw_controller_status(frame: *mut u8, status: c_uint);
    fn screen_present(changed: bool) -> bool;
    fn screen_service() -> c_int;
    fn screen_service_deadline() -> i64;
    fn screen_close() -> bool;
    fn screen_message(
        title: *const c_char,
        line1: *const c_char,
        line2: *const c_char,
        footer: *const c_char,
    ) -> bool;
    fn menu_idle_wait(deadline: i64) -> bool;
    fn inkboy_menu_log_selection(title: *const c_char, selected: c_uint, item: *const c_char);
    fn malloc(count: usize) -> *mut c_void;
    fn free(pointer: *mut c_void);
}

mod display;
mod navigation;
use navigation::choose;

/// # Safety
/// Title/subtitle and all item pointers must be valid C strings; selected must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_choose(
    title: *const c_char,
    subtitle: *const c_char,
    items: *const *const c_char,
    count: c_uint,
    selected: *mut c_uint,
    direction: *mut c_int,
) -> c_int {
    if title.is_null() || subtitle.is_null() || items.is_null() || selected.is_null() {
        return -2;
    }
    unsafe {
        choose(
            title,
            subtitle,
            slice::from_raw_parts(items, count as usize),
            &mut *selected,
            direction,
            ptr::null(),
        )
    }
}

/// # Safety
/// Title and both lines must be valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_notice(
    title: *const c_char,
    line1: *const c_char,
    line2: *const c_char,
) {
    unsafe {
        if !screen_message(title, line1, line2, c"".as_ptr()) {
            return;
        }
        input_wait_release();
        input_clear_events();
        while input_hardware_event() == 0 && input_buttons() & (BTN_A | BTN_B) == 0 {
            input_wait(
                esp_timer_get_time()
                    + if controller_remote_connected() {
                        20000
                    } else {
                        200000
                    },
            );
        }
        input_wait_release();
    }
}

/// # Safety
/// Title, question and action must be valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_confirm(
    title: *const c_char,
    question: *const c_char,
    action: *const c_char,
) -> bool {
    let items = [c"KEEP CURRENT".as_ptr(), action];
    let mut selected = 0;
    unsafe {
        choose(
            title,
            c"".as_ptr(),
            &items,
            &mut selected,
            ptr::null_mut(),
            question,
        ) == 1
    }
}
