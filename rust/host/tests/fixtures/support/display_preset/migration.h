#pragma once

static gray_profile_t first_default(void) {
    gray_profile_t old = *gray_default_profile();
    static const uint8_t doses[4][4] = {{0, 2, 4, 7}, {4, 0, 1, 6}, {4, 1, 0, 5}, {7, 3, 2, 0}};
    memcpy(old.tuning.dose, doses, sizeof doses);
    old.holds_lo = 0x67;
    old.holds_hi = 0xc6;
    return old;
}

static void firmware_update_replaces_only_unedited_default(void) {
    const gray_profile_t old = first_default();
    assert(memcmp(&old, &display_preset_default(DISPLAY_GRAYSCALE)->gray, sizeof(old)));
    host_fakes_reset();
    seed_blob("g_values", &old, sizeof(old));
    seed_name("g_name", "Default");
    seed_flag("g_modified", 0);
    assert(display_preset_load_active() == ESP_OK);
    expect_default(DISPLAY_GRAYSCALE);
    const struct {
        const char *name;
        uint8_t modified;
    } kept[] = {{"Default", 1}, {"User 1", 0}, {"User 1", 1}};
    for (unsigned i = 0; i < 3; ++i) {
        host_fakes_reset();
        seed_blob("g_values", &old, sizeof(old));
        seed_name("g_name", kept[i].name);
        seed_flag("g_modified", kept[i].modified);
        assert(display_preset_load_active() == ESP_OK);
        assert(!memcmp(&display_preset_active(DISPLAY_GRAYSCALE)->gray, &old, sizeof(old)));
        assert(!strcmp(display_preset_active(DISPLAY_GRAYSCALE)->name, kept[i].name));
        assert(display_preset_active_modified(DISPLAY_GRAYSCALE) == kept[i].modified);
    }
}

static void previous_calibrated_default(void) {
    gray_profile_t old = *gray_default_profile();
    static const uint8_t doses[4][4] = {{0, 2, 4, 7}, {4, 0, 2, 6}, {4, 3, 0, 5}, {7, 6, 3, 0}};
    memcpy(old.tuning.dose, doses, sizeof doses);
    old.holds_hi |= 1u << (13 - 8);
    const struct {
        const char *name;
        uint8_t modified;
    } cases[] = {{"Default", 0}, {"Default", 1}, {"User 1", 0}, {"User 1", 1}};
    for (unsigned i = 0; i < 4; ++i) {
        host_fakes_reset();
        seed_blob("g_values", &old, sizeof old);
        seed_name("g_name", cases[i].name);
        seed_flag("g_modified", cases[i].modified);
        assert(display_preset_load_active() == ESP_OK);
        if (!i)
            expect_default(DISPLAY_GRAYSCALE);
        else {
            const display_preset_t *active = display_preset_active(DISPLAY_GRAYSCALE);
            assert(!memcmp(&active->gray, &old, sizeof old));
            assert(!strcmp(active->name, cases[i].name));
            assert(display_preset_active_modified(DISPLAY_GRAYSCALE) == cases[i].modified);
        }
        assert(host_nvs_commits == 0);
    }
}
