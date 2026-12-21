#include "review_record.h"
#include <math.h>
#include <stdlib.h>
#include <string.h>

static bool set_number(cJSON *object, const char *name, double value)
{
    cJSON *item = cJSON_CreateNumber(value);
    if (!item) return false;
    if (cJSON_GetObjectItemCaseSensitive(object, name)) {
        if (cJSON_ReplaceItemInObjectCaseSensitive(object, name, item)) return true;
    } else if (cJSON_AddItemToObject(object, name, item)) return true;
    cJSON_Delete(item);
    return false;
}
static cJSON *number_array(const double *values, size_t count)
{
    cJSON *array = cJSON_CreateArray();
    if (!array) return NULL;
    for (size_t i = 0; i < count; i++) {
        cJSON *item = cJSON_CreateNumber(values[i]);
        if (!item || !cJSON_AddItemToArray(array, item)) {
            cJSON_Delete(item); cJSON_Delete(array); return NULL;
        }
    }
    return array;
}

static cJSON *parse_data(const char *data)
{
    if (!data || !*data) return cJSON_CreateObject();
    cJSON *json = cJSON_Parse(data);
    if (!cJSON_IsObject(json)) { cJSON_Delete(json); return NULL; }
    return json;
}

cJSON *anki_review_record(const anki_card_t *card, const anki_schedule_config_t *config,
                          const anki_schedule_time_t *time, int64_t review_id, unsigned rating,
                          uint32_t elapsed_ms)
{
    if (!card || !config || !time || review_id <= 0 || review_id > INT64_C(9007199254740991) ||
        card->id <= 0 || card->id > INT64_C(9007199254740991) || card->original_deck_id ||
        card->original_due || elapsed_ms > INT32_MAX) return NULL;
    cJSON *data = parse_data(card->data);
    if (!data) return NULL;
    cJSON *s = cJSON_GetObjectItemCaseSensitive(data, "s"), *d = cJSON_GetObjectItemCaseSensitive(data, "d");
    anki_scheduled_card_t old = {
        .type = card->type, .queue = card->queue, .due = card->due, .interval = card->interval,
        .ease = card->factor, .reps = card->reps, .lapses = card->lapses, .remaining = card->remaining,
        .has_memory = cJSON_IsNumber(s) && cJSON_IsNumber(d),
        .memory = {cJSON_IsNumber(s) ? (float)s->valuedouble : 0, cJSON_IsNumber(d) ? (float)d->valuedouble : 0},
    };
    anki_review_result_t review;
    if (!anki_schedule_review(config, &old, time, rating, &review)) {
        cJSON_Delete(data); return NULL;
    }
    if ((card->type == 0 && !set_number(data, "pos", card->due)) ||
        (config->fsrs_enabled && (!set_number(data, "s", roundf(review.card.memory.stability * 10000) / 10000) ||
        !set_number(data, "d", roundf(review.card.memory.difficulty * 1000) / 1000) ||
        !set_number(data, "dr", config->desired_retention) || !set_number(data, "decay", config->weights[20]))) ||
        !set_number(data, "lrt", (double)time->now)) {
        cJSON_Delete(data); return NULL;
    }
    if (!config->fsrs_enabled) {
        cJSON_DeleteItemFromObjectCaseSensitive(data, "s");
        cJSON_DeleteItemFromObjectCaseSensitive(data, "d");
        cJSON_DeleteItemFromObjectCaseSensitive(data, "dr");
        cJSON_DeleteItemFromObjectCaseSensitive(data, "decay");
    }
    char *serialized = cJSON_PrintUnformatted(data);
    cJSON_Delete(data);
    if (!serialized) return NULL;
    const double cards[] = {card->id, card->note_id, card->deck_id, card->ordinal, time->now, -1,
        review.card.type, review.card.queue, review.card.due, review.card.interval, review.card.ease,
        review.card.reps, review.card.lapses, review.card.remaining, card->original_due, card->original_deck_id, card->flags};
    const double logs[] = {review_id, card->id, -1, rating, review.interval, review.last_interval,
        review.factor, elapsed_ms, review.review_kind};
    cJSON *record = cJSON_CreateObject(), *row = number_array(cards, sizeof(cards) / sizeof(cards[0]));
    if (!record || !row || !cJSON_AddItemToArray(row, cJSON_CreateString(serialized))) goto fail;
    cJSON_free(serialized); serialized = NULL;
    if (!cJSON_AddItemToObject(record, "card", row)) goto fail;
    row = NULL;
    cJSON *log = number_array(logs, sizeof(logs) / sizeof(logs[0]));
    if (!log || !cJSON_AddItemToObject(record, "revlog", log)) { cJSON_Delete(log); goto fail; }
    if (!set_number(record, "day", time->today) || !set_number(record, "new", card->queue == 0) ||
        !set_number(record, "review", card->queue == 2 || card->queue == 3) ||
        !cJSON_AddBoolToObject(record, "leech", review.leech)) goto fail;
    return record;
fail:
    cJSON_free(serialized);
    cJSON_Delete(row);
    cJSON_Delete(record);
    return NULL;
}

bool anki_record_apply(const cJSON *record, anki_card_t *card)
{
    const cJSON *row = cJSON_GetObjectItemCaseSensitive(record, "card");
    if (!card || !cJSON_IsArray(row) || cJSON_GetArraySize(row) != 18) return false;
    double values[17];
    for (unsigned i = 0; i < 17; i++) {
        const cJSON *item = cJSON_GetArrayItem(row, (int)i);
        if (!cJSON_IsNumber(item) || !isfinite(item->valuedouble) || trunc(item->valuedouble) != item->valuedouble ||
            fabs(item->valuedouble) > 9007199254740991.0) return false;
        values[i] = item->valuedouble;
    }
    if (values[0] != (double)card->id || values[1] != (double)card->note_id || values[2] != (double)card->deck_id) return false;
    const cJSON *data = cJSON_GetArrayItem(row, 17);
    if (!cJSON_IsString(data)) return false;
    size_t n = strlen(data->valuestring);
    char *copy = malloc(n + 1);
    if (!copy) return false;
    memcpy(copy, data->valuestring, n + 1);
    free(card->data); card->data = copy;
    card->modified = (int64_t)values[4]; card->usn = (int)values[5];
    card->type = (int)values[6]; card->queue = (int)values[7]; card->due = (int)values[8];
    card->interval = (int)values[9]; card->factor = (int)values[10]; card->reps = (int)values[11];
    card->lapses = (int)values[12]; card->remaining = (int)values[13];
    card->original_due = (int)values[14]; card->original_deck_id = (int64_t)values[15]; card->flags = (int)values[16];
    return true;
}
