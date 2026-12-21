#ifndef INKBOY_SCHEDULER_H
#define INKBOY_SCHEDULER_H
#include "fsrs.h"
#include <stdint.h>

#define ANKI_MAX_STEPS 32

typedef struct {
    float weights[FSRS_WEIGHT_COUNT];
    float desired_retention;
    uint32_t maximum_interval;
    uint32_t learning_steps[ANKI_MAX_STEPS], relearning_steps[ANKI_MAX_STEPS];
    unsigned learning_count, relearning_count;
    uint32_t leech_threshold;
    bool allow_short_term;
    bool fsrs_enabled;
    float initial_ease, hard_multiplier, easy_multiplier, lapse_multiplier, interval_multiplier;
    uint32_t graduating_good, graduating_easy, minimum_lapse_interval;
    bool leech_suspend;
} anki_schedule_config_t;

typedef struct {
    int type, queue;
    int64_t due;
    uint32_t interval, ease, reps, lapses, remaining;
    bool has_memory;
    fsrs_memory_t memory;
} anki_scheduled_card_t;

typedef struct {
    int64_t now;
    uint32_t today, seconds_until_rollover, elapsed_days;
} anki_schedule_time_t;

typedef struct {
    anki_scheduled_card_t card;
    int32_t interval, last_interval;
    unsigned review_kind, factor;
    uint32_t delay_seconds;
    bool leech;
} anki_review_result_t;

void anki_schedule_defaults(anki_schedule_config_t *config);
bool anki_schedule_review(const anki_schedule_config_t *config, const anki_scheduled_card_t *card,
                          const anki_schedule_time_t *time, unsigned rating, anki_review_result_t *result);
#endif
