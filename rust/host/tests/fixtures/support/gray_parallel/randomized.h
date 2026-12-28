#pragma once

static void vary_policy(unsigned step) {
    if (step % 73 == 0)
        init_config(step / 73);
    if (step % 61 == 0) {
        gray_adaptive_t a = (gray_adaptive_t)GRAY_ADAPTIVE_DEFAULT;
        a.history_mode = (step / 61) % 4;
        a.weak_wl = (step / 61) % 3;
        for (unsigned i = 0; i < GRAY_ROUTES; i++) {
            a.return_delta[i] = (int8_t)((int)(rand32() % 7) - 3);
            a.reverse_percent[i] = (uint8_t)(50 + 25 * (rand32() % 7));
        }
        old_plan.adaptive = new_plan.adaptive = a;
        old_plan.adaptive_configured = new_plan.adaptive_configured = (step / 61) % 2;
        old_plan.history_mode = new_plan.history_mode = a.history_mode;
    }
    /* Detach history for short randomized windows, then reattach the same
     * storage to ensure optional provenance pointers remain equivalent. */
    if (step % 151 == 110)
        old_plan.history = new_plan.history = NULL;
    if (step % 151 == 121)
        old_plan.history = old_history, new_plan.history = new_history;
}

static void try_pair(unsigned step, unsigned action, const uint8_t *g) {
    unsigned hold = valid_hold(step);
    unsigned rc = gray_plan_prepare_pair(&old_plan, binary, g, rb, rw, rfb, rfw, hold);
    unsigned nc = gray_plan_parallel_prepare_pair(&new_plan, binary, g, b, w, fb, fw, hold);
    compare_masks(step, nc, rc, 1, 1);
    if (action == 4 || step % 4 == 0) {
        gray_plan_complete_pair(&old_plan, rb, rw, rfb, rfw);
        new_complete(b, w, fb, fw);
    }
}

static void try_masks(unsigned step, unsigned action) {
    unsigned rc = gray_plan_masks(&old_plan, rb, rw);
    unsigned nc = gray_plan_parallel_masks(&new_plan, b, w);
    compare_masks(step, nc, rc, 0, 0);
    if (action == 7 && step % 3 == 0) {
        gray_plan_complete(&old_plan, rb, rw);
        new_complete(b, w, NULL, NULL);
    }
}

static void random_action(unsigned step) {
    mutate_inputs(step);
    const uint8_t *g = choose_game(step);
    unsigned action = rand32() % 8;
    if (step % 127 == 0 || action == 0) {
        gray_plan_seed(&old_plan, binary);
        gray_plan_parallel_seed(&new_plan, binary);
    } else if (action == 1) {
        gray_plan_target(&old_plan, binary, g);
        gray_plan_parallel_target(&new_plan, binary, g);
    } else if (action == 2 || action == 3) {
        unsigned rc = gray_plan_prepare(&old_plan, binary, g, rb, rw);
        unsigned nc = gray_plan_parallel_prepare(&new_plan, binary, g, b, w);
        compare_masks(step, nc, rc, 0, 0);
        /* Some prepared waveforms are intentionally aborted. */
        if (action == 2 || step % 5 == 0) {
            gray_plan_complete(&old_plan, rb, rw);
            new_complete(b, w, NULL, NULL);
        }
    } else if (action == 4 || action == 5) {
        try_pair(step, action, g);
    } else {
        try_masks(step, action);
    }
}
