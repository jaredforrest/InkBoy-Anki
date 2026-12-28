#include "display_preset_test.h"
#include <assert.h>
#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include "fake_game_storage.h"
#include "host_fakes.h"
#include "preset_json.h"
#include "preset_store.h"

#include "preset_storage_files.h"
#include "preset_listing.h"
#include "preset_writes.h"
static void loads_validate(void) {
    begin();
    display_preset_t d = dithered("Mine", 2, 5), loaded, sentinel;
    put_preset("mine.json", &d);
    display_preset_t g = gray("G", 3);
    put_preset_in(DISPLAY_DITHERED, "wrong-mode.json", &g);
    put_text(DISPLAY_DITHERED, "junk.json", "junk", 4);
    memset(&sentinel, 0xa5, sizeof(sentinel));
    loaded = sentinel;
    assert(preset_store_load(DISPLAY_DITHERED, "mine.json", &loaded) == PRESET_STORE_OK &&
           !strcmp(loaded.name, "Mine") && loaded.white_pulses == 5);
    loaded = sentinel;
    assert(preset_store_load(DISPLAY_DITHERED, "wrong-mode.json", &loaded) == PRESET_STORE_INVALID);
    assert(preset_store_load(DISPLAY_DITHERED, "junk.json", &loaded) == PRESET_STORE_INVALID);
    assert(preset_store_load(DISPLAY_DITHERED, "gone.json", &loaded) == PRESET_STORE_NOT_FOUND);
    assert(preset_store_load(DISPLAY_DITHERED, "../dithered/mine.json", &loaded) ==
           PRESET_STORE_INVALID);
    assert(preset_store_load(DISPLAY_DITHERED, "/mine.json", &loaded) == PRESET_STORE_INVALID);
    assert(preset_store_load(DISPLAY_DITHERED, "mine.txt", &loaded) == PRESET_STORE_INVALID);
    assert(preset_store_load(DISPLAY_DITHERED, ".json", &loaded) == PRESET_STORE_INVALID);
    assert(preset_store_load(DISPLAY_DITHERED, NULL, &loaded) == PRESET_STORE_INVALID);
    assert(!memcmp(&loaded, &sentinel,
                   sizeof(loaded))); /* A rejected load leaves the caller's value alone. */
}

static void no_card(void) {
    begin();
    display_preset_t d = dithered("Mine", 2, 3), saved, loaded;
    put_preset("mine.json", &d);
    fake_storage.mount_error = ESP_FAIL;
    preset_entry_t entries[PRESET_LIST_MAX];
    unsigned count = 5;
    assert(preset_store_list(DISPLAY_DITHERED, entries, &count) == PRESET_STORE_NO_CARD &&
           count == 0);
    assert(preset_store_load(DISPLAY_DITHERED, "mine.json", &loaded) == PRESET_STORE_NO_CARD);
    assert(preset_store_save_new(&d, &saved) == PRESET_STORE_NO_CARD);
    assert(preset_store_overwrite(&d) == PRESET_STORE_NO_CARD);
    assert(!exists(DISPLAY_DITHERED, "user-1.json"));
    /* The active settings come from NVS, so a missing card never changes them. */
    assert(display_preset_load_active() == ESP_OK);
    assert(display_preset_set_active(&d, true) == ESP_OK);
    assert(display_preset_load_active() == ESP_OK &&
           display_preset_active(DISPLAY_DITHERED)->black_pulses == 2);
    assert(!strcmp(display_preset_active(DISPLAY_DITHERED)->name, "Mine") &&
           display_preset_active_modified(DISPLAY_DITHERED));
}

int main(int argc, char **argv) {
    assert(argc == 2);
    if (!strcmp(argv[1], "missing")) {
        missing_directory_is_empty();
        return 0;
    }
    if (!strcmp(argv[1], "list")) {
        lists_sorted_and_skips_invalid();
        return 0;
    }
    if (!strcmp(argv[1], "cap")) {
        caps_the_list(0);
        return 0;
    }
    if (!strcmp(argv[1], "cap_reversed")) {
        caps_the_list(1);
        return 0;
    }
    if (!strcmp(argv[1], "save_new")) {
        save_new_numbers_files();
        return 0;
    }
    if (!strcmp(argv[1], "overwrite")) {
        overwrite_by_name();
        return 0;
    }
    if (!strcmp(argv[1], "write_failure")) {
        failed_write_keeps_file();
        return 0;
    }
    if (!strcmp(argv[1], "load")) {
        loads_validate();
        return 0;
    }
    if (!strcmp(argv[1], "nocard")) {
        no_card();
        return 0;
    }
    assert(0);
    return 1;
}
