use super::{
    CStr, Client, DATABASE_LIMIT, Database, ENOENT, O_CREAT, O_EXCL, O_WRONLY, Statement,
    anki_send_request, c_char, c_int, c_void, close, fclose, fdopen, fflush, fsync, fwrite,
    journal, make_header, open, rename, sqlite3_column_text, unlink,
};

unsafe extern "C" fn file_sink(file: *mut c_void, data: *const c_void, length: usize) -> bool {
    // SAFETY: The transport lends this chunk for length bytes while the download stream is open.
    unsafe { fwrite(data, 1, length, file) == length }
}
pub(super) fn snapshot_valid(path: &CStr) -> bool {
    // SAFETY: The path borrow guarantees an accessible NUL terminator during SQLite open.
    let Some(db) = (unsafe { Database::open(path.as_ptr()) }) else {
        return false;
    };
    // SAFETY: The database stays open until the metadata statement drops.
    let valid_metadata = unsafe { Statement::prepare(db.0, c"select mod,scm,usn from col", None) }
        .is_ok_and(|stmt| stmt.step() == 100);
    if !valid_metadata {
        return false;
    }
    tables_valid(&db)
}
fn tables_valid(db: &Database) -> bool {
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
        // SAFETY: Each pragma is static SQL and the database encloses the loop.
        let Ok(stmt) = (unsafe { Statement::prepare(db.0, sql, None) }) else {
            return false;
        };
        if stmt.step() != 100 {
            return false;
        }
        // SAFETY: SQLITE_ROW from quick_check exposes its diagnostic in column zero.
        let text = unsafe { sqlite3_column_text(stmt.0, 0) };
        // SAFETY: SQLite terminates non-null text and comparison precedes the next step.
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
        // SAFETY: Each schema probe is a C literal. Its statement drops inside the database scope.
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
    // SAFETY: A non-null client is borrowed from the caller only for the download.
    let Some(client) = (unsafe { client.as_ref() }) else {
        return false;
    };
    if new_path.is_null() {
        return false;
    }
    let Some(header) = make_header(client) else {
        return false;
    };
    // SAFETY: The checked path is live and O_CREAT receives a promoted integer mode.
    let fd = unsafe { open(new_path, O_WRONLY | O_CREAT | O_EXCL, 0o600 as c_int) };
    if fd < 0 {
        return false;
    }
    // SAFETY: Open succeeded with write access compatible with the binary stream mode.
    let file = unsafe { fdopen(fd, c"wb".as_ptr()) };
    let mut ok = false;
    if !file.is_null() {
        // SAFETY: The synchronous request borrows the live header and open stream through flush.
        ok = unsafe {
            anki_send_request(
                &client.transport,
                crate::sync_wire::Request {
                    method: c"download".as_ptr(),
                    header: header.0,
                    json: c"{}".as_ptr(),
                    length: 2,
                },
                DATABASE_LIMIT,
                Some(file_sink),
                file,
            ) && fflush(file) == 0
                && fsync(fd) == 0
        };
        // SAFETY: fdopen succeeded and the synchronous sink no longer accesses the stream.
        if unsafe { fclose(file) } != 0 {
            ok = false;
        }
    } else {
        // SAFETY: fdopen failed, leaving ownership of the valid descriptor with this function.
        unsafe {
            close(fd);
        }
    }
    if ok {
        // SAFETY: The caller lends a terminated path even after closing the file.
        ok = snapshot_valid(unsafe { CStr::from_ptr(new_path) });
    }
    if !ok {
        // SAFETY: Exclusive creation succeeded and the destination path is still borrowed.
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
    // SAFETY: Both caller-provided names are non-null C strings for the recovery.
    let (snapshot, backup) = unsafe { (CStr::from_ptr(snapshot), CStr::from_ptr(backup)) };
    if snapshot_valid(snapshot) {
        return true;
    }
    if !snapshot_valid(backup) {
        return false;
    }
    // Once a valid backup is established, the corrupt file can be removed.
    // A reset between removal and rename leaves the valid backup available.
    // SAFETY: Both path strings remain valid after unlinking the corrupt snapshot.
    remove(snapshot) && unsafe { rename(backup.as_ptr(), snapshot.as_ptr()) == 0 }
}
pub(super) fn remove(path: &CStr) -> bool {
    // SAFETY: The borrowed C string supplies the terminator required by unlink.
    (unsafe { unlink(path.as_ptr()) == 0 }) || journal::errno() == ENOENT
}
