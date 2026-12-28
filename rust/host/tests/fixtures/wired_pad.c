#define CONFIG_PM_ENABLE 1
#include "menu_idle.c"
#include <assert.h>
#include <setjmp.h>
#include <string.h>
#include "fake_ble_gamepad.h"
#include "fake_usb_gamepad.h"
#include "fake_wired.h"
#include "host_fakes.h"
#include "wired_pad.h"

bool game_session_save_idle(void) { return true; }

enum { DOWN = 1, LEFT = 2, UP = 4, RIGHT = 8, SELECT = 16, B = 32, A = 64, START = 128 };
/* Pin levels: A buttons at bits 0..6, Start on GPB0 at bit 8; 1 is released. */
static uint16_t levels(uint8_t mask) {
    return (uint16_t)(0xffff & ~((mask & 0x7f) | ((mask & 0x80) << 1)));
}

static TaskHandle_t watch(void) {
    TaskHandle_t t = host_task_find("player_buttons");
    assert(t);
    return t;
}
static unsigned run_watch(void) {
    unsigned before = host_task_delays();
    host_task_run(watch());
    return host_task_delays() - before;
}
static jmp_buf stop;
static unsigned delays_left;
static void limit(void) {
    if (!--delays_left)
        longjmp(stop, 1);
}
/* The task polls without blocking while it samples, so cut it off after n delays. */
static void run_limited(unsigned n) {
    delays_left = n;
    host_delay_hook = limit;
    if (!setjmp(stop))
        host_task_run(watch());
    host_delay_hook = NULL;
}
static bool int_armed(void) {
    return host_gpio_interrupt_armed(WIRED_PAD_INT, GPIO_INTR_LOW_LEVEL);
}

static void boot(int saved, unsigned present) {
    host_fakes_reset();
    fake_usb_reset();
    fake_mcp_reset(present);
    fake_ble_started = false;
    fake_ble_starts = fake_ble_stops = 0;
    if (saved >= 0)
        host_nvs_seed("gamepad", "controller", HOST_NVS_U8, &(uint8_t){(uint8_t)saved}, 1);
    nvs_handle_t handle;
    assert(nvs_open("gamepad", NVS_READWRITE, &handle) == ESP_OK);
    assert(input_start_hardware_watch() == ESP_OK);
    controller_load(handle);
    input_load_mapping(handle);
}

static void wired(unsigned present) {
    boot(CONTROLLER_WIRED, present);
    assert(controller_start() == ESP_OK && controller_transport() == CONTROLLER_WIRED);
    run_watch();
}

static void decoding(void) {
    assert(wired_pad_decode(0xff, 0xff) == 0);
    assert(wired_pad_decode(0xfe, 0xff) == DOWN && wired_pad_decode(0xfd, 0xff) == LEFT &&
           wired_pad_decode(0xfb, 0xff) == UP);
    assert(wired_pad_decode(0xf7, 0xff) == RIGHT && wired_pad_decode(0xef, 0xff) == SELECT);
    assert(wired_pad_decode(0xdf, 0xff) == B && wired_pad_decode(0xbf, 0xff) == A);
    assert(wired_pad_decode(0xff, 0xfe) == START);
    assert(wired_pad_decode(0x7f, 0xfe) == START &&
           wired_pad_decode(0xff, 0x7f) == 0); /* GPA7 and GPB7 are ignored. */
    assert(wired_pad_decode(0x00, 0x00) == 0xff);
}

#include "wired_setup.h"
#include "wired_sampling.h"
static void sleep_in_wired_menus(void) {
    wired(1);
    assert(controller_connected() && !controller_remote_connected() && possible(NULL));
    assert(input_sleep_wakeup(true) == ESP_OK && host_gpio_wake[WIRED_PAD_INT] &&
           host_trace_has("gpio_wakeup_enable(44,4)"));
    assert(input_sleep_wakeup(false) == ESP_OK && !host_gpio_wake[WIRED_PAD_INT] &&
           host_trace_has("gpio_wakeup_disable(44)"));
    fake_mcp_pins(levels(DOWN));
    assert(button_down(NULL)); /* INT low: the backstop sees a press the wake missed. */
    run_watch();
    host_clock_us += 20000;
    run_watch();
    assert(controller_raw() == DOWN && !possible(NULL)); /* Held: not quiet. */
    fake_mcp_pins(levels(0));
    run_watch();
    host_clock_us += 20000;
    run_watch();
    assert(possible(NULL) && !button_down(NULL));
}

static void other_transports_leave_pin_alone(void) {
    boot(-1, 1);
    assert(controller_start() == ESP_OK);
    host_gpio_level[WIRED_PAD_INT] = 0;
    assert(!button_down(NULL) && input_sleep_wakeup(true) == ESP_OK &&
           !host_gpio_wake[WIRED_PAD_INT]);
    assert(controller_remote_connected() == controller_connected());
    assert(!int_armed() && !fake_mcp_reads);
}

static void usb_stays_off(void) {
    wired(1);
    assert(!usb_gamepad_running() && !controller_host_running() && !controller_parked() &&
           !controller_plug_pending());
    assert(!controller_menu_service() && controller_menu_deadline() == INT64_MAX &&
           controller_toggle_usb() == ESP_OK);
    assert(!fake_usb_starts && !controller_bluetooth_started());
}

int main(int argc, char **argv) {
    assert(argc == 2);
    static const struct {
        const char *name;
        void (*run)(void);
    } cases[] = {
        {"decoding", decoding},
        {"setup", probe_and_setup},
        {"missing", missing_chip_falls_back},
        {"saved", saved_values},
        {"restart", restart_is_decided_by_the_saved_choice},
        {"debounce", debounce_10ms},
        {"bounce", short_bounce_is_ignored},
        {"failure", int_stuck_low_keeps_sampling},
        {"unplug", unplugged_pad_releases_and_sleeps},
        {"sleep", sleep_in_wired_menus},
        {"others", other_transports_leave_pin_alone},
        {"usb", usb_stays_off},
    };
    for (unsigned i = 0; i < sizeof(cases) / sizeof(cases[0]); ++i)
        if (!strcmp(argv[1], cases[i].name)) {
            cases[i].run();
            return 0;
        }
    assert(0);
}
