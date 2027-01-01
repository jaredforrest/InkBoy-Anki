use super::*;

pub(super) fn check_select() {
    // SAFETY: The test owns the simulated pads through the parked transport transition.
    unsafe {
        /* Switching transport while parked restores the pads before the host is touched. */
        start(USB);
        park();
        assert!(controller_select(BLE) == 0 && !controller_parked() && !host_usb_pads_detached);
        assert!(
            before(c"usb_pads_restore", c"usb_start")
                && !usb_gamepad_running()
                && controller_transport() == BLE
        );
    }
}

pub(super) fn check_saving() {
    // SAFETY: The virtual scheduler alone changes the save-in-progress state while parked.
    unsafe {
        start(USB);
        park();
        SAVE_IDLE = false;
        untouched();
    }
}

pub(super) fn check_held() {
    // SAFETY: This scenario drives held input and observes the host on the same thread.
    unsafe {
        start(USB);
        park();
        host_gpio_drive(0, 0);
        host_task_run(watch());
        untouched();
    }
}

pub(super) fn check_already_light() {
    // SAFETY: The fixture owns the sleep-state flags before attempting another idle cycle.
    unsafe {
        start(USB);
        park();
        host_pm_config.light_sleep_enable = true;
        host_semaphore_wait_hook = None;
        assert!(
            !menu_idle_wait(host_clock_us + 50000)
                && !host_trace_has(c"esp_pm_configure".as_ptr())
                && !host_trace_has(c"gpio_hold_en".as_ptr())
        );
    }
}

pub(super) fn check_press_during_stop() {
    // SAFETY: The stop hook injects the button synchronously on the same virtual scheduler.
    unsafe {
        /* A press while the host stops reaches the menu and is not slept on. */
        start(USB);
        host_clock_us += 2000000;
        fake_usb_stop_hook = Some(press_during_stop);
        assert!(controller_menu_service() && controller_parked());
        untouched();
        assert!(input_hardware_event() == INPUT_PREVIOUS);
    }
}

pub(super) fn check_pm_error() {
    // SAFETY: Inject the power-management error before dispatching an idle operation.
    unsafe {
        start(USB);
        park();
        host_pm_configure_error = 0x106;
        assert!(!menu_idle_wait(host_clock_us + 50000) && HOOKS == 0 && AWAKE_WAITS == 1);
        assert!(
            host_trace_has(c"esp_pm_configure(160,40,ls=1)".as_ptr())
                && !host_trace_has(c"ls=0".as_ptr())
        );
        restored();
        assert!(controller_parked() && !host_trace_has(c"usb_start".as_ptr()));
    }
}

pub(super) fn check_usb_stop_fails() {
    // SAFETY: The stop timeout and retry counts are local to this virtual USB host.
    unsafe {
        /* A host that will not stop stays running; parking is not retried in a loop. */
        start(USB);
        host_clock_us += 2000000;
        fake_usb_stop_timeouts = 3;
        assert!(
            !controller_menu_service()
                && !controller_parked()
                && usb_gamepad_running()
                && fake_usb_stops == 3
        );
        assert!(
            !controller_menu_service()
                && fake_usb_stops == 3
                && controller_menu_deadline() == i64::MAX
        );
        untouched();
    }
}

pub(super) fn check_detach_fails() {
    // SAFETY: Detach errors are configured between synchronous host operations.
    unsafe {
        start(USB);
        host_clock_us += 2000000;
        host_usb_detect_error = -1;
        assert!(
            !controller_menu_service()
                && !controller_parked()
                && usb_gamepad_running()
                && fake_usb_starts == 2
        );
        assert!(!controller_menu_service() && fake_usb_stops == 1);
    }
}

pub(super) fn check_missed_interrupt() {
    // SAFETY: The missed interrupt and its recovery use this fixture's private GPIO state.
    unsafe {
        start(USB);
        park();
        script(SILENT_PRESS, -1);
        assert!(menu_idle_wait(i64::MAX) && HOOKS == 1 && host_log_count(c"poll,1".as_ptr()) == 1);
        restored();
        host_task_run(watch()); /* The backstop woke the button task, which now samples the press. */
        assert!(!input_board_idle());
    }
}
