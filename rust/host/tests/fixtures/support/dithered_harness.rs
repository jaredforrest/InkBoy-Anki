//! Independent model of each pixel's target and outstanding pulse budget.
//! The single fake panel invokes all three hooks synchronously.
#[path = "empty_display.rs"]
mod empty_display;
use super::*;
use inkboy_core::display_config::{DisplayConfig, display_config_set};
static mut TARGET: [u8; 40000] = [0; 40000];
static mut REMAINING: [u8; 40000] = [0; 40000];
static mut FRAME: *mut u8 = ptr::null_mut();
static mut BUDGET: [u8; 2] = [0; 2];
static mut DRIVEN: u32 = 0;

pub fn driven() -> u32 {
    // SAFETY: The simulated panel updates DRIVEN inline before this snapshot.
    unsafe { DRIVEN }
}
unsafe extern "C" fn full(p: *const u8) {
    // SAFETY: Each bit index maps into the supplied 5000-byte plane and the two 40000-entry arrays.
    unsafe {
        for i in 0..40000 {
            TARGET[i] = (*p.add(i / 8) >> (7 - i % 8)) & 1;
            REMAINING[i] = 0;
        }
    }
}

unsafe extern "C" fn before(black: *const u8, white: *const u8) {
    // SAFETY: Both masks and FRAME cover 5000 bytes and the synchronous hook owns the pulse model.
    unsafe {
        DRIVEN = 0;
        for i in 0..5000 {
            let (b, w) = (*black.add(i), *white.add(i));
            let byte = *FRAME.add(i);
            for bit in 0..8 {
                let pixel = i * 8 + bit;
                let mask = 0x80 >> bit;
                let target = u8::from(byte & mask != 0);
                if target != TARGET[pixel] {
                    TARGET[pixel] = target;
                    REMAINING[pixel] = BUDGET[target as usize];
                }
                let pending = REMAINING[pixel] > 0;
                assert_eq!(b & mask != 0, pending && target == 0);
                assert_eq!(w & mask != 0, pending && target == 1);
            }
            DRIVEN += (b | w).count_ones();
            assert_eq!((host_panel.physical[i] & !b) | w, byte);
        }
    }
}

unsafe extern "C" fn after(error: i32) {
    if error == 0 {
        // SAFETY: No other hook runs during this exclusive pass over remaining pulse budgets.
        unsafe {
            for remaining in &mut *(&raw mut REMAINING) {
                *remaining = remaining.saturating_sub(1);
            }
        }
    }
}

pub fn config(mode: u32, black: u8, white: u8) {
    // SAFETY: The config is copied synchronously before this thread updates both pulse budgets.
    unsafe {
        let config = DisplayConfig {
            mode,
            dither_black_pulses: black,
            dither_white_pulses: white,
            graphics: 2,
            ..empty_display::config()
        };
        display_config_set(&config);
        BUDGET = [black, white];
    }
}

pub fn mode(mode: u32) {
    // SAFETY: The test reads the pulse pair between callbacks of its own panel.
    let [black, white] = unsafe { BUDGET };
    config(mode, black, white);
}

pub fn start() -> *mut u8 {
    // SAFETY: Reset the isolated host before exposing the initialized frame to panel hooks.
    unsafe {
        host_fakes_reset();
        host_panel_reset();
        host_panel.scan_us = 20000;
        host_panel.first_scan_extra_us = 250000;
        host_panel.resume_us = 120000;
        host_panel.min_gap_fast_us = 30000;
        host_panel.min_gap_slow_us = 50000;
        host_panel.strict_power_off = true;
        host_panel.on_full = Some(full);
        host_panel.before_scan = Some(before);
        host_panel.after_scan = Some(after);
        FRAME = screen_panel();
        assert!(!FRAME.is_null());
        config(0, 8, 8);
        FRAME
    }
}

pub fn counters() -> Vec<u8> {
    let p = inkboy_test_display_counters();
    assert!(!p.is_null());
    // Plane arrays followed by the u32 pending counter, without padding.
    let size = size_of::<inkboy_core::display_drive::DriveCounters>();
    assert_eq!(size, 5 * 5000 + 4);
    // SAFETY: The checked live counter record comprises five complete planes and one u32 without padding.
    unsafe { std::slice::from_raw_parts(p.cast::<u8>(), size) }.to_vec()
}

pub fn arguments() {
    let frame = start();
    // SAFETY: start supplied a full frame and invalid handles exercise the API's null rejection.
    unsafe {
        assert_eq!(fast_display_full(ptr::null_mut(), frame, 0), 0x102);
        assert_eq!(fast_display_full(H, frame, 3), 0x102);
        assert_eq!(fast_display_update(H, frame), 0x103);
        assert_eq!(fast_display_finish(ptr::null_mut(), frame), 0x102);
        for mode in 0..2 {
            let mut d = ptr::null_mut();
            assert_eq!(ssd1681_create(ptr::null(), &mut d), 0);
            assert_eq!(ssd1681_power_on(d), 0);
            assert_eq!(fast_display_full(d, frame, mode), 0);
            host_panel.updates = MAX - 2;
            let n = host_panel.fulls;
            assert_eq!(fast_display_full(d, frame, mode), 0x103);
            assert!(host_panel.fulls == n + 1);
            assert_eq!(ssd1681_destroy(d), 0);
            assert_eq!(ssd1681_create(ptr::null(), &mut d), 0);
            assert_eq!(ssd1681_power_on(d), 0);
            assert_eq!(fast_display_full(d, frame, mode), 0);
            host_panel.updates = MAX - 2;
            let n = host_panel.fulls;
            assert_eq!(fast_display_finish(d, frame), 0);
            assert!(host_panel.fulls == n + 1 && host_panel.updates == MAX - 1);
            assert!(inkboy_test_display_owner().is_null() && !host_panel.analog);
            assert_eq!(fast_display_update(d, frame), 0x103);
            assert_eq!(fast_display_pending(d), 0);
            host_panel.updates = MAX;
            let n = host_panel.fulls;
            assert_eq!(fast_display_finish(d, frame), 0x103);
            assert!(host_panel.fulls == n);
            assert_eq!(ssd1681_destroy(d), 0);
        }
        assert!(screen_close());
    }
    assert_eq!(fast_display_set_dither_pulses(0, 2), 0x102);
    assert_eq!(fast_display_set_dither_pulses(2, 9), 0x102);
}
