#include "study_session.h"
#include "card_layout.h"
#include "review_journal.h"
#include "review_record.h"
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <limits.h>

static bool number(const cJSON *item, int64_t *value)
{
    if (!cJSON_IsNumber(item) || !isfinite(item->valuedouble) || trunc(item->valuedouble) != item->valuedouble ||
        fabs(item->valuedouble) > 9007199254740991.0) return false;
    *value = (int64_t)item->valuedouble;
    return true;
}

static bool load_pending(void *opaque, const void *data, size_t length)
{
    anki_study_session_t *session = opaque;
    cJSON *record = cJSON_ParseWithLength(data, length);
    if (!cJSON_IsObject(record)) { cJSON_Delete(record); return false; }
    cJSON *revlog = cJSON_GetObjectItemCaseSensitive(record, "revlog");
    int64_t id;
    if (!cJSON_IsArray(revlog) || cJSON_GetArraySize(revlog) != 9 || !number(cJSON_GetArrayItem(revlog, 0), &id)) {
        cJSON_Delete(record); return false;
    }
    sqlite3_stmt *stmt = NULL;
    int status = sqlite3_prepare_v2(session->db, "select * from revlog where id=?", -1, &stmt, NULL);
    if (status == SQLITE_OK) status = sqlite3_bind_int64(stmt, 1, id);
    if (status == SQLITE_OK) status = sqlite3_step(stmt);
    bool ok = false;
    if (status == SQLITE_ROW) {
        ok = true;
        for (unsigned i = 0; i < 9; i++) {
            int64_t expected;
            if (i != 2 && (!number(cJSON_GetArrayItem(revlog, i), &expected) || expected != sqlite3_column_int64(stmt, i))) ok = false;
        }
        cJSON_Delete(record);
    } else if (status == SQLITE_DONE) {
        ok = cJSON_AddItemToArray(session->pending, record);
        if (!ok) cJSON_Delete(record);
    } else cJSON_Delete(record);
    sqlite3_finalize(stmt);
    return ok;
}

int anki_study_open(anki_study_session_t *session, const char *snapshot, const char *journal,
                   int64_t now, int offset_minutes_west)
{
    if (!session || !snapshot || !journal) return SQLITE_MISUSE;
    memset(session, 0, sizeof(*session));
    int status = anki_collection_open(snapshot, &session->db);
    if (status != SQLITE_OK) return status;
    /* Keep frequently accessed card/index pages in PSRAM during offline review. */
    status = sqlite3_exec(session->db, "pragma cache_size=-1024", NULL, NULL, NULL);
    if (status != SQLITE_OK) { anki_study_close(session); return status; }
    session->offset_minutes_west = offset_minutes_west;
    session->pending = cJSON_CreateArray();
    uint64_t valid;
    sqlite3_stmt *stmt = NULL;
    bool clock_ok = sqlite3_prepare_v2(session->db, "select mod from col", -1, &stmt, NULL) == SQLITE_OK &&
                    sqlite3_step(stmt) == SQLITE_ROW && sqlite3_column_int64(stmt, 0) / 1000 <= now + 180;
    sqlite3_finalize(stmt);
    if (!session->pending || !clock_ok || !anki_study_time(session->db, now, offset_minutes_west, 0, &session->time) ||
        anki_journal_recover_tail(journal) != ANKI_JOURNAL_OK ||
        anki_journal_scan(journal, load_pending, session, &valid) != ANKI_JOURNAL_OK) {
        anki_study_close(session);
        return SQLITE_CORRUPT;
    }
    return SQLITE_OK;
}
void anki_study_close(anki_study_session_t *session)
{
    if (!session) return;
    cJSON_Delete(session->pending);
    if (session->db) sqlite3_close(session->db);
    memset(session, 0, sizeof(*session));
}

static const cJSON *latest_record(const anki_study_session_t *session, int64_t id)
{
    const cJSON *record, *latest = NULL;
    cJSON_ArrayForEach(record, session->pending) {
        const cJSON *row = cJSON_GetObjectItemCaseSensitive(record, "card");
        int64_t found;
        if (number(cJSON_GetArrayItem(row, 0), &found) && found == id) latest = record;
    }
    return latest;
}

typedef struct { int64_t id; anki_deck_config_t config; uint32_t new_count, review_count; } deck_state_t;
static bool deck_state(anki_study_session_t *session, int64_t id, deck_state_t *state)
{
    memset(state, 0, sizeof(*state));
    state->id = id;
    if (anki_deck_config_read(session->db, id, &state->config) != SQLITE_OK) return false;
    if (state->config.last_day_studied == session->time.today) {
        state->new_count = state->config.new_studied;
        state->review_count = state->config.review_studied;
    }
    const cJSON *record;
    cJSON_ArrayForEach(record, session->pending) {
        const cJSON *row = cJSON_GetObjectItemCaseSensitive(record, "card");
        int64_t deck, day, n, r;
        if (number(cJSON_GetArrayItem(row, 2), &deck) && deck == id &&
            number(cJSON_GetObjectItemCaseSensitive(record, "day"), &day) && day == session->time.today &&
            number(cJSON_GetObjectItemCaseSensitive(record, "new"), &n) && number(cJSON_GetObjectItemCaseSensitive(record, "review"), &r)) {
            state->new_count += (uint32_t)n; state->review_count += (uint32_t)r;
        }
    }
    return true;
}

