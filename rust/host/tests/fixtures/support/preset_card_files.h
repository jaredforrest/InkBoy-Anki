#pragma once

static void boot(display_mode_t mode) {
    host_fakes_reset();
    fake_gray_reset();
    fake_storage_reset();
    fake_menu_hook = scripted_menu;
    fake_menu_notices = 0;
    assert(chdir(getenv("HOST_TEST_DIR")) == 0);
    snprintf(fake_storage.root, sizeof(fake_storage.root), ".");
    nvs_handle_t h;
    assert(nvs_open("gamepad", NVS_READWRITE, &h) == ESP_OK);
    settings_ui_init(h);
    display_config_t config = {.mode = mode,
                               .dither_black_pulses = 2,
                               .dither_white_pulses = 2,
                               .graphics = GRAPHICS_PERFORMANCE};
    display_config_set(&config);
    assert(display_preset_load_active() == ESP_OK);
    settings_ui_load_display();
    display_config_t loaded = display_config_get();
    loaded.mode = mode;
    display_config_set(&loaded);
    gray_settings_ui_load();
}

static void put_preset(const display_preset_t *preset, const char *file) {
    char json[PRESET_JSON_MAX], path[128];
    size_t length;
    assert(preset_json_encode(preset, json, sizeof(json), &length));
    snprintf(path, sizeof(path), "inkboy/presets/%s/%s",
             preset->mode == DISPLAY_DITHERED ? "dithered" : "grayscale", file);
    FILE *f = fopen(path, "wb");
    assert(f && fwrite(json, 1, length, f) == length);
    fclose(f);
}

static void reboot_without_card(void) {
    const display_mode_t mode = display_config_get().mode;
    display_config_t config = {.mode = mode,
                               .dither_black_pulses = 2,
                               .dither_white_pulses = 2,
                               .graphics = GRAPHICS_PERFORMANCE};
    display_config_set(&config);
    fake_gray_reset();
    fake_storage.mount_error = ESP_FAIL;
    assert(display_preset_load_active() == ESP_OK);
    settings_ui_load_display();
    display_config_t loaded = display_config_get();
    loaded.mode = mode;
    display_config_set(&loaded);
    gray_settings_ui_load();
}

static bool exists(const char *path) { return access(path, F_OK) == 0; }

static bool read_preset(display_mode_t mode, const char *file, display_preset_t *preset) {
    char path[128], text[PRESET_FILE_MAX + 1];
    snprintf(path, sizeof(path), "inkboy/presets/%s/%s",
             mode == DISPLAY_DITHERED ? "dithered" : "grayscale", file);
    FILE *f = fopen(path, "rb");
    if (!f)
        return false;
    size_t length = fread(text, 1, PRESET_FILE_MAX, f);
    fclose(f);
    text[length] = 0;
    return preset_json_decode(text, length, mode, preset) == PRESET_JSON_OK;
}

static void corrupt_user_1(void) {
    FILE *f = fopen("inkboy/presets/dithered/user-1.json", "wb");
    assert(f);
    fputs("{ not json", f);
    fclose(f);
}

static const char *const PLAIN = "LOAD PRESET,SAVE AS NEW,RESTORE DEFAULT,BACK";
static const char *const WITH_SAVE = "LOAD PRESET,SAVE AS NEW,SAVE,RESTORE DEFAULT,BACK";

static void save_new_from_default(void) {
    push_dir(SETTINGS, 1, 1, NULL);
    push(PRESET, 1, PLAIN, "ACTIVE: Default");
    push(PRESET, 3, PLAIN, "SAVED AS User 1");
    push_dir(SETTINGS, 8, 1, NULL);
    run_script();
}
