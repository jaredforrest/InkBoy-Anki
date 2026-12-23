//! GPIO retention and automatic-light-sleep policy for ESP32-S3.
use core::ffi::c_void;
#[repr(C)]
struct GpioConfig {
    mask: u64,
    mode: i32,
    pullup: i32,
    pulldown: i32,
    interrupt: i32,
}
crate::target_abi::layout!(GpioConfig, GPIO_CONFIG_T_SIZE, GPIO_CONFIG_T_ALIGN,
    mask => GPIO_CONFIG_T_pin_bit_mask,
    mode => GPIO_CONFIG_T_mode,
    pullup => GPIO_CONFIG_T_pull_up_en,
    pulldown => GPIO_CONFIG_T_pull_down_en,
    interrupt => GPIO_CONFIG_T_intr_type,
);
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
    fn gpio_config(config: *const GpioConfig) -> i32;
    fn gpio_hold_dis(pin: i32) -> i32;
    fn gpio_hold_en(pin: i32) -> i32;
    fn gpio_deep_sleep_hold_en();
    fn gpio_get_level(pin: i32) -> i32;
    fn esp_sleep_enable_ext0_wakeup(pin: i32, level: i32) -> i32;
    fn rtc_gpio_pullup_en(pin: i32) -> i32;
    fn rtc_gpio_pulldown_dis(pin: i32) -> i32;
    fn esp_pm_get_configuration(config: *mut PmConfig) -> i32;
    fn esp_pm_configure(config: *const PmConfig) -> i32;
    fn esp_timer_get_time() -> i64;
    fn vTaskDelay(ticks: u32);
}
#[unsafe(no_mangle)]
pub extern "C" fn ws154_power_latch_on(latch: i32) -> i32 {
    let mut error = unsafe { gpio_set_level(latch, 1) };
    let config = GpioConfig {
        mask: 1u64 << latch,
        mode: 2,
        pullup: 1,
        pulldown: 0,
        interrupt: 0,
    };
    if error == 0 {
        error = unsafe { gpio_config(&config) };
    }
    if error == 0 {
        error = unsafe { gpio_hold_dis(latch) };
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn ws154_power_wake_on_low(pin: i32) -> i32 {
    let mut error = unsafe { esp_sleep_enable_ext0_wakeup(pin, 0) };
    if error == 0 {
        error = unsafe { rtc_gpio_pullup_en(pin) };
    }
    if error == 0 {
        error = unsafe { rtc_gpio_pulldown_dis(pin) };
    }
    error
}
/// # Safety
/// pins points to count initialized GPIO numbers, even when count is zero (a non-null aligned pointer is required).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ws154_power_hold_for_deep_sleep(pins: *const i32, count: usize) -> i32 {
    let pins = unsafe { core::slice::from_raw_parts(pins, count) };
    for &pin in pins {
        let error = unsafe { gpio_hold_en(pin) };
        if error != 0 {
            for &pin in pins {
                unsafe {
                    gpio_hold_dis(pin);
                }
            }
            return error;
        }
    }
    unsafe {
        gpio_deep_sleep_hold_en();
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn ws154_power_wait_released(pin: i32) {
    // The project pins FreeRTOS to 1000 Hz; 20 ticks is 20 ms.
    while unsafe { gpio_get_level(pin) } == 0 {
        unsafe {
            vTaskDelay(20);
        }
    }
}
fn release(c: &IdleConfig, count: usize) {
    for index in (0..count).rev() {
        let pin = unsafe { *c.held.add(index) };
        if pin == c.latch {
            unsafe {
                gpio_set_level(pin, 1);
            }
        }
        unsafe {
            gpio_hold_dis(pin);
        }
    }
}
fn woken(c: &IdleConfig, deadline: i64) -> bool {
    unsafe { esp_timer_get_time() >= deadline || (c.woken)(c.user) }
}
/// # Safety
/// c points to an initialized IdleConfig.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ws154_idle_next_check(c: *const IdleConfig, deadline: i64) -> i64 {
    deadline.min(unsafe { esp_timer_get_time() + (*c).backstop_us })
}
/// # Safety
/// c points to a live IdleConfig with a valid held-pin array and callable callbacks; this task owns the board sleep transition.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ws154_idle_wait(c: *const IdleConfig, deadline: i64) -> IdleResult {
    let c = unsafe { &*c };
    let mut result = IdleResult::default();
    let mut saved = PmConfig {
        max_freq_mhz: 0,
        min_freq_mhz: 0,
        light_sleep_enable: false,
    };
    if !unsafe { (c.can_sleep)(c.user) }
        || unsafe { esp_pm_get_configuration(&mut saved) } != 0
        || saved.light_sleep_enable
    {
        return result;
    }
    result.tried = true;
    let mut error = 0;
    let mut holds = 0;
    while error == 0 && holds < c.held_count {
        error = unsafe { gpio_hold_en(*c.held.add(holds)) };
        if error == 0 {
            holds += 1;
        }
    }
    if error == 0 {
        error = unsafe { (c.arm)(true, c.user) };
    }
    let idle = error == 0 && unsafe { (c.idle)(c.user) } && !woken(c, deadline);
    let light = PmConfig {
        light_sleep_enable: true,
        ..saved
    };
    if idle {
        error = unsafe { esp_pm_configure(&light) };
    }
    result.slept = idle && error == 0;
    result.began_us = unsafe { esp_timer_get_time() };
    if result.slept {
        if let Some(asleep) = c.asleep {
            unsafe {
                asleep(c.user);
            }
        }
        while unsafe { (c.idle)(c.user) } && !woken(c, deadline) {
            unsafe {
                (c.wait)(ws154_idle_next_check(c, deadline), c.user);
            }
            if unsafe { (c.idle)(c.user) && (c.poll)(c.user) } {
                result.polled = true;
                break;
            }
        }
    }
    if let Some(waking) = c.waking {
        unsafe {
            waking(c.user);
        }
    }
    result.restored = if result.slept {
        unsafe { esp_pm_configure(&saved) }
    } else {
        0
    };
    unsafe {
        (c.arm)(false, c.user);
    }
    release(c, holds);
    result.error = error;
    result
}
