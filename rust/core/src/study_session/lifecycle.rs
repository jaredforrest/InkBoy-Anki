use super::{
    Json, Session, State, Statement, anki_collection_open, anki_study_time, c_char, c_int, c_void,
    cJSON_Delete, cJSON_GetArraySize, cJSON_IsArray, cJSON_IsObject, cJSON_ParseWithLength,
    integer, journal, pending, ptr, sqlite3_close, sqlite3_column_int64, sqlite3_exec,
};

unsafe extern "C" fn load_pending(
    context: *mut c_void,
    data: *const c_void,
    length: usize,
) -> bool {
    // SAFETY: The journal calls this synchronously with the exclusively borrowed session as its context.
    let session = unsafe { &mut *context.cast::<Session>() };
    // SAFETY: Only the length bytes lent by the journal are passed to the bounded parser.
    let Some(record) = Json::new(unsafe { cJSON_ParseWithLength(data.cast(), length) }) else {
        return false;
    };
    // SAFETY: The owned parse result remains live through the object check.
    if unsafe { cJSON_IsObject(record.0) } == 0 {
        return false;
    }
    let revlog = record.get(c"revlog");
    // SAFETY: record retains the optional child and the array type is checked before its length.
    if !unsafe { cJSON_IsArray(revlog) != 0 && cJSON_GetArraySize(revlog) == 9 } {
        return false;
    }
    let Some(id) = integer(revlog, 0) else {
        return false;
    };
    // SAFETY: The open session retains the database and the record stays live during comparison.
    match unsafe { super::stored_revlog(session.db, id, |i| integer(revlog, i)) } {
        Some(true) => true,
        Some(false) => pending(session).push(record).is_some(),
        None => false,
    }
}
fn configure_cache(session: &Session) -> c_int {
    // SAFETY: The active database receives static SQL without a callback or retained outputs.
    unsafe {
        sqlite3_exec(
            session.db,
            c"pragma cache_size=-1024".as_ptr(),
            None,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}

/// # Safety
/// Session must be writable and paths valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_study_open(
    session: *mut Session,
    snapshot: *const c_char,
    journal: *const c_char,
    now: i64,
    offset: c_int,
) -> c_int {
    if session.is_null() || snapshot.is_null() || journal.is_null() {
        return 21;
    }
    // SAFETY: Session contains only pointers and numeric fields with valid all-zero representations.
    unsafe {
        ptr::write_bytes(session, 0, 1);
    }
    // SAFETY: The initialized session is exclusively writable until the journal callback phase.
    let s = unsafe { &mut *session };
    // SAFETY: The snapshot path is terminated and the cleared session has a writable connection slot.
    let status = unsafe { anki_collection_open(snapshot, &mut s.db) };
    if status != 0 {
        return status;
    }
    let status = configure_cache(s);
    if status != 0 {
        // SAFETY: Initialization owns the open handle and no statement survived the failed pragma.
        unsafe {
            anki_study_close(session);
        }
        return status;
    }
    s.offset_minutes_west = offset;
    s.pending = Json::array().map_or(ptr::null_mut(), Json::into_raw);
    let clock_ok =
        // SAFETY: The session remains open during the one-column modification-time query.
        unsafe { Statement::prepare(s.db, c"select mod from col", None) }.is_ok_and(|stmt| {
            // SAFETY: A successful step provides the modification timestamp at column zero.
            stmt.step() == 100 && unsafe { sqlite3_column_int64(stmt.0, 0) } / 1000 <= now + 180
        });
    let mut valid = 0;
    if s.pending.is_null()
        || !clock_ok
        // SAFETY: The open connection is separate from the writable session time field.
        || !unsafe { anki_study_time(s.db, now, offset, 0, &mut s.time) }
        // SAFETY: The journal path remains terminated and recovery finishes before replay.
        || unsafe { journal::anki_journal_recover_tail(journal) } != State::Ok
        // SAFETY: Each synchronous callback gets the session exclusively and valid is a separate count.
        || unsafe {
            journal::anki_journal_scan(journal, Some(load_pending), session.cast(), &mut valid)
        } != State::Ok
    {
        // SAFETY: All local statements and callbacks have finished before releasing the failed session.
        unsafe {
            anki_study_close(session);
        }
        return 11;
    }
    0
}
/// # Safety
/// Session must be initialized or zeroed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_study_close(session: *mut Session) {
    if session.is_null() {
        return;
    }
    // SAFETY: The session owns its pending JSON and any open connection, and zeroing clears both.
    unsafe {
        cJSON_Delete((*session).pending);
        if !(*session).db.is_null() {
            sqlite3_close((*session).db);
        }
        ptr::write_bytes(session, 0, 1);
    }
}
