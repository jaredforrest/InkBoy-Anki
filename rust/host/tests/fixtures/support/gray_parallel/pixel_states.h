#pragma once

static void set_both_pixel(unsigned i, unsigned level, unsigned remaining, unsigned target,
                           unsigned source) {
    old_plan.pixel[i] = (gray_pixel_t){
        .level = (uint8_t)level, .remaining = remaining, .target = target, .source = source};
    new_plan.pixel[i].packed =
        (uint16_t)(level | (remaining << 8) | (target << 12) | (source << 14));
    uint8_t bit = (uint8_t)(128u >> (i % 8));
    if (remaining) {
        old_plan.active[i / 8] |= bit;
        new_plan.active[i / 8] |= bit;
        ++old_plan.pending;
        ++new_plan.pending;
    }
}
static void reset_both(gray_history_t *history_old, gray_history_t *history_new) {
    memset(&old_plan, 0, sizeof(old_plan));
    memset(&new_plan, 0, sizeof(new_plan));
    memset(old_history, 0, sizeof(old_history));
    memset(new_history, 0, sizeof(new_history));
    old_plan.history = history_old;
    new_plan.history = history_new;
}
enum { TUPLES = 193 * 4 * 4 * 5 * 4, GAME_FIRST = 10 * 200, GAME_PIXELS = 180 * 200 };
static void prime_retarget_pixels(unsigned batch, const gray_config_t *config) {
    static const unsigned remaining_values[] = {0, 1, 7, 12};
    for (unsigned i = 0; i < GRAY_PIXELS; i++) {
        unsigned slot = i >= GAME_FIRST && i < GAME_FIRST + GAME_PIXELS
                            ? batch * GAME_PIXELS + i - GAME_FIRST
                            : rand32();
        unsigned id = slot / 4 % TUPLES;
        unsigned level = id % 193, rest = id / 193;
        unsigned remaining = remaining_values[rest % 4];
        rest /= 4;
        unsigned target = rest % 4;
        rest /= 4;
        unsigned origin = rest % 5;
        rest /= 5;
        unsigned steps_code = rest % 4;
        unsigned dose = origin < 4 ? config->dose[origin][target] : 3;
        unsigned steps = steps_code == 0   ? 0
                         : steps_code == 1 ? dose
                         : steps_code == 2 ? dose + 1
                                           : 255;
        unsigned black = steps, white = steps_code == 2 ? dose : steps;
        if ((slot / 4 / TUPLES + i) & 1) {
            unsigned t = black;
            black = white;
            white = t;
        }
        set_both_pixel(i, level, remaining, target, (level + i) & 3);
        old_history[i] = new_history[i] =
            (gray_history_t){(uint8_t)origin, (uint8_t)black, (uint8_t)white};
        if (rand32() & 1) {
            old_plan.weak_wl[i / 8] |= (uint8_t)(128u >> (i % 8));
            new_plan.weak_wl[i / 8] |= (uint8_t)(128u >> (i % 8));
        }
    }
}

/* Every packed state under several hold masks: the mask pass reads nothing else. */
static void exhaustive_masks(void) {
    static const unsigned holds[] = {GRAY_HOLD_DIAGONAL, GRAY_HOLDS_DEFAULT, GRAY_HOLD_ALL,
                                     0x8421u | 0x5a5au, 0x8421u | 0x2184u};
    reset_both(old_history, new_history);
    init_config(0);
    memset(binary, 0, sizeof(binary));
    for (unsigned i = 0; i < GRAY_PIXELS; i++) {
        unsigned id = i % (193 * 16 * 16), level = id % 193, remaining = (id / 193) % 16,
                 rest = id / (193 * 16);
        set_both_pixel(i, level, remaining, rest & 3, rest >> 2);
    }
    memcpy(old_plan.previous_binary, binary, sizeof(binary));
    memcpy(new_plan.previous_binary, binary, sizeof(binary));
    for (unsigned h = 0; h < sizeof(holds) / sizeof(holds[0]); h++) {
        unsigned rc = gray_plan_prepare_pair(&old_plan, binary, NULL, rb, rw, rfb, rfw, holds[h]);
        unsigned nc =
            gray_plan_parallel_prepare_pair(&new_plan, binary, NULL, b, w, fb, fw, holds[h]);
        compare_masks(4900 + h, nc, rc, 1, 1);
        rc = gray_plan_masks(&old_plan, rb, rw);
        nc = gray_plan_parallel_masks(&new_plan, b, w);
        compare_masks(4910 + h, nc, rc, 0, 0);
        compare(4900 + h);
    }
}
