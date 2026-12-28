pub(super) fn utf8(bytes: &mut &[u8]) -> u32 {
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

fn numeric_entity(numeric: &[u8]) -> Option<u32> {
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
    Some(value)
}

pub(super) fn entity(bytes: &mut &[u8]) -> Option<u32> {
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
        numeric if numeric.len() > 1 && numeric[0] == b'#' => numeric_entity(numeric)?,
        _ => return None,
    };
    *bytes = &bytes[stop + 1..];
    Some(code)
}
