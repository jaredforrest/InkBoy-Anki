#pragma once

static void missing_directory_is_empty(void) {
    begin();
    preset_entry_t entries[PRESET_LIST_MAX];
    unsigned count = 99;
    assert(preset_store_list(DISPLAY_DITHERED, entries, &count) == PRESET_STORE_OK && count == 0);
    char directory[300];
    mode_dir(DISPLAY_DITHERED, directory, sizeof(directory));
    assert(preset_store_list(DISPLAY_GRAYSCALE, entries, &count) == PRESET_STORE_OK && count == 0);
    assert(preset_store_list(DISPLAY_DITHERED, entries, &count) == PRESET_STORE_OK && count == 0);
    assert(preset_store_list(DISPLAY_MODE_COUNT, entries, &count) == PRESET_STORE_IO && count == 0);
}

static void lists_sorted_and_skips_invalid(void) {
    begin();
    display_preset_t d = dithered("zeta", 1, 1);
    put_preset("z.json", &d);
    d = dithered("Alpha", 2, 2);
    put_preset("a.json", &d);
    d = dithered("beta", 3, 3);
    put_preset("Upper.JSON", &d);
    d = dithered("Alpha", 4, 4);
    put_preset("a-second.json", &d);
    d = dithered("Default", 5, 5);
    put_preset("default.json", &d);
    d = dithered("DEFAULT", 5, 5);
    put_preset("shout.json", &d);
    d = gray("Gray One", 3);
    put_preset("gray.json", &d);
    put_preset_in(DISPLAY_DITHERED, "misfiled.json", &d);
    put_text(DISPLAY_DITHERED, "broken.json", "{\"format\":", 10);
    put_text(DISPLAY_DITHERED, "empty.json", "", 0);
    const char *no_settings =
        "{\"format\": \"inkboy-preset-v1\", \"mode\": \"dithered\", \"name\": \"X\"}";
    put_text(DISPLAY_DITHERED, "missing.json", no_settings, strlen(no_settings));
    char big[9000];
    memset(big, ' ', sizeof(big));
    put_text(DISPLAY_DITHERED, "big.json", big, sizeof(big));
    put_text(DISPLAY_DITHERED, "notes.txt", "hello", 5);
    put_text(DISPLAY_DITHERED, "a.json.bak", "x", 1);
    put_text(DISPLAY_DITHERED, "a.json.tmp", "x", 1);
    put_text(DISPLAY_DITHERED, "._a.json", "x", 1);
    put_text(DISPLAY_DITHERED, ".hidden.json", "x", 1);
    put_text(DISPLAY_DITHERED, "x.json.json.bak", "x", 1);
    put_text(DISPLAY_DITHERED, "name-that-is-far-too-long-for-the-menu.json", "{}", 2);
    char directory[300], path[400];
    mode_dir(DISPLAY_DITHERED, directory, sizeof(directory));
    snprintf(path, sizeof(path), "%s/folder.json", directory);
    make_dir(path);

    preset_entry_t entries[PRESET_LIST_MAX];
    unsigned count = 0;
    host_log_clear();
    assert(preset_store_list(DISPLAY_DITHERED, entries, &count) == PRESET_STORE_OK);
    names_are(entries, count, "Alpha,Alpha,beta,zeta");
    assert(!strcmp(entries[0].file, "a-second.json") && !strcmp(entries[1].file, "a.json") &&
           !strcmp(entries[2].file, "Upper.JSON"));
    assert(host_log_count("ignoring") == 5 && host_log_count("reserved") == 2);
    assert(host_log_count("broken.json: malformed JSON") == 1 &&
           host_log_count("big.json: file too large") == 1);
    assert(host_log_count("misfiled.json: wrong mode") == 1 &&
           host_log_count("missing.json: missing key") == 1 && host_log_count("empty.json") == 1);
    assert(host_log_count("name-that-is-far") == 0);
    count = 0;
    assert(preset_store_list(DISPLAY_GRAYSCALE, entries, &count) == PRESET_STORE_OK && count == 1);
    names_are(entries, count, "Gray One");
}

static void caps_the_list(unsigned reverse) {
    begin();
    for (unsigned i = 0; i < 20; ++i) {
        unsigned n = reverse ? 20 - i : i + 1;
        char name[16], file[32];
        snprintf(name, sizeof(name), "P%02u", n);
        snprintf(file, sizeof(file), "f%02u.json", (n * 7) % 20);
        display_preset_t p = dithered(name, 1 + n % 8, 2);
        put_preset(file, &p);
    }
    preset_entry_t entries[PRESET_LIST_MAX];
    unsigned count = 0;
    assert(preset_store_list(DISPLAY_DITHERED, entries, &count) == PRESET_STORE_OK &&
           count == PRESET_LIST_MAX);
    for (unsigned i = 0; i < count; ++i) {
        char name[16];
        snprintf(name, sizeof(name), "P%02u", i + 1);
        assert(!strcmp(entries[i].name, name));
    }
    display_preset_t saved, source = dithered("Default", 3, 3);
    assert(preset_store_save_new(&source, &saved) == PRESET_STORE_FULL &&
           !exists(DISPLAY_DITHERED, "user-1.json"));
}
