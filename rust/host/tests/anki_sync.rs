//! Exercise the firmware's C ABI with the official Anki sync server over loopback.
//! The two SQL fixtures contain synthetic cards generated using official Anki.
use inkboy_core::{collection::Card, deck_config::DeckConfig, study_session::Session};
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

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn start_server(root: &Path) -> (Server, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut command = if let Some(server) = std::env::var_os("ANKI_SYNC_SERVER") {
        Command::new(server)
    } else {
        let mut cmd = Command::new(std::env::var_os("PYTHON").unwrap_or_else(|| "python3".into()));
        cmd.args(["-m", "anki.syncserver"]);
        cmd
    };
    let server = Server(
        command
            .env("SYNC_HOST", "127.0.0.1")
            .env("SYNC_PORT", port.to_string())
            .env("SYNC_BASE", root.join("server"))
            .env("SYNC_USER1", "test:disposable-test-password")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    for _ in 0..100 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return (server, format!("http://127.0.0.1:{port}"));
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("Anki sync server failed to start");
}
fn request(endpoint: &str, method: &str, header: &str, body: &[u8]) -> (i32, Vec<u8>) {
    let mut child = Command::new("curl")
        .args([
            "-q",
            "--silent",
            "--show-error",
            "--max-time",
            "30",
            "--noproxy",
            "*",
            "--proto",
            "=http",
            "--header",
            &format!("anki-sync: {header}"),
            "--data-binary",
            "@-",
            "--write-out",
            "%{http_code}",
        ])
        .arg(format!("{endpoint}/sync/{method}"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(body).unwrap();
    let mut output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let code = String::from_utf8(output.stdout.split_off(output.stdout.len() - 3))
        .unwrap()
        .parse()
        .unwrap();
    (code, output.stdout)
}
fn header(key: &str) -> String {
    json!({"v":11,"k":key,"s":"oracle-reference","c":"InkBoy-test"}).to_string()
}
fn encoded(value: &Value) -> Vec<u8> {
    zstd::stream::encode_all(value.to_string().as_bytes(), 3).unwrap()
}
fn decoded(bytes: &[u8]) -> Vec<u8> {
    zstd::stream::decode_all(bytes).unwrap()
}
fn login(endpoint: &str, password: &str) -> (i32, Vec<u8>) {
    request(
        endpoint,
        "hostKey",
        &header(""),
        &encoded(&json!({"u":"test","p":password})),
    )
}
fn fixture(path: &Path, sql: &str, test_time: i64) {
    let db = Connection::open(path).unwrap();
    db.create_collation("unicase", |a, b| a.to_lowercase().cmp(&b.to_lowercase()))
        .unwrap();
    db.execute_batch(sql).unwrap();
    // Keep the recorded relationship between the two snapshots, while
    // placing the synthetic study day at the time the test is run.
    let delta = test_time - 60 - 1798015311;
    let study_start = (test_time - 4 * 3600).div_euclid(86400) * 86400 + 4 * 3600;
    db.execute(
        "update col set crt=?1, mod=mod+?2, scm=scm+?2, ls=ls+?2",
        [study_start, delta * 1000],
    )
    .unwrap();
    db.execute("update cards set mod=mod+?1, due=case when queue=1 then due+?1 else due end, data=case when json_type(data,'$.lrt') is not null then json_set(data,'$.lrt',json_extract(data,'$.lrt')+?1) else data end", [delta]).unwrap();
    db.execute("update notes set mod=mod+?1", [delta]).unwrap();
    db.execute("update revlog set id=id+?1", [delta * 1000])
        .unwrap();

    assert_eq!(
        db.query_row("pragma quick_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
}
fn upload(endpoint: &str, key: &str, path: &Path) {
    let raw = std::fs::read(path).unwrap();
    let (status, response) = request(
        endpoint,
        "upload",
        &header(key),
        &zstd::stream::encode_all(raw.as_slice(), 3).unwrap(),
    );
    assert_eq!(status, 200);
    let response = decoded(&response);
    assert_eq!(response, b"OK");
}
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
#[repr(C)]
struct Transport {
    context: *mut c_void,
    open: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *const c_char,
        *const c_void,
        usize,
    ) -> c_int,
    read: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> c_int,
    close: unsafe extern "C" fn(*mut c_void),
}
#[repr(C)]
struct Client {
    transport: Transport,
    key: *const c_char,
    session: *const c_char,
}
struct Adapter {
    endpoint: String,
    response: Vec<u8>,
    offset: usize,
    drop_finish: bool,
    drop_current: bool,
    truncate: bool,
    downloads: usize,
}
unsafe extern "C" fn connect(
    ctx: *mut c_void,
    method: *const c_char,
    head: *const c_char,
    data: *const c_void,
    len: usize,
) -> c_int {
    let adapter = unsafe { &mut *ctx.cast::<Adapter>() };
    let method = unsafe { CStr::from_ptr(method) }.to_str().unwrap();
    if method == "download" {
        adapter.downloads += 1;
    }
    let head = unsafe { CStr::from_ptr(head) }.to_str().unwrap();
    let body = unsafe { slice::from_raw_parts(data.cast::<u8>(), len) };
    let (code, response) = request(&adapter.endpoint, method, head, body);
    adapter.response = response;
    adapter.offset = 0;
    adapter.drop_current = adapter.drop_finish && method == "finish";
    if adapter.drop_current {
        adapter.drop_finish = false;
    }
    if adapter.truncate {
        adapter.response.truncate(adapter.response.len() / 2);
    }
    code
}
unsafe extern "C" fn read(ctx: *mut c_void, buffer: *mut c_void, capacity: usize) -> c_int {
    let adapter = unsafe { &mut *ctx.cast::<Adapter>() };
    if adapter.drop_current {
        return -1;
    }
    let count = (adapter.response.len() - adapter.offset)
        .min(capacity)
        .min(251);
    unsafe {
        ptr::copy_nonoverlapping(
            adapter.response.as_ptr().add(adapter.offset),
            buffer.cast(),
            count,
        );
    }
    adapter.offset += count;
    count as c_int
}
unsafe extern "C" fn close(_: *mut c_void) {}
unsafe extern "C" fn sink(ctx: *mut c_void, buffer: *const c_void, len: usize) -> bool {
    unsafe {
        (&mut *ctx.cast::<Vec<u8>>()).extend_from_slice(slice::from_raw_parts(buffer.cast(), len));
    }
    true
}
macro_rules! symbol {
    ($lib:expr,$name:ident,$type:ty) => {
        let $name = unsafe {
            $lib.get::<$type>(concat!(stringify!($name), "\0").as_bytes())
                .unwrap()
        };
    };
}
#[test]
#[ignore = "requires official Anki server and firmware library: standalone/run_host_tests.sh"]
fn official_server_review_roundtrip() {
    let lib = unsafe { Library::new(std::env::var_os("INKBOY_NATIVE_LIB").unwrap()).unwrap() };
    symbol!(
        lib,
        anki_sync_download,
        unsafe extern "C" fn(*mut Client, *const c_char) -> bool
    );
    symbol!(
        lib,
        anki_sync_confirm,
        unsafe extern "C" fn(*const c_char, *const c_char) -> bool
    );
    symbol!(
        lib,
        anki_sync_push,
        unsafe extern "C" fn(*mut Client, *const c_char, *const c_char, *mut u32) -> bool
    );
    symbol!(
        lib,
        anki_sync_recover_snapshot,
        unsafe extern "C" fn(*const c_char, *const c_char) -> bool
    );
    symbol!(
        lib,
        anki_sync_refresh,
        unsafe extern "C" fn(
            *mut Client,
            *const c_char,
            *const c_char,
            *const c_char,
            *const c_char,
            *mut u32,
        ) -> bool
    );
    symbol!(
        lib,
        anki_study_open,
        unsafe extern "C" fn(*mut Session, *const c_char, *const c_char, i64, c_int) -> c_int
    );
    symbol!(
        lib,
        anki_study_next,
        unsafe extern "C" fn(*mut Session, *const c_char, *mut Card, *mut DeckConfig) -> c_int
    );
    symbol!(
        lib,
        anki_study_grade,
        unsafe extern "C" fn(
            *mut Session,
            *const c_char,
            *mut Card,
            *const DeckConfig,
            i64,
            u32,
            u32,
        ) -> bool
    );
    symbol!(lib, anki_study_close, unsafe extern "C" fn(*mut Session));
    symbol!(lib, anki_card_clear, unsafe extern "C" fn(*mut Card));
    symbol!(
        lib,
        anki_collection_open,
        unsafe extern "C" fn(*const c_char, *mut *mut c_void) -> c_int
    );
    symbol!(
        lib,
        anki_collection_card,
        unsafe extern "C" fn(*mut c_void, i64, *mut Card) -> c_int
    );
    symbol!(
        lib,
        sqlite3_close,
        unsafe extern "C" fn(*mut c_void) -> c_int
    );
    symbol!(
        lib,
        anki_deck_config_read,
        unsafe extern "C" fn(*mut c_void, i64, *mut DeckConfig) -> c_int
    );
    symbol!(
        lib,
        anki_wire_request,
        unsafe extern "C" fn(
            *const Transport,
            *const c_char,
            *const c_char,
            *const c_char,
            usize,
            usize,
            unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> bool,
            *mut c_void,
        ) -> bool
    );
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_server, endpoint) = start_server(root);
    assert_ne!(login(&endpoint, "wrong").0, 200);
    let (status, body) = login(&endpoint, "disposable-test-password");
    assert_eq!(status, 200);
    let key = serde_json::from_slice::<Value>(&decoded(&body)).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let base = root.join("base.anki2");
    let test_time = now();
    fixture(&base, include_str!("fixtures/anki/base.sql"), test_time);
    let phone = root.join("phone.anki2");
    fixture(&phone, include_str!("fixtures/anki/phone.sql"), test_time);
    upload(&endpoint, &key, &base);
    let adapter = UnsafeCell::new(Adapter {
        endpoint: endpoint.clone(),
        response: vec![],
        offset: 0,
        drop_finish: false,
        drop_current: false,
        truncate: false,
        downloads: 0,
    });
    let key_c = CString::new(key.clone()).unwrap();
    let mut client = Client {
        transport: Transport {
            context: adapter.get().cast(),
            open: connect,
            read,
            close,
        },
        key: key_c.as_ptr(),
        session: c"rust-device-1".as_ptr(),
    };
    let mut output: Vec<u8> = vec![];
    let head = CString::new(header(&key)).unwrap();
    let payload = c"{\"v\":11,\"cv\":\"anki,26.11 (InkBoy-test),linux\"}";
    let mut wire = |limit| unsafe {
        output.clear();
        anki_wire_request(
            &client.transport,
            c"meta".as_ptr(),
            head.as_ptr(),
            payload.as_ptr(),
            payload.to_bytes().len(),
            limit,
            sink,
            (&mut output as *mut Vec<u8>).cast(),
        )
    };
    assert!(!wire(1));
    unsafe {
        (*adapter.get()).truncate = true;
    }
    assert!(!wire(4096));
    unsafe {
        (*adapter.get()).truncate = false;
    }
    assert!(wire(4096));
    assert_eq!(
        serde_json::from_slice::<Value>(&output).unwrap()["empty"],
        false
    );
    let snapshot = root.join("snapshot.anki2");
    let journal = root.join("reviews.log");
    let (snap, log, staging, backup) = (
        path_c(&snapshot),
        path_c(&journal),
        path_c(&root.join("staging.anki2")),
        path_c(&root.join("backup.anki2")),
    );
    let mut uploaded = 0;
    unsafe {
        assert!(anki_sync_download(&mut client, snap.as_ptr()));
        assert!(!anki_sync_download(&mut client, snap.as_ptr()));
        // A corrupt current file must never prevent recovery from a good backup.
        let backup_path = root.join("backup.anki2");
        std::fs::copy(&snapshot, &backup_path).unwrap();
        std::fs::write(&snapshot, b"corrupt snapshot").unwrap();
        assert!(anki_sync_recover_snapshot(snap.as_ptr(), backup.as_ptr()));
        assert!(!backup_path.exists());
        assert!(
            Connection::open(&snapshot)
                .unwrap()
                .query_row("select count(*) from cards", [], |r| r.get::<_, i64>(0))
                .unwrap()
                > 0
        );
        let invalid = root.join("invalid.anki2");
        let invalid_c = path_c(&invalid);
        std::fs::write(&invalid, b"invalid backup").unwrap();
        assert!(!anki_sync_recover_snapshot(
            invalid_c.as_ptr(),
            backup.as_ptr()
        ));
        assert!(invalid.exists());
        let mut session: Session = std::mem::zeroed();
        let mut card: Card = std::mem::zeroed();
        let mut config = DeckConfig::default();
        assert_eq!(
            anki_study_open(&mut session, snap.as_ptr(), log.as_ptr(), now(), 0),
            0
        );
        for (deck, layout) in [
            (
                c"General Knowledge",
                c"inkboy:v2:front=text(0);back=text(1)",
            ),
            (c"Automatic Basic", c"inkboy:v1:front=0;back=1"),
        ] {
            assert_eq!(
                anki_study_next(&mut session, deck.as_ptr(), &mut card, &mut config),
                0
            );
            assert_eq!(CStr::from_ptr(card.layout.as_ptr()), layout);
            anki_card_clear(&mut card);
        }
        let db = Connection::open(&snapshot).unwrap();
        let reverse:i64=db.query_row("select c.id from cards c join notes n on n.id=c.nid where n.flds='one'||char(31)||'uno' and c.ord=1",[],|r|r.get(0)).unwrap();
        drop(db);
        let mut native = ptr::null_mut();
        assert_eq!(anki_collection_open(snap.as_ptr(), &mut native), 0);
        assert_eq!(anki_collection_card(native, reverse, &mut card), 0);
        assert_eq!(
            CStr::from_ptr(card.layout.as_ptr()),
            c"inkboy:v1:front=1;back=0"
        );
        anki_card_clear(&mut card);
        assert_eq!(sqlite3_close(native), 0);
        assert_eq!(
            anki_study_next(
                &mut session,
                c"Unit Conversions".as_ptr(),
                &mut card,
                &mut config
            ),
            0
        );
        assert_eq!(
            CStr::from_ptr(card.fields).to_str().unwrap(),
            "15 ml\x1f1.01 tbsp"
        );
        assert_eq!(config.new_per_day, 20);
        assert_eq!(config.reviews_per_day, 200);
        assert_eq!(&config.scheduler.learning_steps[..2], &[60, 600]);
        assert!((config.scheduler.desired_retention - 0.9).abs() < 0.0001);
        assert!(anki_study_grade(
            &mut session,
            log.as_ptr(),
            &mut card,
            &config,
            millis(),
            3,
            2000
        ));
        anki_card_clear(&mut card);
        anki_study_close(&mut session);
        assert_eq!(
            anki_study_open(&mut session, snap.as_ptr(), log.as_ptr(), now(), 0),
            0
        );
        assert_eq!(
            anki_study_next(
                &mut session,
                c"Unit Conversions".as_ptr(),
                &mut card,
                &mut config
            ),
            0
        );
        assert_eq!(
            CStr::from_ptr(card.fields).to_str().unwrap(),
            "43 °F\x1f6.11 °C"
        );
        anki_card_clear(&mut card);
        anki_study_close(&mut session);
        assert!(!anki_sync_confirm(snap.as_ptr(), log.as_ptr()));
        upload(&endpoint, &key, &phone);
        assert!(!anki_sync_push(
            &mut client,
            snap.as_ptr(),
            log.as_ptr(),
            &mut uploaded
        ));
        (*adapter.get()).drop_finish = true;
        assert!(!anki_sync_refresh(
            &mut client,
            snap.as_ptr(),
            log.as_ptr(),
            staging.as_ptr(),
            backup.as_ptr(),
            &mut uploaded
        ));
        assert!(journal.exists());
        assert!(anki_sync_refresh(
            &mut client,
            snap.as_ptr(),
            log.as_ptr(),
            staging.as_ptr(),
            backup.as_ptr(),
            &mut uploaded
        ));
        assert_eq!(uploaded, 0);
        assert!(!journal.exists());
        let db = Connection::open(&snapshot).unwrap();
        assert_eq!(
            db.query_row("select count(*) from revlog", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            3
        );
        assert_eq!(db.query_row("select count(*) from cards c join notes n on n.id=c.nid where n.flds in ('15 ml'||char(31)||'1.01 tablespoons','43 °F'||char(31)||'6.11 °C') and c.reps=1",[],|r|r.get::<_,i64>(0)).unwrap(),2);
        let deck_id:i64=db.query_row("select did from cards c join notes n on n.id=c.nid where n.flds='15 ml'||char(31)||'1.01 tablespoons'",[],|r|r.get(0)).unwrap();
        assert_eq!(anki_collection_open(snap.as_ptr(), &mut native), 0);
        assert_eq!(anki_deck_config_read(native, deck_id, &mut config), 0);
        assert_eq!(config.new_studied, 2);
        assert_eq!(sqlite3_close(native), 0);
        let (queue, remaining, data): (i32, i32, String) = db.query_row(
            "select c.queue,c.left,c.data from cards c join notes n on n.id=c.nid where n.flds='15 ml'||char(31)||'1.01 tablespoons'",
            [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
        assert_eq!((queue, remaining), (1, 1));
        assert!(
            (serde_json::from_str::<Value>(&data).unwrap()["s"]
                .as_f64()
                .unwrap()
                - 2.3065)
                .abs()
                < 0.0001
        );
        drop(db);
        assert_eq!(
            anki_study_open(&mut session, snap.as_ptr(), log.as_ptr(), now(), 0),
            0
        );
        assert_eq!(
            anki_study_next(
                &mut session,
                c"Mandarin Bridge".as_ptr(),
                &mut card,
                &mut config
            ),
            0
        );
        assert!(anki_study_grade(
            &mut session,
            log.as_ptr(),
            &mut card,
            &config,
            millis() + 1,
            1,
            2000
        ));
        anki_card_clear(&mut card);
        anki_study_close(&mut session);
        let previous_downloads = (*adapter.get()).downloads;
        assert!(anki_sync_refresh(
            &mut client,
            snap.as_ptr(),
            log.as_ptr(),
            staging.as_ptr(),
            backup.as_ptr(),
            &mut uploaded
        ));
        assert_eq!(uploaded, 1);
        assert_eq!((*adapter.get()).downloads - previous_downloads, 1);
        let db = Connection::open(&snapshot).unwrap();
        assert_eq!(db.query_row("select queue from cards c join notes n on n.id=c.nid where n.flds='什么'||char(31)||'what?'",[],|r|r.get::<_,i64>(0)).unwrap(),-1);
        assert!(
            db.query_row(
                "select tags from notes where flds='什么'||char(31)||'what?'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap()
            .contains("leech")
        );
        drop(db);
        // A readable col row is not enough: a snapshot with missing review
        // data must be replaced even when the server metadata is unchanged.
        let damaged = Connection::open(&snapshot).unwrap();
        damaged
            .create_collation("unicase", |a, b| a.to_lowercase().cmp(&b.to_lowercase()))
            .unwrap();
        damaged.execute("drop table revlog", []).unwrap();
        drop(damaged);
        std::fs::remove_file(root.join("backup.anki2")).unwrap();
        let previous_downloads = (*adapter.get()).downloads;
        assert!(anki_sync_refresh(
            &mut client,
            snap.as_ptr(),
            log.as_ptr(),
            staging.as_ptr(),
            backup.as_ptr(),
            &mut uploaded
        ));
        assert_eq!(uploaded, 0);
        assert_eq!((*adapter.get()).downloads - previous_downloads, 1);
        let repaired = Connection::open(&snapshot).unwrap();
        assert!(
            repaired
                .query_row("select count(*) from revlog", [], |r| r.get::<_, i64>(0))
                .unwrap()
                > 0
        );
    }
}
