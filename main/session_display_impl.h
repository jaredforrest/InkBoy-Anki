#pragma once

/* Keep the panel context so returning Home does not clean twice. */
/* A game without recovery is still playable, so running out of memory is not an error. */
static void start_recovery(const display_config_t *config) {
    const gray_recovery_tuning_t *tuning = display_config_recovery(config);
    if (!tuning)
        return;
    recovery = gray_recovery_create(screen_packed_image(), tuning, config->scene_refresh);
    if (!recovery) {
        ESP_LOGW(TAG, "PLAYER_RECOVERY_UNAVAILABLE");
        return;
    }
    display_preset_t preset;
    if (!display_preset_copy_active(DISPLAY_GRAYSCALE, &preset))
        return;
    const gray_profile_t profile = gray_recovery_profile(preset.gray);
    (void)fast_display_set_gray_immediate(profile.immediate);
    (void)fast_display_set_gray_holds(gray_profile_holds(&profile));
    ESP_LOGI(TAG,
             "PLAYER_RECOVERY,graphics,%u,scene_refresh,%u,black,%u,light_halves,%u,dark_halves,%u",
             config->graphics, config->scene_refresh, tuning->black_pulses, tuning->light_halves,
             tuning->dark_halves);
}

static void stop_recovery(void) {
    if (!recovery)
        return;
    gray_recovery_destroy(recovery);
    recovery = NULL;
    gray_settings_ui_load();
}

typedef struct {
    uint8_t *panel, *packed;
    gb_video_t *video;
    display_config_t config;
    ssd1681_handle_t d;
    int64_t last_change, last_save, next_image;
    unsigned activations, custom;
    bool analog_on;
    player_fps_t fps;
} play_state_t;
static unsigned exit_reason(void) {
#ifdef INKBOY_PHYSICAL_TEST
    int64_t deadline = atomic_load(&physical_test_until);
    if (deadline)
        return esp_timer_get_time() >= deadline ? 1 : 0;
#endif
    if (input_hardware_event())
        return 1;
    return input_connected() ? 0 : 3;
}
static unsigned sample_image(play_state_t *state, int64_t now) {
    unsigned rows = 0;
    if (now >= state->next_image) {
        snapshot();
        if (recovery)
            (void)gray_recovery_frame(recovery, state->packed);
        rows = convert_image(state->video, state->packed, state->panel);
        ESP_LOGI(TAG, "PLAYER_%s_SAMPLE,due_us,%" PRId64 ",start_us,%" PRId64 ",ready_us,%" PRId64,
                 fast_display_drive_name(state->config.mode), state->next_image, now,
                 esp_timer_get_time());
        state->next_image = fast_display_next_image(state->next_image, now);
        atomic_store(&display_deadline, state->next_image);
        ESP_LOGI(TAG, "PLAYER_%s_IMAGE,mode,%u,rows,%u,time_us,%" PRId64,
                 fast_display_drive_name(state->config.mode), state->config.mode, rows, now);
    }
    return rows;
}
static void queue_periodic_save(play_state_t *state, int64_t now) {
    if (save_size && now - state->last_save >= 60000000) {
        /* Queue/coalesce the periodic write; never stall the display loop. */
        if (!save_worker_request(false))
            ESP_LOGW(TAG, "SAVE_QUEUE_FAILED");
        state->last_save = now;
    }
}

