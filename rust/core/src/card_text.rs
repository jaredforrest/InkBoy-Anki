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
            if first == b'<' {
                if let Some(stop) = bytes.iter().position(|&b| b == b'>') {
                    bytes = &bytes[stop + 1..];
                    space = self.len != 0;
                    continue;
                }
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

fn utf8(bytes: &mut &[u8]) -> u32 {
    let mut code = u32::from(bytes[0]);
    *bytes = &bytes[1..];
    if code < 128 {
        return code;
    }
    let more = match code {
        value if value & 0xe0 == 0xc0 => {
            code &= 31;
            1
        }
        value if value & 0xf0 == 0xe0 => {
            code &= 15;
            2
        }
        value if value & 0xf8 == 0xf0 => {
            code &= 7;
            3
        }
        _ => return u32::from(b'?'),
    };
    for _ in 0..more {
        let Some(&byte) = bytes.first().filter(|byte| **byte & 0xc0 == 0x80) else {
            return u32::from(b'?');
        };
        code = (code << 6) | u32::from(byte & 63);
        *bytes = &bytes[1..];
    }
    if code > 0x10ffff || (0xd800..=0xdfff).contains(&code) {
        u32::from(b'?')
    } else {
        code
    }
}

fn entity(bytes: &mut &[u8]) -> Option<u32> {
    let stop = bytes.iter().position(|&byte| byte == b';')?;
    if stop > 12 {
        return None;
    }
    let code = match &bytes[..stop] {
        b"amp" => 38,
        b"lt" => 60,
        b"gt" => 62,
        b"quot" => 34,
        b"apos" => 39,
        b"nbsp" => 32,
        b"deg" => 176,
        numeric if numeric.len() > 1 && numeric[0] == b'#' => {
            let digits = core::str::from_utf8(&numeric[1..]).ok()?;
            let (digits, radix) = match digits.strip_prefix(['x', 'X']) {
                Some(rest) => (rest, 16),
                None => (digits, 10),
            };
            // Match the legacy strtoul handling of optional leading whitespace and '+'.
            let mut digits = digits
                .trim_start_matches(|c: char| c.is_ascii_whitespace())
                .strip_prefix('+')
                .unwrap_or(digits.trim_start_matches(|c: char| c.is_ascii_whitespace()));
            if radix == 16 {
                digits = digits
                    .strip_prefix("0x")
                    .or_else(|| digits.strip_prefix("0X"))
                    .unwrap_or(digits);
            }
            let value = u32::from_str_radix(digits, radix).ok()?;
            if value == 0 || value > 0x10ffff {
                return None;
            }
            value
        }
        _ => return None,
    };
    *bytes = &bytes[stop + 1..];
    Some(code)
}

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
/// Output must point to writable text storage; bytes must reference length readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_clean_card_text(
    output: *mut Text,
    bytes: *const c_char,
    length: usize,
) -> bool {
    if output.is_null() || bytes.is_null() {
        return false;
    }
    // The native renderer allocates an uninitialized text buffer. Initialize
    // the entire struct before borrowing it as a Rust value.
    unsafe { core::ptr::write_bytes(output, 0, 1) };
    let bytes = unsafe { slice::from_raw_parts(bytes.cast::<u8>(), length) };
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
    let Some(fraction) = fraction(unsafe { slice::from_raw_parts(text, length) }, start) else {
        return false;
    };
    unsafe { output.write(fraction) };
    true
}
