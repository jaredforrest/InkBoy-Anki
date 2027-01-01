#[path = "empty_preset.rs"]
mod empty_preset;
#[path = "empty_display.rs"]
mod empty_display;
use super::*;
pub fn reset(mode: u32, pulses: u8) {
    let mut config: DisplayConfig = empty_display::config();
    config.mode = mode;
    config.dither_black_pulses = pulses;
    config.dither_white_pulses = pulses;
    config.graphics = 2;
    // SAFETY: The initialized configuration remains live through the synchronous setter.
    unsafe {
        display_config_set(&config);
    }
}
pub fn check(title: &str, items: &[&str]) {
    let mode = display_config_get().mode;
    match title {
        "DISPLAY MODE" => {
            assert_eq!(items.len(), 3);
            assert_eq!(items[2], "STANDARD WAVESHARE");
        }
        "DISPLAY" => {
            assert_eq!(items.len(), [3, 4, 2][mode as usize]);
            if mode == 1 {
                assert_eq!(items[2], "GRAPHICS: PERFORMANCE");
            }
        }
        "ADVANCED DISPLAY" => assert_eq!(items.len(), if mode == 0 { 2 } else { 3 }),
        _ => {}
    }
}
fn check_groups() {
    let c = display_config_get();
    assert_eq!(
        (c.mode, c.dither_black_pulses, c.show_fps, c.border),
        (1, 7, true, 3)
    );
    assert_eq!(unsafe { fake_audio_volume_db }, -15.0);
}
pub fn groups() {
    start();
    push("SETTINGS", 0);
    push("DISPLAY", 2);
    push("ADVANCED DISPLAY", 1);
    step("DITHERED TUNING", 0, -1);
    push("DITHERED TUNING", -1);
    push("ADVANCED DISPLAY", -1);
    push("DISPLAY", 0);
    push("DISPLAY MODE", 1);
    push("DISPLAY", 3);
    for i in [1, 2, -1] {
        push("ADVANCED DISPLAY", i);
    }
    push("DISPLAY", 1);
    push("GAME BORDER", 3);
    push("DISPLAY", -1);
    push("SETTINGS", 2);
    push("SOUND", 0);
    for dir in [1, -1, -1] {
        step("SOUND", 1, dir);
    }
    push("SOUND", -1);
    push("SETTINGS", 3);
    push("FPS", 0);
    push("FPS", -1);
    finish();
    assert_eq!((TUNING.load(Relaxed), TRANSITIONS.load(Relaxed)), (1, 1));
    assert!(!settings_ui_sound_enabled());
    assert_eq!(
        (
            saved(c"sound"),
            saved(c"show_fps"),
            saved(c"volume"),
            saved(c"border")
        ),
        (0, 1, 5, 3)
    );
    check_groups();
    reset(0, 2);
    assert_eq!(display_preset_load_active(), 0);
    settings_ui_load_display();
    settings_ui_load_toggles();
    check_groups();
}
pub fn startup() {
    start();
    reset(1, 2);
    settings_ui_load_display();
    settings_ui_load_toggles();
    assert!(
        display_config_get().mode == 1
            && display_config_get().dither_black_pulses == 8
            && settings_ui_sound_enabled()
    );
    for key in [c"display_mode", c"show_fps", c"sound", c"border", c"volume"] {
        seed(key, 255);
    }
    settings_ui_load_display();
    settings_ui_load_toggles();
    let c = display_config_get();
    assert_eq!((c.mode, c.show_fps, c.border), (1, false, 0));
    assert!(settings_ui_sound_enabled());
    assert_eq!(unsafe { fake_audio_volume_db }, -12.);
    seed(c"sound", 0);
    seed(c"show_fps", 1);
    settings_ui_load_toggles();
    assert!(!settings_ui_sound_enabled() && display_config_get().show_fps);
}
pub fn standard() {
    start();
    push("SETTINGS", 0);
    push("DISPLAY", 0);
    push("DISPLAY MODE", 2);
    push("DISPLAY", -1);
    finish();
    assert_eq!(display_config_get().mode, 2);
    assert_eq!(
        unsafe { CStr::from_ptr(display_config_mode_name()) },
        c"STANDARD WAVESHARE"
    );
    assert_eq!(saved(c"display_mode"), 2);
    let mut p = empty_preset::EMPTY;
    assert!(!unsafe { display_preset_copy_active(2, &mut p) });
    assert!(display_preset_default(2).is_null());
    let mut cfg: DisplayConfig = empty_display::config();
    cfg.mode = 1;
    // SAFETY: The grayscale configuration is copied from this live local.
    unsafe {
        display_config_set(&cfg);
    }
    assert_eq!(display_preset_load_active(), 0);
    settings_ui_load_display();
    assert_eq!(display_config_get().mode, 2);
    assert_eq!((TUNING.load(Relaxed), TRANSITIONS.load(Relaxed)), (0, 0));
}
fn sound() {
    push("SETTINGS", 2);
    push("SOUND", 0);
    push("SOUND", -1);
}
pub fn commit() {
    let h = start();
    seed(c"sound", 1);
    // SAFETY: Set the host commit failure between menu operations on the only fixture thread.
    unsafe {
        host_nvs_commit_error = -1;
    }
    sound();
    finish();
    assert!(settings_ui_sound_enabled() && notices() == 1);
    // SAFETY: The failed operation has returned before the test restores normal commits.
    unsafe {
        host_nvs_commit_error = 0;
        assert_eq!(nvs_commit(h), 0);
    }
    assert_eq!(saved(c"sound"), 1);
    settings_ui_load_toggles();
    assert!(settings_ui_sound_enabled());
}
pub fn failures() {
    start();
    // SAFETY: The settings fixture owns this simulated write failure until the next scripted edit.
    unsafe {
        host_nvs_set_error = -1;
    }
    push("SETTINGS", 0);
    push("DISPLAY", 0);
    push("DISPLAY MODE", 1);
    push("DISPLAY", -1);
    sound();
    push("SETTINGS", 3);
    push("FPS", 0);
    push("FPS", -1);
    finish();
    assert_eq!(notices(), 3);
    assert_eq!(display_config_get().mode, 0);
    assert!(settings_ui_sound_enabled() && !display_config_get().show_fps);
}
