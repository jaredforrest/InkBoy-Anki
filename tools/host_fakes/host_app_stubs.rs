//! Defaults for callbacks missing from a scenario. The host runner weakens
//! this object so real implementations and scripted callbacks take priority.
#![no_std]
use core::ffi::c_void;
#[repr(C)]
pub struct GameVideo {
    overrides: u32,
    mode: u32,
    border: u32,
    graphics: u32,
    scene_refresh: bool,
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_wake() {}
#[unsafe(no_mangle)]
pub extern "C" fn input_notify_from_isr() {}
#[unsafe(no_mangle)]
pub extern "C" fn input_watch_wake() {}
#[unsafe(no_mangle)]
pub extern "C" fn power_restart(_: u32) -> bool {
    false
}
#[unsafe(no_mangle)]
pub extern "C" fn gray_settings_ui_load() {}
#[unsafe(no_mangle)]
pub extern "C" fn video_ui_open_game() {}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_video_load(_: *const c_void, video: *mut GameVideo) -> i32 {
    // SAFETY: The ABI supplies a writable GameVideo and all its fields admit zero initialization.
    unsafe { video.write(core::mem::zeroed()) };
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn game_video_save(_: *const c_void, _: *const GameVideo) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_adopt(_: *mut c_void, _: *const u8, _: u32) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn ssd1681_enable_continuous_play(_: *mut c_void) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn usb_sd_request() {}

#[unsafe(no_mangle)]
pub extern "C" fn inkboy_host_stop_sampling() -> bool {
    false
}
