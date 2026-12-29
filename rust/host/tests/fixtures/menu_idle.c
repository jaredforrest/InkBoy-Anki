#include "menu_idle.h"
#include "controller.h"
#include "input.h"
#include "driver/gpio.h"
#include "esp_timer.h"
#include <stdio.h>
#include <assert.h>
#include <string.h>
#include "fake_ble_gamepad.h"
#include "fake_usb_gamepad.h"
#include "host_fakes.h"
#include "idle_harness.h"
#include "idle_wakeup.h"
#include "idle_service.h"
#include "idle_guards.h"
int main(int argc, char **argv) {
    assert(argc == 2);
    static const struct {
        const char *name;
        void (*run)(void);
    } cases[] = {
        {"usb_tap", check_tap},
        {"usb_hold", check_hold},
        {"dp_asleep", check_dp_asleep},
        {"dp_missed", check_dp_missed},
        {"dp_awake", check_dp_awake},
        {"dp_no_controller", check_dp_no_controller},
        {"disconnect", check_disconnect},
        {"gameplay", check_gameplay},
        {"deadline", check_deadline},
        {"pc_mode", check_pc_mode},
        {"pc_connected", check_pc_connected},
        {"bluetooth", check_bluetooth},
        {"select", check_select},
        {"saving", check_saving},
        {"held", check_held},
        {"already_light", check_already_light},
        {"press_during_stop", check_press_during_stop},
        {"pm_error", check_pm_error},
        {"usb_stop_fails", check_usb_stop_fails},
        {"detach_fails", check_detach_fails},
        {"missed_interrupt", check_missed_interrupt},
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
