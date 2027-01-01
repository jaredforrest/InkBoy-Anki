//! The SDK can change the size and offsets of this struct with sdkconfig.
use super::{CStr, Context, c_char, c_int, c_void, inkboy_trusted_endpoint, ptr, request_url};
use crate::target_abi::sdk::{
    HTTP_CONFIG_ALIGN, HTTP_CONFIG_SIZE, HTTP_CONFIG_buffer_size, HTTP_CONFIG_buffer_size_tx,
    HTTP_CONFIG_crt_bundle_attach, HTTP_CONFIG_disable_auto_redirect, HTTP_CONFIG_event_handler,
    HTTP_CONFIG_method, HTTP_CONFIG_timeout_ms, HTTP_CONFIG_url, HTTP_CONFIG_user_data,
    HTTP_EVENT_ON_HEADER, HTTP_EVENT_event_id, HTTP_EVENT_header_key, HTTP_EVENT_header_value,
    HTTP_EVENT_user_data, HTTP_METHOD_POST,
};
type Ptr = *mut c_void;
type Text = *const c_char;
type Callback = unsafe extern "C" fn(Ptr) -> c_int;

#[repr(C, align(4))]
struct Config([u8; HTTP_CONFIG_SIZE]);
const _: () = {
    assert!(size_of::<Config>() == HTTP_CONFIG_SIZE);
    assert!(align_of::<Config>() == HTTP_CONFIG_ALIGN);
};
unsafe extern "C" {
    fn esp_http_client_init(config: *const Config) -> Ptr;
    fn esp_http_client_open(client: Ptr, len: c_int) -> c_int;
    fn esp_http_client_set_header(client: Ptr, name: Text, value: Text) -> c_int;
    fn esp_http_client_write(client: Ptr, data: Text, len: c_int) -> c_int;
    fn esp_http_client_fetch_headers(client: Ptr) -> i64;
    fn esp_http_client_get_status_code(client: Ptr) -> c_int;
    fn esp_http_client_read(client: Ptr, out: *mut c_char, len: c_int) -> c_int;
    fn esp_http_client_is_complete_data_received(client: Ptr) -> bool;
    fn esp_http_client_cleanup(client: Ptr) -> c_int;
    fn esp_crt_bundle_attach(config: Ptr) -> c_int;
    pub(super) fn esp_log_write(level: c_int, tag: Text, format: Text, ...);
}

unsafe extern "C" fn event(raw: Ptr) -> c_int {
    if raw.is_null() {
        return 0;
    }
    // SAFETY: the HTTP client supplies a live event. Header strings are valid
    // only during the callback. The trusted endpoint validator copies the URL.
    unsafe {
        if raw.byte_add(HTTP_EVENT_event_id).cast::<u32>().read() != HTTP_EVENT_ON_HEADER as u32 {
            return 0;
        }
        let state = raw
            .byte_add(HTTP_EVENT_user_data)
            .cast::<*mut Context>()
            .read();
        let key = raw.byte_add(HTTP_EVENT_header_key).cast::<Text>().read();
        let value = raw.byte_add(HTTP_EVENT_header_value).cast::<Text>().read();
        if !state.is_null()
            && !key.is_null()
            && !value.is_null()
            && CStr::from_ptr(key)
                .to_bytes()
                .eq_ignore_ascii_case(b"Location")
        {
            inkboy_trusted_endpoint(value, (&raw mut (*state).redirect).cast(), 128);
        }
    }
    0
}

