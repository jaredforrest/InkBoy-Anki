#ifndef INKBOY_STUDY_SESSION_H
#define INKBOY_STUDY_SESSION_H
#include "collection.h"
#include "deck_config.h"
#include "study_time.h"
#include <cJSON.h>

typedef struct {
    sqlite3 *db;
    cJSON *pending;
    anki_schedule_time_t time;
    int offset_minutes_west;
} anki_study_session_t;

int anki_study_open(anki_study_session_t *session, const char *snapshot, const char *journal,
                   int64_t now, int offset_minutes_west);
void anki_study_close(anki_study_session_t *session);
/* SQLITE_NOTFOUND means the chosen decks have no eligible cards. */
int anki_study_next(anki_study_session_t *session, const char *deck_filter,
                    anki_card_t *card, anki_deck_config_t *config);
bool anki_study_grade(anki_study_session_t *session, const char *journal, anki_card_t *card,
                      const anki_deck_config_t *config, int64_t review_id, unsigned rating, uint32_t duration);
#endif
