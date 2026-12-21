#ifndef INKBOY_REVIEW_JOURNAL_H
#define INKBOY_REVIEW_JOURNAL_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* Each record is a complete review transaction, containing the resulting card,
 * revlog entry and deck-stat delta. The format is versioned and checksummed. */
#define ANKI_JOURNAL_MAX_RECORD 16384u

typedef bool (*anki_journal_visit_t)(void *context, const void *record, size_t length);

typedef enum {
    ANKI_JOURNAL_OK = 0,
    ANKI_JOURNAL_IO,
    ANKI_JOURNAL_CORRUPT,
    ANKI_JOURNAL_TORN_TAIL,
    ANKI_JOURNAL_STOPPED,
} anki_journal_result_t;

anki_journal_result_t anki_journal_scan(const char *path, anki_journal_visit_t visit,
                                        void *context, uint64_t *valid_bytes);
anki_journal_result_t anki_journal_append(const char *path, const void *record, size_t length);
/* Explicitly discard an incomplete last record only; never discard bad CRC. */
anki_journal_result_t anki_journal_recover_tail(const char *path);
#endif
