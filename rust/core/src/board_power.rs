//! GPIO retention and automatic-light-sleep policy for ESP32-S3.
use crate::device_status::esp_timer_get_time;
use crate::gpio::{GpioConfig, gpio_config};
use core::ffi::c_void;
#[repr(C)]
#[derive(Clone, Copy)]
struct PmConfig {
    max_freq_mhz: i32,
    min_freq_mhz: i32,
    light_sleep_enable: bool,
}
crate::target_abi::layout!(PmConfig, ESP_PM_CONFIG_T_SIZE, ESP_PM_CONFIG_T_ALIGN,
    max_freq_mhz => ESP_PM_CONFIG_T_max_freq_mhz,
    min_freq_mhz => ESP_PM_CONFIG_T_min_freq_mhz,
    light_sleep_enable => ESP_PM_CONFIG_T_light_sleep_enable,
);
type Test = unsafe extern "C" fn(*mut c_void) -> bool;
#[repr(C)]
pub struct IdleConfig {
    held: *const i32,
    held_count: usize,
    latch: i32,
    backstop_us: i64,
    user: *mut c_void,
    can_sleep: Test,
    arm: unsafe extern "C" fn(bool, *mut c_void) -> i32,
    idle: Test,
    woken: Test,
    wait: unsafe extern "C" fn(i64, *mut c_void),
    poll: Test,
    asleep: Option<unsafe extern "C" fn(*mut c_void)>,
    waking: Option<unsafe extern "C" fn(*mut c_void)>,
}
crate::target_abi::layout!(IdleConfig, WS154_IDLE_CONFIG_T_SIZE, WS154_IDLE_CONFIG_T_ALIGN,
    held => WS154_IDLE_CONFIG_T_held,
    held_count => WS154_IDLE_CONFIG_T_held_count,
    latch => WS154_IDLE_CONFIG_T_latch,
    backstop_us => WS154_IDLE_CONFIG_T_backstop_us,
    user => WS154_IDLE_CONFIG_T_user,
    can_sleep => WS154_IDLE_CONFIG_T_can_sleep,
    arm => WS154_IDLE_CONFIG_T_arm,
    idle => WS154_IDLE_CONFIG_T_idle,
    woken => WS154_IDLE_CONFIG_T_woken,
    wait => WS154_IDLE_CONFIG_T_wait,
    poll => WS154_IDLE_CONFIG_T_poll,
    asleep => WS154_IDLE_CONFIG_T_asleep,
    waking => WS154_IDLE_CONFIG_T_waking,
);
#[repr(C)]
#[derive(Default)]
pub struct IdleResult {
    tried: bool,
    slept: bool,
    polled: bool,
    error: i32,
    restored: i32,
    began_us: i64,
}
crate::target_abi::layout!(IdleResult, WS154_IDLE_RESULT_T_SIZE, WS154_IDLE_RESULT_T_ALIGN,
    tried => WS154_IDLE_RESULT_T_tried,
    slept => WS154_IDLE_RESULT_T_slept,
    polled => WS154_IDLE_RESULT_T_polled,
    error => WS154_IDLE_RESULT_T_error,
    restored => WS154_IDLE_RESULT_T_restored,
    began_us => WS154_IDLE_RESULT_T_began_us,
);
unsafe extern "C" {
    fn gpio_set_level(pin: i32, level: u32) -> i32;
    fn gpio_hold_dis(pin: i32) -> i32;
    fn gpio_hold_en(pin: i32) -> i32;
    fn gpio_deep_sleep_hold_en();
    fn gpio_get_level(pin: i32) -> i32;
    fn esp_sleep_enable_ext0_wakeup(pin: i32, level: i32) -> i32;
    fn rtc_gpio_pullup_en(pin: i32) -> i32;
    fn rtc_gpio_pulldown_dis(pin: i32) -> i32;
    fn esp_pm_get_configuration(config: *mut PmConfig) -> i32;
    fn esp_pm_configure(config: *const PmConfig) -> i32;
    fn vTaskDelay(ticks: u32);
}
#[unsafe(no_mangle)]
pub extern "C" fn ws154_power_latch_on(latch: i32) -> i32 {
    // SAFETY: Board startup supplies a scalar latch pin and drives it high before releasing retention.
    let Some(mask) = 1u64.checked_shl(latch as u32) else { return 0x102 };
    let mut error = unsafe { gpio_set_level(latch, 1) };
    let config = GpioConfig {
        mask,
        mode: 2,
        pullup: 1,
        pulldown: 0,
        interrupt: 0,
    };
    if error == 0 {
        // SAFETY: The initialized output descriptor lives through the synchronous SDK configuration call.
        error = unsafe { gpio_config(&config) };
    }
    if error == 0 {
        // SAFETY: The configured latch has already been driven high before disabling the hold.
        error = unsafe { gpio_hold_dis(latch) };
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn ws154_power_wake_on_low(pin: i32) -> i32 {
    // SAFETY: The wake controller accepts a scalar RTC pin and low trigger level.
    let mut error = unsafe { esp_sleep_enable_ext0_wakeup(pin, 0) };
    if error == 0 {
        // SAFETY: The SDK accepted this wake pin before enabling its pull-up.
        error = unsafe { rtc_gpio_pullup_en(pin) };
    }
    if error == 0 {
        // SAFETY: The selected pin has a pull-up before the opposing pull-down is disabled.
        error = unsafe { rtc_gpio_pulldown_dis(pin) };
    }
    error
}
/// # Safety
/// pins points to count initialized GPIO numbers, even when count is zero (a non-null aligned pointer is required).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ws154_power_hold_for_deep_sleep(pins: *const i32, count: usize) -> i32 {
    // SAFETY: The caller retains an aligned array of count readable pins for this operation.
    let pins = unsafe { core::slice::from_raw_parts(pins, count) };
    for &pin in pins {
        // SAFETY: The board task owns sleep preparation and passes each GPIO by value.
        let error = unsafe { gpio_hold_en(pin) };
        if error != 0 {
            for &pin in pins {
                // SAFETY: The retained list stays readable during rollback of the hold configuration.
                unsafe {
                    gpio_hold_dis(pin);
                }
            }
            return error;
        }
    }
    // SAFETY: Only the sleep owner enables global retention after every individual hold succeeded.
    unsafe {
        gpio_deep_sleep_hold_en();
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn ws154_power_wait_released(pin: i32) {
    // The project pins FreeRTOS to 1000 Hz; 20 ticks is 20 ms.
    // SAFETY: The task polls its configured button pin by value.
    while unsafe { gpio_get_level(pin) } == 0 {
        // SAFETY: The release loop runs in task context and may delay between polls.
        unsafe {
            vTaskDelay(20);
        }
    }
}

mod idle;
pub use idle::{ws154_idle_next_check, ws154_idle_wait};
#[cfg(any(target_arch = "xtensa", feature = "menu-idle"))]
pub mod menu_idle;
