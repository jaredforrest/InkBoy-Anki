use super::*;
#[test]
fn serial_framing_rejects_overflows_and_extra_arguments() {
    let mut serial = Line::new();
    for _ in 0..128 {
        assert!(serial.push(b'x').is_none())
    }
    for b in b"live\r\n" {
        assert!(serial.push(*b).is_none())
    }
    for b in b"bench-dither" {
        assert!(serial.push(*b).is_none())
    }
    assert_eq!(
        parse(serial.push(b'\n').unwrap()),
        Some(Command::Benchmark(true))
    );
    assert_eq!(
        parse(b"put test.cfg 128"),
        Some(Command::Put(b"test.cfg", 128))
    );
    assert_eq!(parse(b"put test.cfg -1"), None);
    assert_eq!(parse(b"put test.cfg 32 live"), None);
    assert_eq!(parse(b"cleanup\0extra"), None);
}
#[test]
fn only_exact_config_and_font_uploads_are_accepted() {
    let mut out = [0; 128];
    for name in [
        b"../test.cfg".as_slice(),
        b"font-10",
        b"font-10.ibf.tmp",
        b"font-60.ibf",
        b"font-10/../../standalone.cfg",
        b"font-20.ibf\0",
    ] {
        assert!(destination(name, 1, &mut out).is_none());
    }
    assert_eq!(destination(b"test.cfg", 1, &mut out), Some(TEST));
    assert_eq!(destination(b"standalone.cfg", 1, &mut out), Some(LIVE));
    assert_eq!(
        destination(b"font-64.ibf", MAX_UPLOAD, &mut out),
        Some(c"/sdcard/inkboy/fonts/font-64.ibf")
    );
    assert!(destination(b"test.cfg", MAX_UPLOAD + 1, &mut out).is_none());
    assert!(destination(b"test.cfg", 0, &mut out).is_none());
}
#[test]
fn fake_serial_short_reads_timeouts_and_disk_errors() {
    let mut reads = 0;
    let mut bytes = 0;
    let received = transfer(
        1100,
        |buf| {
            reads += 1;
            buf.fill(42);
            buf.len().min(300) as i32
        },
        |data| {
            assert!(data.iter().all(|b| *b == 42));
            bytes += data.len();
            data.len()
        },
    );
    assert_eq!((received, bytes, reads), (1100, 1100, 4));
    assert_eq!(transfer(1024, |_| -1, |_| unreachable!()), 0);
    assert_eq!(transfer(1, |_| 2, |_| unreachable!()), 0);
    assert_eq!(transfer(7, |_| 7, |_| 6), 0);
}
#[cfg(not(feature = "physical-baseline"))]
#[test]
fn local_test_server_is_limited_to_the_disposable_lan() {
    let mut cfg = settings::Settings::empty();
    cfg.line(b"ssid=fixture\r\n");
    assert!(!cfg.valid(true));
    cfg.line(b"key=fake-only");
    cfg.line(b"password=b=c");
    assert!(cfg.valid(true) && !cfg.valid(false));
    for bad in [
        b"endpoint=http://192.168.1.2@evil.example".as_slice(),
        b"endpoint=http://192.168.1.1.example",
        b"endpoint=http://192.168.1.300",
        b"endpoint=http://192.168.1.22:65536",
        b"endpoint=http://192.168.2.5",
    ] {
        cfg.line(bad);
        assert!(!cfg.valid(false));
    }
    for url in [
        b"endpoint=http://192.168.1.7/".as_slice(),
        b"endpoint=http://192.168.1.23:8080/anki",
    ] {
        cfg.line(url);
        assert!(cfg.valid(false));
    }
    cfg.line(b"endpoint=http://192.168.1.23:8080");
    assert!(cfg.valid(false));
    assert_eq!(unsafe { CStr::from_ptr(cfg.password.as_ptr()) }, c"b=c");
}
#[cfg(feature = "physical-baseline")]
#[test]
fn baseline_excludes_sync_commands() {
    for command in [b"anki".as_slice(), b"live", b"cleanup"] {
        assert!(parse(command).is_none())
    }
}
