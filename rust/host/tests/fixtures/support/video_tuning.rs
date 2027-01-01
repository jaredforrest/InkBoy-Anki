use super::*;
fn valid(t: &Recovery) -> bool {
    matches!(t.black_pulses, 1 | 2 | 4 | 6)
        && (4..=8).contains(&t.light_halves)
        && (2..=4).contains(&t.dark_halves)
        && matches!(t.groups, 2 | 4 | 8 | 16)
        && matches!(t.tile_edge, 8 | 16)
}
pub fn profiles() {
    let balanced = display_config_profile(1);
    for (profile, black, light, dark) in [(display_config_profile(0), 4, 7, 3), (balanced, 2, 5, 2)]
    {
        // SAFETY: The selected profile is static and as_ref checks for a missing index.
        let t = unsafe { profile.as_ref().unwrap() };
        assert_eq!(
            (t.black_pulses, t.light_halves, t.dark_halves),
            (black, light, dark)
        );
        assert_eq!((t.groups, t.tile_edge, t.keep_paths), (8, 8, false));
        assert!(valid(t));
    }
    assert!(display_config_profile(2).is_null());
    let mut c = display_config_get();
    c.graphics = 3;
    assert_eq!(unsafe { display_config_recovery(&c) }, balanced);
    c.mode = 0;
    assert!(unsafe { display_config_recovery(&c) }.is_null());
}
pub fn global() {
    play(include_str!("video/global.tsv"), video_ui_open);
    restart();
    let c = display_config_get();
    assert!(c.graphics == 0 && c.scene_refresh);
}
pub fn custom() {
    play(include_str!("video/customize.tsv"), video_ui_open);
    restart();
    let c = display_config_get();
    let saved = Recovery {
        black_pulses: 2,
        light_halves: 6,
        dark_halves: 2,
        groups: 16,
        tile_edge: 8,
        keep_paths: true,
    };
    assert_eq!((c.graphics, c.custom_base), (3, 1));
    assert!(unsafe { display_config_recovery(&c).as_ref() } == Some(&saved));
    play(include_str!("video/replace.tsv"), video_ui_open);
    restart();
    let c = display_config_get();
    assert_eq!(
        (
            c.graphics,
            c.custom_base,
            c.custom.dark_halves,
            c.custom.black_pulses
        ),
        (3, 0, 4, 4)
    );
    // Three black pulses are unsupported. Restoring a bad profile falls back to balanced.
    let broken = [1, 1, 3, 5, 2, 8, 8, 0];
    // SAFETY: The fixed C keys and borrowed value bytes outlive synchronous storage seeding.
    unsafe {
        host_nvs_seed(
            c"gamepad".as_ptr(),
            c"recovery".as_ptr(),
            3,
            broken.as_ptr(),
            broken.len(),
        );
    }
    restart();
    assert!(!display_config_get().custom_saved && display_config_get().graphics == 1);
}
