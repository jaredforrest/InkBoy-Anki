use super::{
    Field, Json, boolean, bytes, cJSON_CreateNull, cJSON_IsObject, cJSON_ParseWithLength, count,
    field, fields, number, proto_float, reader, replace, string,
};

fn other_fields(f: &Field) -> Option<Json> {
    // SAFETY: field 255 is a length-delimited payload bounded by the live SQLite blob.
    let other = Json::new(unsafe { cJSON_ParseWithLength(f.bytes.cast(), f.length) })?;
    // SAFETY: the parsed tree is owned by other until returned or dropped.
    if unsafe { cJSON_IsObject(other.0) } == 0 {
        return None;
    }
    Some(other)
}
pub(super) fn common(blob: &[u8]) -> Option<Json> {
    let mut obj = Json::object()?;
    let (mut day, mut studied, mut collapsed, mut browser) = (0, [0i32; 4], false, false);
    fields(blob, |f| {
        if f.field == 255 && f.wire == 2 {
            obj = other_fields(f)?;
        } else if f.wire == 0 {
            match f.field {
                1 => collapsed = f.integer != 0,
                2 => browser = f.integer != 0,
                3 => day = f.integer as u32,
                4..=7 => studied[(f.field - 4) as usize] = f.integer as i32,
                _ => (),
            }
        }
        Some(())
    })?;
    boolean(&obj, c"collapsed", collapsed)?;
    boolean(&obj, c"browserCollapsed", browser)?;
    for (key, value) in [c"newToday", c"revToday", c"lrnToday", c"timeToday"]
        .into_iter()
        .zip(studied)
    {
        count(&obj, key, day, value)?;
    }
    Some(obj)
}
fn limit(f: &Field) -> Option<Json> {
    if f.wire != 2 {
        return None;
    }
    let (mut limit, mut today) = (0, 0);
    fields(bytes(f), |f| {
        if f.wire == 0 {
            match f.field {
                1 => limit = f.integer as u32,
                2 => today = f.integer as u32,
                _ => (),
            }
        }
        Some(())
    })?;
    let obj = Json::object()?;
    number(&obj, c"limit", limit as f64)?;
    number(&obj, c"today", today as f64)?;
    Some(obj)
}
fn set_limit(obj: &Json, f: &Field) -> Option<()> {
    if f.wire != 0 {
        return None;
    }
    let key = match f.field {
        2 => c"extendNew",
        3 => c"extendRev",
        6 => c"reviewLimit",
        _ => c"newLimit",
    };
    number(obj, key, (f.integer as u32) as f64)
}

fn options(obj: &Json, f: &Field) -> Option<()> {
    match f.field {
        4 => {
            if f.wire != 2 {
                return None;
            }
            string(obj, c"desc", bytes(f))?;
        }
        5 => {
            if f.wire != 0 {
                return None;
            }
            boolean(obj, c"md", f.integer != 0)?;
        }
        8 | 9 => replace(
            obj,
            if f.field == 8 {
                c"reviewLimitToday"
            } else {
                c"newLimitToday"
            },
            limit(f)?,
        )?,
        10 => {
            let mut value = 0.;
            // SAFETY: the live field belongs to this callback and the decoder checks fixed32 before writing value.
            if !unsafe { proto_float(f, &mut value) } {
                return None;
            }
            number(obj, c"desiredRetention", ((value * 100.) as u32) as f64)?;
        }
        _ => (),
    }
    Some(())
}
pub(super) fn normal(obj: &Json, blob: &[u8]) -> Option<()> {
    if blob.is_empty() {
        return None;
    }
    let mut r = reader(blob);
    let mut normal = field();
    let mut next = field();
    // SAFETY: reader points into blob, which remains borrowed throughout decoding.
    if unsafe { r.next(&mut normal) } != 1
        || normal.field != 1
        || normal.wire != 2
        // SAFETY: the first decode left the cursor in bounds. Use separate storage to test for trailing data.
        || unsafe { r.next(&mut next) } != 0
    {
        return None;
    }
    initialize_normal(obj)?;
    let mut has_config = false;
    fields(bytes(&normal), |f| {
        match f.field {
            1 => {
                if f.wire != 0 || f.integer > 9007199254740991 {
                    return None;
                }
                number(obj, c"conf", f.integer as f64)?;
                has_config = true;
            }
            2 | 3 | 6 | 7 => set_limit(obj, f)?,
            _ => options(obj, f)?,
        }
        Some(())
    })?;
    has_config.then_some(())
}

fn initialize_normal(obj: &Json) -> Option<()> {
    for key in [c"dyn", c"extendNew", c"extendRev"] {
        number(obj, key, 0.)?;
    }
    string(obj, c"desc", b"")?;
    boolean(obj, c"md", false)?;
    for key in [
        c"reviewLimit",
        c"newLimit",
        c"reviewLimitToday",
        c"newLimitToday",
        c"desiredRetention",
    ] {
        // SAFETY: each constructor produces a fresh null node for one independent deck key.
        replace(obj, key, Json::new(unsafe { cJSON_CreateNull() })?)?;
    }
    Some(())
}
