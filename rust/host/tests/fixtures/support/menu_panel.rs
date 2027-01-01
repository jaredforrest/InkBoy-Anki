//! Panel lifetime and timing shared by input calibration and menu fixtures.
use super::*;
use crate::firmware::viewport::View;
type Display = *mut c_void;
pub(super) static mut FULLS: u32 = 0;
pub(super) static mut UPDATES: u32 = 0;
pub(super) static mut CREATES: u32 = 0;
pub(super) static mut DESTROYS: u32 = 0;
pub(super) static mut PRIMES: u32 = 0;
pub(super) static mut OFFS: u32 = 0;
pub(super) static mut PENDING: u32 = 0;
pub(super) static mut ANALOG_OFF_AT: i64 = 0;
pub(super) static mut UPDATE_END: i64 = 0;
pub(super) static mut CONTENT_NEW: bool = false;
pub(super) static mut DISPLAY_ERROR: bool = false;
pub(super) const TAIL: u32 = 3;
static mut ANALOG: bool = false;
unsafe extern "C" {
    fn screen_panel() -> *mut u8;
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_game_view(_: *const u8, _: View) {}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_game(_: *const u8) {}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_gray_last_scans() -> u32 {
    1
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_standard_last_scans() -> u32 {
    1
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_pending(_: Display) -> u32 {
    // SAFETY: This menu renderer is the only source of pending work.
    unsafe { PENDING }
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_wait_slot(_: Display, _: i64) {}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_dither_pulses(_: u32, _: u32) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_full(_: Display, frame: *const u8, _: u32) -> i32 {
    // SAFETY: The frame is compared by address and the fixture owns the refresh counters.
    unsafe {
        assert_eq!(frame, screen_panel().cast_const());
        FULLS += 1;
        ANALOG = false;
        PENDING = 0;
        if SIMULATE_PANEL_TIME {
            host_clock_us += 1378000;
        }
        i32::from(SCENARIO == 3 || DISPLAY_ERROR)
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_update(_: Display, frame: *const u8) -> i32 {
    // SAFETY: Inline refresh owns the analog state, pending count and simulated clock.
    unsafe {
        assert_eq!(frame, screen_panel().cast_const());
        UPDATES += 1;
        if !ANALOG {
            ANALOG = true;
            PRIMES += 1;
        }
        if CONTENT_NEW {
            PENDING = TAIL;
            CONTENT_NEW = false;
        } else {
            PENDING = PENDING.saturating_sub(1);
        }
        if SIMULATE_PANEL_TIME {
            host_clock_us += 50000;
        }
        UPDATE_END = host_clock_us;
        i32::from(SCENARIO == 3)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ssd1681_create(_: *const c_void, out: *mut Display) -> i32 {
    // SAFETY: The ABI supplies a writable handle slot and the sentinel is never dereferenced.
    unsafe {
        out.write(std::ptr::dangling_mut());
        CREATES += 1;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn ssd1681_power_on(_: Display) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn ssd1681_destroy(display: Display) -> i32 {
    // SAFETY: The mock only tests the handle for null before updating its own state.
    unsafe {
        if !display.is_null() {
            DESTROYS += 1;
        }
        ANALOG = false;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn ssd1681_analog_power(_: Display, on: bool, _: *mut c_void) -> i32 {
    // SAFETY: Power transitions and the virtual timer are serialized by the menu loop.
    unsafe {
        if SIMULATE_PANEL_TIME {
            assert!(!on);
        }
        ANALOG = on;
        OFFS += 1;
        ANALOG_OFF_AT = host_clock_us;
        if SIMULATE_PANEL_TIME {
            host_clock_us += 140000;
        }
    }
    0
}
