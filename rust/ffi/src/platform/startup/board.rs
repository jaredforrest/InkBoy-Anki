use super::*;
#[repr(C)]
pub(super) struct Input {
    mask: u64,
    mode: u32,
    pull: u32,
    down: u32,
    interrupt: u32,
}
pub(super) fn prepare_board() -> i32 {
    let pin = WS154_BTN_BOOT as i32;
    let boot = Input {
        mask: 1 << pin,
        mode: GPIO_MODE_INPUT as u32,
        pull: GPIO_PULLUP_ENABLE as u32,
        down: 0,
        interrupt: 0,
    };
    unsafe {
        let error = power_enable_battery();
        gpio_deep_sleep_hold_dis();
        gpio_hold_dis(WS154_EPD_PWR as i32);
        rtc_gpio_deinit(pin);
        let error = if error == 0 {
            gpio_config(&boot)
        } else {
            error
        };
        if error != 0 {
            return error;
        }
        // Consume wake presses before enabling menu input. Never erase NVS on failure.
        while gpio_get_level(pin) == 0 {
            vTaskDelay((CONFIG_FREERTOS_HZ / 50) as u32);
        }
        0
    }
}
