use super::*;

pub fn dithered() {
    assert_eq!(pulses(), (8, 8));
    advanced(1, 1, "Default");
    plain(1, "ACTIVE: Default");
    plain(3, "SAVED AS User 1");
    advanced(3, -1, "User 1");
    advanced(1, 1, "User 1 *");
    for choice in [0, 1] {
        modified(2, "ACTIVE: User 1 *");
        push(
            "SAVE PRESET",
            choice,
            "CANCEL,OVERWRITE",
            Some("OVERWRITE User 1?"),
        );
    }
    plain(0, "SAVED User 1");
    push(
        "LOAD PRESET",
        0,
        "DEFAULT,User 1,BACK",
        Some("1 SAVED PRESETS ON CARD"),
    );
    plain(3, "LOADED Default");
    finish("Default");
    let file = read(D, "user-1.json");
    assert_eq!((file.black_pulses, file.white_pulses), (7, 8));
    assert_eq!(text(&file.name), "User 1");
    assert_eq!(read(D, "user-1.json.bak").black_pulses, 8);
    assert_eq!(pulses().0, 8);
    assert_eq!(text(&active(D).name), "Default");
    assert!(!display_preset_active_modified(D));
    assert_eq!(unsafe { fake_menu_notices }, 0);
    assert_eq!(
        unsafe { host_nvs_u8(c"inkboy".as_ptr(), c"d_modified".as_ptr()) },
        0
    );
    nvs_name(c"d_name", "Default");
    restore();
}
fn restore() {
    open();
    plain(0, "");
    push("LOAD PRESET", 1, "DEFAULT,User 1,BACK", None);
    plain(3, "LOADED User 1");
    advanced(4, 1, "User 1");
    advanced(1, 1, "User 1 *");
    modified(3, "ACTIVE: User 1 *");
    push(
        "RESTORE DEFAULT",
        1,
        "CANCEL,RESTORE DEFAULT",
        Some("REPLACE CURRENT SETTINGS?"),
    );
    plain(3, "RESTORED DEFAULT");
    finish("Default");
    assert_eq!(pulses(), (8, 8));
    let file = read(D, "user-1.json");
    assert_eq!((file.black_pulses, file.white_pulses), (7, 8));
    assert!(!display_preset_active_modified(D) && !display_preset_active_is_user(D));
    // SAFETY: The valid dithered index returns a permanent preset copied before comparison.
    let default = unsafe { *display_preset_default(D) };
    assert_eq!((default.black_pulses, default.white_pulses), (8, 8));
    advanced(3, -1, "");
    open();
    plain(2, "");
    push("RESTORE DEFAULT", 0, "CANCEL,RESTORE DEFAULT", None);
    plain(3, "ACTIVE: Default *");
    finish("");
    assert!(pulses().0 == 7 && display_preset_active_modified(D));
}

pub fn restart() {
    save_default();
    advanced(4, -1, "");
    finish("");
    assert_eq!(pulses().1, 7);
    reboot();
    assert_eq!(pulses(), (8, 7));
    assert_eq!(text(&active(D).name), "User 1");
    assert!(display_preset_active_modified(D));
    finish("User 1 *");
}
fn verify_gray(file: &Preset) {
    assert!(unsafe { display_preset_same_settings(file, &active(G)) });
    assert!(!display_preset_active_modified(G));
    assert_eq!(unsafe { fake_gray.config.retarget_gain }, 1);
}
pub fn gray() {
    // SAFETY: The valid gray index returns a permanent preset copied before comparison.
    let default = unsafe { *display_preset_default(G) };
    // SAFETY: Config is 19 contiguous bytes of integer fields and the fake backend is idle.
    let tuning = unsafe {
        std::mem::transmute::<inkboy_core::gray_plan::Config, [u8; 19]>(fake_gray.config)
    };
    assert_eq!(tuning, default.gray[1..20]);
    assert_eq!(unsafe { fake_gray.adaptive.history_mode }, 3);
    const LABEL: &str = "LIGHTEN DOSES,DARKEN DOSES,RETARGET DOSE: 75%";
    advanced(3, 1, "Default");
    tuning_step(-1, "", LABEL);
    advanced(1, 1, "Default *");
    plain(1, "ACTIVE: Default *");
    plain(3, "SAVED AS User 1");
    finish("User 1");
    let file = read(G, "user-1.json");
    assert_eq!(text(&file.name), "User 1");
    assert_eq!(file.gray[18], 1);
    verify_gray(&file);
    advanced(3, 1, "");
    tuning_step(1, LABEL, "");
    advanced(1, 1, "User 1 *");
    modified(0, "ACTIVE: User 1 *");
    push("LOAD PRESET", 1, "DEFAULT,User 1,BACK", None);
    plain(3, "LOADED User 1");
    finish("User 1");
    verify_gray(&file);
}
fn tuning_step(dir: i32, before: &'static str, after: &'static str) {
    tuning(2, dir, before);
    tuning(8, 1, after);
}
