#pragma once

static gray_plan_t old_plan, new_plan;
static gray_history_t old_history[GRAY_PIXELS], new_history[GRAY_PIXELS];
static uint8_t binary[GRAY_PIXELS / 8], game[GAME_VIEW_MAX_BYTES];
static uint8_t b[GRAY_PIXELS / 8], w[GRAY_PIXELS / 8], fb[GRAY_PIXELS / 8], fw[GRAY_PIXELS / 8];
static uint8_t rb[GRAY_PIXELS / 8], rw[GRAY_PIXELS / 8], rfb[GRAY_PIXELS / 8], rfw[GRAY_PIXELS / 8];
static uint32_t rng = 0x91e10da5u;
static unsigned async_toggle, async_used;
static int async_always;

static uint32_t rand32(void) {
    rng ^= rng << 13;
    rng ^= rng >> 17;
    rng ^= rng << 5;
    return rng;
}
static void fail(unsigned step, const char *what, unsigned index) {
    fprintf(stderr, "Mismatch at step %u: %s[%u]\n", step, what, index);
    exit(1);
}
static void eqmem(unsigned step, const char *name, const void *a, const void *b, size_t n) {
    if (memcmp(a, b, n)) {
        const unsigned char *x = a, *y = b;
        size_t i = 0;
        while (i < n && x[i] == y[i])
            ++i;
        fail(step, name, (unsigned)i);
    }
}
static void compare(unsigned step) {
    eqmem(step, "pixel", old_plan.pixel, new_plan.pixel, sizeof(old_plan.pixel));
    eqmem(step, "active", old_plan.active, new_plan.active, sizeof(old_plan.active));
    eqmem(step, "previous_binary", old_plan.previous_binary, new_plan.previous_binary,
          sizeof(old_plan.previous_binary));
    eqmem(step, "previous_game", old_plan.previous_game, new_plan.previous_game,
          sizeof(old_plan.previous_game));
    eqmem(step, "weak_wl", old_plan.weak_wl, new_plan.weak_wl, sizeof(old_plan.weak_wl));
    eqmem(step, "history", old_history, new_history, sizeof(old_history));
    eqmem(step, "config", &old_plan.config, &new_plan.config, sizeof(old_plan.config));
    eqmem(step, "adaptive", &old_plan.adaptive, &new_plan.adaptive, sizeof(old_plan.adaptive));
    if (old_plan.pending != new_plan.pending)
        fail(step, "pending", 0);
    if (old_plan.had_game != new_plan.had_game)
        fail(step, "had_game", 0);
    if (!game_view_equal(old_plan.had_view, new_plan.had_view))
        fail(step, "had_view", 0);
    if (old_plan.history_mode != new_plan.history_mode)
        fail(step, "history_mode", 0);
    if (old_plan.history_returns != new_plan.history_returns)
        fail(step, "history_returns", 0);
    if (old_plan.history_reversals != new_plan.history_reversals)
        fail(step, "history_reversals", 0);
    if (old_plan.adaptive_configured != new_plan.adaptive_configured)
        fail(step, "adaptive_configured", 0);
}
/* Alternates synchronous and begin+join completion; NULL follow masks select complete(). */
static void new_complete(const uint8_t *nb, const uint8_t *nw, const uint8_t *nfb,
                         const uint8_t *nfw) {
    if ((async_always || (async_toggle++ & 1)) &&
        gray_plan_parallel_complete_begin(&new_plan, nb, nw, nfb, nfw)) {
        gray_plan_parallel_complete_join();
        ++async_used;
        return;
    }
    if (nfb)
        gray_plan_parallel_complete_pair(&new_plan, nb, nw, nfb, nfw);
    else
        gray_plan_parallel_complete(&new_plan, nb, nw);
}
static void init_config(unsigned variant) {
    gray_config_t c = (gray_config_t)GRAY_CONFIG_DEFAULT;
    c.retarget_gain = variant % 5;
    c.scan_policy = variant % 2;
    for (unsigned s = 0; s < 4; s++)
        for (unsigned t = 0; t < 4; t++)
            if (s != t)
                c.dose[s][t] = (uint8_t)(1 + ((variant * 7 + s * 3 + t * 5) % GRAY_DOSE_MAX));
    old_plan.config = new_plan.config = c;
}
static void mutate_inputs(unsigned step) {
    /* Mostly sparse edits, with periodic broad changes to exercise dirty rows. */
    unsigned n = (step % 31 == 0) ? 300 : 1 + (rand32() % 12);
    while (n--) {
        unsigned i = rand32() % sizeof(binary);
        binary[i] ^= (uint8_t)(1u << (rand32() % 8));
    }
    n = (step % 29 == 0) ? 250 : rand32() % 9;
    while (n--) {
        unsigned i = rand32() % sizeof(game);
        game[i] = (uint8_t)rand32();
    }
}
static const uint8_t *choose_game(unsigned step) {
    switch (step % 7) {
    case 0:
    case 1:
    case 5:
        return NULL;
    default:
        return game;
    }
}
static unsigned valid_hold(unsigned step) {
    /* Diagonal hold bits are mandatory by the public mask contract. */
    return GRAY_HOLD_DIAGONAL | ((step * 0x1397u) & ~GRAY_HOLD_DIAGONAL & 0xffffu);
}
static void compare_masks(unsigned step, unsigned count, unsigned ref_count, int pair, int follow) {
    if (count != ref_count)
        fail(step, "active_mask_count", 0);
    eqmem(step, "black mask", b, rb, sizeof(b));
    eqmem(step, "white mask", w, rw, sizeof(w));
    if (pair && follow) {
        eqmem(step, "follow black mask", fb, rfb, sizeof(fb));
        eqmem(step, "follow white mask", fw, rfw, sizeof(fw));
    }
}
