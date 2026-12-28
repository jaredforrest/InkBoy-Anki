#pragma once

static void damaged_storage(void) {
    const uint8_t bad_blobs[][3] = {{2, 3, 4}, {1, 0, 4}, {1, 3, 9}, {1, 3, 0}};
    for (unsigned i = 0; i < 4; ++i) {
        host_fakes_reset();
        seed_blob("d_values", bad_blobs[i], 3);
        seed_name("d_name", "User 1");
        seed_flag("d_modified", 1);
        assert(display_preset_load_active() == ESP_ERR_INVALID_ARG);
        expect_default(DISPLAY_DITHERED);
    }
    host_fakes_reset();
    seed_blob("d_values", bad_blobs[0], 2);
    assert(display_preset_load_active() == ESP_ERR_INVALID_ARG);
    expect_default(DISPLAY_DITHERED);
    gray_profile_t broken = display_preset_default(DISPLAY_GRAYSCALE)->gray;
    broken.strength = 4;
    host_fakes_reset();
    seed_blob("g_values", &broken, sizeof(broken));
    seed_name("g_name", "User 2");
    assert(display_preset_load_active() == ESP_ERR_INVALID_ARG);
    expect_default(DISPLAY_GRAYSCALE);
    expect_default(DISPLAY_DITHERED);
    host_fakes_reset();
    host_nvs_open_error = ESP_ERR_NVS_IO;
    assert(display_preset_load_active() == ESP_ERR_NVS_IO);
    expect_default(DISPLAY_DITHERED);
    expect_default(DISPLAY_GRAYSCALE);
}

static void damaged_labels(void) {
    const uint8_t values[3] = {1, 3, 4};
    /* A missing or unusable name falls back to Default, and then the values must show as edited. */
    const char *names[] = {NULL, "", "bad\"name", "123456789012345678901"};
    for (unsigned i = 0; i < 4; ++i) {
        host_fakes_reset();
        seed_blob("d_values", values, 3);
        if (names[i])
            seed_name("d_name", names[i]);
        assert(display_preset_load_active() == ESP_OK);
        assert(!strcmp(display_preset_active(DISPLAY_DITHERED)->name, "Default") &&
               display_preset_active_modified(DISPLAY_DITHERED));
        assert(display_preset_active(DISPLAY_DITHERED)->black_pulses == 3);
    }
    host_fakes_reset();
    const uint8_t same[3] = {1, 8, 8};
    seed_blob("d_values", same, 3);
    assert(display_preset_load_active() == ESP_OK);
    expect_default(DISPLAY_DITHERED);
    host_fakes_reset();
    seed_blob("d_values", values, 3);
    seed_name("d_name", "default");
    seed_flag("d_modified", 0);
    assert(display_preset_load_active() == ESP_OK);
    expect_default(DISPLAY_DITHERED);
    host_fakes_reset();
    seed_blob("d_values", values, 3);
    seed_name("d_name", "User 7");
    seed_flag("d_modified", 2);
    assert(display_preset_load_active() == ESP_OK);
    assert(!strcmp(display_preset_active(DISPLAY_DITHERED)->name, "User 7") &&
           !display_preset_active_modified(DISPLAY_DITHERED));
    host_fakes_reset();
    seed_blob("d_values", values, 3);
    seed_name("d_name", "User 7");
    assert(display_preset_load_active() == ESP_OK &&
           !display_preset_active_modified(DISPLAY_DITHERED));
}
