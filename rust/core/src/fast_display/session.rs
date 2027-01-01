use super::{
    FRAME, Handle, INVALID_ARG, INVALID_STATE, Mode, STATE, Timing, c_char, delay, drive_period,
    now, ptr, ssd1681_vendor_full,
};

#[unsafe(no_mangle)]
pub extern "C" fn fast_display_pending(d: Handle) -> u32 {
    STATE.try_lock().map_or(0, |s| s.pending(d))
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_wait_slot(d: Handle, deadline: i64) {
    let Some(s) = STATE.try_lock() else {
        return;
    };
    if d.is_null() || d != s.owner {
        return;
    }
    loop {
        let current = now();
        let ready = if s.last_start != 0 {
            s.last_start + drive_period(s.selected)
        } else {
            current
        };
        let wake = if s.selected == Mode::Gray && s.settings.scan_policy == 0 && !s.immediate {
            wake_time(current, ready, deadline, s.pending(d) != 0, s.scan_cost)
        } else {
            deadline.max(ready)
        };
        if current >= wake {
            return;
        }
        delay(wake - current);
    }
}
/// # Safety
/// d is a live display handle and frame is a readable 5000-byte image; caller owns the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_full(d: Handle, frame: *const u8, mode: u32) -> i32 {
    let Ok(mode) = Mode::try_from(mode) else {
        return INVALID_ARG;
    };
    STATE.try_lock().map_or(INVALID_STATE, |mut s| {
        s.start_reference(d, frame, mode, false)
    })
}
/// # Safety
/// d is a live display handle and frame is a readable 5000-byte image matching the panel; caller owns the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_adopt(d: Handle, frame: *const u8, mode: u32) -> i32 {
    let Ok(mode) = Mode::try_from(mode) else {
        return INVALID_ARG;
    };
    STATE.try_lock().map_or(INVALID_STATE, |mut s| {
        s.start_reference(d, frame, mode, true)
    })
}
/// # Safety
/// d is a live display handle and frame is readable for 5000 bytes; caller owns the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_finish(d: Handle, frame: *const u8) -> i32 {
    if d.is_null() || frame.is_null() {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.owner = ptr::null_mut();
    s.prepared = false;
    s.hold_pending = false;
    let mut timing = Timing::default();
    // SAFETY: The caller retains a full frame and live handle while this task owns the display guard.
    let error = unsafe { ssd1681_vendor_full(d, frame, FRAME, &mut timing) };
    log!(
        c"PLAYER_DISPLAY_FINISH,busy_us,%lld,error,%d",
        timing.busy,
        error
    );
    error
}
/// # Safety
/// d is a live display handle and frame is readable for 5000 bytes; previously supplied gray frame and
/// dose pointers remain valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_update(d: Handle, frame: *const u8) -> i32 {
    STATE
        .try_lock()
        .map_or(INVALID_STATE, |mut s| s.update(d, frame))
}

pub fn wake_time(now: i64, ready: i64, deadline: i64, pending: bool, cost: i64) -> i64 {
    let earliest = now.max(ready);
    if now >= deadline || (pending && earliest + cost <= deadline) {
        earliest
    } else {
        deadline.max(earliest)
    }
}

#[cfg(any(target_arch = "xtensa", feature = "game-session"))]
pub(crate) fn analog_off(display: Handle) -> i32 {
    // SAFETY: Gameplay retains its live controller through shutdown and lends a fresh timing output.
    unsafe { super::ssd1681_analog_power(display, false, &mut Timing::default()) }
}
