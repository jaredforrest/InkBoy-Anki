#include "scheduler.h"
#include <math.h>
#include <string.h>

#define DAY_SECONDS 86400u

static uint32_t min_u32(uint32_t a, uint32_t b) { return a < b ? a : b; }
static uint32_t max_u32(uint32_t a, uint32_t b) { return a > b ? a : b; }

void anki_schedule_defaults(anki_schedule_config_t *config)
{
    memset(config, 0, sizeof(*config));
    memcpy(config->weights, fsrs6_default_weights, sizeof(config->weights));
    config->desired_retention = .9f;
    config->maximum_interval = 36500;
    config->learning_steps[0] = 60;
    config->learning_steps[1] = 600;
    config->learning_count = 2;
    config->relearning_steps[0] = 600;
    config->relearning_count = 1;
    config->leech_threshold = 8;
    config->allow_short_term = true;
    config->fsrs_enabled = true;
    config->initial_ease = 2.5f;
    config->hard_multiplier = 1.2f;
    config->easy_multiplier = 1.3f;
    config->lapse_multiplier = 0.0f;
    config->interval_multiplier = 1.0f;
    config->graduating_good = 1;
    config->graduating_easy = 4;
    config->minimum_lapse_interval = 1;
    config->leech_suspend = false;
}

static uint32_t rounded_days(float interval, uint32_t minimum, uint32_t maximum)
{
    return min_u32(maximum, max_u32(minimum, max_u32(1, (uint32_t)roundf(interval))));
}

static unsigned step_index(unsigned total, unsigned remaining)
{
    if (!total) return 0;
    remaining %= 1000;
    return remaining >= total ? 0 : min_u32(total - remaining, total - 1);
}

static uint32_t hard_step(const uint32_t *steps, unsigned count, unsigned index)
{
    if (index) return steps[index];
    uint32_t delay = count > 1 ? (steps[0] + steps[1]) / 2 : steps[0] + min_u32(steps[0] / 2, DAY_SECONDS);
    return delay > DAY_SECONDS ? (uint32_t)roundf((float)delay / DAY_SECONDS) * DAY_SECONDS : delay;
}

static int32_t learning_interval(const anki_schedule_time_t *time, uint32_t seconds)
{
    if (seconds < time->seconds_until_rollover) return -(int32_t)seconds;
    return (int32_t)((seconds - time->seconds_until_rollover) / DAY_SECONDS + 1);
}

static void schedule_learning(anki_review_result_t *result, const anki_schedule_time_t *time,
                              bool relearn, uint32_t seconds, uint32_t remaining)
{
    result->card.type = relearn ? 3 : 1;
    result->card.remaining = remaining;
    result->interval = learning_interval(time, seconds);
    result->delay_seconds = seconds;
    if (result->interval < 0) {
        result->card.queue = 1;
        result->card.due = time->now + seconds;
    } else {
        result->card.queue = 3;
        result->card.due = time->today + (uint32_t)result->interval;
    }
}

static void schedule_days(anki_review_result_t *result, const anki_schedule_time_t *time, uint32_t days)
{
    result->card.type = 2;
    result->card.queue = 2;
    result->card.interval = days;
    result->card.due = time->today + days;
    result->card.remaining = 0;
    result->interval = (int32_t)days;
    result->delay_seconds = 0;
}

