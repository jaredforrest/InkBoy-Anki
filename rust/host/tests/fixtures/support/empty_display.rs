use inkboy_core::display_config::DisplayConfig;

pub(super) fn config() -> DisplayConfig {
    DisplayConfig {
        mode: 0,
        dither_black_pulses: 0,
        dither_white_pulses: 0,
        show_fps: false,
        border: 0,
        graphics: 0,
        scene_refresh: false,
        custom_saved: false,
        custom_base: 0,
        custom: Default::default(),
    }
}
