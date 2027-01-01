#[path = "support/empty_preset.rs"]
mod empty_preset;
use crate::{
    fake_gray_backend::{fake_gray, fake_gray_reset},
    fake_menu::{fake_menu_notice_title, fake_menu_notices},
};
use inkboy_core::{
    display_config::*, display_preset::*, gray_settings_ui::gray_settings_ui_load, settings_ui::*,
};
use std::{
    ffi::{CStr, c_char},
    fs,
};
#[path = "support/preset_failures.rs"]
mod failures;
#[path = "support/preset_files.rs"]
mod files;
#[path = "support/preset_flows.rs"]
mod flows;
#[path = "support/menu_script.rs"]
mod menu;
#[path = "support/preset_script.rs"]
mod script;
use files::*;
use script::*;

#[unsafe(no_mangle)]
pub extern "C" fn game_session_name() -> *const c_char {
    c"".as_ptr()
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_set_video(_: *const GameVideo) -> i32 {
    0
}
unsafe extern "C" {
    fn nvs_open(space: *const c_char, mode: i32, h: *mut u32) -> i32;
    fn host_nvs_find(space: *const c_char, key: *const c_char) -> *const Entry;
    fn host_nvs_u8(space: *const c_char, key: *const c_char) -> u8;
}
#[repr(C)]
struct Entry {
    kind: u32,
    size: usize,
    data: [u8; 64],
}
fn nvs_name(key: &CStr, expected: &str) {
    // SAFETY: The keys are terminated and the entry remains borrowed only until the next NVS operation.
    let entry = unsafe { host_nvs_find(c"inkboy".as_ptr(), key.as_ptr()).as_ref() }.unwrap();
    assert_eq!(
        CStr::from_bytes_until_nul(&entry.data).unwrap().to_bytes(),
        expected.as_bytes()
    );
}
fn load(mode: u32) {
    // SAFETY: DisplayConfig and its nested recovery settings are integers and booleans accepting zero.
    let mut config: DisplayConfig = unsafe { std::mem::zeroed() };
    config.mode = mode;
    config.dither_black_pulses = 2;
    config.dither_white_pulses = 2;
    config.graphics = 2;
    // SAFETY: The local configuration is initialized and lives through the copy.
    unsafe {
        display_config_set(&config);
    }
    assert_eq!(display_preset_load_active(), 0);
    settings_ui_load_display();
    let mut loaded = display_config_get();
    loaded.mode = mode;
    // SAFETY: loaded is an independent copy held through the setter.
    unsafe {
        display_config_set(&loaded);
    }
    gray_settings_ui_load();
}
fn reboot() {
    fake_gray_reset();
    remove_card();
    load(display_config_get().mode);
}
fn active(mode: u32) -> Preset {
    let mut p = empty_preset::EMPTY;
    assert!(unsafe { display_preset_copy_active(mode, &mut p) });
    p
}
fn notice(count: u32, title: &str) {
    assert_eq!(unsafe { fake_menu_notices }, count);
    assert_eq!(text(&unsafe { fake_menu_notice_title }), title);
}
fn pulses() -> (u8, u8) {
    let c = display_config_get();
    (c.dither_black_pulses, c.dither_white_pulses)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The checked argv slot remains terminated for this process.
    let name = unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes();
    begin();
    fake_gray_reset();
    let mut h = 0;
    // SAFETY: Reset the notice counter before menus run and pass an exclusive handle output.
    unsafe {
        fake_menu_notices = 0;
        assert_eq!(nvs_open(c"gamepad".as_ptr(), 1, &mut h), 0);
    }
    settings_ui_init(h);
    load(if matches!(name, b"grayscale" | b"apply_failure") {
        G
    } else {
        D
    });
    match name {
        b"dithered" => flows::dithered(),
        b"restart" => flows::restart(),
        b"grayscale" => flows::gray(),
        b"apply_failure" => failures::apply(),
        b"no_card" => failures::missing(),
        b"invalid" => failures::invalid(),
        b"write_failure" => failures::write(),
        b"full" => failures::full(),
        _ => panic!(),
    }
    0
}
