#pragma once

static void check_immediate_hold(ssd1681_handle_t d) {
    /* Immediate HOLD has no planner/log/sleep between the two scans, consumes
     * one dose only, and suppresses the redundant trailing HOLD. */
    assert(!fast_display_set_gray_strength(0));
    assert(!fast_display_set_gray_immediate(1));
    assert(fast_display_set_gray_immediate(2) == ESP_ERR_INVALID_ARG);
    host_panel.updates = 0;
    memset(binary, 255, sizeof(binary));
    memset(game, 255, sizeof(game));
    gray_config_t tuning = TEST_TUNING;
    assert(!fast_display_set_gray_config(&tuning));
    assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE));
    unsigned pair_first = host_panel.scans;
    assert(!fast_display_update(d, binary));
    assert(fast_display_gray_last_scans() == 2);
    assert(!host_panel.scan_hold[pair_first] && host_panel.scan_hold[pair_first + 1]);
    assert(host_panel.scan_start[pair_first + 1] == host_panel.scan_end[pair_first]);
    assert(gray_plan->pixel[first].remaining == 11 && gray_plan->pixel[first].level == 16 * 11);
    while (fast_display_pending(d))
        assert(!fast_display_update(d, binary));
    assert(!hold_end_pending && gray_plan->pixel[first].level == 0);
    unsigned before = host_panel.scans;
    assert(!fast_display_update(d, binary));
    assert(host_panel.scans == before && fast_display_gray_last_scans() == 0);
}

static void check_pair_cadence(ssd1681_handle_t d) {
    gray_config_t tuning = TEST_TUNING;
    /* One pair per image slot, even if the saved policy permits extras. */
    for (unsigned policy = 0; policy < 2; ++policy) {
        host_panel.updates = 0;
        tuning.scan_policy = policy;
        assert(!fast_display_set_gray_config(&tuning));
        assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE));
        assert(!fast_display_update(d, binary));
        int64_t deadline = host_clock_us + 33334, previous_image = 0;
        unsigned initial = host_panel.scans;
        for (unsigned im = 0; im < 30; ++im) {
            fast_display_wait_slot(d, deadline);
            int64_t now = host_clock_us;
            if (previous_image)
                assert(now - previous_image >= 32334 && now - previous_image <= 34334);
            previous_image = now;
            deadline = fast_display_next_image(deadline, now);
            memset(game, im % 2 ? 255 : 0, sizeof(game));
            assert(!fast_display_update(d, binary));
            assert(fast_display_gray_last_scans() == 2);
        }
        assert(host_panel.scans - initial == 60);
    }
}

static void check_hold_failure(ssd1681_handle_t d) {
    /* HOLD failure still commits the physically delivered drive once, then
     * invalidates the context; the failed HOLD must not consume another dose. */
    host_panel.updates = 0;
    memset(game, 255, sizeof(game));
    assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE));
    host_panel.fail_scan_at = host_panel.scans + 2;
    assert(fast_display_update(d, binary) == 99 && fast_display_gray_last_scans() == 2);
    assert(gray_plan->pixel[first].remaining == 11 && gray_plan->pixel[first].level == 176);
    assert(!owner && !fast_display_pending(d));
    host_panel.fail_scan_at = 0;
    /* Pair fits the frontend's last allowed slot, preserving one final full. */
    host_panel.updates = 0;
    assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE));
    host_panel.updates = SSD1681_MAX_UPDATES - 3;
    assert(!fast_display_update(d, binary));
    assert(host_panel.updates == SSD1681_MAX_UPDATES - 1);
    assert(!fast_display_finish(d, binary) && host_panel.updates == SSD1681_MAX_UPDATES);
    /* Toggling back is pure config, preserving pixel state and dose settings. */
    host_panel.updates = 0;
    assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE));
    unsigned old_scans = host_panel.scans;
    assert(!fast_display_set_gray_immediate(0));
    assert(host_panel.scans == old_scans);
    assert(!fast_display_update(d, binary) && fast_display_gray_last_scans() == 1);
    assert(!fast_display_set_gray_immediate(1));
}

static void check_mixed_doses(ssd1681_handle_t d) {
    /* Mixed second scans consume exactly two doses only for HOLD-Off pairs. */
    host_panel.updates = 0;
    memset(binary, 255, sizeof(binary));
    memset(game, 255, sizeof(game));
    assert(!fast_display_set_gray_holds(GRAY_HOLD_ALL ^ (1u << 12))); // W -> K off
    assert(fast_display_set_gray_holds(0) == ESP_ERR_INVALID_ARG);
    assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE));
    unsigned begin_pair = host_panel.scans;
    assert(!fast_display_update(d, binary));
    assert(gray_plan->pixel[first].remaining == 10 && gray_plan->pixel[first].level == 160);
    assert(!host_panel.scan_hold[begin_pair] && !host_panel.scan_hold[begin_pair + 1]);
    assert(host_panel.scan_start[begin_pair + 1] == host_panel.scan_end[begin_pair]);
    while (fast_display_pending(d))
        assert(!fast_display_update(d, binary));
    assert(gray_plan->pixel[first].level == 0 && host_panel.scan_hold[host_panel.scans - 1]);
    assert(host_panel.scans - begin_pair == 13); // 12 drive pulses plus final HOLD next slot.
}

static void check_second_failure(ssd1681_handle_t d) {
    /* Failure of a driving second scan ends the session; completion of the pair may already have
     * run. */
    host_panel.updates = 0;
    assert(!fast_display_full(d, binary, DISPLAY_GRAYSCALE));
    host_panel.fail_scan_at = host_panel.scans + 2;
    assert(fast_display_update(d, binary) == 99);
    assert(!fast_display_pending(d) && fast_display_update(d, binary) == ESP_ERR_INVALID_STATE);
    host_panel.fail_scan_at = 0;
    assert(!fast_display_set_gray_holds(GRAY_HOLD_ALL));
}

static void check_dithered_reset(ssd1681_handle_t d) {
    /* Switching back to dithered restores FR2 and binary counters. */
    assert(!fast_display_full(d, binary, DISPLAY_DITHERED) && host_panel.frame_rate == 2 &&
           host_panel.strength == 0 && gray_plan == NULL && drive_counters);
    host_heap_fail_all = true;
    assert(fast_display_full(d, binary, DISPLAY_GRAYSCALE) == ESP_ERR_NO_MEM);
    assert(!fast_display_pending(d));
    heap_caps_free(drive_counters);
}
