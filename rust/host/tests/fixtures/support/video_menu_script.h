#pragma once

void gray_settings_ui_open(void) {}
void gray_settings_ui_transition_test(void) {}
esp_err_t gray_settings_ui_activate(const display_preset_t *p, bool modified) {
    return display_preset_set_active(p, modified);
}

static const game_entry_t zelda = {"zelda.gb"}, mario = {"mario.gb"};
static const game_entry_t *game = &zelda;
const char *game_session_name(void) { return game->name; }
esp_err_t game_session_set_video(const game_video_t *video) {
    esp_err_t error = game_video_save(game, video);
    if (!error)
        display_config_set_game_video(video);
    return error;
}

typedef struct {
    const char *title, *items;
    int choice;
} event_t;
static event_t events[64];
static unsigned event_count, event_index;

static int scripted_menu(const char *title, const char *subtitle, const char *const *items,
                         unsigned count, unsigned *selected, int *direction) {
    (void)subtitle;
    (void)selected;
    (void)direction;
    char joined[512] = "";
    for (unsigned i = 0; i < count; ++i) {
        assert(strlen(items[i]) <= 30); /* One line at the small menu size. */
        strcat(joined, i ? "," : "");
        strcat(joined, items[i]);
    }
    assert(event_index < event_count);
    event_t e = events[event_index++];
    if (strcmp(title, e.title) || (e.items && strcmp(joined, e.items))) {
        fprintf(stderr, "event %u: got '%s' / '%s'\n   expected '%s' / '%s'\n", event_index, title,
                joined, e.title, e.items ? e.items : "*");
        assert(0);
    }
    return e.choice;
}

static void push(const char *title, int choice, const char *items) {
    events[event_count++] = (event_t){title, items, choice};
}
static void play_script(void (*open)(void)) {
    open();
    assert(event_index == event_count);
    event_index = event_count = 0;
}

static void load(const game_entry_t *next) {
    game_video_t video;
    game = next;
    (void)game_video_load(game, &video);
    display_config_set_game_video(&video);
}

static nvs_handle_t settings;
static void restart(void) {
    display_config_set(&(display_config_t){.mode = DISPLAY_GRAYSCALE,
                                           .graphics = GRAPHICS_BALANCED,
                                           .custom_base = GRAPHICS_BALANCED});
    settings_ui_load_display();
    settings_ui_load_toggles();
}

static const char *const BASE =
    "MODE: FAST GRAYSCALE,BORDER: BLACK LOGO,GRAPHICS: BALANCED,SCENE REFRESH: OFF,ADVANCED";
