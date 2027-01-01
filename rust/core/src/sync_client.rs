//! Direct Anki synchronization with bounded downloads and durable review deduplication.
use crate::{
    collection::{Card, anki_card_clear, anki_collection_card, anki_collection_open},
    deck_config::Statement,
    deck_wire::{anki_deck_wire, update_review_counts},
    journal::{self, State},
    review_record::{
        Json, Printed, RawJson, cJSON_GetArraySize, cJSON_GetStringValue, cJSON_IsArray,
        cJSON_IsObject, cJSON_Parse,
    },
    study_session::{Entries, get, integer, item, number},
    sync_wire::{Transport, anki_send_request},
    target_abi::posix::{ENOENT, F_OK, O_CREAT, O_EXCL, O_WRONLY},
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    mem::{ManuallyDrop, MaybeUninit},
    ptr,
};

const JSON_LIMIT: usize = 1024 * 1024;
const DATABASE_LIMIT: usize = 128 * 1024 * 1024;
const BATCH: usize = 100;
const MAX_REVIEWS: u32 = 256;
#[repr(C)]
pub struct Client {
    pub(crate) transport: Transport,
    pub(crate) key: *const c_char,
    pub(crate) session: *const c_char,
}
crate::target_abi::layout!(Client, ANKI_SYNC_CLIENT_T_SIZE, ANKI_SYNC_CLIENT_T_ALIGN,
    transport => ANKI_SYNC_CLIENT_T_transport,
    key => ANKI_SYNC_CLIENT_T_key,
    session => ANKI_SYNC_CLIENT_T_session,
);

unsafe extern "C" {
    fn cJSON_ParseWithLength(bytes: *const c_char, length: usize) -> RawJson;
    fn cJSON_ParseWithLengthOpts(
        bytes: *const c_char,
        length: usize,
        end: *mut *const c_char,
        require_null: c_int,
    ) -> RawJson;
    fn cJSON_CreateString(value: *const c_char) -> RawJson;
    fn cJSON_CreateBool(value: c_int) -> RawJson;
    fn cJSON_IsTrue(value: RawJson) -> c_int;
    fn cJSON_IsNull(value: RawJson) -> c_int;
    fn cJSON_Duplicate(value: RawJson, recurse: c_int) -> RawJson;
    fn cJSON_ReplaceItemViaPointer(parent: RawJson, old: RawJson, new: RawJson) -> c_int;
    fn cJSON_ReplaceItemInArray(array: RawJson, index: c_int, item: RawJson) -> c_int;
    fn cJSON_ReplaceItemInObjectCaseSensitive(
        object: RawJson,
        key: *const c_char,
        item: RawJson,
    ) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_column_int64(stmt: *mut c_void, column: c_int) -> i64;
    fn sqlite3_column_text(stmt: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_bind_text(
        stmt: *mut c_void,
        index: c_int,
        text: *const c_char,
        length: c_int,
        destructor: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn malloc(size: usize) -> *mut c_void;
    fn realloc(memory: *mut c_void, size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
    fn fdopen(fd: c_int, mode: *const c_char) -> *mut c_void;
    fn fwrite(data: *const c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn fflush(file: *mut c_void) -> c_int;
    fn fclose(file: *mut c_void) -> c_int;
    fn fsync(fd: c_int) -> c_int;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn unlink(path: *const c_char) -> c_int;
    fn rename(from: *const c_char, to: *const c_char) -> c_int;
    fn access(path: *const c_char, mode: c_int) -> c_int;
}

struct Buffer {
    data: *mut u8,
    length: usize,
}
impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: The buffer is null or the most recent allocation returned by realloc.
        unsafe {
            free(self.data.cast());
        }
    }
}
struct Database(*mut c_void);
impl Database {
    unsafe fn open(path: *const c_char) -> Option<Self> {
        let mut db = ptr::null_mut();
        // SAFETY: The caller lends a C path and the local handle is an exclusive out-parameter.
        (unsafe { anki_collection_open(path, &mut db) } == 0).then_some(Self(db))
    }
}
impl Drop for Database {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Only open creates database owners and all dependent statements drop first.
            unsafe {
                sqlite3_close(self.0);
            }
        }
    }
}
struct Pending {
    db: *mut c_void,
    cards: Option<Json>,
    logs: Option<Json>,
    decks: Option<Json>,
    notes: Option<Json>,
    count: u32,
    confirm_only: bool,
}
impl Pending {
    fn new(db: *mut c_void, confirm_only: bool) -> Option<Self> {
        let mut p = Self {
            db,
            cards: None,
            logs: None,
            decks: None,
            notes: None,
            count: 0,
            confirm_only,
        };
        if !confirm_only {
            p.cards = Some(Json::array()?);
            p.logs = Some(Json::array()?);
            p.decks = Some(Json::array()?);
            p.notes = Some(Json::array()?);
        }
        Some(p)
    }
}
fn find_row(rows: RawJson, id: i64, deck: bool) -> RawJson {
    // SAFETY: The containing batch remains allocated during this read-only traversal.
    unsafe { Entries::new(rows) }
        .find(|&row| {
            if deck {
                number(get(row, c"id")) == Some(id)
            } else {
                integer(row, 0) == Some(id)
            }
        })
        .unwrap_or(ptr::null_mut())
}

mod protocol;
pub use protocol::anki_sync_json;
use protocol::{
    array_empty, borrowed, duplicate, make_header, meta, no_chunks, parse, replace_array,
    replace_object, request, string, truth,
};
mod snapshot;
pub use snapshot::{anki_sync_download, anki_sync_recover_snapshot};
use snapshot::{remove, snapshot_valid};
mod decks;
use decks::deck_deltas;
mod leech;
use leech::add_leech_note;
mod cards;
mod pending;
pub use pending::anki_sync_confirm;
use pending::scan;
mod transfer;
use transfer::push;
mod refresh;
pub use refresh::{RefreshPaths, anki_refresh_collection};
mod upload;
pub use upload::anki_sync_push;
