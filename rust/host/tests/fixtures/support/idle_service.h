#pragma once

static void check_disconnect(void) {
    start(CONTROLLER_USB);
    fake_usb_report(0);
    assert(!controller_menu_service() && controller_status() == CONTROLLER_USB_CONNECTED);
    host_clock_us += 30000000;
    untouched(); /* Connected: awake. */
    fake_usb_unplug();
    assert(controller_menu_deadline() <= host_clock_us); /* Handled on the next loop pass. */
    host_trace_clear();
    assert(controller_menu_service() && controller_parked() &&
           before("usb_stop", "usb_pads_detach") && !host_trace_has("usb_start"));
    assert(host_gpio_interrupt_armed(20, GPIO_INTR_HIGH_LEVEL) &&
           controller_status() == CONTROLLER_USB_WAIT);
    plug_wake_expected = true;
    script(PRESS, -1);
    assert(menu_idle_wait(INT64_MAX) && hooks == 1);
}

static void check_gameplay(void) {
    /* Gameplay and controller waits start a parked host first, as before. */
    start(CONTROLLER_USB);
    park();
    input_set_gameplay(true);
    assert(before("usb_pads_restore", "usb_start") && usb_gamepad_running() &&
           !controller_parked());
    input_set_gameplay(false);
    host_clock_us += 2000000;
    assert(controller_menu_service() && controller_parked());
    host_trace_clear();
    host_delay_hook = connect_on_delay;
    assert(input_wait_controller() && before("usb_pads_restore", "usb_start") &&
           controller_connected());
    host_clock_us += 2000000;
    host_delay_hook = NULL;
    input_set_gameplay(true);
    input_set_gameplay(false); /* Not parked: nothing restarts. */
    assert(fake_usb_starts == 3 && !controller_menu_service());
}

static void check_deadline(void) {
    /* Analog power-down due in 750 ms: a timer wake ends the sleep on time with pins released and
     * PM restored for the panel transaction; the next wait sleeps again. Long waits use the
     * backstop. */
    start(CONTROLLER_USB);
    park();
    const int64_t due = host_clock_us + 750000;
    assert(menu_idle_wait(due) && hooks == 1 && host_clock_us >= due && host_clock_us < due + 1000);
    restored();
    host_trace_clear();
    host_log_clear();
    const int64_t later = host_clock_us + 3500000;
    script(TIMER, -1);
    assert(menu_idle_wait(later) && hooks == 4 && host_clock_us >= later &&
           host_clock_us < later + 1000);
    restored();
    assert(host_log_count("PLAYER_MENU_IDLE,sleep") == 1); /* The backstop does not leave sleep. */
}

static void check_pc_mode(void) {
    /* USB: PC without a PC: today's pads, no D+ detection. */
    start(CONTROLLER_USB);
    assert(controller_toggle_usb() == ESP_OK && controller_status() == CONTROLLER_USB_PC);
    host_clock_us += 5000000;
    assert(!controller_menu_service() && !controller_parked() && !host_trace_has("usb_pads"));
    host_trace_clear();
    plug_wake_expected = false;
    script(PRESS, -1);
    assert(menu_idle_wait(INT64_MAX) && hooks == 1);
    restored();
    assert(!host_trace_has("usb_") && controller_status() == CONTROLLER_USB_PC &&
           input_hardware_event() == INPUT_SELECT);
    assert(controller_toggle_usb() == ESP_OK &&
           usb_gamepad_running()); /* Back to the controller: a new attempt. */
    host_clock_us += 2000000;
    assert(controller_menu_service() && controller_parked());
    host_trace_clear();
    assert(controller_toggle_usb() == ESP_OK && controller_status() == CONTROLLER_USB_PC &&
           !controller_parked());
    assert(host_trace_has("usb_pads_restore") && !host_trace_has("usb_start") &&
           !usb_gamepad_running());
}

static void check_pc_connected(void) {
    start(CONTROLLER_USB);
    assert(controller_toggle_usb() == ESP_OK);
    host_usj_connected = true;
    untouched();
}

static void check_bluetooth(void) {
    start(CONTROLLER_BLUETOOTH);
    untouched();
    assert(!controller_menu_service() && !controller_parked());
    assert(controller_select(CONTROLLER_USB) == ESP_OK);
    host_clock_us += 3000000;
    assert(controller_menu_service() &&
           controller_parked()); /* Switched to USB: detection applies, */
    untouched(); /* but the Bluetooth controller stays enabled after a switch, so no sleep. */
}
