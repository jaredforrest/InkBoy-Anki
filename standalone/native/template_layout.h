#ifndef INKBOY_TEMPLATE_LAYOUT_H
#define INKBOY_TEMPLATE_LAYOUT_H
#include <stdbool.h>
#include <stdint.h>
#include <sqlite3.h>
#define ANKI_LAYOUT_CAPACITY 1024

/* Returns an explicit card-template layout or a safely inferred simple layout.
 * A false result leaves the output empty. Cloze models are excluded. */
bool anki_template_layout(sqlite3 *db, int64_t model, unsigned ordinal,
                          bool infer, char out[ANKI_LAYOUT_CAPACITY]);
#endif
