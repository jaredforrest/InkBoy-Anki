/* Upstream grayscale fixture, exercised through the Rust implementation. */
#include "fast_display.h"
#include "drive_counters.h"
#include "gray_plan.h"
#include "esp_heap_caps.h"
#include <string.h>
extern ssd1681_handle_t inkboy_test_display_owner(void);
extern drive_counters_t *inkboy_test_display_counters(void);
extern gray_plan_t *inkboy_test_display_gray(void);
extern bool inkboy_test_display_hold_pending(void);
extern void inkboy_test_display_set_prepared(int64_t cost);
extern int64_t inkboy_test_display_cost(void);
extern int64_t inkboy_test_display_last_start(void);
extern unsigned inkboy_test_display_strength(void);
#define owner (inkboy_test_display_owner())
#define drive_counters (inkboy_test_display_counters())
#define gray_plan (inkboy_test_display_gray())
#define hold_end_pending (inkboy_test_display_hold_pending())
#define scan_cost_us (inkboy_test_display_cost())
#define last_start (inkboy_test_display_last_start())
#define gray_applied_strength (inkboy_test_display_strength())
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include "gray_plan.h"
#include "host_fakes.h"
#include "host_panel.h"

#define TEST_ADAPTIVE {0, 0, {-1, 0, 0, 0, 0, 0}, {150, 0, 0, 0, 0, 0}}
#define TEST_TUNING {1, {{0, 4, 8, 12}, {8, 0, 4, 12}, {8, 2, 0, 12}, {12, 3, 2, 0}}, 2, 0}
static uint8_t binary[5000], game[5760], bm[5000], wm[5000];
static gray_plan_t plan;
static void one_target(unsigned target) {
    memset(game, (3 - target) * 85, sizeof(game));
    gray_plan_target(&plan, binary, game);
}
static void deliver(void) {
    gray_plan_masks(&plan, bm, wm);
    uint8_t b2[5000], w2[5000];
    assert(gray_plan_prepare(&plan, binary, game, b2, w2) == plan.pending);
    assert(!memcmp(bm, b2, 5000) && !memcmp(wm, w2, 5000));
    gray_plan_complete(&plan, bm, wm);
}
static const unsigned first = 28 * 200 + 20;
#include "gray_planning.h"
#include "gray_delivery.h"
#include "gray_pairs.h"
int main(void) {
    host_fakes_reset();
    host_panel_reset();
    host_panel.require_gray_frame_rate = true;
    {
        gray_config_t base = TEST_TUNING;
        gray_adaptive_t quiet = TEST_ADAPTIVE;
        assert(!fast_display_set_gray_config(&base) && !fast_display_set_gray_adaptive(&quiet));
        assert(!fast_display_set_gray_immediate(0) && !fast_display_set_gray_holds(GRAY_HOLD_ALL));
    }
    ssd1681_handle_t d = (ssd1681_handle_t)1;
    check_settled_doses();
    check_follow_masks();
    check_mixed_commit();
    check_interrupted_source();
    check_pixel_margins();
    check_reversal();
    check_runtime_gain();
    check_gray_overlay(d);
    check_live_tuning();
    check_failed_scan(d);
    check_scan_cadence(d);
    check_voltage(d);
    check_immediate_hold(d);
    check_pair_cadence(d);
    check_hold_failure(d);
    check_mixed_doses(d);
    check_second_failure(d);
    check_dithered_reset(d);
    puts("PASS: all 16 doses, partial retargets, HOLD margins/endings, gray/menu/full recovery, "
         "delivery faults, 30Hz scheduling and dithered isolation");
}
