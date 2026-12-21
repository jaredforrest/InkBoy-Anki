#ifndef INKBOY_FSRS_H
#define INKBOY_FSRS_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define FSRS_WEIGHT_COUNT 21

typedef struct {
    float stability;
    float difficulty;
} fsrs_memory_t;

extern const float fsrs6_default_weights[FSRS_WEIGHT_COUNT];

/* FSRS-6 memory model. elapsed_days is the Anki study-day delta. */
bool fsrs6_next(const float weights[FSRS_WEIGHT_COUNT], const fsrs_memory_t *previous,
                unsigned elapsed_days, unsigned rating, fsrs_memory_t *result);
bool fsrs6_interval(const float weights[FSRS_WEIGHT_COUNT], fsrs_memory_t state,
                    float retention, float *days);
#endif
