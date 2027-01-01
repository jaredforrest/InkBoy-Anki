use inkboy_core::display_preset::*;
use std::{
    ffi::{CStr, c_char},
    ptr,
};
#[path = "../nvs.rs"]
mod nvs;
use nvs::*;
#[path = "persistence.rs"]
mod persistence;
#[path = "validation.rs"]
mod validation;

const SPACE: *const c_char = c"inkboy".as_ptr();
const IO: i32 = 0x111b;
const INVALID: i32 = 0x102;
const D: u32 = 0;
const G: u32 = 1;
unsafe extern "C" {
    fn host_nvs_reset();
    fn host_nvs_restore(space: *const c_char, key: *const c_char, entry: *const Entry);
    fn host_nvs_u8(space: *const c_char, key: *const c_char) -> u8;
    static mut host_nvs_open_error: i32;
    static mut host_nvs_commit_error: i32;
}
pub fn run(name: &[u8], gdem: bool) {
    match name {
        b"defaults" => defaults(gdem),
        b"fresh" => fresh(),
        b"persist" => persistence::persist(),
        b"immutable" => persistence::immutable(),
        b"damaged" => validation::damaged(),
        b"labels" => validation::labels(),
        b"update" => persistence::migrate(false),
        b"previous" => persistence::migrate(true),
        b"failures" => validation::failures(),
        b"names" => validation::names(),
        _ => panic!("unknown scenario"),
    }
}
fn reset() {
    // SAFETY: Reset the process-local host before loading any default profiles.
    unsafe { host_fakes_reset() }
}
fn load() {
    assert_eq!(display_preset_load_active(), 0)
}
fn default(mode: u32) -> Preset {
    // SAFETY: The default table has static lifetime and as_ref checks for an unsupported mode.
    unsafe { *display_preset_default(mode).as_ref().unwrap() }
}
fn active(mode: u32) -> Preset {
    let mut p = default(mode);
    assert!(unsafe { display_preset_copy_active(mode, &mut p) });
    p
}
fn set(p: &Preset, modified: bool) -> i32 {
    // SAFETY: The borrowed preset remains live while the active settings are copied.
    unsafe { display_preset_set_active(p, modified) }
}
fn same(a: &Preset, b: &Preset) {
    assert!(unsafe { display_preset_same_settings(a, b) })
}
fn rename(p: &mut Preset, name: &CStr) {
    p.name.fill(0);
    for (i, b) in name.to_bytes_with_nul().iter().enumerate() {
        p.name[i] = *b as c_char;
    }
}
fn named(p: &Preset, name: &CStr) {
    assert_eq!(unsafe { CStr::from_ptr(p.name.as_ptr()) }, name)
}
fn dithered(name: &CStr, black: u8, white: u8) -> Preset {
    let mut p = default(D);
    rename(&mut p, name);
    p.black_pulses = black;
    p.white_pulses = white;
    p
}
fn gray(name: &CStr) -> Preset {
    let mut p = default(G);
    rename(&mut p, name);
    p.gray[3] = 3;
    p.gray[18] = 4;
    p.gray[20] = 2;
    p.gray[24] = 1;
    p
}
fn seed(key: &CStr, kind: u32, data: &[u8]) {
    // SAFETY: Both NVS keys are terminated and the seed data spans its declared length.
    unsafe { host_nvs_seed(SPACE, key.as_ptr(), kind, data.as_ptr(), data.len()) }
}
fn entry(key: &CStr) -> Entry {
    // SAFETY: The lookup is checked for null and copied before any simulated storage change.
    unsafe { *host_nvs_find(SPACE, key.as_ptr()).as_ref().unwrap() }
}
fn flag(key: &CStr) -> u8 {
    // SAFETY: The namespace and key are valid C strings throughout the flag lookup.
    unsafe { host_nvs_u8(SPACE, key.as_ptr()) }
}
fn label(mode: u32, text: &CStr) {
    let mut out = [0; 40];
    // SAFETY: The writable label array spans the provided length and is read only after return.
    unsafe {
        display_preset_active_label(mode, out.as_mut_ptr(), out.len());
        assert_eq!(CStr::from_ptr(out.as_ptr()), text);
    }
}
fn expect_default(mode: u32) {
    let a = active(mode);
    same(&a, &default(mode));
    named(&a, c"Default");
    assert!(!display_preset_active_modified(mode));
    assert!(!display_preset_active_is_user(mode));
}
fn defaults(gdem: bool) {
    let d = default(D);
    let g = default(G);
    for (p, mode) in [(&d, D), (&g, G)] {
        assert_eq!(p.mode, mode);
        named(p, c"Default");
        assert!(unsafe { display_preset_valid(p) });
    }
    assert_eq!((d.black_pulses, d.white_pulses, d.gray[0]), (8, 8, 0));
    assert_eq!((g.black_pulses, g.white_pulses), (0, 0));
    assert_eq!(g.gray[..2], [3, 1]);
    assert_eq!(g.gray[18..22], [2, 0, 0, 1]);
    assert_eq!(g.gray[24..26], [3, 0]);
    if gdem {
        assert_eq!(
            g.gray[2..18],
            [0, 3, 4, 10, 5, 0, 3, 6, 6, 3, 0, 5, 9, 4, 2, 0]
        );
        assert_eq!(g.gray[22..24], 0x8463u16.to_le_bytes());
        assert_eq!(
            g.gray[26..],
            [254, 255, 0, 0, 0, 255, 150, 0, 150, 200, 0, 0]
        );
    } else {
        assert_eq!(
            g.gray[2..18],
            [0, 2, 4, 7, 4, 0, 2, 6, 4, 3, 0, 5, 7, 6, 3, 0]
        );
        assert_eq!(g.gray[22..24], 0xe667u16.to_le_bytes());
        assert_eq!(g.gray[26..], [255, 0, 0, 0, 0, 0, 150, 0, 0, 0, 0, 0]);
    }
}
fn fresh() {
    reset();
    load();
    expect_default(D);
    expect_default(G);
    assert_eq!(unsafe { host_nvs_commits }, 0);
    for key in [c"d_values", c"g_values"] {
        assert!(unsafe { host_nvs_find(SPACE, key.as_ptr()) }.is_null());
    }
    label(D, c"Default");
}
