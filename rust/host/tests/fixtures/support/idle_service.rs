use super::*;

pub(super) fn check_disconnect() {
    // SAFETY: The test controls the sole USB connection source through disconnect and wake.
    unsafe {
        start(USB);
        fake_usb_report(0);
        assert!(!controller_menu_service() && controller_status() == USB_CONNECTED);
        host_clock_us += 30000000;
        untouched(); /* Connected: awake. */
        fake_usb_unplug();
        assert!(controller_menu_deadline() <= host_clock_us); /* Handled on the next loop pass. */
        host_trace_clear();
        assert!(
            controller_menu_service()
                && controller_parked()
                && before(c"usb_stop", c"usb_pads_detach")
                && !host_trace_has(c"usb_start".as_ptr())
        );
        assert!(host_gpio_interrupt_armed(20, HIGH_LEVEL) && controller_status() == USB_WAIT);
        PLUG_WAKE_EXPECTED = true;
        script(PRESS, -1);
        assert!(menu_idle_wait(i64::MAX) && HOOKS == 1);
    }
}

pub(super) fn check_gameplay() {
    // SAFETY: The scheduler processes controller and gameplay requests serially.
    unsafe {
        /* Gameplay and controller waits start a parked host first, as before. */
        start(USB);
        park();
        input_set_gameplay(true);
        assert!(
            before(c"usb_pads_restore", c"usb_start")
                && usb_gamepad_running()
                && !controller_parked()
        );
        input_set_gameplay(false);
        host_clock_us += 2000000;
        assert!(controller_menu_service() && controller_parked());
        host_trace_clear();
        host_delay_hook = Some(connect_on_delay);
        assert!(
            input_wait_controller()
                && before(c"usb_pads_restore", c"usb_start")
                && controller_connected()
        );
        host_clock_us += 2000000;
        host_delay_hook = None;
        input_set_gameplay(true);
        input_set_gameplay(false); /* Not parked: nothing restarts. */
        assert!(fake_usb_starts == 3 && !controller_menu_service());
    }
}

pub(super) fn check_deadline() {
    // SAFETY: The analog deadline and elapsed times use the same private virtual clock.
    unsafe {
        /* Analog power-down due in 750 ms: a timer wake ends the sleep on time with pins released and
         * PM restored for the panel transaction; the next wait sleeps again. Long waits use the
         * backstop. */
        start(USB);
        park();
        let due = host_clock_us + 750000;
        assert!(
            menu_idle_wait(due) && HOOKS == 1 && host_clock_us >= due && host_clock_us < due + 1000
        );
        restored();
        host_trace_clear();
        host_log_clear();
        let later = host_clock_us + 3500000;
        script(TIMER, -1);
        assert!(
            menu_idle_wait(later)
                && HOOKS == 4
                && host_clock_us >= later
                && host_clock_us < later + 1000
        );
        restored();
        assert!(host_log_count(c"PLAYER_MENU_IDLE,sleep".as_ptr()) == 1); /* The backstop does not leave sleep. */
    }
}

pub(super) fn check_pc_mode() {
    // SAFETY: The fixture sets PC mode before driving its emulated pads.
    unsafe {
        /* USB: PC without a PC: today's pads, no D+ detection. */
        start(USB);
        assert!(controller_toggle_usb() == 0 && controller_status() == USB_PC);
        host_clock_us += 5000000;
        assert!(
            !controller_menu_service()
                && !controller_parked()
                && !host_trace_has(c"usb_pads".as_ptr())
        );
        host_trace_clear();
        PLUG_WAKE_EXPECTED = false;
        script(PRESS, -1);
        assert!(menu_idle_wait(i64::MAX) && HOOKS == 1);
        restored();
        assert!(
            !host_trace_has(c"usb_".as_ptr())
                && controller_status() == USB_PC
                && input_hardware_event() == INPUT_SELECT
        );
        assert!(controller_toggle_usb() == 0 && usb_gamepad_running()); /* Back to the controller: a new attempt. */
        host_clock_us += 2000000;
        assert!(controller_menu_service() && controller_parked());
        host_trace_clear();
        assert!(
            controller_toggle_usb() == 0 && controller_status() == USB_PC && !controller_parked()
        );
        assert!(
            host_trace_has(c"usb_pads_restore".as_ptr())
                && !host_trace_has(c"usb_start".as_ptr())
                && !usb_gamepad_running()
        );
    }
}

pub(super) fn check_pc_connected() {
    // SAFETY: Connection changes and service polling run on the same host thread.
    unsafe {
        start(USB);
        assert!(controller_toggle_usb() == 0);
        host_usj_connected = true;
        untouched();
    }
}

pub(super) fn check_bluetooth() {
    // SAFETY: This case owns the BLE fake and its synchronous connection callbacks.
    unsafe {
        start(BLE);
        untouched();
        assert!(!controller_menu_service() && !controller_parked());
        assert!(controller_select(USB) == 0);
        host_clock_us += 3000000;
        assert!(controller_menu_service() && controller_parked()); /* Switched to USB: detection applies, */
        untouched(); /* but the Bluetooth controller stays enabled after a switch, so no sleep. */
    }
}
