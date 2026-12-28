#pragma once

const char *game_session_name(void) { return ""; }
esp_err_t game_session_set_video(const game_video_t *video) {
    (void)video;
    return ESP_OK;
}
typedef struct {
    const char *title, *items, *subtitle;
    int choice, direction;
    void (*before)(void);
} event_t;
static event_t events[128];
static unsigned event_count, event_index;

static int scripted_menu(const char *title, const char *subtitle, const char *const *items,
                         unsigned count, unsigned *selected, int *direction) {
    (void)selected;
    assert(event_index < event_count);
    event_t e = events[event_index++];
    char joined[512] = "";
    for (unsigned i = 0; i < count; ++i) {
        strcat(joined, i ? "," : "");
        strcat(joined, items[i]);
    }
    if (strcmp(title, e.title) || (e.items && strncmp(joined, e.items, strlen(e.items))) ||
        (e.subtitle && strcmp(subtitle, e.subtitle))) {
        fprintf(stderr, "event %u: got '%s' / '%s' / '%s'\n   expected '%s' / '%s' / '%s'\n",
                event_index, title, subtitle, joined, e.title, e.subtitle ? e.subtitle : "*",
                e.items ? e.items : "*");
        assert(0);
    }
    if (e.before)
        e.before();
    if (direction)
        *direction = e.direction ? e.direction : 1;
    return e.choice;
}

static void push(const char *title, int choice, const char *items, const char *subtitle) {
    events[event_count++] = (event_t){title, items, subtitle, choice, 0, NULL};
}
static bool leave_advanced;
static void push_dir(const char *title, int choice, int direction, const char *items) {
    if (strcmp(title, "SETTINGS")) {
        events[event_count++] = (event_t){title, items, NULL, choice, direction, NULL};
        return;
    }
    if (leave_advanced) {
        push("ADVANCED DISPLAY", -1, NULL, NULL);
        leave_advanced = false;
    }
    if (!event_count)
        push("SETTINGS", 0, "DISPLAY,CONTROLLER,SOUND,FPS,USB SD CARD", "");
    const unsigned advanced = display_config_get().mode == DISPLAY_DITHERED ? 2 : 3;
    const char *expected = NULL;
    if (items) {
        const char *preset = strstr(items, "PRESET: ");
        const char *end = strchr(preset, ',');
        char *label = malloc(80);
        snprintf(label, 80, "PANEL %.*s", (int)(end ? (size_t)(end - preset) : strlen(preset)),
                 preset);
        expected = label;
    }
    push("DISPLAY", advanced, NULL, NULL);
    if (choice == 8) {
        push("ADVANCED DISPLAY", -1, expected, NULL);
        push("DISPLAY", -1, NULL, NULL);
        push("SETTINGS", -1, NULL, NULL);
        return;
    }
    push("ADVANCED DISPLAY", choice == 1 ? 0 : 1, expected, NULL);
    leave_advanced = true;
    if (display_config_get().mode == DISPLAY_DITHERED && choice != 1) {
        events[event_count++] =
            (event_t){"DITHERED TUNING", NULL, NULL, choice == 3 ? 0 : 1, direction, NULL};
        push("DITHERED TUNING", -1, NULL, NULL);
    }
}
static void push_before(const char *title, int choice, const char *items, void (*before)(void)) {
    events[event_count++] = (event_t){title, items, NULL, choice, 0, before};
}

#define SETTINGS "SETTINGS"
#define PRESET "PRESET"
#define D_ITEMS "DISPLAY: FAST DITHERED,PRESET: "
#define G_ITEMS "DISPLAY: FAST GRAYSCALE,PRESET: "

static void run_script(void) {
    event_index = 0;
    settings_ui_open();
    if (event_index != event_count) {
        fprintf(stderr, "stopped after %u of %u events\n", event_index, event_count);
        assert(0);
    }
    event_count = event_index = 0;
}
