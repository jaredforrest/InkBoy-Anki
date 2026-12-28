#pragma once

static void check_active_records(void) {
    const host_nvs_entry_t *values = host_nvs_find("inkboy", "d_values");
    assert(values && values->type == HOST_NVS_BLOB && values->size == 3 && values->data[0] == 1 &&
           values->data[1] == 3 && values->data[2] == 5);
    assert(host_nvs_find("inkboy", "d_name")->type == HOST_NVS_STR &&
           !strcmp((const char *)host_nvs_find("inkboy", "d_name")->data, "User 12"));
    assert(host_nvs_u8("inkboy", "d_modified") == 1 && host_nvs_u8("inkboy", "g_modified") == 0);
    values = host_nvs_find("inkboy", "g_values");
    assert(values->type == HOST_NVS_BLOB && values->size == sizeof(gray_profile_t) &&
           values->data[0] == GRAY_PROFILE_VERSION);
    assert(!strcmp((const char *)host_nvs_find("inkboy", "g_name")->data, "User 3"));
    assert(display_preset_active_is_user(DISPLAY_DITHERED) &&
           display_preset_active_modified(DISPLAY_DITHERED));
}

static void persists_active_state(void) {
    host_fakes_reset();
    assert(display_preset_load_active() == ESP_OK);
    display_preset_t d = dithered("User 12", 3, 5), g = gray("User 3");
    assert(display_preset_set_active(&d, true) == ESP_OK &&
           display_preset_set_active(&g, false) == ESP_OK);
    assert(host_nvs_commits == 2);
    check_active_records();
    host_nvs_entry_t kept[6];
    const char *keys[6] = {"d_values", "d_name", "d_modified", "g_values", "g_name", "g_modified"};
    for (unsigned i = 0; i < 6; ++i)
        kept[i] = *host_nvs_find("inkboy", keys[i]);
    host_nvs_reset();
    assert(display_preset_load_active() == ESP_OK);
    expect_default(DISPLAY_DITHERED);
    expect_default(DISPLAY_GRAYSCALE);
    for (unsigned i = 0; i < 6; ++i)
        host_nvs_restore("inkboy", keys[i], &kept[i]);
    assert(display_preset_load_active() == ESP_OK);
    const display_preset_t *loaded = display_preset_active(DISPLAY_DITHERED);
    assert(loaded->mode == DISPLAY_DITHERED && loaded->black_pulses == 3 &&
           loaded->white_pulses == 5 && !strcmp(loaded->name, "User 12"));
    assert(display_preset_active_modified(DISPLAY_DITHERED) &&
           !display_preset_active_modified(DISPLAY_GRAYSCALE));
    assert(display_preset_same_settings(display_preset_active(DISPLAY_GRAYSCALE), &g) &&
           !strcmp(display_preset_active(DISPLAY_GRAYSCALE)->name, "User 3"));
    char label[40];
    display_preset_active_label(DISPLAY_DITHERED, label, sizeof(label));
    assert(!strcmp(label, "User 12 *"));
    display_preset_active_label(DISPLAY_GRAYSCALE, label, sizeof(label));
    assert(!strcmp(label, "User 3"));
    d = dithered("User 12", 3, 5);
    assert(display_preset_set_active(&d, false) == ESP_OK &&
           !display_preset_active_modified(DISPLAY_DITHERED) &&
           host_nvs_u8("inkboy", "d_modified") == 0);
}

static void default_is_never_changed(void) {
    host_fakes_reset();
    assert(display_preset_load_active() == ESP_OK);
    const display_preset_t *d = display_preset_default(DISPLAY_DITHERED),
                           *g = display_preset_default(DISPLAY_GRAYSCALE);
    const display_preset_t d_before = *d, g_before = *g;
    display_preset_t edited = *display_preset_active(DISPLAY_DITHERED);
    edited.black_pulses = 1;
    assert(display_preset_set_active(&edited, true) == ESP_OK);
    edited = *display_preset_active(DISPLAY_GRAYSCALE);
    edited.gray.tuning.dose[1][0] = 12;
    edited.gray.adaptive.history_mode = 0;
    assert(display_preset_set_active(&edited, true) == ESP_OK);
    assert(display_preset_active(DISPLAY_DITHERED) != d &&
           display_preset_active(DISPLAY_GRAYSCALE) != g);
    assert(!memcmp(d, &d_before, sizeof(d_before)) && !memcmp(g, &g_before, sizeof(g_before)));
    assert(display_preset_load_active() == ESP_OK);
    assert(!memcmp(display_preset_default(DISPLAY_DITHERED), &d_before, sizeof(d_before)));
    assert(!memcmp(display_preset_default(DISPLAY_GRAYSCALE), &g_before, sizeof(g_before)));
    edited = *g;
    assert(display_preset_set_active(&edited, false) == ESP_OK);
    edited.gray.strength = 3;
    assert(!memcmp(display_preset_default(DISPLAY_GRAYSCALE), &g_before, sizeof(g_before)));
    expect_default(DISPLAY_GRAYSCALE);
}
