use super::{
    CStr, HISTORY, MODES, Preset, ROUTES, SCAN, SHADES, STRENGTH, WEAK, Write,
    valid, fmt, ptr, slice,
};

struct Writer<'a> {
    buf: &'a mut [u8],
    used: usize,
}
impl Write for Writer<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if text.len() >= self.buf.len().saturating_sub(self.used) {
            return Err(fmt::Error);
        }
        self.buf[self.used..self.used + text.len()].copy_from_slice(text.as_bytes());
        self.used += text.len();
        self.buf[self.used] = 0;
        Ok(())
    }
}
fn text(value: &CStr) -> &str {
    value.to_str().unwrap_or("")
}
fn put_holds(writer: &mut Writer<'_>, g: &[u8; 38]) -> fmt::Result {
    writeln!(writer, "    \"holds\": {{")?;
    let holds = u16::from_le_bytes([g[22], g[23]]);
    for (from, &shade) in SHADES.iter().enumerate() {
        write!(writer, "      \"{}\": [", text(shade))?;
        for to in 0..4 {
            write!(
                writer,
                "{}{}",
                holds & (1 << (from * 4 + to)) != 0,
                if to < 3 { ", " } else { "" }
            )?;
        }
        writeln!(writer, "]{}", if from < 3 { "," } else { "" })?;
    }
    Ok(())
}

fn put_gray(writer: &mut Writer<'_>, g: &[u8; 38]) -> fmt::Result {
    write!(writer, "{{\n    \"doses\": {{\n")?;
    for (from, &shade) in SHADES.iter().enumerate() {
        let i = 2 + from * 4;
        writeln!(
            writer,
            "      \"{}\": [{}, {}, {}, {}]{}",
            text(shade),
            g[i],
            g[i + 1],
            g[i + 2],
            g[i + 3],
            if from < 3 { "," } else { "" }
        )?;
    }
    write!(
        writer,
        "    }},\n    \"retarget_percent\": {},\n",
        50 + 25 * u32::from(g[18])
    )?;
    write!(
        writer,
        "    \"scan_policy\": \"{}\",\n    \"strength\": \"{}\",\n    \"pair_hold\": {},\n",
        text(SCAN[g[19] as usize]),
        text(STRENGTH[g[20] as usize]),
        g[21] != 0
    )?;
    put_holds(writer, g)?;
    write!(
        writer,
        "    }},\n    \"history\": \"{}\",\n    \"weak_white_to_light\": \"{}\",\n    \"routes\": {{\n",
        text(HISTORY[g[24] as usize]),
        text(WEAK[g[25] as usize])
    )?;
    for route in 0..6 {
        write!(
            writer,
            "      \"{}\": {{ \"return\": {}, \"reverse_percent\": ",
            text(ROUTES[route]),
            g[26 + route] as i8
        )?;
        if g[32 + route] != 0 {
            write!(writer, "{}", g[32 + route])?;
        } else {
            write!(writer, "null")?;
        }
        writeln!(writer, " }}{}", if route < 5 { "," } else { "" })?;
    }
    write!(writer, "    }}\n  }}")
}
fn encode(preset: &Preset, buf: &mut [u8]) -> Option<usize> {
    if !valid(preset) {
        return None;
    }
    let mut writer = Writer { buf, used: 0 };
    let bytes = preset.name.map(|byte| byte as u8);
    let name = CStr::from_bytes_until_nul(&bytes).ok()?;
    write!(writer,"{{\n  \"format\": \"inkboy-preset-v1\",\n  \"mode\": \"{}\",\n  \"name\": \"{}\",\n  \
        \"settings\": ",text(MODES[preset.mode as usize]),text(name)).ok()?;
    if preset.mode == 0 {
        write!(
            writer,
            "{{ \"black_pulses\": {}, \"white_pulses\": {} }}",
            preset.black_pulses, preset.white_pulses
        )
        .ok()?;
    } else {
        put_gray(&mut writer, &preset.gray).ok()?;
    }
    write!(writer, "\n}}\n").ok()?;
    Some(writer.used)
}
/// # Safety
/// Preset is initialized and separate from the writable JSON buffer of size bytes.
/// A non-null length must point to a separate writable usize.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_json_encode(
    preset: *const Preset,
    json: *mut u8,
    size: usize,
    length: *mut usize,
) -> bool {
    // SAFETY: The caller keeps an initialized preset alive or supplies null for rejection.
    let Some(preset) = (unsafe { preset.as_ref() }) else {
        return false;
    };
    if json.is_null() || size == 0 {
        return false;
    }
    // SAFETY: The output capacity is writable and separate from the preset being serialized.
    unsafe {
        ptr::write_bytes(json, 0, size);
    }
    // SAFETY: The exclusive output region has now been initialized for all size bytes.
    let Some(n) = encode(preset, unsafe { slice::from_raw_parts_mut(json, size) }) else {
        return false;
    };
    if !length.is_null() {
        // SAFETY: A non-null length slot is writable for one usize after the output borrow ends.
        unsafe {
            length.write(n);
        }
    }
    true
}
