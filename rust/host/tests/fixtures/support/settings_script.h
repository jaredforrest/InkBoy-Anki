#pragma once

static void check_controller_items(const char *title, const char *const *items, unsigned count,
                                   unsigned *selected) {
    if (!strcmp(title, "CONTROLLER")) {
        assert(count == 2 && !strncmp(items[0], "CONNECTION:", 11) &&
               !strcmp(items[1], "MAP BUTTONS"));
        if (!chip && !label_checks++)
            assert(!strcmp(items[0], "CONNECTION: WIRED"));
    }
    if (!strcmp(title, "CONNECTION") && !chip && !select_checks++)
        assert(*selected == CONTROLLER_WIRED);
    if (!strcmp(title, "CONNECTION"))
        assert(count == 3 && !strcmp(items[0], "BLUETOOTH") && !strcmp(items[1], "USB") &&
               !strcmp(items[2], "WIRED"));
}
static void check_display_items(const char *title, const char *const *items, unsigned count) {
    if (!strcmp(title, "DISPLAY MODE"))
        assert(count == 3 && !strcmp(items[2], "STANDARD WAVESHARE"));
    if (!strcmp(title, "DISPLAY")) {
        display_mode_t mode = display_config_get().mode;
        if (mode == DISPLAY_STANDARD)
            assert(count == 2);
        if (mode == DISPLAY_DITHERED)
            assert(count == 3);
        if (mode == DISPLAY_GRAYSCALE)
            assert(count == 4 && !strcmp(items[2], "GRAPHICS: PERFORMANCE"));
    }
    if (!strcmp(title, "ADVANCED DISPLAY"))
        assert(count == (display_config_get().mode == DISPLAY_DITHERED ? 2u : 3u));
}
static int script(const char *title, const char *subtitle, const char *const *items, unsigned count,
                  unsigned *selected, int *direction) {
    (void)subtitle;
    (void)selected;
    assert(cursor < size);
    event_t e = events[cursor++];
    assert(!strcmp(title, e.title));
    if (!strcmp(title, "SETTINGS")) {
        assert(count == 5 && !strcmp(items[0], "DISPLAY") && !strcmp(items[1], "CONTROLLER") &&
               !strcmp(items[2], "SOUND") && !strcmp(items[3], "FPS") &&
               !strcmp(items[4], "USB SD CARD"));
    }
    check_controller_items(title, items, count, selected);
    check_display_items(title, items, count);
    if (direction)
        *direction = e.direction;
    return e.choice;
}
