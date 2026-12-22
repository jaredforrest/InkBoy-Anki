#ifndef INKBOY_COLLECTION_H
#define INKBOY_COLLECTION_H
#include <sqlite3.h>
#include <stdint.h>
#include <stdbool.h>
#include "template_layout.h"

typedef struct {
    int64_t id, note_id, deck_id;
    int ordinal, type, queue, due, interval, factor, reps, lapses, remaining;
    char *data;
    char *fields;
    char *deck_name;
    int64_t modified, original_deck_id;
    int usn, original_due, flags;
    char layout[ANKI_LAYOUT_CAPACITY];
} anki_card_t;

int anki_collection_open(const char *path, sqlite3 **db);
int anki_collection_card(sqlite3 *db, int64_t card_id, anki_card_t *card);
void anki_card_clear(anki_card_t *card);
#endif
