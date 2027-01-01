use super::*;
pub(super) fn overlay() {
    fill(85);
    // SAFETY: The fixture holds the game image for the lifetime of the overlay.
    unsafe {
        fast_display_set_gray_game(game());
        full();
        assert!(panel_state.frame_rate == 7 && panel_state.fast_transport);
        assert_eq!(pending(), 23040);
        scan();
        assert_eq!(first().0, 160);
        scan();
        assert_eq!(first().0, 128);
        assert_eq!(pending(), 1);
        scan();
        assert_eq!(pending(), 0);
        let before = panel_state.scans;
        scan();
        assert!(panel_state.scans == before);
        fast_display_set_gray_game(ptr::null());
        scan();
        drain();
        assert_eq!(first().0, 192);
        fast_display_set_gray_game(game());
        full();
        assert_eq!((first().0, pending()), (192, 23040));
        scan();
    }
}

pub(super) fn live_tuning() {
    let pixel = first();
    // SAFETY: Sample the mock panel counters only between synchronous tuning updates.
    unsafe {
        let before = (panel_state.scans, panel_state.updates);
        let mut config = TUNING;
        config.dose[0][1] = 2;
        set(&config);
        assert_eq!(before, (panel_state.scans, panel_state.updates));
        assert_eq!(first(), pixel);
        config.dose[0][1] = 13;
        assert_eq!(fast_display_set_gray_config(&config), 0x102);
        assert_eq!((*inkboy_test_display_gray()).config.dose[0][1], 2);
        set(&TUNING);
    }
}

pub(super) fn failed_scan() {
    // SAFETY: Inject a scan failure before dispatch on the sole simulated panel thread.
    unsafe { panel_state.scan_fails = true };
    assert_eq!(update(), 99);
    assert_eq!(pending(), 0);
    assert_eq!(update(), 0x103);
    // SAFETY: The failed update has returned before allowing the next full refresh.
    unsafe { panel_state.scan_fails = false };
    full();
    assert_eq!((first().0, pending()), (192, 23040));
}

pub(super) fn cadence() {
    for slow in 0..3 {
        set(&Config {
            scan_policy: u8::from(slow == 2),
            ..TUNING
        });
        // SAFETY: This test exclusively resets the simulated update count between cadence runs.
        unsafe {
            panel_state.updates = 0;
            panel_state.scan_us = if slow == 1 { 22000 } else { 13000 };
            fill(255);
            full();
            scan();
            inkboy_test_display_set_prepared(panel_state.scan_us + 1000);
            let mut deadline = host_clock_us + 33334;
            let mut previous = 0;
            let mut images = 0;
            let initial = panel_state.scans;
            host_clock_us = deadline;
            while images < 30 {
                fast_display_wait_slot(H, deadline);
                let now = host_clock_us;
                if now >= deadline {
                    if previous != 0 {
                        assert!(
                            (32334..=34334).contains(&(now - previous)),
                            "policy={slow}, image={images}, now={now}, previous={previous}, deadline={deadline}, \
                                last={}, cost={}",
                            inkboy_test_display_last_start(),
                            inkboy_test_display_cost()
                        );
                    }
                    previous = now;
                    images += 1;
                    fill(if images % 2 != 0 { 255 } else { 0 });
                    deadline = advance(deadline, now);
                }
                scan();
            }
            let scans = panel_state.scans - initial;
            if slow == 0 {
                assert!(scans >= 58)
            } else {
                assert_eq!(scans, 30)
            }
        }
    }
}

pub(super) fn voltage() {
    // SAFETY: Read the voltage test's panel counters while no simulated update is running.
    unsafe {
        let updates = panel_state.updates;
        let changes = panel_state.strength_changes;
        assert_eq!(fast_display_set_gray_strength(4), 0x102);
        assert_eq!(fast_display_set_gray_strength(2), 0);
        assert!(panel_state.strength_changes == changes && panel_state.updates == updates);
        fill(0);
        scan();
        assert!(
            panel_state.strength == 2
                && panel_state.strength_changes == changes + 1
                && panel_state.analog_offs == 1
        );
        assert!(panel_state.updates == updates + 1 && inkboy_test_display_strength() == 2);
        assert_eq!(fast_display_set_gray_strength(0), 0);
        fill(255);
        scan();
        assert!(panel_state.strength == 0 && panel_state.analog_offs == 2);
        assert_eq!(fast_display_set_gray_strength(3), 0);
    }
}
