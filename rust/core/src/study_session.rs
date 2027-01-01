//! Offline study session, including pending reviews and durable grading.
use crate::{
    card_layout::inkboy_card_supported_layout,
    collection::{Card, anki_card_clear, anki_collection_card, anki_collection_open},
    deck_config::{DeckConfig, Statement, anki_deck_config_read},
    fsrs::{self, Memory},
    journal::{self, State},
    review_record::{
        Json, RawJson, anki_record_apply, anki_review_record, cJSON_Delete,
        cJSON_DeleteItemFromObjectCaseSensitive, cJSON_GetArraySize, cJSON_IsArray, cJSON_IsNumber,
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
    /// # Safety
    /// The optional cJSON array must outlive traversal without removal or relinking.
    pub(crate) unsafe fn new(array: RawJson) -> Self {
        if array.is_null() {
            Self(ptr::null_mut())
        } else {
            // SAFETY: Node matches the ABI-checked cJSON prefix and the non-null array is live.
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
        // SAFETY: Entries requires the list to remain allocated and unchanged through iteration.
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
    fn sqlite3_column_count(stmt: *mut c_void) -> c_int;
    fn sqlite3_column_int(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut c_void, column: c_int) -> i64;
    fn free(memory: *mut c_void);
}

pub(crate) use crate::review_record::{get, integer, item, number};
fn pending(session: &Session) -> ManuallyDrop<Json> {
    ManuallyDrop::new(Json(session.pending))
}

/// # Safety
/// The caller keeps the SQLite database open while matching the journal row.
/// A missing row returns Some(false), an existing match Some(true), and a conflict None.
pub(crate) unsafe fn stored_revlog(
    db: *mut c_void,
    id: i64,
    expected: impl Fn(c_int) -> Option<i64>,
) -> Option<bool> {
    // SAFETY: The caller retains the database and the review identifier is bound by value.
    let stmt = unsafe { Statement::prepare(db, c"select * from revlog where id=?", Some(id)) }.ok()?;
    match stmt.step() {
        101 => Some(false),
        100 => {
            // SAFETY: The query produced a live row. Reject short schemas before indexing any column.
            if unsafe { sqlite3_column_count(stmt.0) } < 9 {
                return None;
            }
            for column in 0..9 {
                // Sync changes the update sequence number without changing the review itself.
                if column == 2 {
                    continue;
                }
                // SAFETY: The width check covers this index and the statement has not advanced.
                if expected(column)? != unsafe { sqlite3_column_int64(stmt.0, column) } {
                    return None;
                }
            }
            Some(true)
        }
        _ => None,
    }
}

fn card_json(card: &Card, empty: impl FnOnce() -> Option<Json>) -> Option<Json> {
    // SAFETY: Loaded cards own a terminated data string or a null field.
    if card.data.is_null() || unsafe { *card.data } == 0 {
        empty()
    } else {
        // SAFETY: The card retains its terminated data through this non-retaining parse.
        Json::new(unsafe { cJSON_Parse(card.data) })
    }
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
