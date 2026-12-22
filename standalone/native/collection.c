#include "collection.h"
#include "snapshot_vfs.h"
#include <stdlib.h>
#include <string.h>

int anki_collection_open(const char *path, sqlite3 **db)
{
    if (!path || !db) return SQLITE_MISUSE;
    *db = NULL;
    int result = snapshot_vfs_register();
    if (result == SQLITE_OK)
        result = sqlite3_open_v2(path, db, SQLITE_OPEN_READONLY, "inkboy_snapshot");
    if (result == SQLITE_OK)
        result = sqlite3_exec(*db, "pragma query_only=on; pragma cache_size=-128;", NULL, NULL, NULL);
    if (result != SQLITE_OK && *db) {
        sqlite3_close(*db);
        *db = NULL;
    }
    return result;
}

static char *copy_text(sqlite3_stmt *statement, int column)
{
    const unsigned char *text = sqlite3_column_text(statement, column);
    int bytes = sqlite3_column_bytes(statement, column);
    if (!text || bytes < 0 || bytes > 1024 * 1024) return NULL;
    char *copy = malloc((size_t)bytes + 1);
    if (copy) {
        memcpy(copy, text, (size_t)bytes);
        copy[bytes] = 0;
    }
    return copy;
}

void anki_card_clear(anki_card_t *card)
{
    if (!card) return;
    free(card->deck_name);
    free(card->data);
    free(card->fields);
    memset(card, 0, sizeof(*card));
}

int anki_collection_card(sqlite3 *db, int64_t card_id, anki_card_t *card)
{
    if (!db || !card) return SQLITE_MISUSE;
    memset(card, 0, sizeof(*card));
    sqlite3_stmt *statement = NULL;
    const char *sql = "select c.id,c.nid,c.did,c.ord,c.type,c.queue,c.due,c.ivl,c.factor,"
                      "c.reps,c.lapses,c.left,c.data,n.flds,d.name,c.mod,c.odid,c.usn,c.odue,c.flags,n.mid from cards c "
                      "join notes n on n.id=c.nid join decks d on d.id=c.did where c.id=?";
    int result = sqlite3_prepare_v2(db, sql, -1, &statement, NULL);
    if (result == SQLITE_OK) result = sqlite3_bind_int64(statement, 1, card_id);
    if (result == SQLITE_OK) result = sqlite3_step(statement);
    if (result == SQLITE_ROW) {
        card->id = sqlite3_column_int64(statement, 0);
        card->note_id = sqlite3_column_int64(statement, 1);
        card->deck_id = sqlite3_column_int64(statement, 2);
        card->ordinal = sqlite3_column_int(statement, 3);
        card->type = sqlite3_column_int(statement, 4);
        card->queue = sqlite3_column_int(statement, 5);
        card->due = sqlite3_column_int(statement, 6);
        card->interval = sqlite3_column_int(statement, 7);
        card->factor = sqlite3_column_int(statement, 8);
        card->reps = sqlite3_column_int(statement, 9);
        card->lapses = sqlite3_column_int(statement, 10);
        card->remaining = sqlite3_column_int(statement, 11);
        card->data = copy_text(statement, 12);
        card->fields = copy_text(statement, 13);
        card->deck_name = copy_text(statement, 14);
        card->modified = sqlite3_column_int64(statement, 15);
        card->original_deck_id = sqlite3_column_int64(statement, 16);
        card->usn = sqlite3_column_int(statement, 17);
        card->original_due = sqlite3_column_int(statement, 18);
        card->flags = sqlite3_column_int(statement, 19);
        result = card->data && card->fields && card->deck_name ? SQLITE_OK : SQLITE_NOMEM;
        if (result == SQLITE_OK) {
            bool legacy = card->ordinal == 0 && (strstr(card->deck_name, "Mandarin Bridge") ||
                strstr(card->deck_name, "Unit Conversions") || strstr(card->fields, "inkboy:v1:"));
            (void)anki_template_layout(db, sqlite3_column_int64(statement, 20), (unsigned)card->ordinal,
                                       !legacy, card->layout);
        }
    } else if (result == SQLITE_DONE) {
        result = SQLITE_NOTFOUND;
    }
    sqlite3_finalize(statement);
    if (result != SQLITE_OK) anki_card_clear(card);
    return result;
}
