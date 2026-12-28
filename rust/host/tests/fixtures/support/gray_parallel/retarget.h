#pragma once

/* Every packed state, history tuple and new target the retarget decision reads, under one policy:
 * level 0..192, remaining 0/1/7/12, old target, origin 0..4 and step counts that are zero, equal
 * to the completed-return dose, off by one or saturated, each sent to all four new targets through
 * the fill viewport. The binary rows above and below it get random tuples and K/W targets. */
static unsigned exhaustive_retarget_policy(unsigned variant, int with_history) {
    const game_view_t fill = GAME_VIEW_FILL;
    const gray_config_t config = old_plan.config;
    const gray_adaptive_t adaptive = old_plan.adaptive;
    const bool configured = old_plan.adaptive_configured;
    const unsigned mode = old_plan.history_mode;
    unsigned routes_taken = 0;
    for (unsigned batch = 0; batch * GAME_PIXELS < TUPLES * 4u; batch++) {
        reset_both(with_history ? old_history : NULL, with_history ? new_history : NULL);
        old_plan.config = new_plan.config = config;
        old_plan.adaptive = new_plan.adaptive = adaptive;
        old_plan.adaptive_configured = new_plan.adaptive_configured = configured;
        old_plan.history_mode = new_plan.history_mode = mode;
        old_plan.view = new_plan.view = fill;
        for (unsigned i = 0; i < sizeof(binary); i++)
            binary[i] = (uint8_t)rand32();
        /* Pixel k of every 4-pixel group is driven to shade k. */
        memset(game, 0x1b, sizeof(game));
        /* Every group is dirty: previous_binary differs everywhere and had_game is false. */
        for (unsigned i = 0; i < sizeof(binary); i++)
            old_plan.previous_binary[i] = new_plan.previous_binary[i] = (uint8_t)~binary[i];
        prime_retarget_pixels(batch, &config);
        unsigned hold = valid_hold(batch + variant), step = 4000 + variant * 16 + batch;
        unsigned rc = gray_plan_prepare_pair(&old_plan, binary, game, rb, rw, rfb, rfw, hold);
        unsigned nc = gray_plan_parallel_prepare_pair(&new_plan, binary, game, b, w, fb, fw, hold);
        compare_masks(step, nc, rc, 1, 1);
        compare(step);
        routes_taken += old_plan.history_returns + old_plan.history_reversals;
        gray_plan_complete_pair(&old_plan, rb, rw, rfb, rfw);
        new_complete(b, w, fb, fw);
        compare(step);
    }
    return routes_taken;
}

static void configure_retarget(unsigned variant, unsigned configured, unsigned mode,
                               unsigned routes) {
    init_config(variant);
    gray_adaptive_t a = (gray_adaptive_t)GRAY_ADAPTIVE_DEFAULT;
    a.history_mode = (uint8_t)mode;
    a.weak_wl = (uint8_t)(1 + variant % 2);
    for (unsigned r = 0; r < GRAY_ROUTES; r++) {
        a.return_delta[r] = (int8_t)((int)((r + variant) % 7) - 3);
        a.reverse_percent[r] = (uint8_t)((r + variant) % 3 ? 50 + 25 * ((r + variant) % 7) : 0);
    }
    /* routes 0: gray routes off; 1: gray routes on; 2: everything neutral except L>K>L. */
    if (routes == 0)
        a.return_delta[GRAY_ROUTE_DLD] = a.return_delta[GRAY_ROUTE_LDL] = 0,
        a.reverse_percent[GRAY_ROUTE_DLD] = a.reverse_percent[GRAY_ROUTE_LDL] = 0;
    if (routes == 1)
        a.return_delta[GRAY_ROUTE_DLD] = 2, a.reverse_percent[GRAY_ROUTE_LDL] = 75;
    if (routes == 2)
        for (unsigned r = 1; r < GRAY_ROUTES; r++)
            a.return_delta[r] = 0, a.reverse_percent[r] = 0;
    if (!gray_adaptive_valid(&a))
        abort();
    old_plan.adaptive = new_plan.adaptive = a;
    old_plan.adaptive_configured = new_plan.adaptive_configured = configured;
    old_plan.history_mode = new_plan.history_mode = mode;
}

static void exhaustive_retarget(void) {
    unsigned variant = 0, routes_taken = 0;
    for (unsigned configured = 0; configured <= 1; configured++)
        for (unsigned mode = 0; mode <= 3; mode++)
            for (unsigned routes = 0; routes <= 2; routes++)
                for (unsigned with_history = 0; with_history <= 1; with_history++, variant++) {
                    configure_retarget(variant, configured, mode, routes);
                    routes_taken += exhaustive_retarget_policy(variant, with_history);
                }
    if (!routes_taken) {
        fprintf(stderr, "exhaustive retarget never took a route\n");
        exit(1);
    }
    printf("exhaustive retarget: %u policy variants\n", variant);
}
