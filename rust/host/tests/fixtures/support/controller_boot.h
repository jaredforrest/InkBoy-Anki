#pragma once

static nvs_handle_t handle;

static int sentinel_log(const char *format, va_list args) {
    (void)format;
    (void)args;
    return 42;
}

static int call_logger(vprintf_like_t logger, const char *format, ...) {
    va_list args;
    va_start(args, format);
    int written = logger(format, args);
    va_end(args);
    return written;
}

static void boot(int saved) {
    host_fakes_reset();
    fake_usb_reset();
    fake_ble_started = false;
    fake_ble_starts = fake_ble_stops = 0;
    fake_ble_start_error = fake_ble_stop_error = ESP_OK;
    if (saved >= 0)
        host_nvs_seed("gamepad", "controller", HOST_NVS_U8, &(uint8_t){(uint8_t)saved}, 1);
    assert(nvs_open("gamepad", NVS_READWRITE, &handle) == ESP_OK);
    controller_load(handle);
}

static void saved_ble(void) {
    boot(-1);
    assert(controller_transport() == CONTROLLER_BLUETOOTH && controller_start() == ESP_OK);
    assert(controller_running() && fake_ble_started && !fake_usb_starts);
    assert(host_log_count("PLAYER_CONTROLLER,transport,ble,result,ESP_OK") == 1);
}

static void saved_usb(void) {
    boot(CONTROLLER_USB);
    assert(controller_transport() == CONTROLLER_USB && controller_start() == ESP_OK);
    assert(controller_running() && usb_gamepad_running() && !fake_ble_starts);
    assert(host_log_count("PLAYER_CONTROLLER,transport,usb,result,ESP_OK") == 1);
}

static void saved_value_out_of_range(void) {
    boot(3);
    assert(controller_transport() == CONTROLLER_BLUETOOTH && controller_start() == ESP_OK &&
           fake_ble_started);
}

static void boot_falls_back_when_usb_fails(void) {
    boot(CONTROLLER_USB);
    fake_usb_start_error = ESP_FAIL;
    assert(controller_start() == ESP_OK);
    assert(controller_transport() == CONTROLLER_BLUETOOTH && fake_ble_started &&
           controller_running());
    assert(host_nvs_u8("gamepad", "controller") == CONTROLLER_USB);
    assert(host_log_count("PLAYER_CONTROLLER,transport,usb,result,ESP_ERR") == 1);
    assert(controller_select(CONTROLLER_BLUETOOTH) == ESP_OK &&
           host_nvs_u8("gamepad", "controller") == CONTROLLER_BLUETOOTH);
    assert(fake_ble_starts == 1 && !fake_ble_stops);
}
