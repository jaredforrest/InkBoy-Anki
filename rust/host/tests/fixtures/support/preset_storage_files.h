#pragma once

static char root[256];

static void make_dir(const char *path) {
    assert(mkdir(path, 0777) == 0 || access(path, F_OK) == 0);
}

static void begin(void) {
    host_fakes_reset();
    fake_storage_reset();
    assert(chdir(getenv("HOST_TEST_DIR")) == 0);
    snprintf(root, sizeof(root),
             "."); /* Keeps paths short however deep the scratch directory is. */
    snprintf(fake_storage.root, sizeof(fake_storage.root), "%s", root);
}

static void mode_dir(display_mode_t mode, char *path, size_t size) {
    snprintf(path, size, "%s/inkboy", root);
    make_dir(path);
    snprintf(path, size, "%s/inkboy/presets", root);
    make_dir(path);
    snprintf(path, size, "%s/inkboy/presets/%s", root,
             mode == DISPLAY_DITHERED ? "dithered" : "grayscale");
    make_dir(path);
}

static void put_text(display_mode_t mode, const char *file, const void *text, size_t length) {
    char directory[300], path[400];
    mode_dir(mode, directory, sizeof(directory));
    snprintf(path, sizeof(path), "%s/%s", directory, file);
    FILE *f = fopen(path, "wb");
    assert(f && fwrite(text, 1, length, f) == length);
    fclose(f);
}

static display_preset_t dithered(const char *name, unsigned black, unsigned white) {
    display_preset_t p = {
        .mode = DISPLAY_DITHERED, .black_pulses = (uint8_t)black, .white_pulses = (uint8_t)white};
    snprintf(p.name, sizeof(p.name), "%s", name);
    assert(display_preset_valid(&p));
    return p;
}

static display_preset_t gray(const char *name, unsigned dose) {
    display_preset_t p = *display_preset_default(DISPLAY_GRAYSCALE);
    snprintf(p.name, sizeof(p.name), "%s", name);
    p.gray.tuning.dose[0][1] = (uint8_t)dose;
    assert(display_preset_valid(&p));
    return p;
}

static void put_preset_in(display_mode_t directory, const char *file, const display_preset_t *p) {
    char json[PRESET_JSON_MAX];
    size_t length;
    assert(preset_json_encode(p, json, sizeof(json), &length));
    put_text(directory, file, json, length);
}

static void put_preset(const char *file, const display_preset_t *p) {
    put_preset_in(p->mode, file, p);
}

static char *read_all(display_mode_t mode, const char *file, size_t *length) {
    char directory[300], path[400];
    mode_dir(mode, directory, sizeof(directory));
    snprintf(path, sizeof(path), "%s/%s", directory, file);
    FILE *f = fopen(path, "rb");
    if (!f)
        return NULL;
    char *text = calloc(1, 9000);
    *length = fread(text, 1, 8999, f);
    fclose(f);
    return text;
}

static void unlink_user(display_mode_t mode, const char *file) {
    char directory[300], path[400];
    mode_dir(mode, directory, sizeof(directory));
    snprintf(path, sizeof(path), "%s/%s", directory, file);
    assert(unlink(path) == 0);
}

static bool exists(display_mode_t mode, const char *file) {
    size_t length;
    char *text = read_all(mode, file, &length);
    free(text);
    return text != NULL;
}

static void names_are(const preset_entry_t *entries, unsigned count, const char *expected) {
    char joined[512] = "";
    for (unsigned i = 0; i < count; ++i) {
        strcat(joined, i ? "," : "");
        strcat(joined, entries[i].name);
    }
    if (strcmp(joined, expected)) {
        fprintf(stderr, "got %s, expected %s\n", joined, expected);
        assert(0);
    }
}
