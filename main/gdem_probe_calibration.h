/* GDEM probe only. All patches go through the gameplay grayscale planner. */
#include "gray_config.h"
#include <stdlib.h>

enum { K = 0, D = 1, L = 2, W = 3 };
static uint8_t calibration_pixels[GB_PACKED_BYTES];
static unsigned calibration_vcom = 4; /* Driver factory VCOM is choice 4. */
#include "gdem_patches_impl.h"
#include "gdem_settings_impl.h"
#include "gdem_stages_impl.h"
static void calibration_command(bool matched) {
    char input[96] = {0};
    unsigned len = 0;
    say(matched ? "\r\nMATCH_INPUT: BD BL WD WL DL LD HOLD 0 [DKD LWL DWD LKL] (decimal)\r\n"
                : "\r\nCAL_INPUT: BD BL WD WL DL LD HOLD SPAN (decimal)\r\n");
    while (len < sizeof input - 1) {
        uint8_t c;
        if (!usb_serial_jtag_read_bytes(&c, 1, pdMS_TO_TICKS(10000)))
            return;
        if (c == '\n' || c == '\r') {
            if (len)
                break;
        } else
            input[len++] = c;
    }
    calibration_args_t settings = {0};
    if (len == sizeof input - 1 || !parse_calibration(input, &settings, matched)) {
        say("\r\nCAL_INVALID\r\n");
        return;
    }
    gray_config_t base = display_preset_default(DISPLAY_GRAYSCALE)->gray.tuning;
    gray_adaptive_t adaptive = GRAY_ADAPTIVE_DEFAULT;
    esp_err_t error = configure_calibration(&base, &adaptive, &settings, matched);
    uint8_t *panel = screen_panel();
    memset(panel, 0, SSD1681_FRAME_BYTES);
    memset(screen_video(), 0, sizeof(gb_video_t));
    memset(calibration_pixels, 0xff, sizeof calibration_pixels);
    fast_display_set_gray_game(calibration_pixels);
    ssd1681_handle_t d = NULL;
    const int64_t deadline = esp_timer_get_time() + 120000000;
    if (!error)
        error = ssd1681_create(NULL, &d);
    if (!error)
        error = ssd1681_enable_continuous_play(d);
    if (!error)
        error = ssd1681_power_on(d);
    if (!error)
        error = fast_display_full(d, panel, DISPLAY_GRAYSCALE);
    report_calibration(&settings, &adaptive, matched);
    if (!error) {
        error = matched ? run_matched(d, panel, deadline)
                        : run_columns(d, panel, deadline, &base, &settings);
    }
    char line[160];
    /* Do not full-refresh: it would destroy the settled grayscale result. */
    const esp_err_t off = ssd1681_destroy(d);
    fast_display_set_gray_game(NULL);
    if (matched)
        (void)fast_display_set_gray_adaptive(&(gray_adaptive_t)GRAY_ADAPTIVE_DEFAULT);
    (void)fast_display_set_gray_config(&(gray_config_t)GRAY_CONFIG_DEFAULT);
    (void)fast_display_set_gray_holds(GRAY_HOLDS_DEFAULT);
    snprintf(line, sizeof line, "\r\nCAL_DONE error=%d off=%d\r\n", error, off);
    say(line);
}

static esp_err_t white_columns(ssd1681_handle_t d, uint8_t *panel, int64_t deadline,
                               gray_config_t config) {
    esp_err_t error;
    static const uint8_t before[4] = {K, D, L, W};
    for (unsigned y = 0; y < 144; ++y)
        for (unsigned x = 0; x < 160; ++x)
            calibration_put(x, y, before[y / 36]);
    config.dose[K][W] = 12;
    (void)fast_display_set_gray_config(&config);
    error = calibration_settle(d, panel, "sources", deadline);
    for (unsigned y = 108; y < 144; ++y)
        for (unsigned x = 0; x < 160; ++x)
            calibration_put(x, y, K);
    if (!error)
        error = calibration_settle(d, panel, "w_to_k", deadline);
    for (unsigned col = 0; col < 8 && !error; ++col) {
        config.dose[K][W] = config.dose[D][W] = config.dose[L][W] = 5 + col;
        (void)fast_display_set_gray_config(&config);
        for (unsigned y = 0; y < 144; ++y)
            for (unsigned x = col * 20; x < col * 20 + 20; ++x)
                calibration_put(x, y, W);
        error = calibration_settle(d, panel, "white", deadline);
    }
    return error;
}
/* Eight columns, 5..12 pulses to white. Rows reach white from K, from D, from L, and from W by way
 * of K. */
static void calibration_whites(bool blank) {
    uint8_t *panel = screen_panel();
    memset(panel, 0xff, SSD1681_FRAME_BYTES);
    memset(screen_video(), 0, sizeof(gb_video_t));
    const display_preset_t *preset = display_preset_default(DISPLAY_GRAYSCALE);
    gray_config_t config = preset->gray.tuning;
    (void)fast_display_set_gray_config(&config);
    (void)fast_display_set_gray_holds(gray_profile_holds(&preset->gray));
    (void)fast_display_set_gray_adaptive(&(gray_adaptive_t){0});
    memset(calibration_pixels, 0xff, sizeof calibration_pixels);
    fast_display_set_gray_game(blank ? NULL : calibration_pixels);
    if (!blank)
        gb_video_prepare_gray(screen_video(), calibration_pixels, panel);
    ssd1681_handle_t d = NULL;
    const int64_t deadline = esp_timer_get_time() + 60000000;
    esp_err_t error = ssd1681_create(NULL, &d);
    if (!error)
        error = ssd1681_enable_continuous_play(d);
    if (!error)
        error = ssd1681_power_on(d);
    if (!error)
        error = fast_display_full(d, panel, DISPLAY_GRAYSCALE);
    if (!blank && !error) {
        error = white_columns(d, panel, deadline, config);
    }
    const esp_err_t off = ssd1681_destroy(d);
    fast_display_set_gray_game(NULL);
    char line[80];
    snprintf(line, sizeof line, "\r\nRUN DONE whites error=%d off=%d\r\n", error, off);
    say(line);
}
