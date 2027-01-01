#[path = "empty_preset.rs"]
mod empty_preset;
use super::*;
use std::os::unix::fs::PermissionsExt;
unsafe extern "C" {
    fn geteuid() -> u32;
}
fn save(source: &Preset, name: &str) -> Preset {
    let mut p = empty_preset::EMPTY;
    assert_eq!(unsafe { preset_store_save_new(source, &mut p) }, 0);
    assert_eq!(text(&p.name), name);
    p
}
pub fn new() {
    let source = dithered("Default", 6, 7);
    let saved = save(&source, "User 1");
    assert_eq!(
        (saved.black_pulses, saved.white_pulses, saved.mode),
        (6, 7, D)
    );
    assert_eq!(text(&source.name), "Default");
    assert_eq!(fs::read(path(D, "user-1.json")).unwrap(), encode(&saved));
    assert!(unsafe { display_preset_same_settings(&load(D, c"user-1.json"), &saved) });
    put(D, "user-3.json", &encode(&dithered("Other", 1, 1)));
    put(D, "user-2.json", b"garbage");
    save(&source, "User 4");
    for n in [2, 1] {
        fs::remove_file(path(D, &format!("user-{n}.json"))).unwrap();
        save(&source, &format!("User {n}"));
    }
    assert!(
        fs::read_to_string(path(D, "user-3.json"))
            .unwrap()
            .contains("\"Other\"")
    );
    assert_eq!(
        listing::names(&listing::list(D, 0)),
        ["Other", "User 1", "User 2", "User 4"]
    );
    assert_eq!(save(&gray("Default", 5), "User 1").mode, G);
    assert_eq!(load(G, c"user-1.json").gray[3], 5);
    assert_eq!(load(D, c"user-1.json").mode, D);
    let mut bad = source;
    bad.black_pulses = 0;
    let mut out = saved;
    assert_eq!(unsafe { preset_store_save_new(&bad, &mut out) }, INVALID);
}
pub fn overwrite() {
    let mine = gray("Mine", 4);
    let mut update = mine;
    put(G, "renamed-file.json", &encode(&mine));
    update.gray[3] = 9;
    update.gray[20] = 3;
    // SAFETY: The update is borrowed through overwrite and no write aliases its input.
    unsafe {
        assert_eq!(preset_store_overwrite(&update), 0);
        let mut p = load(G, c"renamed-file.json");
        assert!(display_preset_same_settings(&p, &update));
        assert_eq!(
            preset_store_load(G, c"renamed-file.json.bak".as_ptr(), &mut p),
            INVALID
        );
        assert!(display_preset_same_settings(
            &read(G, "renamed-file.json.bak"),
            &mine
        ));
        assert!(!path(G, "renamed-file.json.tmp").exists());
        assert!(!path(G, "user-1.json").exists());
        assert_eq!(preset_store_overwrite(&gray("Nobody", 3)), NOT_FOUND);
        assert_eq!(preset_store_overwrite(&gray("default", 3)), INVALID);
        let mut invalid = update;
        invalid.gray[20] = 7;
        assert_eq!(preset_store_overwrite(&invalid), INVALID);
        put(G, "b.json", &encode(&mine));
        put(G, "a.json", &encode(&mine));
        update.gray[3] = 11;
        assert_eq!(preset_store_overwrite(&update), 0);
        assert_eq!(load(G, c"a.json").gray[3], 11);
        assert_eq!(load(G, c"b.json").gray[3], 4);
    }
}
pub fn failure() {
    let mine = save(&dithered("Mine", 2, 2), "User 1");
    let mut out = mine;
    let mut update = mine;
    update.black_pulses = 7;
    // SAFETY: geteuid is a scalar query with no memory arguments.
    if unsafe { geteuid() } != 0 {
        let dir = path(D, "");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        // SAFETY: The test uses independent live presets for the read-only-directory error paths.
        let result = unsafe {
            (
                preset_store_overwrite(&update),
                preset_store_save_new(&mine, &mut out),
            )
        };
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(result, (IO, IO));
    }
    assert_eq!(load(D, c"user-1.json").black_pulses, 2);
    assert!(!path(D, "user-2.json").exists());
    assert!(!path(D, "user-1.json.tmp").exists());
    fs::rename("inkboy", "inkboy-away").unwrap();
    fs::write("inkboy", []).unwrap();
    assert_eq!(unsafe { preset_store_save_new(&mine, &mut out) }, IO);
}