fn config(url: Text, context: Ptr) -> Config {
    let mut cfg = Config([0; HTTP_CONFIG_SIZE]);
    let p = cfg.0.as_mut_ptr();
    // SAFETY: offsets are taken from this build's ESP-IDF compiler. All
    // unspecified fields retain the SDK's zero initialization.
    unsafe {
        p.add(HTTP_CONFIG_url).cast::<Text>().write(url);
        p.add(HTTP_CONFIG_method)
            .cast::<u32>()
            .write(HTTP_METHOD_POST as u32);
        p.add(HTTP_CONFIG_timeout_ms).cast::<i32>().write(60000);
        p.add(HTTP_CONFIG_crt_bundle_attach)
            .cast::<Callback>()
            .write(esp_crt_bundle_attach);
        p.add(HTTP_CONFIG_disable_auto_redirect).write(1);
        p.add(HTTP_CONFIG_buffer_size).cast::<i32>().write(4096);
        p.add(HTTP_CONFIG_buffer_size_tx).cast::<i32>().write(4096);
        p.add(HTTP_CONFIG_event_handler)
            .cast::<Callback>()
            .write(event);
        p.add(HTTP_CONFIG_user_data).cast::<Ptr>().write(context);
    }
    cfg
}

pub(super) unsafe fn inkboy_http_open_once(
    context: Ptr,
    method: Text,
    header: Text,
    payload: *const c_void,
    length: usize,
) -> c_int {
    if length > c_int::MAX as usize
        || method.is_null()
        || header.is_null()
        || (length != 0 && payload.is_null())
    {
        return -1;
    }
    let state = context.cast::<Context>();
    // SAFETY: context and its strings remain valid throughout the request.
    // Keep no mutable reference live across calls that may dispatch events.
    unsafe {
        if !(*state).client.is_null() {
            return -1;
        }
        (*state).redirect[0] = 0;
        let base = CStr::from_ptr((*state).active_endpoint.as_ptr());
        let Some(url) = request_url(base.to_bytes(), CStr::from_ptr(method).to_bytes()) else {
            return -1;
        };
        let client = esp_http_client_init(&config(url.as_ptr().cast(), context));
        (*state).client = client;
        send(client, header, payload, length)
    }
}

unsafe fn send(client: Ptr, header: Text, payload: *const c_void, length: usize) -> c_int {
    // SAFETY: open_once checked the signed length bound. Header is a C string
    // and every positive write advances within the supplied body. The
    // initialized client remains owned by the context throughout.
    unsafe {
        if client.is_null()
            || esp_http_client_set_header(client, c"anki-sync".as_ptr(), header) != 0
            || esp_http_client_open(client, length as i32) != 0
        {
            return -1;
        }
        let mut offset = 0;
        while offset < length {
            let left = length - offset;
            let n = esp_http_client_write(client, payload.byte_add(offset).cast(), left as i32);
            if n <= 0 || n as usize > left {
                return -1;
            }
            offset += n as usize;
        }
        if esp_http_client_fetch_headers(client) < 0 {
            return -1;
        }
        esp_http_client_get_status_code(client)
    }
}

pub(super) unsafe extern "C" fn inkboy_http_read(
    context: Ptr,
    buffer: Ptr,
    capacity: usize,
) -> c_int {
    // SAFETY: the active wire reader lends an exclusive capacity-byte
    // buffer. Its close guard keeps context and the HTTP handle alive.
    unsafe {
        let client = (*context.cast::<Context>()).client;
        if client.is_null() || capacity > c_int::MAX as usize || buffer.is_null() {
            return -1;
        }
        let n = esp_http_client_read(client, buffer.cast(), capacity as i32);
        if n == 0 && !esp_http_client_is_complete_data_received(client) {
            return -1;
        }
        n
    }
}
pub(super) unsafe extern "C" fn inkboy_http_close(context: Ptr) {
    // SAFETY: the synchronous open/read calls returned. Only this context
    // owns the handle, which is cleared after cleanup even on a failed open.
    unsafe {
        let state = context.cast::<Context>();
        if !(*state).client.is_null() {
            esp_http_client_cleanup((*state).client);
            (*state).client = ptr::null_mut();
        }
    }
}
// The disposable-server transport is absent from production and baseline
// firmware and never participates in the normal HTTPS redirect path.
#[cfg(all(
    feature = "app",
    feature = "physical-test",
    not(feature = "physical-baseline")
))]
pub(super) mod local;
