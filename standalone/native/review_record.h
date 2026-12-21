#ifndef INKBOY_REVIEW_RECORD_H
#define INKBOY_REVIEW_RECORD_H
#include "collection.h"
#include "scheduler.h"
#include <cJSON.h>

/* Journal format uses Anki's card and revlog wire tuples, with daily deck deltas. */
cJSON *anki_review_record(const anki_card_t *card, const anki_schedule_config_t *config,
                          const anki_schedule_time_t *time, int64_t review_id, unsigned rating,
                          uint32_t elapsed_ms);
bool anki_record_apply(const cJSON *record, anki_card_t *card);
#endif
