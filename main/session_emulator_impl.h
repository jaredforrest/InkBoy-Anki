#pragma once

#ifdef INKBOY_PHYSICAL_TEST
static uint8_t benchmark_buttons(unsigned step) {
    if (step < 10)
        return GB_BTN_START;
    if (step < 20)
        return GB_BTN_A;
    if (step < 80)
        return GB_BTN_RIGHT;
    if (step < 140)
        return GB_BTN_DOWN;
    if (step < 200)
        return GB_BTN_LEFT;
    return GB_BTN_UP;
}
#endif
static void apply_buttons(void) {
#ifdef INKBOY_PHYSICAL_TEST
    if (atomic_load(&physical_test_until)) {
        unsigned frame = atomic_fetch_add(&physical_test_frame, 1);
        unsigned step = frame % 240;
        gb_emulator_buttons(benchmark_buttons(step));
    } else
#endif
        gb_emulator_buttons(input_buttons());
}
static void report_io(gb_emulator_diagnostics_t diagnostic, bool *reported) {
    if (!*reported && (diagnostic.ignored_io_reads || diagnostic.ignored_io_writes)) {
        ESP_LOGI(TAG, "PLAYER_UNUSED_IO,address,0x%04x,pc,0x%04x,reads,%" PRIu32 ",writes,%" PRIu32,
                 diagnostic.first_ignored_io_address, diagnostic.first_ignored_io_pc,
                 diagnostic.ignored_io_reads, diagnostic.ignored_io_writes);
        *reported = true;
    }
}
typedef enum { FRAME_PAUSED, FRAME_FAILED, FRAME_DONE } frame_status_t;

static frame_status_t run_frame(bool render, int16_t *audio_frame, bool *io_reported) {
    xSemaphoreTake(core_lock, portMAX_DELAY);
    if (atomic_load(&paused)) {
        xSemaphoreGive(core_lock);
        return FRAME_PAUSED;
    }
    apply_buttons();
    bool ok = gb_emulator_frame(!render);
    size_t audio_count =
        ok ? gb_emulator_audio_samples(audio_frame, GB_AUDIO_FRAME_SAMPLES_MAX) : 0;
    gb_emulator_diagnostics_t diagnostic = gb_emulator_diagnostics();
    ++emulated_frames;
    /* A skipped frame leaves the previous rendered image in the core buffer. */
    if (ok && render && atomic_load(&publish_completed))
        latest_frame_publish(&completed_frame, gb_emulator_pixels());
    xSemaphoreGive(core_lock);
    if (!ok) {
        ESP_LOGE(TAG, "PLAYER_CORE_ERROR,code,%d,argument,0x%04x,pc,0x%04x", diagnostic.error,
                 diagnostic.error_argument, diagnostic.error_pc);
        screen_fail();
        return FRAME_FAILED;
    }
    if (audio_count)
        game_audio_submit(audio_frame, audio_count);
    report_io(diagnostic, io_reported);
    return FRAME_DONE;
}
static void emulate(void *unused) {
    (void)unused;
    int64_t epoch = esp_timer_get_time(), cpu = 0, last_log = epoch, frame_us = 0;
    uint32_t session_frames = 0, log_frames = 0;
    bool io_reported = false, skipped = false;
    int16_t audio_frame[GB_AUDIO_FRAME_SAMPLES_MAX];
    for (;;) {
        if (screen_failed())
            break;
        if (atomic_load(&paused)) {
            /* Notifications are latched: a resume between the predicate check
             * and this wait cannot be lost. Always recheck state after waking. */
            (void)ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
            /* Reset after the wait, not before it, or a long pause makes the
             * resumed session appear overdue and causes an unpaced catch-up. */
            epoch = esp_timer_get_time();
            session_frames = 0;
            last_log = epoch;
            log_frames = 0;
            cpu = 0;
            io_reported = false;
            skipped = false;
            frame_us = 0;
            continue;
        }
        int64_t start = esp_timer_get_time();
        bool render = skipped || render_needed(epoch, session_frames, start, frame_us);
        frame_status_t status = run_frame(render, audio_frame, &io_reported);
        if (status == FRAME_PAUSED)
            continue;
        if (status == FRAME_FAILED)
            break;
        const int64_t spent = esp_timer_get_time() - start;
        cpu += spent;
        if (render)
            frame_us = spent;
        skipped = !render;
        ++session_frames;
        ++log_frames;
        int64_t remaining =
            epoch + (int64_t)gb_frame_time_us(session_frames) - esp_timer_get_time();
        if (remaining > 0)
            vTaskDelay(pdMS_TO_TICKS((remaining + 999) / 1000));
        else
            vTaskDelay(1); /* A slow ROM must still let the idle/watchdog task run. */
        int64_t now = esp_timer_get_time();
        if (now - last_log >= 5000000) {
            ESP_LOGI(TAG,
                     "PLAYER_CLOCK,frames,%" PRIu32 ",elapsed_us,%" PRId64 ",cpu_us,%" PRId64
                     ",total_frames,%" PRIu32 ",reports,%" PRIu32,
                     log_frames, now - last_log, cpu, emulated_frames, input_report_count());
            last_log = now;
            log_frames = 0;
            cpu = 0;
        }
    }
    ESP_LOGE(TAG, "Emulator stopped, core error %d", gb_emulator_error());
    emulator_exit();
}
