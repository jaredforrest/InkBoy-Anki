#[path = "empty_preset.rs"]
mod empty_preset;
use super::*;
unsafe extern "C" {
    fn host_log_clear();
    fn host_log_count(msg: *const c_char) -> u32;
}
pub fn list(mode: u32, status: u32) -> Vec<Entry> {
    let mut entries: Vec<Entry> = vec![unsafe { std::mem::zeroed() }; 16];
    let mut count = 99;
    assert_eq!(
        unsafe { preset_store_list(mode, entries.as_mut_ptr(), &mut count) },
        status
    );
    assert!(count <= 16);
    entries.truncate(count as usize);
    entries
}
pub fn names(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|e| text(&e.name)).collect()
}
pub fn missing() {
    assert!(list(D, 0).is_empty());
    fs::create_dir_all(path(D, "")).unwrap();
    assert!(list(G, 0).is_empty());
    assert!(list(D, 0).is_empty());
    assert!(list(2, IO).is_empty());
}
fn populate() {
    for (file, name, n) in [
        ("z.json", "zeta", 1),
        ("a.json", "Alpha", 2),
        ("Upper.JSON", "beta", 3),
        ("a-second.json", "Alpha", 4),
        ("default.json", "Default", 5),
        ("shout.json", "DEFAULT", 5),
    ] {
        put(D, file, &encode(&dithered(name, n, n)));
    }
    let data = encode(&gray("Gray One", 3));
    put(G, "gray.json", &data);
    put(D, "misfiled.json", &data);
    put(D, "broken.json", br#"{"format":"#);
    put(D, "empty.json", b"");
    put(
        D,
        "missing.json",
        br#"{"format": "inkboy-preset-v1", "mode": "dithered", "name": "X"}"#,
    );
    put(D, "big.json", &[32; 9000]);
    put(D, "notes.txt", b"hello");
    for file in [
        "a.json.bak",
        "a.json.tmp",
        "._a.json",
        ".hidden.json",
        "x.json.json.bak",
    ] {
        put(D, file, b"x");
    }
    put(D, "name-that-is-far-too-long-for-the-menu.json", b"{}");
    fs::create_dir(path(D, "folder.json")).unwrap();
}
pub fn sorted() {
    populate();
    // SAFETY: Clear only this fixture's simulated log before listing the card.
    unsafe { host_log_clear() };
    let entries = list(D, 0);
    assert_eq!(names(&entries), ["Alpha", "Alpha", "beta", "zeta"]);
    assert_eq!(
        entries.iter().map(|e| text(&e.file)).collect::<Vec<_>>(),
        ["a-second.json", "a.json", "Upper.JSON", "z.json"]
    );
    for (msg, count) in [
        (c"ignoring", 5),
        (c"reserved", 2),
        (c"broken.json: malformed JSON", 1),
        (c"big.json: file too large", 1),
        (c"misfiled.json: wrong mode", 1),
        (c"missing.json: missing key", 1),
        (c"empty.json", 1),
        (c"name-that-is-far", 0),
    ] {
        assert_eq!(unsafe { host_log_count(msg.as_ptr()) }, count, "{msg:?}");
    }
    assert_eq!(names(&list(G, 0)), ["Gray One"]);
}
pub fn cap(reverse: bool) {
    for i in 1..=20 {
        let n = if reverse { 21 - i } else { i };
        let p = dithered(&format!("P{n:02}"), 1 + n % 8, 2);
        put(D, &format!("f{:02}.json", n * 7 % 20), &encode(&p));
    }
    let entries = list(D, 0);
    assert_eq!(entries.len(), 16);
    for (i, e) in entries.iter().enumerate() {
        assert_eq!(text(&e.name), format!("P{:02}", i + 1));
    }
    let mut saved = empty_preset::EMPTY;
    assert_eq!(
        unsafe { preset_store_save_new(&dithered("Default", 3, 3), &mut saved) },
        FULL
    );
    assert!(!path(D, "user-1.json").exists());
}
