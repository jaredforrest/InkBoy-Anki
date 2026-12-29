use crate::fake_menu::{fake_menu_hook, fake_menu_notices};
use inkboy_core::save_ui::{inkboy_save_ui_choose_slot, save_ui_open_load};
use std::{
    ffi::{CStr, c_char},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

static SAVES: AtomicUsize = AtomicUsize::new(0);
static LOADS: AtomicUsize = AtomicUsize::new(0);
static STEP: AtomicUsize = AtomicUsize::new(0);

#[unsafe(no_mangle)]
pub extern "C" fn game_session_name() -> *const c_char {
    c"test.gb".as_ptr()
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_session_slot_exists(slot: u32, exists: *mut bool) -> i32 {
    assert!((1..=3).contains(&slot));
    unsafe {
        *exists = slot == 1;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_save_slot(slot: u32) -> bool {
    assert_eq!(slot, 2);
    SAVES.fetch_add(1, Relaxed);
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_load_slot(slot: u32) -> bool {
    assert_eq!(slot, 1);
    LOADS.fetch_add(1, Relaxed);
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_ensure_saved() -> bool {
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn video_ui_open_game() {}

unsafe extern "C" fn choose(
    title: *const c_char,
    _: *const c_char,
    items: *const *const c_char,
    count: u32,
    _: *mut u32,
    _: *mut i32,
) -> i32 {
    let step = STEP.fetch_add(1, Relaxed);
    let (expected, n, choice) = [
        (c"SAVE STATE", 4, 0),
        (c"OVERWRITE SLOT", 2, 0),
        (c"SAVE STATE", 4, 1),
        (c"LOAD STATE", 4, 1),
        (c"LOAD STATE", 4, 0),
        (c"LOAD STATE", 2, 0),
        (c"LOAD STATE", 4, 0),
        (c"LOAD STATE", 2, 1),
    ][step];
    assert_eq!(unsafe { CStr::from_ptr(title) }, expected);
    assert_eq!(count, n);
    if step == 0 {
        assert_eq!(unsafe { CStr::from_ptr(*items) }, c"SAVE SLOT 1 - OCCUPIED");
    }
    choice
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    unsafe { fake_menu_hook = Some(choose) };
    assert!(inkboy_save_ui_choose_slot(false));
    assert_eq!(SAVES.load(Relaxed), 1);
    assert_eq!(LOADS.load(Relaxed), 0);
    assert_eq!(STEP.load(Relaxed), 3);
    assert!(save_ui_open_load());
    assert_eq!(LOADS.load(Relaxed), 1);
    assert_eq!(STEP.load(Relaxed), 8);
    assert_eq!(unsafe { fake_menu_notices }, 2);
    0
}