int anki_study_next(anki_study_session_t *session, const char *deck_filter, anki_card_t *card, anki_deck_config_t *config)
{
    if (!session || !session->db || !card || !config) return SQLITE_MISUSE;
    sqlite3_stmt *stmt = NULL;
    const char *sql = "select c.id,c.did,c.queue,c.due from cards c join decks d on d.id=c.did "
        "where c.queue between 0 and 3 and c.odid=0 "
        "and (?='' or d.name COLLATE BINARY=? or instr(d.name,?||char(31))=1) order by c.did,c.due,c.id";
    int status = sqlite3_prepare_v2(session->db, sql, -1, &stmt, NULL);
    if (status != SQLITE_OK) return status;
    const char *filter = deck_filter ? deck_filter : "";
    status = sqlite3_bind_text(stmt, 1, filter, -1, SQLITE_STATIC);
    if (status == SQLITE_OK) status = sqlite3_bind_text(stmt, 2, filter, -1, SQLITE_STATIC);
    if (status == SQLITE_OK) status = sqlite3_bind_text(stmt, 3, filter, -1, SQLITE_STATIC);
    deck_state_t state = {0};
    int best_priority = INT_MAX;
    int64_t best_due = INT64_MAX, best_id = 0;
    if (status == SQLITE_OK) while ((status = sqlite3_step(stmt)) == SQLITE_ROW) {
        int64_t id = sqlite3_column_int64(stmt, 0), did = sqlite3_column_int64(stmt, 1);
        int queue = sqlite3_column_int(stmt, 2);
        int64_t due = sqlite3_column_int64(stmt, 3);
        if (did != state.id && !deck_state(session, did, &state)) { status = SQLITE_MISMATCH; break; }
        const cJSON *record = latest_record(session, id);
        if (record) {
            const cJSON *row = cJSON_GetObjectItemCaseSensitive(record, "card");
            int64_t q;
            if (!number(cJSON_GetArrayItem(row, 7), &q) || !number(cJSON_GetArrayItem(row, 8), &due)) { status = SQLITE_CORRUPT; break; }
            queue = (int)q;
        }
        int priority = INT_MAX;
        if (queue == 1 && due <= session->time.now) priority = 0;
        else if (queue == 3 && due <= session->time.today && state.review_count < state.config.reviews_per_day) priority = 1;
        else if (queue == 2 && due <= session->time.today && state.review_count < state.config.reviews_per_day) priority = 2;
        else if (queue == 0 && state.new_count < state.config.new_per_day && state.review_count < state.config.reviews_per_day) priority = 3;
        /* Allow learning ahead only after all currently due work is exhausted. */
        else if (queue == 1 && due <= session->time.now + 1200) priority = 4;
        if (priority < best_priority || (priority == best_priority && priority != INT_MAX && due < best_due)) {
            /* Resolve content only for a competitive candidate. Avoid reading
             * the collection's large note fields on every review lookup. */
            anki_card_t candidate;
            int read = anki_collection_card(session->db, id, &candidate);
            if (read != SQLITE_OK) { status = read; break; }
            bool supported = (candidate.layout[0] || candidate.ordinal == 0) &&
                inkboy_card_supported_layout(candidate.deck_name, candidate.fields, candidate.layout);
            anki_card_clear(&candidate);
            if (!supported) continue;
            best_priority = priority; best_due = due; best_id = id;
            *config = state.config;
        }
    }
    sqlite3_finalize(stmt);
    if (status != SQLITE_DONE) return status;
    if (!best_id) return SQLITE_NOTFOUND;
    status = anki_collection_card(session->db, best_id, card);
    if (status != SQLITE_OK) return status;
    const cJSON *record = latest_record(session, best_id);
    if (record && !anki_record_apply(record, card)) { anki_card_clear(card); return SQLITE_CORRUPT; }
    return SQLITE_OK;
}

/* For migrated reviews without persisted FSRS state, replay existing graded
 * history through the same memory model. Preserve the original card data. */
