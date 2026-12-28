#pragma once

static void boundary_workload(unsigned step) {
    const unsigned low = 19999u, high = 20000u;
    memset(&old_plan, 0, sizeof(old_plan));
    memset(&new_plan, 0, sizeof(new_plan));
    memset(old_history, 0, sizeof(old_history));
    memset(new_history, 0, sizeof(new_history));
    memset(binary, 0, sizeof(binary));
    memset(game, 0xff, sizeof(game));
    old_plan.history = old_history;
    new_plan.history = new_history;
    init_config(step % 5);
    gray_adaptive_t adaptive = (gray_adaptive_t)GRAY_ADAPTIVE_DEFAULT;
    adaptive.history_mode = 3;
    adaptive.weak_wl = 1;
    for (unsigned r = 0; r < GRAY_ROUTES; r++) {
        adaptive.return_delta[r] = (int8_t)((int)(step % 7) - 3);
        adaptive.reverse_percent[r] = (uint8_t)(50 + 25 * ((r + step) % 7));
    }
    old_plan.adaptive = new_plan.adaptive = adaptive;
    old_plan.adaptive_configured = new_plan.adaptive_configured = true;
    old_plan.history_mode = new_plan.history_mode = 3;
    gray_plan_seed(&old_plan, binary);
    gray_plan_parallel_seed(&new_plan, binary);
    compare(step);

    /* Touch the last pixel/byte in row 99 and the first in row 100. These
     * straddle both the worker split and the 40,000-pixel mask-byte boundary. */
    binary[low / 8] |= (uint8_t)(128u >> (low % 8));
    binary[high / 8] |= (uint8_t)(128u >> (high % 8));
    /* Game rows 71 and 72 map to screen rows 99 and 100. */
    set_game_target(99u * 200u + 20u, 3);
    set_game_target(99u * 200u + 179u, 2);
    set_game_target(100u * 200u + 20u, 1);
    set_game_target(100u * 200u + 179u, 3);
    unsigned hold = GRAY_HOLD_DIAGONAL | 0x1080u;
    unsigned rc = gray_plan_prepare_pair(&old_plan, binary, game, rb, rw, rfb, rfw, hold);
    unsigned nc = gray_plan_parallel_prepare_pair(&new_plan, binary, game, b, w, fb, fw, hold);
    compare_masks(step + 1, nc, rc, 1, 1);
    gray_plan_complete_pair(&old_plan, rb, rw, rfb, rfw);
    new_complete(b, w, fb, fw);
    compare(step + 2);

    binary[low / 8] &= (uint8_t)~(128u >> (low % 8));
    binary[high / 8] &= (uint8_t)~(128u >> (high % 8));
    set_game_target(99u * 200u + 20u, 0);
    set_game_target(99u * 200u + 179u, 0);
    set_game_target(100u * 200u + 20u, 0);
    set_game_target(100u * 200u + 179u, 0);
    rc = gray_plan_prepare(&old_plan, binary, game, rb, rw);
    nc = gray_plan_parallel_prepare(&new_plan, binary, game, b, w);
    compare_masks(step + 3, nc, rc, 0, 0);
    gray_plan_complete(&old_plan, rb, rw);
    new_complete(b, w, NULL, NULL);
    compare(step + 4);
}
