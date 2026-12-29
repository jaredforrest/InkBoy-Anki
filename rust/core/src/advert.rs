//! Length-prefixed Bluetooth advertising data, with the scan response appended.
fn field(mut data: &[u8], kind: u8) -> Option<&[u8]> {
    while let Some((&len, rest)) = data.split_first() {
        if len == 0 {
            return None;
        }
        let (entry, next) = rest.split_at_checked(len as usize)?;
        if entry[0] == kind {
            return Some(&entry[1..]);
        }
        data = next;
    }
    None
}
pub(crate) fn gamepad(data: &[u8]) -> bool {
    let Some(service) = field(data, 3) else {
        return false;
    };
    service.starts_with(&[0x12, 0x18])
        && field(data, 9).or_else(|| field(data, 8)) == Some(b"ESP32 Gamepad")
}
#[test]
fn matches_hid_and_complete_or_short_name() {
    let full = b"\x03\x03\x12\x18\x0e\x09ESP32 Gamepad";
    assert!(gamepad(full));
    assert!(gamepad(b"\x03\x03\x12\x18\x0e\x08ESP32 Gamepad"));
    assert!(gamepad(
        b"\x02\x01\x06\x0e\x09ESP32 Gamepad\x03\x03\x12\x18"
    ));
    for n in 0..full.len() {
        assert!(!gamepad(&full[..n]));
    }
}
#[test]
fn rejects_incomplete_service_and_wrong_device() {
    for data in [
        &b"\x02\x03\x12\x0e\x09ESP32 Gamepad"[..],
        b"\x03\x03\x11\x18\x0e\x09ESP32 Gamepad",
        b"\x03\x03\x12\x18\x0e\x09ESP32 GamepaD",
        b"\x03\x03\x12\x18\xff\x09ESP32 Gamepad",
        b"\x03\x03\x12\x18\x0e\x08ESP32 Gamepad\x02\x09x",
        b"\x00",
        b"\x01",
        b"",
    ] {
        assert!(!gamepad(data));
    }
}
