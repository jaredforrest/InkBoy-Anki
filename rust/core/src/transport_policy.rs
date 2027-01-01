//! HTTPS endpoint validation and AnkiWeb shard selection.
use core::{
    ffi::{CStr, c_char},
    ptr,
};

pub fn trusted(url: &[u8]) -> Option<&[u8]> {
    let rest = url.strip_prefix(b"https://sync")?;
    let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
    let suffix = b".ankiweb.net";
    let extra = rest[digits..].strip_prefix(suffix)?;
    if !extra.is_empty() && extra != b"/" {
        return None;
    }
    Some(&url[..url.len() - extra.len()])
}
/// # Safety
/// URL must be a C string and output must have capacity writable bytes
/// disjoint from the input string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_trusted_endpoint(
    url: *const c_char,
    output: *mut c_char,
    capacity: usize,
) -> bool {
    if url.is_null() || output.is_null() {
        return false;
    }
    // SAFETY: the non-null URL is terminated and remains readable through the copy.
    let Some(endpoint) = trusted(unsafe { CStr::from_ptr(url) }.to_bytes()) else {
        return false;
    };
    if endpoint.len() >= capacity {
        return false;
    }
    // SAFETY: the accepted prefix plus its terminator fits the separate destination.
    unsafe {
        ptr::copy_nonoverlapping(endpoint.as_ptr(), output.cast(), endpoint.len());
        output.add(endpoint.len()).write(0);
    }
    true
}

#[cfg(target_arch = "xtensa")]
pub(crate) mod esp;

#[cfg(any(target_arch = "xtensa", test))]
fn request_url(base: &[u8], method: &[u8]) -> Option<[u8; 256]> {
    let mut url = [0; 256];
    let mut written = 0;
    for part in [base, b"/sync/", method] {
        let end = written + part.len();
        if end >= url.len() {
            return None;
        }
        url[written..end].copy_from_slice(part);
        written = end;
    }
    Some(url)
}

#[cfg(test)]
mod tests {
    #[test]
    fn bounded_sync_url() {
        let url = super::request_url(b"https://sync.ankiweb.net", b"meta").unwrap();
        assert_eq!(
            core::ffi::CStr::from_bytes_until_nul(&url)
                .unwrap()
                .to_bytes(),
            b"https://sync.ankiweb.net/sync/meta"
        );
        assert!(super::request_url(&[b'a'; 128], &[b'b'; 121]).is_some());
        assert!(super::request_url(&[b'a'; 128], &[b'b'; 122]).is_none());
    }
    use super::*;
    #[test]
    fn endpoint_whitelist() {
        assert_eq!(
            trusted(b"https://sync2.ankiweb.net/"),
            Some(b"https://sync2.ankiweb.net".as_slice())
        );
        for invalid in [
            b"http://sync.ankiweb.net".as_slice(),
            b"https://sync.ankiweb.net.evil.org",
            b"https://sync.ankiweb.net/path",
            b"https://sync.ankiweb.net@evil.org",
            b"https://sync-1.ankiweb.net",
        ] {
            assert!(trusted(invalid).is_none());
        }
    }
}
