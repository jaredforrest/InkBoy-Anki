//! Audio cache filenames shared with the SD-card audio preparation tool.
use core::ffi::{CStr, c_char, c_uint};

const OFFSET: u64 = 14695981039346656037;
const PRIME: u64 = 1099511628211;

fn hash(mut value: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        value = (value ^ u64::from(byte)).wrapping_mul(PRIME);
    }
    value
}

fn field(fields: &[u8], ordinal: c_uint) -> Option<&[u8]> {
    if ordinal == c_uint::MAX {
        return None;
    }
    fields
        .split(|&byte| byte == 31)
        .nth(ordinal as usize)
        .filter(|f| !f.is_empty())
}

fn sound(field: &[u8]) -> Option<&[u8]> {
    let start = field.windows(7).position(|window| window == b"[sound:")? + 7;
    let length = field[start..].iter().position(|&byte| byte == b']')?;
    (1..=255)
        .contains(&length)
        .then(|| &field[start..start + length])
}

pub fn cache_key(fields: &[u8], recording: c_uint, source: c_uint) -> Option<u64> {
    if let Some(name) = field(fields, recording).and_then(sound) {
        return Some(hash(OFFSET, name));
    }
    field(fields, source).map(|text| hash(hash(OFFSET, b"tts:"), text))
}

pub fn filename(key: u64) -> [u8; 21] {
    let mut name = *b"0000000000000000.pcm\0";
    for (index, byte) in name[..16].iter_mut().enumerate() {
        *byte = b"0123456789abcdef"[((key >> ((15 - index) * 4)) & 15) as usize];
    }
    name
}

/// Writes the same NUL-terminated filename as the original native API.
/// # Safety
/// Non-null fields must point to a C string and name must have capacity writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_media_name_with_source(
    fields: *const c_char,
    recording: c_uint,
    source: c_uint,
    name: *mut c_char,
    capacity: usize,
) -> bool {
    if fields.is_null() || name.is_null() || capacity < 21 {
        return false;
    }
    // SAFETY: fields is a terminated string borrowed until the independent cache key is computed.
    let bytes = unsafe { CStr::from_ptr(fields) }.to_bytes();
    let Some(key) = cache_key(bytes, recording, source) else {
        return false;
    };
    // SAFETY: the checked destination has room for all 21 bytes including
    // NUL. Write the array directly without borrowing uninitialized storage.
    unsafe { name.cast::<[u8; 21]>().write(filename(key)) };
    true
}

/// Compatibility with the original two recorded/fallback field pairs.
/// # Safety
/// The pointers follow the contract of inkboy_media_name_with_source.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_media_name(
    fields: *const c_char,
    ordinal: c_uint,
    name: *mut c_char,
    capacity: usize,
) -> bool {
    let source = match ordinal {
        4 => 0,
        6 => 5,
        _ => c_uint::MAX,
    };
    // SAFETY: only the fallback index changes. The caller provides the same string and output capacity.
    unsafe { inkboy_media_name_with_source(fields, ordinal, source, name, capacity) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;

    #[test]
    fn writes_every_filename_byte_only_when_capacity_allows() {
        let fields = c"[sound:sample.mp3]";
        let mut name = MaybeUninit::<[u8; 21]>::uninit();
        let out = name.as_mut_ptr().cast();
        // SAFETY: the static field and separate 21-byte output live through both calls.
        // Assume initialization only after a successful full-capacity write.
        unsafe {
            assert!(!inkboy_media_name(fields.as_ptr(), 0, out, 20));
            assert!(inkboy_media_name(fields.as_ptr(), 0, out, 21));
            assert_eq!(name.assume_init(), filename(hash(OFFSET, b"sample.mp3")));
        }
    }
}
