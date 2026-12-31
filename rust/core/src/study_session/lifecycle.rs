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
    let session = unsafe { &mut *context.cast::<Session>() };
    let Some(record) = Json::new(unsafe { cJSON_ParseWithLength(data.cast(), length) }) else {
        return false;
    };
    if unsafe { cJSON_IsObject(record.0) } == 0 {
        return false;
    }
    let revlog = record.get(c"revlog");
    if unsafe { cJSON_IsArray(revlog) } == 0 || unsafe { cJSON_GetArraySize(revlog) } != 9 {
        return false;
    }
    let Some(id) = integer(revlog, 0) else {
        return false;
    };
    let Ok(stmt) =
        (unsafe { Statement::prepare(session.db, c"select * from revlog where id=?", Some(id)) })
    else {
        return false;
    };
    match stmt.step() {
        100 => (0..9).all(|i| {
            i == 2 || integer(revlog, i) == Some(unsafe { sqlite3_column_int64(stmt.0, i) })
        }),
        101 => pending(session).push(record).is_some(),
        _ => false,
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
    unsafe {
        ptr::write_bytes(session, 0, 1);
    }
    let s = unsafe { &mut *session };
    let status = unsafe { anki_collection_open(snapshot, &mut s.db) };
    if status != 0 {
        return status;
    }
    let status = unsafe {
        sqlite3_exec(
            s.db,
            c"pragma cache_size=-1024".as_ptr(),
            None,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    if status != 0 {
        unsafe {
            anki_study_close(session);
        }
        return status;
    }
    s.offset_minutes_west = offset;
    s.pending = Json::array().map_or(ptr::null_mut(), Json::into_raw);
    let clock_ok =
        unsafe { Statement::prepare(s.db, c"select mod from col", None) }.is_ok_and(|stmt| {
            stmt.step() == 100 && unsafe { sqlite3_column_int64(stmt.0, 0) } / 1000 <= now + 180
        });
    let mut valid = 0;
    if s.pending.is_null()
        || !clock_ok
        || !unsafe { anki_study_time(s.db, now, offset, 0, &mut s.time) }
        || unsafe { journal::anki_journal_recover_tail(journal) } != State::Ok
        || unsafe {
            journal::anki_journal_scan(journal, Some(load_pending), session.cast(), &mut valid)
        } != State::Ok
    {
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
    unsafe {
        cJSON_Delete((*session).pending);
        if !(*session).db.is_null() {
            sqlite3_close((*session).db);
        }
        ptr::write_bytes(session, 0, 1);
    }
}
