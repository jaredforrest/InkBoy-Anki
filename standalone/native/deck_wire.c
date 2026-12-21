#include "deck_wire.h"
#include "protobuf.h"
#include <stdlib.h>
#include <string.h>
#include <math.h>

static bool set(cJSON *object, const char *name, cJSON *value)
{
    if (!value) return false;
    bool ok = cJSON_HasObjectItem(object, name) ? cJSON_ReplaceItemInObjectCaseSensitive(object, name, value)
                                               : cJSON_AddItemToObject(object, name, value);
    if (!ok) cJSON_Delete(value);
    return ok;
}
static bool number(cJSON *object, const char *name, double value)
{
    return set(object, name, cJSON_CreateNumber(value));
}
static bool string(cJSON *object, const char *name, const uint8_t *bytes, size_t length)
{
    char *text = malloc(length + 1);
    if (!text) return false;
    memcpy(text, bytes, length);
    text[length] = 0;
    bool ok = set(object, name, cJSON_CreateString(text));
    free(text);
    return ok;
}
static bool boolean(cJSON *object, const char *name, bool value)
{
    return set(object, name, cJSON_CreateBool(value));
}
static bool day_count(cJSON *deck, const char *name, uint32_t day, int32_t value)
{
    cJSON *array = cJSON_CreateArray();
    if (!array || !cJSON_AddItemToArray(array, cJSON_CreateNumber(day)) ||
        !cJSON_AddItemToArray(array, cJSON_CreateNumber(value))) {
        cJSON_Delete(array); return false;
    }
    return set(deck, name, array);
}
static cJSON *decode_common(const void *blob, size_t length)
{
    cJSON *obj = cJSON_CreateObject();
    if (!obj) return NULL;
    uint32_t day = 0;
    int32_t studied[4] = {0};
    bool collapsed = false, browser = false;
    if (length) {
        proto_reader_t reader = {blob, (const uint8_t *)blob + length};
        proto_field_t field;
        int status;
        while ((status = proto_next(&reader, &field)) > 0) {
            if (field.field == 255 && field.wire == 2) {
                cJSON *other = cJSON_ParseWithLength((const char *)field.bytes, field.length);
                if (!cJSON_IsObject(other)) { cJSON_Delete(other); goto fail; }
                cJSON_Delete(obj); obj = other;
            } else if (field.wire == 0) switch (field.field) {
                case 1: collapsed = field.integer != 0; break;
                case 2: browser = field.integer != 0; break;
                case 3: day = (uint32_t)field.integer; break;
                case 4: studied[0] = (int32_t)field.integer; break;
                case 5: studied[1] = (int32_t)field.integer; break;
                case 6: studied[2] = (int32_t)field.integer; break;
                case 7: studied[3] = (int32_t)field.integer; break;
            }
        }
        if (status != 0) goto fail;
    }
    if (!boolean(obj, "collapsed", collapsed) || !boolean(obj, "browserCollapsed", browser) ||
        !day_count(obj, "newToday", day, studied[0]) || !day_count(obj, "revToday", day, studied[1]) ||
        !day_count(obj, "lrnToday", day, studied[2]) || !day_count(obj, "timeToday", day, studied[3])) goto fail;
    return obj;
fail:
    cJSON_Delete(obj);
    return NULL;
}

static cJSON *decode_limit(const proto_field_t *field)
{
    if (field->wire != 2) return NULL;
    cJSON *obj = cJSON_CreateObject();
    if (!obj) return NULL;
    proto_reader_t r = {field->bytes, field->bytes + field->length};
    proto_field_t sub;
    uint32_t limit = 0, today = 0;
    int status;
    while ((status = proto_next(&r, &sub)) > 0) {
        if (sub.wire != 0) continue;
        if (sub.field == 1) limit = (uint32_t)sub.integer;
        else if (sub.field == 2) today = (uint32_t)sub.integer;
    }
    if (status || !number(obj, "limit", limit) || !number(obj, "today", today)) {
        cJSON_Delete(obj); return NULL;
    }
    return obj;
}

