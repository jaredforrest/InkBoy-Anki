#ifndef INKBOY_SYNC_CLIENT_H
#define INKBOY_SYNC_CLIENT_H
#include "sync_wire.h"
#include <cJSON.h>

typedef struct {
    anki_transport_t transport;
    const char *key;
    const char *session;
} anki_sync_client_t;

/* A sync session uses a caller-provided random session ID and authenticated key. */
cJSON *anki_sync_json(anki_sync_client_t *client, const char *method, const cJSON *payload);
bool anki_sync_download(anki_sync_client_t *client, const char *new_path);
/* Push unsynced review records against an immutable, freshly downloaded snapshot. */
bool anki_sync_push(anki_sync_client_t *client, const char *snapshot, const char *journal,
                    unsigned *uploaded);
/* Return true only if every complete journal record is confirmed in snapshot. */
bool anki_sync_confirm(const char *snapshot, const char *journal);
/* Recover a previously interrupted snapshot replacement. */
bool anki_sync_recover_snapshot(const char *snapshot, const char *backup);
/* Fetch latest changes, upload pending reviews, verify by downloading again,
 * and publish the new snapshot. Journal is retained until verification. */
bool anki_sync_refresh(anki_sync_client_t *client, const char *snapshot, const char *journal,
                       const char *temporary, const char *backup, unsigned *uploaded);
#endif
