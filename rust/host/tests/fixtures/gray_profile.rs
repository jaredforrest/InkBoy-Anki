//! Verify the 38-byte storage contract and the caller-owned NVS transaction.
#[path = "support/nvs.rs"]
mod nvs;
use inkboy_core::{
    gray_plan::Config,
    gray_profile::{gray_profile_nvs_get as get, gray_profile_nvs_set as set, valid},
};
use nvs::*;
use std::{
    ffi::{CStr, c_char},
    ptr,
};

unsafe extern "C" {
    fn nvs_open(space: *const c_char, mode: u32, handle: *mut u32) -> i32;
    fn nvs_close(handle: u32);
    fn nvs_commit(handle: u32) -> i32;
    static mut host_nvs_get_error: i32;
}
type Profile = [u8; 38];
const SAMPLE: Profile = [
    3, 1, 0, 1, 2, 7, 3, 0, 1, 6, 4, 2, 0, 5, 7, 4, 3, 0, 3, 1, 2, 1, 0x27, 0x86, 3, 2, 254, 2,
    255, 3, 2, 253, 175, 125, 100, 200, 125, 200,
];
const SENTINEL: Profile = [0xa5; 38];
const INVALID: i32 = 0x102;
const IO: i32 = 0x111b;
const SLOT: *const c_char = c"slot".as_ptr();
const SPACE: *const c_char = c"inkboy".as_ptr();

fn open() -> u32 {
    let mut handle = 0;
    assert_eq!(unsafe { nvs_open(SPACE, 1, &mut handle) }, 0);
    handle
}

fn put_raw(data: &[u8]) {
    // SAFETY: Both static NVS keys and the supplied byte slice remain live during seeding.
    unsafe { host_nvs_seed(SPACE, SLOT, 3, data.as_ptr(), data.len()) }
}

fn unchanged(handle: u32, key: &CStr, error: i32) {
    let mut out = SENTINEL;
    assert_eq!(unsafe { get(handle, key.as_ptr(), &mut out) }, error);
    assert_eq!(out, SENTINEL);
}

fn malformed(handle: u32) {
    for size in 0..38 {
        put_raw(&SAMPLE[..size]);
        unchanged(handle, c"slot", INVALID);
    }
    put_raw(&[0; 39]);
    unchanged(handle, c"slot", 0x110c);
    for (offset, value) in [
        (0, 2),
        (0, 4),
        (1, 2),
        (3, 0),
        (7, 1),
        (18, 5),
        (20, 4),
        (21, 2),
        (22, 0),
        (24, 4),
        (35, 1),
        (31, 4),
    ] {
        let mut bad = SAMPLE;
        bad[offset] = value;
        put_raw(&bad);
        unchanged(handle, c"slot", INVALID);
        // SAFETY: The commit count is sampled between synchronous NVS operations.
        let before = unsafe { host_nvs_commits };
        assert_eq!(unsafe { set(handle, c"other".as_ptr(), &bad) }, INVALID);
        assert_eq!(unsafe { host_nvs_commits }, before);
    }
}

fn faults(handle: u32) {
    put_raw(&SAMPLE);
    // SAFETY: This test sets the read failure on its own simulated store.
    unsafe { host_nvs_get_error = IO };
    unchanged(handle, c"slot", IO);
    // SAFETY: Reset the same store before exercising the missing-key case.
    unsafe { host_nvs_get_error = 0 };
    unchanged(handle, c"missing", 0x1102);
    let mut out = SENTINEL;
    // SAFETY: The getter rejects null arguments before access and valid slots are local.
    unsafe {
        assert_eq!(get(handle, ptr::null(), &mut out), INVALID);
        assert_eq!(get(handle, SLOT, ptr::null_mut()), INVALID);
        assert_eq!(set(handle, ptr::null(), &SAMPLE), INVALID);
        assert_eq!(set(handle, SLOT, ptr::null()), INVALID);
        host_nvs_set_error = IO;
        assert_eq!(set(handle, SLOT, &SAMPLE), IO);
        host_nvs_set_error = 0;
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // SAFETY: The isolated test resets host storage before using any handles.
    unsafe { host_fakes_reset() };
    assert_eq!(size_of::<Config>(), 19);
    assert_eq!(size_of::<Profile>(), 38);
    assert!(valid(&SAMPLE));
    let handle = open();
    let mut out = SENTINEL;
    // SAFETY: The opened NVS handle and static slot key remain valid through the round trip.
    unsafe {
        assert_eq!(set(handle, SLOT, &SAMPLE), 0);
        assert!(host_nvs_find(SPACE, SLOT).is_null());
        assert_eq!({ host_nvs_commits }, 0);
        assert_eq!(get(handle, SLOT, &mut out), 0);
        assert_eq!(out, SAMPLE);
        assert_eq!(nvs_commit(handle), 0);
        let slot = host_nvs_find(SPACE, SLOT).as_ref().unwrap();
        assert_eq!(slot.size, 38);
        assert_eq!(slot.data[..38], SAMPLE);
        assert_eq!({ host_nvs_commits }, 1);
        nvs_close(handle);
    }
    let handle = open();
    out = SENTINEL;
    assert_eq!(unsafe { get(handle, SLOT, &mut out) }, 0);
    assert_eq!(out, SAMPLE);
    malformed(handle);
    faults(handle);
    // SAFETY: This is the final operation on the successfully opened handle.
    unsafe { nvs_close(handle) };
    0
}
