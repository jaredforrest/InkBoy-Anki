//! Canonical JSON for the versioned per-mode display presets.
use crate::{
    display_preset::{Preset, display_preset_name_valid, display_preset_valid},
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
    if !unsafe { display_preset_valid(preset) } {
        return None;
    }
    let mut writer = Writer { buf, used: 0 };
    let name = unsafe { CStr::from_ptr(preset.name.as_ptr()) };
    write!(writer,"{{\n  \"format\": \"inkboy-preset-v1\",\n  \"mode\": \"{}\",\n  \"name\": \"{}\",\n  \"settings\": ",text(MODES[preset.mode as usize]),text(name)).ok()?;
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
/// Preset initialized, JSON writable for size bytes; length may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_json_encode(
    preset: *const Preset,
    json: *mut u8,
    size: usize,
    length: *mut usize,
) -> bool {
    let Some(preset) = (unsafe { preset.as_ref() }) else {
        return false;
    };
    if json.is_null() || size == 0 {
        return false;
    }
    unsafe {
        ptr::write_bytes(json, 0, size);
    }
    let Some(n) = encode(preset, unsafe { slice::from_raw_parts_mut(json, size) }) else {
        return false;
    };
    if !length.is_null() {
        unsafe {
            length.write(n);
        }
    }
    true
}
fn nesting(bytes: &[u8]) -> bool {
    let (mut depth, mut string, mut escape) = (0, false, false);
    for &b in bytes {
        if string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                string = false;
            }
        } else if b == b'"' {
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
fn member(object: RawJson, key: &CStr) -> Result<RawJson, u32> {
    let node = get(object, key);
    if node.is_null() {
        Err(MISSING)
    } else {
        Ok(node)
    }
}
fn as_int(node: RawJson, low: i32, high: i32) -> Result<i32, u32> {
    if unsafe { cJSON_IsNumber(node) } == 0 {
        return Err(BAD);
    }
    let value = unsafe { cJSON_GetNumberValue(node) };
    if !value.is_finite()
        || value < low as f64
        || value > high as f64
        || value != (value as i32) as f64
    {
        return Err(BAD);
    }
    Ok(value as i32)
}
fn member_int(object: RawJson, key: &CStr, low: i32, high: i32) -> Result<i32, u32> {
    as_int(member(object, key)?, low, high)
}
fn member_object(object: RawJson, key: &CStr) -> Result<RawJson, u32> {
    let node = member(object, key)?;
    if unsafe { cJSON_IsObject(node) } != 0 {
        Ok(node)
    } else {
        Err(BAD)
    }
}
fn member_choice(object: RawJson, key: &CStr, choices: &[&CStr]) -> Result<usize, u32> {
    let node = member(object, key)?;
    let raw = unsafe { cJSON_GetStringValue(node) };
    if raw.is_null() {
        return Err(BAD);
    }
    let raw = unsafe { CStr::from_ptr(raw) };
    choices.iter().position(|&choice| choice == raw).ok_or(BAD)
}
fn member_array(object: RawJson, key: &CStr) -> Result<RawJson, u32> {
    let node = member(object, key)?;
    if unsafe { cJSON_IsArray(node) } == 0 || unsafe { cJSON_GetArraySize(node) } != 4 {
        Err(BAD)
    } else {
        Ok(node)
    }
}
fn boolean(node: RawJson) -> Result<bool, u32> {
    if unsafe { cJSON_IsBool(node) } == 0 {
        Err(BAD)
    } else {
        Ok(unsafe { cJSON_IsTrue(node) } != 0)
    }
}
fn decode_gray(settings: RawJson) -> Result<[u8; 38], u32> {
    let mut g = [0; 38];
    g[0] = 3;
    g[1] = 1;
    let doses = member_object(settings, c"doses")?;
    for (from, &shade) in SHADES.iter().enumerate() {
        let row = member_array(doses, shade)?;
        for to in 0..4 {
            g[2 + from * 4 + to] = as_int(item(row, to as c_int), 0, 255)? as u8;
        }
    }
    let number = member_int(settings, c"retarget_percent", 0, 255)?;
    if !(50..=150).contains(&number) || (number - 50) % 25 != 0 {
        return Err(BAD);
    }
    g[18] = ((number - 50) / 25) as u8;
    g[19] = member_choice(settings, c"scan_policy", &SCAN)? as u8;
    g[20] = member_choice(settings, c"strength", &STRENGTH)? as u8;
    g[21] = u8::from(boolean(member(settings, c"pair_hold")?)?);
    let mut holds = 0u16;
    let section = member_object(settings, c"holds")?;
    for (from, &shade) in SHADES.iter().enumerate() {
        let row = member_array(section, shade)?;
        for to in 0..4 {
            if boolean(item(row, to as c_int))? {
                holds |= 1 << (from * 4 + to);
            }
        }
    }
    g[22..24].copy_from_slice(&holds.to_le_bytes());
    g[24] = member_choice(settings, c"history", &HISTORY)? as u8;
    g[25] = member_choice(settings, c"weak_white_to_light", &WEAK)? as u8;
    let routes = member_object(settings, c"routes")?;
    for i in 0..6 {
        let route = member_object(routes, ROUTES[i])?;
        g[26 + i] = member_int(route, c"return", -128, 127)? as i8 as u8;
        let percent = member(route, c"reverse_percent")?;
        if unsafe { cJSON_IsNull(percent) } == 0 {
            g[32 + i] = as_int(percent, 1, 255)? as u8;
        }
    }
    if gray_valid(&g) { Ok(g) } else { Err(BAD) }
}
fn decode(root: &Json, mode: u32) -> Result<Preset, u32> {
    if unsafe { cJSON_IsObject(root.0) } == 0 {
        return Err(MALFORMED);
    }
    let format = unsafe { cJSON_GetStringValue(member(root.0, c"format")?) };
    if format.is_null() || unsafe { CStr::from_ptr(format) } != c"inkboy-preset-v1" {
        return Err(WRONG_FORMAT);
    }
    if member_choice(root.0, c"mode", &MODES)? != mode as usize {
        return Err(WRONG_MODE);
    }
    let raw = unsafe { cJSON_GetStringValue(member(root.0, c"name")?) };
    if raw.is_null() || !unsafe { display_preset_name_valid(raw) } {
        return Err(BAD);
    }
    let name = unsafe { CStr::from_ptr(raw) }.to_bytes_with_nul();
    let mut preset = Preset {
        mode,
        name: [0; 21],
        black_pulses: 0,
        white_pulses: 0,
        gray: [0; 38],
    };
    for (i, &b) in name.iter().enumerate() {
        preset.name[i] = b as c_char;
    }
    let settings = member_object(root.0, c"settings")?;
    if mode == 1 {
        preset.gray = decode_gray(settings)?;
    } else {
        preset.black_pulses = member_int(settings, c"black_pulses", 0, 255)? as u8;
        preset.white_pulses = member_int(settings, c"white_pulses", 0, 255)? as u8;
    }
    if unsafe { display_preset_valid(&preset) } {
        Ok(preset)
    } else {
        Err(BAD)
    }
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
    let input = unsafe { slice::from_raw_parts(json.cast::<u8>(), length) };
    if input.contains(&0) || !nesting(input) {
        return MALFORMED;
    }
    let Some(root) =
        Json::new(unsafe { cJSON_ParseWithLengthOpts(json, length + 1, ptr::null_mut(), 1) })
    else {
        return MALFORMED;
    };
    match decode(&root, mode) {
        Ok(value) => {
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
