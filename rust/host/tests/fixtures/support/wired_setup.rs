use super::*;
pub(super) fn probe() {
    wired(1 << 3);
    assert!(wired_pad_active() && wired_pad_address() == 0x23);
    // SAFETY: The fixed C log key lives through inspection of the configured simulated pad.
    unsafe {
        assert_eq!(host_log_count(c"PLAYER_WIRED,address,0x23".as_ptr()), 1);
        assert!(fake_mcp_bus_port == 1 && fake_mcp_sda == 1 && fake_mcp_scl == 2);
        assert!(
            host_trace_has(c"gpio_sleep_sel_dis(1)".as_ptr())
                && host_trace_has(c"gpio_sleep_sel_dis(2)".as_ptr())
        );
        let regs = fake_mcp_regs;
        assert_eq!(
            &regs[..14],
            &[255, 255, 0, 0, 127, 1, 0, 0, 0, 0, 64, 64, 255, 255]
        );
    }
    assert!(controller_connected() && controller_raw() == 0 && controller_status() == 7);
    wired(1);
    assert!(wired_pad_address() == 0x20 && unsafe { fake_mcp_attempts == 2 });
}
pub(super) fn missing() {
    boot(Some(2), 0);
    assert_eq!(controller_start(), 0);
    // SAFETY: The transport state is sampled between synchronous BLE and wired callbacks.
    unsafe {
        assert!(controller_transport() == BLE && fake_ble_started && !wired_pad_active());
        assert_eq!(host_nvs_u8(SPACE, KEY), 2);
        assert_eq!(host_log_count(c"PLAYER_WIRED,start,ESP_ERR".as_ptr()), 1);
        assert_eq!(
            host_log_count(c"transport,wired,result,ESP_ERR".as_ptr()),
            1
        );
        assert!(fake_mcp_attempts == 8);
    }
}
pub(super) fn saved() {
    for value in [0, 1, 2, 3, 255] {
        boot(Some(value), 1);
        assert_eq!(
            controller_transport(),
            if value <= 2 { u32::from(value) } else { BLE }
        );
    }
}
pub(super) fn restart() {
    boot(None, 1);
    assert_eq!(controller_start(), 0);
    assert!(!controller_needs_restart(BLE) && !controller_needs_restart(USB));
    assert!(controller_needs_restart(WIRED) && controller_select(WIRED) == 0x103);
    assert!(controller_saved() == BLE && unsafe { fake_restarts == 0 });
    wired(1);
    assert!(controller_saved() == WIRED && !controller_needs_restart(WIRED));
    assert!(controller_needs_restart(USB) && controller_needs_restart(BLE));
    boot(Some(2), 0);
    assert!(controller_start() == 0 && controller_transport() == BLE);
    assert!(
        controller_saved() == WIRED
            && controller_needs_restart(WIRED)
            && controller_needs_restart(BLE)
    );
    assert!(controller_save(BLE) == 0 && unsafe { host_nvs_u8(SPACE, KEY) } == 0);
}
