//! Preserve queued buttons and USB plug detection while the menu sleeps.
use super::{
    IdleConfig, IdleResult, c_void, esp_timer_get_time, gpio_get_level, ws154_idle_next_check,
    ws154_idle_wait,
};
#[cfg(target_arch = "xtensa")]
use crate::target_abi::sdk::{
    MENU_SLEEP_ENABLED, WIRED_PAD_INT, WS154_AMP_ENABLE, WS154_BATTERY_LATCH, WS154_BTN_BOOT,
    WS154_BTN_PWR, WS154_CODEC_RAIL, WS154_EPD_CLK, WS154_EPD_CS, WS154_EPD_DC, WS154_EPD_MOSI,
    WS154_EPD_PWR, WS154_EPD_RST,
};
use crate::{
    controller::{
        controller_bluetooth_started, controller_host_running, controller_parked,
        controller_plug_pending, controller_plug_wakeup, controller_remote_connected,
        controller_transport, controller_transport_name,
    },
    player_log::player_log,
    wired_pad::wired_pad_active,
};
use core::ffi::c_char;
#[cfg(target_arch = "xtensa")]
const HELD: [i32; 9] = [
    WS154_BATTERY_LATCH as i32,
    WS154_EPD_PWR as i32,
    WS154_EPD_RST as i32,
    WS154_EPD_DC as i32,
    WS154_EPD_CS as i32,
    WS154_EPD_CLK as i32,
    WS154_EPD_MOSI as i32,
    WS154_CODEC_RAIL as i32,
    WS154_AMP_ENABLE as i32,
];
#[cfg(not(target_arch = "xtensa"))]
const HELD: [i32; 9] = [17, 6, 9, 10, 11, 12, 13, 42, 46];
#[cfg(not(target_arch = "xtensa"))]
const MENU_SLEEP_ENABLED: usize = 1;
#[cfg(not(target_arch = "xtensa"))]
const BUTTONS: [i32; 3] = [0, 18, 44];
#[cfg(target_arch = "xtensa")]
const BUTTONS: [i32; 3] = [
    WS154_BTN_BOOT as i32,
    WS154_BTN_PWR as i32,
    WIRED_PAD_INT as i32,
];

unsafe extern "C" {
    fn input_wait(deadline: i64);
    fn input_board_idle() -> bool;
    fn input_sleep_wakeup(on: bool) -> i32;
    fn input_watch_wake();
    fn usb_serial_jtag_is_connected() -> bool;
    fn game_session_save_idle() -> bool;
    fn esp_err_to_name(code: i32) -> *const c_char;
}

#[derive(Default)]
struct Wake {
    armed: bool,
    plug: bool,
}

pub fn possible() -> bool {
    unsafe {
        input_board_idle()
            && !controller_remote_connected()
            && !controller_host_running()
            && !controller_bluetooth_started()
            && !usb_serial_jtag_is_connected()
            && game_session_save_idle()
    }
}
pub fn button_down() -> bool {
    let [boot, power, wired] = BUTTONS;
    unsafe {
        if gpio_get_level(boot) != 0
            && gpio_get_level(power) != 0
            && (!wired_pad_active() || gpio_get_level(wired) != 0)
        {
            return false;
        }
        input_watch_wake();
    }
    true
}
extern "C" fn can_sleep(_: *mut c_void) -> bool {
    possible()
}
extern "C" fn poll(_: *mut c_void) -> bool {
    button_down()
}
extern "C" fn idle(_: *mut c_void) -> bool {
    unsafe { input_board_idle() }
}
extern "C" fn pending(_: *mut c_void) -> bool {
    controller_plug_pending()
}
extern "C" fn wait(until: i64, _: *mut c_void) {
    unsafe { input_wait(until) }
}
extern "C" fn asleep(_: *mut c_void) {
    unsafe {
        player_log!(
            false,
            c"PLAYER_MENU_IDLE,sleep,1,transport,%s,parked,%u",
            controller_transport_name(controller_transport()),
            u32::from(controller_parked())
        );
    }
}
unsafe extern "C" fn waking(data: *mut c_void) {
    unsafe {
        (*data.cast::<Wake>()).plug = controller_plug_pending();
    }
}
unsafe extern "C" fn arm(on: bool, data: *mut c_void) -> i32 {
    let state = unsafe { &mut *data.cast::<Wake>() };
    if on {
        let error = unsafe { input_sleep_wakeup(true) };
        state.armed = error == 0;
        return if state.armed {
            controller_plug_wakeup(true)
        } else {
            error
        };
    }
    controller_plug_wakeup(false);
    if state.armed {
        unsafe {
            input_sleep_wakeup(false);
        }
    }
    state.armed = false;
    0
}
fn report(result: &IdleResult, plug: bool) {
    unsafe {
        player_log!(
            false,
            c"PLAYER_MENU_IDLE,wake,%u,ms,%lld,poll,%u,plug,%u,error,%s,pm,%s",
            u32::from(result.slept),
            (esp_timer_get_time() - result.began_us) / 1000,
            u32::from(result.polled),
            u32::from(plug),
            esp_err_to_name(result.error),
            esp_err_to_name(result.restored)
        );
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn menu_idle_wait(deadline: i64) -> bool {
    if MENU_SLEEP_ENABLED == 0 {
        unsafe { input_wait(deadline) };
        return false;
    }
    if esp_timer_get_time() >= deadline || controller_plug_pending() {
        return false;
    }
    let mut state = Wake::default();
    let config = IdleConfig {
        held: HELD.as_ptr(),
        held_count: HELD.len(),
        latch: HELD[0],
        backstop_us: 1_000_000,
        user: (&raw mut state).cast(),
        can_sleep,
        arm,
        idle,
        woken: pending,
        wait,
        poll,
        asleep: Some(asleep),
        waking: Some(waking),
    };
    // All callbacks are synchronous, and only this task borrows state.
    let result = unsafe { ws154_idle_wait(&config, deadline) };
    if result.tried {
        report(&result, state.plug)
    }
    if !result.slept && !controller_plug_pending() {
        let until = if controller_parked() {
            unsafe { ws154_idle_next_check(&config, deadline) }
        } else {
            deadline
        };
        unsafe { input_wait(until) };
    }
    result.slept
}
