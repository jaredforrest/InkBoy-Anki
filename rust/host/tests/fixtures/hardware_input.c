#include <assert.h>
#include <setjmp.h>
#include <string.h>
#include "input.h"
#include "screen.h"
#include "fast_display.h"
#include "controller.h"
#include "display_config.h"
#include "driver/gpio.h"
#include "host_fakes.h"
#include "hardware_harness.h"
#include "hardware_interrupts.h"
static void check_gestures(void) {
    tap(0, INPUT_SELECT);
    tap(18, INPUT_NEXT);
    hold(0, INPUT_PREVIOUS);
    hold(18, INPUT_BACK);
    input_set_gameplay(true);
    for (unsigned i = 0; i < 2; ++i) {
        int pin = i ? 18 : 0;
        sample(pin, 0, 1);
        sample(pin, 0, 30000);
        assert(input_hardware_event() == (i ? INPUT_NEXT : INPUT_SELECT));
        input_set_gameplay(false);
        sample(pin, 1, 10000);
        sample(pin, 1, 30000);
        assert(!input_hardware_event());
        input_set_gameplay(true);
    }
    input_set_gameplay(false);
    sample(0, 0, 1);
    sample(18, 0, 1);
    sample(0, 0, 30000);
    sample(18, 0, 700000);
    sample(0, 1, 1);
    sample(18, 1, 1);
    sample(0, 1, 30000);
    assert(!input_hardware_event());
    host_gpio_level[0] = 0;
    assert(input_start_hardware_watch() == ESP_OK);
    sample(0, 1, 1000000);
    sample(0, 1, 30000);
    assert(!input_hardware_event());
}

static void check_mapping(const char *scenario) {
    nvs_handle_t n;
    assert(nvs_open("gamepad", NVS_READWRITE, &n) == ESP_OK);
    input_load_mapping(n);
    uint8_t old[8];
    size_t size = sizeof old;
    assert(input_mapping_valid());
    if (!strcmp(scenario, "cancel"))
        cancel_step = 4;
    if (!strcmp(scenario, "failure"))
        host_nvs_commit_error = ESP_FAIL;
    bool ok = input_calibrate();
    if (!strcmp(scenario, "map")) {
        assert(ok && prompts == 8 && fulls == 1 && updates == 7 && host_nvs_commits == 1);
        assert(nvs_get_blob(n, "buttons", old, &size) == ESP_OK);
        const uint8_t expected[] = {16, 32, 128, 64, 8, 4, 1, 2};
        assert(!memcmp(old, expected, 8));
    } else
        assert(!ok && input_mapping_valid());
}

static void check_console(void) {
    sample(0, 0, 1);
    sample(18, 0, 1);
    sample(0, 0, 30000);
    sample(18, 0, 2000000);
    assert(input_hardware_event() == INPUT_PC && console_requests == 1);
    sample(18, 0, 2000000);
    assert(!input_hardware_event() && console_requests == 1);
    sample(0, 1, 1);
    sample(18, 1, 1);
    sample(0, 1, 30000);
    assert(!input_hardware_event());
}

static void check_console_continuous(void) {
    sample(0, 0, 1);
    sample(18, 0, 30000);
    sample(18, 0, 1000000);
    sample(0, 1, 1);
    sample(0, 1, 30000);
    sample(18, 0, 2000000);
    assert(!input_hardware_event() && console_requests == 0);
    sample(0, 0, 1);
    sample(0, 0, 1999999);
    assert(!input_hardware_event());
    sample(0, 0, 1);
    assert(input_hardware_event() == INPUT_PC && console_requests == 1);
}

int main(int argc, char **argv) {
    assert(argc == 2);
    init();
    if (!strcmp(argv[1], "gestures")) {
        check_gestures();
        return 0;
    }
    if (!strcmp(argv[1], "irq_broken")) {
        host_gpio_interrupts_broken =
            true; /* E.g. a masked interrupt: the self-test must catch it. */
        later(100000, 0, 0);
        later(200000, 0, 1);
        stop_at = host_clock_us + 400000;
        host_delay_hook = poll_until_stop;
        if (!setjmp(stop))
            host_task_run(host_task_find("player_buttons"));
        assert(host_log_count("self_test_failed") == 1 && input_hardware_event() == INPUT_SELECT);
        assert(input_sleep_wakeup(true) ==
               ESP_ERR_INVALID_STATE); /* Menu idle refuses while polling. */
        return 0;
    }
    if (!strncmp(argv[1], "irq_", 4)) {
        interrupts(argv[1]);
        return 0;
    }
    if (!strcmp(argv[1], "console")) {
        check_console();
        return 0;
    }
    if (!strcmp(argv[1], "console_continuous")) {
        check_console_continuous();
        return 0;
    }
    check_mapping(argv[1]);
    return 0;
}
