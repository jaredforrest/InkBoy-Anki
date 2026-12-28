#pragma once

static void start(void) {
    host_fakes_reset();
    fake_storage_reset();
    fake_usb_reset();
    fake_ble_started = false;
    fake_ble_starts = fake_ble_stops = 0;
    fake_ble_start_error = fake_ble_stop_error = ESP_OK;
    fake_mcp_reset(chip);
    restarts = 0;
    if (saved_transport >= 0)
        host_nvs_seed("gamepad", "controller", HOST_NVS_U8, &(uint8_t){(uint8_t)saved_transport},
                      1);
    assert(nvs_open("gamepad", NVS_READWRITE, &settings) == ESP_OK);
    settings_ui_init(settings);
    controller_load(settings);
    assert(controller_start() == ESP_OK);
    display_config_t config = {.mode = DISPLAY_DITHERED,
                               .dither_black_pulses = 8,
                               .dither_white_pulses = 8,
                               .graphics = GRAPHICS_PERFORMANCE};
    display_config_set(&config);
    assert(display_preset_load_active() == ESP_OK);
    settings_ui_load_toggles();
    fake_menu_hook = script;
    fake_menu_notices = fake_input_remaps = 0;
    size = cursor = 0;
}
static void finish(void) {
    settings_ui_open();
    assert(cursor == size);
}
static void groups(void) {
    start();
    push("SETTINGS", 0);
    push("DISPLAY", 2);
    push("ADVANCED DISPLAY", 1);
    push("DITHERED TUNING", 0);
    events[size - 1].direction = -1;
    push("DITHERED TUNING", -1);
    push("ADVANCED DISPLAY", -1);
    push("DISPLAY", 0);
    push("DISPLAY MODE", 1);
    push("DISPLAY", 3);
    push("ADVANCED DISPLAY", 1);
    push("ADVANCED DISPLAY", 2);
    push("ADVANCED DISPLAY", -1);
    push("DISPLAY", 1);
    push("GAME BORDER", 3);
    push("DISPLAY", -1);
    push("SETTINGS", 2);
    push("SOUND", 0);
    push("SOUND", 1);
    push("SOUND", 1);
    events[size - 1].direction = -1;
    push("SOUND", 1);
    events[size - 1].direction = -1;
    push("SOUND", -1);
    push("SETTINGS", 3);
    push("FPS", 0);
    push("FPS", -1);
    push("SETTINGS", -1);
    finish();
    assert(tuning == 1 && transitions == 1 && display_config_get().mode == DISPLAY_GRAYSCALE);
    assert(display_config_get().dither_black_pulses == 7 && !settings_ui_sound_enabled() &&
           display_config_get().show_fps);
    assert(host_nvs_u8("gamepad", "sound") == 0 && host_nvs_u8("gamepad", "show_fps") == 1);
    /* 6 -> 7 -> 6 -> 5: right/A raises, left lowers; 3 dB per step from -30 dB. */
    assert(host_nvs_u8("gamepad", "volume") == 5 && fake_audio_volume_db == -15.0f);
    assert(display_config_get().border == BORDER_FILL &&
           host_nvs_u8("gamepad", "border") == BORDER_FILL);
    display_config_t reset = {.mode = DISPLAY_DITHERED,
                              .dither_black_pulses = 2,
                              .dither_white_pulses = 2,
                              .graphics = GRAPHICS_PERFORMANCE};
    display_config_set(&reset);
    assert(display_preset_load_active() == ESP_OK);
    settings_ui_load_display();
    settings_ui_load_toggles();
    assert(display_config_get().mode == DISPLAY_GRAYSCALE &&
           display_config_get().dither_black_pulses == 7 && display_config_get().show_fps);
    assert(display_config_get().border == BORDER_FILL && fake_audio_volume_db == -15.0f);
}
static void transports(void) {
    start();
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 1);
    push("USB CONTROLLER", -1);
    push("CONTROLLER", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 1);
    push("USB CONTROLLER", 1);
    push("CONTROLLER", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 0);
    push("CONTROLLER", -1);
    push("SETTINGS", -1);
    finish();
    assert(fake_input_remaps == 2 && fake_usb_starts == 1 && fake_usb_stops == 1 &&
           fake_ble_starts == 2);
    assert(controller_transport() == CONTROLLER_BLUETOOTH &&
           host_nvs_u8("gamepad", "controller") == 0 && !fake_menu_notices);
}
static void standard(void) {
    start();
    push("SETTINGS", 0);
    push("DISPLAY", 0);
    push("DISPLAY MODE", 2);
    push("DISPLAY", -1);
    push("SETTINGS", -1);
    finish();
    assert(display_config_get().mode == DISPLAY_STANDARD);
    assert(!strcmp(display_config_mode_name(), "STANDARD WAVESHARE"));
    assert(host_nvs_u8("gamepad", "display_mode") == 2);
    assert(!display_preset_active(DISPLAY_STANDARD) && !display_preset_default(DISPLAY_STANDARD));
    display_config_set(&(display_config_t){.mode = DISPLAY_GRAYSCALE});
    assert(display_preset_load_active() == ESP_OK);
    settings_ui_load_display();
    assert(display_config_get().mode == DISPLAY_STANDARD && !tuning && !transitions);
}
static void failures(void) {
    start();
    host_nvs_set_error = ESP_FAIL;
    push("SETTINGS", 0);
    push("DISPLAY", 0);
    push("DISPLAY MODE", 1);
    push("DISPLAY", -1);
    push("SETTINGS", 2);
    push("SOUND", 0);
    push("SOUND", -1);
    push("SETTINGS", 3);
    push("FPS", 0);
    push("FPS", -1);
    push("SETTINGS", -1);
    finish();
    assert(fake_menu_notices == 3 && display_config_get().mode == DISPLAY_DITHERED &&
           settings_ui_sound_enabled() && !display_config_get().show_fps);
}
static void usb_failure(void) {
    start();
    fake_usb_start_error = ESP_FAIL;
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 1);
    push("USB CONTROLLER", 1);
    push("CONTROLLER", -1);
    push("SETTINGS", -1);
    finish();
    assert(fake_menu_notices == 1 && controller_transport() == CONTROLLER_BLUETOOTH &&
           controller_running() && fake_ble_started);
}
