//! Serialize a complete review transaction in the existing Anki wire format.
use crate::{
    collection::Card,
    fsrs::Memory,
    scheduler::{self, Config, Time},
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};

pub(crate) type RawJson = *mut c_void;
const MAX_SAFE_INTEGER: i64 = 9007199254740991;

unsafe extern "C" {
    fn cJSON_CreateObject() -> RawJson;
    pub(crate) fn cJSON_CreateArray() -> RawJson;
    fn cJSON_CreateNumber(value: f64) -> RawJson;
    pub(crate) fn cJSON_CreateString(value: *const c_char) -> RawJson;
    pub(crate) fn cJSON_Parse(value: *const c_char) -> RawJson;
    pub(crate) fn cJSON_Delete(value: RawJson);
    pub(crate) fn cJSON_GetObjectItemCaseSensitive(object: RawJson, key: *const c_char) -> RawJson;
    pub(crate) fn cJSON_GetArrayItem(array: RawJson, index: c_int) -> RawJson;
    pub(crate) fn cJSON_GetArraySize(array: RawJson) -> c_int;
    pub(crate) fn cJSON_GetNumberValue(value: RawJson) -> f64;
    pub(crate) fn cJSON_GetStringValue(value: RawJson) -> *const c_char;
    pub(crate) fn cJSON_IsNumber(value: RawJson) -> c_int;
    pub(crate) fn cJSON_IsArray(value: RawJson) -> c_int;
    pub(crate) fn cJSON_IsObject(value: RawJson) -> c_int;
    fn cJSON_IsString(value: RawJson) -> c_int;
    fn cJSON_ReplaceItemInObjectCaseSensitive(
        object: RawJson,
        key: *const c_char,
        item: RawJson,
    ) -> c_int;
    fn cJSON_AddItemToObject(object: RawJson, key: *const c_char, item: RawJson) -> c_int;
    fn cJSON_AddItemToArray(array: RawJson, item: RawJson) -> c_int;
    fn cJSON_AddBoolToObject(object: RawJson, key: *const c_char, value: c_int) -> RawJson;
    pub(crate) fn cJSON_DeleteItemFromObjectCaseSensitive(object: RawJson, key: *const c_char);
    pub(crate) fn cJSON_PrintUnformatted(value: RawJson) -> *mut c_char;
    pub(crate) fn cJSON_free(value: *mut c_void);
    fn malloc(size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
    fn roundf(value: f32) -> f32;
}

mod json;
pub(crate) use json::{Json, Printed, get, integer, item, number, numeric_value};

fn number_array(values: &[f64]) -> Option<Json> {
    let array = Json::array()?;
    for &value in values {
        array.push(Json::number(value)?)?;
    }
    Some(array)
}

fn round(value: f32) -> f32 {
    // SAFETY: roundf takes a scalar by value and has no memory preconditions.
    unsafe { roundf(value) }
}

/// # Safety
/// Record must be a cJSON object and card must be initialized. The data field
/// is owned by the C allocator and replaced only after validation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_record_apply(record: RawJson, card: *mut Card) -> bool {
    // SAFETY: A non-null card is initialized and lent exclusively for application.
    let Some(card) = (unsafe { card.as_mut() }) else {
        return false;
    };
    let row = get(record, c"card");
    // SAFETY: The card node belongs to the live record. cJSON rejects missing arrays.
    if unsafe { cJSON_IsArray(row) } == 0 || unsafe { cJSON_GetArraySize(row) } != 18 {
        return false;
    }
    let mut values = [0i64; 17];
    for (index, value) in values.iter_mut().enumerate() {
        let Some(entry) = integer(row, index as c_int) else {
            return false;
        };
        *value = entry;
    }
    if values[0] != card.id || values[1] != card.note_id || values[2] != card.deck_id {
        return false;
    }
    let data = item(row, 17);
    // SAFETY: Index 17 belongs to the validated row. A non-string is rejected before access.
    if unsafe { cJSON_IsString(data) } == 0 {
        return false;
    }
    // SAFETY: The node's string storage remains owned by the record until the copy finishes.
    let data = unsafe { cJSON_GetStringValue(data) };
    if data.is_null() {
        return false;
    }
    // SAFETY: cJSON guarantees a terminated string on successful retrieval.
    let bytes = unsafe { CStr::from_ptr(data) }.to_bytes_with_nul();
    // SAFETY: The slice length includes the terminator. Allocation failure is checked below.
    let copy: *mut c_char = unsafe { malloc(bytes.len()) }.cast();
    if copy.is_null() {
        return false;
    }
    // SAFETY: The fresh allocation cannot overlap data and the card owns its prior C buffer.
    unsafe {
        ptr::copy_nonoverlapping(data, copy, bytes.len());
        free(card.data.cast());
    }
    card.data = copy;
    card.modified = values[4];
    card.usn = values[5] as c_int;
    card.kind = values[6] as c_int;
    card.queue = values[7] as c_int;
    card.due = values[8] as c_int;
    card.interval = values[9] as c_int;
    card.factor = values[10] as c_int;
    card.reps = values[11] as c_int;
    card.lapses = values[12] as c_int;
    card.remaining = values[13] as c_int;
    card.original_due = values[14] as c_int;
    card.original_deck_id = values[15];
    card.flags = values[16] as c_int;
    true
}

mod encode;
pub use encode::Grade;
pub(crate) use encode::record;
