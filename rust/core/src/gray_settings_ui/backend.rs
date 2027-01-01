#[cfg(target_arch = "xtensa")]
use super::esp_log_write;
#[cfg(not(target_arch = "xtensa"))]
use super::{c_char, host_log};
use super::{
    Adaptive, GrayConfig, PROFILE, Preset, Profile, active_preset, c_int,
    display_preset_set_active, error, fast_display_reserve_gray_adaptive,
    fast_display_set_gray_adaptive, fast_display_set_gray_config, fast_display_set_gray_holds,
    fast_display_set_gray_immediate, fast_display_set_gray_strength, gray_profile_current,
    profile_valid, retarget, voltage_locked,
};

use super::serialization::{from_bytes, to_bytes};
fn log_doses(config: GrayConfig) {
    for (from, values) in config.dose.into_iter().enumerate() {
        log!(
            c"PLAYER_GRAY_DOSES,from,%u,K,%u,D,%u,L,%u,W,%u",
            from as u32,
            u32::from(values[0]),
            u32::from(values[1]),
            u32::from(values[2]),
            u32::from(values[3])
        );
    }
}
fn apply(mut profile: Profile) -> bool {
    if cfg!(feature = "gdem") {
        profile.strength = 0;
        profile.adaptive.weak_wl = 0;
    }
    // SAFETY: The validated profile remains live through the adaptive settings copy.
    if unsafe { fast_display_set_gray_adaptive(&profile.adaptive) } != 0 {
        return false;
    }
    let holds = u16::from_le_bytes([profile.holds_lo, profile.holds_hi]);
    // SAFETY: The menu owns display updates. Tuning lives through the call and other fields pass by value.
    unsafe {
        fast_display_set_gray_config(&profile.tuning);
        fast_display_set_gray_strength(u32::from(profile.strength));
        fast_display_set_gray_immediate(u32::from(profile.immediate != 0));
        fast_display_set_gray_holds(u32::from(holds));
    }
    PROFILE.with(|current| *current = profile);
    let a = profile.adaptive;
    log!(c"PLAYER_GRAY_PROFILE,strength,%u,immediate,%u,holds,%u,retarget,%u,scans,%u,history,%u,weak_wl,%u,\
        return_lkl,%d,return_dkd,%d,return_dwd,%d,return_lwl,%d,reverse_lkl,%u,reverse_dkd,%u,reverse_dwd,%u,\
        reverse_lwl,%u,return_dld,%d,return_ldl,%d,reverse_dld,%u,reverse_ldl,%u",
        u32::from(profile.strength), u32::from(profile.immediate), u32::from(holds), retarget(profile.tuning),
        u32::from(profile.tuning.scan_policy), u32::from(a.history_mode), u32::from(a.weak_wl),
        i32::from(a.return_delta[0]), i32::from(a.return_delta[1]), i32::from(a.return_delta[2]),
        i32::from(a.return_delta[3]), u32::from(a.reverse_percent[0]), u32::from(a.reverse_percent[1]),
        u32::from(a.reverse_percent[2]), u32::from(a.reverse_percent[3]), i32::from(a.return_delta[4]),
        i32::from(a.return_delta[5]), u32::from(a.reverse_percent[4]), u32::from(a.reverse_percent[5]));
    log_doses(profile.tuning);
    true
}
/// # Safety
/// Preset must point to an initialized preset.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_settings_ui_activate(preset: *const Preset, modified: bool) -> c_int {
    // SAFETY: The ABI caller supplies null or a live initialized preset for synchronous activation.
    let Some(preset) = (unsafe { preset.as_ref() }) else {
        return 0x102;
    };
    if preset.mode != 1 || !profile_valid(&preset.gray) {
        return 0x102;
    }
    let profile = from_bytes(preset.gray);
    let previous = gray_profile_current();
    let changed = profile.adaptive != previous.adaptive;
    let status = if changed {
        // SAFETY: The validated adaptive fields are retained until reservation completes.
        unsafe { fast_display_reserve_gray_adaptive(&profile.adaptive) }
    } else {
        0
    };
    let status = if status == 0 {
        // SAFETY: The validated preset stays borrowed until the synchronous write finishes.
        unsafe { display_preset_set_active(preset, modified) }
    } else {
        status
    };
    if status != 0 {
        if changed {
            // SAFETY: The previous profile outlives rollback on either reservation or storage failure.
            unsafe { fast_display_set_gray_adaptive(&previous.adaptive) };
        }
        return status;
    }
    if apply(profile) { 0 } else { 0x101 }
}
fn commit(profile: Profile) -> bool {
    let Some(mut next) = active_preset(1) else {
        return false;
    };
    next.gray = to_bytes(profile);
    // SAFETY: The local preset contains the serialized profile and survives the entire write.
    (unsafe { display_preset_set_active(&next, true) }) == 0
}
pub(super) fn strength_save(value: u32) -> bool {
    if value > 3 || voltage_locked() {
        return false;
    }
    let mut profile = gray_profile_current();
    profile.strength = value as u8;
    if !commit(profile) {
        error(c"COULD NOT SAVE STRENGTH", c"CURRENT VALUE STILL ACTIVE");
        return false;
    }
    // SAFETY: Only a permitted strength reaches the setter after persistence and voltage checks.
    unsafe {
        PROFILE.with(|current| *current = profile);
        fast_display_set_gray_strength(value);
    }
    log!(c"PLAYER_GRAY_STRENGTH_SAVED,preset,%u", value);
    true
}
pub(super) fn immediate_save(enabled: bool) -> bool {
    let mut profile = gray_profile_current();
    profile.immediate = u8::from(enabled);
    if !commit(profile) {
        error(c"COULD NOT SAVE HOLD TIMING", c"CURRENT VALUE STILL ACTIVE");
        return false;
    }
    // SAFETY: The persisted timing flag is normalized to zero or one before the scalar setter.
    unsafe {
        PROFILE.with(|current| *current = profile);
        fast_display_set_gray_immediate(u32::from(enabled));
    }
    log!(c"PLAYER_GRAY_IMMEDIATE,enabled,%u", u32::from(enabled));
    true
}
pub(super) fn holds_save(value: u16) -> bool {
    if value & 0x8421 != 0x8421 {
        return false;
    }
    let mut profile = gray_profile_current();
    [profile.holds_lo, profile.holds_hi] = value.to_le_bytes();
    if !commit(profile) {
        error(c"COULD NOT SAVE PAIR HOLDS", c"CURRENT VALUES STILL ACTIVE");
        return false;
    }
    // SAFETY: The mask retains mandatory holds and is widened losslessly for the display.
    unsafe {
        PROFILE.with(|current| *current = profile);
        fast_display_set_gray_holds(u32::from(value));
    }
    log!(c"PLAYER_GRAY_PAIR_HOLDS,mask,%u", u32::from(value));
    true
}
pub(super) fn settings_save(next: GrayConfig) -> bool {
    let mut profile = gray_profile_current();
    profile.tuning = next;
    if !profile_valid(&to_bytes(profile)) {
        return false;
    }
    if !commit(profile) {
        error(c"COULD NOT SAVE SETTINGS", c"CURRENT SETTINGS KEPT");
        return false;
    }
    // SAFETY: The validated tuning copy lives until the driver finishes its synchronous update.
    unsafe {
        PROFILE.with(|current| *current = profile);
        fast_display_set_gray_config(&next);
    }
    log!(
        c"PLAYER_GRAY_SETTINGS,retarget_percent,%u,scan_policy,%u",
        retarget(next),
        u32::from(next.scan_policy)
    );
    log_doses(next);
    true
}
pub(super) fn adaptive_save(next: Adaptive) -> bool {
    let mut profile = gray_profile_current();
    profile.adaptive = next;
    if !profile_valid(&to_bytes(profile)) {
        return false;
    }
    let Some(mut preset) = active_preset(1) else {
        return false;
    };
    preset.gray = to_bytes(profile);
    // SAFETY: The caller retains the updated local preset until activation returns.
    let status = unsafe { gray_settings_ui_activate(&preset, true) };
    if status != 0 {
        error(c"COULD NOT APPLY HISTORY", c"CURRENT SETTINGS KEPT");
    }
    status == 0
}
#[unsafe(no_mangle)]
pub extern "C" fn gray_settings_ui_load() {
    if let Some(preset) = active_preset(1) {
        apply(from_bytes(preset.gray));
    }
}
