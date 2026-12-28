#pragma once

static void wired_restarts(void) {
    start();
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 2);
    push("CONTROLLER", -1);
    push("SETTINGS", -1);
    finish();
    assert(restarts == 1 && host_nvs_u8("gamepad", "controller") == CONTROLLER_WIRED &&
           !fake_menu_notices);
    saved_transport = CONTROLLER_WIRED;
    start();
    saved_transport = -1;
    assert(controller_transport() == CONTROLLER_WIRED && !fake_ble_starts);
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 0);
    push("CONTROLLER", -1);
    push("SETTINGS", -1);
    finish();
    assert(restarts == 1 && host_nvs_u8("gamepad", "controller") == CONTROLLER_BLUETOOTH &&
           !fake_menu_notices);
    saved_transport = CONTROLLER_WIRED;
    start();
    saved_transport = -1;
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 1);
    push("USB CONTROLLER", 1);
    push("CONTROLLER", -1);
    push("SETTINGS", -1);
    finish();
    assert(restarts == 1 && host_nvs_u8("gamepad", "controller") == CONTROLLER_USB &&
           !fake_usb_starts);
    start();
    restart_fails = true; /* A failed save or game save aborts: nothing is written. */
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 2);
    push("CONTROLLER", -1);
    push("SETTINGS", -1);
    finish();
    restart_fails = false;
    assert(!restarts && controller_saved() != CONTROLLER_WIRED);
}
static void wired_fallback(void) {
    chip = 0;
    saved_transport = CONTROLLER_WIRED;
    start();
    saved_transport = -1;
    assert(controller_transport() == CONTROLLER_BLUETOOTH &&
           controller_saved() == CONTROLLER_WIRED);
    unsigned shown = 0;
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 0);
    push("CONTROLLER", -1);
    push("SETTINGS", -1);
    (void)shown;
    finish();
    assert(restarts == 1 && controller_saved() == CONTROLLER_BLUETOOTH &&
           host_nvs_u8("gamepad", "controller") == CONTROLLER_BLUETOOTH);
    saved_transport = CONTROLLER_WIRED;
    start();
    saved_transport = -1;
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 2);
    push("CONTROLLER", -1);
    push("SETTINGS", -1);
    finish();
    assert(restarts == 1 && controller_saved() == CONTROLLER_WIRED); /* Retry restarts too. */
    chip = 1;
}
static void startup_validation(void) {
    start();
    display_config_set(&(display_config_t){.mode = DISPLAY_GRAYSCALE,
                                           .dither_black_pulses = 2,
                                           .dither_white_pulses = 2,
                                           .graphics = GRAPHICS_PERFORMANCE});
    settings_ui_load_display();
    settings_ui_load_toggles();
    assert(display_config_get().mode == DISPLAY_GRAYSCALE &&
           display_config_get().dither_black_pulses == 8 && settings_ui_sound_enabled());
    uint8_t invalid = 255;
    for (unsigned i = 0; i < 5; ++i) {
        const char *keys[] = {"display_mode", "show_fps", "sound", "border", "volume"};
        host_nvs_seed("gamepad", keys[i], HOST_NVS_U8, &invalid, 1);
    }
    settings_ui_load_display();
    settings_ui_load_toggles();
    assert(display_config_get().mode == DISPLAY_GRAYSCALE && !display_config_get().show_fps &&
           settings_ui_sound_enabled());
    assert(display_config_get().border == BORDER_BLACK_LOGO && fake_audio_volume_db == -12.0f);
    uint8_t off = 0, on = 1;
    host_nvs_seed("gamepad", "sound", HOST_NVS_U8, &off, 1);
    host_nvs_seed("gamepad", "show_fps", HOST_NVS_U8, &on, 1);
    settings_ui_load_toggles();
    assert(!settings_ui_sound_enabled() && display_config_get().show_fps);
}
static void commit_failure(void) {
    start();
    uint8_t old_sound = 1;
    host_nvs_seed("gamepad", "sound", HOST_NVS_U8, &old_sound, 1);
    host_nvs_commit_error = ESP_FAIL;
    push("SETTINGS", 2);
    push("SOUND", 0);
    push("SOUND", -1);
    push("SETTINGS", -1);
    finish();
    assert(settings_ui_sound_enabled() && fake_menu_notices == 1);
    host_nvs_commit_error = ESP_OK;
    assert(nvs_commit(settings) == ESP_OK);
    assert(host_nvs_u8("gamepad", "sound") == 1);
    settings_ui_load_toggles();
    assert(settings_ui_sound_enabled());
}
static void transport_failures(void) {
    start();
    assert(controller_select(CONTROLLER_USB) == ESP_OK);
    fake_usb_stop_timeouts = 3;
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 0);
    push("CONTROLLER", -1);
    push("SETTINGS", -1);
    finish();
    assert(fake_menu_notices == 1 && controller_transport() == CONTROLLER_USB &&
           controller_running() && fake_ble_starts == 1);
    start();
    host_nvs_set_error = ESP_FAIL;
    push("SETTINGS", 1);
    push("CONTROLLER", 0);
    push("CONNECTION", 1);
    push("USB CONTROLLER", 1);
    push("CONTROLLER", -1);
    push("SETTINGS", -1);
    finish();
    assert(fake_menu_notices == 1 && controller_transport() == CONTROLLER_BLUETOOTH &&
           controller_running() && fake_usb_starts == 0);
}
static void usb_sd_menu(void) {
    start();
    unsigned before = usb_sd_requests;
    push("SETTINGS", 4);
    push("SETTINGS", -1);
    finish();
    assert(usb_sd_requests == before + 1);
}
