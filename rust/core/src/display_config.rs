//! Global and per-game display settings.
use crate::exclusive::Critical;
use core::{ffi::c_char, ptr};
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Recovery {
    pub black_pulses: u8,
    pub light_halves: u8,
    pub dark_halves: u8,
    pub groups: u8,
    pub tile_edge: u8,
    pub keep_paths: bool,
}
crate::target_abi::layout!(Recovery, GRAY_RECOVERY_TUNING_T_SIZE, GRAY_RECOVERY_TUNING_T_ALIGN,
    black_pulses => GRAY_RECOVERY_TUNING_T_black_pulses,
    light_halves => GRAY_RECOVERY_TUNING_T_light_halves,
    dark_halves => GRAY_RECOVERY_TUNING_T_dark_halves,
    groups => GRAY_RECOVERY_TUNING_T_groups,
    tile_edge => GRAY_RECOVERY_TUNING_T_tile_edge,
    keep_paths => GRAY_RECOVERY_TUNING_T_keep_paths,
);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DisplayConfig {
    pub mode: u32,
    pub dither_black_pulses: u8,
    pub dither_white_pulses: u8,
    pub show_fps: bool,
    pub border: u32,
    pub graphics: u32,
    pub scene_refresh: bool,
    pub custom_saved: bool,
    pub custom_base: u32,
    pub custom: Recovery,
}
crate::target_abi::layout!(DisplayConfig, DISPLAY_CONFIG_T_SIZE, DISPLAY_CONFIG_T_ALIGN,
    mode => DISPLAY_CONFIG_T_mode,
    dither_black_pulses => DISPLAY_CONFIG_T_dither_black_pulses,
    dither_white_pulses => DISPLAY_CONFIG_T_dither_white_pulses,
    show_fps => DISPLAY_CONFIG_T_show_fps,
    border => DISPLAY_CONFIG_T_border,
    graphics => DISPLAY_CONFIG_T_graphics,
    scene_refresh => DISPLAY_CONFIG_T_scene_refresh,
    custom_saved => DISPLAY_CONFIG_T_custom_saved,
    custom_base => DISPLAY_CONFIG_T_custom_base,
    custom => DISPLAY_CONFIG_T_custom,
);
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GameVideo {
    pub overrides: u32,
    pub mode: u32,
    pub border: u32,
    pub graphics: u32,
    pub scene_refresh: bool,
}
crate::target_abi::layout!(GameVideo, GAME_VIDEO_T_SIZE, GAME_VIDEO_T_ALIGN,
    overrides => GAME_VIDEO_T_overrides,
    mode => GAME_VIDEO_T_mode,
    border => GAME_VIDEO_T_border,
    graphics => GAME_VIDEO_T_graphics,
    scene_refresh => GAME_VIDEO_T_scene_refresh,
);
const EMPTY_RECOVERY: Recovery = Recovery {
    black_pulses: 0,
    light_halves: 0,
    dark_halves: 0,
    groups: 0,
    tile_edge: 0,
    keep_paths: false,
};
const DEFAULT_CONFIG: DisplayConfig = DisplayConfig {
    mode: 1,
    dither_black_pulses: 8,
    dither_white_pulses: 8,
    show_fps: false,
    border: 0,
    graphics: 1,
    scene_refresh: false,
    custom_saved: false,
    custom_base: 1,
    custom: EMPTY_RECOVERY,
};
const DEFAULT_GAME: GameVideo = GameVideo {
    overrides: 0,
    mode: 0,
    border: 0,
    graphics: 0,
    scene_refresh: false,
};
struct Settings {
    current: DisplayConfig,
    game: GameVideo,
    playing: bool,
}

static SETTINGS: Critical<Settings> = Critical::new(Settings {
    current: DEFAULT_CONFIG,
    game: DEFAULT_GAME,
    playing: false,
});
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

fn fit_panel(mut config: DisplayConfig) -> DisplayConfig {
    if cfg!(feature = "gdem") {
        if config.border != 0 {
            config.border = 1;
        }
        config.show_fps = false;
    }
    config
}
#[unsafe(no_mangle)]
pub extern "C" fn display_config_get() -> DisplayConfig {
    SETTINGS.with(|s| {
        if s.playing {
            for_game(s.current, s.game)
        } else {
            fit_panel(s.current)
        }
    })
}
/// # Safety
/// Config points to an initialized value, called on the display settings owner task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn display_config_set(config: *const DisplayConfig) {
    if !config.is_null() {
        let config = unsafe { config.read() };
        SETTINGS.with(|s| s.current = config);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn display_config_game_video() -> GameVideo {
    SETTINGS.with(|s| s.game)
}
/// # Safety
/// Video points to an initialized value, called on the display settings owner task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn display_config_set_game_video(video: *const GameVideo) {
    if !video.is_null() {
        let video = unsafe { video.read() };
        SETTINGS.with(|s| s.game = video);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn display_config_set_playing(value: bool) {
    SETTINGS.with(|s| s.playing = value);
}
#[unsafe(no_mangle)]
pub extern "C" fn display_config_for_game() -> DisplayConfig {
    SETTINGS.with(|s| for_game(s.current, s.game))
}

fn for_game(mut config: DisplayConfig, game: GameVideo) -> DisplayConfig {
    if game.overrides & 1 != 0 {
        config.mode = game.mode;
    }
    if game.overrides & 2 != 0 {
        config.border = game.border;
    }
    if game.overrides & 4 != 0 {
        config.graphics = game.graphics;
    }
    if game.overrides & 8 != 0 {
        config.scene_refresh = game.scene_refresh;
    }
    fit_panel(config)
}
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
