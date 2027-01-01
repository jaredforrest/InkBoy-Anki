use super::*;
use std::os::unix::fs::PermissionsExt;

pub fn missing() {
    remove_card();
    open();
    plain(1, "ACTIVE: Default");
    plain(0, "ACTIVE: Default");
    push(
        "LOAD PRESET",
        0,
        "DEFAULT,BACK",
        Some("0 SAVED PRESETS ON CARD"),
    );
    plain(2, "LOADED Default");
    push("RESTORE DEFAULT", 1, "CANCEL,RESTORE DEFAULT", None);
    plain(3, "RESTORED DEFAULT");
    finish("");
    notice(2, "NO SD CARD");
    assert!(!std::path::Path::new("inkboy").exists());
    assert!(!display_preset_active_modified(D));
    advanced(3, -1, "");
    finish("");
    reboot();
    assert!(pulses().0 == 7 && display_preset_active_modified(D));
}
pub fn invalid() {
    save_default();
    open();
    plain(0, "ACTIVE: User 1");
    menu::expect("LOAD PRESET", 1, 1, |_, labels, _| {
        assert!(labels.join(",").starts_with("DEFAULT,User 1,BACK"));
        fs::write(path(D, "user-1.json"), b"{ not json").unwrap();
    });
    plain(3, "ACTIVE: User 1");
    finish("");
    notice(1, "INVALID PRESET");
    assert_eq!(text(&active(D).name), "User 1");
    open();
    plain(0, "");
    push(
        "LOAD PRESET",
        1,
        "DEFAULT,BACK",
        Some("0 SAVED PRESETS ON CARD"),
    );
    plain(3, "");
    finish("");
}
pub fn write() {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    save_default();
    // SAFETY: geteuid takes no arguments and determines whether permission failures are testable.
    if unsafe { geteuid() } == 0 {
        return;
    }
    let dir = path(D, "");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    advanced(3, -1, "");
    open();
    modified(2, "ACTIVE: User 1 *");
    push("SAVE PRESET", 1, "CANCEL,OVERWRITE", None);
    modified(1, "ACTIVE: User 1 *");
    modified(4, "ACTIVE: User 1 *");
    finish("");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    notice(2, "SAVE FAILED");
    assert!(display_preset_active_modified(D));
    assert!(!path(D, "user-2.json").exists());
    assert_eq!(read(D, "user-1.json").black_pulses, 8);
}
pub fn full() {
    fs::create_dir_all(path(D, "")).unwrap();
    for i in 1..=18 {
        // SAFETY: D selects a static dithered preset copied before mutating its pulse counts.
        let mut p = unsafe { *display_preset_default(D) };
        p.black_pulses = 3;
        p.white_pulses = 3;
        p.name.fill(0);
        for (index, b) in format!("P{i:02}").bytes().enumerate() {
            p.name[index] = b as c_char;
        }
        fs::write(path(D, &format!("p{i:02}.json")), encode(&p)).unwrap();
    }
    open();
    plain(0, "");
    push(
        "LOAD PRESET",
        17,
        "DEFAULT,P01,P02,P03,P04,P05,P06,P07,P08,P09,P10,P11,P12,P13,P14,P15,P16,BACK",
        Some("16 SAVED PRESETS ON CARD"),
    );
    plain(1, "ACTIVE: Default");
    plain(3, "ACTIVE: Default");
    finish("");
    notice(1, "PRESETS FULL");
    assert!(!path(D, "user-1.json").exists());
}
pub fn apply() {
    save_default();
    // SAFETY: G selects the permanent gray default and edits use a local copy.
    let mut off = unsafe { *display_preset_default(G) };
    off.name[..4].copy_from_slice(&[79, 102, 102, 0]);
    off.gray[24..].copy_from_slice(&[0, 0, 255, 0, 0, 0, 0, 0, 150, 0, 0, 0, 0, 0]);
    fs::write(path(G, "off.json"), encode(&off)).unwrap();
    open();
    plain(0, "");
    push("LOAD PRESET", 1, "DEFAULT,Off,User 1,BACK", None);
    plain(3, "LOADED Off");
    finish("");
    assert_eq!(unsafe { fake_gray.adaptive.history_mode }, 0);
    assert_eq!(text(&active(G).name), "Off");
    // SAFETY: The test owns the backend snapshot and sets allocation failure before dispatch.
    let (cfg, adapt, count) = unsafe {
        fake_gray.adaptive_alloc_error = true;
        (fake_gray.config, fake_gray.adaptive, fake_menu_notices)
    };
    open();
    plain(0, "ACTIVE: Off");
    push("LOAD PRESET", 0, "DEFAULT,Off,User 1,BACK", None);
    plain(3, "ACTIVE: Off");
    finish("");
    notice(count + 1, "PRESET ERROR");
    assert!(unsafe { fake_gray.config == cfg && fake_gray.adaptive == adapt });
    assert_eq!(text(&active(G).name), "Off");
    assert_eq!(unsafe { fake_gray.adaptive.history_mode }, 0);
    nvs_name(c"g_name", "Off");
}
