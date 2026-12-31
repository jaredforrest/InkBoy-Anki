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
    let mut ctx = Context {
        endpoint: c"https://sync.ankiweb.net".as_ptr(),
        client: ptr::null_mut(),
        redirect: [0; 128],
        active_endpoint: [0; 128],
    };
    // Keep the SDK callbacks in the link check without sending a request.
    let transport = core::hint::black_box(unsafe { anki_esp_transport(&mut ctx) });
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
    let ok = unsafe {
        sync_wire::anki_wire_request(
            &fake,
            c"meta".as_ptr(),
            c"{}".as_ptr(),
            c"{}".as_ptr(),
            2,
            1024,
            Some(discard),
            ptr::null_mut(),
        )
    };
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
