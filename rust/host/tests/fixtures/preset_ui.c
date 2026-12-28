#include "display_preset_test.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include "display_config.h"
#include "fake_game_audio.h"
#include "fake_game_storage.h"
#include "fake_gray_backend.h"
#include "fake_input.h"
#include "fake_menu.h"
#include "game_session.h"
#include "gray_settings_ui.h"
#include "host_fakes.h"
#include "preset_json.h"
#include "preset_store.h"
#include "settings_ui.h"

#include "preset_menu_script.h"
#include "preset_card_files.h"
#include "preset_menu_flows.h"
static void no_card(void) {
    boot(DISPLAY_DITHERED);
    fake_storage.mount_error = ESP_FAIL;
    push_dir(SETTINGS, 1, 1, NULL);
    push(PRESET, 1, PLAIN, "ACTIVE: Default"); /* Saving needs the card. */
    push(PRESET, 0, PLAIN, "ACTIVE: Default");
    push("LOAD PRESET", 0, "DEFAULT,BACK", "0 SAVED PRESETS ON CARD");
    push(PRESET, 2, PLAIN, "LOADED Default");
    push("RESTORE DEFAULT", 1, "CANCEL,RESTORE DEFAULT", NULL);
    push(PRESET, 3, PLAIN, "RESTORED DEFAULT");
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
    assert(fake_menu_notices == 2 && !strcmp(fake_menu_notice_title, "NO SD CARD") &&
           !exists("inkboy"));
    assert(!display_preset_active_modified(DISPLAY_DITHERED));
    /* Editing and rebooting need no card at all. */
    push_dir(SETTINGS, 3, -1, NULL);
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
    reboot_without_card();
    assert(display_config_get().dither_black_pulses == 7 &&
           display_preset_active_modified(DISPLAY_DITHERED));
}

static void invalid_file(void) {
    boot(DISPLAY_DITHERED);
    save_new_from_default();
    push_dir(SETTINGS, 1, 1, NULL);
    push(PRESET, 0, PLAIN, "ACTIVE: User 1");
    push_before("LOAD PRESET", 1, "DEFAULT,User 1,BACK", corrupt_user_1);
    push(PRESET, 3, PLAIN, "ACTIVE: User 1");
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
    assert(fake_menu_notices == 1 && !strcmp(fake_menu_notice_title, "INVALID PRESET"));
    assert(!strcmp(display_preset_active(DISPLAY_DITHERED)->name, "User 1"));
    push_dir(SETTINGS, 1, 1, NULL);
    push(PRESET, 0, PLAIN, NULL);
    push("LOAD PRESET", 1, "DEFAULT,BACK",
         "0 SAVED PRESETS ON CARD"); /* The unreadable file no longer shows up. */
    push(PRESET, 3, PLAIN, NULL);
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
}

static void write_failure(void) {
    boot(DISPLAY_DITHERED);
    save_new_from_default();
    if (geteuid() == 0)
        return;
    assert(chmod("inkboy/presets/dithered", 0555) == 0);
    push_dir(SETTINGS, 3, -1, NULL);
    push_dir(SETTINGS, 1, 1, NULL);
    push(PRESET, 2, WITH_SAVE, "ACTIVE: User 1 *");
    push("SAVE PRESET", 1, "CANCEL,OVERWRITE", NULL);
    push(PRESET, 1, WITH_SAVE, "ACTIVE: User 1 *");
    push(PRESET, 4, WITH_SAVE, "ACTIVE: User 1 *");
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
    assert(chmod("inkboy/presets/dithered", 0755) == 0);
    assert(fake_menu_notices == 2 && !strcmp(fake_menu_notice_title, "SAVE FAILED"));
    assert(display_preset_active_modified(DISPLAY_DITHERED) &&
           !exists("inkboy/presets/dithered/user-2.json"));
    display_preset_t file;
    assert(read_preset(DISPLAY_DITHERED, "user-1.json", &file) && file.black_pulses == 8);
}

static void card_full(void) {
    boot(DISPLAY_DITHERED);
    assert(mkdir("inkboy", 0777) == 0 && mkdir("inkboy/presets", 0777) == 0 &&
           mkdir("inkboy/presets/dithered", 0777) == 0);
    for (unsigned i = 1; i <= 18; ++i) {
        display_preset_t p = {.mode = DISPLAY_DITHERED, .black_pulses = 3, .white_pulses = 3};
        char file[32];
        snprintf(p.name, sizeof(p.name), "P%02u", i);
        snprintf(file, sizeof(file), "p%02u.json", i);
        put_preset(&p, file);
    }
    push_dir(SETTINGS, 1, 1, NULL);
    push(PRESET, 0, PLAIN, NULL);
    push("LOAD PRESET", 17,
         "DEFAULT,P01,P02,P03,P04,P05,P06,P07,P08,P09,P10,P11,P12,P13,P14,P15,P16,BACK",
         "16 SAVED PRESETS ON CARD");
    push(PRESET, 1, PLAIN, "ACTIVE: Default");
    push(PRESET, 3, PLAIN, "ACTIVE: Default");
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
    assert(fake_menu_notices == 1 && !strcmp(fake_menu_notice_title, "PRESETS FULL") &&
           !exists("inkboy/presets/dithered/user-1.json"));
}

int main(int argc, char **argv) {
    assert(argc == 2);
    if (!strcmp(argv[1], "dithered")) {
        dithered_flow();
        return 0;
    }
    if (!strcmp(argv[1], "restart")) {
        restart_without_card();
        return 0;
    }
    if (!strcmp(argv[1], "grayscale")) {
        grayscale_flow();
        return 0;
    }
    if (!strcmp(argv[1], "apply_failure")) {
        gray_apply_failure();
        return 0;
    }
    if (!strcmp(argv[1], "no_card")) {
        no_card();
        return 0;
    }
    if (!strcmp(argv[1], "invalid")) {
        invalid_file();
        return 0;
    }
    if (!strcmp(argv[1], "write_failure")) {
        write_failure();
        return 0;
    }
    if (!strcmp(argv[1], "full")) {
        card_full();
        return 0;
    }
    assert(0);
    return 1;
}
