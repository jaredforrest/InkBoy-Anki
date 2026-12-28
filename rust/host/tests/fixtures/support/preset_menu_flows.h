#pragma once

static void cancel_restore(void) {
    /* Cancelling the restore confirmation changes nothing. */
    push_dir(SETTINGS, 3, -1, NULL);
    push_dir(SETTINGS, 1, 1, NULL);
    push(PRESET, 2, PLAIN, NULL);
    push("RESTORE DEFAULT", 0, "CANCEL,RESTORE DEFAULT", NULL);
    push(PRESET, 3, PLAIN, "ACTIVE: Default *");
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
    assert(display_config_get().dither_black_pulses == 7 &&
           display_preset_active_modified(DISPLAY_DITHERED));
}

static void dithered_flow(void) {
    boot(DISPLAY_DITHERED);
    assert(display_config_get().dither_black_pulses == 8 &&
           display_config_get().dither_white_pulses == 8);
    push_dir(SETTINGS, 1, 1,
             D_ITEMS "Default,CONTROLLER: BLUETOOTH,BLACK PULSES: 8,WHITE PULSES: 8,REMAP "
                     "CONTROLLER,FPS COUNTER: OFF,SOUND: ON,BACK");
    push(PRESET, 1, PLAIN, "ACTIVE: Default");
    push(PRESET, 3, PLAIN, "SAVED AS User 1");
    push_dir(SETTINGS, 3, -1,
             D_ITEMS "User 1,CONTROLLER: BLUETOOTH,BLACK PULSES: 8"); /* Black 8 -> 7 marks the
                                                                         preset modified. */
    push_dir(SETTINGS, 1, 1, D_ITEMS "User 1 *,CONTROLLER: BLUETOOTH,BLACK PULSES: 7");
    push(PRESET, 2, WITH_SAVE, "ACTIVE: User 1 *");
    push("SAVE PRESET", 0, "CANCEL,OVERWRITE", "OVERWRITE User 1?");
    push(PRESET, 2, WITH_SAVE, "ACTIVE: User 1 *");
    push("SAVE PRESET", 1, "CANCEL,OVERWRITE", "OVERWRITE User 1?");
    push(PRESET, 0, PLAIN, "SAVED User 1");
    push("LOAD PRESET", 0, "DEFAULT,User 1,BACK", "1 SAVED PRESETS ON CARD");
    push(PRESET, 3, PLAIN, "LOADED Default");
    push_dir(SETTINGS, 8, 1,
             D_ITEMS "Default,CONTROLLER: BLUETOOTH,BLACK PULSES: 8,WHITE PULSES: 8");
    run_script();
    display_preset_t file;
    assert(read_preset(DISPLAY_DITHERED, "user-1.json", &file) && file.black_pulses == 7 &&
           file.white_pulses == 8 && !strcmp(file.name, "User 1"));
    assert(read_preset(DISPLAY_DITHERED, "user-1.json.bak", &file) && file.black_pulses == 8);
    assert(display_config_get().dither_black_pulses == 8 &&
           !strcmp(display_preset_active(DISPLAY_DITHERED)->name, "Default"));
    assert(!display_preset_active_modified(DISPLAY_DITHERED) && fake_menu_notices == 0);
    assert(host_nvs_u8("inkboy", "d_modified") == 0 &&
           !strcmp((const char *)host_nvs_find("inkboy", "d_name")->data, "Default"));

    push_dir(SETTINGS, 1, 1, NULL);
    push(PRESET, 0, PLAIN, NULL);
    push("LOAD PRESET", 1, "DEFAULT,User 1,BACK", NULL);
    push(PRESET, 3, PLAIN, "LOADED User 1");
    push_dir(SETTINGS, 4, 1,
             D_ITEMS "User 1,CONTROLLER: BLUETOOTH,BLACK PULSES: 7,WHITE PULSES: 8");
    push_dir(SETTINGS, 1, 1,
             D_ITEMS "User 1 *,CONTROLLER: BLUETOOTH,BLACK PULSES: 7,WHITE PULSES: 1");
    push(PRESET, 3, WITH_SAVE, "ACTIVE: User 1 *");
    push("RESTORE DEFAULT", 1, "CANCEL,RESTORE DEFAULT", "REPLACE CURRENT SETTINGS?");
    push(PRESET, 3, PLAIN, "RESTORED DEFAULT");
    push_dir(SETTINGS, 8, 1,
             D_ITEMS "Default,CONTROLLER: BLUETOOTH,BLACK PULSES: 8,WHITE PULSES: 8");
    run_script();
    assert(display_config_get().dither_black_pulses == 8 &&
           display_config_get().dither_white_pulses == 8);
    assert(read_preset(DISPLAY_DITHERED, "user-1.json", &file) && file.black_pulses == 7 &&
           file.white_pulses == 8);
    assert(!display_preset_active_modified(DISPLAY_DITHERED) &&
           !display_preset_active_is_user(DISPLAY_DITHERED));
    assert(display_preset_default(DISPLAY_DITHERED)->black_pulses == 8 &&
           display_preset_default(DISPLAY_DITHERED)->white_pulses == 8);

    cancel_restore();
}

