#include "review_journal.h"
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define HEADER_SIZE 12u
static const unsigned char magic[4] = {'I','B','R',1};

static void put_u32(unsigned char *p, uint32_t value)
{
    for (unsigned i = 0; i < 4; i++) p[i] = (unsigned char)(value >> (8 * i));
}
static uint32_t get_u32(const unsigned char *p)
{
    uint32_t result = 0;
    for (unsigned i = 0; i < 4; i++) result |= (uint32_t)p[i] << (8 * i);
    return result;
}
static uint32_t crc32(const void *data, size_t length)
{
    const unsigned char *p = data;
    uint32_t crc = UINT32_MAX;
    while (length--) {
        crc ^= *p++;
        for (unsigned bit = 0; bit < 8; bit++)
            crc = (crc >> 1) ^ ((crc & 1) ? UINT32_C(0xedb88320) : 0);
    }
    return ~crc;
}

static anki_journal_result_t scan_file(FILE *file, anki_journal_visit_t visit,
                                       void *context, uint64_t *valid_bytes)
{
    unsigned char header[HEADER_SIZE];
    *valid_bytes = 0;
    for (;;) {
        size_t n = fread(header, 1, sizeof(header), file);
        if (ferror(file)) return ANKI_JOURNAL_IO;
        if (!n) return ANKI_JOURNAL_OK;
        if (n != sizeof(header)) return ANKI_JOURNAL_TORN_TAIL;
        uint32_t length = get_u32(header + 4);
        if (memcmp(header, magic, 4) || !length || length > ANKI_JOURNAL_MAX_RECORD)
            return ANKI_JOURNAL_CORRUPT;
        unsigned char *record = malloc(length);
        if (!record) return ANKI_JOURNAL_IO;
        n = fread(record, 1, length, file);
        anki_journal_result_t result = ANKI_JOURNAL_OK;
        if (ferror(file)) result = ANKI_JOURNAL_IO;
        else if (n != length) result = ANKI_JOURNAL_TORN_TAIL;
        else if (crc32(record, length) != get_u32(header + 8)) result = ANKI_JOURNAL_CORRUPT;
        else {
            *valid_bytes += sizeof(header) + length;
            if (visit && !visit(context, record, length)) result = ANKI_JOURNAL_STOPPED;
        }
        free(record);
        if (result != ANKI_JOURNAL_OK) return result;
    }
}

anki_journal_result_t anki_journal_scan(const char *path, anki_journal_visit_t visit,
                                        void *context, uint64_t *valid_bytes)
{
    if (!path || !valid_bytes) return ANKI_JOURNAL_IO;
    *valid_bytes = 0;
    FILE *file = fopen(path, "rb");
    if (!file) return errno == ENOENT ? ANKI_JOURNAL_OK : ANKI_JOURNAL_IO;
    anki_journal_result_t result = scan_file(file, visit, context, valid_bytes);
    if (fclose(file) && result == ANKI_JOURNAL_OK) result = ANKI_JOURNAL_IO;
    return result;
}

anki_journal_result_t anki_journal_recover_tail(const char *path)
{
    uint64_t valid;
    anki_journal_result_t result = anki_journal_scan(path, NULL, NULL, &valid);
    if (result != ANKI_JOURNAL_TORN_TAIL) return result;
    int fd = open(path, O_WRONLY);
    if (fd < 0) return ANKI_JOURNAL_IO;
    bool ok = (uint64_t)(off_t)valid == valid && ftruncate(fd, (off_t)valid) == 0 && fsync(fd) == 0;
    if (close(fd)) ok = false;
    return ok ? ANKI_JOURNAL_OK : ANKI_JOURNAL_IO;
}

anki_journal_result_t anki_journal_append(const char *path, const void *record, size_t length)
{
    if (!path || !record || !length || length > ANKI_JOURNAL_MAX_RECORD) return ANKI_JOURNAL_IO;
    uint64_t valid;
    anki_journal_result_t state = anki_journal_scan(path, NULL, NULL, &valid);
    if (state != ANKI_JOURNAL_OK) return state;
    FILE *file = fopen(path, "ab");
    if (!file) return ANKI_JOURNAL_IO;
    unsigned char header[HEADER_SIZE];
    memcpy(header, magic, 4);
    put_u32(header + 4, (uint32_t)length);
    put_u32(header + 8, crc32(record, length));
    bool ok = fwrite(header, 1, sizeof(header), file) == sizeof(header) &&
              fwrite(record, 1, length, file) == length && fflush(file) == 0 && fsync(fileno(file)) == 0;
    if (fclose(file)) ok = false;
    return ok ? ANKI_JOURNAL_OK : ANKI_JOURNAL_IO;
}
