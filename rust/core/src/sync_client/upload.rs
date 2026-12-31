use super::{Client, Database, Pending, c_char, push, request, scan};

/// # Safety
/// Client must be valid, paths must be C strings and uploaded writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_push(
    client: *mut Client,
    snapshot: *const c_char,
    journal: *const c_char,
    uploaded: *mut u32,
) -> bool {
    // SAFETY: The caller guarantees a live Client if non-null and push only reads it.
    let Some(client) = (unsafe { client.as_ref() }) else {
        return false;
    };
    if snapshot.is_null() || journal.is_null() || uploaded.is_null() {
        return false;
    }
    // SAFETY: The checked output is writable but may not yet hold an initialized count.
    unsafe {
        uploaded.write(0);
    }
    // SAFETY: The caller keeps the non-null snapshot name terminated throughout push.
    let Some(db) = (unsafe { Database::open(snapshot) }) else {
        return false;
    };
    let Some(mut p) = Pending::new(db.0, false) else {
        return false;
    };
    if !scan(&mut p, journal) {
        return false;
    }
    if p.count == 0 {
        return true;
    }
    let mut started = false;
    if let Some(count) = push(client, &p, &mut started) {
        // SAFETY: The caller retains the output for the whole request and count is initialized.
        unsafe {
            uploaded.write(count);
        }
        true
    } else {
        if started {
            request(client, c"abort", None);
        }
        false
    }
}
