#pragma once

static unsigned fulls, updates, prompts, cancel_step, console_requests;
static bool raw_pending;
static void sample(int pin, int level, int64_t delay) {
    host_gpio_level[pin] = level;
    host_clock_us += delay;
    input_sample_hardware();
}
static void init(void) {
    host_fakes_reset();
    input_set_gameplay(false);
    input_clear_events();
    assert(input_start_hardware_watch() == ESP_OK);
}
static void tap(unsigned pin, unsigned expected) {
    sample(pin, 0, 1);
    sample(pin, 0, 29999);
    assert(input_hardware_event() == 0);
    sample(pin, 0, 1);
    sample(pin, 1, 100000);
    sample(pin, 1, 30000);
    assert(input_hardware_event() == expected && !input_hardware_event());
}
static void hold(unsigned pin, unsigned expected) {
    sample(pin, 0, 1);
    sample(pin, 0, 30000);
    sample(pin, 0, 699999);
    assert(!input_hardware_event());
    sample(pin, 0, 1);
    assert(input_hardware_event() == expected);
    sample(pin, 0, 1000000);
    sample(pin, 1, 1);
    sample(pin, 1, 30000);
    assert(!input_hardware_event());
}
typedef struct {
    int64_t at;
    int pin, level;
} step_t;
static step_t script[8];
static unsigned script_length, script_next;
static void play(void) {
    while (script_next < script_length && host_clock_us >= script[script_next].at) {
        host_gpio_drive(script[script_next].pin, script[script_next].level);
        ++script_next;
    }
}
static void later(int64_t delay, int pin, int level) {
    script[script_length++] = (step_t){host_clock_us + delay, pin, level};
    host_delay_hook = play;
}
static jmp_buf stop;
static int64_t stop_at;
/* A polling task never blocks, so leave it once the scripted presses are over. */
static void poll_until_stop(void) {
    play();
    if (host_clock_us >= stop_at)
        longjmp(stop, 1);
}
static bool armed(int pin, int type) { return host_gpio_interrupt_armed(pin, type); }
/* Runs the real button task until it blocks; returns how many 10 ms polls it made. */
static unsigned run_watch(void) {
    TaskHandle_t task = host_task_find("player_buttons");
    assert(task);
    unsigned before = host_task_delays();
    host_task_run(task);
    return host_task_delays() - before;
}
uint8_t controller_raw(void) {
    if (!raw_pending)
        return 0;
    raw_pending = false;
    return (uint8_t)(1u << (prompts - 1));
}
bool controller_connected(void) { return true; }
uint32_t controller_reports(void) { return 0; }
esp_err_t controller_toggle_usb(void) {
    ++console_requests;
    return ESP_OK;
}
controller_transport_t controller_transport(void) { return CONTROLLER_BLUETOOTH; }
void controller_wake(void) {}
void screen_draw_message(uint8_t *p, const char *title, const char *a, const char *b,
                         const char *c) {
    (void)p;
    (void)a;
    (void)b;
    (void)c;
    if (!strncmp(title, "PRESS ", 6)) {
        ++prompts;
        raw_pending = true;
        if (prompts == cancel_step) {
            hold(18, INPUT_BACK);
            hold(18, INPUT_BACK); /* consumed checks; queue one final Back */
            sample(18, 0, 1);
            sample(18, 0, 30000);
            sample(18, 0, 700000);
        }
    }
}
esp_err_t ssd1681_create(const ssd1681_config_t *config, ssd1681_handle_t *d) {
    (void)config;
    *d = (ssd1681_handle_t)1;
    return ESP_OK;
}
esp_err_t ssd1681_power_on(ssd1681_handle_t d) {
    (void)d;
    return ESP_OK;
}
esp_err_t ssd1681_destroy(ssd1681_handle_t d) {
    (void)d;
    return ESP_OK;
}
esp_err_t ssd1681_analog_power(ssd1681_handle_t d, bool enabled, ssd1681_timing_t *t) {
    (void)d;
    (void)enabled;
    (void)t;
    return ESP_OK;
}
void fast_display_set_gray_game_view(const uint8_t *game, game_view_t view) {
    (void)game;
    (void)view;
}
void fast_display_set_gray_game(const uint8_t *game) {
    fast_display_set_gray_game_view(game, GAME_VIEW_CLASSIC);
}
unsigned fast_display_pending(ssd1681_handle_t d) {
    (void)d;
    return 0;
}
unsigned fast_display_gray_last_scans(void) { return 1; }
unsigned fast_display_standard_last_scans(void) { return 1; }
void fast_display_wait_slot(ssd1681_handle_t d, int64_t deadline) {
    (void)d;
    (void)deadline;
}
esp_err_t fast_display_set_dither_pulses(unsigned b, unsigned w) {
    (void)b;
    (void)w;
    return ESP_OK;
}
esp_err_t fast_display_full(ssd1681_handle_t d, const uint8_t *p, display_mode_t mode) {
    (void)d;
    (void)p;
    (void)mode;
    ++fulls;
    return ESP_OK;
}
esp_err_t fast_display_update(ssd1681_handle_t d, const uint8_t *p) {
    (void)d;
    (void)p;
    ++updates;
    return ESP_OK;
}
