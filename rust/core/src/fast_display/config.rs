use super::{
    Adaptive, CLASSIC, Config, Doses, INVALID_ARG, INVALID_STATE, STATE, View, ptr, valid,
};

unsafe fn adaptive_policy(config: *const Adaptive) -> Option<Adaptive> {
    // SAFETY: The caller supplies a readable policy or null. No pointer escapes the copy.
    let policy = unsafe { config.as_ref() }?;
    adaptive_valid(policy).then_some(*policy)
}

fn adaptive_valid(c: &Adaptive) -> bool {
    c.history_mode <= 3
        && c.weak_wl <= 2
        && c.return_delta.iter().all(|&d| (-3..=3).contains(&d))
        && c.reverse_percent
            .iter()
            .all(|&g| g == 0 || ((50..=200).contains(&g) && g % 25 == 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_dither_pulses(black: u32, white: u32) -> i32 {
    if !(1..=8).contains(&black) || !(1..=8).contains(&white) {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.dither_black = black;
    s.dither_white = white;
    0
}
/// # Safety
/// config is null or points to an initialized Adaptive value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_reserve_gray_adaptive(config: *const Adaptive) -> i32 {
    // SAFETY: The caller lends a complete policy if non-null and the helper copies it.
    let Some(c) = (unsafe { adaptive_policy(config) }) else {
        return INVALID_ARG;
    };
    STATE
        .try_lock()
        .map_or(INVALID_STATE, |mut s| s.resources(c))
}
/// # Safety
/// config is null or points to an initialized Adaptive value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_adaptive(config: *const Adaptive) -> i32 {
    // SAFETY: The caller retains the initialized policy until it has been copied.
    let Some(c) = (unsafe { adaptive_policy(config) }) else {
        return INVALID_ARG;
    };
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    let error = s.resources(c);
    if error != 0 {
        return error;
    }
    s.adaptive = c;
    s.attach_policy();
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_holds(mask: u32) -> i32 {
    if mask > 0xffff || mask & 0x8421 != 0x8421 {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.holds = mask;
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_gray_last_scans() -> u32 {
    STATE.try_lock().map_or(0, |s| s.last_scans)
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_standard_last_scans() -> u32 {
    STATE.try_lock().map_or(0, |s| s.standard_scans)
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_immediate(enabled: u32) -> i32 {
    if enabled > 1 {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.immediate = enabled != 0;
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_strength(preset: u32) -> i32 {
    if preset > 3 {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.strength = preset;
    0
}
/// # Safety
/// packed is null or points to a complete packed classic frame, which must live until replaced.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_game(packed: *const u8) {
    // SAFETY: The retained source covers the classic viewport or clears the current source.
    unsafe {
        fast_display_set_gray_game_view(packed, CLASSIC);
    }
}
/// # Safety
/// packed is null or a readable packed frame for view, and remains valid until replaced.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_game_view(packed: *const u8, view: View) {
    let view = if view.width == 0 { CLASSIC } else { view };
    let fits = view.width != 0
        && view.height != 0
        && view.x % 4 == 0
        && view.width % 4 == 0
        && u16::from(view.x) + u16::from(view.width) <= 200
        && u16::from(view.y) + u16::from(view.height) <= 200;
    let Some(mut s) = STATE.try_lock() else {
        return;
    };
    s.game = if fits { packed } else { ptr::null() };
    let view = if fits { view } else { CLASSIC };
    s.view = view;
    // SAFETY: The state guard excludes scan preparation while updating its allocated gray plan.
    if let Some(p) = unsafe { s.gray.as_mut() } {
        p.view = view;
    }
}
/// # Safety
/// All non-null mask pointers in doses must remain readable until doses is replaced.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_doses(doses: Doses) {
    if let Some(mut s) = STATE.try_lock() {
        s.doses = doses;
    }
}
/// # Safety
/// config is null or points to an initialized Config value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_config(config: *const Config) -> i32 {
    // SAFETY: A non-null input is an initialized configuration for this synchronous setter.
    let Some(c) = (unsafe { config.as_ref() }) else {
        return INVALID_ARG;
    };
    if !valid(c) {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.settings = *c;
    // SAFETY: The state guard owns this optional plan and the preceding update validated the settings.
    if let Some(p) = unsafe { s.gray.as_mut() } {
        p.config = *c;
    }
    0
}
