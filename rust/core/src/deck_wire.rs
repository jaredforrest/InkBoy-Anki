//! Schema-11 wire representation of an Anki deck.
use crate::{
    deck_config::{Statement, field, fields, reader},
    protobuf::{Field, proto_float},
    review_record::{
        Json, RawJson, cJSON_CreateString, cJSON_GetArrayItem, cJSON_GetNumberValue,
        cJSON_IsNumber, cJSON_IsObject,
    },
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    mem::ManuallyDrop,
    ptr, slice,
};

unsafe extern "C" {
    fn cJSON_ParseWithLength(bytes: *const c_char, length: usize) -> RawJson;
    fn cJSON_CreateBool(value: c_int) -> RawJson;
    fn cJSON_CreateNull() -> RawJson;
    fn cJSON_ReplaceItemInObjectCaseSensitive(
        object: RawJson,
        key: *const c_char,
        item: RawJson,
    ) -> c_int;
    fn sqlite3_column_text(stmt: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_column_int(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut c_void, column: c_int) -> i64;
    fn malloc(size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
}
fn replace(obj: &Json, key: &CStr, item: Json) -> Option<()> {
    if obj.get(key).is_null() {
        return obj.add(key, item);
    }
    if unsafe { cJSON_ReplaceItemInObjectCaseSensitive(obj.0, key.as_ptr(), item.0) } == 0 {
        return None;
    }
    core::mem::forget(item);
    Some(())
}
fn number(obj: &Json, key: &CStr, value: f64) -> Option<()> {
    replace(obj, key, Json::number(value)?)
}
fn boolean(obj: &Json, key: &CStr, value: bool) -> Option<()> {
    replace(
        obj,
        key,
        Json::new(unsafe { cJSON_CreateBool(c_int::from(value)) })?,
    )
}
fn string(obj: &Json, key: &CStr, bytes: &[u8]) -> Option<()> {
    let buffer = unsafe { malloc(bytes.len() + 1) }.cast::<u8>();
    if buffer.is_null() {
        return None;
    }
    let value = unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, bytes.len());
        buffer.add(bytes.len()).write(0);
        let value = Json::new(cJSON_CreateString(buffer.cast()));
        free(buffer.cast());
        value
    }?;
    replace(obj, key, value)
}
fn count(obj: &Json, key: &CStr, day: u32, value: i32) -> Option<()> {
    let array = Json::array()?;
    array.push(Json::number(day as f64)?)?;
    array.push(Json::number(value as f64)?)?;
    replace(obj, key, array)
}
fn bytes(field: &Field) -> &[u8] {
    unsafe { slice::from_raw_parts(field.bytes, field.length) }
}
fn common(blob: &[u8]) -> Option<Json> {
    let mut obj = Json::object()?;
    let (mut day, mut studied, mut collapsed, mut browser) = (0, [0i32; 4], false, false);
    fields(blob, |f| {
        if f.field == 255 && f.wire == 2 {
            let other = Json::new(unsafe { cJSON_ParseWithLength(f.bytes.cast(), f.length) })?;
            if unsafe { cJSON_IsObject(other.0) } == 0 {
                return None;
            }
            obj = other;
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
fn normal(obj: &Json, blob: &[u8]) -> Option<()> {
    if blob.is_empty() {
        return None;
    }
    let mut r = reader(blob);
    let mut normal = field();
    let mut next = field();
    if unsafe { r.next(&mut normal) } != 1
        || normal.field != 1
        || normal.wire != 2
        || unsafe { r.next(&mut next) } != 0
    {
        return None;
    }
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
        replace(obj, key, Json::new(unsafe { cJSON_CreateNull() })?)?;
    }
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
            2 | 3 | 6 | 7 => {
                if f.wire != 0 {
                    return None;
                }
                let key = match f.field {
                    2 => c"extendNew",
                    3 => c"extendRev",
                    6 => c"reviewLimit",
                    _ => c"newLimit",
                };
                number(obj, key, (f.integer as u32) as f64)?;
            }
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
                if !unsafe { proto_float(f, &mut value) } {
                    return None;
                }
                number(obj, c"desiredRetention", ((value * 100.) as u32) as f64)?;
            }
            _ => (),
        }
        Some(())
    })?;
    has_config.then_some(())
}
unsafe fn deck(db: *mut c_void, deck_id: i64) -> Option<Json> {
    let stmt = unsafe {
        Statement::prepare(
            db,
            c"select name,mtime_secs,usn,common,kind from decks where id=?",
            Some(deck_id),
        )
    }
    .ok()?;
    if stmt.step() != 100 {
        return None;
    }
    let json = common(stmt.blob(3))?;
    normal(&json, stmt.blob(4))?;
    let name = unsafe { sqlite3_column_text(stmt.0, 0) };
    if name.is_null() {
        return None;
    }
    let bytes = unsafe { CStr::from_ptr(name) }.to_bytes();
    let human = unsafe { malloc(bytes.len().checked_mul(2)?.checked_add(1)?) }.cast::<u8>();
    if human.is_null() {
        return None;
    }
    let mut used = 0;
    for &b in bytes {
        unsafe {
            if b == 31 {
                human.add(used).write(b':');
                used += 1;
                human.add(used).write(b':');
            } else {
                human.add(used).write(b);
            }
        }
        used += 1;
    }
    unsafe {
        human.add(used).write(0);
    }
    let item = Json::new(unsafe { cJSON_CreateString(human.cast()) });
    unsafe {
        free(human.cast());
    }
    replace(&json, c"name", item?)?;
    number(&json, c"id", deck_id as f64)?;
    number(&json, c"mod", unsafe { sqlite3_column_int64(stmt.0, 1) }
        as f64)?;
    number(&json, c"usn", unsafe { sqlite3_column_int(stmt.0, 2) }
        as f64)?;
    Some(json)
}
/// # Safety
/// DB must be an open SQLite database.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_deck_wire(db: *mut c_void, deck_id: i64) -> RawJson {
    if db.is_null() {
        return ptr::null_mut();
    }
    unsafe { deck(db, deck_id) }.map_or(ptr::null_mut(), Json::into_raw)
}
fn value(raw: RawJson) -> Option<f64> {
    (unsafe { cJSON_IsNumber(raw) } != 0).then(|| unsafe { cJSON_GetNumberValue(raw) })
}
fn add_review(
    deck: &Json,
    day: u32,
    new_delta: u32,
    review_delta: u32,
    milliseconds: u32,
    mtime: i64,
) -> Option<()> {
    let date = value(unsafe { cJSON_GetArrayItem(deck.get(c"timeToday"), 0) })?;
    if date > day as f64 {
        return Some(());
    }
    for (key, delta) in [c"newToday", c"revToday", c"lrnToday", c"timeToday"]
        .into_iter()
        .zip([new_delta, review_delta, 0, milliseconds])
    {
        let entry = deck.get(key);
        let date = value(unsafe { cJSON_GetArrayItem(entry, 0) })?;
        let old = value(unsafe { cJSON_GetArrayItem(entry, 1) })?;
        let amount = if date == day as f64 { old } else { 0. } + delta as f64;
        if amount < i32::MIN as f64 || amount > i32::MAX as f64 {
            return None;
        }
        count(deck, key, day, amount as i32)?;
    }
    number(deck, c"mod", value(deck.get(c"mod"))?.max(mtime as f64))
}
/// # Safety
/// Deck must be a valid mutable cJSON object owned by the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_deck_add_review(
    deck: RawJson,
    day: u32,
    new_delta: u32,
    review_delta: u32,
    milliseconds: u32,
    mtime: i64,
) -> bool {
    if deck.is_null() {
        return false;
    }
    let deck = ManuallyDrop::new(Json(deck));
    add_review(&deck, day, new_delta, review_delta, milliseconds, mtime).is_some()
}
