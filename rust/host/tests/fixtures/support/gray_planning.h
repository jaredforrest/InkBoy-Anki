#pragma once

static void check_settled_doses(void) {
    memset(binary, 255, sizeof(binary));
    plan.config = (gray_config_t)TEST_TUNING;
    const unsigned expected[4][4] = {{0, 4, 8, 12}, {8, 0, 4, 12}, {8, 2, 0, 12}, {12, 3, 2, 0}};
    for (unsigned src = 0; src < 4; ++src)
        for (unsigned dst = 0; dst < 4; ++dst) {
            gray_plan_seed(&plan, binary);
            /* Establish source by actual delivered transitions, not target assignment. */
            one_target(src);
            while (plan.pending)
                deliver();
            assert(plan.pixel[first].level == src * 64);
            one_target(dst);
            assert(plan.pixel[first].remaining == expected[src][dst]);
            for (unsigned n = 0; n < expected[src][dst]; ++n) {
                one_target(dst);
                assert(plan.pixel[first].remaining == expected[src][dst] - n);
                unsigned active = gray_plan_masks(&plan, bm, wm);
                assert(active == 23040);
                assert(!bm[0] && !wm[0] && !bm[4999] && !wm[4999]);
                gray_plan_complete(&plan, bm, wm);
            }
            assert(!plan.pending && plan.pixel[first].level == dst * 64);
            assert(!gray_plan_masks(&plan, bm, wm));
        }
}

static void check_follow_masks(void) {
    /* Per-pair follow-up: every settled source/target combination. The source
     * stays frozen while a dose progresses; remaining=1 always releases. */
    uint8_t fb[5000], fw[5000];
    for (unsigned src = 0; src < 4; ++src)
        for (unsigned dst = 0; dst < 4; ++dst) {
            gray_plan_seed(&plan, binary);
            one_target(src);
            while (plan.pending)
                deliver();
            one_target(dst);
            unsigned remain = plan.pixel[first].remaining;
            if (src != dst)
                assert(plan.pixel[first].source == src);
            unsigned all =
                gray_plan_prepare_pair(&plan, binary, game, bm, wm, fb, fw, GRAY_HOLD_ALL);
            for (unsigned k = 0; k < 5000; ++k)
                assert(!fb[k] && !fw[k]);
            assert(all == (src == dst ? 0 : 23040));
            unsigned mask = src == dst ? GRAY_HOLD_ALL : GRAY_HOLD_ALL ^ (1u << (src * 4 + dst));
            gray_plan_prepare_pair(&plan, binary, game, bm, wm, fb, fw, mask);
            for (unsigned k = 0; k < 5000; ++k) {
                assert(fb[k] == (remain > 1 ? bm[k] : 0));
                assert(fw[k] == (remain > 1 ? wm[k] : 0));
            }
            if (remain) {
                gray_plan_complete(&plan, bm, wm);
                assert(plan.pixel[first].source == src &&
                       plan.pixel[first].remaining == remain - 1);
                gray_plan_complete(&plan, fb, fw);
                assert(plan.pixel[first].remaining == (remain > 1 ? remain - 2 : 0));
            }
        }
}

static void check_mixed_commit(void) {
    uint8_t fb[5000], fw[5000];
    /* Different policies in the same scan, including two-step rounding.
     * Compare the fused commit against two independently committed scans. */
    gray_plan_seed(&plan, binary);
    memset(game, 0xe4, sizeof(game));
    gray_plan_target(&plan, binary, game);
    while (plan.pending)
        deliver();
    memset(game, 0x1b, sizeof(game));
    gray_plan_prepare_pair(&plan, binary, game, bm, wm, fb, fw, 0xe667u); // only gray targets hold
    gray_plan_t *copy = malloc(sizeof(plan));
    assert(copy);
    *copy = plan;
    for (unsigned y = 28; y < 172; ++y)
        for (unsigned x = 20; x < 180; ++x) {
            unsigned i = y * 200 + x, bit = 128u >> (i % 8);
            gray_pixel_t *v = &plan.pixel[i];
            bool continued = v->remaining > 1 && (v->target == 0 || v->target == 3);
            assert(!!((fb[i / 8] | fw[i / 8]) & bit) == continued);
        }
    gray_plan_complete(copy, bm, wm);
    gray_plan_complete(copy, fb, fw);
    gray_plan_complete_pair(&plan, bm, wm, fb, fw);
    assert(!memcmp(&plan, copy, sizeof(plan)));
    free(copy);
}

