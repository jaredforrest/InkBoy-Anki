//! Read-only access to the Anki SQLite snapshot.
use crate::template_layout::anki_template_layout;
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};

const SQLITE_OK: c_int = 0;
const SQLITE_NOMEM: c_int = 7;
const SQLITE_NOTFOUND: c_int = 12;
const SQLITE_MISUSE: c_int = 21;
const SQLITE_ROW: c_int = 100;
const SQLITE_DONE: c_int = 101;

#[repr(C)]
pub struct Card {
    pub id: i64,
    pub note_id: i64,
    pub deck_id: i64,
    pub ordinal: c_int,
    pub kind: c_int,
    pub queue: c_int,
    pub due: c_int,
    pub interval: c_int,
    pub factor: c_int,
    pub reps: c_int,
    pub lapses: c_int,
    pub remaining: c_int,
    pub data: *mut c_char,
    pub fields: *mut c_char,
    pub deck_name: *mut c_char,
    pub modified: i64,
    pub original_deck_id: i64,
    pub usn: c_int,
    pub original_due: c_int,
    pub flags: c_int,
    pub layout: [c_char; 1024],
}
crate::target_abi::layout!(Card, ANKI_CARD_T_SIZE, ANKI_CARD_T_ALIGN,
    id => ANKI_CARD_T_id,
    note_id => ANKI_CARD_T_note_id,
    deck_id => ANKI_CARD_T_deck_id,
    ordinal => ANKI_CARD_T_ordinal,
    kind => ANKI_CARD_T_type,
    queue => ANKI_CARD_T_queue,
    due => ANKI_CARD_T_due,
    interval => ANKI_CARD_T_interval,
    factor => ANKI_CARD_T_factor,
    reps => ANKI_CARD_T_reps,
    lapses => ANKI_CARD_T_lapses,
    remaining => ANKI_CARD_T_remaining,
    data => ANKI_CARD_T_data,
    fields => ANKI_CARD_T_fields,
    deck_name => ANKI_CARD_T_deck_name,
    modified => ANKI_CARD_T_modified,
    original_deck_id => ANKI_CARD_T_original_deck_id,
    usn => ANKI_CARD_T_usn,
    original_due => ANKI_CARD_T_original_due,
    flags => ANKI_CARD_T_flags,
    layout => ANKI_CARD_T_layout,
);

type ExecCallback =
    unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int;
