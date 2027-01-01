#[path = "support/empty_preset.rs"]
mod empty_preset;
use inkboy_core::{display_preset::*, preset_store::*};
use std::{
    ffi::{CStr, c_char},
    fs, ptr,
};
#[path = "support/preset_files.rs"]
mod files;
use files::*;
#[path = "support/preset_listing.rs"]
mod listing;
#[path = "support/preset_writes.rs"]
mod writes;
const NO_CARD: u32 = 1;
const IO: u32 = 2;
const INVALID: u32 = 3;
const NOT_FOUND: u32 = 4;
const FULL: u32 = 5;

fn preset(mode: u32, name: &str) -> Preset {
    // SAFETY: The test requests only valid dither or gray modes and copies the static default.
    let mut p = unsafe { *display_preset_default(mode).as_ref().unwrap() };
    p.name.fill(0);
    for (index, b) in name.bytes().enumerate() {
        p.name[index] = b as c_char;
    }
    p
}
fn dithered(name: &str, black: u8, white: u8) -> Preset {
    let mut p = preset(D, name);
    p.black_pulses = black;
    p.white_pulses = white;
    assert!(unsafe { display_preset_valid(&p) });
    p
}
fn gray(name: &str, dose: u8) -> Preset {
    let mut p = preset(G, name);
    p.gray[3] = dose;
    assert!(unsafe { display_preset_valid(&p) });
    p
}
fn put(mode: u32, file: &str, data: &[u8]) {
    fs::create_dir_all(path(mode, "")).unwrap();
    fs::write(path(mode, file), data).unwrap();
}
fn loads_validate() {
    put(D, "mine.json", &encode(&dithered("Mine", 2, 5)));
    put(D, "wrong-mode.json", &encode(&gray("G", 3)));
    put(D, "junk.json", b"junk");
    let loaded = load(D, c"mine.json");
    assert_eq!(text(&loaded.name), "Mine");
    assert_eq!(loaded.white_pulses, 5);
    let mut buffer = std::mem::MaybeUninit::<Preset>::uninit();
    let out = buffer.as_mut_ptr();
    // SAFETY: Fill the entire aligned output before checking that failed loads preserve every byte.
    unsafe {
        out.write_bytes(0xa5, 1);
        for name in [
            c"wrong-mode.json",
            c"junk.json",
            c"../dithered/mine.json",
            c"/mine.json",
            c"mine.txt",
            c".json",
        ] {
            assert_eq!(preset_store_load(D, name.as_ptr(), out), INVALID);
        }
        assert_eq!(preset_store_load(D, c"gone.json".as_ptr(), out), NOT_FOUND);
        assert_eq!(preset_store_load(D, ptr::null(), out), INVALID);
        assert!(
            std::slice::from_raw_parts(out.cast::<u8>(), size_of::<Preset>())
                .iter()
                .all(|&b| b == 0xa5)
        );
    }
}
fn load(mode: u32, file: &CStr) -> Preset {
    // SAFETY: The terminated filename remains live through the write into a distinct local preset.
    unsafe {
        let mut out = empty_preset::EMPTY;
        assert_eq!(preset_store_load(mode, file.as_ptr(), &mut out), 0);
        out
    }
}
fn no_card() {
    let d = dithered("Mine", 2, 3);
    put(D, "mine.json", &encode(&d));
    remove_card();
    assert!(listing::list(D, NO_CARD).is_empty());
    // SAFETY: The missing-card calls borrow distinct preset inputs and writable outputs.
    unsafe {
        let mut p = empty_preset::EMPTY;
        assert_eq!(preset_store_load(D, c"mine.json".as_ptr(), &mut p), NO_CARD);
        assert_eq!(preset_store_save_new(&d, &mut p), NO_CARD);
        assert_eq!(preset_store_overwrite(&d), NO_CARD);
        assert!(!path(D, "user-1.json").exists());
        assert_eq!(display_preset_load_active(), 0);
        assert_eq!(display_preset_set_active(&d, true), 0);
        assert_eq!(display_preset_load_active(), 0);
        assert!(display_preset_copy_active(D, &mut p));
        assert_eq!(p.black_pulses, 2);
        assert_eq!(text(&p.name), "Mine");
        assert!(display_preset_active_modified(D));
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    begin();
    // SAFETY: argc guarantees the process supplied a terminated storage scenario selector.
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"missing" => listing::missing(),
        b"list" => listing::sorted(),
        b"cap" => listing::cap(false),
        b"cap_reversed" => listing::cap(true),
        b"save_new" => writes::new(),
        b"overwrite" => writes::overwrite(),
        b"write_failure" => writes::failure(),
        b"load" => loads_validate(),
        b"nocard" => no_card(),
        _ => panic!(),
    }
    0
}
