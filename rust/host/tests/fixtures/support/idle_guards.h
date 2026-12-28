#pragma once

static void check_select(void) {
    /* Switching transport while parked restores the pads before the host is touched. */
    start(CONTROLLER_USB);
    park();
    assert(controller_select(CONTROLLER_BLUETOOTH) == ESP_OK && !controller_parked() &&
           !host_usb_pads_detached);
    assert(before("usb_pads_restore", "usb_start") && !usb_gamepad_running() &&
           controller_transport() == CONTROLLER_BLUETOOTH);
}

static void check_saving(void) {
    start(CONTROLLER_USB);
    park();
    save_idle = false;
    untouched();
}

static void check_held(void) {
    start(CONTROLLER_USB);
    park();
    host_gpio_drive(0, 0);
    host_task_run(watch());
    untouched();
}

static void check_already_light(void) {
    start(CONTROLLER_USB);
    park();
    host_pm_config.light_sleep_enable = true;
    host_semaphore_wait_hook = NULL;
    assert(!menu_idle_wait(host_clock_us + 50000) && !host_trace_has("esp_pm_configure") &&
           !host_trace_has("gpio_hold_en"));
}

static void check_press_during_stop(void) {
    /* A press while the host stops reaches the menu and is not slept on. */
    start(CONTROLLER_USB);
    host_clock_us += 2000000;
    fake_usb_stop_hook = press_during_stop;
    assert(controller_menu_service() && controller_parked());
    untouched();
    assert(input_hardware_event() == INPUT_PREVIOUS);
}

static void check_pm_error(void) {
    start(CONTROLLER_USB);
    park();
    host_pm_configure_error = ESP_ERR_NOT_SUPPORTED;
    assert(!menu_idle_wait(host_clock_us + 50000) && !hooks && awake_waits == 1);
    assert(host_trace_has("esp_pm_configure(160,40,ls=1)") && !host_trace_has("ls=0"));
    restored();
    assert(controller_parked() && !host_trace_has("usb_start"));
}

static void check_usb_stop_fails(void) {
    /* A host that will not stop stays running; parking is not retried in a loop. */
    start(CONTROLLER_USB);
    host_clock_us += 2000000;
    fake_usb_stop_timeouts = 3;
    assert(!controller_menu_service() && !controller_parked() && usb_gamepad_running() &&
           fake_usb_stops == 3);
    assert(!controller_menu_service() && fake_usb_stops == 3 &&
           controller_menu_deadline() == INT64_MAX);
    untouched();
}

static void check_detach_fails(void) {
    start(CONTROLLER_USB);
    host_clock_us += 2000000;
    host_usb_detect_error = ESP_FAIL;
    assert(!controller_menu_service() && !controller_parked() && usb_gamepad_running() &&
           fake_usb_starts == 2);
    assert(!controller_menu_service() && fake_usb_stops == 1);
}

static void check_missed_interrupt(void) {
    start(CONTROLLER_USB);
    park();
    script(SILENT_PRESS, -1);
    assert(menu_idle_wait(INT64_MAX) && hooks == 1 && host_log_count("poll,1") == 1);
    restored();
    host_task_run(watch()); /* The backstop woke the button task, which now samples the press. */
    assert(!input_board_idle());
}