static void restart_without_card(void) {
    boot(DISPLAY_DITHERED);
    save_new_from_default();
    push_dir(SETTINGS, 4, -1, NULL);
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
    assert(display_config_get().dither_white_pulses == 7);
    reboot_without_card();
    display_config_t config = display_config_get();
    assert(config.dither_black_pulses == 8 && config.dither_white_pulses == 7);
    assert(!strcmp(display_preset_active(DISPLAY_DITHERED)->name, "User 1") &&
           display_preset_active_modified(DISPLAY_DITHERED));
    push_dir(SETTINGS, 8, 1,
             D_ITEMS "User 1 *,CONTROLLER: BLUETOOTH,BLACK PULSES: 8,WHITE PULSES: 7");
    run_script();
}

static void grayscale_flow(void) {
    boot(DISPLAY_GRAYSCALE);
    const gray_profile_t default_gray = display_preset_default(DISPLAY_GRAYSCALE)->gray;
    assert(!memcmp(&fake_gray.config, &default_gray.tuning, sizeof(default_gray.tuning)) &&
           fake_gray.adaptive.history_mode == 3);
    push_dir(SETTINGS, 3, 1,
             G_ITEMS "Default,CONTROLLER: BLUETOOTH,GRAYSCALE TUNING,GRAYSCALE TRANSITION "
                     "TEST,REMAP CONTROLLER");
    push_dir("GRAYSCALE TUNING", 2, -1, NULL);
    push_dir("GRAYSCALE TUNING", 8, 1, "LIGHTEN DOSES,DARKEN DOSES,RETARGET DOSE: 75%");
    push_dir(SETTINGS, 1, 1, G_ITEMS "Default *,CONTROLLER: BLUETOOTH,GRAYSCALE TUNING");
    push(PRESET, 1, PLAIN, "ACTIVE: Default *");
    push(PRESET, 3, PLAIN, "SAVED AS User 1");
    push_dir(SETTINGS, 8, 1, G_ITEMS "User 1,CONTROLLER: BLUETOOTH,GRAYSCALE TUNING");
    run_script();
    display_preset_t file;
    assert(read_preset(DISPLAY_GRAYSCALE, "user-1.json", &file) && !strcmp(file.name, "User 1"));
    assert(file.gray.tuning.retarget_gain == 1 &&
           display_preset_same_settings(&file, display_preset_active(DISPLAY_GRAYSCALE)));
    assert(!display_preset_active_modified(DISPLAY_GRAYSCALE) &&
           fake_gray.config.retarget_gain == 1);

    /* Edit again, then load the saved file: the edit is dropped and the backend follows. */
    push_dir(SETTINGS, 3, 1, NULL);
    push_dir("GRAYSCALE TUNING", 2, 1, "LIGHTEN DOSES,DARKEN DOSES,RETARGET DOSE: 75%");
    push_dir("GRAYSCALE TUNING", 8, 1, NULL);
    push_dir(SETTINGS, 1, 1, G_ITEMS "User 1 *");
    push(PRESET, 0, WITH_SAVE, "ACTIVE: User 1 *");
    push("LOAD PRESET", 1, "DEFAULT,User 1,BACK", NULL);
    push(PRESET, 3, PLAIN, "LOADED User 1");
    push_dir(SETTINGS, 8, 1, G_ITEMS "User 1,CONTROLLER: BLUETOOTH,GRAYSCALE TUNING");
    run_script();
    assert(!display_preset_active_modified(DISPLAY_GRAYSCALE) &&
           fake_gray.config.retarget_gain == 1);
    assert(display_preset_same_settings(&file, display_preset_active(DISPLAY_GRAYSCALE)));
}

static void gray_apply_failure(void) {
    boot(DISPLAY_GRAYSCALE);
    save_new_from_default();
    display_preset_t off = *display_preset_default(DISPLAY_GRAYSCALE);
    snprintf(off.name, sizeof(off.name), "Off");
    off.gray.adaptive = (gray_adaptive_t){0, 0, {-1}, {150}};
    put_preset(&off, "off.json");
    push_dir(SETTINGS, 1, 1, NULL);
    push(PRESET, 0, PLAIN, NULL);
    push("LOAD PRESET", 1, "DEFAULT,Off,User 1,BACK", NULL);
    push(PRESET, 3, PLAIN, "LOADED Off");
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
    assert(fake_gray.adaptive.history_mode == 0 &&
           !strcmp(display_preset_active(DISPLAY_GRAYSCALE)->name, "Off"));
    /* Default needs history memory again; when that fails nothing changes. */
    fake_gray.adaptive_alloc_error = true;
    unsigned notices = fake_menu_notices;
    const fake_gray_backend_t before = fake_gray;
    push_dir(SETTINGS, 1, 1, NULL);
    push(PRESET, 0, PLAIN, "ACTIVE: Off");
    push("LOAD PRESET", 0, "DEFAULT,Off,User 1,BACK", NULL);
    push(PRESET, 3, PLAIN, "ACTIVE: Off");
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
    assert(fake_menu_notices == notices + 1 && !strcmp(fake_menu_notice_title, "PRESET ERROR"));
    assert(!memcmp(&fake_gray.config, &before.config, sizeof(before.config)) &&
           !memcmp(&fake_gray.adaptive, &before.adaptive, sizeof(before.adaptive)));
    assert(!strcmp(display_preset_active(DISPLAY_GRAYSCALE)->name, "Off") &&
           fake_gray.adaptive.history_mode == 0);
    assert(!strcmp((const char *)host_nvs_find("inkboy", "g_name")->data, "Off"));
}
