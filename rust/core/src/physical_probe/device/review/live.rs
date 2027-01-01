//! The live probe can request metadata and download a snapshot. It never
//! uploads reviews or writes to the production collection.
use super::{
    Card, Client, Context, DOWNLOAD, Ptr, Settings, Wifi, anki_card_clear, cards, elapsed,
    esp_log_write, load, memory, platform, ptr, session, start, unlink,
};
use crate::{
    collection::{anki_collection_card, anki_collection_open},
    deck_config::Statement,
    review_record::{Json, cJSON_GetObjectItemCaseSensitive, cJSON_Parse},
    sync_client::{anki_sync_download, anki_sync_json},
    transport_policy::esp::anki_esp_transport,
};
unsafe extern "C" {
    fn cJSON_IsTrue(value: Ptr) -> i32;
    fn sqlite3_close(db: Ptr) -> i32;
    fn sqlite3_column_int64(stmt: Ptr, column: i32) -> i64;
}

fn meta(client: &mut Client) -> bool {
    // SAFETY: Static JSON text is terminated. Both owning guards outlive the borrowed response field.
    unsafe {
        let Some(request) = Json::new(cJSON_Parse(
            c"{\"v\":11,\"cv\":\"anki,26.11 (InkBoy-dev),linux\"}".as_ptr(),
        )) else {
            return false;
        };
        let Some(response) = Json::new(anki_sync_json(client, c"meta".as_ptr(), request.0)) else {
            return false;
        };
        cJSON_IsTrue(cJSON_GetObjectItemCaseSensitive(
            response.0,
            c"cont".as_ptr(),
        )) != 0
    }
}
fn download(cfg: &Settings) -> bool {
    let mut context = Context::direct();
    let id = session();
    let mut client = Client {
        // SAFETY: The transport uses the local context only for synchronous operations before download returns.
        transport: unsafe { anki_esp_transport(&mut context) },
        key: cfg.key.as_ptr(),
        session: id.as_ptr().cast(),
    };
    let t = start();
    let ok = meta(&mut client);
    log!(3, c"LIVE_META %d MS %lld\n", i32::from(ok), elapsed(t));
    memory(c"live_meta");
    if !ok {
        return false;
    }
    // SAFETY: The fixed download path is terminated and the probe owns its scratch file.
    unsafe {
        unlink(DOWNLOAD.as_ptr());
    }
    let t = start();
    // SAFETY: The client retains key, session and transport context through the synchronous download.
    let ok = unsafe { anki_sync_download(&mut client, DOWNLOAD.as_ptr()) };
    log!(3, c"LIVE_DOWNLOAD %d MS %lld\n", i32::from(ok), elapsed(t));
    memory(c"live_download");
    ok
}

fn database() -> bool {
    let mut db = ptr::null_mut();
    // SAFETY: The statement borrows the open database and drops before close. Each loaded card is cleared.
    unsafe {
        if anki_collection_open(DOWNLOAD.as_ptr(), &mut db) != 0 {
            return false;
        }
        let mut rendered = 0u32;
        let mut ok = false;
        if let Ok(stmt) =
            Statement::prepare(db, c"SELECT min(id) FROM cards GROUP BY did LIMIT 6", None)
        {
            loop {
                let status = stmt.step();
                if status != 100 {
                    ok = status == 101;
                    break;
                }
                let mut card: Card = core::mem::zeroed();
                if anki_collection_card(db, sqlite3_column_int64(stmt.0, 0), &mut card) != 0 {
                    break;
                }
                let drawn = cards::render(&card, rendered, true);
                anki_card_clear(&mut card);
                if !drawn {
                    break;
                }
                rendered += 1;
            }
        }
        sqlite3_close(db);
        log!(3, c"LIVE_RENDERED_DECKS %u\n", rendered);
        ok && rendered != 0
    }
}

pub(in super::super) fn run() {
    let Some(cfg) = load(true) else {
        log!(1, c"LIVE_CONFIG_FAILED\n");
        return;
    };
    memory(c"before_live_tls");
    let Some(wifi) = Wifi::join(&cfg) else {
        log!(1, c"LIVE_WIFI_FAILED\n");
        return;
    };
    if !platform::time::sync(true) {
        log!(1, c"LIVE_SNTP_FAILED\n");
        return;
    }
    let downloaded = download(&cfg);
    drop(wifi);
    memory(c"live_offline");
    let ok = downloaded && database();
    log!(3, c"LIVE_TEST_FINISHED %d\n", i32::from(ok));
}
