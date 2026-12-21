#include "deck_config.h"
#include "protobuf.h"
#include <math.h>
#include <string.h>

static bool decode_config_id(const void *data, size_t length, int64_t *id)
{
    proto_reader_t reader = {data, (const uint8_t *)data + length};
    proto_field_t field;
    int status;
    while ((status = proto_next(&reader, &field)) > 0) {
        if (field.field == 2) return false; /* filtered deck */
        if (field.field != 1 || field.wire != 2) continue;
        proto_reader_t normal = {field.bytes, field.bytes + field.length};
        while ((status = proto_next(&normal, &field)) > 0) {
            if (field.field == 1 && field.wire == 0 && field.integer <= INT64_MAX) {
                *id = (int64_t)field.integer;
                return *id > 0;
            }
        }
        return false;
    }
    return false;
}

static bool decode_common(const void *data, size_t length, anki_deck_config_t *config)
{
    if (!length) return true;
    proto_reader_t reader = {data, (const uint8_t *)data + length};
    proto_field_t field;
    int status;
    while ((status = proto_next(&reader, &field)) > 0) {
        if (field.wire != 0) continue;
        switch (field.field) {
            case 3: config->last_day_studied = (uint32_t)field.integer; break;
            case 4: config->new_studied = (uint32_t)field.integer; break;
            case 5: config->review_studied = (uint32_t)field.integer; break;
            case 7: config->milliseconds_studied = (uint32_t)field.integer; break;
        }
    }
    return status == 0;
}

static bool append_floats(const proto_field_t *field, float *values, unsigned capacity, unsigned *count)
{
    if (field->wire == 5) {
        if (*count >= capacity || !proto_float(field, &values[*count])) return false;
        (*count)++;
        return true;
    }
    if (field->wire != 2 || field->length % 4) return false;
    for (size_t offset = 0; offset < field->length; offset += 4) {
        proto_field_t single = {.wire = 5, .bytes = field->bytes + offset, .length = 4};
        if (*count >= capacity || !proto_float(&single, &values[*count])) return false;
        (*count)++;
    }
    return true;
}

static bool decode_settings(const void *data, size_t length, anki_deck_config_t *config)
{
    proto_reader_t reader = {data, (const uint8_t *)data + length};
    proto_field_t field;
    float learn[ANKI_MAX_STEPS], relearn[ANKI_MAX_STEPS], weights[FSRS_WEIGHT_COUNT];
    float weights4[17], weights5[19];
    config->scheduler.leech_suspend = true; /* proto default enum = suspend */
    unsigned learn_count = 0, relearn_count = 0, weight_count = 0, count4 = 0, count5 = 0;
    int status;
    while ((status = proto_next(&reader, &field)) > 0) {
        if (field.field == 1) { if (!append_floats(&field, learn, ANKI_MAX_STEPS, &learn_count)) return false; }
        else if (field.field == 2) { if (!append_floats(&field, relearn, ANKI_MAX_STEPS, &relearn_count)) return false; }
        else if (field.field == 3) { if (!append_floats(&field, weights4, 17, &count4)) return false; }
        else if (field.field == 5) { if (!append_floats(&field, weights5, 19, &count5)) return false; }
        else if (field.field == 6) { if (!append_floats(&field, weights, FSRS_WEIGHT_COUNT, &weight_count)) return false; }
        else if (field.field == 11) { if (!proto_float(&field, &config->scheduler.initial_ease)) return false; }
        else if (field.field == 12) { if (!proto_float(&field, &config->scheduler.easy_multiplier)) return false; }
        else if (field.field == 13) { if (!proto_float(&field, &config->scheduler.hard_multiplier)) return false; }
        else if (field.field == 14) { if (!proto_float(&field, &config->scheduler.lapse_multiplier)) return false; }
        else if (field.field == 15) { if (!proto_float(&field, &config->scheduler.interval_multiplier)) return false; }
        else if (field.field == 37) { if (!proto_float(&field, &config->scheduler.desired_retention)) return false; }
        else if (field.wire == 0) switch (field.field) {
            case 9: config->new_per_day = (uint32_t)field.integer; break;
            case 10: config->reviews_per_day = (uint32_t)field.integer; break;
            case 17: config->scheduler.minimum_lapse_interval = (uint32_t)field.integer; break;
            case 18: config->scheduler.graduating_good = (uint32_t)field.integer; break;
            case 19: config->scheduler.graduating_easy = (uint32_t)field.integer; break;
            case 16: config->scheduler.maximum_interval = (uint32_t)field.integer; break;
            case 21: config->scheduler.leech_suspend = field.integer == 0; break;
            case 22: config->scheduler.leech_threshold = (uint32_t)field.integer; break;
            case 24: config->cap_answer_seconds = (uint32_t)field.integer; break;
            case 27: config->bury_new = field.integer != 0; break;
            case 28: config->bury_reviews = field.integer != 0; break;
            case 29: config->bury_learning = field.integer != 0; break;
        }
    }
    if (status || (weight_count && weight_count != FSRS_WEIGHT_COUNT)) return false;
    if (weight_count) memcpy(config->scheduler.weights, weights, sizeof(weights));
    else if (count5 == 19) {
        memcpy(config->scheduler.weights, weights5, sizeof(weights5));
        config->scheduler.weights[19] = 0;
        config->scheduler.weights[20] = .5f;
    } else if (count4 == 17) {
        memcpy(config->scheduler.weights, weights4, sizeof(weights4));
        config->scheduler.weights[4] += config->scheduler.weights[5] * 2;
        config->scheduler.weights[5] = logf(config->scheduler.weights[5] * 3 + 1) / 3;
        config->scheduler.weights[6] += .5f;
        config->scheduler.weights[17] = config->scheduler.weights[18] = config->scheduler.weights[19] = 0;
        config->scheduler.weights[20] = .5f;
    } else if (count4 || count5) return false;
    config->scheduler.learning_count = learn_count;
    config->scheduler.relearning_count = relearn_count;
    for (unsigned i = 0; i < learn_count; i++) {
        if (learn[i] <= 0 || learn[i] > 365.0f * 1440) return false;
        config->scheduler.learning_steps[i] = (uint32_t)(learn[i] * 60);
    }
    for (unsigned i = 0; i < relearn_count; i++) {
        if (relearn[i] <= 0 || relearn[i] > 365.0f * 1440) return false;
        config->scheduler.relearning_steps[i] = (uint32_t)(relearn[i] * 60);
    }
    return config->scheduler.desired_retention > 0 && config->scheduler.desired_retention < 1 &&
           config->scheduler.maximum_interval > 0;
}

