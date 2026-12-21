#ifndef INKBOY_DECK_WIRE_H
#define INKBOY_DECK_WIRE_H
#include <sqlite3.h>
#include <cJSON.h>
#include <stdint.h>
#include <stdbool.h>

/* Serialize the complete normal deck in schema-11 wire form. */
cJSON *anki_deck_wire(sqlite3 *db, int64_t deck_id);
bool anki_deck_add_review(cJSON *deck, uint32_t day, unsigned new_delta,
                          unsigned review_delta, uint32_t milliseconds, int64_t mtime);
#endif