unsafe extern "C" {
    fn snapshot_vfs_register() -> c_int;
    fn sqlite3_open_v2(
        path: *const c_char,
        db: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_exec(
        db: *mut c_void,
        sql: *const c_char,
        callback: Option<ExecCallback>,
        context: *mut c_void,
        error: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        size: c_int,
        statement: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_bind_int64(statement: *mut c_void, index: c_int, value: i64) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
    fn sqlite3_column_int64(statement: *mut c_void, column: c_int) -> i64;
    fn sqlite3_column_int(statement: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_text(statement: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_column_bytes(statement: *mut c_void, column: c_int) -> c_int;
    fn malloc(bytes: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
}

/// # Safety
/// Path must be a C string, and database must be writable for a SQLite pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_collection_open(path: *const c_char, db: *mut *mut c_void) -> c_int {
    if path.is_null() || db.is_null() {
        return SQLITE_MISUSE;
    }
    unsafe {
        db.write(ptr::null_mut());
        let mut result = snapshot_vfs_register();
        if result == SQLITE_OK {
            result = sqlite3_open_v2(path, db, 1, c"inkboy_snapshot".as_ptr());
        }
        if result == SQLITE_OK {
            result = sqlite3_exec(
                *db,
                c"pragma query_only=on; pragma cache_size=-128;".as_ptr(),
                None,
                ptr::null_mut(),
                ptr::null_mut(),
            );
        }
        if result != SQLITE_OK && !(*db).is_null() {
            sqlite3_close(*db);
            db.write(ptr::null_mut());
        }
        result
    }
}

unsafe fn copy_text(stmt: *mut c_void, column: c_int) -> *mut c_char {
    unsafe {
        let text = sqlite3_column_text(stmt, column);
        let bytes = sqlite3_column_bytes(stmt, column);
        if text.is_null() || !(0..=1024 * 1024).contains(&bytes) {
            return ptr::null_mut();
        }
        let copy: *mut c_char = malloc(bytes as usize + 1).cast();
        if !copy.is_null() {
            ptr::copy_nonoverlapping(text, copy, bytes as usize);
            copy.add(bytes as usize).write(0);
        }
        copy
    }
}

/// # Safety
/// A non-null card must be initialized with C-allocated fields or null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_card_clear(card: *mut Card) {
    if card.is_null() {
        return;
    }
    unsafe {
        free((*card).deck_name.cast());
        free((*card).data.cast());
        free((*card).fields.cast());
        ptr::write_bytes(card, 0, 1);
    }
}

/// # Safety
/// Database must be an open SQLite connection; card must point to writable storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_collection_card(
    db: *mut c_void,
    card_id: i64,
    card: *mut Card,
) -> c_int {
    if db.is_null() || card.is_null() {
        return SQLITE_MISUSE;
    }
    unsafe {
        ptr::write_bytes(card, 0, 1);
        let card = &mut *card;
        let mut stmt = ptr::null_mut();
        let sql = c"select c.id,c.nid,c.did,c.ord,c.type,c.queue,c.due,c.ivl,c.factor,c.reps,c.lapses,c.left,c.data,n.flds,d.name,c.mod,c.odid,c.usn,c.odue,c.flags,n.mid from cards c join notes n on n.id=c.nid join decks d on d.id=c.did where c.id=?";
        let mut result = sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut stmt, ptr::null_mut());
        if result == SQLITE_OK {
            result = sqlite3_bind_int64(stmt, 1, card_id);
        }
        if result == SQLITE_OK {
            result = sqlite3_step(stmt);
        }
        if result == SQLITE_ROW {
            card.id = sqlite3_column_int64(stmt, 0);
            card.note_id = sqlite3_column_int64(stmt, 1);
            card.deck_id = sqlite3_column_int64(stmt, 2);
            card.ordinal = sqlite3_column_int(stmt, 3);
            card.kind = sqlite3_column_int(stmt, 4);
            card.queue = sqlite3_column_int(stmt, 5);
            card.due = sqlite3_column_int(stmt, 6);
            card.interval = sqlite3_column_int(stmt, 7);
            card.factor = sqlite3_column_int(stmt, 8);
            card.reps = sqlite3_column_int(stmt, 9);
            card.lapses = sqlite3_column_int(stmt, 10);
            card.remaining = sqlite3_column_int(stmt, 11);
            card.data = copy_text(stmt, 12);
            card.fields = copy_text(stmt, 13);
            card.deck_name = copy_text(stmt, 14);
            card.modified = sqlite3_column_int64(stmt, 15);
            card.original_deck_id = sqlite3_column_int64(stmt, 16);
            card.usn = sqlite3_column_int(stmt, 17);
            card.original_due = sqlite3_column_int(stmt, 18);
            card.flags = sqlite3_column_int(stmt, 19);
            result = if card.data.is_null() || card.fields.is_null() || card.deck_name.is_null() {
                SQLITE_NOMEM
            } else {
                SQLITE_OK
            };
            if result == SQLITE_OK {
                let fields = CStr::from_ptr(card.fields).to_bytes();
                let legacy = card.ordinal == 0
                    && fields
                        .windows(10)
                        .any(|s| matches!(s, b"inkboy:v1:" | b"inkboy:v2:"));
                anki_template_layout(
                    db,
                    sqlite3_column_int64(stmt, 20),
                    card.ordinal as u32,
                    !legacy,
                    card.layout.as_mut_ptr(),
                );
            }
        } else if result == SQLITE_DONE {
            result = SQLITE_NOTFOUND;
        }
        sqlite3_finalize(stmt);
        if result != SQLITE_OK {
            anki_card_clear(card);
        }
        result
    }
}
