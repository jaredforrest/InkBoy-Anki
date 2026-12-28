#pragma once

void fast_display_set_gray_game_view(const uint8_t *game, game_view_t view) {
    (void)game;
    (void)view;
}
void fast_display_set_gray_game(const uint8_t *game) {
    fast_display_set_gray_game_view(game, GAME_VIEW_CLASSIC);
}
unsigned fast_display_gray_last_scans(void) { return 1; }
unsigned fast_display_standard_last_scans(void) { return 1; }
unsigned fast_display_pending(ssd1681_handle_t d) {
    (void)d;
    return pending;
}
void fast_display_wait_slot(ssd1681_handle_t d, int64_t image_deadline) {
    (void)d;
    (void)image_deadline;
}
esp_err_t fast_display_set_dither_pulses(unsigned black, unsigned white) {
    (void)black;
    (void)white;
    return ESP_OK;
}

esp_err_t fast_display_full(ssd1681_handle_t d, const uint8_t *frame, display_mode_t mode) {
    (void)d;
    (void)mode;
    assert(frame == screen_panel());
    ++fulls;
    analog = false;
    pending = 0;
    host_clock_us += 1378000;
    return scenario == 3 || display_error ? 1 : ESP_OK;
}

esp_err_t fast_display_update(ssd1681_handle_t d, const uint8_t *frame) {
    (void)d;
    assert(frame == screen_panel());
    ++customs;
    if (!analog) {
        analog = true;
        ++primes;
    }
    if (content_new) {
        pending = tail;
        content_new = false;
    } else if (pending)
        --pending;
    host_clock_us += 50000;
    update_end = host_clock_us;
    return scenario == 3 ? 1 : ESP_OK;
}

esp_err_t ssd1681_create(const ssd1681_config_t *config, ssd1681_handle_t *d) {
    (void)config;
    *d = (ssd1681_handle_t)1;
    ++creates;
    return ESP_OK;
}
esp_err_t ssd1681_power_on(ssd1681_handle_t d) {
    (void)d;
    return ESP_OK;
}
esp_err_t ssd1681_destroy(ssd1681_handle_t d) {
    if (d)
        ++destroys;
    analog = false;
    return ESP_OK;
}

esp_err_t ssd1681_analog_power(ssd1681_handle_t d, bool on, ssd1681_timing_t *t) {
    (void)d;
    (void)t;
    assert(!on);
    analog = false;
    ++offs;
    analog_off_at = host_clock_us;
    host_clock_us += 140000;
    return ESP_OK;
}

void screen_draw_value_menu(uint8_t *p, const char *value, const char *const *items,
                            unsigned selected) {
    (void)p;
    (void)selected;
    ++value_draws;
    if (!strcmp(value, "CONFIRM TEST"))
        assert(!strcmp(items[0], "KEEP CURRENT") && !strcmp(items[1], "OVERWRITE"));
}

void screen_draw_message(uint8_t *p, const char *a, const char *b, const char *c, const char *d) {
    (void)p;
    (void)a;
    (void)b;
    (void)c;
    (void)d;
}

void screen_draw_menu(uint8_t *p, const char *title, const char *subtitle, const char *const *items,
                      unsigned count, unsigned selected) {
    (void)p;
    (void)subtitle;
    (void)items;
    assert(selected < count && strlen(title) <= 32);
    snprintf(last_title, sizeof(last_title), "%s", title);
    content_new = true;
    draw_count = count;
    draw_at[menu_draws++ % 2] = host_clock_us;
}

static void start(unsigned which) {
    host_fakes_reset();
    scenario = which;
    input_step = 0;
    fake_input_boot_event = boot_event;
    fake_input_buttons = buttons;
}

static void set_mode(display_mode_t mode, unsigned black, unsigned white) {
    display_config_t config = display_config_get();
    config.mode = mode;
    config.dither_black_pulses = (uint8_t)black;
    config.dither_white_pulses = (uint8_t)white;
    display_config_set(&config);
}

static const char *items[] = {"ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN"};
