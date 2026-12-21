#include "esp_transport.h"
#include "esp_log.h"
#include "collection.h"
#include "deck_config.h"
#include "review_journal.h"
#include <zstd.h>

static int fake_open(void *context, const char *method, const char *header, const void *body, size_t len)
{
    (void)context; (void)method; (void)header; (void)body; (void)len; return -1;
}
static int fake_read(void *context, void *body, size_t len)
{
    (void)context; (void)body; (void)len; return -1;
}
static void fake_close(void *context) { (void)context; }
static bool fake_sink(void *context, const void *body, size_t len)
{
    (void)context; (void)body; (void)len; return false;
}

/* Build-only probe, intentionally avoids live network and storage writes. */
void app_main(void)
{
    anki_esp_context_t context = {.endpoint = "https://sync.ankiweb.net"};
    anki_transport_t transport = anki_esp_transport(&context);
    ESP_LOGI("anki-probe", "zstd %s, transport ready: %d", ZSTD_versionString(), transport.open != NULL);
    transport = (anki_transport_t){NULL, fake_open, fake_read, fake_close};
    bool wire = anki_wire_request(&transport, "meta", "{}", "{}", 2, 1024, fake_sink, NULL);
    ESP_LOGI("anki-probe", "fake transport rejected: %d", !wire);
    anki_schedule_config_t config;
    anki_schedule_defaults(&config);
    anki_scheduled_card_t card = {0};
    anki_schedule_time_t time = {.now = 1800000000, .seconds_until_rollover = 3600};
    anki_review_result_t result;
    ESP_LOGI("anki-probe", "scheduler ready: %d", anki_schedule_review(&config, &card, &time, 3, &result));
    sqlite3 *db;
    if (anki_collection_open("/sdcard/inkboy/collection.anki2", &db) == SQLITE_OK) {
        anki_deck_config_t settings;
        anki_deck_config_read(db, 1, &settings);
        sqlite3_close(db);
    }
    uint64_t length;
    ESP_LOGI("anki-probe", "journal status: %d", anki_journal_scan("/sdcard/inkboy/reviews.log", NULL, NULL, &length));
}