int anki_deck_config_read(sqlite3 *db, int64_t deck_id, anki_deck_config_t *output)
{
    if (!db || !output) return SQLITE_MISUSE;
    memset(output, 0, sizeof(*output));
    anki_schedule_defaults(&output->scheduler);
    sqlite3_stmt *statement = NULL;
    int result = sqlite3_prepare_v2(db, "select kind,common from decks where id=?", -1, &statement, NULL);
    if (result == SQLITE_OK) result = sqlite3_bind_int64(statement, 1, deck_id);
    if (result == SQLITE_OK) result = sqlite3_step(statement);
    if (result == SQLITE_ROW)
        result = decode_config_id(sqlite3_column_blob(statement, 0), sqlite3_column_bytes(statement, 0), &output->config_id) &&
                 decode_common(sqlite3_column_blob(statement, 1), sqlite3_column_bytes(statement, 1), output) ? SQLITE_OK : SQLITE_MISMATCH;
    else if (result == SQLITE_DONE) result = SQLITE_NOTFOUND;
    sqlite3_finalize(statement);
    if (result != SQLITE_OK) return result;
    statement = NULL;
    result = sqlite3_prepare_v2(db, "select config from deck_config where id=?", -1, &statement, NULL);
    if (result == SQLITE_OK) result = sqlite3_bind_int64(statement, 1, output->config_id);
    if (result == SQLITE_OK) result = sqlite3_step(statement);
    if (result == SQLITE_ROW)
        result = decode_settings(sqlite3_column_blob(statement, 0), sqlite3_column_bytes(statement, 0), output) ? SQLITE_OK : SQLITE_MISMATCH;
    else if (result == SQLITE_DONE) result = SQLITE_NOTFOUND;
    sqlite3_finalize(statement);
    if (result != SQLITE_OK) return result;
    statement = NULL;
    result = sqlite3_prepare_v2(db, "select cast(val as text) from config where key='fsrs'", -1, &statement, NULL);
    if (result == SQLITE_OK) result = sqlite3_step(statement);
    if (result == SQLITE_ROW) {
        const unsigned char *value = sqlite3_column_text(statement, 0);
        output->scheduler.fsrs_enabled = value && !strcmp((const char *)value, "true");
        result = SQLITE_OK;
    } else if (result == SQLITE_DONE) {
        output->scheduler.fsrs_enabled = false;
        result = SQLITE_OK;
    }
    sqlite3_finalize(statement);
    return result;
}
