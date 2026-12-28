#pragma once

static void rejects_invalid_and_failed_writes(void) {
    host_fakes_reset();
    assert(display_preset_load_active() == ESP_OK);
    display_preset_t bad[6] = {dithered("Ok", 0, 2),    dithered("Ok", 2, 9), dithered("", 2, 2),
                               dithered("bad\"", 2, 2), gray("Ok"),           gray("Ok")};
    bad[4].gray.strength = 4;
    bad[5].mode = DISPLAY_MODE_COUNT;
    for (unsigned i = 0; i < 6; ++i)
        assert(display_preset_set_active(&bad[i], true) == ESP_ERR_INVALID_ARG);
    assert(display_preset_set_active(NULL, true) == ESP_ERR_INVALID_ARG && host_nvs_commits == 0);
    expect_default(DISPLAY_DITHERED);
    expect_default(DISPLAY_GRAYSCALE);

    display_preset_t good = dithered("User 1", 4, 4);
    assert(display_preset_set_active(&good, false) == ESP_OK);
    display_preset_t next = dithered("User 1", 5, 5);
    for (unsigned fault = 0; fault < 3; ++fault) {
        host_nvs_open_error = fault == 0 ? ESP_ERR_NVS_IO : ESP_OK;
        host_nvs_set_error = fault == 1 ? ESP_ERR_NVS_IO : ESP_OK;
        host_nvs_commit_error = fault == 2 ? ESP_ERR_NVS_IO : ESP_OK;
        assert(display_preset_set_active(&next, true) == ESP_ERR_NVS_IO);
        host_nvs_open_error = host_nvs_set_error = host_nvs_commit_error = ESP_OK;
        assert(display_preset_active(DISPLAY_DITHERED)->black_pulses == 4 &&
               !display_preset_active_modified(DISPLAY_DITHERED));
        assert(host_nvs_find("inkboy", "d_values")->data[1] == 4 &&
               host_nvs_u8("inkboy", "d_modified") == 0);
    }
}

static void name_rules(void) {
    assert(display_preset_name_valid("Default") && display_preset_name_valid("User 12") &&
           display_preset_name_valid("a-b_c.d/e:f"));
    assert(display_preset_name_valid("12345678901234567890") &&
           !display_preset_name_valid("123456789012345678901"));
    assert(!display_preset_name_valid(NULL) && !display_preset_name_valid("") &&
           !display_preset_name_valid(" a") && !display_preset_name_valid("a "));
    assert(!display_preset_name_valid("a\"b") && !display_preset_name_valid("a\\b") &&
           !display_preset_name_valid("a\tb") && !display_preset_name_valid("caf\xc3\xa9"));
    assert(display_preset_is_default_name("Default") && display_preset_is_default_name("DEFAULT") &&
           !display_preset_is_default_name("Default 2"));
    assert(!display_preset_is_default_name(NULL));
}
