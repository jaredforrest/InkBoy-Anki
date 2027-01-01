use super::{
    CStr, Client, Database, F_OK, State, Statement, access, anki_sync_confirm, anki_sync_download,
    anki_sync_push, anki_sync_recover_snapshot, c_char, journal, meta, number, remove, rename,
    snapshot_valid, sqlite3_column_int64, truth,
};

fn distinct(paths: [&CStr; 4]) -> bool {
    paths
        .iter()
        .enumerate()
        .all(|(i, p)| !paths[i + 1..].contains(p))
}
unsafe fn unchanged(client: *mut Client, snapshot: &CStr, snapshot_ok: bool) -> Option<bool> {
    // SAFETY: Client is live for the refresh and meta only borrows it during the call.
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
        // SAFETY: The checked snapshot path remains NUL-terminated until the database closes.
        && if let Some(db) = unsafe { Database::open(snapshot.as_ptr()) } {
            // SAFETY: The statement borrows an open database and is finalized before db drops.
            unsafe { Statement::prepare(db.0, c"select mod,scm,usn from col", None) }.is_ok_and(
                |stmt| {
                    if stmt.step() != 100 {
                        return false;
                    }
                    // SAFETY: SQLITE_ROW exposes all three selected columns until step or drop.
                    let values = unsafe { [0, 1, 2].map(|i| sqlite3_column_int64(stmt.0, i)) };
                    values == [remote_mod, remote_schema, remote_usn]
                },
            )
        } else {
            false
        };
    Some(unchanged)
}
unsafe fn download_and_confirm(
    client: *mut Client,
    journal: &CStr,
    temporary: &CStr,
    uploaded: *mut u32,
) -> bool {
    for _ in 0..256 {
        // SAFETY: The destination was removed and the caller lends the client until refresh returns.
        if !remove(temporary) || !unsafe { anki_sync_download(client, temporary.as_ptr()) } {
            return false;
        }
        // SAFETY: The temporary database and journal have distinct, live C string paths.
        if unsafe { anki_sync_confirm(temporary.as_ptr(), journal.as_ptr()) } {
            return true;
        }
        let mut count = 0;
        // SAFETY: The client is still live and count is exclusive local storage for this push.
        if !unsafe { anki_sync_push(client, temporary.as_ptr(), journal.as_ptr(), &mut count) }
            || count == 0
        {
            return false;
        }
        // SAFETY: The refresh initialized the caller's output before starting this loop.
        unsafe {
            *uploaded += count;
        }
    }
    false
}
fn publish(
    snapshot_ok: bool,
    snapshot: &CStr,
    temporary: &CStr,
    backup: &CStr,
    journal: &CStr,
) -> bool {
    if snapshot_ok {
        // SAFETY: Both paths remain valid through rename and passed the distinctness check.
        if !remove(backup) || unsafe { rename(snapshot.as_ptr(), backup.as_ptr()) } != 0 {
            return false;
        }
    } else if !remove(snapshot) {
        // Preserve any recovery copy when the old current snapshot is damaged.
        return false;
    }
    // SAFETY: The downloaded file and current snapshot have distinct NUL-terminated names.
    if unsafe { rename(temporary.as_ptr(), snapshot.as_ptr()) } != 0 {
        // SAFETY: Renaming a file does not invalidate the snapshot or backup path strings.
        unsafe {
            anki_sync_recover_snapshot(snapshot.as_ptr(), backup.as_ptr());
        }
        return false;
    }
    // Never clear the journal before validating the newly published snapshot.
    // SAFETY: Installation succeeded and journal names a different file from the snapshot.
    (unsafe { anki_sync_confirm(snapshot.as_ptr(), journal.as_ptr()) }) && remove(journal)
}
/// Files used during journal replay and atomic snapshot replacement.
#[repr(C)]
pub struct RefreshPaths {
    pub snapshot: *const c_char,
    pub journal: *const c_char,
    pub temporary: *const c_char,
    pub backup: *const c_char,
}

/// # Safety
/// Client must be valid and uploaded writable. Non-null paths must remain valid
/// C strings throughout the call. Null or duplicate paths fail before any writes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_refresh_collection(
    client: *mut Client,
    files: RefreshPaths,
    uploaded: *mut u32,
) -> bool {
    if client.is_null() || uploaded.is_null() {
        return false;
    }
    let paths = [files.snapshot, files.journal, files.temporary, files.backup];
    if paths.iter().any(|p| p.is_null()) {
        return false;
    }
    // SAFETY: The caller lends all non-null C strings through this refresh.
    let paths = paths.map(|p| unsafe { CStr::from_ptr(p) });
    let [snapshot, journal, temporary, backup] = paths;
    if !distinct(paths) {
        return false;
    }
    // SAFETY: The caller supplied writable storage and the null case already returned.
    unsafe {
        uploaded.write(0);
    }
    // SAFETY: The journal name is NUL-terminated and remains live across tail recovery.
    if unsafe { journal::anki_journal_recover_tail(journal.as_ptr()) } != State::Ok {
        return false;
    }
    let snapshot_ok = recover_local(snapshot, backup);
    // SAFETY: The client is non-null and the snapshot path remains valid for the metadata query.
    let Some(unchanged) = (unsafe { unchanged(client, snapshot, snapshot_ok) }) else {
        return false;
    };
    if unchanged {
        // SAFETY: Both paths are live and validation established the local snapshot matches.
        if unsafe { anki_sync_confirm(snapshot.as_ptr(), journal.as_ptr()) } {
            return remove(journal);
        }
        // The server and our local base are identical. Upload local reviews
        // incrementally against this base, avoiding an unnecessary full download.
        // push rechecks remote metadata and the journal before starting.
        let mut count = 0;
        // SAFETY: The client and both paths remain live. count is an independent stack output.
        if !unsafe { anki_sync_push(client, snapshot.as_ptr(), journal.as_ptr(), &mut count) }
            || count == 0
        {
            return false;
        }
        // SAFETY: The initial write established a valid u32 and push wrote only to count.
        unsafe {
            *uploaded += count;
        }
    }
    // SAFETY: The checked paths and client outlive all retries and uploaded is initialized.
    if !unsafe { download_and_confirm(client, journal, temporary, uploaded) } {
        return false;
    }
    publish(snapshot_ok, snapshot, temporary, backup, journal)
}

// Without a valid local copy a full download is still possible, even with pending reviews.
fn recover_local(snapshot: &CStr, backup: &CStr) -> bool {
    // SAFETY: Backup is a checked C string borrowed through the existence test.
    if unsafe { access(backup.as_ptr(), F_OK) } == 0 {
        // SAFETY: Snapshot and backup are borrowed for the entire synchronous recovery.
        unsafe { anki_sync_recover_snapshot(snapshot.as_ptr(), backup.as_ptr()) }
    } else {
        snapshot_valid(snapshot)
    }
}
