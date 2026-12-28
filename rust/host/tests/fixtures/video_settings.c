#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include "display_preset.h"
#include "fake_game_storage.h"
#include "fake_menu.h"
#include "game_session.h"
#include "game_video.h"
#include "gray_settings_ui.h"
#include "host_fakes.h"
#include "settings_ui.h"
#include "video_ui.h"

#include "video_menu_script.h"
#include "video_tuning.h"
static void per_game(void) {
    load(&zelda);
    push("VIDEO SETTINGS", 2,
         "MODE: FAST GRAYSCALE,BORDER: BLACK LOGO,GRAPHICS: BALANCED,SCENE REFRESH: OFF");
    push("GRAPHICS", 1, "GLOBAL: BALANCED,QUALITY,BALANCED,PERFORMANCE");
    push("VIDEO SETTINGS", 3,
         "MODE: FAST GRAYSCALE,BORDER: BLACK LOGO,GRAPHICS: QUALITY *,SCENE REFRESH: OFF,USE "
         "GLOBAL SETTINGS");
    push("SCENE REFRESH", 2, "GLOBAL: OFF,OFF,ON");
    push("VIDEO SETTINGS", -1,
         "MODE: FAST GRAYSCALE,BORDER: BLACK LOGO,GRAPHICS: QUALITY *,SCENE REFRESH: ON *,USE "
         "GLOBAL SETTINGS");
    play_script(video_ui_open_game);
    load(&mario);
    assert(!display_config_game_video().overrides &&
           display_config_for_game().graphics == GRAPHICS_BALANCED);
    push("VIDEO SETTINGS", 0, NULL);
    push("DISPLAY MODE", 1,
         "GLOBAL: FAST GRAYSCALE,FAST DITHERED,FAST GRAYSCALE,STANDARD WAVESHARE");
    push("VIDEO SETTINGS", -1, "MODE: FAST DITHERED *,BORDER: BLACK LOGO,USE GLOBAL SETTINGS");
    play_script(video_ui_open_game);

    /* A global change reaches every setting a game has not chosen itself. */
    push("DISPLAY", 1, BASE);
    push("GAME BORDER", 3, NULL);
    push("DISPLAY", 2, NULL);
    push("GRAPHICS", 2, NULL);
    push("DISPLAY", -1, NULL);
    play_script(video_ui_open);
    load(&zelda);
    display_config_t c = display_config_for_game();
    assert(c.mode == DISPLAY_GRAYSCALE && c.border == BORDER_FILL &&
           c.graphics == GRAPHICS_QUALITY && c.scene_refresh);
    assert(display_config_get().graphics == GRAPHICS_PERFORMANCE);
    display_config_set_playing(true);
    assert(display_config_get().graphics == GRAPHICS_QUALITY);
    display_config_set_playing(false);
    assert(display_config_get().graphics == GRAPHICS_PERFORMANCE);

    push("VIDEO SETTINGS", 2,
         "MODE: FAST GRAYSCALE,BORDER: FILL SCREEN,GRAPHICS: QUALITY *,SCENE REFRESH: ON *,USE "
         "GLOBAL SETTINGS");
    push("GRAPHICS", 0, "GLOBAL: PERFORMANCE,QUALITY,BALANCED,PERFORMANCE");
    push("VIDEO SETTINGS", 3,
         "MODE: FAST GRAYSCALE,BORDER: FILL SCREEN,GRAPHICS: PERFORMANCE,USE GLOBAL SETTINGS");
    push("VIDEO SETTINGS", -1, "MODE: FAST GRAYSCALE,BORDER: FILL SCREEN,GRAPHICS: PERFORMANCE");
    play_script(video_ui_open_game);
    assert(access("./zelda.gb.video", F_OK) != 0 && access("./mario.gb.video", F_OK) == 0);
    load(&mario);
    assert(display_config_for_game().mode == DISPLAY_DITHERED);
}

static void put(const char *text) {
    FILE *f = fopen("./zelda.gb.video", "w");
    assert(f && fputs(text, f) >= 0);
    fclose(f);
}

