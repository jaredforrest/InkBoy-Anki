#pragma once

static bool render_test_card(anki_card_t card, unsigned i) {
    bool ok = true;
    int64_t start;
    for (unsigned side = 0; side < 2; side++) {
        unsigned pages = 1;
        for (unsigned page = 0; page < pages; page++) {
            start = esp_timer_get_time();
            ok = inkboy_render_card(PROD_ROOT "/fonts", card.deck_name, card.fields, side, page,
                                    &pages, screen_panel());
            int64_t rendered = esp_timer_get_time();
            if (ok) {
                screen_draw_anki_footer(screen_panel(), side, 2, page, pages, false);
                ok = screen_present(true);
            }
            ESP_LOGI(TAG, "CARD_PAGE deck=%u side=%u page=%u ok=%d render_ms=%lld display_ms=%lld",
                     i, side, page, ok, (long long)((rendered - start) / 1000),
                     (long long)((esp_timer_get_time() - rendered) / 1000));
            memory("rendered");
            if (!ok)
                break;
            vTaskDelay(pdMS_TO_TICKS(250));
        }
        if (!ok)
            break;
    }
    return ok;
}
static bool review_test_deck(const char *name, unsigned i) {
    int64_t start;
    anki_study_session_t study;
    anki_card_t card = {0};
    anki_deck_config_t deck;
    start = esp_timer_get_time();
    int status = anki_study_open(&study, TEST_ROOT "/collection.anki2", TEST_ROOT "/reviews.log",
                                 time(NULL), 0);
    if (status != SQLITE_OK) {
        ESP_LOGE(TAG, "STUDY_OPEN_FAILED %d", status);
        return false;
    }
    status = anki_study_next(&study, name, &card, &deck);
    ESP_LOGI(TAG, "NEXT_CARD %s %d MS %lld", name, status,
             (long long)((esp_timer_get_time() - start) / 1000));
    if (status != SQLITE_OK) {
        anki_study_close(&study);
        return false;
    }
    memory("card_loaded");
    bool ok = render_test_card(card, i);
    struct timeval t;
    gettimeofday(&t, NULL);
    start = esp_timer_get_time();
    if (ok)
        ok = anki_study_grade(&study, TEST_ROOT "/reviews.log", &card, &deck,
                              (int64_t)t.tv_sec * 1000 + t.tv_usec / 1000, 3, 1200);
    ESP_LOGI(TAG, "OFFLINE_GRADE %u %d MS %lld", i, ok,
             (long long)((esp_timer_get_time() - start) / 1000));
    anki_card_clear(&card);
    anki_study_close(&study);
    return ok;
}
static bool offline_reviews(void) {
    memory("offline");
    const char *decks[] = {"Mandarin Bridge", "Unit Conversions"};
    for (unsigned i = 0; i < 2; i++) {
        if (!review_test_deck(decks[i], i))
            return false;
    }
    return true;
}
static void run_anki(void) {
    test_config_t config;
    if (!mount() || !test_config(&config, false)) {
        ESP_LOGE(TAG, "ANKI_TEST_CONFIG_FAILED");
        return;
    }
    display_config_t prior = display_config_get(), mono = prior;
    mono.mode = DISPLAY_DITHERED;
    display_config_set(&mono);
    cJSON_Hooks hooks = {.malloc_fn = external_alloc, .free_fn = free};
    cJSON_InitHooks(&hooks);
    memory("before_wifi");
    int64_t start = esp_timer_get_time();
    if (!anki_wifi_start(config.ssid, config.password)) {
        ESP_LOGE(TAG, "TEST_WIFI_FAILED");
        goto done;
    }
    ESP_LOGI(TAG, "WIFI_MS %lld", (long long)((esp_timer_get_time() - start) / 1000));
    memory("wifi");
    if (!snpt()) {
        ESP_LOGE(TAG, "TEST_SNTP_FAILED");
        goto wifi_done;
    }
    local_transport_t local = {.endpoint = config.endpoint};
    char session[33];
    snprintf(session, sizeof(session), "test-%08lx", (unsigned long)esp_random());
    anki_sync_client_t client = {.transport = {&local, open_local, read_local, close_local},
                                 .key = config.key,
                                 .session = session};
    unsigned uploaded = 0;
    start = esp_timer_get_time();
    bool ok =
        anki_sync_refresh(&client, TEST_ROOT "/collection.anki2", TEST_ROOT "/reviews.log",
                          TEST_ROOT "/collection.new", TEST_ROOT "/collection.previous", &uploaded);
    ESP_LOGI(TAG, "INITIAL_SYNC %d MS %lld uploaded %u", ok,
             (long long)((esp_timer_get_time() - start) / 1000), uploaded);
    memory("download");
    anki_wifi_stop();
    if (!ok)
        goto done;
    if (!offline_reviews())
        goto done;
    if (!anki_wifi_start(config.ssid, config.password))
        goto done;
    start = esp_timer_get_time();
    snprintf(session, sizeof(session), "test-%08lx", (unsigned long)esp_random());
    ok =
        anki_sync_refresh(&client, TEST_ROOT "/collection.anki2", TEST_ROOT "/reviews.log",
                          TEST_ROOT "/collection.new", TEST_ROOT "/collection.previous", &uploaded);
    ESP_LOGI(TAG, "UPLOAD_SYNC %d MS %lld uploaded %u", ok,
             (long long)((esp_timer_get_time() - start) / 1000), uploaded);
    memory("upload");
wifi_done:
    anki_wifi_stop();
done:
    memory("finished");
    display_config_set(&prior);
    ESP_LOGI(TAG, "ANKI_TEST_FINISHED");
}
