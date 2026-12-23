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
/// URL must be a C string and output must have capacity writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_trusted_endpoint(
    url: *const c_char,
    output: *mut c_char,
    capacity: usize,
) -> bool {
    if url.is_null() || output.is_null() {
        return false;
    }
    let Some(endpoint) = trusted(unsafe { CStr::from_ptr(url) }.to_bytes()) else {
        return false;
    };
    if endpoint.len() >= capacity {
        return false;
    }
    unsafe {
        ptr::copy_nonoverlapping(endpoint.as_ptr(), output.cast(), endpoint.len());
        output.add(endpoint.len()).write(0);
    }
    true
}

#[cfg(target_arch = "xtensa")]
mod esp {
    use super::*;
    use crate::sync_wire::Transport;
    use core::ffi::{c_int, c_void};
    #[repr(C)]
    pub struct Context {
        endpoint: *const c_char,
        client: *mut c_void,
        redirect: [c_char; 128],
        active_endpoint: [c_char; 128],
    }
    crate::target_abi::layout!(Context, ANKI_ESP_CONTEXT_T_SIZE, ANKI_ESP_CONTEXT_T_ALIGN,
        endpoint => ANKI_ESP_CONTEXT_T_endpoint,
        client => ANKI_ESP_CONTEXT_T_client,
        redirect => ANKI_ESP_CONTEXT_T_redirect,
        active_endpoint => ANKI_ESP_CONTEXT_T_active_endpoint,
    );
    unsafe extern "C" {
        fn inkboy_http_open_once(
            context: *mut c_void,
            method: *const c_char,
            header: *const c_char,
            payload: *const c_void,
            length: usize,
        ) -> c_int;
        fn inkboy_http_read(context: *mut c_void, buffer: *mut c_void, capacity: usize) -> c_int;
        fn inkboy_http_close(context: *mut c_void);
        fn inkboy_http_log(method: *const c_char, status: c_int, redirect: bool, shard: bool);
    }
    unsafe extern "C" fn open(
        context: *mut c_void,
        method: *const c_char,
        header: *const c_char,
        payload: *const c_void,
        length: usize,
    ) -> c_int {
        let state = unsafe { &mut *context.cast::<Context>() };
        if state.active_endpoint[0] == 0
            && !unsafe {
                inkboy_trusted_endpoint(
                    state.endpoint,
                    state.active_endpoint.as_mut_ptr(),
                    state.active_endpoint.len(),
                )
            }
        {
            return -1;
        }
        let mut status = unsafe { inkboy_http_open_once(context, method, header, payload, length) };
        let state = unsafe { &mut *context.cast::<Context>() };
        let redirect = state.redirect[0] != 0;
        unsafe {
            inkboy_http_log(method, status, redirect, false);
        }
        if status == 308
            && redirect
            && matches!(
                unsafe { CStr::from_ptr(method) }.to_bytes(),
                b"meta" | b"hostKey"
            )
        {
            let endpoint = state.redirect;
            unsafe {
                inkboy_http_close(context);
            }
            unsafe {
                (*context.cast::<Context>()).active_endpoint = endpoint;
            }
            status = unsafe { inkboy_http_open_once(context, method, header, payload, length) };
            unsafe {
                inkboy_http_log(method, status, false, true);
            }
        }
        status
    }
    /// # Safety
    /// Context must be valid and remain alive while the transport is used.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn anki_esp_transport(context: *mut Context) -> Transport {
        Transport {
            context: context.cast(),
            open: Some(open),
            read: Some(inkboy_http_read),
            close: Some(inkboy_http_close),
        }
    }
}

#[cfg(test)]
mod tests {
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
