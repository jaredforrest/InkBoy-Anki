use super::{DisplayConfig, Recovery, SETTINGS, c_char, ptr};

static QUALITY: Recovery = if cfg!(feature = "gdem") {
    Recovery {
        black_pulses: 6,
        light_halves: 6,
        dark_halves: 4,
        groups: 8,
        tile_edge: 8,
        keep_paths: false,
    }
} else {
    Recovery {
        black_pulses: 4,
        light_halves: 7,
        dark_halves: 3,
        groups: 8,
        tile_edge: 8,
        keep_paths: false,
    }
};
static BALANCED: Recovery = Recovery {
    black_pulses: 2,
    light_halves: 5,
    dark_halves: 2,
    groups: 8,
    tile_edge: 8,
    keep_paths: false,
};

#[unsafe(no_mangle)]
pub extern "C" fn display_config_profile(graphics: u32) -> *const Recovery {
    match graphics {
        0 => &QUALITY,
        1 => &BALANCED,
        _ => ptr::null(),
    }
}
/// # Safety
/// Config must point to an initialized value and remain valid while the result is used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn display_config_recovery(config: *const DisplayConfig) -> *const Recovery {
    // SAFETY: The input is null or a live display configuration borrowed during profile selection.
    let Some(config) = (unsafe { config.as_ref() }) else {
        return ptr::null();
    };
    if config.mode != 1 {
        return ptr::null();
    }
    if config.graphics != 3 {
        return display_config_profile(config.graphics);
    }
    if config.custom_saved {
        &config.custom
    } else {
        &BALANCED
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn display_config_mode_label(mode: u32) -> *const c_char {
    match mode {
        2 => c"STANDARD WAVESHARE",
        0 => c"FAST DITHERED",
        _ => c"FAST GRAYSCALE",
    }
    .as_ptr()
}
#[unsafe(no_mangle)]
pub extern "C" fn display_config_mode_name() -> *const c_char {
    display_config_mode_label(SETTINGS.with(|s| s.current.mode))
}
#[unsafe(no_mangle)]
pub extern "C" fn display_config_border_name(border: u32) -> *const c_char {
    match border {
        0 if cfg!(feature = "gdem") => c"BLACK",
        0 => c"BLACK LOGO",
        2 => c"WHITE LOGO",
        3 => c"FILL SCREEN",
        _ => c"WHITE",
    }
    .as_ptr()
}
#[unsafe(no_mangle)]
pub extern "C" fn display_config_graphics_name(graphics: u32) -> *const c_char {
    match graphics {
        0 => c"QUALITY",
        2 => c"PERFORMANCE",
        3 => c"CUSTOM",
        _ => c"BALANCED",
    }
    .as_ptr()
}
