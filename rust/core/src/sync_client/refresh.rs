use super::{
    CStr, Client, Database, F_OK, State, Statement, access, anki_sync_confirm, anki_sync_download,
    anki_sync_push, anki_sync_recover_snapshot, c_char, journal, meta, number, remove, rename,
    snapshot_valid, sqlite3_column_int64, truth,
};

unsafe fn distinct(paths: [*const c_char; 4]) -> bool {
    if paths.iter().any(|p| p.is_null()) {
        return false;
    }
    for i in 0..paths.len() {
        for j in i + 1..paths.len() {
            if unsafe { CStr::from_ptr(paths[i]) == CStr::from_ptr(paths[j]) } {
                return false;
            }
        }
    }
    true
}
unsafe fn unchanged(
    client: *mut Client,
    snapshot: *const c_char,
    snapshot_ok: bool,
) -> Option<bool> {
    let meta = meta(unsafe { &*client })?;
    if !truth(meta.get(c"cont")) {
        return None;
    }
    let (Some(remote_mod), Some(remote_schema), Some(remote_usn)) = (
        number(meta.get(c"mod")),
        number(meta.get(c"scm")),
        number(meta.get(c"usn")),
    ) else {
        return None;
    };
    let unchanged = snapshot_ok
        && if let Some(db) = unsafe { Database::open(snapshot) } {
            unsafe { Statement::prepare(db.0, c"select mod,scm,usn from col", None) }.is_ok_and(
                |stmt| {
                    stmt.step() == 100
                        && unsafe { sqlite3_column_int64(stmt.0, 0) } == remote_mod
                        && unsafe { sqlite3_column_int64(stmt.0, 1) } == remote_schema
                        && unsafe { sqlite3_column_int64(stmt.0, 2) } == remote_usn
                },
            )
        } else {
            false
        };
    Some(unchanged)
}
unsafe fn download_and_confirm(
    client: *mut Client,
    journal: *const c_char,
    temporary: *const c_char,
    uploaded: *mut u32,
) -> bool {
    for _ in 0..256 {
        if !remove(temporary) || !unsafe { anki_sync_download(client, temporary) } {
            return false;
        }
        if unsafe { anki_sync_confirm(temporary, journal) } {
            return true;
        }
        let mut count = 0;
        if !unsafe { anki_sync_push(client, temporary, journal, &mut count) } || count == 0 {
            return false;
        }
        unsafe {
            *uploaded += count;
        }
    }
    false
}
unsafe fn publish(
    snapshot_ok: bool,
    snapshot: *const c_char,
    temporary: *const c_char,
    backup: *const c_char,
    journal: *const c_char,
) -> bool {
    if snapshot_ok {
        if !remove(backup) || unsafe { rename(snapshot, backup) } != 0 {
            return false;
        }
    } else if !remove(snapshot) {
        // Preserve any recovery copy when the old current snapshot is damaged.
        return false;
    }
    if unsafe { rename(temporary, snapshot) } != 0 {
        unsafe {
            anki_sync_recover_snapshot(snapshot, backup);
        }
        return false;
    }
    // Never clear the journal before validating the newly published snapshot.
    (unsafe { anki_sync_confirm(snapshot, journal) }) && remove(journal)
}
/// # Safety
/// Client must be valid, all paths distinct valid C strings, uploaded writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_refresh(
    client: *mut Client,
    snapshot: *const c_char,
    journal: *const c_char,
    temporary: *const c_char,
    backup: *const c_char,
    uploaded: *mut u32,
) -> bool {
    if client.is_null() || uploaded.is_null() {
        return false;
    }
    let paths = [snapshot, journal, temporary, backup];
    if !unsafe { distinct(paths) } {
        return false;
    }
    unsafe {
        uploaded.write(0);
    }
    if unsafe { journal::anki_journal_recover_tail(journal) } != State::Ok {
        return false;
    }
    // Try the local recovery first. If neither copy is usable, downloading
    // a fresh server snapshot remains possible, including with a pending journal.
    let snapshot_ok = if unsafe { access(backup, F_OK) } == 0 {
        unsafe { anki_sync_recover_snapshot(snapshot, backup) }
    } else {
        snapshot_valid(snapshot)
    };
    let Some(unchanged) = (unsafe { unchanged(client, snapshot, snapshot_ok) }) else {
        return false;
    };
    if unchanged {
        if unsafe { anki_sync_confirm(snapshot, journal) } {
            return remove(journal);
        }
        // The server and our local base are identical. Upload local reviews
        // incrementally against this base, avoiding an unnecessary full download.
        // push rechecks remote metadata and the journal before starting.
        let mut count = 0;
        if !unsafe { anki_sync_push(client, snapshot, journal, &mut count) } || count == 0 {
            return false;
        }
        unsafe {
            *uploaded += count;
        }
    }
    if !unsafe { download_and_confirm(client, journal, temporary, uploaded) } {
        return false;
    }
    unsafe { publish(snapshot_ok, snapshot, temporary, backup, journal) }
}
