//! Schema-11 wire representation of an Anki deck.
use crate::{
    deck_config::{Statement, field, fields, reader},
    protobuf::{Field, proto_float},
    review_record::{
        Json, RawJson, cJSON_CreateString, cJSON_IsObject, item, numeric_value as value,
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
    // SAFETY: the key is terminated. Successful replacement transfers this fresh node to the parent.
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
        // SAFETY: the constructor receives the boolean as a C int and returns an independent node.
        Json::new(unsafe { cJSON_CreateBool(c_int::from(value)) })?,
    )
}
mod strings;
use strings::{deck_name, string};
fn count(obj: &Json, key: &CStr, day: u32, value: i32) -> Option<()> {
    let array = Json::array()?;
    array.push(Json::number(day as f64)?)?;
    array.push(Json::number(value as f64)?)?;
    replace(obj, key, array)
}
fn bytes(field: &Field) -> &[u8] {
    // SAFETY: callers select wire type two within the bounded protobuf callback and consume it there.
    unsafe { slice::from_raw_parts(field.bytes, field.length) }
}
unsafe fn deck(db: *mut c_void, deck_id: i64) -> Option<Json> {
    // SAFETY: the open snapshot outlives the deck query and its copied id binding.
    let mut stmt = unsafe {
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
    // SAFETY: the row projects common at index three. The JSON owns the decoded values.
    let json = common(unsafe { stmt.blob(3) })?;
    // SAFETY: kind is the fifth projected column. normal consumes it before the name lookup.
    normal(&json, unsafe { stmt.blob(4) })?;
    // SAFETY: the current row starts with the deck name. Earlier blob borrows have ended.
    let name = unsafe { sqlite3_column_text(stmt.0, 0) };
    if name.is_null() {
        return None;
    }
    // SAFETY: the non-null name stays terminated and valid until the next step or conversion.
    let bytes = unsafe { CStr::from_ptr(name) }.to_bytes();
    deck_name(&json, bytes)?;
    number(&json, c"id", deck_id as f64)?;
    // SAFETY: column one contains modification seconds in this same SQLITE_ROW.
    number(&json, c"mod", unsafe { sqlite3_column_int64(stmt.0, 1) }
        as f64)?;
    // SAFETY: the third column is the sync number and the statement has not advanced.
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
    // SAFETY: the caller lends the database until all deck data has been copied into JSON.
    unsafe { deck(db, deck_id) }.map_or(ptr::null_mut(), Json::into_raw)
}
#[derive(Clone, Copy)]
pub(crate) struct ReviewDelta {
    pub(crate) day: u32,
    pub(crate) new_delta: u32,
    pub(crate) review_delta: u32,
    pub(crate) milliseconds: u32,
    pub(crate) mtime: i64,
}
fn add_review(deck: &Json, change: ReviewDelta) -> Option<()> {
    let date = value(item(deck.get(c"timeToday"), 0))?;
    if date > change.day as f64 {
        return Some(());
    }
    for (key, delta) in [
        (c"newToday", change.new_delta),
        (c"revToday", change.review_delta),
        (c"lrnToday", 0),
        (c"timeToday", change.milliseconds),
    ] {
        let entry = deck.get(key);
        let date = value(item(entry, 0))?;
        let old = value(item(entry, 1))?;
        let amount = if date == change.day as f64 { old } else { 0. } + delta as f64;
        if amount < i32::MIN as f64 || amount > i32::MAX as f64 {
            return None;
        }
        count(deck, key, change.day, amount as i32)?;
    }
    let modified = value(deck.get(c"mod"))?.max(change.mtime as f64);
    number(deck, c"mod", modified)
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
    add_review(
        &deck,
        ReviewDelta {
            day,
            new_delta,
            review_delta,
            milliseconds,
            mtime,
        },
    )
    .is_some()
}

mod metadata;
use metadata::{common, normal};
