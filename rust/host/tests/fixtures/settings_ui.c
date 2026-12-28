#include <assert.h>
#include <string.h>
#include "controller.h"
#include "display_config.h"
#include "display_preset_test.h"
#include "fake_game_audio.h"
#include "fake_game_storage.h"
#include "fake_input.h"
#include "fake_menu.h"
#include "fake_ble_gamepad.h"
#include "fake_usb_gamepad.h"
#include "fake_wired.h"
#include "fake_screen.h"
#include "gray_settings_ui.h"
#include "host_fakes.h"
#include "settings_ui.h"
#include "game_session.h"
static unsigned tuning, transitions, cursor, size;
static int saved_transport = -1;
static unsigned chip = 1, restarts;
static bool restart_fails;
static unsigned label_checks, select_checks, usb_sd_requests;
void usb_sd_request(void) { ++usb_sd_requests; }
bool power_restart(controller_transport_t t) {
    if (restart_fails)
        return false;
    assert(controller_save(t) == ESP_OK);
    ++restarts;
    return true;
}
static nvs_handle_t settings;
const char *game_session_name(void) { return ""; }
esp_err_t game_session_set_video(const game_video_t *video) {
    (void)video;
    return ESP_OK;
}
void gray_settings_ui_open(void) { ++tuning; }
void gray_settings_ui_transition_test(void) { ++transitions; }
esp_err_t gray_settings_ui_activate(const display_preset_t *p, bool modified) {
    return display_preset_set_active(p, modified);
}
typedef struct {
    const char *title;
    int choice, direction;
} event_t;
static event_t events[64];
static void push(const char *title, int choice) { events[size++] = (event_t){title, choice, 1}; }
#include "settings_script.h"
#include "settings_transport.h"
#include "settings_failures.h"
int main(int argc, char **argv) {
    assert(argc == 2);
    if (!strcmp(argv[1], "usb-sd")) {
        usb_sd_menu();
        return 0;
    }
    if (!strcmp(argv[1], "standard")) {
        standard();
        return 0;
    }
    if (!strcmp(argv[1], "wired")) {
        wired_restarts();
        return 0;
    }
    if (!strcmp(argv[1], "wired-fallback")) {
        wired_fallback();
        return 0;
    }
    if (!strcmp(argv[1], "transport-failures")) {
        transport_failures();
        return 0;
    }
    if (!strcmp(argv[1], "startup")) {
        startup_validation();
        return 0;
    }
    if (!strcmp(argv[1], "commit")) {
        commit_failure();
        return 0;
    }
    if (!strcmp(argv[1], "groups")) {
        groups();
        return 0;
    }
    if (!strcmp(argv[1], "transports")) {
        transports();
        return 0;
    }
    if (!strcmp(argv[1], "failures")) {
        failures();
        return 0;
    }
    usb_failure();
    return 0;
}
