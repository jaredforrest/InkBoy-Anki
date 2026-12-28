#pragma once

static esp_err_t calibration_settle(ssd1681_handle_t d, uint8_t *panel, const char *stage,
                                    int64_t deadline) {
    gb_video_prepare_gray(screen_video(), calibration_pixels, panel);
    unsigned updates = 0, scans = 0;
    int64_t next = 0;
    do {
        if (esp_timer_get_time() >= deadline || updates >= 120)
            return ESP_ERR_TIMEOUT;
        fast_display_wait_slot(d, next);
        next = fast_display_next_image(next, esp_timer_get_time());
        esp_err_t err = fast_display_update(d, panel);
        if (err)
            return err;
        scans += fast_display_gray_last_scans();
        ++updates;
    } while (fast_display_pending(d));
    char line[128];
    snprintf(line, sizeof line, "\r\nCAL_STAGE %s updates=%u scans=%u\r\n", stage, updates, scans);
    say(line);
    return ESP_OK;
}

static unsigned calibration_dose(unsigned base, int offset) {
    int n = (int)base + offset;
    return n < 1 ? 1 : n > GRAY_DOSE_MAX ? GRAY_DOSE_MAX : (unsigned)n;
}

static esp_err_t run_matched(ssd1681_handle_t d, uint8_t *panel, int64_t deadline) {
    esp_err_t error;
    calibration_matched_paint(0);
    error = calibration_settle(d, panel, "matched_sources_and_controls", deadline);
    if (!error) {
        calibration_matched_paint(1);
        error = calibration_settle(d, panel, "matched_intermediates", deadline);
    }
    if (!error) {
        calibration_matched_paint(2);
        error = calibration_settle(d, panel, "matched_targets", deadline);
    }
    return error;
}
static esp_err_t run_columns(ssd1681_handle_t d, uint8_t *panel, int64_t deadline,
                             const gray_config_t *base, const calibration_args_t *args) {
    esp_err_t error;
    char line[160];
    calibration_paint(0, 0);
    error = calibration_settle(d, panel, "sources", deadline);
    /* Each column uses the same dose offset for all six routes. Duplicate
     * zero columns check repeatability; span zero tests the baseline together. */
    const int offsets[6] = {
        -(int)args->span, -(int)((args->span + 1) / 2), 0, 0, (int)((args->span + 1) / 2),
        (int)args->span};
    for (unsigned pass = 0; pass < 2 && !error; ++pass) {
        if (pass) {
            calibration_paint(2, 6);
            error = calibration_settle(d, panel, "reversal_sources", deadline);
        }
        for (unsigned col = 0; col < (args->span ? 6u : 1u) && !error; ++col) {
            gray_config_t c = *base;
            int o = offsets[col];
            c.dose[K][D] = calibration_dose(args->bd, o);
            c.dose[K][L] = calibration_dose(args->bl, o);
            c.dose[W][D] = calibration_dose(args->wd, o);
            c.dose[W][L] = calibration_dose(args->wl, o);
            c.dose[D][L] = calibration_dose(args->dl, o);
            c.dose[L][D] = calibration_dose(args->ld, o);
            error = fast_display_set_gray_config(&c);
            if (error)
                break;
            calibration_paint(pass ? 3 : 1, args->span ? col + 1 : 6);
            snprintf(line, sizeof line, "%s_%u offset=%d BD=%u BL=%u WD=%u WL=%u DL=%u LD=%u",
                     pass ? "return" : "direct", col + 1, o, c.dose[K][D], c.dose[K][L],
                     c.dose[W][D], c.dose[W][L], c.dose[D][L], c.dose[L][D]);
            error = calibration_settle(d, panel, line, deadline);
        }
    }
    return error;
}
