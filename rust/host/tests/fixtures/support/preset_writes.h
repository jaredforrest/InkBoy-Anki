#pragma once

static void save_new_numbers_files(void) {
    begin();
    display_preset_t source = dithered("Default", 6, 7), saved, loaded;
    assert(preset_store_save_new(&source, &saved) == PRESET_STORE_OK);
    assert(!strcmp(saved.name, "User 1") && saved.black_pulses == 6 && saved.white_pulses == 7 &&
           saved.mode == DISPLAY_DITHERED);
    assert(!strcmp(source.name, "Default"));
    size_t length;
    char *text = read_all(DISPLAY_DITHERED, "user-1.json", &length);
    char expected[PRESET_JSON_MAX];
    size_t expected_length;
    assert(text && preset_json_encode(&saved, expected, sizeof(expected), &expected_length) &&
           length == expected_length && !memcmp(text, expected, length));
    free(text);
    assert(preset_store_load(DISPLAY_DITHERED, "user-1.json", &loaded) == PRESET_STORE_OK &&
           display_preset_same_settings(&loaded, &saved));
    /* Gaps are filled from the lowest number, and an unreadable file still occupies its number. */
    display_preset_t other = dithered("Other", 1, 1);
    put_preset("user-3.json", &other);
    put_text(DISPLAY_DITHERED, "user-2.json", "garbage", 7);
    assert(preset_store_save_new(&source, &saved) == PRESET_STORE_OK &&
           !strcmp(saved.name, "User 4"));
    unlink_user(DISPLAY_DITHERED, "user-2.json");
    assert(preset_store_save_new(&source, &saved) == PRESET_STORE_OK &&
           !strcmp(saved.name, "User 2"));
    unlink_user(DISPLAY_DITHERED, "user-1.json");
    assert(preset_store_save_new(&source, &saved) == PRESET_STORE_OK &&
           !strcmp(saved.name, "User 1"));
    text = read_all(DISPLAY_DITHERED, "user-3.json", &length);
    assert(text && strstr(text, "\"Other\""));
    free(text);
    preset_entry_t entries[PRESET_LIST_MAX];
    unsigned count;
    assert(preset_store_list(DISPLAY_DITHERED, entries, &count) == PRESET_STORE_OK);
    names_are(entries, count, "Other,User 1,User 2,User 4");
    /* The other mode has its own directory and numbering. */
    display_preset_t g = gray("Default", 5);
    assert(preset_store_save_new(&g, &saved) == PRESET_STORE_OK && !strcmp(saved.name, "User 1") &&
           saved.mode == DISPLAY_GRAYSCALE);
    assert(preset_store_load(DISPLAY_GRAYSCALE, "user-1.json", &loaded) == PRESET_STORE_OK &&
           loaded.gray.tuning.dose[0][1] == 5);
    assert(preset_store_load(DISPLAY_DITHERED, "user-1.json", &loaded) == PRESET_STORE_OK &&
           loaded.mode == DISPLAY_DITHERED);
    display_preset_t bad = source;
    bad.black_pulses = 0;
    assert(preset_store_save_new(&bad, &saved) == PRESET_STORE_INVALID);
}

static void overwrite_by_name(void) {
    begin();
    display_preset_t mine = gray("Mine", 4), copy = mine, loaded;
    put_preset("renamed-file.json", &mine);
    copy.gray.tuning.dose[0][1] = 9;
    copy.gray.strength = 3;
    assert(preset_store_overwrite(&copy) == PRESET_STORE_OK);
    assert(preset_store_load(DISPLAY_GRAYSCALE, "renamed-file.json", &loaded) == PRESET_STORE_OK &&
           display_preset_same_settings(&loaded, &copy));
    assert(preset_store_load(DISPLAY_GRAYSCALE, "renamed-file.json.bak", &loaded) ==
           PRESET_STORE_INVALID);
    size_t length;
    char *backup = read_all(DISPLAY_GRAYSCALE, "renamed-file.json.bak", &length);
    display_preset_t previous;
    assert(backup &&
           preset_json_decode(backup, length, DISPLAY_GRAYSCALE, &previous) == PRESET_JSON_OK &&
           display_preset_same_settings(&previous, &mine));
    free(backup);
    assert(!exists(DISPLAY_GRAYSCALE, "renamed-file.json.tmp") &&
           !exists(DISPLAY_GRAYSCALE, "user-1.json"));
    display_preset_t absent = gray("Nobody", 3), reserved = gray("default", 3);
    assert(preset_store_overwrite(&absent) == PRESET_STORE_NOT_FOUND &&
           preset_store_overwrite(&reserved) == PRESET_STORE_INVALID);
    display_preset_t invalid = copy;
    invalid.gray.strength = 7;
    assert(preset_store_overwrite(&invalid) == PRESET_STORE_INVALID);
    /* Duplicated names resolve to the first file name so the result does not depend on directory
     * order. */
    put_preset("b.json", &mine);
    put_preset("a.json", &mine);
    copy.gray.tuning.dose[0][1] = 11;
    assert(preset_store_overwrite(&copy) == PRESET_STORE_OK);
    assert(preset_store_load(DISPLAY_GRAYSCALE, "a.json", &loaded) == PRESET_STORE_OK &&
           loaded.gray.tuning.dose[0][1] == 11);
    assert(preset_store_load(DISPLAY_GRAYSCALE, "b.json", &loaded) == PRESET_STORE_OK &&
           loaded.gray.tuning.dose[0][1] == 4);
}

static void failed_write_keeps_file(void) {
    begin();
    display_preset_t mine = dithered("Mine", 2, 2), saved, loaded;
    assert(preset_store_save_new(&mine, &saved) == PRESET_STORE_OK);
    mine = saved;
    display_preset_t update = saved;
    update.black_pulses = 7;
    char directory[300];
    mode_dir(DISPLAY_DITHERED, directory, sizeof(directory));
    if (geteuid() == 0)
        return;
    assert(chmod(directory, 0555) == 0);
    assert(preset_store_overwrite(&update) == PRESET_STORE_IO);
    assert(preset_store_save_new(&mine, &saved) == PRESET_STORE_IO);
    assert(chmod(directory, 0755) == 0);
    assert(preset_store_load(DISPLAY_DITHERED, "user-1.json", &loaded) == PRESET_STORE_OK &&
           loaded.black_pulses == 2);
    assert(!exists(DISPLAY_DITHERED, "user-2.json") &&
           !exists(DISPLAY_DITHERED, "user-1.json.tmp"));
    char blocked[400];
    snprintf(blocked, sizeof(blocked), "%s/inkboy", root);
    char moved[400];
    snprintf(moved, sizeof(moved), "%s/inkboy-away", root);
    assert(rename(blocked, moved) == 0);
    FILE *f = fopen(blocked, "wb");
    assert(f);
    fclose(f);
    assert(preset_store_save_new(&mine, &saved) == PRESET_STORE_IO);
}
