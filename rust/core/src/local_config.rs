//! Parse the portable standalone reviewer configuration without retaining credentials.
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};

#[repr(C)]
pub struct LocalConfig {
    pub ssid: [c_char; 33],
    pub password: [c_char; 65],
    pub key: [c_char; 129],
    pub timezone: [c_char; 96],
}
crate::target_abi::layout!(LocalConfig, LOCAL_CONFIG_T_SIZE, LOCAL_CONFIG_T_ALIGN,
    ssid => LOCAL_CONFIG_T_ssid,
    password => LOCAL_CONFIG_T_password,
    key => LOCAL_CONFIG_T_key,
    timezone => LOCAL_CONFIG_T_timezone,
);

fn wipe(bytes: &mut [c_char]) {
    for byte in bytes {
        // SAFETY: each byte is exclusively borrowed and aligned. Volatile
        // stores keep the clearing pass observable even at end of scope.
        unsafe { ptr::write_volatile(byte, 0) };
    }
}

impl LocalConfig {
    pub(crate) fn clear(&mut self) {
        wipe(&mut self.ssid);
        wipe(&mut self.password);
        wipe(&mut self.key);
        wipe(&mut self.timezone);
    }

    fn empty() -> Self {
        Self {
            ssid: [0; 33],
            password: [0; 65],
            key: [0; 129],
            timezone: [0; 96],
        }
    }

    fn line(&mut self, line: &[u8]) -> bool {
        let line = line
            .split(|b| *b == b'\r' || *b == b'\n')
            .next()
            .unwrap_or_default();
        if line.is_empty() || line[0] == b'#' {
            return true;
        }
        let Some(separator) = line.iter().position(|b| *b == b'=') else {
            return false;
        };
        let value = &line[separator + 1..];
        let destination: &mut [c_char] = match &line[..separator] {
            b"ssid" => &mut self.ssid,
            b"password" => &mut self.password,
            b"key" => &mut self.key,
            b"timezone" => &mut self.timezone,
            _ => return false,
        };
        if value.len() >= destination.len() {
            return false;
        }
        destination.fill(0);
        for (target, &byte) in destination.iter_mut().zip(value) {
            *target = byte as c_char;
        }
        true
    }

    fn valid(&self) -> bool {
        self.ssid[0] != 0 && self.key[0] != 0 && self.timezone[0] != 0
    }
}

unsafe extern "C" {
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fgets(buffer: *mut c_char, size: c_int, file: *mut c_void) -> *mut c_char;
    fn ferror(file: *mut c_void) -> c_int;
    fn feof(file: *mut c_void) -> c_int;
    fn fclose(file: *mut c_void) -> c_int;
}

/// # Safety
/// The output must be aligned, exclusively writable and disjoint
/// from the terminated path string for the entire read.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_anki_read_config(
    path: *const c_char,
    output: *mut LocalConfig,
) -> bool {
    if path.is_null() || output.is_null() {
        return false;
    }
    // SAFETY: initialize every field before forming a reference to the caller’s storage.
    unsafe { ptr::write(output, LocalConfig::empty()) };
    // SAFETY: the just-initialized output is exclusively borrowed until return.
    let config = unsafe { &mut *output };
    // SAFETY: the path and static read mode are live C strings during open.
    let file = unsafe { fopen(path, c"r".as_ptr()) };
    if file.is_null() {
        return false;
    }
    let mut line = [0 as c_char; 256];
    let mut ok = true;
    // SAFETY: the checked stream is open and the 256-byte array includes room for the terminator.
    while !unsafe { fgets(line.as_mut_ptr(), line.len() as c_int, file) }.is_null() {
        // SAFETY: a successful fgets terminated the line in bounds. The next read follows parsing.
        let bytes = unsafe { CStr::from_ptr(line.as_ptr()) }.to_bytes();
        // SAFETY: the stream remains open while checking whether a partial line ended at EOF.
        if (!bytes.contains(&b'\n') && unsafe { feof(file) } == 0) || !config.line(bytes) {
            ok = false;
            break;
        }
    }
    wipe(&mut line);
    // SAFETY: inspect this stream before releasing the only open handle exactly once.
    let read_error = unsafe { ferror(file) != 0 };
    // SAFETY: no line parsing or stream inspection remains after this close.
    let closed = unsafe { fclose(file) == 0 };
    if !ok || read_error || !closed || !config.valid() {
        config.clear();
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_keeps_values_and_requires_all_fields() {
        let mut config = LocalConfig::empty();
        assert!(config.line(b"# comment\r\n"));
        assert!(config.line(b"ssid=house wifi\n"));
        assert!(config.line(b"password=some=thing\r\n"));
        assert!(config.line(b"key=offline-test\n"));
        assert!(!config.valid());
        assert!(config.line(b"timezone=UTC0"));
        assert!(config.valid());
        assert_eq!(
            // SAFETY: the accepted password is shorter than its zero-filled destination.
            unsafe { CStr::from_ptr(config.password.as_ptr()) }.to_bytes(),
            b"some=thing"
        );
        config.clear();
        assert_eq!(config.ssid, [0; 33]);
        assert_eq!(config.password, [0; 65]);
        assert_eq!(config.key, [0; 129]);
        assert_eq!(config.timezone, [0; 96]);
        assert!(!config.line(b"other=thing"));
        assert!(!config.line(b"ssid=012345678901234567890123456789012"));
    }
}
