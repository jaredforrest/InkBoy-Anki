use super::{CStr, c_char, inkboy_trusted_endpoint, ptr, request_url};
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
mod http;
use http::{inkboy_http_close, inkboy_http_log, inkboy_http_open_once, inkboy_http_read};
#[cfg(feature = "standalone-probe")]
mod probe;

impl Context {
    pub(crate) fn direct() -> Self {
        Self {
            endpoint: c"https://sync.ankiweb.net".as_ptr(),
            client: core::ptr::null_mut(),
            redirect: [0; 128],
            active_endpoint: [0; 128],
        }
    }
}

#[cfg(all(
    feature = "app",
    feature = "physical-test",
    not(feature = "physical-baseline")
))]
pub(crate) use http::local::test_transport;
