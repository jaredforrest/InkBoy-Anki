use super::*;
pub(super) fn persist() {
    reset();
    load();
    let d = dithered(c"User 12", 3, 5);
    let g = gray(c"User 3");
    assert_eq!(set(&d, true), 0);
    assert_eq!(set(&g, false), 0);
    assert_eq!(unsafe { host_nvs_commits }, 2);
    let keys = [
        c"d_values",
        c"d_name",
        c"d_modified",
        c"g_values",
        c"g_name",
        c"g_modified",
    ];
    let saved = keys.map(entry);
    assert_eq!((saved[0].kind, saved[0].size), (3, 3));
    assert_eq!(saved[0].data[..3], [1, 3, 5]);
    assert_eq!(saved[1].kind, 4);
    assert_eq!(&saved[1].data[..8], b"User 12\0");
    assert_eq!(flag(c"d_modified"), 1);
    assert_eq!(flag(c"g_modified"), 0);
    assert_eq!((saved[3].kind, saved[3].size, saved[3].data[0]), (3, 38, 3));
    assert_eq!(&saved[4].data[..7], b"User 3\0");
    assert!(display_preset_active_is_user(D) && display_preset_active_modified(D));
    // SAFETY: The scenario saved owned entry copies before resetting its NVS fixture.
    unsafe { host_nvs_reset() };
    load();
    expect_default(D);
    expect_default(G);
    for (key, item) in keys.into_iter().zip(saved) {
        // SAFETY: The key and copied entry remain alive while the fake restores this record.
        unsafe { host_nvs_restore(SPACE, key.as_ptr(), &item) };
    }
    load();
    let p = active(D);
    assert_eq!((p.mode, p.black_pulses, p.white_pulses), (D, 3, 5));
    named(&p, c"User 12");
    named(&active(G), c"User 3");
    same(&active(G), &g);
    assert!(display_preset_active_modified(D) && !display_preset_active_modified(G));
    label(D, c"User 12 *");
    label(G, c"User 3");
    assert_eq!(set(&d, false), 0);
    assert!(!display_preset_active_modified(D));
    assert_eq!(flag(c"d_modified"), 0);
}
fn unchanged(p: &Preset, mode: u32) {
    let after = default(mode);
    assert_eq!(p.mode, after.mode);
    assert_eq!(p.name, after.name);
    assert_eq!(p.black_pulses, after.black_pulses);
    assert_eq!(p.white_pulses, after.white_pulses);
    assert_eq!(p.gray, after.gray);
}
pub(super) fn immutable() {
    reset();
    load();
    let d = default(D);
    let g = default(G);
    let mut edited = active(D);
    edited.black_pulses = 1;
    assert_eq!(set(&edited, true), 0);
    edited = active(G);
    edited.gray[6] = 12;
    edited.gray[24] = 0;
    assert_eq!(set(&edited, true), 0);
    assert_eq!(active(D).black_pulses, 1);
    assert_eq!(active(G).gray, edited.gray);
    unchanged(&d, D);
    unchanged(&g, G);
    load();
    unchanged(&d, D);
    unchanged(&g, G);
    edited = g;
    assert_eq!(set(&edited, false), 0);
    edited.gray[20] = 3;
    assert_ne!(active(G).gray, edited.gray);
    unchanged(&g, G);
    expect_default(G);
}
pub(super) fn migrate(previous: bool) {
    let mut old = default(G).gray;
    if previous {
        old[2..18].copy_from_slice(&[0, 2, 4, 7, 4, 0, 2, 6, 4, 3, 0, 5, 7, 6, 3, 0]);
        old[23] |= 1 << 5;
    } else {
        old[2..18].copy_from_slice(&[0, 2, 4, 7, 4, 0, 1, 6, 4, 1, 0, 5, 7, 3, 2, 0]);
        old[22..24].copy_from_slice(&[0x67, 0xc6]);
        assert_ne!(old, default(G).gray);
    }
    for (name, modified) in [
        (c"Default", 0),
        (c"Default", 1),
        (c"User 1", 0),
        (c"User 1", 1),
    ] {
        reset();
        seed(c"g_values", 3, &old);
        seed(c"g_name", 4, name.to_bytes_with_nul());
        seed(c"g_modified", 1, &[modified]);
        load();
        if name == c"Default" && modified == 0 {
            expect_default(G);
        } else {
            let p = active(G);
            assert_eq!(p.gray, old);
            named(&p, name);
            assert_eq!(display_preset_active_modified(G), modified == 1);
        }
        assert_eq!(unsafe { host_nvs_commits }, 0);
    }
}
