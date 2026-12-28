#pragma once

static void profiles(void) {
    const gray_recovery_tuning_t *q = display_config_profile(GRAPHICS_QUALITY),
                                 *b = display_config_profile(GRAPHICS_BALANCED);
    assert(q->black_pulses == 4 && q->light_halves == 7 && q->dark_halves == 3 && q->groups == 8 &&
           q->tile_edge == 8 && !q->keep_paths);
    assert(b->black_pulses == 2 && b->light_halves == 5 && b->dark_halves == 2 && b->groups == 8 &&
           b->tile_edge == 8 && !b->keep_paths);
    assert(gray_recovery_tuning_valid(q) && gray_recovery_tuning_valid(b) &&
           !display_config_profile(GRAPHICS_PERFORMANCE));
    display_config_t c = display_config_get();
    c.graphics = GRAPHICS_CUSTOM;
    assert(display_config_recovery(&c) == b);
    c.mode = DISPLAY_DITHERED;
    assert(!display_config_recovery(&c));
}

static void global_menu(void) {
    push("DISPLAY", 2, BASE);
    push("GRAPHICS", 2, "QUALITY,BALANCED,PERFORMANCE");
    push("DISPLAY", 3, "MODE: FAST GRAYSCALE,BORDER: BLACK LOGO,GRAPHICS: PERFORMANCE,ADVANCED");
    push("ADVANCED DISPLAY", -1, "PANEL PRESET: Default,PANEL TUNING,TRANSITION TEST");
    push("DISPLAY", 0, NULL);
    push("DISPLAY MODE", 0, "FAST DITHERED,FAST GRAYSCALE,STANDARD WAVESHARE");
    push("DISPLAY", 2, "MODE: FAST DITHERED,BORDER: BLACK LOGO,ADVANCED");
    push("ADVANCED DISPLAY", -1, "PANEL PRESET: Default,PANEL TUNING");
    push("DISPLAY", 0, NULL);
    push("DISPLAY MODE", 2, NULL);
    push("DISPLAY", 0, "MODE: STANDARD WAVESHARE,BORDER: BLACK LOGO");
    push("DISPLAY MODE", 1, NULL);
    push("DISPLAY", 2, NULL);
    push("GRAPHICS", 0, NULL);
    push("DISPLAY", 3,
         "MODE: FAST GRAYSCALE,BORDER: BLACK LOGO,GRAPHICS: QUALITY,SCENE REFRESH: OFF,ADVANCED");
    push("DISPLAY", -1,
         "MODE: FAST GRAYSCALE,BORDER: BLACK LOGO,GRAPHICS: QUALITY,SCENE REFRESH: ON,ADVANCED");
    play_script(video_ui_open);
    restart();
    assert(display_config_get().graphics == GRAPHICS_QUALITY && display_config_get().scene_refresh);
}

static void replace_custom_tuning(void) {
    /* Resetting leaves Custom available; replacing it needs a yes. */
    push("DISPLAY", 4, NULL);
    push("ADVANCED DISPLAY", 3, NULL);
    push("RECOVERY TUNING", 6, NULL);
    push("RECOVERY TUNING", 0,
         "BLACK PULSES: 2,LIGHT RETURN: 2.5,DARK RETURN: 1,GROUPS: 8,TILE SIZE: 8,PATH MEMORY: 1 "
         "SEC");
    push("BLACK PULSES", 2, "1,2,4");
    push("CUSTOM GRAPHICS", 0, "CANCEL,REPLACE");
    push("RECOVERY TUNING", -1, NULL);
    push("ADVANCED DISPLAY", -1, NULL);
    push("DISPLAY", 2, BASE);
    push("GRAPHICS", 0, "QUALITY,BALANCED,PERFORMANCE,CUSTOM");
    push("DISPLAY", 4, NULL);
    push("ADVANCED DISPLAY", 3, NULL);
    push("RECOVERY TUNING", 2,
         "BLACK PULSES: 4,LIGHT RETURN: 3.5,DARK RETURN: 1.5,GROUPS: 8,TILE SIZE: 8,PATH MEMORY: 1 "
         "SEC");
    push("DARK RETURN", 2, "1,1.5,2");
    push("CUSTOM GRAPHICS", 1, NULL);
    push("RECOVERY TUNING", -1,
         "BLACK PULSES: 4,LIGHT RETURN: 3.5,DARK RETURN: 2,GROUPS: 8,TILE SIZE: 8,PATH MEMORY: 1 "
         "SEC,RESET TO QUALITY");
    push("ADVANCED DISPLAY", -1, NULL);
    push("DISPLAY", -1, NULL);
    play_script(video_ui_open);
}

static void custom_tuning(void) {
    push("DISPLAY", 4, BASE);
    push("ADVANCED DISPLAY", 3,
         "PANEL PRESET: Default,PANEL TUNING,TRANSITION TEST,RECOVERY TUNING");
    push("RECOVERY TUNING", 1,
         "BLACK PULSES: 2,LIGHT RETURN: 2.5,DARK RETURN: 1,GROUPS: 8,TILE SIZE: 8,PATH MEMORY: 1 "
         "SEC");
    push("LIGHT RETURN", 1, "2,2.5,3,3.5,4"); /* The same value keeps the built-in profile. */
    push("RECOVERY TUNING", 1, NULL);
    push("LIGHT RETURN", 2, NULL);
    push("RECOVERY TUNING", 5,
         "BLACK PULSES: 2,LIGHT RETURN: 3,DARK RETURN: 1,GROUPS: 8,TILE SIZE: 8,PATH MEMORY: 1 "
         "SEC,RESET TO BALANCED");
    push("PATH MEMORY", 1, "1 SEC,UNTIL STILL");
    push("RECOVERY TUNING", 3, NULL);
    push("GROUPS", 3, "2,4,8,16");
    push("RECOVERY TUNING", -1,
         "BLACK PULSES: 2,LIGHT RETURN: 3,DARK RETURN: 1,GROUPS: 16,TILE SIZE: 8,PATH MEMORY: "
         "UNTIL STILL,RESET TO BALANCED");
    push("ADVANCED DISPLAY", -1, NULL);
    push("DISPLAY", -1,
         "MODE: FAST GRAYSCALE,BORDER: BLACK LOGO,GRAPHICS: CUSTOM,SCENE REFRESH: OFF,ADVANCED");
    play_script(video_ui_open);
    restart();
    display_config_t c = display_config_get();
    const gray_recovery_tuning_t saved = {.black_pulses = 2,
                                          .light_halves = 6,
                                          .dark_halves = 2,
                                          .groups = 16,
                                          .tile_edge = 8,
                                          .keep_paths = true};
    assert(c.graphics == GRAPHICS_CUSTOM && c.custom_base == GRAPHICS_BALANCED &&
           gray_recovery_tuning_equal(display_config_recovery(&c), &saved));

    replace_custom_tuning();
    restart();
    c = display_config_get();
    assert(c.graphics == GRAPHICS_CUSTOM && c.custom_base == GRAPHICS_QUALITY &&
           c.custom.dark_halves == 4 && c.custom.black_pulses == 4);

    const uint8_t broken[8] = {1, 1, 3, 5, 2, 8, 8, 0}; /* Three black pulses are not offered. */
    host_nvs_seed("gamepad", "recovery", HOST_NVS_BLOB, broken, sizeof broken);
    restart();
    assert(!display_config_get().custom_saved &&
           display_config_get().graphics == GRAPHICS_BALANCED);
}
