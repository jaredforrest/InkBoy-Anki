use super::{
    CStr, JOURNAL, LocalConfig, SNAPSHOT, access, anki_wifi_start, anki_wifi_stop, fclose, ferror,
    fflush, fileno, fopen, fprintf, fread, fsync, game_storage_mount, inkboy_anki_current_millis,
    inkboy_anki_prepare_hardware, inkboy_anki_refresh, inkboy_anki_restore_hardware,
    inkboy_anki_sync_clock, notice, ptr, screen_failed, screen_message,
};

const CONFIG: &CStr = c"/sdcard/inkboy/standalone.cfg";
const BACKUP: &CStr = c"/sdcard/inkboy/collection.previous";
const LAST_SYNC: &CStr = c"/sdcard/inkboy/last-sync";

fn parse_timestamp(bytes: &[u8]) -> i64 {
    core::str::from_utf8(bytes.trim_ascii())
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(0)
}
fn last_sync() -> i64 {
    // SAFETY: both path and read mode are static C strings on the mounted SD volume.
    let file = unsafe { fopen(LAST_SYNC.as_ptr(), c"r".as_ptr()) };
    if file.is_null() {
        return 0;
    }
    // A signed decimal i64 and newline fit in 21 bytes. A full buffer
    // might be just a prefix, so never trust it as a successful sync time.
    let mut bytes = [0u8; 32];
    // SAFETY: the open stream can fill at most bytes.len() single-byte
    // elements. Inspect its error flag before closing the only handle.
    let (count, failed) = unsafe {
        let count = fread(bytes.as_mut_ptr().cast(), 1, bytes.len(), file);
        let failed = ferror(file) != 0;
        fclose(file);
        (count, failed)
    };
    if failed || count >= bytes.len() {
        return 0;
    }
    parse_timestamp(&bytes[..count])
}
fn mark_sync() {
    // SAFETY: the marker path and truncate mode are static C strings.
    let file = unsafe { fopen(LAST_SYNC.as_ptr(), c"w".as_ptr()) };
    if file.is_null() {
        return;
    }
    // SAFETY: the clock returns milliseconds by value. Xtensa long long
    // matches i64 for %lld. Only flush a successful write, sync its
    // borrowed descriptor before close and release the stream once.
    unsafe {
        let now = inkboy_anki_current_millis() / 1000;
        if fprintf(file, c"%lld\n".as_ptr(), now) > 0 && fflush(file) == 0 {
            fsync(fileno(file));
        }
        fclose(file);
    }
}
fn message(first: &CStr, second: &CStr) -> bool {
    unsafe {
        screen_message(
            c"ANKI".as_ptr(),
            first.as_ptr(),
            second.as_ptr(),
            c"".as_ptr(),
        )
    }
}
pub(super) fn inkboy_anki_sync_now(config: &LocalConfig, manual: bool) -> bool {
    if !message(c"CONNECTING WIFI", c"DIRECT ANKIWEB SYNC") {
        return false;
    }
    if !unsafe { anki_wifi_start(config.ssid.as_ptr(), config.password.as_ptr()) } {
        if manual {
            notice(c"OFFLINE", c"LOCAL REVIEWS SAFE", c"SYNC LATER");
        }
        return false;
    }
    if !unsafe { inkboy_anki_sync_clock() } {
        unsafe {
            anki_wifi_stop();
        }
        if manual {
            notice(
                c"TIME SYNC FAILED",
                c"LOCAL REVIEWS SAFE",
                c"TRY AGAIN LATER",
            );
        }
        return false;
    }
    if !message(c"SYNCING COLLECTION", c"PLEASE WAIT") {
        unsafe {
            anki_wifi_stop();
        }
        return false;
    }
    let mut uploaded = 0;
    let ok = unsafe { inkboy_anki_refresh(config.key.as_ptr(), &mut uploaded) };
    unsafe {
        anki_wifi_stop();
    }
    if ok {
        mark_sync();
    }
    if manual {
        if ok {
            notice(c"SYNC COMPLETE", c"COLLECTION UPDATED", c"READY TO REVIEW");
        } else {
            notice(c"SYNC FAILED", c"LOCAL REVIEWS SAFE", c"TRY AGAIN LATER");
        }
    }
    ok
}
pub(super) unsafe fn inkboy_anki_setup(config: *mut LocalConfig) -> bool {
    if unsafe { game_storage_mount() } != 0 {
        notice(c"ANKI SD ERROR", c"CHECK SD CARD", c"THEN TRY AGAIN");
        return false;
    }
    if unsafe { access(CONFIG.as_ptr(), crate::target_abi::posix::F_OK) } != 0 {
        notice(
            c"ANKI SETUP REQUIRED",
            c"PREPARE STANDALONE.CFG",
            c"ON THE SD CARD",
        );
        return false;
    }
    if !unsafe { crate::local_config::inkboy_anki_read_config(CONFIG.as_ptr(), config) } {
        notice(
            c"ANKI CONFIG ERROR",
            c"CHECK STANDALONE.CFG",
            c"ON THE SD CARD",
        );
        return false;
    }
    let config = unsafe { &*config };
    unsafe {
        inkboy_anki_prepare_hardware(config);
    }
    let snapshot_ready = unsafe {
        crate::sync_client::anki_sync_recover_snapshot(SNAPSHOT.as_ptr(), BACKUP.as_ptr())
    };
    let now = unsafe { inkboy_anki_current_millis() } / 1000;
    let last = last_sync();
    if !snapshot_ready || last <= 0 || now < last || now - last >= 86400 {
        inkboy_anki_sync_now(config, false);
    }
    true
}
pub(super) fn inkboy_anki_finish(config: &mut LocalConfig) {
    if !screen_failed() && unsafe { access(JOURNAL.as_ptr(), crate::target_abi::posix::F_OK) } == 0
    {
        inkboy_anki_sync_now(config, false);
    }
    // Explicitly clear the credentials before returning to the player.
    unsafe {
        ptr::write_bytes(config, 0, 1);
        inkboy_anki_restore_hardware();
    }
}
