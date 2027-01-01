use super::*;
pub(super) fn damaged() {
    for bad in [[2, 3, 4], [1, 0, 4], [1, 3, 9], [1, 3, 0]] {
        reset();
        seed(c"d_values", 3, &bad);
        seed(c"d_name", 4, b"User 1\0");
        seed(c"d_modified", 1, &[1]);
        assert_eq!(display_preset_load_active(), INVALID);
        expect_default(D);
    }
    reset();
    seed(c"d_values", 3, &[2, 3]);
    assert_eq!(display_preset_load_active(), INVALID);
    expect_default(D);
    let mut broken = default(G).gray;
    broken[20] = 4;
    reset();
    seed(c"g_values", 3, &broken);
    seed(c"g_name", 4, b"User 2\0");
    assert_eq!(display_preset_load_active(), INVALID);
    expect_default(G);
    expect_default(D);
    reset();
    // SAFETY: Set the open fault before this thread attempts to read the active settings.
    unsafe { host_nvs_open_error = IO };
    assert_eq!(display_preset_load_active(), IO);
    expect_default(D);
    expect_default(G);
}
pub(super) fn labels() {
    let values = [1, 3, 4];
    for name in [
        None,
        Some(c""),
        Some(c"bad\"name"),
        Some(c"123456789012345678901"),
    ] {
        reset();
        seed(c"d_values", 3, &values);
        if let Some(name) = name {
            seed(c"d_name", 4, name.to_bytes_with_nul());
        }
        load();
        named(&active(D), c"Default");
        assert!(display_preset_active_modified(D));
        assert_eq!(active(D).black_pulses, 3);
    }
    reset();
    seed(c"d_values", 3, &[1, 8, 8]);
    load();
    expect_default(D);
    reset();
    seed(c"d_values", 3, &values);
    seed(c"d_name", 4, b"default\0");
    seed(c"d_modified", 1, &[0]);
    load();
    expect_default(D);
    for flag in [Some(2), None] {
        reset();
        seed(c"d_values", 3, &values);
        seed(c"d_name", 4, b"User 7\0");
        if let Some(value) = flag {
            seed(c"d_modified", 1, &[value]);
        }
        load();
        named(&active(D), c"User 7");
        assert!(!display_preset_active_modified(D));
    }
}
pub(super) fn failures() {
    reset();
    load();
    let mut bad = [
        dithered(c"Ok", 0, 2),
        dithered(c"Ok", 2, 9),
        dithered(c"", 2, 2),
        dithered(c"bad\"", 2, 2),
        gray(c"Ok"),
        gray(c"Ok"),
    ];
    bad[4].gray[20] = 4;
    bad[5].mode = 3;
    for p in bad {
        assert_eq!(set(&p, true), INVALID);
    }
    assert_eq!(
        unsafe { display_preset_set_active(ptr::null(), true) },
        INVALID
    );
    assert_eq!(unsafe { host_nvs_commits }, 0);
    expect_default(D);
    expect_default(G);
    assert_eq!(set(&dithered(c"User 1", 4, 4), false), 0);
    let next = dithered(c"User 1", 5, 5);
    for error in [
        &raw mut host_nvs_open_error,
        &raw mut host_nvs_set_error,
        &raw mut host_nvs_commit_error,
    ] {
        // SAFETY: Each pointer addresses a distinct live host error flag owned by this process.
        unsafe { *error = IO };
        assert_eq!(set(&next, true), IO);
        // SAFETY: The synchronous setter has returned before clearing its injected fault.
        unsafe { *error = 0 };
        assert_eq!(active(D).black_pulses, 4);
        assert!(!display_preset_active_modified(D));
        assert_eq!(entry(c"d_values").data[1], 4);
        assert_eq!(flag(c"d_modified"), 0);
    }
}
pub(super) fn names() {
    // SAFETY: All name-validation inputs are terminated C literals even for invalid characters.
    unsafe {
        for valid in [
            c"Default",
            c"User 12",
            c"a-b_c.d/e:f",
            c"12345678901234567890",
        ] {
            assert!(display_preset_name_valid(valid.as_ptr()));
        }
        for invalid in [
            c"123456789012345678901",
            c"",
            c" a",
            c"a ",
            c"a\"b",
            c"a\\b",
            c"a\tb",
            c"café",
        ] {
            assert!(!display_preset_name_valid(invalid.as_ptr()));
        }
        assert!(!display_preset_name_valid(ptr::null()));
        assert!(display_preset_is_default_name(c"Default".as_ptr()));
        assert!(display_preset_is_default_name(c"DEFAULT".as_ptr()));
        assert!(!display_preset_is_default_name(c"Default 2".as_ptr()));
        assert!(!display_preset_is_default_name(ptr::null()));
    }
}
