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

unsafe fn record(
    card: &Card,
    config: &Config,
    time: &Time,
    review_id: i64,
    rating: u32,
    elapsed_ms: u32,
) -> Option<Json> {
    if !(1..=MAX_SAFE_INTEGER).contains(&review_id)
        || !(1..=MAX_SAFE_INTEGER).contains(&card.id)
        || card.original_deck_id != 0
        || card.original_due != 0
        || elapsed_ms > i32::MAX as u32
    {
        return None;
    }
    let data = if card.data.is_null() || unsafe { *card.data } == 0 {
        Json::object()?
    } else {
        Json::new(unsafe { cJSON_Parse(card.data) })?
    };
    if unsafe { cJSON_IsObject(data.0) } == 0 {
        return None;
    }
    let stability = data.get(c"s");
    let difficulty = data.get(c"d");
    let has_stability = unsafe { cJSON_IsNumber(stability) } != 0;
    let has_difficulty = unsafe { cJSON_IsNumber(difficulty) } != 0;
    let old = scheduler::Card {
        kind: card.kind,
        queue: card.queue,
        due: i64::from(card.due),
        interval: card.interval as u32,
        ease: card.factor as u32,
        reps: card.reps as u32,
        lapses: card.lapses as u32,
        remaining: card.remaining as u32,
        has_memory: has_stability && has_difficulty,
        memory: Memory {
            stability: if has_stability {
                (unsafe { cJSON_GetNumberValue(stability) }) as f32
            } else {
                0.0
            },
            difficulty: if has_difficulty {
                (unsafe { cJSON_GetNumberValue(difficulty) }) as f32
            } else {
                0.0
            },
        },
    };
    let review = scheduler::review(config, &old, time, rating)?;
    if card.kind == 0 {
        data.set_number(c"pos", f64::from(card.due))?;
    }
    if config.fsrs_enabled {
        data.set_number(
            c"s",
            (round(review.card.memory.stability * 10000.0) / 10000.0) as f64,
        )?;
        data.set_number(
            c"d",
            (round(review.card.memory.difficulty * 1000.0) / 1000.0) as f64,
        )?;
        data.set_number(c"dr", f64::from(config.desired_retention))?;
        data.set_number(c"decay", f64::from(config.weights[20]))?;
    }
    data.set_number(c"lrt", time.now as f64)?;
    if !config.fsrs_enabled {
        for key in [c"s", c"d", c"dr", c"decay"] {
            unsafe { cJSON_DeleteItemFromObjectCaseSensitive(data.0, key.as_ptr()) };
        }
    }
    let serialized = Printed(unsafe { cJSON_PrintUnformatted(data.0) });
    if serialized.0.is_null() {
        return None;
    }
    let row = number_array(&[
        card.id as f64,
        card.note_id as f64,
        card.deck_id as f64,
        card.ordinal as f64,
        time.now as f64,
        -1.0,
        review.card.kind as f64,
        review.card.queue as f64,
        review.card.due as f64,
        review.card.interval as f64,
        review.card.ease as f64,
        review.card.reps as f64,
        review.card.lapses as f64,
        review.card.remaining as f64,
        card.original_due as f64,
        card.original_deck_id as f64,
        card.flags as f64,
    ])?;
    row.push(Json::new(unsafe { cJSON_CreateString(serialized.0) })?)?;
    let record = Json::object()?;
    record.add(c"card", row)?;
    record.add(
        c"revlog",
        number_array(&[
            review_id as f64,
            card.id as f64,
            -1.0,
            rating as f64,
            review.interval as f64,
            review.last_interval as f64,
            review.factor as f64,
            elapsed_ms as f64,
            review.review_kind as f64,
        ])?,
    )?;
    record.set_number(c"day", time.today as f64)?;
    record.set_number(c"new", f64::from(u32::from(card.queue == 0)))?;
    record.set_number(
        c"review",
        f64::from(u32::from(card.queue == 2 || card.queue == 3)),
    )?;
    if unsafe { cJSON_AddBoolToObject(record.0, c"leech".as_ptr(), c_int::from(review.leech)) }
        .is_null()
    {
        return None;
    }
    Some(record)
}

/// # Safety
/// Card, config and time must be valid initialized objects.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_review_record(
    card: *const Card,
    config: *const Config,
    time: *const Time,
    review_id: i64,
    rating: u32,
    elapsed_ms: u32,
) -> RawJson {
    let (Some(card), Some(config), Some(time)) =
        (unsafe { (card.as_ref(), config.as_ref(), time.as_ref()) })
    else {
        return ptr::null_mut();
    };
    unsafe { record(card, config, time, review_id, rating, elapsed_ms) }
        .map_or(ptr::null_mut(), Json::into_raw)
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
