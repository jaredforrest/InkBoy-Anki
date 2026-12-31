use super::{
    CStr, Client, DATABASE_LIMIT, Database, ENOENT, O_CREAT, O_EXCL, O_WRONLY, Statement,
    anki_wire_request, c_char, c_int, c_void, close, fclose, fdopen, fflush, fsync, fwrite,
    journal, make_header, open, rename, sqlite3_column_text, unlink,
};

unsafe extern "C" fn file_sink(file: *mut c_void, data: *const c_void, length: usize) -> bool {
    unsafe { fwrite(data, 1, length, file) == length }
}
pub(super) fn snapshot_valid(path: *const c_char) -> bool {
    let Some(db) = (unsafe { Database::open(path) }) else {
        return false;
    };
    let valid_metadata = unsafe { Statement::prepare(db.0, c"select mod,scm,usn from col", None) }
        .is_ok_and(|stmt| stmt.step() == 100);
    if !valid_metadata {
        return false;
    }
    // Validate the critical tables without registering a substitute for
    // Anki's Unicode collation. SQLite requires that custom collation to
    // check some secondary indexes, which this read-only client never uses.
    for sql in [
        c"pragma quick_check(cards)",
        c"pragma quick_check(notes)",
        c"pragma quick_check(revlog)",
        c"pragma quick_check(col)",
        c"pragma quick_check(graves)",
        c"pragma quick_check(deck_config)",
    ] {
        let Ok(stmt) = (unsafe { Statement::prepare(db.0, sql, None) }) else {
            return false;
        };
        if stmt.step() != 100 {
            return false;
        }
        let text = unsafe { sqlite3_column_text(stmt.0, 0) };
        if text.is_null() || unsafe { CStr::from_ptr(text) } != c"ok" || stmt.step() != 101 {
            return false;
        }
    }
    for sql in [
        c"select id,nid,did from cards limit 1",
        c"select id,flds from notes limit 1",
        c"select id,name,kind,common from decks not indexed",
        c"select id,name,config from notetypes not indexed",
        c"select id,config from deck_config not indexed",
        c"select ntid,ord,name,config from fields not indexed",
        c"select ntid,ord,name,config from templates not indexed",
        c"select id from revlog limit 1",
        c"select oid from graves limit 1",
    ] {
        let Ok(stmt) = (unsafe { Statement::prepare(db.0, sql, None) }) else {
            return false;
        };
        loop {
            match stmt.step() {
                100 => (),
                101 => break,
                _ => return false,
            }
        }
    }
    true
}
/// # Safety
/// Client must be valid and new_path a valid C string; the destination must be absent.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_download(client: *mut Client, new_path: *const c_char) -> bool {
    let Some(client) = (unsafe { client.as_ref() }) else {
        return false;
    };
    if new_path.is_null() {
        return false;
    }
    let Some(header) = make_header(client) else {
        return false;
    };
    let fd = unsafe { open(new_path, O_WRONLY | O_CREAT | O_EXCL, 0o600 as c_int) };
    if fd < 0 {
        return false;
    }
    let file = unsafe { fdopen(fd, c"wb".as_ptr()) };
    let mut ok = false;
    if !file.is_null() {
        ok = unsafe {
            anki_wire_request(
                &client.transport,
                c"download".as_ptr(),
                header.0,
                c"{}".as_ptr(),
                2,
                DATABASE_LIMIT,
                Some(file_sink),
                file,
            ) && fflush(file) == 0
                && fsync(fd) == 0
        };
        if unsafe { fclose(file) } != 0 {
            ok = false;
        }
    } else {
        unsafe {
            close(fd);
        }
    }
    if ok {
        ok = snapshot_valid(new_path);
    }
    if !ok {
        unsafe {
            unlink(new_path);
        }
    }
    ok
}
/// # Safety
/// Paths must be valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_recover_snapshot(
    snapshot: *const c_char,
    backup: *const c_char,
) -> bool {
    if snapshot.is_null() || backup.is_null() {
        return false;
    }
    if snapshot_valid(snapshot) {
        return true;
    }
    if !snapshot_valid(backup) {
        return false;
    }
    // Once a valid backup is established, the corrupt file can be removed.
    // A reset between removal and rename leaves the valid backup available.
    remove(snapshot) && unsafe { rename(backup, snapshot) == 0 }
}
pub(super) fn remove(path: *const c_char) -> bool {
    (unsafe { unlink(path) == 0 }) || journal::errno() == ENOENT
}
