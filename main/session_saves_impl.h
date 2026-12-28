#pragma once

/* Snapshots battery RAM under core_lock, then writes from its own buffer so slow FAT I/O never
 * blocks the emulator. Failed snapshots stay pending; ROM changes and unmounts drain it first. */
static bool save_worker_claim(uint32_t *sequence)
{
    xSemaphoreTake(save_worker_lock, portMAX_DELAY);
    if (!save_worker_requested) {
        xSemaphoreGive(save_worker_lock);
        return false; /* A coalesced request left a stale task notification. */
    }
    *sequence = save_worker_issued;
    save_worker_requested = false;
    xSemaphoreGive(save_worker_lock);
    return true;
}

static esp_err_t save_worker_process(void)
{
    esp_err_t result = ESP_OK;
    if (save_size && (!save_worker_buffer || save_worker_size != save_size))
        return ESP_ERR_INVALID_STATE;
    if (save_size) {
        xSemaphoreTake(core_lock, portMAX_DELAY);
        if (gb_emulator_save_dirty()) {
            if (gb_emulator_save_copy(save_worker_buffer, save_size)) {
                gb_emulator_save_clean();
                save_worker_pending = true;
            } else result = ESP_FAIL;
        }
        xSemaphoreGive(core_lock);
    }
    if (result == ESP_OK && save_worker_pending) {
        int64_t started = esp_timer_get_time();
        result = game_storage_save(&current_game, save_worker_buffer, save_worker_size);
        if (result == ESP_OK) save_worker_pending = false;
        else ESP_LOGE(TAG, "SAVE_FAILED: retaining snapshot for retry");
        ESP_LOGI(TAG, "SAVE_ASYNC,result,%d,bytes,%zu,elapsed_us,%" PRId64,
                 result, save_worker_size, esp_timer_get_time()-started);
    }
    return result;
}

static void save_worker(void *unused)
{
    (void)unused;
    for (;;) {
        (void)ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
        uint32_t sequence;
        if (!save_worker_claim(&sequence)) continue;

        esp_err_t result = save_worker_process();
        xSemaphoreTake(save_worker_lock, portMAX_DELAY);
        save_worker_result = result;
        save_worker_completed = sequence;
        xSemaphoreGive(save_worker_lock);
    }
}

static bool save_worker_start(void)
{
    save_worker_lock = xSemaphoreCreateMutex();
    return save_worker_lock &&
        xTaskCreate(save_worker, "game_save", 4096, NULL, 1, &save_worker_task) == pdPASS;
}

/* Called only after ensure_saved() drained the previous game's writer. Takes
 * ownership of the preallocated per-ROM snapshot buffer. */
static void save_worker_configure(uint8_t *buffer, size_t size)
{
    uint8_t *old = save_worker_buffer;
    save_worker_buffer = buffer;
    save_worker_size = size;
    save_worker_pending = false;
    if (old) heap_caps_free(old);
}

static bool save_worker_finished(uint32_t sequence, bool *success)
{
    xSemaphoreTake(save_worker_lock, portMAX_DELAY);
    bool done = save_worker_completed >= sequence;
    if (done) *success = save_worker_result == ESP_OK;
    xSemaphoreGive(save_worker_lock);
    return done;
}

bool game_session_save_idle(void)
{
    if (!save_worker_lock) return true;
    xSemaphoreTake(save_worker_lock, portMAX_DELAY);
    const bool idle = save_worker_completed == save_worker_issued;
    xSemaphoreGive(save_worker_lock);
    return idle;
}

static bool save_worker_request(bool wait)
{
    if (!save_worker_task || !save_worker_lock) return false;
    xSemaphoreTake(save_worker_lock, portMAX_DELAY);
    uint32_t sequence = ++save_worker_issued;
    save_worker_requested = true;
    xSemaphoreGive(save_worker_lock);
    xTaskNotifyGive(save_worker_task);
    if (!wait) return true;
    for (;;) {
        bool success;
        if (save_worker_finished(sequence, &success)) return success;
        vTaskDelay(1);
    }
}

static bool persist(void)
{
    /* Also drain harmless no-battery requests before reusing game/card state. */
    return save_worker_request(true);
}
