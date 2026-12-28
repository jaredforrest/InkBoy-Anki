#pragma once

static void set_view(game_view_t view) { old_plan.view = new_plan.view = view; }
static void set_view_pixel(game_view_t view, unsigned x, unsigned y, unsigned target) {
    if (x < view.x || x >= view.x + view.width || y < view.y || y >= view.y + view.height)
        abort();
    unsigned col = x - view.x, row = y - view.y;
    unsigned j = row * (view.width / 4) + col / 4, shift = (col % 4) * 2;
    game[j] = (uint8_t)((game[j] & ~(3u << shift)) | ((3u - target) << shift));
}
static void check_layout(unsigned step, bool has_game, game_view_t expected) {
    if (old_plan.had_game != has_game)
        fail(step, "layout had_game", 0);
    if (!game_view_equal(game_view_or_classic(old_plan.had_view), expected))
        fail(step, "layout cached view", 0);
    compare(step);
}
static void layout_delivery(unsigned step, const uint8_t *image, game_view_t view, bool has_game,
                            game_view_t expected_cached_view) {
    set_view(view);
    unsigned rc = gray_plan_prepare(&old_plan, binary, image, rb, rw);
    unsigned nc = gray_plan_parallel_prepare(&new_plan, binary, image, b, w);
    compare_masks(step, nc, rc, 0, 0);
    gray_plan_complete(&old_plan, rb, rw);
    new_complete(b, w, NULL, NULL);
    check_layout(step, has_game, expected_cached_view);
}
static void anki_layout(unsigned base, game_view_t classic) {
    /* Anki leaves a 24-row binary footer outside the shade source.
     * Exercise a rating edit, rotation and return to binary menus. */
    const game_view_t body = {0, 0, 200, 176}, rotated = {0, 24, 200, 176};
    set_view_pixel(body, 0, 0, 1);
    set_view_pixel(body, 199, 175, 2);
    layout_delivery(base + 12, game, body, true, body);
    binary[176 * 25] ^= 0x80;
    layout_delivery(base + 13, game, body, true, body);
    set_view_pixel(rotated, 0, 24, 2);
    set_view_pixel(rotated, 199, 199, 1);
    layout_delivery(base + 14, game, rotated, true, rotated);
    binary[23 * 25 + 24] ^= 0x01;
    layout_delivery(base + 15, game, rotated, true, rotated);
    layout_delivery(base + 16, NULL, classic, false, rotated);
}

static void async_layout(unsigned base, game_view_t classic, game_view_t fill) {
    const game_view_t full = GAME_VIEW_FULL, zero = {0};
    /* A zeroed view is the public classic-layout spelling. Exercise async
     * completion as well as synchronous completion across that normalization. */
    set_view_pixel(classic, 40, 40, 2);
    async_always = 1;
    layout_delivery(base + 6, game, zero, true, classic);
    set_view_pixel(fill, 100, 100, 1);
    layout_delivery(base + 7, game, fill, true, fill);
    set_view_pixel(fill, 99, 98, 0);
    set_view(fill);
    unsigned hold = GRAY_HOLD_DIAGONAL;
    unsigned rc = gray_plan_prepare_pair(&old_plan, binary, game, rb, rw, rfb, rfw, hold);
    unsigned nc = gray_plan_parallel_prepare_pair(&new_plan, binary, game, b, w, fb, fw, hold);
    compare_masks(base + 8, nc, rc, 1, 1);
    gray_plan_complete_pair(&old_plan, rb, rw, rfb, rfw);
    /* Async begin+join also receives and commits the predicted follow masks. */
    new_complete(b, w, fb, fw);
    check_layout(base + 8, true, fill);
    set_view_pixel(full, 0, 0, 3);
    set_view_pixel(full, 199, 199, 1);
    set_view_pixel(full, 100, 99, 2);
    binary[0] ^= 0x80;
    binary[199 * 25 + 24] ^= 0x01;
    layout_delivery(base + 9, game, full, true, full);
    layout_delivery(base + 10, NULL, classic, false, full);
    layout_delivery(base + 11, game, full, true, full);

    anki_layout(base, classic);
    async_always = 0;
}
static void variable_layout_workload(unsigned base) {
    const game_view_t classic = GAME_VIEW_CLASSIC, fill = GAME_VIEW_FILL;
    memset(&old_plan, 0, sizeof(old_plan));
    memset(&new_plan, 0, sizeof(new_plan));
    memset(old_history, 0, sizeof(old_history));
    memset(new_history, 0, sizeof(new_history));
    memset(binary, 0, sizeof(binary));
    memset(game, 0xff, sizeof(game));
    old_plan.history = old_history;
    new_plan.history = new_history;
    init_config(base % 5);
    set_view(classic);
    gray_plan_seed(&old_plan, binary);
    gray_plan_parallel_seed(&new_plan, binary);

    /* Classic game pixels, then a layout change to fill-screen. Dirty rows include
     * areas that were game-driven only in one of the two layouts. */
    set_view_pixel(classic, 20, 28, 3);
    set_view_pixel(classic, 179, 171, 0);
    layout_delivery(base + 1, game, classic, true, classic);
    set_view_pixel(fill, 0, 10, 0);
    set_view_pixel(fill, 199, 189, 3);
    binary[10 * 25] ^= 0x80;
    binary[189 * 25 + 24] ^= 0x01;
    layout_delivery(base + 2, game, fill, true, fill);

    /* Leaving gameplay restores binary beneath the old fill viewport; the
     * cached game layout must remain the last one that actually had a game. */
    binary[10 * 25] ^= 0x40;
    binary[189 * 25 + 24] ^= 0x02;
    layout_delivery(base + 3, NULL, classic, false, fill);

    /* Re-enter with classic, then leave again while p->view changes to fill. */
    set_view_pixel(classic, 20, 28, 1);
    set_view_pixel(classic, 179, 171, 2);
    layout_delivery(base + 4, game, classic, true, classic);
    layout_delivery(base + 5, NULL, fill, false, classic);

    async_layout(base, classic, fill);
}
