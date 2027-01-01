use super::{
    BAD, CStr, HISTORY, Json, MALFORMED, MODES, Preset, ROUTES, RawJson, SCAN, SHADES, STRENGTH,
    WEAK, WRONG_FORMAT, WRONG_MODE, c_char, c_int, cJSON_GetStringValue, cJSON_IsNull,
    cJSON_IsObject, valid_name, valid, gray_valid, item,
};

use super::members::{
    as_int, boolean, member, member_array, member_choice, member_int, member_object,
};

fn doses(settings: RawJson, g: &mut [u8; 38]) -> Result<(), u32> {
    let doses = member_object(settings, c"doses")?;
    for (from, &shade) in SHADES.iter().enumerate() {
        let row = member_array(doses, shade)?;
        for to in 0..4 {
            g[2 + from * 4 + to] = as_int(item(row, to as c_int), 0, 255)? as u8;
        }
    }
    Ok(())
}
fn hold_mask(settings: RawJson) -> Result<u16, u32> {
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
    Ok(holds)
}
fn read_routes(settings: RawJson, g: &mut [u8; 38]) -> Result<(), u32> {
    let routes = member_object(settings, c"routes")?;
    for i in 0..6 {
        let route = member_object(routes, ROUTES[i])?;
        g[26 + i] = member_int(route, c"return", -128, 127)? as i8 as u8;
        let percent = member(route, c"reverse_percent")?;
        // SAFETY: The array member belongs to the retained root and the null predicate accepts missing entries.
        if unsafe { cJSON_IsNull(percent) } == 0 {
            g[32 + i] = as_int(percent, 1, 255)? as u8;
        }
    }
    Ok(())
}

fn decode_gray(settings: RawJson) -> Result<[u8; 38], u32> {
    let mut g = [0; 38];
    g[0] = 3;
    g[1] = 1;
    doses(settings, &mut g)?;
    let number = member_int(settings, c"retarget_percent", 0, 255)?;
    if !(50..=150).contains(&number) || (number - 50) % 25 != 0 {
        return Err(BAD);
    }
    g[18] = ((number - 50) / 25) as u8;
    g[19] = member_choice(settings, c"scan_policy", &SCAN)? as u8;
    g[20] = member_choice(settings, c"strength", &STRENGTH)? as u8;
    g[21] = u8::from(boolean(member(settings, c"pair_hold")?)?);
    let holds = hold_mask(settings)?;
    g[22..24].copy_from_slice(&holds.to_le_bytes());
    g[24] = member_choice(settings, c"history", &HISTORY)? as u8;
    g[25] = member_choice(settings, c"weak_white_to_light", &WEAK)? as u8;
    read_routes(settings, &mut g)?;
    if gray_valid(&g) { Ok(g) } else { Err(BAD) }
}

fn check_format(root: &Json, mode: u32) -> Result<(), u32> {
    // SAFETY: The owning Json guard retains the root throughout format validation.
    if unsafe { cJSON_IsObject(root.0) } == 0 {
        return Err(MALFORMED);
    }
    // SAFETY: The checked member borrows its string storage from the live JSON tree.
    let format = unsafe { cJSON_GetStringValue(member(root.0, c"format")?) };
    // SAFETY: A non-null cJSON string is terminated and remains owned by root.
    if format.is_null() || unsafe { CStr::from_ptr(format) } != c"inkboy-preset-v1" {
        return Err(WRONG_FORMAT);
    }
    if member_choice(root.0, c"mode", &MODES)? != mode as usize {
        return Err(WRONG_MODE);
    }
    Ok(())
}

pub(super) fn decode(root: &Json, mode: u32) -> Result<Preset, u32> {
    check_format(root, mode)?;
    // SAFETY: The member belongs to the retained tree and the getter returns null for non-string values.
    let raw = unsafe { cJSON_GetStringValue(member(root.0, c"name")?) };
    if raw.is_null() {
        return Err(BAD);
    }
    // SAFETY: The non-null string is terminated and the root outlives the copy.
    let name = unsafe { CStr::from_ptr(raw) }.to_bytes();
    if !valid_name(name) {
        return Err(BAD);
    }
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
    if valid(&preset) {
        Ok(preset)
    } else {
        Err(BAD)
    }
}
