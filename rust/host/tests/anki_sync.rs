//! Exercise the firmware's C ABI with the official Anki sync server over loopback.
//! The two SQL fixtures contain synthetic cards generated using official Anki.
use inkboy_core::{collection::Card, deck_config::DeckConfig, study_session::Session};
use inkboy_core::{review_record::Grade, sync_client::RefreshPaths, sync_wire::Request};
use libloading::Library;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    cell::UnsafeCell,
    ffi::{CStr, CString, c_char, c_int, c_void},
    io::Write,
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Child, Command, Stdio},
    ptr, slice, thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[path = "anki_sync/firmware.rs"]
mod firmware;
#[path = "anki_sync/merged.rs"]
mod merged;
#[path = "anki_sync/refresh.rs"]
mod refresh;
#[path = "anki_sync/review.rs"]
mod review;
#[path = "anki_sync/server.rs"]
mod server;
#[path = "anki_sync/transport.rs"]
mod transport;
use firmware::Firmware;
use server::*;
use transport::*;
fn path_c(path: &Path) -> CString {
    CString::new(path.as_os_str().as_encoded_bytes()).unwrap()
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}
fn millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}
struct Roundtrip<'a> {
    firmware: Firmware<'a>,
    root: &'a Path,
    key: &'a str,
    endpoint: &'a str,
    phone: std::path::PathBuf,
    snapshot: std::path::PathBuf,
    journal: std::path::PathBuf,
    snap: CString,
    log: CString,
    staging: CString,
    backup: CString,
    client: Client,
    adapter: &'a UnsafeCell<Adapter>,
}
impl Roundtrip<'_> {
    fn check_wire(&mut self) {
        let mut output: Vec<u8> = vec![];
        let head = CString::new(header(self.key)).unwrap();
        let payload = c"{\"v\":11,\"cv\":\"anki,26.11 (InkBoy-test),linux\"}";
        // SAFETY: The request is synchronous and the sink exclusively borrows output until it returns.
        let mut wire = |limit| unsafe {
            output.clear();
            (self.firmware.anki_send_request)(
                &self.client.transport,
                Request {
                    method: c"meta".as_ptr(),
                    header: head.as_ptr(),
                    json: payload.as_ptr(),
                    length: payload.to_bytes().len(),
                },
                limit,
                Some(sink),
                (&mut output as *mut Vec<u8>).cast(),
            )
        };
        assert!(!wire(1));
        // SAFETY: The first wire call returned, so no callback still borrows the adapter.
        unsafe {
            (*self.adapter.get()).truncate = true;
        }
        assert!(!wire(4096));
        // SAFETY: This single-threaded test changes the fault flag only between requests.
        unsafe {
            (*self.adapter.get()).truncate = false;
        }
        assert!(wire(4096));
        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap()["empty"],
            false
        );
    }
}
fn prepare_collections(root: &Path, endpoint: &str) -> (String, std::path::PathBuf) {
    assert_ne!(login(endpoint, "wrong").0, 200);
    let (status, body) = login(endpoint, "disposable-test-password");
    assert_eq!(status, 200);
    let key = serde_json::from_slice::<Value>(&decoded(&body)).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let base = root.join("base.anki2");
    let test_time = now();
    fixture(
        &base,
        concat!(
            include_str!("fixtures/anki/schema.sql"),
            include_str!("fixtures/anki/common.sql"),
            include_str!("fixtures/anki/base.sql"),
            include_str!("fixtures/anki/indexes.sql")
        ),
        test_time,
    );
    let phone = root.join("phone.anki2");
    fixture(
        &phone,
        concat!(
            include_str!("fixtures/anki/schema.sql"),
            include_str!("fixtures/anki/common.sql"),
            include_str!("fixtures/anki/phone.sql"),
            include_str!("fixtures/anki/indexes.sql")
        ),
        test_time,
    );
    upload(endpoint, &key, &base);
    (key, phone)
}

#[test]
#[ignore = "requires official Anki server and firmware library: standalone/run_host_tests.nu"]
fn official_server_review_roundtrip() {
    // SAFETY: The runner links native.so from the trusted local firmware and its bundled codecs.
    let lib = unsafe { Library::new(std::env::var_os("INKBOY_NATIVE_LIB").unwrap()).unwrap() };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_server, endpoint) = start_server(root);
    let (key, phone) = prepare_collections(root, &endpoint);
    let adapter = UnsafeCell::new(Adapter::new(endpoint.clone()));
    let key_c = CString::new(key.clone()).unwrap();
    let client = Client {
        transport: Transport {
            context: adapter.get().cast(),
            open: connect,
            read,
            close,
        },
        key: key_c.as_ptr(),
        session: c"rust-device-1".as_ptr(),
    };
    let snapshot = root.join("snapshot.anki2");
    let journal = root.join("reviews.log");
    let (snap, log, staging, backup) = (
        path_c(&snapshot),
        path_c(&journal),
        path_c(&root.join("staging.anki2")),
        path_c(&root.join("backup.anki2")),
    );
    let mut sync = Roundtrip {
        // SAFETY: The freshly built library matches these ABI declarations and outlives sync.
        firmware: unsafe { Firmware::load(&lib) },
        root,
        key: &key,
        endpoint: &endpoint,
        phone,
        snapshot,
        journal,
        snap,
        log,
        staging,
        backup,
        client,
        adapter: &adapter,
    };
    sync.check_wire();
    sync.check_path_rejection();
    sync.download();
    sync.review();
    sync.resume();
    sync.interrupted_push();
    sync.check_merged();
    sync.grade_leech();
    sync.sync_leech();
    sync.repair();
}
