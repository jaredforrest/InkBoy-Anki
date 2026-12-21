#include "sync_client.h"
#include "collection.h"
#include "deck_wire.h"
#include "review_journal.h"
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <unistd.h>
#include <stdio.h>

#define JSON_LIMIT (1024u * 1024u)
#define DATABASE_LIMIT (128u * 1024u * 1024u)
#define BATCH 100
#define MAX_REVIEWS 256

typedef struct { char *data; size_t length; } json_buffer_t;

static bool json_sink(void *opaque, const void *data, size_t length)
{
    json_buffer_t *buffer = opaque;
    if (length > JSON_LIMIT - buffer->length) return false;
    char *next = realloc(buffer->data, buffer->length + length + 1);
    if (!next) return false;
    memcpy(next + buffer->length, data, length);
    buffer->data = next;
    buffer->length += length;
    next[buffer->length] = 0;
    return true;
}
static char *make_header(anki_sync_client_t *client)
{
    if (!client || !client->key || !client->session) return NULL;
    cJSON *header = cJSON_CreateObject();
    if (!header) return NULL;
    char *result = NULL;
    if (cJSON_AddNumberToObject(header, "v", 11) && cJSON_AddStringToObject(header, "k", client->key) &&
        cJSON_AddStringToObject(header, "s", client->session) && cJSON_AddStringToObject(header, "c", "InkBoy-dev"))
        result = cJSON_PrintUnformatted(header);
    cJSON_Delete(header);
    return result;
}
cJSON *anki_sync_json(anki_sync_client_t *client, const char *method, const cJSON *payload)
{
    char *header = make_header(client);
    char *body = payload ? cJSON_PrintUnformatted(payload) : NULL;
    json_buffer_t response = {0};
    cJSON *result = NULL;
    if (header && (!payload || body)) {
        const char *json = body ? body : "{}";
        if (anki_wire_request(&client->transport, method, header, json, strlen(json), JSON_LIMIT, json_sink, &response) && response.length)
            result = cJSON_ParseWithLengthOpts(response.data, response.length + 1, NULL, true);
    }
    free(response.data); cJSON_free(header); cJSON_free(body);
    return result;
}

