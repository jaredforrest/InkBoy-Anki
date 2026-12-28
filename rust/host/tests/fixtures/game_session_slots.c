#include "game_session.c"
#include <assert.h>
#include "fake_game_storage.h"
#include "fake_gb_emulator.h"
#include "host_fakes.h"
#include "host_panel.h"
#include "fake_menu.h"

static const char *pick, *shown_title;
static char shown[128];
static unsigned menus;
static int choose(const char *title, const char *subtitle, const char *const *items, unsigned count,
                  unsigned *selected, int *direction) {
    (void)subtitle;
    (void)selected;
    (void)direction;
    if (menus++)
        return -1; /* Back out of whatever the first choice opened. */
    shown_title = title;
    shown[0] = 0;
    int choice = -1;
    for (unsigned i = 0; i < count; ++i) {
        strcat(strcat(shown, items[i]), "|");
        if (pick && !strcmp(items[i], pick))
            choice = (int)i;
    }
    return choice;
}
static bool start_with(const char *item) {
    pick = item;
    menus = 0;
    shown[0] = 0;
    return choose_start();
}

static void save_slots(void) {
    bool exists = true;
    assert(game_session_slot_exists(0, &exists) == ESP_ERR_INVALID_ARG);
    assert(game_session_slot_exists(1, &exists) == ESP_OK && !exists);
    assert(!game_session_save_slot(4) && !game_session_load_slot(0));
    fake_gb.live_state[0] = 11;
    state_dirty = true;
    assert(game_session_save_slot(1) && state_dirty && !fake_storage.state_writes);
    fake_gb.live_state[0] = 22;
    assert(game_session_save_slot(3));
    assert(game_session_has_slot(1) && !game_session_has_slot(2) && game_session_has_slot(3));
    fake_storage.save_slot_error = ESP_FAIL;
    assert(!game_session_save_slot(1) && fake_storage.slots[0][0] == 11);
    fake_storage.save_slot_error = ESP_OK;
}

static void load_slots(void) {
    fake_gb.live_state[0] = 33;
    assert(!game_session_load_slot(2) && fake_gb.live_state[0] == 33);
    fake_gb.state_load_fails = true;
    assert(!game_session_load_slot(1) && fake_gb.live_state[0] == 33);
    fake_gb.state_load_fails = false;
    assert(game_session_load_slot(1) && fake_gb.live_state[0] == 11 && state_dirty);
    assert(save_worker_pending);
    assert(game_session_ensure_saved() && fake_storage.state_writes && !save_worker_pending);
    assert(fake_storage.slots[2][0] == 22 && !host_mutexes_held);
}

static void start_menu(void) {
    /* The start menu offers what is there, and says so when the automatic save is unreadable. */
    const esp_err_t readable = fake_storage.has_state_error;
    fake_storage.has_state_error = ESP_FAIL;
    assert(!start_with(NULL) && !strcmp(shown_title, "SAVE UNAVAILABLE"));
    assert(!strcmp(shown, "BACK|LOAD STATE|START NEW|VIDEO SETTINGS|"));
    assert(start_with("START NEW") && !start_with("LOAD STATE") && menus > 1);
    fake_storage.has_state_error = readable;
    fake_storage.has_state = false;
    assert(!start_with(NULL) && !strcmp(shown_title, "SAVED GAME"));
    assert(!strcmp(shown, "LOAD STATE|START NEW|VIDEO SETTINGS|BACK|"));
    fake_storage.has_state = true;
    assert(!start_with(NULL) &&
           !strcmp(shown, "CONTINUE SAVED|START NEW|LOAD STATE|VIDEO SETTINGS|BACK|"));
    memset(fake_storage.has_slot, 0, sizeof(fake_storage.has_slot));
    assert(!start_with(NULL) && !strcmp(shown, "CONTINUE SAVED|START NEW|VIDEO SETTINGS|BACK|"));
    fake_storage.has_state = false;
    assert(start_with(NULL) && !menus);
}

int main(void) {
    fake_menu_hook = choose;
    host_fakes_reset();
    host_panel_reset();
    fake_gb_reset();
    fake_storage_reset();
    strcpy(host_task_autorun_name, "game_save");
    assert(game_session_start());
    fake_gb.rom_save_size = fake_gb.save_size = 16;
    game_entry_t game = {"test.gb"};
    assert(load_game(&game) && game_ready);
    save_slots();
    load_slots();
    start_menu();
    return 0;
}
