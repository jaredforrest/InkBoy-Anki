//! Menu UI behavior with isolated input and display callbacks.
use crate::{
    fake_input::*,
    fake_menu_idle::*,
    firmware::{
        display_config::{display_config_get, display_config_set},
        menu::{menu_confirm, menu_select_rows},
    },
};
use std::ffi::{CStr, c_char, c_void};
#[path = "support/menu_inputs.rs"]
mod inputs;
#[path = "support/menu_navigation.rs"]
mod navigation;
#[path = "support/menu_panel.rs"]
mod panel;
#[path = "support/menu_waits.rs"]
mod waits;
use inputs::*;
use panel::*;

type Text = *const c_char;
const SIMULATE_PANEL_TIME: bool = true;
const ITEMS: [&CStr; 7] = [c"ONE", c"TWO", c"THREE", c"FOUR", c"FIVE", c"SIX", c"SEVEN"];
static mut SCENARIO: u32 = 0;
static mut MENU_DRAWS: usize = 0;
static mut DRAW_COUNT: u32 = 0;
static mut VALUE_DRAWS: u32 = 0;
static mut DRAW_AT: [i64; 2] = [0; 2];
static mut LAST_TITLE: [u8; 33] = [0; 33];
unsafe extern "C" {
    static mut host_clock_us: i64;
    fn host_fakes_reset();
    fn screen_close() -> bool;
    fn screen_present(changed: bool) -> bool;
    fn screen_updates() -> u32;
    fn screen_failed() -> bool;
}

fn start(scenario: u32) {
    // SAFETY: Reset the isolated host before registering its synchronous button and input hooks.
    unsafe {
        host_fakes_reset();
        SCENARIO = scenario;
        INPUT_STEP = 0;
        fake_input_boot_event = Some(boot_event);
        fake_input_buttons = Some(buttons);
    }
}
fn set_mode(mode: u32, black: u8, white: u8) {
    let mut config = display_config_get();
    config.mode = mode;
    config.dither_black_pulses = black;
    config.dither_white_pulses = white;
    // SAFETY: The local configuration remains alive while the firmware copies it.
    unsafe {
        display_config_set(&config);
    }
}
fn choose<const N: usize>(
    title: &CStr,
    subtitle: &CStr,
    items: [&CStr; N],
    selected: &mut u32,
    direction: Option<&mut i32>,
) -> i32 {
    let labels = items.map(CStr::as_ptr);
    // SAFETY: Each of the N label pointers borrows a C string and the output slots are distinct.
    unsafe {
        menu_select_rows(
            title.as_ptr(),
            subtitle.as_ptr(),
            inkboy_core::menu_transfer::MenuRows::prefix(labels.as_ptr(), N as u32),
            selected,
            direction.map_or(std::ptr::null_mut(), std::ptr::from_mut),
        )
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_draw_controller_status(_: *mut u8, _: u32) {}
#[unsafe(no_mangle)]
pub extern "C" fn screen_draw_message(_: *mut u8, _: Text, _: Text, _: Text, _: Text) {}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_value_menu(
    _: *mut u8,
    value: Text,
    labels: *const Text,
    _: u32,
) {
    // SAFETY: The confirmation renderer receives a terminated value and both static choices.
    unsafe {
        VALUE_DRAWS += 1;
        if CStr::from_ptr(value) == c"CONFIRM TEST" {
            assert_eq!(CStr::from_ptr(*labels), c"KEEP CURRENT");
            assert_eq!(CStr::from_ptr(*labels.add(1)), c"OVERWRITE");
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_rows(
    _: *mut u8,
    title: Text,
    _: Text,
    rows: inkboy_core::menu_transfer::MenuRows,
    selected: u32,
) {
    let inkboy_core::menu_transfer::MenuRows { items: _, count } = rows;
    // SAFETY: The live title includes its terminator and the checked length fits LAST_TITLE.
    unsafe {
        let text = CStr::from_ptr(title).to_bytes_with_nul();
        assert!(selected < count && text.len() <= 33);
        LAST_TITLE[..text.len()].copy_from_slice(text);
        CONTENT_NEW = true;
        DRAW_COUNT = count;
        DRAW_AT[MENU_DRAWS % 2] = host_clock_us;
        MENU_DRAWS += 1;
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main(argc: i32, argv: *const Text) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The runner supplies a terminated case name in the checked argv slot.
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"confirm" => navigation::confirmations(),
        b"waits" => waits::run(),
        b"hardware" => navigation::hardware(),
        b"navigation" => navigation::run(),
        b"display_failure" => navigation::failure(),
        b"long_titles" => navigation::titles(),
        b"mode_change" => navigation::mode_change(),
        _ => panic!("unknown menu scenario"),
    }
    0
}