static void files(void) {
    game_video_t v, r;
    for (unsigned mask = 1; mask < 16; ++mask)
        for (unsigned n = 0; n < 4; ++n) {
            v = (game_video_t){mask, (display_mode_t)(n % DISPLAY_MODE_COUNT), (game_border_t)n,
                               (graphics_t)n, n & 1};
            char json[GAME_VIDEO_JSON_MAX];
            size_t length;
            assert(game_video_encode(&v, json, sizeof json, &length) &&
                   game_video_decode(json, length, &r) && r.overrides == mask);
            assert(!game_video_encode(&v, json, length, &length));
            assert(!(mask & VIDEO_MODE) || r.mode == v.mode);
            assert(!(mask & VIDEO_BORDER) || r.border == v.border);
            assert(!(mask & VIDEO_GRAPHICS) || r.graphics == v.graphics);
            assert(!(mask & VIDEO_SCENE_REFRESH) || r.scene_refresh == v.scene_refresh);
        }
    assert(game_video_load(&zelda, &v) == ESP_OK && !v.overrides);
    static const char *const invalid[] = {
        "",
        "{ not json",
        "{}",
        "{\"format\":\"other\"}",
        "[1]",
        "{\"format\":\"inkboy-video-v1\",\"graphics\":\"ultra\"}",
        "{\"format\":\"inkboy-video-v1\",\"mode\":1}",
        "{\"format\":\"inkboy-video-v1\",\"border\":\"fill\",\"scene_refresh\":\"yes\"}"};
    for (unsigned i = 0; i < sizeof invalid / sizeof *invalid; ++i) {
        put(invalid[i]);
        assert(game_video_load(&zelda, &v) != ESP_OK && !v.overrides);
    }
    put("{\"format\":\"inkboy-video-v1\",\"graphics\":\"performance\",\"later\":3}");
    assert(game_video_load(&zelda, &v) == ESP_OK && v.overrides == VIDEO_GRAPHICS &&
           v.graphics == GRAPHICS_PERFORMANCE);

    /* Neither a missing card nor a failed write may change what is active. */
    load(&zelda);
    fake_storage.mount_error = ESP_FAIL;
    push("VIDEO SETTINGS", 2, NULL);
    push("GRAPHICS", 1, NULL);
    push("VIDEO SETTINGS", -1,
         "MODE: FAST GRAYSCALE,BORDER: BLACK LOGO,GRAPHICS: PERFORMANCE *,USE GLOBAL SETTINGS");
    play_script(video_ui_open_game);
    assert(fake_menu_notices == 1);
    fake_storage.mount_error = ESP_OK;
    host_nvs_set_error = ESP_FAIL;
    push("DISPLAY", 2, BASE);
    push("GRAPHICS", 0, NULL);
    push("DISPLAY", 3, BASE);
    push("DISPLAY", 4, BASE);
    push("ADVANCED DISPLAY", 3, NULL);
    push("RECOVERY TUNING", 0, NULL);
    push("BLACK PULSES", 0, NULL);
    push("RECOVERY TUNING", -1,
         "BLACK PULSES: 2,LIGHT RETURN: 2.5,DARK RETURN: 1,GROUPS: 8,TILE SIZE: 8,PATH MEMORY: 1 "
         "SEC");
    push("ADVANCED DISPLAY", -1, NULL);
    push("DISPLAY", -1, BASE);
    play_script(video_ui_open);
    assert(fake_menu_notices == 4);
}

int main(int argc, char **argv) {
    assert(argc == 2 && chdir(getenv("HOST_TEST_DIR")) == 0);
    host_fakes_reset();
    fake_storage_reset();
    snprintf(fake_storage.root, sizeof fake_storage.root, ".");
    fake_menu_hook = scripted_menu;
    assert(nvs_open("gamepad", NVS_READWRITE, &settings) == ESP_OK);
    settings_ui_init(settings);
    assert(display_preset_load_active() == ESP_OK);
    assert(display_config_get().graphics == GRAPHICS_BALANCED &&
           !display_config_get().scene_refresh);
    restart();
    switch (argv[1][0]) {
    case 'p':
        profiles();
        break;
    case 'g':
        global_menu();
        break;
    case 'c':
        custom_tuning();
        break;
    case 'o':
        per_game();
        break;
    default:
        files();
        break;
    }
    return 0;
}
