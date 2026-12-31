use super::{
    IdleConfig, IdleResult, PmConfig, esp_pm_configure, esp_pm_get_configuration,
    esp_timer_get_time, gpio_hold_dis, gpio_hold_en, gpio_set_level,
};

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
fn wait_for_wake(c: &IdleConfig, deadline: i64) -> bool {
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
            return true;
        }
    }
    false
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
        result.polled = wait_for_wake(c, deadline);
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
