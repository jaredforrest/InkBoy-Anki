#pragma once

static void freeze_profile(gray_profile_t *profile) {
    unsigned arg = 1;
    for (unsigned from = 0; from < 4; ++from)
        for (unsigned to = 0; to < 4; ++to)
            if (from != to)
                profile->tuning.dose[from][to] = freeze_args[arg++];
    profile->holds_lo = freeze_args[0] & 255;
    profile->holds_hi = freeze_args[0] >> 8;
    profile->adaptive.return_delta[GRAY_ROUTE_DKD] = freeze_args[13];
    profile->adaptive.return_delta[GRAY_ROUTE_LWL] = freeze_args[14];
    profile->adaptive.return_delta[GRAY_ROUTE_DWD] = freeze_args[15];
    profile->adaptive.return_delta[GRAY_ROUTE_LKL] = freeze_args[16];
    profile->adaptive.return_delta[GRAY_ROUTE_LDL] = freeze_args[17];
}
static esp_err_t configure_gray(char motion) {
    gray_profile_t inherited = display_preset_default(DISPLAY_GRAYSCALE)->gray;
    if (motion == 'u') {
        static const uint8_t doses[4][4] = {{0, 2, 4, 7}, {4, 0, 2, 6}, {4, 3, 0, 5}, {7, 6, 3, 0}};
        memcpy(inherited.tuning.dose, doses, sizeof doses);
        inherited.adaptive.return_delta[GRAY_ROUTE_LWL] = 0;
        inherited.adaptive.return_delta[GRAY_ROUTE_DWD] = 0;
    }
    if (motion == 'f')
        freeze_profile(&inherited);
    const gray_profile_t *profile = &inherited;
    esp_err_t error = fast_display_set_gray_config(&profile->tuning);
    if (!error)
        error = fast_display_set_gray_holds(gray_profile_holds(profile));
    if (!error)
        error = fast_display_set_gray_adaptive(&profile->adaptive);
    if (!error)
        error = fast_display_set_gray_strength(profile->strength);
    if (!error)
        error = fast_display_set_gray_immediate(profile->immediate);
    return error;
}
static int64_t run_duration(bool freeze, bool capture, char motion) {
    if (freeze)
        return 1000000 + FREEZE_X * 1000000LL / FREEZE_SPEED;
    if (capture)
        return 6800000;
    return motion ? 20000000 : run_us;
}
static esp_err_t finish_probe(ssd1681_handle_t d, uint8_t *panel, bool freeze, bool capture,
                              int64_t next, esp_err_t error) {
    if (capture) {
        int64_t deadline = esp_timer_get_time() + 10000000;
        while (!error && fast_display_pending(d)) {
            if (esp_timer_get_time() >= deadline) {
                error = ESP_ERR_TIMEOUT;
                break;
            }
            fast_display_wait_slot(d, next);
            next = fast_display_next_image(next, esp_timer_get_time());
            error = fast_display_update(d, panel);
        }
    } else if (!error && !freeze)
        error = fast_display_finish(d, panel);
    return error;
}
static void play(display_mode_t mode, char motion) {
    uint8_t *panel = screen_panel();
    memset(screen_video(), 0, sizeof(gb_video_t));
    if (motion)
        screen_draw_gray_motion_labels(panel, 0, false);
    else
        screen_draw_hud(panel, BORDER_WHITE);
    /* Never redrawn during a run, so it shows how resting blacks hold up. */
    for (unsigned y = 0; y < 200; ++y)
        memset(panel + y * 25, 0, 2);
    convert(mode, panel, 0, motion);
    ssd1681_handle_t d = NULL;
    esp_err_t error = ESP_OK;
    if (mode == DISPLAY_GRAYSCALE)
        error = configure_gray(motion);
    if (!error)
        error = ssd1681_create(NULL, &d);
    if (!error)
        error = ssd1681_enable_continuous_play(d);
    if (!error)
        error = ssd1681_power_on(d);
    if (!error)
        error = fast_display_full(d, panel, mode);
    const int64_t start = esp_timer_get_time();
    int64_t next = start;
    unsigned images = 0, motion_state = 0, slots = 0;
    const bool freeze = motion == 'f';
    bool capture = motion == 'u' || motion == 'v';
    const int64_t duration = run_duration(freeze, capture, motion);
    while (!error && esp_timer_get_time() - start < duration) {
        fast_display_wait_slot(d, next);
        next = fast_display_next_image(next, esp_timer_get_time());
        int64_t elapsed_us = esp_timer_get_time() - start;
        if (motion && !freeze) {
            unsigned state = gray_motion_state(elapsed_us);
            if (state != motion_state) {
                screen_draw_gray_motion_labels(panel, state, false);
                motion_state = state;
            }
        }
        if (convert(mode, panel, (unsigned)(elapsed_us / (motion ? 1000 : 400000)), motion))
            ++images;
        ++slots;
        error = fast_display_update(d, panel);
    }
    const int64_t elapsed = esp_timer_get_time() - start;
    error = finish_probe(d, panel, freeze, capture, next, error);
    const esp_err_t off = ssd1681_destroy(d);
    char line[120];
    snprintf(line, sizeof line,
             "\r\nRUN DONE mode=%d images=%u fps=%.1f slots=%.1f/s error=%d off=%d\r\n", mode,
             images, images * 1e6 / elapsed, slots * 1e6 / elapsed, error, off);
    say(line);
}
