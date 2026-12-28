#include "gray_settings_ui.h"
#include "display_config.h"
#include "display_preset.h"
#include "fast_display.h"
#include "gb_emulator.h"
#include "gb_video.h"
#include "gray_adaptive.h"
#include "gray_config.h"
#include "gray_motion.h"
#include "gray_profile.h"
#include "input.h"
#include "menu.h"
#include "screen.h"
#include "screen_draw.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include <inttypes.h>
#include <stdio.h>
#include <string.h>

static const char *TAG = "player";
extern gray_profile_t gray_profile_current(void);
extern void gray_adaptive_settings(void);
extern void gray_adaptive_route_settings(unsigned route);

typedef struct {
    uint8_t *panel, *packed;
    gb_video_t *video;
    uint8_t held;
    bool stopped, old_stopped;
    unsigned old_state;
    int64_t elapsed, next_image, last_tick;
} transition_t;

static bool restart_after_clean(transition_t *test) {
    /* Explicit manual cleaning restarts the sweep from its known seed. */
    test->elapsed = 0;
    test->next_image = 0;
    screen_draw_gray_motion_labels(test->panel, 0, test->stopped);
    gray_motion_render(test->packed, 0);
    (void)gb_video_prepare_gray(test->video, test->packed, test->panel);
    fast_display_set_gray_game(test->packed);
    esp_err_t error = screen_clean();
    if (error) {
        screen_fail();
        return false;
    }
    test->old_state = 0;
    test->old_stopped = test->stopped;
    test->last_tick = esp_timer_get_time();
    ESP_LOGI(TAG, "PLAYER_GRAY_TEST_CLEAN,updates,%u", screen_updates());
    return true;
}

static bool draw_transition(transition_t *test, int64_t now) {
    bool changed = false;
    if (now >= test->next_image) {
        unsigned state = gray_motion_state(test->elapsed);
        unsigned x = gray_motion_x(test->elapsed);
        bool labels = state != test->old_state || test->stopped != test->old_stopped;
        if (labels)
            screen_draw_gray_motion_labels(test->panel, state, test->stopped);
        gray_motion_render(test->packed, x);
        changed = gb_video_prepare_gray(test->video, test->packed, test->panel) != 0 || labels;
        test->old_state = state;
        test->old_stopped = test->stopped;
        ESP_LOGI(TAG,
                 "PLAYER_GRAY_TEST_FRAME,time_us,%" PRId64 ",elapsed_us,%" PRId64
                 ",x,%u,state,%u,paused,%u",
                 now, test->elapsed, x, state, test->stopped);
        test->next_image = fast_display_next_image(test->next_image, now);
    }
    return !(changed || screen_pending()) || screen_present(changed);
}

static bool run_transition(transition_t *test, unsigned *reason) {
    while (!screen_failed()) {
        if (screen_lifetime_reached()) {
            *reason = 1;
            break;
        }
        screen_wait_slot(test->next_image);
        int64_t now = esp_timer_get_time();
        if (!test->stopped)
            test->elapsed += now - test->last_tick;
        test->last_tick = now;
        unsigned boot = input_hardware_event();
        uint8_t raw = input_buttons(), pressed = raw & (uint8_t)~test->held;
        test->held = raw;
        if (boot >= INPUT_BACK || (pressed & GB_BTN_B))
            break;
        if (boot == INPUT_SELECT || (pressed & GB_BTN_A))
            test->stopped = !test->stopped;
        if (boot == INPUT_NEXT || (pressed & GB_BTN_START)) {
            test->elapsed = 0;
            test->next_image = 0;
        }
        if (pressed & GB_BTN_SELECT) {
            if (!restart_after_clean(test))
                return false;
        } else if (!draw_transition(test, now)) {
            return false;
        }
    }
    return true;
}

/* Every entry starts a fresh display context and full reference.
 * No ROM or emulator work: the paused game/save state is left untouched. */
void gray_settings_ui_transition_test(void) {
    uint8_t *const panel = screen_panel(), *const packed = screen_packed_image();
    gb_video_t *const video = screen_video();
    if (!screen_close())
        return;
    const UBaseType_t priority = uxTaskPriorityGet(NULL);
    screen_set_gray_source(packed);
    vTaskPrioritySet(NULL, 20);
    input_wait_release();
    input_clear_events();
    transition_t test = {.panel = panel, .packed = packed, .video = video, .held = input_buttons()};
    unsigned reason = 0;
    memset(video, 0, sizeof(*video));
    screen_draw_gray_motion_labels(panel, 0, false);
    gray_motion_render(packed, 0);
    (void)gb_video_prepare_gray(video, packed, panel);
    bool ok = screen_present(true);
    test.last_tick = esp_timer_get_time();
    const gray_profile_t profile = gray_profile_current();
    ESP_LOGI(TAG,
             "PLAYER_GRAY_TEST_BEGIN,mode,%u,travel_us,%lld,retarget_percent,%u,scan_policy,%u",
             display_config_get().mode, (long long)GRAY_MOTION_TRAVEL_US,
             gray_retarget_percent(&profile.tuning), profile.tuning.scan_policy);
    if (ok)
        ok = run_transition(&test, &reason);
    fast_display_set_gray_game(NULL);
    screen_set_gray_source(NULL);
    vTaskPrioritySet(NULL, priority);
    if (!ok || screen_failed())
        (void)screen_close();
    ESP_LOGI(TAG, "PLAYER_GRAY_TEST_END,reason,%u,error,%u", reason, !ok || screen_failed());
}
