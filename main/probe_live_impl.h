#pragma once

static bool render_live_card(const anki_card_t *card) {
    bool ok = true;
    int64_t start;
    for (unsigned side = 0; side < 2 && ok; side++) {
        unsigned pages = 1, audio = 0, source = 0;
        start = esp_timer_get_time();
        ok = inkboy_render_card_with_media(PROD_ROOT "/fonts", card->deck_name, card->fields,
                                           card->layout, side, 0, &pages, &audio, &source,
                                           screen_panel());
        int64_t end = esp_timer_get_time();
        if (ok) {
            screen_draw_anki_footer(screen_panel(), side, 2, 0, pages, false);
            ok = screen_present(true);
        }
        ESP_LOGI(TAG, "LIVE_RENDER side=%u success=%d render_ms=%lld display_ms=%lld", side, ok,
                 (long long)((end - start) / 1000),
                 (long long)((esp_timer_get_time() - end) / 1000));
        memory("live_render");
    }
    return ok;
}
static bool render_live_database(void) {
    bool ok;
    sqlite3 *db = NULL;
    ok = anki_collection_open(TEST_ROOT "/live.anki2", &db) == SQLITE_OK;
    if (ok) {
        sqlite3_stmt *stmt = NULL;
        ok = sqlite3_prepare_v2(db, "SELECT min(id) FROM cards GROUP BY did LIMIT 6", -1, &stmt,
                                NULL) == SQLITE_OK;
        unsigned rendered = 0;
        while (ok && sqlite3_step(stmt) == SQLITE_ROW) {
            anki_card_t card = {0};
            if (anki_collection_card(db, sqlite3_column_int64(stmt, 0), &card) != SQLITE_OK) {
                ok = false;
                break;
            }
            ok = render_live_card(&card);
            anki_card_clear(&card);
            if (ok)
                rendered++;
        }
        sqlite3_finalize(stmt);
        sqlite3_close(db);
        ESP_LOGI(TAG, "LIVE_RENDERED_DECKS %u", rendered);
        ok = ok && rendered > 0;
    }
    return ok;
}
static void run_live(void) {
    test_config_t config;
    if (!mount() || !test_config(&config, true)) {
        ESP_LOGE(TAG, "LIVE_CONFIG_FAILED");
        return;
    }
    memory("before_live_tls");
    if (!anki_wifi_start(config.ssid, config.password)) {
        ESP_LOGE(TAG, "LIVE_WIFI_FAILED");
        return;
    }
    if (!snpt()) {
        ESP_LOGE(TAG, "LIVE_SNTP_FAILED");
        anki_wifi_stop();
        return;
    }
    (void)clock_set_utc(time(NULL));
    anki_esp_context_t context = {.endpoint = "https://sync.ankiweb.net"};
    char session[33];
    snprintf(session, sizeof(session), "test-%08lx", (unsigned long)esp_random());
    anki_sync_client_t client = {
        .transport = anki_esp_transport(&context), .key = config.key, .session = session};
    int64_t start = esp_timer_get_time();
    cJSON *req = cJSON_Parse("{\"v\":11,\"cv\":\"anki,26.11 (InkBoy-dev),linux\"}");
    cJSON *meta = anki_sync_json(&client, "meta", req);
    cJSON_Delete(req);
    bool ok = cJSON_IsTrue(cJSON_GetObjectItemCaseSensitive(meta, "cont"));
    cJSON_Delete(meta);
    ESP_LOGI(TAG, "LIVE_META %d MS %lld", ok, (long long)((esp_timer_get_time() - start) / 1000));
    memory("live_meta");
    if (ok) {
        unlink(TEST_ROOT "/live.anki2");
        start = esp_timer_get_time();
        ok = anki_sync_download(&client, TEST_ROOT "/live.anki2");
        ESP_LOGI(TAG, "LIVE_DOWNLOAD %d MS %lld", ok,
                 (long long)((esp_timer_get_time() - start) / 1000));
        memory("live_download");
    }
    anki_wifi_stop();
    memory("live_offline");
    if (ok) {
        ok = render_live_database();
    }
    ESP_LOGI(TAG, "LIVE_TEST_FINISHED %d", ok);
}
