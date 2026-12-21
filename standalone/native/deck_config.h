#ifndef INKBOY_DECK_CONFIG_H
#define INKBOY_DECK_CONFIG_H
#include "scheduler.h"
#include <sqlite3.h>

typedef struct {
    anki_schedule_config_t scheduler;
    uint32_t new_per_day, reviews_per_day;
    bool bury_new, bury_reviews, bury_learning;
    uint32_t cap_answer_seconds;
    int64_t config_id;
    uint32_t last_day_studied, new_studied, review_studied, milliseconds_studied;
} anki_deck_config_t;

int anki_deck_config_read(sqlite3 *db, int64_t deck_id, anki_deck_config_t *output);
#endif
