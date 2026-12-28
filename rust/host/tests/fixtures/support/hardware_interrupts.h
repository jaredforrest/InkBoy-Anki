#pragma once

static void check_irq_tap(void) {
    const unsigned calls = host_gpio_isr_calls;
    later(100000, 0, 1);
    host_gpio_drive(0, 0);
    assert(host_gpio_isr_calls == calls + 1 && !armed(0, GPIO_INTR_LOW_LEVEL) &&
           !armed(18, GPIO_INTR_LOW_LEVEL));
    unsigned polls = run_watch();
    assert(polls >= 12 && polls <= 15 && input_hardware_event() == INPUT_SELECT &&
           !input_hardware_event());
    assert(armed(0, GPIO_INTR_LOW_LEVEL) && armed(18, GPIO_INTR_LOW_LEVEL) && input_board_idle());
    later(20000, 18, 1);
    host_gpio_drive(18, 0); /* A 20 ms bounce never debounces into an event. */
    assert(run_watch() <= 6 && !input_hardware_event() && input_board_idle());
}

static void check_irq_hold(void) {
    host_gpio_drive(18, 0);
    unsigned polls = run_watch();
    assert(polls >= 72 && polls <= 75 && input_hardware_event() == INPUT_BACK &&
           !input_hardware_event());
    assert(armed(18, GPIO_INTR_HIGH_LEVEL) && armed(0, GPIO_INTR_LOW_LEVEL) &&
           !input_board_idle()); /* Waits for release. */
    host_clock_us += 5000000;
    assert(run_watch() == 0);
    host_gpio_drive(18, 1);
    assert(run_watch() <= 4 && !input_hardware_event() && input_board_idle());
}

static void check_irq_chord(void) {
    host_gpio_drive(0, 0);
    host_gpio_level[18] = 0; /* Second press while interrupts are off: polling sees it. */
    unsigned polls = run_watch();
    assert(polls >= 199 && polls <= 202 && input_hardware_event() == INPUT_PC &&
           console_requests == 1 && !input_hardware_event());
    assert(armed(0, GPIO_INTR_HIGH_LEVEL) && armed(18, GPIO_INTR_HIGH_LEVEL));
    later(1, 18, 1);
    host_gpio_drive(0, 1);
    run_watch();
    assert(!input_hardware_event() && input_board_idle() && armed(0, GPIO_INTR_LOW_LEVEL));
}

static void check_irq_gameplay(void) {
    input_set_gameplay(true);
    host_gpio_drive(0, 0);
    assert(run_watch() <= 4 && input_hardware_event() == INPUT_SELECT &&
           armed(0, GPIO_INTR_HIGH_LEVEL));
    host_gpio_drive(0, 1);
    run_watch();
    assert(!input_hardware_event() && !input_board_idle());
    input_set_gameplay(false);
    assert(input_board_idle());
}

static void check_irq_queue(void) {
    host_gpio_drive(0, 0);
    later(100000, 0, 1);
    run_watch();
    assert(!input_board_idle()); /* Queued event. */
    input_clear_events();
    assert(input_board_idle());
    assert(input_sleep_wakeup(true) == ESP_OK && host_gpio_wake[0] && host_gpio_wake[18]);
    assert(host_trace_has("gpio_wakeup_enable(0,4)") &&
           host_trace_has("gpio_wakeup_enable(18,4)") &&
           host_trace_has("esp_sleep_enable_gpio_wakeup"));
    assert(input_sleep_wakeup(false) == ESP_OK && !host_gpio_wake[0] && !host_gpio_wake[18] &&
           host_trace_has("esp_sleep_disable_wakeup_source(7)"));
    assert(gpio_install_isr_service(0) ==
           ESP_ERR_INVALID_STATE); /* Service stays installed for the panel to share. */
}

static void interrupts(const char *which) {
    /* host_task_run() restarts the task function, so each run repeats the start-up self-test
     * interrupt. */
    assert(run_watch() == 0 && host_gpio_isr_calls == 1);
    assert(armed(0, GPIO_INTR_LOW_LEVEL) && armed(18, GPIO_INTR_LOW_LEVEL) && input_board_idle());
    host_clock_us += 60000000;
    assert(run_watch() == 0); /* Released: nothing polls. */
    if (!strcmp(which, "irq_tap")) {
        check_irq_tap();
        return;
    }
    if (!strcmp(which, "irq_hold")) {
        check_irq_hold();
        return;
    }
    if (!strcmp(which, "irq_chord")) {
        check_irq_chord();
        return;
    }
    if (!strcmp(which, "irq_gameplay")) {
        check_irq_gameplay();
        return;
    }
    if (!strcmp(which, "irq_queue")) {
        check_irq_queue();
        return;
    }
    assert(0);
}
