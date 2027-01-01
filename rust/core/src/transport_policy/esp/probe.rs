//! Build-only standalone smoke probe. The fake transport never connects.
use super::{Context, Transport, anki_esp_transport, c_char, c_int, c_void, http, ptr};
use crate::{collection, deck_config, journal, scheduler, sync_wire};
use http::esp_log_write;

unsafe extern "C" {
    fn ZSTD_versionString() -> *const c_char;
    fn sqlite3_close(db: *mut c_void) -> c_int;
}
const TAG: *const c_char = c"anki-probe".as_ptr();

unsafe extern "C" fn reject(
    _: *mut c_void,
    _: *const c_char,
    _: *const c_char,
    _: *const c_void,
    _: usize,
) -> c_int {
    -1
}
unsafe extern "C" fn read(_: *mut c_void, _: *mut c_void, _: usize) -> c_int {
    -1
}
unsafe extern "C" fn close(_: *mut c_void) {}
unsafe extern "C" fn discard(_: *mut c_void, _: *const c_void, _: usize) -> bool {
    false
}

fn wire() {
    let mut ctx = Context::direct();
    // SAFETY: ctx has a static endpoint and the probe never invokes or exports its callbacks.
    let transport = core::hint::black_box(unsafe { anki_esp_transport(&mut ctx) });
    // SAFETY: ZSTD supplies a static version string. The readiness flag is promoted to c_int.
    unsafe {
        esp_log_write(
            3,
            TAG,
            c"zstd %s, transport ready: %d\n".as_ptr(),
            ZSTD_versionString(),
            transport.open.is_some() as c_int,
        );
    }
    let fake = Transport {
        context: ptr::null_mut(),
        open: Some(reject),
        read: Some(read),
        close: Some(close),
    };
    // SAFETY: reject and close ignore their context. Both JSON bytes lie in a static C string.
    let ok = unsafe {
        sync_wire::anki_send_request(
            &fake,
            crate::sync_wire::Request {
                method: c"meta".as_ptr(),
                header: c"{}".as_ptr(),
                json: c"{}".as_ptr(),
                length: 2,
            },
            1024,
            Some(discard),
            ptr::null_mut(),
        )
    };
    // SAFETY: the static log format expects just the c_int rejection flag.
    unsafe {
        esp_log_write(
            3,
            TAG,
            c"fake transport rejected: %d\n".as_ptr(),
            (!ok) as c_int,
        );
    }
}
fn schedule() {
    let time = scheduler::Time {
        now: 1800000000,
        seconds_until_rollover: 3600,
        ..Default::default()
    };
    let mut output = scheduler::Review::default();
    let mut config = scheduler::Config::default();
    // SAFETY: the local initialized config and output are separate from the borrowed card and time.
    unsafe {
        scheduler::anki_schedule_defaults(&mut config);
        let ok = scheduler::anki_schedule_review(
            &config,
            &scheduler::Card::default(),
            &time,
            3,
            &mut output,
        );
        esp_log_write(3, TAG, c"scheduler ready: %d\n".as_ptr(), ok as c_int);
    }
}
#[unsafe(no_mangle)]
extern "C" fn app_main() {
    wire();
    schedule();
    let mut db = ptr::null_mut();
    // The collection and journal probes use only existing read-only entry points.
    // SAFETY: paths are static. Only a successful open is used and closed once.
    // The scan has no callback and writes its count to a separate local.
    unsafe {
        if collection::anki_collection_open(c"/sdcard/inkboy/collection.anki2".as_ptr(), &mut db)
            == 0
        {
            let mut config = deck_config::DeckConfig::default();
            deck_config::anki_deck_config_read(db, 1, &mut config);
            sqlite3_close(db);
        }
        let mut length = 0;
        let status = journal::anki_journal_scan(
            c"/sdcard/inkboy/reviews.log".as_ptr(),
            None,
            ptr::null_mut(),
            &mut length,
        );
        esp_log_write(3, TAG, c"journal status: %d\n".as_ptr(), status as c_int);
    }
}