static esp_err_t update_display(play_state_t *state) {
    esp_err_t error = ESP_OK;
    /* Pace electrical work before sampling, so a waiting drive never holds
     * an unnecessarily old snapshot. */
    fast_display_wait_slot(state->d, state->next_image);
    int64_t now = esp_timer_get_time();
    queue_periodic_save(state, now);
    now = esp_timer_get_time();
    unsigned rows = sample_image(state, now);
    unsigned settling_left;
    bool fps_changed = state->config.show_fps && player_fps_poll(&state->fps, esp_timer_get_time());
    if (fps_changed)
        screen_draw_fps(state->panel, state->fps.tenths, state->config.border);
    if (rows || fps_changed)
        state->last_change = now;
    /* Pending pixels drive the scheduler. Always submit the latest image:
     * a reversal replaces only its own budget. */
    settling_left = fast_display_pending(state->d);
    if (rows || fps_changed || settling_left) {
        error = fast_display_update(state->d, state->panel);
        unsigned attempts = screen_partial_activations();
        state->activations += attempts;
        state->custom += attempts;
        if (error)
            return error;
        if (rows && state->config.show_fps)
            player_fps_presented(&state->fps);
        state->analog_on = state->config.mode != DISPLAY_STANDARD;
        settling_left = fast_display_pending(state->d);
        if (!settling_left)
            ESP_LOGI(TAG, "PLAYER_%s_SETTLED,custom_total,%u",
                     fast_display_drive_name(state->config.mode), state->custom);
    }
    /* Idle shutdown does not refresh or change the image. Keep both RAM
     * planes and the loaded LUT so motion can resume with analog startup. */
    if (!rows && !settling_left && state->analog_on && now - state->last_change >= 750000) {
        ssd1681_timing_t timing;
        error = ssd1681_analog_power(state->d, false, &timing);
        state->analog_on = false;
    }
    return error;
}
static void end_session(play_state_t *state, esp_err_t error, unsigned reason) {
    input_set_gameplay(false);
    pause_core();
    stop_recovery();
    if (error == ESP_OK && !screen_failed()) {
        if (screen_take_display(state->d, state->activations, state->analog_on))
            state->d = NULL;
        else
            error = fast_display_finish(state->d, state->panel);
    }
    /* After the handover, so the menus see a mode that differs from theirs and clean the screen
     * once. */
    display_config_set_playing(false);
    esp_err_t off = ssd1681_destroy(state->d);
    if (error == ESP_OK)
        error = off;
    if (error != ESP_OK)
        screen_fail();
    ESP_LOGI(TAG, "PLAYER_SESSION_END,reason,%u,custom,%u,activations,%u,error,%d", reason,
             state->custom, state->activations, error);
}
unsigned game_session_play(void) {
    display_config_set_playing(true);
    uint8_t *const panel = screen_panel(), *const packed = screen_packed_image();
    gb_video_t *const video = screen_video();
    const display_config_t config = display_config_get();
    /* IDF main=1, Bluetooth host=19/20, timer=22, controller=23. Brief CPU work
     * outranks background host work; BUSY waits yield. Restore on every exit. */
    const UBaseType_t caller_priority = uxTaskPriorityGet(NULL);
    vTaskPrioritySet(NULL, 20);
    start_completed_frames();
    play_state_t display = {.panel = panel, .packed = packed, .video = video, .config = config};
    play_state_t *state = &display;
    esp_err_t error = ssd1681_create(NULL, &state->d);
    if (!error)
        error = ssd1681_enable_continuous_play(state->d);
    unsigned reason = 1;
    state->last_save = state->last_change = esp_timer_get_time();
    screen_draw_hud(panel, config.border);
    if (config.show_fps)
        screen_draw_fps(panel, 0, config.border);
    memset(video, 0, sizeof(*video));
    game_view_reset();
    snapshot();
    convert_image(video, packed, panel);
    start_recovery(&config);
    if (error == ESP_OK)
        error = ssd1681_power_on(state->d);
    if (error == ESP_OK) {
        error = screen_full_refresh(state->d);
        ++state->activations;
    }
    player_fps_reset(&state->fps, esp_timer_get_time());
    state_dirty = true;
    game_audio_set_playing(error == ESP_OK);
    input_set_gameplay(true);
    set_paused(false);
    while (error == ESP_OK && !screen_failed()) {
        unsigned requested = exit_reason();
        if (requested) {
            reason = requested;
            break;
        }
        error = update_display(state);
    }
    end_session(state, error, reason);
    vTaskPrioritySet(NULL, caller_priority);
    return reason;
}
