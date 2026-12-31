use super::*;
pub(super) struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub(super) fn start_server(root: &Path) -> (Server, String) {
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
pub(super) fn request(endpoint: &str, method: &str, header: &str, body: &[u8]) -> (i32, Vec<u8>) {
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
pub(super) fn header(key: &str) -> String {
    json!({"v":11,"k":key,"s":"oracle-reference","c":"InkBoy-test"}).to_string()
}
pub(super) fn encoded(value: &Value) -> Vec<u8> {
    zstd::stream::encode_all(value.to_string().as_bytes(), 3).unwrap()
}
pub(super) fn decoded(bytes: &[u8]) -> Vec<u8> {
    zstd::stream::decode_all(bytes).unwrap()
}
pub(super) fn login(endpoint: &str, password: &str) -> (i32, Vec<u8>) {
    request(
        endpoint,
        "hostKey",
        &header(""),
        &encoded(&json!({"u":"test","p":password})),
    )
}
pub(super) fn fixture(path: &Path, sql: &str, test_time: i64) {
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
    db.execute(
        "update cards set mod=mod+?1, due=case when queue=1 then due+?1 else due end,
         data=case when json_type(data,'$.lrt') is not null
              then json_set(data,'$.lrt',json_extract(data,'$.lrt')+?1) else data end",
        [delta],
    ).unwrap();
    db.execute("update notes set mod=mod+?1", [delta]).unwrap();
    db.execute("update revlog set id=id+?1", [delta * 1000])
        .unwrap();

    assert_eq!(
        db.query_row("pragma quick_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
}
pub(super) fn upload(endpoint: &str, key: &str, path: &Path) {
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
