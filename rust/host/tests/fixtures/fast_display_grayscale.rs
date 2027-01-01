//! Timing, pulse planning, failure recovery and menu transitions against a fake SSD1681.
use inkboy_core::{fast_display::*, gray_plan::*};
use std::{ffi::c_void, ptr};
#[path = "support/panel.rs"]
mod panel;
use panel::{host_panel as panel_state, host_panel_reset};
#[path = "support/gray_delivery.rs"]
mod delivery;
#[path = "support/gray_pairs.rs"]
mod pairs;
#[path = "support/gray_planning.rs"]
mod planning;
unsafe extern "C" {
    fn host_fakes_reset();
    static mut host_clock_us: i64;
    static mut host_heap_fail_all: bool;
    fn heap_caps_free(ptr: *mut c_void);
}

const QUIET: Adaptive = Adaptive {
    history_mode: 0,
    weak_wl: 0,
    return_delta: [-1, 0, 0, 0, 0, 0],
    reverse_percent: [150, 0, 0, 0, 0, 0],
};
const TUNING: Config = Config {
    dose: [[0, 4, 8, 12], [8, 0, 4, 12], [8, 2, 0, 12], [12, 3, 2, 0]],
    ..DEFAULT_CONFIG
};
const FIRST: usize = 28 * 200 + 20;
const H: *mut c_void = ptr::without_provenance_mut(1);
static BINARY: [u8; 5000] = [255; 5000];
static mut GAME: [u8; 5760] = [0; 5760];

fn game() -> *mut u8 {
    (&raw mut GAME).cast()
}
fn fill(value: u8) {
    // SAFETY: GAME is the fixture's exclusive 5760-byte image between synchronous refreshes.
    unsafe { game().write_bytes(value, 5760) }
}
fn full() {
    assert_eq!(unsafe { fast_display_full(H, BINARY.as_ptr(), 1) }, 0);
}
fn update() -> i32 {
    // SAFETY: H is the fake panel token and BINARY holds a full static bit plane.
    unsafe { fast_display_update(H, BINARY.as_ptr()) }
}
fn scan() {
    assert_eq!(update(), 0)
}
fn pending() -> u32 {
    fast_display_pending(H)
}
fn drain() {
    while pending() != 0 {
        scan();
    }
}
fn remaining(pixel: u16) -> u8 {
    ((pixel >> 8) & 15) as u8
}
fn first() -> (u8, u8) {
    // SAFETY: The active grayscale backend owns the plan and FIRST is within its pixel array.
    let pixel = unsafe { (*inkboy_test_display_gray()).pixel[FIRST] };
    (pixel as u8, remaining(pixel))
}
fn set(c: &Config) {
    assert_eq!(unsafe { fast_display_set_gray_config(c) }, 0);
}
fn advance(deadline: i64, now: i64) -> i64 {
    if deadline == 0 {
        now + 33334
    } else if now < deadline {
        deadline
    } else {
        deadline + ((now - deadline) / 33334 + 1) * 33334
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // SAFETY: Reset the host and its private panel before allocating the grayscale backend.
    unsafe {
        host_fakes_reset();
        host_panel_reset();
        panel_state.require_gray_frame_rate = true;
        set(&TUNING);
        assert_eq!(fast_display_set_gray_adaptive(&QUIET), 0);
    }
    assert_eq!(fast_display_set_gray_immediate(0), 0);
    assert_eq!(fast_display_set_gray_holds(0xffff), 0);
    planning::run();
    delivery::overlay();
    delivery::live_tuning();
    delivery::failed_scan();
    delivery::cadence();
    delivery::voltage();
    pairs::immediate_hold();
    pairs::cadence();
    pairs::hold_failure();
    pairs::mixed();
    pairs::second_failure();
    pairs::dithered();
    0
}
