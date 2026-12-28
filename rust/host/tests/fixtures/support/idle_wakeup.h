#pragma once

static void check_usb_press(bool hold) {
    /* Sleeps at once with nothing due; a button wake is a normal press and never starts the host.
     */
    if (hold) {
        press_pin = 18;
        press_us = 1500000;
    }
    start(CONTROLLER_USB);
    park();
    script(TIMER, PRESS);
    assert(menu_idle_wait(INT64_MAX) && hooks == 2);
    restored();
    assert(before("gpio_hold_en(46)", "gpio_wakeup_enable(0,4)") &&
           before("gpio_wakeup_enable(18,4)", "gpio_wakeup_enable(20,5)"));
    assert(before("gpio_wakeup_enable(20,5)", "esp_pm_configure(160,40,ls=1)"));
    assert(before("esp_pm_configure(160,40,ls=1)", "esp_pm_configure(160,40,ls=0)"));
    assert(before("esp_pm_configure(160,40,ls=0)", "gpio_wakeup_disable(20)") &&
           before("gpio_wakeup_disable(18)", "gpio_hold_dis(17)"));
    assert(!controller_menu_service() && controller_parked() && !host_trace_has("usb_start") &&
           !host_trace_has("usb_pads_restore"));
    if (press_pin == 0)
        assert(input_hardware_event() == INPUT_SELECT &&
               !input_hardware_event()); /* The tap that woke it. */
    else {
        assert(!input_board_idle() && input_hardware_event() == INPUT_BACK);
        host_gpio_drive(18, 1);
        host_task_run(watch());
        assert(!input_hardware_event() && input_board_idle());
    }
}

static void check_tap(void) { check_usb_press(false); }
static void check_hold(void) { check_usb_press(true); }
static void check_dp_asleep(void) {
    /* D+ rises while asleep: its interrupt ends the sleep, the host starts and a controller keeps
     * it awake. */
    start(CONTROLLER_USB);
    park();
    script(DP_HIGH, -1);
    assert(menu_idle_wait(INT64_MAX) && hooks == 1 && host_log_count("plug,1") == 1);
    restored();
    host_trace_clear();
    script(TIMER, -1);
    assert(controller_plug_pending() && !menu_idle_wait(INT64_MAX) &&
           !host_trace_has("gpio_hold_en") && !awake_waits); /* Not slept on. */
    assert(controller_menu_service() && before("usb_pads_restore", "usb_start") &&
           usb_gamepad_running() && !controller_parked());
    assert(controller_menu_deadline() == host_clock_us + 2000000 &&
           controller_status() == CONTROLLER_USB_WAIT);
    untouched(); /* The attempt keeps the host running. */
    fake_usb_report(0);
    assert(!controller_menu_service() && controller_status() == CONTROLLER_USB_CONNECTED);
    host_clock_us += 10000000;
    assert(!controller_menu_service() && usb_gamepad_running() &&
           controller_menu_deadline() == INT64_MAX);
    untouched();
}

static void check_dp_missed(void) {
    /* D+ high without its interrupt is found by the 1 s backstop. */
    start(CONTROLLER_USB);
    park();
    script(TIMER, DP_HIGH_SILENT);
    assert(menu_idle_wait(INT64_MAX) && hooks == 2 && host_log_count("plug,1") == 1);
    restored();
    assert(controller_menu_service() && usb_gamepad_running());
}

static void check_dp_awake(void) {
    /* D+ already high when parking, e.g. a controller that dropped off: one attempt at once. */
    start(CONTROLLER_USB);
    fake_usb_report(0);
    assert(!controller_menu_service());
    host_clock_us += 5000000;
    fake_usb_unplug();
    host_gpio_level[20] = 1;
    assert(controller_menu_service() && before("usb_stop", "usb_pads_detach") &&
           before("usb_pads_restore", "usb_start"));
    assert(usb_gamepad_running() && fake_usb_starts == 2 &&
           controller_status() == CONTROLLER_USB_WAIT);
}

static void check_usb_rearm(void) {
    plug_wake_expected = false;
    host_trace_clear();
    host_log_clear();
    script(TIMER, DP_LOW_SILENT); /* No D+ wake while ignored; the backstop sees it go low. */
    assert(menu_idle_wait(INT64_MAX) && hooks == 2 && fake_usb_starts == 2 &&
           !host_trace_has("gpio_wakeup_enable(20"));
    restored();
    assert(controller_plug_pending() && !controller_menu_service() &&
           host_gpio_interrupt_armed(20, GPIO_INTR_HIGH_LEVEL));
    host_gpio_drive(20, 1); /* Plugged again: a fresh attempt. */
    assert(controller_menu_service() && fake_usb_starts == 3);
}

static void check_dp_no_controller(void) {
    /* D+ high but nothing connects within 2 s: stop again and ignore D+ until it reads low once. */
    start(CONTROLLER_USB);
    park();
    host_gpio_drive(20, 1);
    assert(controller_plug_pending() && controller_menu_service() && usb_gamepad_running() &&
           fake_usb_starts == 2);
    host_clock_us += 1999999;
    assert(!controller_menu_service() && usb_gamepad_running());
    host_clock_us += 1;
    assert(controller_menu_service() && controller_parked() && !usb_gamepad_running() &&
           fake_usb_stops == 2);
    assert(!host_gpio_interrupt_armed(20, GPIO_INTR_HIGH_LEVEL) && !controller_plug_pending());
    for (unsigned i = 0; i < 5; ++i)
        assert(!controller_menu_service());
    assert(fake_usb_starts == 2 && controller_status() == CONTROLLER_USB_WAIT);
    check_usb_rearm();
}
