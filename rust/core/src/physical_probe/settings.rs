use super::CStr;
use core::ffi::c_char;
pub(super) struct Settings {
    pub ssid: [c_char; 33],
    pub password: [c_char; 65],
    pub endpoint: [c_char; 128],
    pub key: [c_char; 129],
}
impl Settings {
    pub fn empty() -> Self {
        Self {
            ssid: [0; 33],
            password: [0; 65],
            endpoint: [0; 128],
            key: [0; 129],
        }
    }
    pub fn line(&mut self, line: &[u8]) {
        let line = line
            .split(|b| matches!(b, b'\r' | b'\n'))
            .next()
            .unwrap_or_default();
        let Some(i) = line.iter().position(|&b| b == b'=') else {
            return;
        };
        let dest: &mut [c_char] = match &line[..i] {
            b"ssid" => &mut self.ssid,
            b"password" => &mut self.password,
            b"endpoint" => &mut self.endpoint,
            b"key" => &mut self.key,
            _ => return,
        };
        let value = &line[i + 1..];
        if value.len() < dest.len() && !value.contains(&0) {
            for (d, &b) in dest.iter_mut().zip(value) {
                *d = b as c_char
            }
            dest[value.len()] = 0;
        }
    }
    pub fn valid(&self, live: bool) -> bool {
        self.ssid[0] != 0
            && self.key[0] != 0
            && (live || CStr::from_bytes_until_nul(&self.endpoint.map(|byte| byte as u8))
                .is_ok_and(|endpoint| local(endpoint.to_bytes())))
    }
}

// Plain HTTP is confined to disposable servers on this one private subnet.
// Reject userinfo, DNS suffixes and ports outside the TCP range.
pub(crate) fn local(endpoint: &[u8]) -> bool {
    let Some(rest) = endpoint.strip_prefix(b"http://192.168.1.") else {
        return false;
    };
    let Ok(host) = core::str::from_utf8(rest) else {
        return false;
    };
    let authority = host.split_once('/').map_or(host, |(prefix, _)| prefix);
    let mut parts = authority.split(':');
    let octet = parts.next().unwrap_or_default();
    if octet.is_empty()
        || octet.starts_with('0')
        || !octet.bytes().all(|b| b.is_ascii_digit())
        || !matches!(octet.parse::<u8>(), Ok(1..=254))
    {
        return false;
    }
    if let Some(port) = parts.next() {
        if !port.bytes().all(|b| b.is_ascii_digit()) || !matches!(port.parse::<u16>(), Ok(1..)) {
            return false;
        }
    }
    parts.next().is_none()
}
