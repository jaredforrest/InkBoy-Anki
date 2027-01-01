use super::*;

pub(super) fn check_usb_press(hold: bool) {
    // SAFETY: The only scheduler advances sleep and the synthetic button wake in order.
    unsafe {
        /* Sleeps at once with nothing due; a button wake is a normal press and never starts the host.
         */
        if hold {
            PRESS_PIN = 18;
            PRESS_US = 1500000;
        }
        start(USB);
        park();
        script(TIMER, PRESS);
        assert!(menu_idle_wait(i64::MAX) && HOOKS == 2);
        restored();
        assert!(
            before(c"gpio_hold_en(46)", c"gpio_wakeup_enable(0,4)")
                && before(c"gpio_wakeup_enable(18,4)", c"gpio_wakeup_enable(20,5)")
        );
        assert!(before(
            c"gpio_wakeup_enable(20,5)",
            c"esp_pm_configure(160,40,ls=1)"
        ));
        assert!(before(
            c"esp_pm_configure(160,40,ls=1)",
            c"esp_pm_configure(160,40,ls=0)"
        ));
        assert!(
            before(c"esp_pm_configure(160,40,ls=0)", c"gpio_wakeup_disable(20)")
                && before(c"gpio_wakeup_disable(18)", c"gpio_hold_dis(17)")
        );
        assert!(
            !controller_menu_service()
                && controller_parked()
                && !host_trace_has(c"usb_start".as_ptr())
                && !host_trace_has(c"usb_pads_restore".as_ptr())
        );
        if PRESS_PIN == 0 {
            assert!(input_hardware_event() == INPUT_SELECT && input_hardware_event() == 0); /* The tap that woke it. */
        } else {
            assert!(!input_board_idle() && input_hardware_event() == INPUT_BACK);
            host_gpio_drive(18, 1);
            host_task_run(watch());
            assert!(input_hardware_event() == 0 && input_board_idle());
        }
    }
}

pub(super) fn check_dp_asleep() {
    // SAFETY: The D+ event is injected by the inline host wait callback.
    unsafe {
        /* D+ rises while asleep: its interrupt ends the sleep, the host starts and a controller keeps
         * it awake. */
        start(USB);
        park();
        script(DP_HIGH, -1);
        assert!(menu_idle_wait(i64::MAX) && HOOKS == 1 && host_log_count(c"plug,1".as_ptr()) == 1);
        restored();
        host_trace_clear();
        script(TIMER, -1);
        assert!(
            controller_plug_pending()
                && !menu_idle_wait(i64::MAX)
                && !host_trace_has(c"gpio_hold_en".as_ptr())
                && AWAKE_WAITS == 0
        ); /* Not slept on. */
        assert!(
            controller_menu_service()
                && before(c"usb_pads_restore", c"usb_start")
                && usb_gamepad_running()
                && !controller_parked()
        );
        assert!(
            controller_menu_deadline() == host_clock_us + 2000000
                && controller_status() == USB_WAIT
        );
        untouched(); /* The attempt keeps the host running. */
        fake_usb_report(0);
        assert!(!controller_menu_service() && controller_status() == USB_CONNECTED);
        host_clock_us += 10000000;
        assert!(
            !controller_menu_service()
                && usb_gamepad_running()
                && controller_menu_deadline() == i64::MAX
        );
        untouched();
    }
}

pub(super) fn check_dp_missed() {
    // SAFETY: The virtual timer and missed-interrupt flag are controlled by this fixture.
    unsafe {
        /* D+ high without its interrupt is found by the 1 s backstop. */
        start(USB);
        park();
        script(TIMER, DP_HIGH_SILENT);
        assert!(menu_idle_wait(i64::MAX) && HOOKS == 2 && host_log_count(c"plug,1".as_ptr()) == 1);
        restored();
        assert!(controller_menu_service() && usb_gamepad_running());
    }
}

pub(super) fn check_dp_awake() {
    // SAFETY: Pin state is established before synchronous host parking begins.
    unsafe {
        /* D+ already high when parking, e.g. a controller that dropped off: one attempt at once. */
        start(USB);
        fake_usb_report(0);
        assert!(!controller_menu_service());
        host_clock_us += 5000000;
        fake_usb_unplug();
        host_gpio_level[20] = 1;
        assert!(
            controller_menu_service()
                && before(c"usb_stop", c"usb_pads_detach")
                && before(c"usb_pads_restore", c"usb_start")
        );
        assert!(usb_gamepad_running() && fake_usb_starts == 2 && controller_status() == USB_WAIT);
    }
}

pub(super) fn check_usb_rearm() {
    // SAFETY: Only this wake scenario updates the expected plug notification.
    unsafe {
        PLUG_WAKE_EXPECTED = false;
        host_trace_clear();
        host_log_clear();
        script(TIMER, DP_LOW_SILENT); /* No D+ wake while ignored; the backstop sees it go low. */
        assert!(
            menu_idle_wait(i64::MAX)
                && HOOKS == 2
                && fake_usb_starts == 2
                && !host_trace_has(c"gpio_wakeup_enable(20".as_ptr())
        );
        restored();
        assert!(
            controller_plug_pending()
                && !controller_menu_service()
                && host_gpio_interrupt_armed(20, HIGH_LEVEL)
        );
        host_gpio_drive(20, 1); /* Plugged again: a fresh attempt. */
        assert!(controller_menu_service() && fake_usb_starts == 3);
    }
}

pub(super) fn check_dp_no_controller() {
    // SAFETY: Simulated attach timeout and rearming share this host's clock and GPIO state.
    unsafe {
        /* D+ high but nothing connects within 2 s: stop again and ignore D+ until it reads low once. */
        start(USB);
        park();
        host_gpio_drive(20, 1);
        assert!(
            controller_plug_pending()
                && controller_menu_service()
                && usb_gamepad_running()
                && fake_usb_starts == 2
        );
        host_clock_us += 1999999;
        assert!(!controller_menu_service() && usb_gamepad_running());
        host_clock_us += 1;
        assert!(
            controller_menu_service()
                && controller_parked()
                && !usb_gamepad_running()
                && fake_usb_stops == 2
        );
        assert!(!host_gpio_interrupt_armed(20, HIGH_LEVEL) && !controller_plug_pending());
        for _ in 0..5 {
            assert!(!controller_menu_service());
        }
        assert!(fake_usb_starts == 2 && controller_status() == USB_WAIT);
        check_usb_rearm();
    }
}