bool anki_schedule_review(const anki_schedule_config_t *config, const anki_scheduled_card_t *card,
                          const anki_schedule_time_t *time, unsigned rating, anki_review_result_t *result)
{
    if (!config || !card || !time || !result || rating < 1 || rating > 4 ||
        card->type < 0 || card->type > 3 || card->queue < 0 || card->queue > 3 ||
        !config->maximum_interval || config->maximum_interval > 36500 ||
        config->learning_count > ANKI_MAX_STEPS || config->relearning_count > ANKI_MAX_STEPS ||
        !time->seconds_until_rollover || time->seconds_until_rollover > DAY_SECONDS ||
        time->now < 0 || (config->fsrs_enabled && card->type != 0 && !card->has_memory)) return false;
    for (unsigned i = 0; i < config->learning_count; i++)
        if (!config->learning_steps[i] || config->learning_steps[i] > 365u * DAY_SECONDS) return false;
    for (unsigned i = 0; i < config->relearning_count; i++)
        if (!config->relearning_steps[i] || config->relearning_steps[i] > 365u * DAY_SECONDS) return false;
    memset(result, 0, sizeof(*result));
    result->card = *card;
    result->card.reps++;
    result->card.has_memory = config->fsrs_enabled;
    fsrs_memory_t memories[4];
    float intervals[4];
    if (config->fsrs_enabled) for (unsigned i = 0; i < 4; i++) {
        if (!fsrs6_next(config->weights, card->has_memory ? &card->memory : NULL,
                        time->elapsed_days, i + 1, &memories[i]) ||
            !fsrs6_interval(config->weights, memories[i], config->desired_retention, &intervals[i])) return false;
    }
    if (config->fsrs_enabled) {
        result->card.memory = memories[rating - 1];
        /* Anki stores FSRS difficulty as 100..1100 in revlog. */
        result->factor = (unsigned)roundf((result->card.memory.difficulty - 1.0f) * 1000.0f / 9.0f + 100.0f);
    } else {
        memset(&result->card.memory, 0, sizeof(result->card.memory));
        float current = (float)max_u32(card->interval, 1);
        float elapsed = (float)time->elapsed_days;
        float late = fmaxf(0, elapsed - current);
        float ease = card->ease / 1000.0f;
        if (card->type == 3) {
            intervals[0] = intervals[1] = intervals[2] = current;
            intervals[3] = current + 1;
        } else if (card->type == 2) {
            intervals[0] = fmaxf(config->minimum_lapse_interval, current * config->lapse_multiplier);
            intervals[1] = current * config->hard_multiplier * config->interval_multiplier;
            intervals[2] = (current + late / 2) * ease * config->interval_multiplier;
            intervals[3] = (current + late) * ease * config->easy_multiplier * config->interval_multiplier;
        } else {
            intervals[0] = intervals[1] = intervals[2] = config->graduating_good;
            intervals[3] = config->graduating_easy;
        }
        result->factor = card->ease;
    }
    uint32_t days = rounded_days(intervals[rating - 1], 1, config->maximum_interval);
    if (card->type == 2) {
        result->review_kind = time->elapsed_days < card->interval ? 3 : 1;
        result->last_interval = (int32_t)card->interval;
        if (rating >= 2) {
            uint32_t hard = rounded_days(intervals[1], !config->fsrs_enabled && config->hard_multiplier > 1 ? card->interval + 1 : 1, config->maximum_interval);
            uint32_t good = rounded_days(intervals[2], !config->fsrs_enabled && config->hard_multiplier <= 1 ? card->interval + 1 : hard + 1, config->maximum_interval);
            days = rating == 2 ? hard : rating == 3 ? good : rounded_days(intervals[3], good + 1, config->maximum_interval);
            if (rating == 2) result->card.ease = max_u32(1300, card->ease >= 150 ? card->ease - 150 : 0);
            if (rating == 4) result->card.ease += 150;
            schedule_days(result, time, days);
            if (!config->fsrs_enabled) result->factor = result->card.ease;
            return true;
        }
        result->card.lapses++;
        result->card.ease = max_u32(1300, card->ease >= 200 ? card->ease - 200 : 0);
        unsigned threshold = config->leech_threshold;
        result->leech = threshold && result->card.lapses >= threshold &&
                        (result->card.lapses - threshold) % ((threshold + 1) / 2) == 0;
        result->card.interval = days;
    }
    bool relearn = card->type >= 2;
    const uint32_t *steps = relearn ? config->relearning_steps : config->learning_steps;
    unsigned count = relearn ? config->relearning_count : config->learning_count;
    unsigned remaining = card->type == 0 || card->type == 2 ? count : card->remaining;
    unsigned index = step_index(count, remaining);
    if (card->type != 2) {
        result->review_kind = relearn ? 2 : 0;
        result->last_interval = card->type == 0 ? 0 : count ? learning_interval(time, steps[index]) : 0;
    }
    uint32_t delay = 0;
    if (count && rating == 1) { delay = steps[0]; remaining = count; }
    else if (count && rating == 2) { delay = hard_step(steps, count, index); }
    else if (count && rating == 3 && index + 1 < count) { delay = steps[index + 1]; remaining = count - index - 1; }
    else if (!count && rating != 4 && config->fsrs_enabled && config->allow_short_term && intervals[rating - 1] < .5f) {
        delay = max_u32(1, (uint32_t)(intervals[rating - 1] * DAY_SECONDS));
        remaining = 0;
    }
    if (delay) {
        if (relearn && rating == 1) result->card.interval = days;
        schedule_learning(result, time, relearn, delay, remaining);
    } else {
        if (rating == 4 && card->type != 2) {
            uint32_t good = rounded_days(intervals[2], 1, config->maximum_interval);
            days = rounded_days(intervals[3], good + 1, config->maximum_interval);
        }
        if (!relearn) result->card.ease = (uint32_t)roundf(config->initial_ease * 1000);
        schedule_days(result, time, days);
    }
    if (!config->fsrs_enabled) result->factor = result->card.ease;
    if (result->leech && config->leech_suspend) result->card.queue = -1;
    return true;
}
