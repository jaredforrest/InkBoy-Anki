#pragma once

static void check_gray_overlay(ssd1681_handle_t d) {
    /* Real backend: full refresh seeds B/W then schedules the gray viewport. */
    memset(game, 85, sizeof(game));
    fast_display_set_gray_game(game);
    assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE) && host_panel.frame_rate == 7 &&
           host_panel.fast_transport);
    assert(fast_display_pending(d) == 23040);
    assert(!fast_display_update(d, binary));
    assert(gray_plan->pixel[first].level == 160);
    assert(!fast_display_update(d, binary));
    assert(gray_plan->pixel[first].level == 128);
    assert(fast_display_pending(d) == 1);
    assert(!fast_display_update(d, binary));
    assert(!fast_display_pending(d));
    unsigned before = host_panel.scans;
    assert(!fast_display_update(d, binary) && host_panel.scans == before);
    /* Returning to a menu removes game overlay and finishes the white viewport. */
    fast_display_set_gray_game(NULL);
    assert(!fast_display_update(d, binary));
    while (fast_display_pending(d))
        assert(!fast_display_update(d, binary));
    assert(gray_plan->pixel[first].level == 192);
    /* Full cleaning during a gray image re-seeds actual B/W, then resumes grays. */
    fast_display_set_gray_game(game);
    assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE));
    assert(gray_plan->pixel[first].level == 192 && fast_display_pending(d) == 23040);
    assert(!fast_display_update(d, binary));
}

static void check_live_tuning(void) {
    unsigned old_level = gray_plan->pixel[first].level,
             old_remaining = gray_plan->pixel[first].remaining;
    unsigned scans_before_setting = host_panel.scans, updates_before_setting = host_panel.updates;
    gray_config_t tuning = TEST_TUNING;
    tuning.dose[0][1] = 2;
    assert(!fast_display_set_gray_config(&tuning));
    assert(host_panel.scans == scans_before_setting &&
           host_panel.updates == updates_before_setting);
    assert(gray_plan->pixel[first].remaining == old_remaining &&
           gray_plan->pixel[first].level == old_level);
    tuning.dose[0][1] = 13;
    assert(fast_display_set_gray_config(&tuning) == ESP_ERR_INVALID_ARG);
    assert(gray_plan->config.dose[0][1] == 2);
    tuning = (gray_config_t)TEST_TUNING;
    assert(!fast_display_set_gray_config(&tuning));
}

static void check_failed_scan(ssd1681_handle_t d) {
    /* Completion overlaps the scans, so a failed scan may already have advanced the plan;
     * the session ends and the next full refresh reseeds it. */
    host_panel.scan_fails = true;
    assert(fast_display_update(d, binary) == 99);
    assert(!fast_display_pending(d) && fast_display_update(d, binary) == ESP_ERR_INVALID_STATE);
    host_panel.scan_fails = false;
    assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE));
    assert(gray_plan->pixel[first].level == 192 && fast_display_pending(d) == 23040);
}

static void check_scan_cadence(ssd1681_handle_t d) {
    /* Actual waiter admits two 13ms scans per 33.334ms slot. A measured 22ms
     * workload falls back to one without intentionally blocking the next image. */
    for (unsigned slow = 0; slow < 3; ++slow) {
        gray_config_t tuning = TEST_TUNING;
        tuning.scan_policy = slow == 2;
        assert(!fast_display_set_gray_config(&tuning));
        host_panel.updates = 0;
        host_panel.scan_us = slow == 1 ? 22000 : 13000;
        memset(game, 255, sizeof(game));
        assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE));
        assert(!fast_display_update(d, binary));
        inkboy_test_display_set_prepared(host_panel.scan_us + 1000);
        int64_t epoch = host_clock_us + 33334, deadline = epoch, previous_sample = 0;
        unsigned images = 0, initial = host_panel.scans;
        host_clock_us = epoch;
        while (images < 30) {
            fast_display_wait_slot(d, deadline);
            int64_t now = host_clock_us;
            if (now >= deadline) {
                if (previous_sample &&
                    !(now - previous_sample >= 32334 && now - previous_sample <= 34334)) {
                    fprintf(
                        stderr,
                        "slow=%u image=%u gap=%lld now=%lld deadline=%lld last=%lld cost=%lld\n",
                        slow, images, (long long)(now - previous_sample), (long long)now,
                        (long long)deadline, (long long)last_start, (long long)scan_cost_us);
                    abort();
                }
                previous_sample = now;
                ++images;
                memset(game, images % 2 ? 255 : 0, sizeof(game));
                deadline = fast_display_next_image(deadline, now);
            }
            assert(!fast_display_update(d, binary));
        }
        assert(host_panel.scans - initial >= (slow ? 30 : 58));
        if (slow)
            assert(host_panel.scans - initial == 30);
    }
}

static void check_voltage(ssd1681_handle_t d) {
    /* Voltage applies lazily with analog off, no full/reset and no lost budget. */
    unsigned before_voltage = host_panel.updates, before_changes = host_panel.strength_changes;
    assert(fast_display_set_gray_strength(4) == ESP_ERR_INVALID_ARG);
    assert(!fast_display_set_gray_strength(2));
    assert(host_panel.strength_changes == before_changes && host_panel.updates == before_voltage);
    memset(game, 0, sizeof(game));
    assert(!fast_display_update(d, binary));
    assert(host_panel.strength == 2 && host_panel.strength_changes == before_changes + 1 &&
           host_panel.analog_offs == 1);
    assert(host_panel.updates == before_voltage + 1 && gray_applied_strength == 2);
    assert(!fast_display_set_gray_strength(0));
    memset(game, 255, sizeof(game));
    assert(!fast_display_update(d, binary));
    assert(host_panel.strength == 0 && host_panel.analog_offs == 2);
    assert(!fast_display_set_gray_strength(3));
}
