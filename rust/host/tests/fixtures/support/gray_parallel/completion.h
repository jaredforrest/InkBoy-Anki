#pragma once

static void seed_completion(int with_history, int gray_routes) {
    memset(binary, 0, sizeof(binary));
    memset(&old_plan, 0, sizeof(old_plan));
    memset(&new_plan, 0, sizeof(new_plan));
    memset(old_history, 0, sizeof(old_history));
    memset(new_history, 0, sizeof(new_history));
    old_plan.history = new_plan.history = NULL;
    init_config(0);
    if (with_history)
        old_plan.history = old_history, new_plan.history = new_history;
    if (gray_routes) {
        gray_adaptive_t a = (gray_adaptive_t)GRAY_ADAPTIVE_DEFAULT;
        a.return_delta[GRAY_ROUTE_LDL] = 1;
        old_plan.adaptive = new_plan.adaptive = a;
        old_plan.adaptive_configured = new_plan.adaptive_configured = true;
    }
    gray_plan_seed(&old_plan, binary);
    gray_plan_parallel_seed(&new_plan, binary);
}

enum { COMBINATIONS = 193 * 4 * GRAY_DOSE_MAX, PATTERNS = 20 };

static void seed_pattern(unsigned paired, unsigned pattern_id, unsigned mask_code) {
    memset(b, 0, sizeof(b));
    memset(w, 0, sizeof(w));
    memset(fb, 0, sizeof(fb));
    memset(fw, 0, sizeof(fw));
    memset(rb, 0, sizeof(rb));
    memset(rw, 0, sizeof(rw));
    memset(rfb, 0, sizeof(rfb));
    memset(rfw, 0, sizeof(rfw));
    memset(old_plan.active, 0xff, sizeof(old_plan.active));
    memset(new_plan.active, 0xff, sizeof(new_plan.active));
    old_plan.pending = new_plan.pending = GRAY_PIXELS;
    for (unsigned i = 0; i < GRAY_PIXELS; i++) {
        unsigned id = i % COMBINATIONS;
        unsigned remaining = id % GRAY_DOSE_MAX + 1;
        unsigned target = (id / GRAY_DOSE_MAX) % 4;
        unsigned level = id / (GRAY_DOSE_MAX * 4);
        unsigned source = (level + target + remaining) & 3;
        old_plan.pixel[i] = (gray_pixel_t){
            .level = (uint8_t)level, .remaining = remaining, .target = target, .source = source};
        new_plan.pixel[i].packed =
            (uint16_t)(level | (remaining << 8) | (target << 12) | (source << 14));
        /* Counters at 0, mid-range, one or two below saturation, and saturated. */
        static const uint8_t counts[] = {0, 128, 253, 254, 255};
        old_history[i] = new_history[i] =
            (gray_history_t){.origin = (uint8_t)(i / COMBINATIONS % 5),
                             .black_steps = counts[(i / COMBINATIONS + pattern_id) % 5],
                             .white_steps = counts[(i / COMBINATIONS + pattern_id + 2) % 5]};
        unsigned bit = 128u >> (i % 8), byte = i / 8;
        if (mask_code & 1) {
            b[byte] |= bit;
            rb[byte] |= bit;
        }
        if (mask_code & 2) {
            w[byte] |= bit;
            rw[byte] |= bit;
        }
        if (paired && (mask_code & 4)) {
            fb[byte] |= bit;
            rfb[byte] |= bit;
        }
        if (paired && (mask_code & 8)) {
            fw[byte] |= bit;
            rfw[byte] |= bit;
        }
    }
}

static void exhaustive_completion_variant(int with_history, int gray_routes) {
    /* The first four patterns exercise complete(); all sixteen patterns then
     * exercise complete_pair(), including conflicting and otherwise invalid
     * first/follow mask combinations. Every batch contains the full 40,000
     * pixel traversal, while its first COMBINATIONS pixels enumerate every
     * valid level/target/remaining tuple. */
    seed_completion(with_history, gray_routes);
    unsigned pattern_id = 0;
    for (unsigned paired = 0; paired <= 1; paired++) {
        unsigned limit = paired ? 16 : 4;
        for (unsigned mask_code = 0; mask_code < limit; mask_code++, pattern_id++) {
            seed_pattern(paired, pattern_id, mask_code);
            if (paired) {
                gray_plan_complete_pair(&old_plan, rb, rw, rfb, rfw);
                new_complete(b, w, fb, fw);
            } else {
                gray_plan_complete(&old_plan, rb, rw);
                new_complete(b, w, NULL, NULL);
            }
            compare(1000 + pattern_id);
        }
    }
    printf("exhaustive completion: %u state tuples across %u mask patterns\n", COMBINATIONS,
           PATTERNS);
}
static void exhaustive_completion(void) {
    exhaustive_completion_variant(1, 0);
    exhaustive_completion_variant(1, 1);
    exhaustive_completion_variant(0, 0);
}
