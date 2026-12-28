#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "display_config.h"
#include "fake_input.h"
#include "fake_menu_idle.h"
#include "menu_idle.h"
#include "gb_emulator.h"
#include "host_fakes.h"
#include "menu.h"
#include "screen.h"
#include "fast_display.h"
#include "controller.h"
#include "menu_inputs.h"
#include "menu_display.h"
#include "menu_navigation.h"
static bool disconnected(void) { return false; }
static bool connected(void) { return true; }
static bool idle_now(void) {
    idle_back = true;
    return true;
}

/* Each wait must target the next real deadline: analog power-down, controller recheck or attempt
 * end. */
static int choose_once(const char *title, controller_status_t status, unsigned waits) {
    unsigned selected = 0;
    input_step = 0;
    idle_back = false;
    status_value = status;
    back_after_waits = waits;
    fake_input_waits = fake_menu_idle_calls = services = menu_draws = 0;
    return menu_choose(title, "", items, 7, &selected, NULL);
}

static void check_connected_waits(void) {
    /* USB: PC stays awake 10 s after input as before, then waits the same way. */
    assert(choose_once("SETTINGS", CONTROLLER_USB_PC, 1) == -1 && fake_input_waits == 1 &&
           !fake_menu_idle_calls);
    assert(fake_input_last_deadline == fake_input_last_wait_at + 750000);
    assert(choose_once("SETTINGS", CONTROLLER_USB_PC, 3) == -1 && fake_input_waits == 2 &&
           fake_menu_idle_calls == 1);
    assert(fake_input_last_deadline - fake_input_last_wait_at > MENU_PC_AWAKE_US - 1100000 &&
           fake_menu_idle_last_deadline == INT64_MAX);
    fake_input_connected =
        connected; /* Wired reports connected through input_connected() as well. */
    /* Wired is connected but not remote: no 10 ms polling, only the panel's own deadline. */
    assert(choose_once("SETTINGS", CONTROLLER_WIRED_CONNECTED, 1) == -1 &&
           fake_menu_idle_last_deadline - fake_menu_idle_last_at > 10000);
    assert(choose_once("SETTINGS", CONTROLLER_BLE_CONNECTED, 1) == -1 &&
           fake_menu_idle_last_deadline == fake_menu_idle_last_at + 10000);
    int64_t began = host_clock_us;
    assert(choose_once("SETTINGS", CONTROLLER_BLE_CONNECTED, 1500) == -1);
    assert(host_clock_us - began >= 14900000); /* No zero-length waits with a controller. */
    assert(screen_close());
}

static void waits(void) {
    start(10);
    fake_input_wait_to_deadline = true;
    fake_input_connected = disconnected;
    fake_menu_idle_hook = idle_now;
    assert(choose_once("SETTINGS", CONTROLLER_USB_OFF, 99) ==
           -1); /* Clean first draw: sleeps at once, nothing due. */
    assert(fake_menu_idle_calls == 1 && !fake_input_waits &&
           fake_menu_idle_last_deadline == INT64_MAX);
    fake_menu_idle_hook = NULL;
    /* Partial draw: sleeps through settling's end to the analog power-down, which runs on time. */
    assert(choose_once("SETTINGS", CONTROLLER_USB_OFF, 2) == -1 && offs == 1 && !fake_input_waits);
    assert(analog_off_at == update_end + 750000 && fake_menu_idle_last_deadline == INT64_MAX);
    assert(choose_once("SETTINGS", CONTROLLER_BLE_WAIT, 1) == -1 &&
           fake_menu_idle_last_deadline == fake_menu_idle_last_at + 200000);
    assert(choose_once("HOME", CONTROLLER_USB_WAIT, 1) == -1);
    assert(fake_menu_idle_last_deadline >= fake_menu_idle_last_at &&
           fake_menu_idle_last_deadline <= fake_menu_idle_last_at + 200000);
    parked_value = true; /* Parked: the badge cannot change by itself, so no 200 ms polling. */
    unsigned before_offs = offs;
    assert(choose_once("HOME", CONTROLLER_USB_WAIT, 2) == -1 && offs == before_offs + 1 &&
           fake_menu_idle_last_deadline == INT64_MAX);
    flip_at = 2;
    flip_to = CONTROLLER_USB_CONNECTED; /* A host stop/start rechecks the badge at once. */
    assert(choose_once("HOME", CONTROLLER_USB_WAIT, 1) == -1 && menu_draws == 2 &&
           draw_at[1] - draw_at[0] < 200000);
    parked_value = false;
    flip_at = 0;
    probe_deadline =
        host_clock_us + 300000; /* A running connection attempt ends before analog power-down. */
    assert(choose_once("SETTINGS", CONTROLLER_USB_OFF, 1) == -1 &&
           fake_menu_idle_last_deadline == probe_deadline);
    probe_deadline = INT64_MAX;
    check_connected_waits();
}

int main(int argc, char **argv) {
    assert(argc == 2);
    static const struct {
        const char *name;
        void (*run)(void);
    } cases[] = {
        {"confirm", confirmations},           {"waits", waits},
        {"hardware", hardware_navigation},    {"navigation", navigation},
        {"display_failure", display_failure}, {"long_titles", long_titles},
        {"mode_change", mode_change},
    };
    for (size_t i = 0; i < sizeof(cases) / sizeof(cases[0]); i++) {
        if (!strcmp(argv[1], cases[i].name)) {
            cases[i].run();
            return 0;
        }
    }
    assert(0);
    return 1;
}
