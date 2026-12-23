#pragma once
#include "gray_plan.h"

/* Policy and counters are copied to internal task memory for the pixel walk; read/modify/write
 * on the PSRAM planner's bitfields is too slow on dense updates. */
typedef struct {
    gray_config_t config;
    gray_adaptive_t adaptive;
    bool adaptive_configured, weak_enabled;
    unsigned origin_targets; /* bit t: a settled retarget to shade t records its origin */
    /* budget[1] is budget[0] already rescaled for an interrupted transition. */
    uint8_t budget[2][193][4], scaled[GRAY_ROUTES+1][GRAY_DOSE_MAX+1];
} target_policy_t;

typedef struct {
    int pending_delta;
    unsigned returns, reversals, active_count;
} parallel_result_t;

typedef struct {
    gray_plan_t *plan;
    const uint8_t *binary, *game;
    const uint8_t *follow_black_in, *follow_white_in;
    uint8_t *black_out, *white_out, *follow_black_out, *follow_white_out;
    const uint8_t *black_in, *white_in;
    unsigned hold_mask;
    bool do_target, do_masks, do_complete;
} parallel_job_t;
