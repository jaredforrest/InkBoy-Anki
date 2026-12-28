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

pub(crate) struct Json(pub(crate) RawJson);
impl Json {
    pub(crate) fn new(raw: RawJson) -> Option<Self> {
        if raw.is_null() { None } else { Some(Self(raw)) }
    }
    pub(crate) fn object() -> Option<Self> {
        Self::new(unsafe { cJSON_CreateObject() })
    }
    pub(crate) fn array() -> Option<Self> {
        Self::new(unsafe { cJSON_CreateArray() })
    }
    pub(crate) fn number(value: f64) -> Option<Self> {
        Self::new(unsafe { cJSON_CreateNumber(value) })
    }
    pub(crate) fn get(&self, key: &CStr) -> RawJson {
        unsafe { cJSON_GetObjectItemCaseSensitive(self.0, key.as_ptr()) }
    }
    pub(crate) fn add(&self, key: &CStr, item: Self) -> Option<()> {
        if unsafe { cJSON_AddItemToObject(self.0, key.as_ptr(), item.0) } == 0 {
            return None;
        }
        core::mem::forget(item);
        Some(())
    }
    pub(crate) fn push(&self, item: Self) -> Option<()> {
        if unsafe { cJSON_AddItemToArray(self.0, item.0) } == 0 {
            return None;
        }
        core::mem::forget(item);
        Some(())
    }
    pub(crate) fn set_number(&self, key: &CStr, value: f64) -> Option<()> {
        let item = Self::number(value)?;
        if self.get(key).is_null() {
            return self.add(key, item);
        }
        if unsafe { cJSON_ReplaceItemInObjectCaseSensitive(self.0, key.as_ptr(), item.0) } == 0 {
            return None;
        }
        core::mem::forget(item);
        Some(())
    }
    pub(crate) fn into_raw(self) -> RawJson {
        let raw = self.0;
        core::mem::forget(self);
        raw
    }
}
impl Drop for Json {
    fn drop(&mut self) {
        unsafe { cJSON_Delete(self.0) };
    }
}
struct Printed(*mut c_char);
impl Drop for Printed {
    fn drop(&mut self) {
        unsafe { cJSON_free(self.0.cast()) };
    }
}

fn number_array(values: &[f64]) -> Option<Json> {
    let array = Json::array()?;
    for &value in values {
        array.push(Json::number(value)?)?;
    }
    Some(array)
}

fn round(value: f32) -> f32 {
    unsafe { roundf(value) }
}

/// # Safety
/// Record must be a cJSON object and card must be initialized. The data field
/// is owned by the C allocator and replaced only after validation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_record_apply(record: RawJson, card: *mut Card) -> bool {
    let Some(card) = (unsafe { card.as_mut() }) else {
        return false;
    };
    let row = unsafe { cJSON_GetObjectItemCaseSensitive(record, c"card".as_ptr()) };
    if unsafe { cJSON_IsArray(row) } == 0 || unsafe { cJSON_GetArraySize(row) } != 18 {
        return false;
    }
    let mut values = [0i64; 17];
    for (index, value) in values.iter_mut().enumerate() {
        let item = unsafe { cJSON_GetArrayItem(row, index as c_int) };
        if unsafe { cJSON_IsNumber(item) } == 0 {
            return false;
        }
        let number = unsafe { cJSON_GetNumberValue(item) };
        if !number.is_finite()
            || number.abs() > MAX_SAFE_INTEGER as f64
            || (number as i64) as f64 != number
        {
            return false;
        }
        *value = number as i64;
    }
    if values[0] != card.id || values[1] != card.note_id || values[2] != card.deck_id {
        return false;
    }
    let data = unsafe { cJSON_GetArrayItem(row, 17) };
    if unsafe { cJSON_IsString(data) } == 0 {
        return false;
    }
    let data = unsafe { cJSON_GetStringValue(data) };
    if data.is_null() {
        return false;
    }
    let bytes = unsafe { CStr::from_ptr(data) }.to_bytes_with_nul();
    let copy: *mut c_char = unsafe { malloc(bytes.len()) }.cast();
    if copy.is_null() {
        return false;
    }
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
pub use encode::anki_review_record;
