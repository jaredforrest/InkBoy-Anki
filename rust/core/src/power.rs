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
    // SAFETY: Each borrowed C string remains terminated through the synchronous notice call.
    unsafe {
        menu_notice(title.as_ptr(), line1.as_ptr(), line2.as_ptr());
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn power_off() {
    if prepare_off() {
        // The SDK never returns. The isolated host fake records the call and returns.
        // SAFETY: The owner finished save, unmount, panel and GPIO preparation before entering sleep.
        unsafe { esp_deep_sleep_start() };
    }
}
fn prepare_off() -> bool {
    // SAFETY: Shutdown runs on the application task while storage still belongs to the session.
    if !unsafe { game_session_ensure_saved() } {
        return false;
    }
    // SAFETY: The owner programs a scalar wake pin before closing the saved game storage.
    if unsafe { ws154_power_wake_on_low(BOOT) } != 0 || unsafe { game_storage_close() } != 0 {
        notice(c"POWER ERROR", c"COULD NOT PREPARE SLEEP", c"TRY AGAIN");
        return false;
    }
    // SAFETY: All screen arguments are static terminated strings and the display is still open.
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
    // SAFETY: The stack array retains every GPIO for the duration of the hold operation.
    if unsafe { ws154_power_hold_for_deep_sleep(held.as_ptr(), held.len()) } != 0 {
        notice(c"POWER ERROR", c"COULD NOT HOLD POWER STATE", c"TRY AGAIN");
        return false;
    }
    // SAFETY: The shutdown task may block while the button is held before sleep.
    unsafe {
        ws154_power_wait_released(BOOT);
        game_audio_shutdown();
        player_log!(false, c"PLAYER_OFF,saved,1,wake,BOOT");
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn power_restart(transport: u32) -> bool {
    // SAFETY: The controller switch runs on the session owner before storage teardown.
    if !unsafe { game_session_ensure_saved() } {
        return false;
    }
    // SAFETY: The settings owner copies the prior transport for rollback.
    let previous = unsafe { controller_saved() };
    // SAFETY: The application retains its settings handle across this controller update.
    let mut error = unsafe { controller_save(transport) };
    if error == 0 {
        // SAFETY: The session was saved before this owner relinquishes storage.
        error = unsafe { game_storage_close() };
        if error != 0 {
            // SAFETY: The original settings handle remains available to restore the previous selection.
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
    // SAFETY: The owner retires audio and display after storage closed. The log receives an integer transport.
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
    // SAFETY: The board latch constant selects the dedicated battery output during startup.
    let error = unsafe { ws154_power_latch_on(LATCH) };
    if error == 0 {
        // SAFETY: The static latch message is terminated and contains no formatting conversions.
        unsafe {
            player_log!(false, c"PLAYER_BATTERY_LATCH,gpio,17,level,1");
        }
    }
    error
}
