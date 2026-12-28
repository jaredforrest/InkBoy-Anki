#pragma once

void screen_draw_controller_status(uint8_t *p, controller_status_t s) {
    (void)p;
    (void)s;
}
static controller_status_t status_value = CONTROLLER_BLE_WAIT, flip_to;
controller_status_t controller_status(void) { return status_value; }
static bool parked_value;
static unsigned services, flip_at;
static int64_t probe_deadline = INT64_MAX;
/* Plug detection changes the status itself on the flip_at-th service call. */
bool controller_menu_service(void) {
    if (++services != flip_at)
        return false;
    status_value = flip_to;
    return true;
}
int64_t controller_menu_deadline(void) { return probe_deadline; }
bool controller_parked(void) { return parked_value; }
static bool wired_status(void) { return status_value == CONTROLLER_WIRED_CONNECTED; }
bool controller_remote_connected(void) {
    return !wired_status() && (fake_input_connected ? fake_input_connected() : true);
}

static unsigned input_step, scenario, creates, destroys, fulls, customs, primes, offs, pending,
    tail = 3;
static bool analog, content_new, display_error;
static char last_title[64];
static unsigned draw_count, value_draws, menu_draws;
static int64_t update_end, analog_off_at, draw_at[2];

static unsigned back_after_waits;
static bool idle_back;
static unsigned navigation_step(void) {
    if (scenario == 0)
        return input_step >= 2 && input_step <= 4 ? 1 : input_step == 5 ? 2 : 0;
    if (scenario == 2)
        return input_step == 3 ? 2 : 0;
    if (scenario == 4)
        return input_step == 200 ? 2 : 0;
    return 0;
}
static unsigned boot_event(void) {
    ++input_step;
    if (scenario == 10)
        return idle_back || fake_input_waits + fake_menu_idle_calls >= back_after_waits ? INPUT_BACK
                                                                                        : 0;
    assert(input_step < 1000);
    if (scenario == 7)
        return INPUT_BACK;
    if (scenario == 8)
        return INPUT_SELECT;
    if (scenario == 9)
        return input_step == 1 ? INPUT_NEXT : INPUT_SELECT;
    if (scenario == 5)
        return input_step == 1 ? INPUT_NEXT : INPUT_SELECT;
    if (scenario == 6)
        return input_step == 2 ? INPUT_PREVIOUS : INPUT_SELECT;
    return navigation_step();
}

static uint8_t buttons(void) {
    if (scenario == 1 && input_step)
        return GB_BTN_B;
    if (scenario == 4 && input_step >= 1 && input_step <= 100)
        return GB_BTN_UP;
    if (scenario == 2 && input_step == 2)
        return GB_BTN_UP;
    return 0;
}