static bool recover_memory(anki_study_session_t *session, anki_card_t *card, const anki_schedule_config_t *config)
{
    if (!config->fsrs_enabled || card->type == 0) return true;
    cJSON *data = card->data && card->data[0] ? cJSON_Parse(card->data) : cJSON_CreateObject();
    if (!cJSON_IsObject(data)) { cJSON_Delete(data); return false; }
    bool present = cJSON_IsNumber(cJSON_GetObjectItemCaseSensitive(data, "s")) && cJSON_IsNumber(cJSON_GetObjectItemCaseSensitive(data, "d"));
    if (present) { cJSON_Delete(data); return true; }
    sqlite3_stmt *stmt = NULL;
    int status = sqlite3_prepare_v2(session->db, "select id,ease from revlog where cid=? and ease between 1 and 4 order by id", -1, &stmt, NULL);
    if (status == SQLITE_OK) status = sqlite3_bind_int64(stmt, 1, card->id);
    fsrs_memory_t memory = {0};
    bool have = false;
    uint32_t previous_day = 0;
    if (status == SQLITE_OK) while ((status = sqlite3_step(stmt)) == SQLITE_ROW) {
        int64_t stamp = sqlite3_column_int64(stmt, 0) / 1000;
        anki_schedule_time_t t;
        if (!anki_study_time(session->db, stamp, session->offset_minutes_west, 0, &t)) continue;
        unsigned days = have && t.today >= previous_day ? t.today - previous_day : 0;
        if (!fsrs6_next(config->weights, have ? &memory : NULL, days, sqlite3_column_int(stmt, 1), &memory)) { status = SQLITE_MISMATCH; break; }
        have = true; previous_day = t.today;
    }
    sqlite3_finalize(stmt);
    if (status != SQLITE_DONE) { cJSON_Delete(data); return false; }
    if (!have) {
        /* No usable review history: infer an initial memory state from the
           existing SM-2 interval/ease as Anki's FSRS migration does. */
        const float *w = config->weights;
        float decay = -w[20];
        float factor = powf(.9f, 1.0f / decay) - 1;
        memory.stability = fmaxf(.0001f, card->interval * factor / (powf(.9f, 1.0f / decay) - 1));
        float ease = card->factor ? card->factor / 1000.0f : 2.5f;
        float denominator = expf(w[8]) * powf(memory.stability, -w[9]) * expm1f(.1f * w[10]);
        memory.difficulty = fminf(10, fmaxf(1, 11 - (ease - 1) / denominator));
        if (!isfinite(memory.stability) || !isfinite(memory.difficulty)) { cJSON_Delete(data); return false; }
    }
    cJSON_DeleteItemFromObjectCaseSensitive(data, "s");
    cJSON_DeleteItemFromObjectCaseSensitive(data, "d");
    cJSON_AddNumberToObject(data, "s", memory.stability);
    cJSON_AddNumberToObject(data, "d", memory.difficulty);
    char *encoded = cJSON_PrintUnformatted(data);
    cJSON_Delete(data);
    if (!encoded) return false;
    free(card->data);
    card->data = encoded;
    return true;
}

bool anki_study_grade(anki_study_session_t *session, const char *journal, anki_card_t *card,
                      const anki_deck_config_t *config, int64_t review_id, unsigned rating, uint32_t duration)
{
    if (!session || !session->db || !journal || !card || !config) return false;
    if (!recover_memory(session, card, &config->scheduler)) return false;
    cJSON *data = card->data && card->data[0] ? cJSON_Parse(card->data) : NULL;
    int64_t last_review = 0;
    (void)number(cJSON_GetObjectItemCaseSensitive(data, "lrt"), &last_review);
    cJSON_Delete(data);
    if (!last_review && card->type != 0) {
        sqlite3_stmt *stmt = NULL;
        if (sqlite3_prepare_v2(session->db, "select max(id) from revlog where cid=?", -1, &stmt, NULL) != SQLITE_OK) return false;
        if (sqlite3_bind_int64(stmt, 1, card->id) == SQLITE_OK && sqlite3_step(stmt) == SQLITE_ROW)
            last_review = sqlite3_column_int64(stmt, 0) / 1000;
        sqlite3_finalize(stmt);
    }
    int64_t now = review_id / 1000;
    anki_schedule_time_t time;
    if (now < session->time.now || !anki_study_time(session->db, now, session->offset_minutes_west, last_review, &time)) return false;
    duration = config->cap_answer_seconds && duration / 1000 > config->cap_answer_seconds ? config->cap_answer_seconds * 1000 : duration;
    cJSON *record = anki_review_record(card, &config->scheduler, &time, review_id, rating, duration);
    if (!record) return false;
    char *payload = cJSON_PrintUnformatted(record);
    bool ok = payload && anki_journal_append(journal, payload, strlen(payload)) == ANKI_JOURNAL_OK;
    cJSON_free(payload);
    if (!ok || !cJSON_AddItemToArray(session->pending, record)) { cJSON_Delete(record); return false; }
    session->time = time;
    return true;
}
