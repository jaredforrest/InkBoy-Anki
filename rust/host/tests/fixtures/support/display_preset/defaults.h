#pragma once

static display_preset_t dithered(const char *name, unsigned black, unsigned white) {
    display_preset_t p = {
        .mode = DISPLAY_DITHERED, .black_pulses = (uint8_t)black, .white_pulses = (uint8_t)white};
    snprintf(p.name, sizeof(p.name), "%s", name);
    return p;
}

static display_preset_t gray(const char *name) {
    display_preset_t p = *display_preset_default(DISPLAY_GRAYSCALE);
    snprintf(p.name, sizeof(p.name), "%s", name);
    p.gray.tuning.dose[0][1] = 3;
    p.gray.tuning.retarget_gain = 4;
    p.gray.strength = 2;
    p.gray.adaptive.history_mode = 1;
    return p;
}

static void seed_blob(const char *key, const void *data, size_t size) {
    host_nvs_seed("inkboy", key, HOST_NVS_BLOB, data, size);
}
static void seed_name(const char *key, const char *name) {
    host_nvs_seed("inkboy", key, HOST_NVS_STR, name, strlen(name) + 1);
}
static void seed_flag(const char *key, uint8_t value) {
    host_nvs_seed("inkboy", key, HOST_NVS_U8, &value, 1);
}

static void expect_default(display_mode_t mode) {
    assert(display_preset_same_settings(display_preset_active(mode), display_preset_default(mode)));
    assert(!strcmp(display_preset_active(mode)->name, "Default") &&
           !display_preset_active_modified(mode));
    assert(!display_preset_active_is_user(mode));
}

static void test_defaults(void) {
    const display_preset_t *d = display_preset_default(DISPLAY_DITHERED);
    assert(d->mode == DISPLAY_DITHERED && d->black_pulses == 8 && d->white_pulses == 8 &&
           !strcmp(d->name, "Default"));
    assert(display_preset_valid(d));
    const display_preset_t *g = display_preset_default(DISPLAY_GRAYSCALE);
    static const uint8_t expected_doses[4][4] = {
        {0, 2, 4, 7}, {4, 0, 2, 6}, {4, 3, 0, 5}, {7, 6, 3, 0}};
#ifdef INKBOY_GDEM_PLAYER
    static const uint8_t gdem_doses[4][4] = {
        {0, 3, 4, 10}, {5, 0, 3, 6}, {6, 3, 0, 5}, {9, 4, 2, 0}};
    (void)expected_doses;
    const unsigned expected_holds = 0x8463;
    assert(!memcmp(g->gray.tuning.dose, gdem_doses, sizeof(gdem_doses)));
    assert(g->gray.adaptive.return_delta[GRAY_ROUTE_DKD] == -1);
    assert(g->gray.adaptive.return_delta[GRAY_ROUTE_LWL] == 0);
    assert(g->gray.adaptive.return_delta[GRAY_ROUTE_DWD] == 0);
    assert(g->gray.adaptive.return_delta[GRAY_ROUTE_LKL] == -2);
    assert(g->gray.adaptive.return_delta[GRAY_ROUTE_LDL] == -1 &&
           g->gray.adaptive.reverse_percent[GRAY_ROUTE_LKL] == 150);
    assert(g->gray.adaptive.reverse_percent[GRAY_ROUTE_DWD] == 150 &&
           g->gray.adaptive.reverse_percent[GRAY_ROUTE_LWL] == 200);
#else
    const unsigned expected_holds = 0xe667;
    assert(!memcmp(g->gray.tuning.dose, expected_doses, sizeof(expected_doses)));
    assert(g->gray.adaptive.return_delta[0] == -1 && g->gray.adaptive.reverse_percent[0] == 150);
#endif
    assert(g->mode == DISPLAY_GRAYSCALE && !strcmp(g->name, "Default") && display_preset_valid(g));
    assert(g->gray.tuning.retarget_gain == 2 && !g->gray.tuning.scan_policy && !g->gray.strength &&
           g->gray.immediate);
    assert(gray_profile_holds(&g->gray) == expected_holds && g->gray.adaptive.history_mode == 3 &&
           !g->gray.adaptive.weak_wl);
    assert(!g->black_pulses && !g->white_pulses && d->gray.version == 0);
}

static void fresh_device(void) {
    host_fakes_reset();
    assert(display_preset_load_active() == ESP_OK);
    expect_default(DISPLAY_DITHERED);
    expect_default(DISPLAY_GRAYSCALE);
    assert(host_nvs_commits == 0 && !host_nvs_find("inkboy", "d_values") &&
           !host_nvs_find("inkboy", "g_values"));
    char label[40];
    display_preset_active_label(DISPLAY_DITHERED, label, sizeof(label));
    assert(!strcmp(label, "Default"));
}
