#pragma once

static void set_game_target(unsigned index, unsigned target) {
    unsigned x = index % 200, y = index / 200;
    if (x < 20 || x >= 180 || y < 28 || y >= 172)
        abort();
    unsigned j = (y - 28) * 160 + x - 20, shift = (j % 4) * 2;
    game[j / 4] = (uint8_t)((game[j / 4] & ~(3u << shift)) | ((3u - target) << shift));
}
static void prime_route_state(unsigned index, unsigned origin, unsigned route_step) {
    memset(&old_plan, 0, sizeof(old_plan));
    memset(&new_plan, 0, sizeof(new_plan));
    memset(old_history, 0, sizeof(old_history));
    memset(new_history, 0, sizeof(new_history));
    memset(binary, 0, sizeof(binary));
    memset(game, 0xff, sizeof(game));
    old_plan.history = old_history;
    new_plan.history = new_history;
    init_config(0);
    gray_adaptive_t a = (gray_adaptive_t)GRAY_ADAPTIVE_DEFAULT;
    a.history_mode = 3;
    a.weak_wl = 1;
    for (unsigned r = 0; r < GRAY_ROUTES; r++) {
        a.return_delta[r] = 1;
        a.reverse_percent[r] = 150;
    }
    old_plan.adaptive = new_plan.adaptive = a;
    old_plan.adaptive_configured = new_plan.adaptive_configured = true;
    old_plan.history_mode = new_plan.history_mode = 3;
    gray_plan_seed(&old_plan, binary);
    gray_plan_parallel_seed(&new_plan, binary);
    gray_plan_target(&old_plan, binary, game);
    gray_plan_parallel_target(&new_plan, binary, game);
    /* Establish the origin through acknowledged delivery, keeping the cached
     * source image coherent with the model just as production does. */
    set_game_target(index, origin);
    gray_plan_target(&old_plan, binary, game);
    gray_plan_parallel_target(&new_plan, binary, game);
    while (old_plan.pending) {
        unsigned rc = gray_plan_masks(&old_plan, rb, rw);
        unsigned nc = gray_plan_parallel_masks(&new_plan, b, w);
        compare_masks(799, nc, rc, 0, 0);
        gray_plan_complete(&old_plan, rb, rw);
        new_complete(b, w, NULL, NULL);
    }
    compare(800 + route_step * 20);
}
static void target_route(unsigned step) {
    gray_plan_target(&old_plan, binary, game);
    gray_plan_parallel_target(&new_plan, binary, game);
    compare(step);
}
static void one_delivery(unsigned step) {
    unsigned rc = gray_plan_prepare(&old_plan, binary, game, rb, rw);
    unsigned nc = gray_plan_parallel_prepare(&new_plan, binary, game, b, w);
    compare_masks(step, nc, rc, 0, 0);
    gray_plan_complete(&old_plan, rb, rw);
    new_complete(b, w, NULL, NULL);
    compare(step);
}
static void history_route(unsigned route_step, unsigned origin, unsigned via, int complete_first,
                          unsigned expected_counter) {
    const unsigned index = 28u * 200u + 20u, base = 800u + route_step * 20u;
    prime_route_state(index, origin, route_step);
    /* Force the cached source row dirty even when the first route shade is K,
     * which is already the packed game's initial value for this pixel. */
    binary[index / 8] |= (uint8_t)(128u >> (index % 8));
    set_game_target(index, via);
    target_route(base + 1);
    if (complete_first) {
        unsigned guard = 0;
        while (old_plan.pixel[index].remaining && guard++ < GRAY_DOSE_MAX + 1)
            one_delivery(base + 2 + guard);
        if (old_plan.pixel[index].remaining || new_plan.pixel[index].remaining)
            fail(base, "route did not settle", index);
        set_game_target(index, origin);
        target_route(base + 12);
        if (expected_counter == 1 && old_plan.history_returns == 0)
            fail(base, "completed return counter", index);
        if (expected_counter == 2 && old_plan.history_reversals == 0)
            fail(base, "interrupted reversal counter", index);
    } else {
        one_delivery(base + 2);
        set_game_target(index, origin);
        target_route(base + 3);
        if (old_plan.history_reversals == 0)
            fail(base, "interrupted reversal counter", index);
    }
}
