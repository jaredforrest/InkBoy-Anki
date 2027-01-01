//! Stable NVS representation for the display tuning settings.
use core::ffi::{c_char, c_int, c_void};

const SIZE: usize = 38;
const INVALID: c_int = 0x102;
unsafe extern "C" {
    fn nvs_get_blob(handle: u32, key: *const c_char, out: *mut c_void, size: *mut usize) -> c_int;
    fn nvs_set_blob(handle: u32, key: *const c_char, value: *const c_void, size: usize) -> c_int;
}
pub fn valid(p: &[u8; SIZE]) -> bool {
    if p[0] != 3
        || p[1] != 1
        || p[18] > 4
        || p[19] > 1
        || p[20] > 3
        || p[21] > 1
        || u16::from_le_bytes([p[22], p[23]]) & 0x8421 != 0x8421
        || p[24] > 3
        || p[25] > 2
    {
        return false;
    }
    valid_doses(p) && valid_routes(p)
}

fn valid_doses(p: &[u8; SIZE]) -> bool {
    for source in 0..4 {
        for target in 0..4 {
            let dose = p[2 + source * 4 + target];
            if if source == target {
                dose != 0
            } else {
                !(1..=12).contains(&dose)
            } {
                return false;
            }
        }
    }
    true
}

fn valid_routes(p: &[u8; SIZE]) -> bool {
    for i in 0..6 {
        let gain = p[32 + i];
        if !(-3..=3).contains(&(p[26 + i] as i8))
            || (gain != 0 && (!(50..=200).contains(&gain) || !gain.is_multiple_of(25)))
        {
            return false;
        }
    }
    true
}
/// # Safety
/// Key is a C string and profile is writable for 38 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_profile_nvs_get(
    handle: u32,
    key: *const c_char,
    profile: *mut [u8; SIZE],
) -> c_int {
    if key.is_null() || profile.is_null() {
        return INVALID;
    }
    let mut stored = [0; SIZE];
    let mut size = SIZE;
    // SAFETY: The key is terminated and size is initialized to the full local storage capacity.
    let result = unsafe { nvs_get_blob(handle, key, stored.as_mut_ptr().cast(), &mut size) };
    if result != 0 {
        return result;
    }
    if size != SIZE || !valid(&stored) {
        return INVALID;
    }
    // SAFETY: The caller supplies a writable profile and validation accepted the exact stored length.
    unsafe {
        profile.write(stored);
    }
    0
}
/// # Safety
/// Key is a C string and profile contains 38 readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_profile_nvs_set(
    handle: u32,
    key: *const c_char,
    profile: *const [u8; SIZE],
) -> c_int {
    // SAFETY: The caller retains a readable profile array or supplies null for rejection.
    if key.is_null() || !unsafe { profile.as_ref() }.is_some_and(valid) {
        return INVALID;
    }
    // SAFETY: The checked profile supplies SIZE readable bytes while the NVS write copies them.
    unsafe { nvs_set_blob(handle, key, profile.cast(), SIZE) }
}
