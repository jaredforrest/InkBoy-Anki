//! Save, unmount, latch and restart ordering against isolated SDK fakes.
use crate::{
    fake_game_storage::{fake_storage, fake_storage_reset},
    fake_screen::fake_screen_message_ok,
    fake_wired::fake_restarts,
    firmware::power::*,
};
use std::ffi::{CStr, c_char};
const WIRED: u32 = 2;
const BLE: u32 = 0;
static mut SAVED: u32 = WIRED;
static mut SAVE_OK: bool = true;
static mut ASLEEP: bool = false;

unsafe extern "C" {
    fn host_trace(format: *const c_char, ...);
    fn host_trace_position(text: *const c_char) -> i32;
    fn host_fakes_reset();
    static mut host_wake_enable_error: i32;
    static mut host_deep_sleep_hook: Option<extern "C" fn()>;
}

#[unsafe(no_mangle)]
pub extern "C" fn controller_saved() -> u32 {
    // SAFETY: Only this fixture thread reads and updates the saved controller selection.
    unsafe { SAVED }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_save(value: u32) -> i32 {
    // SAFETY: The trace conversion takes an i32 and the fixture owns the saved selection.
    unsafe {
        host_trace(c"controller_save(%d)".as_ptr(), value as i32);
        SAVED = value;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_ensure_saved() -> bool {
    // SAFETY: The static trace needs no arguments and SAVE_OK is controlled by this thread.
    unsafe {
        host_trace(c"ensure_saved".as_ptr());
        SAVE_OK
    }
}
extern "C" fn sleep() {
    // SAFETY: The fake sleep callback marks state synchronously instead of suspending.
    unsafe { ASLEEP = true }
}
fn start() {
    // SAFETY: Reset the host fakes before scheduling any power transition.
    unsafe {
        host_fakes_reset();
        fake_storage_reset();
        fake_screen_message_ok = true;
        SAVE_OK = true;
        ASLEEP = false;
        host_deep_sleep_hook = Some(sleep);
    }
}
fn position(text: &CStr) -> i32 {
    // SAFETY: The borrowed C string remains terminated until the trace search completes.
    unsafe { host_trace_position(text.as_ptr()) }
}
fn ordered(events: &[&CStr]) {
    let mut prior = -1;
    for event in events {
        let at = position(event);
        assert!(at > prior, "missing or out of order {event:?}");
        prior = at;
    }
}
fn failed(last: &CStr, forbidden: &CStr) {
    power_off();
    assert!(position(last) >= 0 && position(forbidden) < 0);
    assert!(!unsafe { ASLEEP });
}
fn failures() {
    start();
    // SAFETY: The fixture owns the save outcome and sets it before attempting sleep.
    unsafe { SAVE_OK = false };
    failed(c"ensure_saved", c"esp_sleep_enable_ext0_wakeup");
    start();
    // SAFETY: The wake error is injected before the synchronous GPIO setup.
    unsafe { host_wake_enable_error = -1 };
    failed(c"esp_sleep_enable_ext0_wakeup", c"game_storage_close");
    start();
    // SAFETY: The simulated card has no worker changing the close result.
    unsafe { fake_storage.close_error = -1 };
    failed(c"game_storage_close", c"screen_message(OFF)");
    start();
    // SAFETY: This scenario sets the panel response before drawing the shutdown message.
    unsafe { fake_screen_message_ok = false };
    failed(c"screen_message(OFF)", c"gpio_hold_en");
}
fn restart() {
    start();
    // SAFETY: Only the test thread injects save failure into this power transition.
    unsafe {
        SAVE_OK = false;
        SAVED = BLE;
    }
    assert!(
        !power_restart(WIRED) && position(c"controller_save") < 0 && unsafe { fake_restarts } == 0
    );
    start();
    // SAFETY: The card-close result is scripted before requesting a restart.
    unsafe {
        fake_storage.close_error = -1;
        SAVED = BLE;
    }
    assert!(!power_restart(WIRED) && controller_saved() == BLE && unsafe { fake_restarts } == 0);
    assert!(position(c"gpio_hold_en(17)") < 0);
    start();
    // SAFETY: The test controls the saved transport and all subsequent simulated sleep calls.
    unsafe {
        SAVED = BLE;
    }
    assert!(power_restart(WIRED) && controller_saved() == WIRED && unsafe { fake_restarts } == 1);
    ordered(&[
        c"ensure_saved",
        c"controller_save(2)",
        c"game_storage_close",
        c"game_audio_shutdown",
        c"gpio_hold_en(17)",
        c"esp_restart",
    ]);
    assert!(position(c"esp_deep_sleep_start") < 0);
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    start();
    assert_eq!(power_enable_battery(), 0);
    ordered(&[
        c"gpio_set_level(17,1)",
        c"gpio_config(mask=20000,mode=2,pullup=1)",
        c"gpio_hold_dis(17)",
    ]);
    failures();
    start();
    power_off();
    assert!(unsafe { ASLEEP });
    ordered(&[
        c"ensure_saved",
        c"esp_sleep_enable_ext0_wakeup(0,0)",
        c"rtc_gpio_pullup_en(0)",
        c"rtc_gpio_pulldown_dis(0)",
        c"game_storage_close",
        c"screen_message(OFF)",
        c"gpio_hold_en(6)",
        c"gpio_hold_en(17)",
        c"gpio_deep_sleep_hold_en",
        c"game_audio_shutdown",
        c"esp_deep_sleep_start",
    ]);
    restart();
    0
}