static void check_interrupted_source(void) {
    /* Interrupted white->black at level 112 uses estimated L (2), not the
     * abandoned K target, for the next pair. Same estimated source/target holds. */
    gray_plan_seed(&plan, binary);
    one_target(0);
    while (plan.pixel[first].level > 112)
        deliver();
    unsigned estimate = (plan.pixel[first].level + 32) / 64;
    one_target(3);
    assert(plan.pixel[first].source == estimate);
}

static void check_pixel_margins(void) {
    /* Packed pixel order and all viewport/margin boundaries with four different
     * adjacent target shades. Unchanged black and white HUD pixels select HOLD. */
    for (unsigned i = 0; i < 5000; ++i)
        binary[i] = (i % 2) ? 0x55 : 0xaa;
    gray_plan_seed(&plan, binary);
    memset(game, 0xe4, sizeof(game));
    gray_plan_target(&plan, binary, game);
    gray_plan_masks(&plan, bm, wm);
    for (unsigned y = 0; y < 200; ++y)
        for (unsigned x = 0; x < 200; ++x) {
            unsigned i = y * 200 + x, bit = 128u >> (i % 8);
            if (y < 28 || y >= 172 || x < 20 || x >= 180)
                assert(!(bm[i / 8] & bit) && !(wm[i / 8] & bit));
            else
                assert(plan.pixel[i].target == 3 - ((x - 20) % 4));
        }
    while (plan.pending)
        deliver();
    for (unsigned y = 28; y < 172; ++y)
        for (unsigned x = 20; x < 180; ++x)
            assert(plan.pixel[y * 200 + x].level == (3 - ((x - 20) % 4)) * 64);
    memset(binary, 255, sizeof(binary));
}

static void check_reversal(void) {
    /* Mid-flight reversal uses delivered level, preserves other pixels, and
     * changes neither optical estimate nor count on an omitted/failed delivery. */
    gray_plan_seed(&plan, binary);
    one_target(0);
    deliver();
    deliver();
    assert(plan.pixel[first].level == 160 && plan.pixel[first].remaining == 10);
    one_target(3);
    assert(plan.pixel[first].remaining == 6 && plan.pixel[first].level == 160);
    memset(bm, 0, sizeof(bm));
    memset(wm, 0, sizeof(wm));
    gray_plan_complete(&plan, bm, wm);
    assert(plan.pixel[first].remaining == 6 && plan.pixel[first].level == 160);
    while (plan.pending) {
        deliver();
    }
    assert(plan.pixel[first].level == 192);
}

static void check_runtime_gain(void) {
    /* Runtime gain affects only retargeted unfinished work; settled pairs keep
     * their own table dose. Range validation keeps diagonals HOLD and doses <=12. */
    gray_config_t tuning = TEST_TUNING;
    assert(gray_config_valid(&tuning));
    tuning.dose[0][0] = 1;
    assert(!gray_config_valid(&tuning));
    tuning.dose[0][0] = 0;
    tuning.dose[0][1] = 0;
    assert(!gray_config_valid(&tuning));
    tuning.dose[0][1] = 4;
    tuning.retarget_gain = 0;
    plan.config = tuning;
    gray_plan_seed(&plan, binary);
    one_target(0);
    deliver();
    deliver();
    one_target(3);
    assert(plan.pixel[first].remaining == 3);
    while (plan.pending)
        deliver();
    tuning.dose[3][1] = 1;
    plan.config = tuning;
    one_target(1);
    assert(plan.pixel[first].remaining == 1);
    deliver();
    assert(plan.pixel[first].level == 64);
    plan.config = (gray_config_t)TEST_TUNING;
    /* Many abrupt retargets: estimate remains bounded and settles when motion stops. */
    for (unsigned n = 0; n < 1000; ++n) {
        one_target((n * 17 + n / 3) % 4);
        deliver();
        assert(plan.pixel[first].level <= 192 && plan.pixel[first].remaining <= 12);
    }
    one_target(2);
    for (unsigned n = 0; n < 12; ++n)
        deliver();
    assert(!plan.pending && plan.pixel[first].level == 128);
}
