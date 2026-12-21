/* Model equations adapted from Open Spaced Repetition fsrs-rs (BSD-3-Clause).
 * See FSRS-LICENSE.txt. */
#include "fsrs.h"
#include <math.h>

#define MIN_STABILITY 0.0001f
#define MAX_STABILITY 36500.0f

const float fsrs6_default_weights[FSRS_WEIGHT_COUNT] = {
    .212f, 1.2931f, 2.3065f, 8.2956f, 6.4133f, .8334f, 3.0194f,
    .001f, 1.8722f, .1666f, .796f, 1.4835f, .0614f, .2629f,
    1.6483f, .6014f, 1.8729f, .5425f, .0912f, .0658f, .1542f,
};

static float clamp(float value, float low, float high)
{
    return fminf(fmaxf(value, low), high);
}

static bool weights_valid(const float *weights)
{
    if (!weights || weights[20] <= 0) return false;
    for (unsigned i = 0; i < FSRS_WEIGHT_COUNT; i++)
        if (!isfinite(weights[i])) return false;
    return true;
}

static float initial_difficulty(const float *w, unsigned rating)
{
    return w[4] - expf(w[5] * (float)(rating - 1)) + 1.0f;
}

bool fsrs6_next(const float w[FSRS_WEIGHT_COUNT], const fsrs_memory_t *previous,
                unsigned elapsed_days, unsigned rating, fsrs_memory_t *result)
{
    if (!result || rating < 1 || rating > 4 || !weights_valid(w)) return false;
    float stability, difficulty;
    if (!previous) {
        stability = w[rating - 1];
        difficulty = initial_difficulty(w, rating);
    } else {
        if (!isfinite(previous->stability) || !isfinite(previous->difficulty) ||
            previous->stability <= 0) return false;
        float s = clamp(previous->stability, MIN_STABILITY, MAX_STABILITY);
        float d = clamp(previous->difficulty, 1, 10);
        float decay = -w[20];
        float factor = powf(.9f, 1.0f / decay) - 1.0f;
        float r = powf(1.0f + factor * (float)elapsed_days / s, decay);
        if (!elapsed_days) {
            float multiplier = expf(w[17] * ((float)rating - 3.0f + w[18])) * powf(s, -w[19]);
            stability = s * (rating >= 2 ? fmaxf(1, multiplier) : multiplier);
        } else if (rating == 1) {
            float failed = w[11] * powf(d, -w[12]) * (powf(s + 1, w[13]) - 1) * expf((1 - r) * w[14]);
            stability = fminf(failed, s / expf(w[17] * w[18]));
        } else {
            float hard = rating == 2 ? w[15] : 1;
            float easy = rating == 4 ? w[16] : 1;
            stability = s * (expf(w[8]) * (11 - d) * powf(s, -w[9]) *
                             expm1f((1 - r) * w[10]) * hard * easy + 1);
        }
        float delta = -w[6] * ((float)rating - 3);
        float next = d + ((10 - d) / 9) * delta;
        difficulty = w[7] * initial_difficulty(w, 4) + (1 - w[7]) * next;
    }
    if (!isfinite(stability) || !isfinite(difficulty)) return false;
    *result = (fsrs_memory_t){clamp(stability, MIN_STABILITY, MAX_STABILITY), clamp(difficulty, 1, 10)};
    return true;
}

bool fsrs6_interval(const float w[FSRS_WEIGHT_COUNT], fsrs_memory_t state, float retention, float *days)
{
    if (!days || !weights_valid(w) || !isfinite(retention) || retention <= 0 || retention >= 1 ||
        !isfinite(state.stability) || state.stability <= 0) return false;
    float decay = -w[20];
    float factor = powf(.9f, 1.0f / decay) - 1;
    float interval = (clamp(state.stability, MIN_STABILITY, MAX_STABILITY) / factor) *
                     (powf(retention, 1.0f / decay) - 1);
    if (!isfinite(interval)) return false;
    *days = clamp(interval, 0, MAX_STABILITY);
    return true;
}
