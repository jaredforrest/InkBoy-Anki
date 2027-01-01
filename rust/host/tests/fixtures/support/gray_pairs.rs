use super::*;
pub(super) fn immediate_hold() {
    assert_eq!(fast_display_set_gray_strength(0), 0);
    assert_eq!(fast_display_set_gray_immediate(1), 0);
    assert_eq!(fast_display_set_gray_immediate(2), 0x102);
    // SAFETY: This scenario owns the panel counters through the immediate-hold sequence.
    unsafe {
        panel_state.updates = 0;
        fill(255);
        set(&TUNING);
        full();
        let i = panel_state.scans as usize;
        scan();
        assert_eq!(fast_display_gray_last_scans(), 2);
        assert!(!panel_state.scan_hold[i] && panel_state.scan_hold[i + 1]);
        assert!(panel_state.scan_start[i + 1] == panel_state.scan_end[i]);
        assert_eq!(first(), (176, 11));
        drain();
        assert!(!inkboy_test_display_hold_pending() && first().0 == 0);
        let before = panel_state.scans;
        scan();
        assert!(panel_state.scans == before && fast_display_gray_last_scans() == 0);
    }
}

pub(super) fn cadence() {
    for policy in 0..2 {
        // SAFETY: Reset the virtual panel before measuring the next cadence.
        unsafe {
            panel_state.updates = 0;
            set(&Config {
                scan_policy: policy,
                ..TUNING
            });
            full();
            scan();
            let mut deadline = host_clock_us + 33334;
            let mut previous = 0;
            let initial = panel_state.scans;
            for image in 0..30 {
                fast_display_wait_slot(H, deadline);
                let now = host_clock_us;
                if previous != 0 {
                    assert!((32334..=34334).contains(&(now - previous)));
                }
                previous = now;
                deadline = advance(deadline, now);
                fill(if image % 2 != 0 { 255 } else { 0 });
                scan();
                assert_eq!(fast_display_gray_last_scans(), 2);
            }
            assert!(panel_state.scans - initial == 60);
        }
    }
}

pub(super) fn hold_failure() {
    // SAFETY: The fixture injects the hold fault between panel operations.
    unsafe {
        panel_state.updates = 0;
        fill(255);
        full();
        panel_state.fail_scan_at = panel_state.scans + 2;
        assert_eq!(update(), 99);
        assert_eq!(fast_display_gray_last_scans(), 2);
        assert_eq!(first(), (176, 11));
        assert!(inkboy_test_display_owner().is_null() && pending() == 0);
        panel_state.fail_scan_at = 0;
        panel_state.updates = 0;
        full();
        panel_state.updates = 2402 - 3;
        scan();
        assert!(panel_state.updates == 2401);
        assert_eq!(fast_display_finish(H, BINARY.as_ptr()), 0);
        assert!(panel_state.updates == 2402);
        panel_state.updates = 0;
        full();
        let old = panel_state.scans;
        assert_eq!(fast_display_set_gray_immediate(0), 0);
        assert!(panel_state.scans == old);
        scan();
        assert_eq!(fast_display_gray_last_scans(), 1);
        assert_eq!(fast_display_set_gray_immediate(1), 0);
    }
}

pub(super) fn mixed() {
    // SAFETY: Only the scenario thread advances the mixed refresh sequence.
    unsafe {
        panel_state.updates = 0;
        fill(255);
        assert_eq!(fast_display_set_gray_holds(0xffff ^ (1 << 12)), 0);
        assert_eq!(fast_display_set_gray_holds(0), 0x102);
        full();
        let i = panel_state.scans as usize;
        scan();
        assert_eq!(first(), (160, 10));
        assert!(!panel_state.scan_hold[i] && !panel_state.scan_hold[i + 1]);
        assert!(panel_state.scan_start[i + 1] == panel_state.scan_end[i]);
        drain();
        assert!(first().0 == 0 && panel_state.scan_hold[panel_state.scans as usize - 1]);
        assert!(panel_state.scans as usize - i == 13);
    }
}

pub(super) fn second_failure() {
    // SAFETY: The second-pulse failure flag is set before synchronous dispatch.
    unsafe {
        panel_state.updates = 0;
        full();
        panel_state.fail_scan_at = panel_state.scans + 2;
        assert_eq!(update(), 99);
        assert_eq!(pending(), 0);
        assert_eq!(update(), 0x103);
        panel_state.fail_scan_at = 0;
        assert_eq!(fast_display_set_gray_holds(0xffff), 0);
    }
}
pub(super) fn dithered() {
    // SAFETY: The binary framebuffer stays live for the entire full refresh.
    unsafe {
        assert_eq!(fast_display_full(H, BINARY.as_ptr(), 0), 0);
        assert!(panel_state.frame_rate == 2 && panel_state.strength == 0);
        assert!(inkboy_test_display_gray().is_null() && !inkboy_test_display_counters().is_null());
        host_heap_fail_all = true;
        assert_eq!(fast_display_full(H, BINARY.as_ptr(), 1), 0x101);
        assert_eq!(pending(), 0);
        heap_caps_free(inkboy_test_display_counters().cast());
    }
}
