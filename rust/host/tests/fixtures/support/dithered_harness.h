#pragma once

static uint8_t model_target[40000], model_remaining[40000];
static unsigned last_driven;
static uint8_t *frame;
static unsigned black_budget, white_budget;

static void model_full(const uint8_t *p) {
    for (unsigned i = 0; i < 40000; ++i) {
        model_target[i] = (p[i / 8] >> (7 - i % 8)) & 1;
        model_remaining[i] = 0;
    }
}

static void model_before(const uint8_t *black, const uint8_t *white) {
    uint8_t decoded[5000];
    last_driven = 0;
    for (unsigned i = 0; i < 5000; ++i) {
        for (unsigned bit = 0; bit < 8; ++bit) {
            unsigned pixel = i * 8 + bit, mask = 0x80u >> bit;
            bool target = (frame[i] & mask) != 0;
            if (target != model_target[pixel]) {
                model_target[pixel] = target;
                model_remaining[pixel] = target ? white_budget : black_budget;
            }
            assert(((black[i] & mask) != 0) == (model_remaining[pixel] > 0 && !target));
            assert(((white[i] & mask) != 0) == (model_remaining[pixel] > 0 && target));
        }
        last_driven += (unsigned)__builtin_popcount(black[i] | white[i]);
        decoded[i] = (host_panel.physical[i] & (uint8_t)~black[i]) | white[i];
    }
    assert(!memcmp(decoded, frame, 5000));
}

static void model_after(esp_err_t error) {
    if (!error)
        for (unsigned i = 0; i < 40000; ++i)
            if (model_remaining[i])
                --model_remaining[i];
}

static void set_config(display_mode_t mode, unsigned black, unsigned white) {
    display_config_t config = {.mode = mode,
                               .dither_black_pulses = (uint8_t)black,
                               .dither_white_pulses = (uint8_t)white,
                               .graphics = GRAPHICS_PERFORMANCE};
    display_config_set(&config);
    black_budget = black;
    white_budget = white;
}

static void set_mode(display_mode_t mode) { set_config(mode, black_budget, white_budget); }

static void start(void) {
    host_fakes_reset();
    host_panel_reset();
    host_panel.scan_us = 20000;
    host_panel.first_scan_extra_us = 250000;
    host_panel.resume_us = 120000;
    host_panel.min_gap_fast_us = 30000;
    host_panel.min_gap_slow_us = 50000;
    host_panel.strict_power_off = true;
    host_panel.on_full = model_full;
    host_panel.before_scan = model_before;
    host_panel.after_scan = model_after;
    frame = screen_panel();
    set_config(DISPLAY_DITHERED, DITHER_PULSES_DEFAULT, DITHER_PULSES_DEFAULT);
}
