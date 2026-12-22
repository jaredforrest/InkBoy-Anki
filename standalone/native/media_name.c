#include "media_name.h"
#include <inttypes.h>
#include <limits.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static bool field_span(const char *fields, unsigned ordinal, const char **start, const char **end)
{
    if (!fields) return false;
    for (unsigned i = 0; i < ordinal; i++) {
        fields = strchr(fields, 31);
        if (!fields) return false;
        fields++;
    }
    *start = fields;
    *end = strchr(fields, 31);
    if (!*end) *end = fields + strlen(fields);
    return *end > *start;
}

static uint64_t hash_bytes(uint64_t hash, const char *start, const char *end)
{
    for (const unsigned char *p = (const unsigned char *)start; p < (const unsigned char *)end; p++) {
        hash ^= *p;
        hash *= UINT64_C(1099511628211);
    }
    return hash;
}

bool inkboy_media_name_with_source(const char *fields, unsigned ordinal, unsigned source, char *name, size_t capacity)
{
    if (!fields || !name || capacity < 21) return false;
    const char *start, *end;
    uint64_t hash = UINT64_C(14695981039346656037);
    if (ordinal != UINT_MAX && field_span(fields, ordinal, &start, &end)) {
        const char *tag = strstr(start, "[sound:");
        if (tag && tag < end && end - tag >= 8) {
            tag += 7;
            const char *stop = memchr(tag, ']', (size_t)(end - tag));
            if (stop && stop > tag && stop - tag <= 255) {
                hash = hash_bytes(hash, tag, stop);
                return snprintf(name, capacity, "%016" PRIx64 ".pcm", hash) == 20;
            }
        }
    }

    /* A template can also nominate any text field for local speech generation. */
    if (source == UINT_MAX || !field_span(fields, source, &start, &end)) return false;
    const char prefix[] = "tts:";
    hash = hash_bytes(hash, prefix, prefix + sizeof(prefix) - 1);
    hash = hash_bytes(hash, start, end);
    return snprintf(name, capacity, "%016" PRIx64 ".pcm", hash) == 20;
}

/* Legacy callers used the original two recorded/fallback field pairs. */
bool inkboy_media_name(const char *fields, unsigned ordinal, char *name, size_t capacity)
{
    unsigned source = ordinal == 4 ? 0 : ordinal == 6 ? 5 : UINT_MAX;
    return inkboy_media_name_with_source(fields, ordinal, source, name, capacity);
}
