use inkboy_core::fast_display::*;
use std::{
    ffi::{CStr, c_char, c_void},
    ptr,
};
#[path = "support/panel.rs"]
mod panel;
use panel::{host_panel, host_panel_reset};
#[path = "support/dithered_harness.rs"]
mod model;
type Handle = *mut c_void;
const H: Handle = ptr::without_provenance_mut(1);
const MAX: u32 = 2402;
unsafe extern "C" {
    fn host_fakes_reset();
    static mut host_heap_fail_all: bool;
    fn screen_panel() -> *mut u8;
    fn screen_present(changed: bool) -> bool;
    fn screen_close() -> bool;
    fn screen_failed() -> bool;
    fn screen_updates() -> u32;
    fn screen_full_refresh(d: Handle) -> i32;
    fn ssd1681_create(config: *const c_void, out: *mut Handle) -> i32;
    fn ssd1681_power_on(d: Handle) -> i32;
    fn ssd1681_destroy(d: Handle) -> i32;
}

fn settle() {
    while fast_display_pending(H) != 0 {
        assert!(unsafe { screen_present(false) });
    }
}

fn hold_ending(frame: *const u8) {
    assert_eq!(model::driven(), 0);
    assert!(!inkboy_test_display_hold_pending());
    // SAFETY: The active display owns both 5000-byte masks until the next update.
    unsafe {
        for white in [false, true] {
            let mask = inkboy_test_display_mask(white);
            assert!(
                std::slice::from_raw_parts(mask, 5000)
                    .iter()
                    .all(|&v| v == 0)
            );
        }
        let before = (host_panel.scans, host_panel.resumes);
        assert_eq!(fast_display_update(H, frame), 0);
        assert_eq!(before, (host_panel.scans, host_panel.resumes));
    }
}

fn budgets() {
    let frame = model::start();
    for black in 1..=8 {
        for white in 1..=8 {
            model::config(0, black, white);
            // SAFETY: The fixture framebuffer remains allocated across screen_close and holds 5000 bytes.
            unsafe {
                assert!(screen_close());
                frame.write_bytes(85, 5000);
                assert!(
                    screen_present(true)
                        && host_panel.mixed_frames == 1
                        && host_panel.explicit_masks
                );
                assert_eq!(fast_display_pending(H), 0);
                let (fulls, scans) = (host_panel.fulls, host_panel.scans);
                for i in 1000..5000 {
                    *frame.add(i) ^= 255;
                }
                assert!(screen_present(true));
                settle();
                assert!(
                    host_panel.scans == scans + u32::from(black.max(white)) + 1
                        && host_panel.fulls == fulls
                );
                hold_ending(frame);
                *frame.add(1111) ^= 128;
                assert!(screen_present(true));
                *frame.add(1111) ^= 128;
                *frame.add(2222) ^= 8;
                assert!(screen_present(true));
                settle();
                *frame.add(3456) ^= 2;
                assert!(screen_present(true));
                assert_eq!(screen_full_refresh(H), 0);
                assert_eq!(fast_display_pending(H), 0);
            }
        }
    }
}

fn endings() {
    let frame = model::start();
    model::config(0, 4, 4);
    // SAFETY: The initialized panel frame covers byte 1234 and no display worker writes it.
    unsafe {
        assert!(screen_present(true));
        *frame.add(1234) ^= 16;
        assert!(screen_present(true));
        let before = model::counters();
        host_panel.fail_scan_at = host_panel.scans + 1;
        assert!(
            !screen_failed() && !screen_present(false) && screen_failed() && !host_panel.powered
        );
        assert_eq!(before, model::counters());
        assert_eq!(fast_display_pending(H), 0);
        host_panel.fail_scan_at = 0;
        model::config(0, 1, 1);
        assert!(screen_present(true));
        *frame.add(1234) ^= 16;
        assert!(screen_present(true));
        assert_eq!((*inkboy_test_display_counters()).pending_pixels, 0);
        assert!(inkboy_test_display_hold_pending() && fast_display_pending(H) == 1);
        *frame.add(2345) ^= 8;
        assert!(screen_present(true));
        assert!(model::driven() == 1 && inkboy_test_display_hold_pending());
        let before = model::counters();
        host_panel.fail_scan_at = host_panel.scans + 1;
        assert!(!screen_present(false) && !host_panel.powered && model::driven() == 0);
        assert!(inkboy_test_display_hold_pending() && inkboy_test_display_owner().is_null());
        assert_eq!(before, model::counters());
        host_panel.fail_scan_at = 0;
        assert!(screen_present(true));
        assert!(!inkboy_test_display_hold_pending() && fast_display_pending(H) == 0);
        *frame.add(1234) ^= 16;
        assert!(screen_present(true));
        assert!(inkboy_test_display_hold_pending());
        assert_eq!(screen_full_refresh(H), 0);
        assert!(!inkboy_test_display_hold_pending() && fast_display_pending(H) == 0);
    }
}

fn modes() {
    model::start();
    model::config(0, 1, 1);
    // SAFETY: The test owns the display and only samples backend pointers between mode changes.
    unsafe {
        assert!(screen_present(true));
        let (f, s) = (host_panel.fulls, host_panel.scans);
        model::mode(1);
        assert!(screen_present(true) && host_panel.fulls == f + 1 && host_panel.scans == s);
        assert!(inkboy_test_display_counters().is_null() && !inkboy_test_display_gray().is_null());
        let f = host_panel.fulls;
        model::mode(0);
        assert!(screen_present(true) && host_panel.fulls == f + 1);
        assert!(!inkboy_test_display_counters().is_null() && inkboy_test_display_gray().is_null());
        let f = host_panel.fulls;
        model::config(0, 5, 1);
        assert!(screen_present(true) && host_panel.fulls == f + 1);
        assert!(screen_present(true) && host_panel.fulls == f + 1);
        for _ in screen_updates()..MAX - 4 {
            assert!(screen_present(true));
        }
        let before = host_panel.destroys;
        assert!(screen_present(true) && host_panel.destroys == before + 1 && screen_updates() == 1);
        model::mode(1);
        assert!(screen_present(true));
        assert!(screen_close());
        host_heap_fail_all = true;
        model::mode(0);
        let f = host_panel.fulls;
        assert!(
            !screen_present(true)
                && screen_failed()
                && !host_panel.powered
                && host_panel.fulls == f
        );
        host_heap_fail_all = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The checked argv slot holds the runner's terminated display scenario name.
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"arguments" => model::arguments(),
        b"budgets" => budgets(),
        b"endings" => endings(),
        b"modes" => modes(),
        _ => panic!("unknown scenario"),
    }
    0
}
