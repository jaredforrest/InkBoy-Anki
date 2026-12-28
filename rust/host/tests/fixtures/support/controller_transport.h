#pragma once

static void bluetooth_stops_before_usb_starts(void) {
    boot(-1);
    assert(controller_start() == ESP_OK);
    host_trace_clear();
    assert(controller_select(CONTROLLER_USB) == ESP_OK);
    assert(host_trace_position("ble_stop") >= 0 &&
           host_trace_position("ble_stop") < host_trace_position("usb_start"));
    assert(!fake_ble_started && usb_gamepad_running() && controller_transport() == CONTROLLER_USB &&
           controller_running());
    assert(host_nvs_u8("gamepad", "controller") == CONTROLLER_USB);
    assert(host_log_count("PLAYER_CONTROLLER,transport,usb,result,ESP_OK") == 1);
    assert(controller_select(CONTROLLER_USB) == ESP_OK && fake_usb_starts == 1 &&
           fake_ble_stops == 1);
}

static void usb_stops_before_bluetooth_starts(void) {
    boot(CONTROLLER_USB);
    assert(controller_start() == ESP_OK);
    host_trace_clear();
    assert(controller_select(CONTROLLER_BLUETOOTH) == ESP_OK);
    assert(host_trace_position("usb_stop") >= 0 &&
           host_trace_position("usb_stop") < host_trace_position("ble_start"));
    assert(fake_ble_started && !usb_gamepad_running() &&
           controller_transport() == CONTROLLER_BLUETOOTH);
    assert(host_nvs_u8("gamepad", "controller") == CONTROLLER_BLUETOOTH);
    assert(host_log_count("PLAYER_CONTROLLER,transport,ble,result,ESP_OK") == 1);
}

static void usb_stop_retries_then_gives_up(void) {
    boot(CONTROLLER_USB);
    assert(controller_start() == ESP_OK);
    fake_usb_stop_timeouts = 2;
    assert(controller_select(CONTROLLER_BLUETOOTH) == ESP_OK && fake_usb_stops == 3 &&
           fake_ble_started);

    boot(CONTROLLER_USB);
    assert(controller_start() == ESP_OK);
    fake_usb_stop_timeouts = 5;
    assert(controller_select(CONTROLLER_BLUETOOTH) == ESP_ERR_TIMEOUT);
    assert(fake_usb_stops == 3 && !fake_ble_starts && controller_running() &&
           controller_transport() == CONTROLLER_USB);
    assert(host_nvs_u8("gamepad", "controller") == CONTROLLER_USB &&
           host_log_count("PLAYER_CONTROLLER,transport,ble,result,ESP_ERR") == 1);
    fake_usb_stop_timeouts = 0;
    assert(controller_select(CONTROLLER_BLUETOOTH) == ESP_OK && fake_ble_started);
}

static void failed_start_restores_the_previous_transport(void) {
    boot(-1);
    assert(controller_start() == ESP_OK);
    fake_usb_start_error = ESP_FAIL;
    assert(controller_select(CONTROLLER_USB) == ESP_FAIL);
    assert(controller_running() && fake_ble_started && fake_ble_starts == 2 &&
           controller_transport() == CONTROLLER_BLUETOOTH);
    assert(host_nvs_u8("gamepad", "controller") == CONTROLLER_BLUETOOTH);
    fake_ble_start_error = ESP_FAIL;
    assert(controller_select(CONTROLLER_USB) == ESP_FAIL && !controller_running() &&
           !controller_connected() && !controller_raw());
    assert(host_nvs_u8("gamepad", "controller") == CONTROLLER_BLUETOOTH);
    fake_ble_start_error = fake_usb_start_error = ESP_OK;
    assert(controller_select(CONTROLLER_BLUETOOTH) == ESP_OK && controller_running() &&
           fake_ble_started);
}

static void unsaved_choice_is_not_applied(void) {
    boot(-1);
    assert(controller_start() == ESP_OK);
    host_nvs_set_error = ESP_FAIL;
    assert(controller_select(CONTROLLER_USB) == ESP_FAIL);
    assert(!fake_usb_starts && controller_running() && fake_ble_started &&
           controller_transport() == CONTROLLER_BLUETOOTH);
}