static bool file_sink(void *opaque, const void *data, size_t length)
{
    return fwrite(data, 1, length, opaque) == length;
}
bool anki_sync_download(anki_sync_client_t *client, const char *new_path)
{
    char *header = make_header(client);
    if (!header || !new_path) { cJSON_free(header); return false; }
    int fd = open(new_path, O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (fd < 0) { cJSON_free(header); return false; }
    FILE *file = fdopen(fd, "wb");
    bool ok = false;
    if (file) {
        ok = anki_wire_request(&client->transport, "download", header, "{}", 2, DATABASE_LIMIT, file_sink, file) &&
             fflush(file) == 0 && fsync(fd) == 0;
        if (fclose(file)) ok = false;
    } else close(fd);
    cJSON_free(header);
    if (ok) {
        sqlite3 *db;
        ok = anki_collection_open(new_path, &db) == SQLITE_OK;
        if (ok) {
            sqlite3_stmt *statement = NULL;
            ok = sqlite3_prepare_v2(db, "select mod,scm,usn from col", -1, &statement, NULL) == SQLITE_OK &&
                 sqlite3_step(statement) == SQLITE_ROW;
            sqlite3_finalize(statement); sqlite3_close(db);
        }
    }
    if (!ok) unlink(new_path);
    return ok;
}

static bool integer(const cJSON *node, int64_t *value)
{
    if (!cJSON_IsNumber(node) || !isfinite(node->valuedouble) || trunc(node->valuedouble) != node->valuedouble ||
        fabs(node->valuedouble) > 9007199254740991.0) return false;
    *value = (int64_t)node->valuedouble;
    return true;
}
static bool replace_number(cJSON *array, int index, int64_t value)
{
    cJSON *item = cJSON_CreateNumber((double)value);
    if (!item) return false;
    if (cJSON_ReplaceItemInArray(array, index, item)) return true;
    cJSON_Delete(item); return false;
}
static bool array_empty(const cJSON *array) { return cJSON_IsArray(array) && !cJSON_GetArraySize(array); }
static bool no_chunks(const cJSON *chunk)
{
    const char *keys[] = {"cards", "notes", "revlog"};
    if (!cJSON_IsObject(chunk)) return false;
    for (unsigned i = 0; i < 3; i++) {
        const cJSON *item = cJSON_GetObjectItemCaseSensitive(chunk, keys[i]);
        if (item && !array_empty(item)) return false;
    }
    return true;
}

/* Compare all fields except the sync sequence number. */
static int log_status(sqlite3 *db, const cJSON *row)
{
    if (!cJSON_IsArray(row) || cJSON_GetArraySize(row) != 9) return -1;
    int64_t values[9];
    for (unsigned i = 0; i < 9; i++) if (!integer(cJSON_GetArrayItem(row, i), &values[i])) return -1;
    sqlite3_stmt *stmt = NULL;
    int status = sqlite3_prepare_v2(db, "select * from revlog where id=?", -1, &stmt, NULL);
    if (status == SQLITE_OK) status = sqlite3_bind_int64(stmt, 1, values[0]);
    if (status == SQLITE_OK) status = sqlite3_step(stmt);
    int result = -1;
    if (status == SQLITE_DONE) result = 0;
    else if (status == SQLITE_ROW) {
        result = 1;
        for (unsigned i = 0; i < 9; i++)
            if (i != 2 && sqlite3_column_int64(stmt, i) != values[i]) { result = -1; break; }
    }
    sqlite3_finalize(stmt);
    return result;
}

typedef struct { sqlite3 *db; cJSON *cards, *logs, *decks, *notes; unsigned count; bool confirm_only; } pending_t;

static cJSON *find_row(cJSON *rows, int64_t id, bool deck)
{
    cJSON *row;
    cJSON_ArrayForEach(row, rows) {
        int64_t existing;
        if (integer(deck ? cJSON_GetObjectItemCaseSensitive(row, "id") : cJSON_GetArrayItem(row, 0), &existing) && existing == id)
            return row;
    }
    return NULL;
}
static bool add_deck_delta(pending_t *p, int64_t id, uint32_t day, unsigned new_delta,
                           unsigned review_delta, uint32_t duration, int64_t stamp)
{
    cJSON *deck = find_row(p->decks, id, true);
    if (!deck) {
        deck = anki_deck_wire(p->db, id);
        if (!deck) return false;
        if (!cJSON_AddItemToArray(p->decks, deck)) { cJSON_Delete(deck); return false; }
    }
    return anki_deck_add_review(deck, day, new_delta, review_delta, duration, stamp);
}

static bool deck_deltas(pending_t *p, int64_t id, uint32_t day, unsigned new_delta,
                        unsigned review_delta, uint32_t duration, int64_t stamp)
{
    sqlite3_stmt *stmt = NULL;
    int status = sqlite3_prepare_v2(p->db, "select name from decks where id=?", -1, &stmt, NULL);
    if (status == SQLITE_OK) status = sqlite3_bind_int64(stmt, 1, id);
    if (status == SQLITE_OK) status = sqlite3_step(stmt);
    if (status == SQLITE_DONE) { sqlite3_finalize(stmt); return true; } /* deck deleted */
    if (status != SQLITE_ROW) { sqlite3_finalize(stmt); return false; }
    const unsigned char *name = sqlite3_column_text(stmt, 0);
    char *copy = name ? strdup((const char *)name) : NULL;
    sqlite3_finalize(stmt);
    if (!copy) return false;
    bool ok = add_deck_delta(p, id, day, new_delta, review_delta, duration, stamp);
    char *separator;
    while (ok && (separator = strrchr(copy, 31))) {
        *separator = 0;
        stmt = NULL;
        status = sqlite3_prepare_v2(p->db, "select id from decks where name=? collate binary", -1, &stmt, NULL);
        if (status == SQLITE_OK) status = sqlite3_bind_text(stmt, 1, copy, -1, SQLITE_TRANSIENT);
        if (status == SQLITE_OK) status = sqlite3_step(stmt);
        int64_t parent = status == SQLITE_ROW ? sqlite3_column_int64(stmt, 0) : 0;
        sqlite3_finalize(stmt);
        if (status == SQLITE_ROW) ok = add_deck_delta(p, parent, day, new_delta, review_delta, duration, stamp);
        else if (status != SQLITE_DONE) ok = false;
    }
    free(copy);
    return ok;
}

static bool add_leech_note(pending_t *p, int64_t note_id, int64_t stamp)
{
    if (find_row(p->notes, note_id, false)) return true;
    sqlite3_stmt *stmt = NULL;
    int status = sqlite3_prepare_v2(p->db, "select guid,mid,mod,tags,flds from notes where id=?", -1, &stmt, NULL);
    if (status == SQLITE_OK) status = sqlite3_bind_int64(stmt, 1, note_id);
    if (status == SQLITE_OK) status = sqlite3_step(stmt);
    if (status == SQLITE_DONE) { sqlite3_finalize(stmt); return true; }
    if (status != SQLITE_ROW) { sqlite3_finalize(stmt); return false; }
    const char *tags = (const char *)sqlite3_column_text(stmt, 3);
    const char *guid = (const char *)sqlite3_column_text(stmt, 0);
    const char *fields = (const char *)sqlite3_column_text(stmt, 4);
    bool ok = false;
    if (!tags || !guid || !fields) goto done;
    const char *cursor = tags;
    while (*cursor) {
        while (*cursor == ' ') cursor++;
        const char *end = strchr(cursor, ' ');
        if (!end) end = cursor + strlen(cursor);
        if (end - cursor == 5 && !strncasecmp(cursor, "leech", 5)) { ok = true; goto done; }
        cursor = end;
    }
    size_t n = strlen(tags);
    char *updated = malloc(n + 9);
    if (!updated) goto done;
    snprintf(updated, n + 9, "%s%sleech ", tags, !n || tags[n-1] != ' ' ? " " : "");
    cJSON *note = cJSON_CreateArray();
    if (note) {
        cJSON *items[] = {cJSON_CreateNumber((double)note_id), cJSON_CreateString(guid),
            cJSON_CreateNumber((double)sqlite3_column_int64(stmt, 1)),
            cJSON_CreateNumber(fmax((double)stamp, (double)sqlite3_column_int64(stmt, 2))),
            cJSON_CreateNumber(-1), cJSON_CreateString(updated), cJSON_CreateString(fields),
            cJSON_CreateString(""), cJSON_CreateString(""), cJSON_CreateNumber(0), cJSON_CreateString("")};
        ok = true;
        for (unsigned i = 0; i < sizeof(items) / sizeof(items[0]); i++) {
            if (!items[i] || !cJSON_AddItemToArray(note, items[i])) { cJSON_Delete(items[i]); ok = false; }
        }
        if (ok) ok = cJSON_AddItemToArray(p->notes, note);
        if (!ok) cJSON_Delete(note);
    }
    free(updated);
done:
    sqlite3_finalize(stmt);
    return ok;
}

static bool collect_record(void *opaque, const void *data, size_t length)
{
    pending_t *p = opaque;
    cJSON *record = cJSON_ParseWithLength(data, length);
    if (!cJSON_IsObject(record)) { cJSON_Delete(record); return false; }
    const cJSON *log = cJSON_GetObjectItemCaseSensitive(record, "revlog");
    int status = log_status(p->db, log);
    bool ok = status == 1;
    if (status != 0 || p->confirm_only) goto done;
    if (p->count >= MAX_REVIEWS) { ok = true; goto done; }
    const cJSON *card = cJSON_GetObjectItemCaseSensitive(record, "card");
    int64_t card_id, note_id, log_card, log_id, deck_id, stamp, reps, day, new_delta, review_delta, duration;
    if (!cJSON_IsArray(card) || cJSON_GetArraySize(card) != 18 ||
        !integer(cJSON_GetArrayItem(card, 0), &card_id) || !integer(cJSON_GetArrayItem(card, 1), &note_id) || !integer(cJSON_GetArrayItem(log, 1), &log_card) || card_id != log_card ||
        !integer(cJSON_GetArrayItem(log, 0), &log_id) || !integer(cJSON_GetArrayItem(card, 2), &deck_id) ||
        !integer(cJSON_GetArrayItem(card, 4), &stamp) || !integer(cJSON_GetArrayItem(card, 11), &reps) ||
        !integer(cJSON_GetObjectItemCaseSensitive(record, "day"), &day) || day < 0 || day > UINT32_MAX ||
        !integer(cJSON_GetObjectItemCaseSensitive(record, "new"), &new_delta) || new_delta < 0 || new_delta > 1 ||
        !integer(cJSON_GetObjectItemCaseSensitive(record, "review"), &review_delta) || review_delta < 0 || review_delta > 1 ||
        !integer(cJSON_GetArrayItem(log, 7), &duration) || duration < 0 || duration > UINT32_MAX ||
        find_row(p->logs, log_id, false)) goto done;
    /* Match Anki's last-modified card conflict behavior. A moved/deleted card
       keeps its server state while its review history can still sync. */
    anki_card_t current;
    int card_status = anki_collection_card(p->db, card_id, &current);
    if (card_status != SQLITE_OK && card_status != SQLITE_NOTFOUND) goto done;
    bool update_card = card_status == SQLITE_OK && current.deck_id == deck_id &&
        (current.modified < stamp || (current.modified == stamp && current.reps < reps));
    if (card_status == SQLITE_OK) anki_card_clear(&current);
    if (update_card) {
        cJSON *previous = find_row(p->cards, card_id, false);
        cJSON *copy = cJSON_Duplicate(card, true);
        if (!copy) goto done;
        if (previous) {
            int64_t prev_mod, prev_reps;
            if (!integer(cJSON_GetArrayItem(previous, 4), &prev_mod) || !integer(cJSON_GetArrayItem(previous, 11), &prev_reps)) { cJSON_Delete(copy); goto done; }
            if (stamp < prev_mod || (stamp == prev_mod && reps <= prev_reps)) cJSON_Delete(copy);
            else if (!cJSON_ReplaceItemViaPointer(p->cards, previous, copy)) { cJSON_Delete(copy); goto done; }
        } else if (!cJSON_AddItemToArray(p->cards, copy)) { cJSON_Delete(copy); goto done; }
    }
    cJSON *copy = cJSON_Duplicate(log, true);
    if (!copy || !cJSON_AddItemToArray(p->logs, copy)) { cJSON_Delete(copy); goto done; }
    if (!deck_deltas(p, deck_id, (uint32_t)day, (unsigned)new_delta, (unsigned)review_delta, (uint32_t)duration, stamp)) goto done;
    if (cJSON_IsTrue(cJSON_GetObjectItemCaseSensitive(record, "leech")) && !add_leech_note(p, note_id, stamp)) goto done;
    p->count++;
    ok = true;
done:
    cJSON_Delete(record);
    return ok;
}

bool anki_sync_confirm(const char *snapshot, const char *journal)
{
    sqlite3 *db;
    if (anki_collection_open(snapshot, &db) != SQLITE_OK) return false;
    pending_t p = {.db = db, .confirm_only = true};
    uint64_t valid;
    bool ok = anki_journal_scan(journal, collect_record, &p, &valid) == ANKI_JOURNAL_OK;
    sqlite3_close(db);
    return ok;
}

static bool null_reply(anki_sync_client_t *client, const char *method, cJSON *payload)
{
    cJSON *response = anki_sync_json(client, method, payload);
    bool ok = cJSON_IsNull(response);
    cJSON_Delete(response);
    return ok;
}

bool anki_sync_push(anki_sync_client_t *client, const char *snapshot, const char *journal, unsigned *uploaded)
{
    if (!client || !snapshot || !journal || !uploaded) return false;
    *uploaded = 0;
    sqlite3 *db;
    if (anki_collection_open(snapshot, &db) != SQLITE_OK) return false;
    pending_t p = {.db = db, .cards = cJSON_CreateArray(), .logs = cJSON_CreateArray(), .decks = cJSON_CreateArray(), .notes = cJSON_CreateArray()};
    cJSON *request = NULL, *reply = NULL;
    bool ok = false, started = false;
    uint64_t valid;
    if (!p.cards || !p.logs || !p.decks || !p.notes || anki_journal_scan(journal, collect_record, &p, &valid) != ANKI_JOURNAL_OK) goto done;
    if (!p.count) { ok = true; goto done; }
    sqlite3_stmt *stmt = NULL;
    if (sqlite3_prepare_v2(db, "select mod,scm,usn from col", -1, &stmt, NULL) != SQLITE_OK || sqlite3_step(stmt) != SQLITE_ROW) {
        sqlite3_finalize(stmt); goto done;
    }
    int64_t mod = sqlite3_column_int64(stmt, 0), scm = sqlite3_column_int64(stmt, 1), usn = sqlite3_column_int64(stmt, 2);
    sqlite3_finalize(stmt);
    request = cJSON_Parse("{\"v\":11,\"cv\":\"anki,26.11 (InkBoy-dev),linux\"}");
    reply = anki_sync_json(client, "meta", request);
    int64_t remote_mod, remote_scm, remote_usn;
    if (!cJSON_IsTrue(cJSON_GetObjectItemCaseSensitive(reply, "cont")) ||
        !integer(cJSON_GetObjectItemCaseSensitive(reply, "mod"), &remote_mod) || remote_mod != mod ||
        !integer(cJSON_GetObjectItemCaseSensitive(reply, "scm"), &remote_scm) || remote_scm != scm ||
        !integer(cJSON_GetObjectItemCaseSensitive(reply, "usn"), &remote_usn) || remote_usn != usn) goto done;
    cJSON_Delete(reply); reply = NULL; cJSON_Delete(request); request = cJSON_CreateObject();
    if (!request || !cJSON_AddNumberToObject(request, "minUsn", (double)usn) || !cJSON_AddBoolToObject(request, "lnewer", false)) goto done;
    started = true;
    reply = anki_sync_json(client, "start", request);
    if (!array_empty(cJSON_GetObjectItemCaseSensitive(reply, "cards")) || !array_empty(cJSON_GetObjectItemCaseSensitive(reply, "decks")) ||
        !array_empty(cJSON_GetObjectItemCaseSensitive(reply, "notes"))) goto done;
    cJSON_Delete(reply); reply = NULL; cJSON_Delete(request); request = cJSON_Parse("{\"changes\":{\"models\":[],\"decks\":[[],[]],\"tags\":[]}}");
    if (!request) goto done;
    cJSON *deck;
    cJSON_ArrayForEach(deck, p.decks) {
        cJSON *seq = cJSON_CreateNumber((double)remote_usn);
        if (!seq || !cJSON_ReplaceItemInObjectCaseSensitive(deck, "usn", seq)) { cJSON_Delete(seq); goto done; }
        cJSON *copy = cJSON_Duplicate(deck, true);
        if (!copy || !cJSON_AddItemToArray(cJSON_GetArrayItem(cJSON_GetObjectItemCaseSensitive(cJSON_GetObjectItemCaseSensitive(request, "changes"), "decks"), 0), copy)) { cJSON_Delete(copy); goto done; }
    }
    if (p.notes->child && !cJSON_AddItemToArray(cJSON_GetObjectItemCaseSensitive(cJSON_GetObjectItemCaseSensitive(request, "changes"), "tags"), cJSON_CreateString("leech"))) goto done;
    reply = anki_sync_json(client, "applyChanges", request);
    cJSON *decks = cJSON_GetObjectItemCaseSensitive(reply, "decks");
    if (!array_empty(cJSON_GetObjectItemCaseSensitive(reply, "models")) || !array_empty(cJSON_GetObjectItemCaseSensitive(reply, "tags")) ||
        !array_empty(cJSON_GetArrayItem(decks, 0)) || !array_empty(cJSON_GetArrayItem(decks, 1))) goto done;
    cJSON_Delete(request); request = NULL;
    cJSON_Delete(reply); reply = NULL;
    do {
        cJSON_Delete(reply); reply = anki_sync_json(client, "chunk", NULL);
        if (!no_chunks(reply)) goto done;
    } while (!cJSON_IsTrue(cJSON_GetObjectItemCaseSensitive(reply, "done")));
    cJSON_Delete(reply); reply = NULL;
    const cJSON *next_card = p.cards->child, *next_log = p.logs->child, *next_note = p.notes->child;
    while (next_card || next_log || next_note) {
        cJSON_Delete(request); request = cJSON_Parse("{\"chunk\":{\"cards\":[],\"revlog\":[],\"notes\":[],\"done\":false}}");
        if (!request) goto done;
        cJSON *chunk = cJSON_GetObjectItemCaseSensitive(request, "chunk");
        unsigned rows = 0;
        while (next_card && rows < BATCH) {
            cJSON *copy = cJSON_Duplicate(next_card, true);
            if (!copy || !replace_number(copy, 5, remote_usn) || !cJSON_AddItemToArray(cJSON_GetObjectItemCaseSensitive(chunk, "cards"), copy)) { cJSON_Delete(copy); goto done; }
            next_card = next_card->next; rows++;
        }
        while (next_log && rows < BATCH) {
            cJSON *copy = cJSON_Duplicate(next_log, true);
            if (!copy || !replace_number(copy, 2, remote_usn) || !cJSON_AddItemToArray(cJSON_GetObjectItemCaseSensitive(chunk, "revlog"), copy)) { cJSON_Delete(copy); goto done; }
            next_log = next_log->next; rows++;
        }
        while (next_note && rows < BATCH) {
            cJSON *copy = cJSON_Duplicate(next_note, true);
            if (!copy || !replace_number(copy, 4, remote_usn) || !cJSON_AddItemToArray(cJSON_GetObjectItemCaseSensitive(chunk, "notes"), copy)) { cJSON_Delete(copy); goto done; }
            next_note = next_note->next; rows++;
        }
        if (!next_card && !next_log && !next_note) cJSON_SetBoolValue(cJSON_GetObjectItemCaseSensitive(chunk, "done"), true);
        if (!null_reply(client, "applyChunk", request)) goto done;
    }
    cJSON_Delete(request); request = cJSON_Parse("{\"client\":[[0,0,0]]}");
    if (!request) goto done;
    cJSON *counts = cJSON_GetObjectItemCaseSensitive(request, "client");
    const char *tables[] = {"cards", "notes", "revlog", "graves", "notetypes", "decks", "deck_config"};
    for (unsigned i = 0; i < 7; i++) {
        char sql[64]; snprintf(sql, sizeof(sql), "select count(*) from %s not indexed", tables[i]);
        stmt = NULL;
        if (sqlite3_prepare_v2(db, sql, -1, &stmt, NULL) != SQLITE_OK || sqlite3_step(stmt) != SQLITE_ROW) { sqlite3_finalize(stmt); goto done; }
        int64_t count = sqlite3_column_int64(stmt, 0); sqlite3_finalize(stmt);
        cJSON *value = cJSON_CreateNumber((double)(count + (i == 2 ? p.count : 0)));
        if (!value || !cJSON_AddItemToArray(counts, value)) { cJSON_Delete(value); goto done; }
    }
    reply = anki_sync_json(client, "sanityCheck2", request);
    if (!cJSON_IsString(cJSON_GetObjectItemCaseSensitive(reply, "status")) ||
        strcmp(cJSON_GetObjectItemCaseSensitive(reply, "status")->valuestring, "ok")) goto done;
    cJSON_Delete(reply); reply = anki_sync_json(client, "finish", NULL);
    int64_t finish;
    if (!integer(reply, &finish) || finish <= 0) goto done;
    *uploaded = p.count;
    ok = true;
done:
    if (!ok && started) { cJSON *abort = anki_sync_json(client, "abort", NULL); cJSON_Delete(abort); }
    cJSON_Delete(request); cJSON_Delete(reply); cJSON_Delete(p.cards); cJSON_Delete(p.logs); cJSON_Delete(p.decks); cJSON_Delete(p.notes);
    sqlite3_close(db);
    return ok;
}

static bool snapshot_valid(const char *path)
{
    sqlite3 *db;
    if (anki_collection_open(path, &db) != SQLITE_OK) return false;
    sqlite3_stmt *statement = NULL;
    bool valid = sqlite3_prepare_v2(db, "select mod,scm,usn from col", -1, &statement, NULL) == SQLITE_OK &&
                 sqlite3_step(statement) == SQLITE_ROW;
    sqlite3_finalize(statement);
    sqlite3_close(db);
    return valid;
}

bool anki_sync_recover_snapshot(const char *snapshot, const char *backup)
{
    if (snapshot_valid(snapshot)) return true;
    if (access(snapshot, F_OK) == 0 || !snapshot_valid(backup)) return false;
    return rename(backup, snapshot) == 0;
}

bool anki_sync_refresh(anki_sync_client_t *client, const char *snapshot, const char *journal,
                       const char *temporary, const char *backup, unsigned *uploaded)
{
    if (!client || !snapshot || !journal || !temporary || !backup || !uploaded ||
        !strcmp(snapshot, journal) || !strcmp(snapshot, temporary) || !strcmp(snapshot, backup) ||
        !strcmp(journal, temporary) || !strcmp(journal, backup) || !strcmp(temporary, backup)) return false;
    *uploaded = 0;
    if (anki_journal_recover_tail(journal) != ANKI_JOURNAL_OK) return false;
    if (access(snapshot, F_OK) != 0 && access(backup, F_OK) == 0 && !anki_sync_recover_snapshot(snapshot, backup)) return false;
    /* Meta also lets the HTTPS transport establish AnkiWeb's trusted shard redirect. */
    cJSON *meta_request = cJSON_Parse("{\"v\":11,\"cv\":\"anki,26.11 (InkBoy-dev),linux\"}");
    if (!meta_request) return false;
    cJSON *meta = anki_sync_json(client, "meta", meta_request);
    cJSON_Delete(meta_request);
    int64_t remote_mod, remote_scm;
    bool ready = cJSON_IsTrue(cJSON_GetObjectItemCaseSensitive(meta, "cont")) &&
                 integer(cJSON_GetObjectItemCaseSensitive(meta, "mod"), &remote_mod) &&
                 integer(cJSON_GetObjectItemCaseSensitive(meta, "scm"), &remote_scm);
    cJSON_Delete(meta);
    if (!ready) return false;
    sqlite3 *local;
    if (anki_collection_open(snapshot, &local) == SQLITE_OK) {
        sqlite3_stmt *stmt = NULL;
        bool unchanged = sqlite3_prepare_v2(local, "select mod,scm from col", -1, &stmt, NULL) == SQLITE_OK &&
            sqlite3_step(stmt) == SQLITE_ROW && sqlite3_column_int64(stmt, 0) == remote_mod &&
            sqlite3_column_int64(stmt, 1) == remote_scm;
        sqlite3_finalize(stmt); sqlite3_close(local);
        if (unchanged && anki_sync_confirm(snapshot, journal))
            return unlink(journal) == 0 || errno == ENOENT;
    }
    bool confirmed = false;
    for (unsigned batch = 0; batch < 256; batch++) {
        if (unlink(temporary) && errno != ENOENT) return false;
        if (!anki_sync_download(client, temporary)) return false;
        if (anki_sync_confirm(temporary, journal)) { confirmed = true; break; }
        unsigned count = 0;
        if (!anki_sync_push(client, temporary, journal, &count) || !count) return false;
        *uploaded += count;
    }
    if (!confirmed) return false;
    if (access(snapshot, F_OK) == 0) {
        if (unlink(backup) && errno != ENOENT) return false;
        if (rename(snapshot, backup)) return false;
    }
    if (rename(temporary, snapshot)) {
        (void)anki_sync_recover_snapshot(snapshot, backup);
        return false;
    }
    /* Do not clear pending history until the published copy independently
       confirms it. If a reset happens before this unlink, a retry deduplicates. */
    if (!anki_sync_confirm(snapshot, journal)) return false;
    if (unlink(journal) && errno != ENOENT) return false;
    return true;
}
