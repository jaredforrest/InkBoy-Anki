//! Save-before-sleep and restart policy for the Waveshare V2.
use crate::player_log::player_log;
use core::ffi::{CStr, c_char};
unsafe extern "C" {
    fn game_session_ensure_saved() -> bool;
    fn game_storage_close() -> i32;
    fn ws154_power_wake_on_low(pin: i32) -> i32;
    fn ws154_power_hold_for_deep_sleep(pins: *const i32, count: usize) -> i32;
    fn ws154_power_wait_released(pin: i32);
    fn ws154_power_latch_on(pin: i32) -> i32;
    fn controller_saved() -> u32;
    fn controller_save(transport: u32) -> i32;
    fn game_audio_shutdown();
    fn screen_close() -> bool;
    fn screen_message(
        title: *const c_char,
        first: *const c_char,
        second: *const c_char,
        footer: *const c_char,
    ) -> bool;
    fn menu_notice(title: *const c_char, first: *const c_char, second: *const c_char);
    fn gpio_hold_en(pin: i32) -> i32;
    fn esp_deep_sleep_start();
    fn esp_restart();
}
const BOOT: i32 = 0;
const PANEL: i32 = 6;
const LATCH: i32 = 17;
fn notice(title: &CStr, line1: &CStr, line2: &CStr) {
    unsafe {
        menu_notice(title.as_ptr(), line1.as_ptr(), line2.as_ptr());
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn power_off() {
    if prepare_off() {
        // The SDK never returns. The isolated host fake records the call and returns.
        unsafe { esp_deep_sleep_start() };
    }
}
fn prepare_off() -> bool {
    if !unsafe { game_session_ensure_saved() } {
        return false;
    }
    if unsafe { ws154_power_wake_on_low(BOOT) } != 0 || unsafe { game_storage_close() } != 0 {
        notice(c"POWER ERROR", c"COULD NOT PREPARE SLEEP", c"TRY AGAIN");
        return false;
    }
    if !unsafe {
        screen_message(
            c"OFF".as_ptr(),
            c"GAME PROGRESS SAVED".as_ptr(),
            c"PRESS BOOT TO TURN ON".as_ptr(),
            c"SAFE TO REMOVE SD CARD".as_ptr(),
        )
    } {
        return false;
    }
    let held = [PANEL, LATCH];
    if unsafe { ws154_power_hold_for_deep_sleep(held.as_ptr(), held.len()) } != 0 {
        notice(c"POWER ERROR", c"COULD NOT HOLD POWER STATE", c"TRY AGAIN");
        return false;
    }
    unsafe {
        ws154_power_wait_released(BOOT);
        game_audio_shutdown();
        player_log!(false, c"PLAYER_OFF,saved,1,wake,BOOT");
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn power_restart(transport: u32) -> bool {
    if !unsafe { game_session_ensure_saved() } {
        return false;
    }
    let previous = unsafe { controller_saved() };
    let mut error = unsafe { controller_save(transport) };
    if error == 0 {
        error = unsafe { game_storage_close() };
        if error != 0 {
            unsafe {
                controller_save(previous);
            }
        }
    }
    if error != 0 {
        notice(
            c"RESTART ERROR",
            c"COULD NOT SWITCH CONTROLLER",
            c"PREVIOUS CONTROLLER KEPT",
        );
        return false;
    }
    unsafe {
        game_audio_shutdown();
        screen_close();
        gpio_hold_en(LATCH);
        player_log!(false, c"PLAYER_RESTART,controller,%d", transport as i32);
        esp_restart();
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn power_enable_battery() -> i32 {
    let error = unsafe { ws154_power_latch_on(LATCH) };
    if error == 0 {
        unsafe {
            player_log!(false, c"PLAYER_BATTERY_LATCH,gpio,17,level,1");
        }
    }
    error
}
