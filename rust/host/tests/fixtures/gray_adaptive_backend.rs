//! Calibrated routes and live adaptive-drive allocation, delivery and release.
#[path = "support/panel.rs"]
mod panel;
use inkboy_core::{fast_display::*, gray_plan::*};
use panel::{host_panel, host_panel_reset};
use std::{ffi::c_void, ptr};

unsafe extern "C" {
    fn host_fakes_reset();
    static mut host_heap_fail_all: bool;
    fn heap_caps_free(data: *mut c_void);
}
const H: *mut c_void = ptr::without_provenance_mut(1);
const PROBE: usize = 28 * 200 + 20;
static BINARY: [u8; 5000] = [255; 5000];
const QUIET: Adaptive = Adaptive {
    history_mode: 0,
    weak_wl: 0,
    return_delta: [-1, 0, 0, 0, 0, 0],
    reverse_percent: [150, 0, 0, 0, 0, 0],
};
const TUNING: Config = Config {
    dose: [[0, 2, 4, 7], [4, 0, 1, 6], [4, 1, 0, 5], [7, 3, 2, 0]],
    ..DEFAULT_CONFIG
};

#[path = "support/adaptive_history.rs"]
mod routes;
fn remaining(p: &Plan) -> u8 {
    ((p.pixel[PROBE] >> 8) & 15) as u8
}

fn update() {
    assert_eq!(unsafe { fast_display_update(H, BINARY.as_ptr()) }, 0);
}
fn settle() {
    update();
    while fast_display_pending(H) != 0 {
        update();
    }
}
fn disable(options: Adaptive) {
    let off = Adaptive {
        history_mode: 0,
        weak_wl: 0,
        ..options
    };
    // SAFETY: The fixture owns the plan and compares old buffer addresses without dereferencing them.
    unsafe {
        let p = inkboy_test_display_gray();
        let saved = (*p).history;
        let buffers = inkboy_test_display_weak_buffers();
        assert_eq!(fast_display_reserve_gray_adaptive(&off), 0);
        assert_eq!(inkboy_test_display_adaptive().history_mode, 3);
        assert_eq!((*p).history_mode, 3);
        assert_eq!((*p).history, saved);
        assert_eq!(inkboy_test_display_weak_buffers(), buffers);
        let before = host_panel.updates;
        assert_eq!(fast_display_set_gray_adaptive(&off), 0);
        assert!(host_panel.updates == before);
        assert!(
            (*p).history.is_null()
                && inkboy_test_display_history().is_null()
                && inkboy_test_display_weak_buffers().is_null()
        );
        assert_eq!(fast_display_full(H, BINARY.as_ptr(), 0), 0);
        heap_caps_free(inkboy_test_display_counters().cast());
    }
}
fn weak_delivery(mut options: Adaptive) {
    let mut frame = [0u8; 5760];
    let game = frame.as_mut_ptr();
    // SAFETY: The scenario's game framebuffer remains alive through all updates.
    unsafe {
        fast_display_set_gray_game(game);
        assert_eq!(fast_display_full(H, BINARY.as_ptr(), 1), 0);
        let p = inkboy_test_display_gray();
        assert!(!(*p).history.is_null() && (*p).history_mode == 3 && (*p).adaptive_configured);
        let scans = host_panel.scans;
        host_panel.special_pixels = 0;
        *game = 1 | (2 << 2) | (3 << 4);
        update();
        assert!(host_panel.special_pixels == 1 && host_panel.scans == scans + 2);
        while fast_display_pending(H) != 0 {
            update();
        }
        assert!(host_panel.special_pixels == 2);
        for (i, level) in [128, 64, 0].into_iter().enumerate() {
            assert_eq!((*p).pixel[PROBE + i] & 255, level);
        }
        let before = host_panel.special_pixels;
        *game = (*game & !3) | 2;
        settle();
        assert!(host_panel.special_pixels == before);
        *game &= !3;
        for _ in 0..5 {
            update();
        }
        assert_eq!(remaining(&*p), 1);
        assert!((*p).pixel[PROBE] & 255 >= 160);
        *game |= 1;
        settle();
        assert!(host_panel.special_pixels == before);
        options.weak_wl = 2;
        let updates = host_panel.updates;
        assert_eq!(fast_display_set_gray_adaptive(&options), 0);
        assert!(host_panel.updates == updates);
        *game &= !3;
        settle();
        *game |= 1;
        settle();
        assert!(host_panel.special_pixels == before + 2 && host_panel.wave_mode == 2);
        fast_display_set_gray_game(ptr::null());
        disable(options);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // SAFETY: The virtual panel and heap are idle when the test resets them.
    unsafe {
        host_fakes_reset();
        host_panel_reset();
        host_panel.require_gray_frame_rate = true;
        assert_eq!(fast_display_set_gray_adaptive(&QUIET), 0);
    }
    routes::history();
    let options = Adaptive {
        history_mode: 3,
        weak_wl: 1,
        ..QUIET
    };
    // SAFETY: Only the host thread toggles allocator failure between synchronous reservations.
    unsafe {
        for (fail, expected) in [(true, 0x101), (false, 0)] {
            host_heap_fail_all = fail;
            assert_eq!(fast_display_reserve_gray_adaptive(&options), expected);
            assert!(inkboy_test_display_adaptive() == QUIET);
        }
        assert_eq!(fast_display_set_gray_adaptive(&options), 0);
        assert!(
            !inkboy_test_display_history().is_null()
                && !inkboy_test_display_weak_buffers().is_null()
        );
        assert_eq!(fast_display_set_gray_config(&TUNING), 0);
    }
    assert_eq!(fast_display_set_gray_immediate(1), 0);
    assert_eq!(fast_display_set_gray_holds(0xffff), 0);
    weak_delivery(options);
    0
}
