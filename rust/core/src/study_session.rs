//! Offline study session, including pending reviews and durable grading.
use crate::{
    card_layout::inkboy_card_supported_layout,
    collection::{Card, anki_card_clear, anki_collection_card, anki_collection_open},
    deck_config::{DeckConfig, Statement, anki_deck_config_read},
    fsrs::{self, Memory},
    journal::{self, State},
    review_record::{
        Json, RawJson, anki_record_apply, anki_review_record, cJSON_Delete,
        cJSON_DeleteItemFromObjectCaseSensitive, cJSON_GetArrayItem, cJSON_GetArraySize,
        cJSON_GetNumberValue, cJSON_GetObjectItemCaseSensitive, cJSON_IsArray, cJSON_IsNumber,
        cJSON_IsObject, cJSON_Parse, cJSON_PrintUnformatted, cJSON_free,
    },
    scheduler::{Config, Time},
    study_time::anki_study_time,
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    mem::{ManuallyDrop, MaybeUninit},
    ptr,
};

#[repr(C)]
pub struct Session {
    db: *mut c_void,
    pending: RawJson,
    time: Time,
    offset_minutes_west: c_int,
}
crate::target_abi::layout!(Session, ANKI_STUDY_SESSION_T_SIZE, ANKI_STUDY_SESSION_T_ALIGN,
    db => ANKI_STUDY_SESSION_T_db,
    pending => ANKI_STUDY_SESSION_T_pending,
    time => ANKI_STUDY_SESSION_T_time,
    offset_minutes_west => ANKI_STUDY_SESSION_T_offset_minutes_west,
);
#[repr(C)]
struct Node {
    next: *mut Node,
    previous: *mut Node,
    child: *mut Node,
}
#[cfg(target_arch = "xtensa")]
const _: () = {
    use crate::target_abi::sdk;
    assert!(core::mem::offset_of!(Node, next) == sdk::CJSON_next);
    assert!(core::mem::offset_of!(Node, previous) == sdk::CJSON_prev);
    assert!(core::mem::offset_of!(Node, child) == sdk::CJSON_child);
};

pub(crate) struct Entries(*mut Node);
impl Entries {
    pub(crate) unsafe fn new(array: RawJson) -> Self {
        if array.is_null() {
            Self(ptr::null_mut())
        } else {
            Self(unsafe { (*array.cast::<Node>()).child })
        }
    }
}
impl Iterator for Entries {
    type Item = RawJson;
    fn next(&mut self) -> Option<RawJson> {
        if self.0.is_null() {
            return None;
        }
        let raw = self.0;
        self.0 = unsafe { (*raw).next };
        Some(raw.cast())
    }
}

unsafe extern "C" {
    fn cJSON_ParseWithLength(bytes: *const c_char, length: usize) -> RawJson;
    fn sqlite3_exec(
        db: *mut c_void,
        sql: *const c_char,
        callback: Option<
            unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int,
        >,
        context: *mut c_void,
        error: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut c_void,
        index: c_int,
        text: *const c_char,
        length: c_int,
        destructor: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn sqlite3_column_int(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut c_void, column: c_int) -> i64;
    fn free(memory: *mut c_void);
    fn powf(x: f32, y: f32) -> f32;
    fn expf(x: f32) -> f32;
    fn expm1f(x: f32) -> f32;
}

pub(crate) fn number(raw: RawJson) -> Option<i64> {
    if unsafe { cJSON_IsNumber(raw) } == 0 {
        return None;
    }
    let value = unsafe { cJSON_GetNumberValue(raw) };
    if !value.is_finite() || value.abs() > 9007199254740991.0 || (value as i64) as f64 != value {
        None
    } else {
        Some(value as i64)
    }
}
pub(crate) fn get(raw: RawJson, key: &CStr) -> RawJson {
    unsafe { cJSON_GetObjectItemCaseSensitive(raw, key.as_ptr()) }
}
pub(crate) fn item(raw: RawJson, index: c_int) -> RawJson {
    unsafe { cJSON_GetArrayItem(raw, index) }
}
pub(crate) fn integer(raw: RawJson, index: c_int) -> Option<i64> {
    number(item(raw, index))
}
fn pending(session: &Session) -> ManuallyDrop<Json> {
    ManuallyDrop::new(Json(session.pending))
}

mod lifecycle;
pub use lifecycle::{anki_study_close, anki_study_open};
mod selection;
pub use selection::anki_study_next;
mod memory;
use memory::recover_memory;
mod grading;
pub use grading::anki_study_grade;
#[cfg(all(feature = "app", target_arch = "xtensa"))]
mod reviewer;
#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub(crate) use reviewer::{ReviewCard, ReviewSession};
