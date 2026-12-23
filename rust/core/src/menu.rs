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

struct Visible {
    data: *mut c_void,
    pointers: *mut *const c_char,
    indices: *mut u32,
    count: usize,
}

impl Visible {
    fn new(items: &[*const c_char]) -> Option<Self> {
        if items.is_empty() {
            return None;
        }
        let pointer_bytes = items.len().checked_mul(mem::size_of::<*const c_char>())?;
        let index_bytes = items.len().checked_mul(mem::size_of::<u32>())?;
        let size = pointer_bytes.checked_add(index_bytes)?;
        let data = unsafe { malloc(size) };
        if data.is_null() {
            return None;
        }
        let mut visible = Self {
            data,
            pointers: data.cast(),
            indices: unsafe { data.cast::<u8>().add(pointer_bytes).cast() },
            count: 0,
        };
        for (i, &item) in items.iter().enumerate() {
            if item.is_null() || unsafe { *item } as u8 == 27 {
                continue;
            }
            unsafe {
                visible.pointers.add(visible.count).write(item);
                visible.indices.add(visible.count).write(i as u32);
            }
            visible.count += 1;
        }
        Some(visible)
    }
    fn indices(&self) -> &[u32] {
        unsafe { slice::from_raw_parts(self.indices, self.count) }
    }
}
impl Drop for Visible {
    fn drop(&mut self) {
        unsafe { free(self.data) };
    }
}

fn controller_deadline(now: i64, badge: bool, status_check: i64) -> i64 {
    unsafe {
        if controller_remote_connected() {
            return now + 10000;
        }
        if !matches!(controller_status(), BLE_WAIT | USB_WAIT) || controller_parked() {
            return i64::MAX;
        }
    }
    if badge { status_check } else { now + 200000 }
}

unsafe fn choose(
    title: *const c_char,
    subtitle: *const c_char,
    items: &[*const c_char],
    selected: &mut u32,
    direction: *mut c_int,
    value: *const c_char,
) -> c_int {
    if items.is_empty() {
        return -1;
    }
    let Some(visible) = Visible::new(items) else {
        return -2;
    };
    let indices = visible.indices();
    if indices.is_empty() {
        return -1;
    }
    let mut cursor = indices
        .iter()
        .position(|index| index == selected)
        .unwrap_or(0);
    let mut redraw = true;
    let title_bytes = unsafe { CStr::from_ptr(title) }.to_bytes();
    let badge = value.is_null() && matches!(title_bytes, b"HOME" | b"CONTROLLER");
    let mut status = unsafe { controller_status() };
    let mut status_check = 0;
    let mut held = unsafe { input_buttons() };
    let mut idle_since = unsafe { esp_timer_get_time() };
    while !unsafe { screen_failed() } {
        *selected = indices[cursor];
        if unsafe { controller_menu_service() } {
            status_check = 0;
        }
        if badge && unsafe { esp_timer_get_time() } >= status_check {
            let next = unsafe { controller_status() };
            if next != status {
                status = next;
                redraw = true;
            }
            status_check = unsafe { esp_timer_get_time() } + 200000;
        }
        if redraw {
            unsafe {
                if value.is_null() {
                    screen_draw_menu(
                        screen_panel(),
                        title,
                        subtitle,
                        visible.pointers,
                        visible.count as u32,
                        cursor as u32,
                    );
                } else {
                    screen_draw_value_menu(screen_panel(), value, visible.pointers, cursor as u32);
                }
                if badge {
                    screen_draw_controller_status(screen_panel(), status);
                }
                if !screen_present(true) {
                    return -2;
                }
                redraw = false;
                idle_since = esp_timer_get_time();
                inkboy_menu_log_selection(title, *selected, items[*selected as usize]);
            }
        }
        let hardware = unsafe { input_hardware_event() };
        if hardware == INPUT_PC {
            status = unsafe { controller_status() };
            redraw = true;
            continue;
        }
        let raw = unsafe { input_buttons() };
        let pressed = raw & !held;
        held = raw;
        if hardware != 0 || raw != 0 {
            idle_since = unsafe { esp_timer_get_time() };
        }
        if hardware == INPUT_BACK || pressed & BTN_B != 0 {
            return -1;
        }
        let adjust_buttons = if direction.is_null() {
            0
        } else {
            BTN_LEFT | BTN_RIGHT
        };
        if hardware == INPUT_SELECT || pressed & (BTN_A | BTN_START | adjust_buttons) != 0 {
            let item = items[*selected as usize];
            if hardware == INPUT_SELECT
                && !direction.is_null()
                && unsafe { CStr::from_ptr(item) }.to_bytes().contains(&b':')
            {
                let items = [c"INCREASE".as_ptr(), c"DECREASE".as_ptr()];
                let mut action = 0;
                let result = unsafe {
                    choose(
                        c"ADJUST".as_ptr(),
                        c"".as_ptr(),
                        &items,
                        &mut action,
                        ptr::null_mut(),
                        item,
                    )
                };
                if result == -2 {
                    return -2;
                }
                if result >= 0 {
                    unsafe { direction.write(if result == 0 { 1 } else { -1 }) };
                    return *selected as c_int;
                }
                redraw = true;
                continue;
            }
            if !direction.is_null() {
                unsafe { direction.write(if pressed & BTN_LEFT != 0 { -1 } else { 1 }) };
            }
            return *selected as c_int;
        }
        if matches!(hardware, INPUT_NEXT | INPUT_PREVIOUS) || pressed & (BTN_UP | BTN_DOWN) != 0 {
            cursor = if hardware == INPUT_PREVIOUS || pressed & BTN_UP != 0 {
                (cursor + indices.len() - 1) % indices.len()
            } else {
                (cursor + 1) % indices.len()
            };
            redraw = true;
            continue;
        }
        let busy = unsafe { screen_service() };
        if busy < 0 {
            return -2;
        }
        if busy != 0 {
            continue;
        }
        let now = unsafe { esp_timer_get_time() };
        let deadline = unsafe { screen_service_deadline().min(controller_menu_deadline()) }
            .min(controller_deadline(now, badge, status_check));
        unsafe {
            if controller_status() == USB_PC && now - idle_since < PC_AWAKE_US {
                input_wait(deadline.min(idle_since + PC_AWAKE_US));
            } else {
                menu_idle_wait(deadline);
            }
        }
    }
    unsafe { screen_close() };
    -2
}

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
