#include "study_time.h"
#include <stdio.h>
#include <stdlib.h>
#include <errno.h>
#include <string.h>

#define DAY INT64_C(86400)

static int64_t floor_div(int64_t n, int64_t d)
{
    return n / d - (n % d < 0);
}
static bool read_integer(sqlite3 *db, const char *key, int *value, bool *found)
{
    sqlite3_stmt *stmt = NULL;
    int status = sqlite3_prepare_v2(db, "select cast(val as text) from config where key=?", -1, &stmt, NULL);
    if (status == SQLITE_OK) status = sqlite3_bind_text(stmt, 1, key, -1, SQLITE_STATIC);
    if (status == SQLITE_OK) status = sqlite3_step(stmt);
    *found = status == SQLITE_ROW;
    if (status == SQLITE_ROW) {
        const unsigned char *text = sqlite3_column_text(stmt, 0);
        char *end;
        errno = 0;
        long number = text ? strtol((const char *)text, &end, 10) : 0;
        if (!text || errno || end == (const char *)text || *end || number < -2000 || number > 2000) status = SQLITE_MISMATCH;
        else { *value = (int)number; status = SQLITE_OK; }
    } else if (status == SQLITE_DONE) status = SQLITE_OK;
    sqlite3_finalize(stmt);
    return status == SQLITE_OK;
}
bool anki_study_time(sqlite3 *db, int64_t now, int offset_minutes_west,
                     int64_t last_review, anki_schedule_time_t *output)
{
    if (!db || !output || now < INT64_C(1577836800) || now > INT64_C(4102444800) ||
        offset_minutes_west < -1380 || offset_minutes_west > 1380) return false;
    sqlite3_stmt *stmt = NULL;
    int status = sqlite3_prepare_v2(db, "select crt from col", -1, &stmt, NULL);
    if (status == SQLITE_OK) status = sqlite3_step(stmt);
    int64_t creation = status == SQLITE_ROW ? sqlite3_column_int64(stmt, 0) : 0;
    sqlite3_finalize(stmt);
    if (creation <= 0 || creation > now) return false;
    bool rollover_found, creation_found;
    int rollover = 4, creation_offset = offset_minutes_west;
    if (!read_integer(db, "rollover", &rollover, &rollover_found) || rollover < 0 || rollover > 23 ||
        !read_integer(db, "creationOffset", &creation_offset, &creation_found)) return false;
    int64_t local = now - (int64_t)offset_minutes_west * 60;
    int64_t current_day = floor_div(local, DAY);
    int64_t rollover_at = current_day * DAY + rollover * 3600;
    bool passed = local >= rollover_at;
    int64_t next, today;
    if (!rollover_found) {
        today = (now - creation) / DAY;
        next = creation + (today + 1) * DAY;
    } else if (!creation_found) {
        int64_t first_local = creation - (int64_t)offset_minutes_west * 60;
        int64_t first_rollover = floor_div(first_local, DAY) * DAY + rollover * 3600;
        today = (local - first_rollover) / DAY;
        next = rollover_at + (passed ? DAY : 0) + (int64_t)offset_minutes_west * 60;
    } else {
        int64_t first_day = floor_div(creation - (int64_t)creation_offset * 60, DAY);
        today = current_day - first_day - !passed;
        next = rollover_at + (passed ? DAY : 0) + (int64_t)offset_minutes_west * 60;
    }
    if (today < 0) today = 0;
    if (next <= now || next - now > DAY) return false;
    uint32_t elapsed = last_review > 0 && next > last_review ? (uint32_t)((next - last_review) / DAY) : 0;
    *output = (anki_schedule_time_t){now, (uint32_t)today, (uint32_t)(next - now), elapsed};
    return true;
}
