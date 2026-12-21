#ifndef INKBOY_STUDY_TIME_H
#define INKBOY_STUDY_TIME_H
#include "scheduler.h"
#include <sqlite3.h>

/* offset_minutes_west is the device's current local UTC offset, including DST. */
bool anki_study_time(sqlite3 *db, int64_t now, int offset_minutes_west,
                     int64_t last_review, anki_schedule_time_t *output);
#endif
