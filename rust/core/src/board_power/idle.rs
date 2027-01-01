use super::{
    IdleConfig, IdleResult, PmConfig, esp_pm_configure, esp_pm_get_configuration,
    esp_timer_get_time, gpio_hold_dis, gpio_hold_en, gpio_set_level,
};

fn release(c: &IdleConfig, count: usize) {
    for index in (0..count).rev() {
        // SAFETY: count is the successfully held prefix of the live pin array.
        let pin = unsafe { *c.held.add(index) };
        if pin == c.latch {
            // SAFETY: The sleep owner restores the latch high before removing its hold.
            unsafe {
                gpio_set_level(pin, 1);
            }
        }
        // SAFETY: The held prefix contains only GPIOs retained by this transition.
        unsafe {
            gpio_hold_dis(pin);
        }
    }
}
fn woken(c: &IdleConfig, deadline: i64) -> bool {
    // SAFETY: The owner retains the callback context until the synchronous wait returns.
    unsafe { esp_timer_get_time() >= deadline || (c.woken)(c.user) }
}
/// # Safety
/// c points to an initialized IdleConfig.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ws154_idle_next_check(c: *const IdleConfig, deadline: i64) -> i64 {
    // SAFETY: The caller keeps the initialized config live through this scalar field read.
    deadline.min(unsafe { esp_timer_get_time() + (*c).backstop_us })
}
fn wait_for_wake(c: &IdleConfig, deadline: i64) -> bool {
    if let Some(asleep) = c.asleep {
        // SAFETY: The optional callback receives the same live user context supplied for idle entry.
        unsafe {
            asleep(c.user);
        }
    }
    // SAFETY: The wait loop runs callbacks serially on the task owning the context.
    while unsafe { (c.idle)(c.user) } && !woken(c, deadline) {
        // SAFETY: The config remains live through the deadline calculation and blocking callback.
        unsafe {
            (c.wait)(ws154_idle_next_check(c, deadline), c.user);
        }
        // SAFETY: Both callbacks borrow the same live context sequentially after wait returns.
        if unsafe { (c.idle)(c.user) && (c.poll)(c.user) } {
            return true;
        }
    }
    false
}

/// # Safety
/// c points to a live IdleConfig with a valid held-pin array and callable callbacks; this task owns the
/// board sleep transition.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ws154_idle_wait(c: *const IdleConfig, deadline: i64) -> IdleResult {
    // SAFETY: The sleep owner retains the config and its callback storage throughout this transition.
    let c = unsafe { &*c };
    let mut result = IdleResult::default();
    let mut saved = PmConfig {
        max_freq_mhz: 0,
        min_freq_mhz: 0,
        light_sleep_enable: false,
    };
    // SAFETY: The owner supplies a sleep predicate and a live user context.
    if !unsafe { (c.can_sleep)(c.user) }
        // SAFETY: The SDK writes to a complete aligned PmConfig retained for restoration.
        || unsafe { esp_pm_get_configuration(&mut saved) } != 0
        || saved.light_sleep_enable
    {
        return result;
    }
    result.tried = true;
    let (holds, mut error) = retain_pins(c);
    if error == 0 {
        // SAFETY: The owner arms its live context only after all requested holds succeed.
        error = unsafe { (c.arm)(true, c.user) };
    }
    // SAFETY: The idle callback runs on the owning task with wake sources armed.
    let idle = error == 0 && unsafe { (c.idle)(c.user) } && !woken(c, deadline);
    let light = PmConfig {
        light_sleep_enable: true,
        ..saved
    };
    if idle {
        // SAFETY: The SDK reads the local copy of the saved power configuration synchronously.
        error = unsafe { esp_pm_configure(&light) };
    }
    result.slept = idle && error == 0;
    result.began_us = esp_timer_get_time();
    if result.slept {
        result.polled = wait_for_wake(c, deadline);
    }
    if let Some(waking) = c.waking {
        // SAFETY: Wake notification is synchronous and the original context is still retained.
        unsafe {
            waking(c.user);
        }
    }
    result.restored = if result.slept {
        // SAFETY: The same task restores the saved SDK configuration before dropping the local copy.
        unsafe { esp_pm_configure(&saved) }
    } else {
        0
    };
    // SAFETY: The user context remains live through disarming on both success and rollback.
    unsafe {
        (c.arm)(false, c.user);
    }
    release(c, holds);
    result.error = error;
    result
}

fn retain_pins(c: &IdleConfig) -> (usize, i32) {
    let mut error = 0;
    let mut holds = 0;
    while error == 0 && holds < c.held_count {
        // SAFETY: holds is below the caller-provided number of readable GPIOs.
        error = unsafe { gpio_hold_en(*c.held.add(holds)) };
        if error == 0 {
            holds += 1;
        }
    }
    (holds, error)
}
