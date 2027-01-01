#[cfg(target_arch = "xtensa")]
use super::esp_log_write;
use super::{
    CStr, DisplayConfig, Recovery, Relaxed, SETTINGS, active_preset, c_int, display_config_get,
    display_config_set, nvs_commit, nvs_get_blob, nvs_get_u8, nvs_set_blob,
};
#[cfg(not(target_arch = "xtensa"))]
use super::{c_char, host_log};

pub(super) fn load(key: &CStr) -> Option<u8> {
    let mut value = 0;
    // SAFETY: the key is terminated and the SDK has one writable byte for the result.
    (unsafe { nvs_get_u8(SETTINGS.load(Relaxed), key.as_ptr(), &mut value) } == 0).then_some(value)
}
pub(super) fn log(key: &CStr, value: u32) {
    #[cfg(target_arch = "xtensa")]
    // SAFETY: the SDK format consumes a terminated key and one unsigned setting value.
    unsafe {
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"%s,%u\n".as_ptr(),
            key.as_ptr(),
            value,
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: the fixture format consumes a terminated key and one unsigned setting value.
    unsafe {
        host_log(
            b'I' as c_char,
            c"player".as_ptr(),
            c"%s,%u".as_ptr(),
            key.as_ptr(),
            value,
        );
    }
}
fn log_graphics(config: &DisplayConfig) {
    #[cfg(target_arch = "xtensa")]
    // SAFETY: the SDK format consumes the graphics index and a bool converted to unsigned int.
    unsafe {
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"PLAYER_GRAPHICS,profile,%u,scene_refresh,%u\n".as_ptr(),
            config.graphics,
            u32::from(config.scene_refresh),
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: the fixture format consumes the graphics index and a bool converted to unsigned int.
    unsafe {
        host_log(
            b'I' as c_char,
            c"player".as_ptr(),
            c"PLAYER_GRAPHICS,profile,%u,scene_refresh,%u".as_ptr(),
            config.graphics,
            u32::from(config.scene_refresh),
        );
    }
}
fn log_dither(config: &DisplayConfig) {
    #[cfg(target_arch = "xtensa")]
    // SAFETY: the SDK format consumes two pulse counts promoted from bytes to unsigned ints.
    unsafe {
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"PLAYER_DITHER_SETTINGS,black,%u,white,%u\n".as_ptr(),
            u32::from(config.dither_black_pulses),
            u32::from(config.dither_white_pulses),
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: the fixture format consumes two pulse counts promoted from bytes to unsigned ints.
    unsafe {
        host_log(
            b'I' as c_char,
            c"player".as_ptr(),
            c"PLAYER_DITHER_SETTINGS,black,%u,white,%u".as_ptr(),
            u32::from(config.dither_black_pulses),
            u32::from(config.dither_white_pulses),
        );
    }
}
fn recovery_valid(t: &Recovery) -> bool {
    matches!(t.black_pulses, 1 | 2 | 4 | 6)
        && (4..=8).contains(&t.light_halves)
        && (2..=4).contains(&t.dark_halves)
        && matches!(t.groups, 2 | 4 | 8 | 16)
        && matches!(t.tile_edge, 8 | 16)
}
fn load_recovery(config: &mut DisplayConfig) {
    let mut blob = [0u8; 8];
    let mut size = 8;
    // SAFETY: size advertises exactly the writable blob length and has separate size_t storage.
    if unsafe {
        nvs_get_blob(
            SETTINGS.load(Relaxed),
            c"recovery".as_ptr(),
            blob.as_mut_ptr().cast(),
            &mut size,
        )
    } != 0
        || size != 8
        || blob[0] != 1
        || blob[1] > 1
        || blob[7] > 1
    {
        return;
    }
    let tuning = Recovery {
        black_pulses: blob[2],
        light_halves: blob[3],
        dark_halves: blob[4],
        groups: blob[5],
        tile_edge: blob[6],
        keep_paths: blob[7] != 0,
    };
    if recovery_valid(&tuning) {
        config.custom = tuning;
        config.custom_base = blob[1] as u32;
        config.custom_saved = true;
    }
}
/// # Safety
/// Tuning points to an initialized object.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn settings_ui_save_recovery(t: *const Recovery, base: u32) -> c_int {
    // SAFETY: the caller lends initialized tuning. Null is handled before accessing any field.
    let Some(t) = (unsafe { t.as_ref() }) else {
        return 0x102;
    };
    let blob = [
        1,
        base as u8,
        t.black_pulses,
        t.light_halves,
        t.dark_halves,
        t.groups,
        t.tile_edge,
        u8::from(t.keep_paths),
    ];
    // SAFETY: the static recovery key and eight initialized bytes live through the synchronous write.
    let status = unsafe {
        nvs_set_blob(
            SETTINGS.load(Relaxed),
            c"recovery".as_ptr(),
            blob.as_ptr().cast(),
            blob.len(),
        )
    };
    if status != 0 {
        status
    } else {
        // SAFETY: the startup-owned namespace remains open after writing the recovery record.
        unsafe { nvs_commit(SETTINGS.load(Relaxed)) }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn settings_ui_load_display() {
    let mut config = display_config_get();
    if let Some(mode) = load(c"display_mode").filter(|&v| v < 3) {
        config.mode = mode as u32;
    }
    load_recovery(&mut config);
    if let Some(graphics) = load(c"graphics").filter(|&v| v < 4 && (v != 3 || config.custom_saved))
    {
        config.graphics = graphics as u32;
    }
    if let Some(refresh) = load(c"scene_refresh").filter(|&v| v <= 1) {
        config.scene_refresh = refresh != 0;
    }
    log_graphics(&config);
    if let Some(preset) = active_preset(0) {
        config.dither_black_pulses = preset.black_pulses;
        config.dither_white_pulses = preset.white_pulses;
    }
    // SAFETY: the startup task passes a complete local snapshot that the display setter copies.
    unsafe {
        display_config_set(&config);
    }
    log_dither(&config);
    log(c"PLAYER_SETTINGS,mode", config.mode);
}
