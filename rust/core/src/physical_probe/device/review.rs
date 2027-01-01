use super::super::settings::Settings;
use super::{
    CStr, DISPLAY_DITHERED, ENOENT, LIVE, Ptr, TEST, Text, c_char, display_config_get,
    display_config_set, esp_log_write, fclose, fopen, memory, mount, ptr, unlink,
};
use crate::device_status::esp_timer_get_time;
use crate::{
    anki_ui::platform,
    collection::{Card, anki_card_clear},
    deck_config::DeckConfig,
    study_session::{
        Session, anki_study_close, anki_study_next, anki_study_open, anki_submit_grade,
    },
    sync_client::{Client, anki_refresh_collection},
    transport_policy::esp::{Context, test_transport},
};
mod cards;
pub(super) mod live;
const SNAPSHOT: &CStr = c"/sdcard/inkboy-test/collection.anki2";
const JOURNAL: &CStr = c"/sdcard/inkboy-test/reviews.log";
const NEXT: &CStr = c"/sdcard/inkboy-test/collection.new";
const PREVIOUS: &CStr = c"/sdcard/inkboy-test/collection.previous";
const DOWNLOAD: &CStr = c"/sdcard/inkboy-test/live.anki2";
const FONTS: &CStr = c"/sdcard/inkboy/fonts";
unsafe extern "C" {
    fn fgets(data: *mut c_char, size: i32, file: Ptr) -> *mut c_char;
    fn rmdir(path: Text) -> i32;
    fn __errno() -> *const i32;
    fn time(result: *mut i64) -> i64;
    fn inkboy_anki_current_millis() -> i64;
    fn anki_wifi_start(ssid: Text, password: Text) -> bool;
    fn anki_wifi_stop();
    fn screen_panel() -> *mut u8;
    fn screen_present(changed: bool) -> bool;
    fn vTaskDelay(ticks: u32);
}
fn start() -> i64 {
    esp_timer_get_time()
}
fn elapsed(t: i64) -> i64 {
    (start() - t) / 1000
}

fn load(live: bool) -> Option<Settings> {
    if !mount() {
        return None;
    }
    let path = if live { LIVE } else { TEST };
    let mut cfg = Settings::empty();
    // SAFETY: Paths are terminated and fgets receives the full line capacity. The file closes after the loop.
    unsafe {
        let file = fopen(path.as_ptr(), c"r".as_ptr());
        if file.is_null() {
            return None;
        }
        let mut line = [0; 256];
        while !fgets(line.as_mut_ptr(), 256, file).is_null() {
            cfg.line(CStr::from_ptr(line.as_ptr()).to_bytes());
        }
        fclose(file);
    }
    cfg.valid(live).then_some(cfg)
}

pub(super) fn cleanup() {
    let mut ok = true;
    // SAFETY: Cleanup uses fixed test paths and reads task-local errno only immediately after failures.
    unsafe {
        for path in [
            TEST,
            c"/sdcard/inkboy-test/test.cfg.tmp",
            SNAPSHOT,
            NEXT,
            PREVIOUS,
            JOURNAL,
            DOWNLOAD,
        ] {
            if unlink(path.as_ptr()) != 0 && *__errno() != ENOENT as i32 {
                ok = false
            }
        }
        rmdir(c"/sdcard/inkboy-test/fonts".as_ptr());
        if rmdir(c"/sdcard/inkboy-test".as_ptr()) != 0 && *__errno() != ENOENT as i32 {
            ok = false
        }
    }
    log!(3, c"CLEANUP %d\n", i32::from(ok));
}

struct Wifi;
impl Wifi {
    fn join(cfg: &Settings) -> Option<Self> {
        // SAFETY: The settings loader terminates both bounded fields and cfg outlives this synchronous join.
        unsafe { anki_wifi_start(cfg.ssid.as_ptr(), cfg.password.as_ptr()) }.then_some(Self)
    }
}
impl Drop for Wifi {
    fn drop(&mut self) {
        // SAFETY: This guard owns a successful connection and shuts it down once on drop.
        unsafe { anki_wifi_stop() }
    }
}

fn session() -> [u8; 14] {
    let mut id = *b"test-00000000\0";
    id[5..13].copy_from_slice(&platform::session()[..8]);
    id
}

fn refresh(cfg: &Settings, upload: bool) -> bool {
    let mut context = Context::direct();
    let id = session();
    let mut client = Client {
        transport: test_transport(&mut context, cfg.endpoint),
        key: cfg.key.as_ptr(),
        session: id.as_ptr().cast(),
    };
    let mut uploaded = 0;
    let t = start();
    // SAFETY: The client borrows the retained session and key. Paths are static and uploaded is writable.
    let ok = unsafe {
        anki_refresh_collection(
            &mut client,
            crate::sync_client::RefreshPaths {
                snapshot: SNAPSHOT.as_ptr(),
                journal: JOURNAL.as_ptr(),
                temporary: NEXT.as_ptr(),
                backup: PREVIOUS.as_ptr(),
            },
            &mut uploaded,
        )
    };
    let label = if upload {
        c"UPLOAD_SYNC"
    } else {
        c"INITIAL_SYNC"
    };
    log!(
        3,
        c"%s %d MS %lld uploaded %u\n",
        label.as_ptr(),
        i32::from(ok),
        elapsed(t),
        uploaded
    );
    memory(if upload { c"upload" } else { c"download" });
    ok
}
fn roundtrip(cfg: &Settings) {
    memory(c"before_wifi");
    let t = start();
    let Some(wifi) = Wifi::join(cfg) else {
        log!(1, c"TEST_WIFI_FAILED\n");
        return;
    };
    log!(3, c"WIFI_MS %lld\n", elapsed(t));
    memory(c"wifi");
    if !platform::time::sync(false) {
        log!(1, c"TEST_SNTP_FAILED\n");
        return;
    }
    if !refresh(cfg, false) {
        return;
    }
    drop(wifi);
    memory(c"offline");
    for (i, deck) in [c"Mandarin Bridge", c"Unit Conversions"]
        .into_iter()
        .enumerate()
    {
        if !cards::review(deck, i as u32) {
            return;
        }
    }
    if let Some(_wifi) = Wifi::join(cfg) {
        refresh(cfg, true);
    }
}
pub(super) fn local() {
    let Some(cfg) = load(false) else {
        log!(1, c"ANKI_TEST_CONFIG_FAILED\n");
        return;
    };
    let prior = display_config_get();
    let mut mono = prior;
    mono.mode = DISPLAY_DITHERED as u32;
    // SAFETY: The review task owns display updates and retains the local monochrome settings during the copy.
    unsafe {
        display_config_set(&mono);
        platform::install_json_allocator();
    }
    roundtrip(&cfg);
    memory(c"finished");
    // SAFETY: The saved display configuration remains live through restoration.
    unsafe { display_config_set(&prior) }
    log!(3, c"ANKI_TEST_FINISHED\n");
}
