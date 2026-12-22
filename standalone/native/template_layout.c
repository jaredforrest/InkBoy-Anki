#include "template_layout.h"
#include "protobuf.h"
#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static bool copy_format(const void *blob, size_t length, unsigned field, char **out)
{
    if (!blob || !length) return false;
    proto_reader_t reader = {blob, (const uint8_t *)blob + length};
    proto_field_t item;
    int status;
    while ((status = proto_next(&reader, &item)) > 0) {
        if (item.field != field || item.wire != 2) continue;
        if (item.length > 32768 || memchr(item.bytes, 0, item.length)) return false;
        *out = malloc(item.length + 1);
        if (!*out) return false;
        memcpy(*out, item.bytes, item.length);
        (*out)[item.length] = 0;
        return true;
    }
    return false;
}

static bool normal_model(const void *blob, size_t length)
{
    if (!blob || !length) return false;
    proto_reader_t reader = {blob, (const uint8_t *)blob + length};
    proto_field_t item;
    int status;
    while ((status = proto_next(&reader, &item)) > 0)
        if (item.field == 1 && item.wire == 0 && item.integer != 0) return false;
    return status == 0;
}

/* Only HTML comments carry explicit metadata, so the same Anki template
 * renders normally in the desktop and mobile clients. */
static int field_ordinal(sqlite3 *db, int64_t model, const char *name, size_t length);

static bool explicit_layout(sqlite3 *db, int64_t model, const char *front, char out[ANKI_LAYOUT_CAPACITY])
{
    const char *comment = strstr(front, "<!-- inkboy:v2:");
    if (!comment) comment = strstr(front, "<!-- inkboy:v1:");
    if (!comment) return false;
    const char *start = comment + 5;
    const char *end = strstr(start, "-->");
    if (!end) return false;
    while (end > start && isspace((unsigned char)end[-1]))
        end--;
    size_t used = 0;
    for (const char *p = start; p < end;) {
        if (*p == '@' && p + 1 < end && p[1] == '{') {
            const char *field_end = memchr(p + 2, '}', (size_t)(end - p - 2));
            if (!field_end || field_end == p + 2) return false;
            int ordinal = field_ordinal(db, model, p + 2, (size_t)(field_end - p - 2));
            if (ordinal < 0) return false;
            int n = snprintf(out + used, ANKI_LAYOUT_CAPACITY - used, "%d", ordinal);
            if (n < 0 || (size_t)n >= ANKI_LAYOUT_CAPACITY - used) return false;
            used += (size_t)n;
            p = field_end + 1;
        } else {
            if (used + 1 >= ANKI_LAYOUT_CAPACITY) return false;
            out[used++] = *p++;
        }
    }
    out[used] = 0;
    return used != 0;
}

static int field_ordinal(sqlite3 *db, int64_t model, const char *name, size_t length)
{
    sqlite3_stmt *stmt = NULL;
    int result = -1;
    if (sqlite3_prepare_v2(db, "select ord from fields where ntid=? and name COLLATE BINARY=?", -1, &stmt, NULL) == SQLITE_OK &&
        sqlite3_bind_int64(stmt, 1, model) == SQLITE_OK &&
        sqlite3_bind_text(stmt, 2, name, (int)length, SQLITE_STATIC) == SQLITE_OK &&
        sqlite3_step(stmt) == SQLITE_ROW) {
        int ordinal = sqlite3_column_int(stmt, 0);
        if (ordinal >= 0 && ordinal < 32) result = ordinal;
    }
    sqlite3_finalize(stmt);
    return result;
}

/* Infer only field-only templates with harmless markup. Unrecognized filters,
 * conditionals, visible literals and cloze placeholders require metadata.
 * FrontSide on the answer is intentionally omitted, as the question is known. */
