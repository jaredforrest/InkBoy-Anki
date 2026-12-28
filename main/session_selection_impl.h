#pragma once

/* A preflighted ROM is not a playable selection until the user chooses
 * Continue, Start New, or a manual slot. Keep its allocation for the core
 * until the next init, but do not expose it on Home after cancellation. */
static void cancel_game_selection(void)
{
    game_ready = false;
    state_dirty = false;
}

/* Serialize the paused core before releasing its internal graphics buffers.
 * The existing checkpoint also remains available if restoring in RAM fails. */
bool game_session_suspend_for_anki(void)
{
    if (!game_ready) return true;
    if (!game_session_ensure_saved()) return false;
    xSemaphoreTake(core_lock, portMAX_DELAY);
    suspended_size = gb_emulator_state_size();
    suspended_state = heap_caps_malloc(suspended_size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    bool ok = suspended_state && gb_emulator_state_copy(suspended_state, suspended_size);
    if (ok) gb_emulator_shutdown();
    xSemaphoreGive(core_lock);
    if (!ok) {
        heap_caps_free(suspended_state);
        suspended_state = NULL;
        suspended_size = 0;
        menu_notice("MEMORY ERROR", "COULD NOT PAUSE GAME", "TRY AGAIN");
    }
    return ok;
}

void game_session_resume_after_anki(void)
{
    if (!suspended_state) return;
    xSemaphoreTake(core_lock, portMAX_DELAY);
    bool ok = gb_emulator_init(current_rom, current_rom_size) &&
              gb_emulator_state_load(suspended_state, suspended_size);
    xSemaphoreGive(core_lock);
    heap_caps_free(suspended_state);
    suspended_state = NULL;
    suspended_size = 0;
    if (!ok) {
        game_ready = false;
        menu_notice("RESUME ERROR", "SAVED CHECKPOINT KEPT", "RESELECT GAME");
    }
}

bool inkboy_game_install(const game_entry_t *entry, uint8_t *rom, size_t rom_size,
                         uint8_t *candidate_save, size_t candidate_size,
                         uint8_t *candidate_snapshot, bool have_save, size_t loaded_size)
{
    /* ROM/save preflight finished with the previous paused game still intact. */
    xSemaphoreTake(core_lock, portMAX_DELAY);
    bool ok = gb_emulator_init(rom, rom_size);
    if (ok) ESP_LOGI(TAG, "PLAYER_GRAPHICS,ram,%s", esp_ptr_external_ram(gb_emulator_pixels()) ? "external" : "internal");
    if (ok) ok = gb_emulator_save_size() == candidate_size;
    if (ok && have_save) ok = gb_emulator_save_load(candidate_save, loaded_size);
    emulated_frames = 0;
    xSemaphoreGive(core_lock);
    heap_caps_free(current_rom); heap_caps_free(candidate_save);
    current_rom = rom; save_size = candidate_size;
    save_worker_configure(candidate_snapshot, candidate_size);
    current_game = *entry; game_ready = ok;
    current_rom_size = rom_size; current_rom_crc = game_storage_crc32(rom, rom_size);
    state_dirty = false;
    game_video_t game_video;
    (void)game_video_load(entry, &game_video);
    display_config_set_game_video(&game_video);
    if (!ok) return false;
    ESP_LOGI(TAG, "PLAYER_READY,game,%s,rom_bytes,%zu,save_bytes,%zu", entry->name, rom_size, save_size);
    return true;
}

extern bool inkboy_game_load(const game_entry_t *entry);
static bool load_game(const game_entry_t *entry) { return inkboy_game_load(entry); }

/* How to begin the loaded game. False when the player backs out of it. */
extern bool inkboy_choose_game_start(const char *name, bool error, bool resumable, bool slots_present);

static bool choose_start(void)
{
    bool resumable = false, slots_present = false;
    const esp_err_t error = game_storage_has_state(&current_game, current_rom_crc, current_rom_size,
                                                   gb_emulator_state_size(), &resumable);
    for (unsigned slot = 1; slot <= GAME_SESSION_SLOT_COUNT; ++slot) {
        bool present = false;
        /* An unreadable slot still needs to be reachable for inspection. */
        if (game_session_slot_exists(slot, &present) || present) slots_present = true;
    }
    return inkboy_choose_game_start(current_game.name, error != ESP_OK, resumable, slots_present);
}

extern bool inkboy_select_game(game_entry_t *games, const char *current,
                               bool (*load)(const game_entry_t *), bool (*choose)(void),
                               void (*cancel)(void));

bool game_session_select(void)
{
    return inkboy_select_game(games, current_game.name, load_game, choose_start, cancel_game_selection);
}

#ifdef INKBOY_PHYSICAL_TEST
bool game_session_physical_benchmark(const uint8_t *rom, size_t size, unsigned duration)
{
    if (!screen_close()) return false;
    uint8_t *test_rom=heap_caps_malloc(size,MALLOC_CAP_SPIRAM|MALLOC_CAP_8BIT);
    if(!test_rom)return false;
    memcpy(test_rom,rom,size);
    xSemaphoreTake(core_lock, portMAX_DELAY);
    bool ok = gb_emulator_init(test_rom, size);
    xSemaphoreGive(core_lock);
    if (!ok) {heap_caps_free(test_rom);return false;}
    save_size = 0;
    atomic_store(&physical_test_frame, 0);
    atomic_store(&physical_test_until, esp_timer_get_time() + (int64_t)duration * 1000000);
    unsigned reason = game_session_play();
    atomic_store(&physical_test_until, 0);
    current_rom = test_rom;
    current_rom_size = size;
    game_ready = true;
    state_dirty = false;
    bool parked = game_session_suspend_for_anki();
    game_session_resume_after_anki();
    ESP_LOGI(TAG, "GAME_SUSPEND_RESTORE %d", parked && game_ready);
    ok = parked && game_ready;
    game_ready = false;
    current_rom = NULL;
    current_rom_size = 0;
    gb_emulator_shutdown();
    heap_caps_free(test_rom);
    state_dirty = false;
    return ok && reason == 1 && !screen_failed();
}
#endif
