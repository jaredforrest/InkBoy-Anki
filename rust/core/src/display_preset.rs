//! Persistent active display presets with stable NVS formats.
use crate::gray_profile::{gray_profile_nvs_get, gray_profile_nvs_set, valid as gray_valid};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr, slice,
};

const NOT_FOUND: c_int = 0x1102;
const INVALID: c_int = 0x102;
const NAME: [&CStr; 2] = [c"d_name", c"g_name"];
const VALUES: [&CStr; 2] = [c"d_values", c"g_values"];
const MODIFIED: [&CStr; 2] = [c"d_modified", c"g_modified"];
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Preset {
    pub mode: u32,
    pub name: [c_char; 21],
    pub black_pulses: u8,
    pub white_pulses: u8,
    pub gray: [u8; 38],
}
crate::target_abi::layout!(Preset, DISPLAY_PRESET_T_SIZE, DISPLAY_PRESET_T_ALIGN,
    mode => DISPLAY_PRESET_T_mode,
    name => DISPLAY_PRESET_T_name,
    black_pulses => DISPLAY_PRESET_T_black_pulses,
    white_pulses => DISPLAY_PRESET_T_white_pulses,
    gray => DISPLAY_PRESET_T_gray,
);
const NAME_DEFAULT: [c_char; 21] = [
    68, 101, 102, 97, 117, 108, 116, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const DITHER: Preset = Preset {
    mode: 0,
    name: NAME_DEFAULT,
    black_pulses: 8,
    white_pulses: 8,
    gray: [0; 38],
};
const GRAY_STANDARD: [u8; 38] = [
    3, 1, 0, 2, 4, 7, 4, 0, 2, 6, 4, 3, 0, 5, 7, 6, 3, 0, 2, 0, 0, 1, 0x67, 0xe6, 3, 0, 255, 0, 0,
    0, 0, 0, 150, 0, 0, 0, 0, 0,
];
const GRAY_GDEM: [u8; 38] = [
    3, 1, 0, 3, 4, 10, 5, 0, 3, 6, 6, 3, 0, 5, 9, 4, 2, 0, 2, 0, 0, 1, 0x63, 0x84, 3, 0, 254, 255,
    0, 0, 0, 255, 150, 0, 150, 200, 0, 0,
];
const GRAY: Preset = Preset {
    mode: 1,
    name: NAME_DEFAULT,
    black_pulses: 0,
    white_pulses: 0,
    gray: if cfg!(feature = "gdem") {
        GRAY_GDEM
    } else {
        GRAY_STANDARD
    },
};
static DEFAULTS: [Preset; 2] = [DITHER, GRAY];
use crate::exclusive::Critical;
struct ActivePresets {
    presets: [Preset; 2],
    modified: [bool; 2],
}
static ACTIVE: Critical<ActivePresets> = Critical::new(ActivePresets {
    presets: [DITHER, GRAY],
    modified: [false; 2],
});
fn pulses(value: u8) -> bool {
    (1..=8).contains(&value)
}
fn name_bytes(name: &[c_char; 21]) -> Option<&[u8]> {
    let end = name.iter().position(|&b| b == 0)?;
    // SAFETY: The terminator search bounds end within the array and c_char has byte size and alignment.
    Some(unsafe { slice::from_raw_parts(name.as_ptr().cast(), end) })
}
pub(crate) fn valid_name(name: &[u8]) -> bool {
    !name.is_empty()
        && name.len() <= 20
        && name.first() != Some(&b' ')
        && name.last() != Some(&b' ')
        && name
            .iter()
            .all(|b| (32..=126).contains(b) && !matches!(b, b'"' | b'\\'))
}
fn is_default(name: &[u8]) -> bool {
    name.eq_ignore_ascii_case(b"Default")
}
pub(crate) fn valid(p: &Preset) -> bool {
    name_bytes(&p.name).is_some_and(valid_name)
        && match p.mode {
            0 => pulses(p.black_pulses) && pulses(p.white_pulses),
            1 => gray_valid(&p.gray),
            _ => false,
        }
}
fn same(a: &Preset, b: &Preset) -> bool {
    if a.mode != b.mode {
        return false;
    }
    if a.mode == 0 {
        a.black_pulses == b.black_pulses && a.white_pulses == b.white_pulses
    } else {
        a.gray == b.gray
    }
}
/// # Safety
/// Name is a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn display_preset_name_valid(name: *const c_char) -> bool {
    // SAFETY: The caller guarantees termination for non-null names and keeps the text live for validation.
    !name.is_null() && valid_name(unsafe { CStr::from_ptr(name) }.to_bytes())
}
/// # Safety
/// Name is a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn display_preset_is_default_name(name: *const c_char) -> bool {
    // SAFETY: The non-null input is a caller-owned C string retained through the comparison.
    !name.is_null() && is_default(unsafe { CStr::from_ptr(name) }.to_bytes())
}
/// # Safety
/// Preset must be initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn display_preset_valid(preset: *const Preset) -> bool {
    // SAFETY: The caller provides a readable preset or null, which as_ref maps to None.
    unsafe { preset.as_ref() }.is_some_and(valid)
}
/// # Safety
/// Both presets must be initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn display_preset_same_settings(a: *const Preset, b: *const Preset) -> bool {
    // SAFETY: Both optional presets are borrowed only for comparison and may alias immutably.
    match unsafe { (a.as_ref(), b.as_ref()) } {
        (Some(a), Some(b)) => same(a, b),
        _ => false,
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn display_preset_default(mode: u32) -> *const Preset {
    DEFAULTS.get(mode as usize).map_or(ptr::null(), |p| p)
}
pub(crate) fn active_preset(mode: u32) -> Option<Preset> {
    ACTIVE.with(|active| active.presets.get(mode as usize).copied())
}

/// # Safety
/// output must designate writable storage for one Preset.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn display_preset_copy_active(mode: u32, output: *mut Preset) -> bool {
    if output.is_null() {
        return false;
    }
    let Some(preset) = active_preset(mode) else {
        return false;
    };
    // SAFETY: The caller supplies a writable Preset.
    unsafe {
        output.write(preset);
    }
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn display_preset_active_modified(mode: u32) -> bool {
    ACTIVE.with(|active| active.modified.get(mode as usize).copied().unwrap_or(false))
}
#[unsafe(no_mangle)]
pub extern "C" fn display_preset_active_is_user(mode: u32) -> bool {
    active_preset(mode).is_some_and(|p| name_bytes(&p.name).is_some_and(|name| !is_default(name)))
}
/// # Safety
/// Label is writable for size bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn display_preset_active_label(mode: u32, label: *mut c_char, size: usize) {
    if label.is_null() || size == 0 {
        return;
    }
    let (preset, modified) = ACTIVE.with(|active| {
        (
            active.presets.get(mode as usize).copied(),
            active.modified.get(mode as usize).copied().unwrap_or(false),
        )
    });
    let name = preset
        .as_ref()
        .and_then(|p| name_bytes(&p.name))
        .unwrap_or(b"Waveshare");
    let suffix = if modified { b" *".as_slice() } else { b"" };
    let mut used = 0;
    for &b in name.iter().chain(suffix).take(size - 1) {
        // SAFETY: Iteration reserves one byte for the terminator inside the supplied output capacity.
        unsafe { label.add(used).write(b as c_char) };
        used += 1;
    }
    // SAFETY: The positive capacity and bounded iteration guarantee used is below size.
    unsafe { label.add(used).write(0) };
}

mod storage;
pub use storage::{display_preset_load_active, display_preset_set_active};
