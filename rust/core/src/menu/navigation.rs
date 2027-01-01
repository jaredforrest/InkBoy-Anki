use super::display::{Display, Visible};
use super::{
    BTN_A, BTN_B, BTN_DOWN, BTN_LEFT, BTN_RIGHT, BTN_START, BTN_UP, CStr, INPUT_BACK, INPUT_NEXT,
    INPUT_PC, INPUT_PREVIOUS, INPUT_SELECT, c_char, c_int, esp_timer_get_time, input_buttons,
    input_hardware_event, ptr, screen_close, screen_failed,
};

unsafe fn activate(
    hardware: u32,
    pressed: u8,
    direction: *mut c_int,
    item: *const c_char,
    selected: u32,
) -> Option<c_int> {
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
            return Some(-2);
        }
        if result >= 0 {
            unsafe { direction.write(if result == 0 { 1 } else { -1 }) };
            return Some(selected as c_int);
        }
        return None;
    }
    if !direction.is_null() {
        unsafe { direction.write(if pressed & BTN_LEFT != 0 { -1 } else { 1 }) };
    }
    Some(selected as c_int)
}

fn is_activation(hardware: u32, pressed: u8, direction: *mut c_int) -> bool {
    let adjust_buttons = if direction.is_null() {
        0
    } else {
        BTN_LEFT | BTN_RIGHT
    };
    hardware == INPUT_SELECT || pressed & (BTN_A | BTN_START | adjust_buttons) != 0
}

pub(super) unsafe fn choose(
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
    // The value renderer always reads both rows, including after filtering.
    if indices.is_empty() || (!value.is_null() && indices.len() != 2) {
        return -1;
    }
    let mut display = unsafe { Display::new(title, subtitle, value, &visible) };
    unsafe { run(&mut display, indices, items, selected, direction) }
}

fn read_input(display: &mut Display<'_>, held: &mut u8) -> Option<(u32, u8)> {
    let hardware = unsafe { input_hardware_event() };
    if hardware == INPUT_PC {
        display.refresh_status();
        return None;
    }
    let raw = unsafe { input_buttons() };
    let pressed = raw & !*held;
    *held = raw;
    if hardware != 0 || raw != 0 {
        display.idle_since = esp_timer_get_time();
    }
    Some((hardware, pressed))
}

unsafe fn run(
    display: &mut Display<'_>,
    indices: &[u32],
    items: &[*const c_char],
    selected: &mut u32,
    direction: *mut c_int,
) -> c_int {
    let mut cursor = indices
        .iter()
        .position(|index| index == selected)
        .unwrap_or(0);
    let mut held = unsafe { input_buttons() };
    display.idle_since = esp_timer_get_time();
    while !screen_failed() {
        *selected = indices[cursor];
        if !unsafe { display.draw(cursor, selected, items) } {
            return -2;
        }
        let Some((hardware, pressed)) = read_input(display, &mut held) else {
            continue;
        };
        if hardware == INPUT_BACK || pressed & BTN_B != 0 {
            return -1;
        }
        if is_activation(hardware, pressed, direction) {
            let result = unsafe {
                activate(
                    hardware,
                    pressed,
                    direction,
                    items[*selected as usize],
                    *selected,
                )
            };
            if let Some(result) = result {
                return result;
            }
            display.redraw = true;
            continue;
        }
        if matches!(hardware, INPUT_NEXT | INPUT_PREVIOUS) || pressed & (BTN_UP | BTN_DOWN) != 0 {
            cursor = if hardware == INPUT_PREVIOUS || pressed & BTN_UP != 0 {
                (cursor + indices.len() - 1) % indices.len()
            } else {
                (cursor + 1) % indices.len()
            };
            display.redraw = true;
            continue;
        }
        if !display.wait() {
            return -2;
        }
    }
    unsafe { screen_close() };
    -2
}
