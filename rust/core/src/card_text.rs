//! Text normalization and numeric fraction detection for native card layouts.
use core::{ffi::c_char, slice};
pub const MAX_TEXT: usize = 1024;

#[repr(C)]
pub struct Text {
    pub text: [u32; MAX_TEXT],
    pub len: usize,
}

impl Text {
    fn append(&mut self, value: u32) -> bool {
        let Some(slot) = self.text.get_mut(self.len) else {
            return false;
        };
        *slot = value;
        self.len += 1;
        true
    }
    pub fn clean(&mut self, mut bytes: &[u8]) -> bool {
        self.len = 0;
        let mut space = false;
        while let Some(&first) = bytes.first() {
            if first == b'<'
                && let Some(stop) = bytes.iter().position(|&b| b == b'>')
            {
                bytes = &bytes[stop + 1..];
                space = self.len != 0;
                continue;
            }
            let cp = if first == b'&' {
                bytes = &bytes[1..];
                entity(&mut bytes).unwrap_or(u32::from(b'&'))
            } else {
                utf8(&mut bytes)
            };
            if matches!(cp, 32 | 9 | 13 | 10 | 160) {
                space = self.len != 0;
                continue;
            }
            if space {
                if !self.append(32) {
                    return false;
                }
                space = false;
            }
            if !self.append(cp) {
                return false;
            }
        }
        true
    }
}

mod decode;
use decode::{entity, utf8};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fraction {
    pub start: usize,
    pub slash: usize,
    pub end: usize,
}

fn digit(cp: u32) -> bool {
    (48..=57).contains(&cp)
}

pub fn fraction(text: &[u32], start: usize) -> Option<Fraction> {
    for i in start..text.len() {
        if !digit(text[i]) || (i != 0 && (digit(text[i - 1]) || matches!(text[i - 1], 47 | 46))) {
            continue;
        }
        let mut slash = i;
        while slash < text.len() && digit(text[slash]) {
            slash += 1;
        }
        if slash + 1 >= text.len() || !matches!(text[slash], 47 | 0x2044) || !digit(text[slash + 1])
        {
            continue;
        }
        let mut end = slash + 1;
        while end < text.len() && digit(text[end]) {
            end += 1;
        }
        if end < text.len() && matches!(text[end], 47 | 46 | 0x2044) {
            continue;
        }
        return Some(Fraction {
            start: i,
            slash,
            end,
        });
    }
    None
}

/// # Safety
/// Output must point to writable text storage; bytes must reference length readable bytes disjoint from output.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_clean_card_text(
    output: *mut Text,
    bytes: *const c_char,
    length: usize,
) -> bool {
    if output.is_null() || bytes.is_null() {
        return false;
    }
    // SAFETY: the native renderer lends an exclusive uninitialized text
    // buffer. Its integer array and length both admit all-zero values.
    unsafe { core::ptr::write_bytes(output, 0, 1) };
    // SAFETY: the caller supplies length readable bytes and guarantees no overlap with the text buffer.
    let bytes = unsafe { slice::from_raw_parts(bytes.cast::<u8>(), length) };
    // SAFETY: all output fields are initialized and clean borrows the disjoint input only during parsing.
    unsafe { (*output).clean(bytes) }
}

/// # Safety
/// Text must be readable for length elements; output must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_next_fraction(
    text: *const u32,
    length: usize,
    start: usize,
    output: *mut Fraction,
) -> bool {
    if text.is_null() || output.is_null() {
        return false;
    }
    // SAFETY: text points to length aligned code points, read only until fraction returns.
    let Some(fraction) = fraction(unsafe { slice::from_raw_parts(text, length) }, start) else {
        return false;
    };
    // SAFETY: the parsed indices are owned values and the output slot need not be initialized.
    unsafe { output.write(fraction) };
    true
}
