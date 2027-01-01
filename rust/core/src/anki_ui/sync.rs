use super::{
    CStr, JOURNAL, LocalConfig, SNAPSHOT, access, anki_wifi_start, anki_wifi_stop, fclose, ferror,
    fflush, fileno, fopen, fprintf, fread, fsync, game_storage_mount, inkboy_anki_current_millis,
    inkboy_anki_prepare_hardware, inkboy_anki_refresh, inkboy_anki_restore_hardware,
    inkboy_anki_sync_clock, notice, screen_failed, screen_message,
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
    // SAFETY: the foreground reviewer lends two lines alongside static title and footer until drawing returns.
    unsafe {
        screen_message(
            c"ANKI".as_ptr(),
            first.as_ptr(),
            second.as_ptr(),
            c"".as_ptr(),
        )
    }
}
struct WifiSession;
impl Drop for WifiSession {
    fn drop(&mut self) {
        // SAFETY: created only after successful start. The foreground reviewer
        // owns the station until its synchronous clock and HTTP requests return.
        unsafe { anki_wifi_stop() };
    }
}

pub(super) fn inkboy_anki_sync_now(config: &LocalConfig, manual: bool) -> bool {
    if !message(c"CONNECTING WIFI", c"DIRECT ANKIWEB SYNC") {
        return false;
    }
    if !config.ssid.contains(&0) || !config.password.contains(&0) || !config.key.contains(&0) {
        return false;
    }
    // SAFETY: credentials have in-bounds terminators and remain borrowed until station teardown.
    if !unsafe { anki_wifi_start(config.ssid.as_ptr(), config.password.as_ptr()) } {
        if manual {
            notice(c"OFFLINE", c"LOCAL REVIEWS SAFE", c"SYNC LATER");
        }
        return false;
    }
    let wifi = WifiSession;
    // SAFETY: the clock request runs after the station acquired connectivity and before teardown.
    if !unsafe { inkboy_anki_sync_clock() } {
        drop(wifi);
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
        drop(wifi);
        return false;
    }
    let mut uploaded = 0;
    // SAFETY: the checked key remains live and uploaded is an independent initialized u32.
    let ok = unsafe { inkboy_anki_refresh(config.key.as_ptr(), &mut uploaded) };
    drop(wifi);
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
    // SAFETY: the reviewer enters from the foreground menu with exclusive SD setup responsibilities.
    if unsafe { game_storage_mount() } != 0 {
        notice(c"ANKI SD ERROR", c"CHECK SD CARD", c"THEN TRY AGAIN");
        return false;
    }
    // SAFETY: CONFIG is a static terminated path and F_OK is the target existence flag.
    if unsafe { access(CONFIG.as_ptr(), crate::target_abi::posix::F_OK) } != 0 {
        notice(
            c"ANKI SETUP REQUIRED",
            c"PREPARE STANDALONE.CFG",
            c"ON THE SD CARD",
        );
        return false;
    }
    // SAFETY: setup received one writable aligned slot disjoint from the static path.
    if !unsafe { crate::local_config::inkboy_anki_read_config(CONFIG.as_ptr(), config) } {
        notice(
            c"ANKI CONFIG ERROR",
            c"CHECK STANDALONE.CFG",
            c"ON THE SD CARD",
        );
        return false;
    }
    // SAFETY: a successful config read initialized all four fields in the borrowed output.
    let config = unsafe { &*config };
    // SAFETY: the parser terminated the timezone. This task owns the display until finish.
    unsafe {
        inkboy_anki_prepare_hardware(config);
    }
    // SAFETY: both paths are static and distinct. No deck or review database has opened yet.
    let snapshot_ready = unsafe {
        crate::sync_client::anki_sync_recover_snapshot(SNAPSHOT.as_ptr(), BACKUP.as_ptr())
    };
    // SAFETY: the configured platform clock returns a scalar without borrowing config.
    let now = unsafe { inkboy_anki_current_millis() } / 1000;
    let last = last_sync();
    if !snapshot_ready || last <= 0 || now < last || now - last >= 86400 {
        inkboy_anki_sync_now(config, false);
    }
    true
}
pub(super) fn inkboy_anki_finish(config: &mut LocalConfig) {
    // SAFETY: the journal path is static. Review sessions are closed before the final existence check.
    if !screen_failed() && unsafe { access(JOURNAL.as_ptr(), crate::target_abi::posix::F_OK) } == 0
    {
        inkboy_anki_sync_now(config, false);
    }
    config.clear();
    // SAFETY: setup saved the previous hardware mode on this task before entering the menu.
    unsafe {
        inkboy_anki_restore_hardware();
    }
}
