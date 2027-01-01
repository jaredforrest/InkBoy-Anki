//! Canonical JSON for the versioned per-mode display presets.
use crate::{
    display_preset::{Preset, valid_name, valid},
    gray_profile::valid as gray_valid,
    review_record::{
        Json, RawJson, cJSON_GetArraySize, cJSON_GetNumberValue, cJSON_GetStringValue,
        cJSON_IsArray, cJSON_IsNumber, cJSON_IsObject,
    },
    study_session::{get, item},
};
use core::{
    ffi::{CStr, c_char, c_int},
    fmt::{self, Write},
    ptr, slice,
};
const MODES: [&CStr; 2] = [c"dithered", c"grayscale"];
const SHADES: [&CStr; 4] = [c"K", c"D", c"L", c"W"];
const SCAN: [&CStr; 2] = [c"auto", c"one"];
const STRENGTH: [&CStr; 4] = [c"stock", c"-13V", c"-11V", c"-9V"];
const HISTORY: [&CStr; 4] = [c"off", c"returns", c"reversals", c"both"];
const WEAK: [&CStr; 3] = [c"normal", c"11V", c"8.8V"];
const ROUTES: [&CStr; 6] = [c"L>K>L", c"D>K>D", c"D>W>D", c"L>W>L", c"D>L>D", c"L>D>L"];
const TOO_LARGE: u32 = 1;
const MALFORMED: u32 = 2;
const WRONG_FORMAT: u32 = 3;
const WRONG_MODE: u32 = 4;
const MISSING: u32 = 5;
const BAD: u32 = 6;
unsafe extern "C" {
    fn cJSON_ParseWithLengthOpts(
        json: *const c_char,
        length: usize,
        end: *mut *const c_char,
        require_null: c_int,
    ) -> RawJson;
    fn cJSON_IsBool(value: RawJson) -> c_int;
    fn cJSON_IsTrue(value: RawJson) -> c_int;
    fn cJSON_IsNull(value: RawJson) -> c_int;
}

mod decode;
mod encode;
mod members;

use decode::decode;
pub use encode::preset_json_encode;

fn nesting(bytes: &[u8]) -> bool {
    let (mut depth, mut string, mut escape) = (0, false, false);
    for &b in bytes {
        if string {
            match b {
                _ if escape => escape = false,
                b'\\' => escape = true,
                b'"' => string = false,
                _ => {}
            }
            continue;
        }
        if b == b'"' {
            string = true;
        } else if matches!(b, b'{' | b'[') {
            depth += 1;
            if depth > 8 {
                return false;
            }
        } else if matches!(b, b'}' | b']') && depth != 0 {
            depth -= 1;
        }
    }
    true
}
/// # Safety
/// JSON includes a readable trailing NUL; preset is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_json_decode(
    json: *const c_char,
    length: usize,
    mode: u32,
    preset: *mut Preset,
) -> u32 {
    if length > 8192 {
        return TOO_LARGE;
    }
    if json.is_null() || preset.is_null() || mode >= 2 {
        return MALFORMED;
    }
    // SAFETY: The caller retains length readable payload bytes plus a terminator. Length is capped at 8192.
    let input = unsafe { slice::from_raw_parts(json.cast::<u8>(), length) };
    if input.contains(&0) || !nesting(input) {
        return MALFORMED;
    }
    let Some(root) =
        // SAFETY: The length includes the caller-provided terminator. The parse-end output is optional.
        Json::new(unsafe { cJSON_ParseWithLengthOpts(json, length + 1, ptr::null_mut(), 1) })
    else {
        return MALFORMED;
    };
    match decode(&root, mode) {
        Ok(value) => {
            // SAFETY: The caller reserves a full writable preset and decoding produced an initialized value.
            unsafe {
                preset.write(value);
            }
            0
        }
        Err(status) => status,
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn preset_json_status_name(status: u32) -> *const c_char {
    [
        c"ok",
        c"file too large",
        c"malformed JSON",
        c"wrong format",
        c"wrong mode",
        c"missing key",
        c"bad value",
    ]
    .get(status as usize)
    .copied()
    .unwrap_or(c"unknown")
    .as_ptr()
}
