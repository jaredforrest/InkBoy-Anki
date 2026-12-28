#pragma once

/* Checkpoints are copied only while the emulator is paused. SD I/O never holds
 * core_lock. A failed write keeps the live state dirty for a later retry. */
/* The real-time worker owns emulator locks and PSRAM. Rust owns the menu
 * policy and the decision to clear or preserve the dirty checkpoint. */
bool inkboy_game_state_dirty(void) { return state_dirty; }
void inkboy_game_mark_dirty(bool dirty) { state_dirty = dirty; }
bool inkboy_game_persist(void) { return persist(); }

esp_err_t inkboy_game_write_state(unsigned slot)
{
    size_t size = gb_emulator_state_size();
    uint8_t *data = heap_caps_malloc(size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    if (!data) return ESP_ERR_NO_MEM;
    xSemaphoreTake(core_lock, portMAX_DELAY);
    bool copied = gb_emulator_state_copy(data, size);
    xSemaphoreGive(core_lock);
    esp_err_t error = ESP_FAIL;
    if (copied) {
        error = slot ? game_storage_save_slot(&current_game, slot, current_rom_crc, current_rom_size, data, size)
                     : game_storage_save_state(&current_game, current_rom_crc, current_rom_size, data, size);
    }
    heap_caps_free(data);
    if (!error) {
        if (slot) ESP_LOGI(TAG, "SLOT_SAVED,slot,%u,bytes,%zu", slot, size);
        else ESP_LOGI(TAG, "STATE_SAVED,game,%s,bytes,%zu", current_game.name, size);
    } else if (!slot) {
        ESP_LOGE(TAG, "STATE_SAVE_FAILED,error,%d", error);
    }
    return error;
}

esp_err_t inkboy_game_read_state(unsigned slot)
{
    size_t size = gb_emulator_state_size();
    uint8_t *data = heap_caps_malloc(size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    esp_err_t error = ESP_ERR_NO_MEM;
    if (data) {
        error = slot ? game_storage_load_slot(&current_game, slot, current_rom_crc, current_rom_size, data, size)
                     : game_storage_load_state(&current_game, current_rom_crc, current_rom_size, data, size);
    }
    if (!error) {
        xSemaphoreTake(core_lock, portMAX_DELAY);
        if (!gb_emulator_state_load(data, size)) error = ESP_ERR_INVALID_STATE;
        else if (slot && save_size) {
            /* A manually restored cartridge RAM must replace the battery file. */
            if (gb_emulator_save_copy(save_worker_buffer, save_worker_size)) save_worker_pending = true;
            else error = ESP_FAIL;
        }
        xSemaphoreGive(core_lock);
    }
    heap_caps_free(data);
    if (!error) {
        if (slot) ESP_LOGI(TAG, "SLOT_LOADED,slot,%u,bytes,%zu", slot, size);
        else ESP_LOGI(TAG, "STATE_LOADED,game,%s,bytes,%zu", current_game.name, size);
    }
    return error;
}

esp_err_t game_session_slot_exists(unsigned slot, bool *exists)
{
    if (!exists || slot < 1 || slot > GAME_SESSION_SLOT_COUNT) return ESP_ERR_INVALID_ARG;
    *exists = false;
    if (!game_ready) return ESP_ERR_INVALID_STATE;
    return game_storage_has_slot(&current_game, slot, current_rom_crc, current_rom_size,
                                 gb_emulator_state_size(), exists);
}