static bool decode_normal(cJSON *obj, const void *blob, size_t length)
{
    if (!length) return false;
    proto_reader_t reader = {blob, (const uint8_t *)blob + length};
    proto_field_t normal, field;
    if (proto_next(&reader, &normal) != 1 || normal.field != 1 || normal.wire != 2 ||
        proto_next(&reader, &field) != 0) return false;
    if (!number(obj, "dyn", 0) || !number(obj, "extendNew", 0) || !number(obj, "extendRev", 0) ||
        !string(obj, "desc", (const uint8_t *)"", 0) || !boolean(obj, "md", false)) return false;
    const char *optional[] = {"reviewLimit", "newLimit", "reviewLimitToday", "newLimitToday", "desiredRetention"};
    for (unsigned i = 0; i < sizeof(optional) / sizeof(optional[0]); i++)
        if (!set(obj, optional[i], cJSON_CreateNull())) return false;
    proto_reader_t sub = {normal.bytes, normal.bytes + normal.length};
    int status;
    bool has_conf = false;
    while ((status = proto_next(&sub, &field)) > 0) {
        switch (field.field) {
            case 1: if (field.wire != 0 || field.integer > UINT64_C(9007199254740991) || !number(obj, "conf", (double)field.integer)) return false; has_conf = true; break;
            case 2: if (field.wire != 0 || !number(obj, "extendNew", (uint32_t)field.integer)) return false; break;
            case 3: if (field.wire != 0 || !number(obj, "extendRev", (uint32_t)field.integer)) return false; break;
            case 4: if (field.wire != 2 || !string(obj, "desc", field.bytes, field.length)) return false; break;
            case 5: if (field.wire != 0 || !boolean(obj, "md", field.integer != 0)) return false; break;
            case 6: if (field.wire != 0 || !number(obj, "reviewLimit", (uint32_t)field.integer)) return false; break;
            case 7: if (field.wire != 0 || !number(obj, "newLimit", (uint32_t)field.integer)) return false; break;
            case 8: if (!set(obj, "reviewLimitToday", decode_limit(&field))) return false; break;
            case 9: if (!set(obj, "newLimitToday", decode_limit(&field))) return false; break;
            case 10: { float value; if (!proto_float(&field, &value) || !number(obj, "desiredRetention", (unsigned)(value * 100))) return false; break; }
            default: break;
        }
    }
    return status == 0 && has_conf;
}

cJSON *anki_deck_wire(sqlite3 *db, int64_t deck_id)
{
    sqlite3_stmt *stmt = NULL;
    if (sqlite3_prepare_v2(db, "select name,mtime_secs,usn,common,kind from decks where id=?", -1, &stmt, NULL) != SQLITE_OK)
        return NULL;
    cJSON *json = NULL;
    if (sqlite3_bind_int64(stmt, 1, deck_id) != SQLITE_OK || sqlite3_step(stmt) != SQLITE_ROW) goto done;
    json = decode_common(sqlite3_column_blob(stmt, 3), sqlite3_column_bytes(stmt, 3));
    if (!json || !decode_normal(json, sqlite3_column_blob(stmt, 4), sqlite3_column_bytes(stmt, 4))) goto fail;
    const unsigned char *name = sqlite3_column_text(stmt, 0);
    if (!name) goto fail;
    size_t length = strlen((const char *)name);
    char *human = malloc(length * 2 + 1);
    if (!human) goto fail;
    size_t used = 0;
    for (size_t i = 0; i < length; i++) {
        if (name[i] == 31) { human[used++] = ':'; human[used++] = ':'; }
        else human[used++] = (char)name[i];
    }
    human[used] = 0;
    bool ok = set(json, "name", cJSON_CreateString(human)) && number(json, "id", (double)deck_id) &&
              number(json, "mod", (double)sqlite3_column_int64(stmt, 1)) && number(json, "usn", sqlite3_column_int(stmt, 2));
    free(human);
    if (!ok) goto fail;
    goto done;
fail:
    cJSON_Delete(json); json = NULL;
done:
    sqlite3_finalize(stmt);
    return json;
}

bool anki_deck_add_review(cJSON *deck, uint32_t day, unsigned new_delta,
                          unsigned review_delta, uint32_t milliseconds, int64_t mtime)
{
    const char *names[] = {"newToday", "revToday", "lrnToday", "timeToday"};
    uint32_t delta[] = {new_delta, review_delta, 0, milliseconds};
    cJSON *time = cJSON_GetObjectItemCaseSensitive(deck, "timeToday");
    cJSON *date = cJSON_GetArrayItem(time, 0);
    if (!cJSON_IsNumber(date)) return false;
    if (date->valuedouble > day) return true; /* Today's counters supersede past days. */
    for (unsigned i = 0; i < 4; i++) {
        cJSON *entry = cJSON_GetObjectItemCaseSensitive(deck, names[i]);
        cJSON *d = cJSON_GetArrayItem(entry, 0), *count = cJSON_GetArrayItem(entry, 1);
        if (!cJSON_IsNumber(d) || !cJSON_IsNumber(count)) return false;
        double amount = (d->valuedouble == day ? count->valuedouble : 0) + delta[i];
        if (amount < INT32_MIN || amount > INT32_MAX || !day_count(deck, names[i], day, (int32_t)amount)) return false;
    }
    cJSON *mod = cJSON_GetObjectItemCaseSensitive(deck, "mod");
    return cJSON_IsNumber(mod) && number(deck, "mod", fmax(mod->valuedouble, (double)mtime));
}
