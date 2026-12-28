#pragma once

static void verify_registers(void) {
    const uint8_t *r = fake_mcp_regs;
    assert(r[0] == 0xff && r[1] == 0xff && r[2] == 0 && r[3] == 0 && r[4] == 0x7f && r[5] == 0x01);
    assert(r[8] == 0 && r[9] == 0 && r[10] == 0x40 && r[11] == 0x40 && r[12] == 0xff &&
           r[13] == 0xff);
}

static void probe_and_setup(void) {
    wired(1u << 3);
    assert(wired_pad_active() && wired_pad_address() == 0x23 &&
           host_log_count("PLAYER_WIRED,address,0x23") == 1);
    assert(fake_mcp_bus_port == 1 && fake_mcp_sda == 1 && fake_mcp_scl == 2);
    assert(host_trace_has("gpio_sleep_sel_dis(1)") && host_trace_has("gpio_sleep_sel_dis(2)"));
    verify_registers();
    assert(controller_connected() && controller_raw() == 0 &&
           controller_status() == CONTROLLER_WIRED_CONNECTED);
    wired(1u << 0);
    assert(wired_pad_address() == 0x20 && fake_mcp_attempts == 2); /* Bank reset and setup. */
}

static void missing_chip_falls_back(void) {
    boot(CONTROLLER_WIRED, 0);
    assert(controller_start() == ESP_OK);
    assert(controller_transport() == CONTROLLER_BLUETOOTH && fake_ble_started &&
           !wired_pad_active());
    assert(host_nvs_u8("gamepad", "controller") == CONTROLLER_WIRED);
    assert(host_log_count("PLAYER_WIRED,start,ESP_ERR") == 1 &&
           host_log_count("transport,wired,result,ESP_ERR") == 1);
    assert(fake_mcp_attempts == 8);
}

static void saved_values(void) {
    for (unsigned value = 0; value < 3; ++value) {
        boot((int)value, 1);
        assert(controller_transport() == (controller_transport_t)value);
    }
    boot(3, 1);
    assert(controller_transport() == CONTROLLER_BLUETOOTH);
    boot(255, 1);
    assert(controller_transport() == CONTROLLER_BLUETOOTH);
}

static void restart_is_decided_by_the_saved_choice(void) {
    boot(-1, 1);
    assert(controller_start() == ESP_OK);
    assert(!controller_needs_restart(CONTROLLER_BLUETOOTH) &&
           !controller_needs_restart(CONTROLLER_USB));
    assert(controller_needs_restart(CONTROLLER_WIRED) &&
           controller_select(CONTROLLER_WIRED) == ESP_ERR_INVALID_STATE);
    assert(controller_saved() == CONTROLLER_BLUETOOTH && !fake_restarts);
    wired(1);
    assert(controller_saved() == CONTROLLER_WIRED && !controller_needs_restart(CONTROLLER_WIRED));
    assert(controller_needs_restart(CONTROLLER_USB) &&
           controller_needs_restart(CONTROLLER_BLUETOOTH));
    /* Fallback: saved Wired, running Bluetooth. Both choices restart. */
    boot(CONTROLLER_WIRED, 0);
    assert(controller_start() == ESP_OK && controller_transport() == CONTROLLER_BLUETOOTH);
    assert(controller_saved() == CONTROLLER_WIRED && controller_needs_restart(CONTROLLER_WIRED) &&
           controller_needs_restart(CONTROLLER_BLUETOOTH));
    assert(controller_save(CONTROLLER_BLUETOOTH) == ESP_OK &&
           host_nvs_u8("gamepad", "controller") == CONTROLLER_BLUETOOTH);
}
