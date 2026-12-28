#pragma once

static bool save_idle = true;
bool game_session_save_idle(void) { return save_idle; }

static const int pins[] = {17, 6, 9, 10, 11, 12, 13, 42, 46};
/* What happens during each blocked wait: a timer wake, a tap/hold, D+ with or without its
 * interrupt. */
enum { TIMER, PRESS, SILENT_PRESS, DP_HIGH, DP_HIGH_SILENT, DP_LOW_SILENT };
static int actions[8];
static unsigned action_count, hooks, awake_waits;
static int press_pin = 0;
static int64_t press_us = 80000;
static bool plug_wake_expected;

static TaskHandle_t watch(void) {
    TaskHandle_t t = host_task_find("player_buttons");
    assert(t);
    return t;
}
static int64_t release_at;
static void let_go(void) {
    if (release_at && host_clock_us >= release_at) {
        release_at = 0;
        host_gpio_drive(press_pin, 1);
    }
}
static void script(int a, int b) {
    actions[0] = a;
    actions[1] = b;
    action_count = b >= 0 ? 2 : 1;
    hooks = awake_waits = 0;
}

static void blocked(void) {
    if (!host_pm_config.light_sleep_enable) {
        ++awake_waits;
        host_clock_us += (int64_t)host_semaphore_wait_ticks * 1000;
        return;
    }
    assert(host_pm_config.max_freq_mhz == 160 && host_pm_config.min_freq_mhz == 40);
    for (unsigned i = 0; i < sizeof pins / sizeof pins[0]; ++i) {
        char hold[32];
        snprintf(hold, sizeof hold, "gpio_hold_en(%d)", pins[i]);
        assert(host_trace_has(hold));
    }
    assert(host_gpio_wake[0] && host_gpio_wake[18] && !host_trace_has("gpio_hold_dis"));
    assert(host_gpio_wake[20] == plug_wake_expected && !usb_gamepad_running());
    assert(host_semaphore_wait_ticks <= 1000); /* The 1 s missed-wake backstop. */
    const int action = hooks < action_count ? actions[hooks] : TIMER;
    ++hooks;
    if (action == PRESS || action == TIMER || action == SILENT_PRESS)
        host_clock_us += (int64_t)host_semaphore_wait_ticks * 1000;
    if (action == SILENT_PRESS)
        host_gpio_level[press_pin] = 0; /* A wake the GPIO interrupt missed. */
    else if (action == PRESS) {
        release_at = host_clock_us + press_us;
        host_delay_hook = let_go;
        host_gpio_drive(press_pin, 0);
        host_task_run(watch());
    } else if (action == DP_HIGH) {
        host_clock_us += 300000;
        host_gpio_drive(20, 1);
    } else if (action == DP_HIGH_SILENT || action == DP_LOW_SILENT) {
        host_clock_us += (int64_t)host_semaphore_wait_ticks * 1000;
        host_gpio_level[20] = action == DP_HIGH_SILENT;
    }
}

static void start(unsigned transport) {
    host_fakes_reset();
    fake_usb_reset();
    host_nvs_seed("gamepad", "controller", HOST_NVS_U8, &(uint8_t){(uint8_t)transport}, 1);
    nvs_handle_t handle;
    assert(nvs_open("gamepad", NVS_READWRITE, &handle) == ESP_OK);
    controller_load(handle);
    assert(controller_start() == ESP_OK);
    assert(input_start_hardware_watch() == ESP_OK);
    host_task_run(watch());
    host_pm_config = (esp_pm_config_t){.max_freq_mhz = 160, .min_freq_mhz = 40};
    host_semaphore_wait_hook = blocked;
    host_trace_clear();
    script(TIMER, -1);
}

static bool before(const char *a, const char *b) {
    int x = host_trace_position(a), y = host_trace_position(b);
    return x >= 0 && y > x;
}

/* The boot attempt finds nothing within 2 s: the host stops and D+ is watched. */
static void park(void) {
    assert(usb_gamepad_running() && !controller_menu_service()); /* Still inside the attempt. */
    host_clock_us += 2000000;
    assert(controller_menu_service() && controller_parked() && !usb_gamepad_running() &&
           host_usb_pads_detached);
    assert(before("usb_stop", "usb_pads_detach") &&
           host_gpio_interrupt_armed(20, GPIO_INTR_HIGH_LEVEL));
    assert(controller_status() == CONTROLLER_USB_WAIT && controller_running() &&
           !controller_plug_pending());
    assert(!controller_menu_service() && controller_menu_deadline() == INT64_MAX);
    plug_wake_expected = true;
    host_trace_clear();
    host_log_clear();
}

static void restored(void) {
    assert(!host_pm_config.light_sleep_enable && host_pm_config.max_freq_mhz == 160 &&
           host_pm_config.min_freq_mhz == 40);
    assert(!host_gpio_wake[0] && !host_gpio_wake[18] && !host_gpio_wake[20] &&
           host_trace_has("esp_sleep_disable_wakeup_source(7)"));
    for (unsigned i = 0; i < sizeof pins / sizeof pins[0]; ++i) {
        char hold[32];
        snprintf(hold, sizeof hold, "gpio_hold_dis(%d)", pins[i]);
        assert(host_trace_has(hold));
    }
    assert(host_gpio_level[17] == 1 && host_nvs_commits == 0);
}

static void untouched(void) {
    host_trace_clear();
    script(TIMER, -1);
    assert(!menu_idle_wait(host_clock_us + 50000) && !hooks);
    assert(!host_trace_has("esp_pm_configure") && !host_trace_has("gpio_hold_en") &&
           !host_trace_has("gpio_wakeup_enable"));
}

static void press_during_stop(void) {
    host_gpio_drive(0, 0);
    host_task_run(watch());
}
static void connect_on_delay(void) {
    if (usb_gamepad_running())
        fake_usb_report(0);
}