static bool infer_side(sqlite3 *db, int64_t model, const char *format, bool answer,
                       char *out, size_t capacity)
{
    size_t used = 0;
    const char *p = format;
    while (*p) {
        if (isspace((unsigned char)*p)) { p++; continue; }
        if (!strncmp(p, "<!--", 4)) {
            const char *end = strstr(p+4, "-->");
            if (!end) return false;
            p = end+3; continue;
        }
        if (*p == '<') {
            const char *end = strchr(p, '>');
            const char *tag = p+1;
            if (*tag == '/') tag++;
            size_t n = strspn(tag, "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ");
            if (!end || !n || (size_t)(end-tag) < n) return false;
            bool safe = (n == 3 && !memcmp(tag,"div",3)) || (n == 4 && !memcmp(tag,"span",4)) ||
                (n == 1 && *tag == 'p') || (n == 2 && (!memcmp(tag,"br",2) || !memcmp(tag,"hr",2)));
            if (!safe) return false;
            const char *attribute = tag+n;
            while (attribute < end && isspace((unsigned char)*attribute)) attribute++;
            if (attribute < end && *attribute == '/' && attribute+1 == end) attribute++;
            if (attribute != end && !(n == 2 && !memcmp(tag,"hr",2) &&
                ((end-attribute == 11 && !memcmp(attribute,"id=\"answer\"",11)) ||
                 (end-attribute == 9 && !memcmp(attribute,"id=answer",9))))) return false;
            p = end+1; continue;
        }
        if (strncmp(p, "{{", 2)) return false;
        const char *start = p+2, *end = strstr(start, "}}");
        if (!end || end == start) return false;
        p = end+2;
        while (start < end && isspace((unsigned char)*start)) start++;
        while (end > start && isspace((unsigned char)end[-1])) end--;
        if (answer && end-start == 9 && !memcmp(start,"FrontSide",9)) continue;
        if (memchr(start, ':', (size_t)(end-start)) || start == end) return false;
        int ordinal = field_ordinal(db, model, start, (size_t)(end-start));
        if (ordinal < 0) return false;
        int n = snprintf(out+used, capacity-used, "%s%d", used ? "," : "", ordinal);
        if (n < 0 || (size_t)n >= capacity-used) return false;
        used += (size_t)n;
    }
    return used != 0;
}

bool anki_template_layout(sqlite3 *db, int64_t model, unsigned ordinal,
                          bool infer, char out[ANKI_LAYOUT_CAPACITY])
{
    out[0] = 0;
    sqlite3_stmt *stmt = NULL;
    char *front = NULL, *back = NULL;
    bool ok = false;
    const char *sql = "select t.config,n.config from templates t join notetypes n on n.id=t.ntid where t.ntid=? and t.ord=?";
    if (sqlite3_prepare_v2(db, sql, -1, &stmt, NULL) == SQLITE_OK &&
        sqlite3_bind_int64(stmt, 1, model) == SQLITE_OK && sqlite3_bind_int(stmt, 2, (int)ordinal) == SQLITE_OK &&
        sqlite3_step(stmt) == SQLITE_ROW &&
        normal_model(sqlite3_column_blob(stmt, 1), (size_t)sqlite3_column_bytes(stmt, 1))) {
        const void *blob = sqlite3_column_blob(stmt, 0);
        size_t length = (size_t)sqlite3_column_bytes(stmt, 0);
        if (copy_format(blob, length, 1, &front)) {
            ok = explicit_layout(db, model, front, out);
            if (!ok && infer) (void)copy_format(blob, length, 2, &back);
        }
    }
    sqlite3_finalize(stmt);
    if (!ok && front && back) {
        char q[96] = {0}, a[96] = {0};
        if (infer_side(db, model, front, false, q, sizeof(q)) && infer_side(db, model, back, true, a, sizeof(a))) {
            int n = snprintf(out, ANKI_LAYOUT_CAPACITY, "inkboy:v1:front=%s;back=%s", q, a);
            ok = n > 0 && n < ANKI_LAYOUT_CAPACITY;
        }
    }
    free(front); free(back);
    if (!ok) out[0] = 0;
    return ok;
}
