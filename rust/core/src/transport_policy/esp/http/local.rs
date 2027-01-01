use crate::sync_wire::Transport;
use super::{
    CStr, Config, Context, HTTP_CONFIG_SIZE, HTTP_CONFIG_disable_auto_redirect, HTTP_CONFIG_method,
    HTTP_CONFIG_timeout_ms, HTTP_CONFIG_url, HTTP_METHOD_POST, Ptr, Text, c_char, c_int,
    c_void, esp_http_client_init, inkboy_http_close, inkboy_http_read, ptr, request_url, send,
};

pub(crate) fn test_transport(state: &mut Context, endpoint: [c_char; 128]) -> Transport {
    state.active_endpoint = endpoint;
    Transport {
        context: ptr::from_mut(state).cast(),
        open: Some(open_local),
        read: Some(inkboy_http_read),
        close: Some(inkboy_http_close),
    }
}
unsafe extern "C" fn open_local(
    raw: Ptr,
    method: Text,
    header: Text,
    data: *const c_void,
    len: usize,
) -> c_int {
    if raw.is_null()
        || method.is_null()
        || header.is_null()
        || len > i32::MAX as usize
        || (len != 0 && data.is_null())
    {
        return -1;
    }
    // SAFETY: refresh owns this dedicated Context until the synchronous local transport closes.
    let state = unsafe { &mut *raw.cast::<Context>() };
    if !state.client.is_null() {
        return -1;
    }
    let bytes = state.active_endpoint.map(|c| c as u8);
    let Ok(endpoint) = CStr::from_bytes_until_nul(&bytes) else {
        return -1;
    };
    if !crate::physical_probe::settings::local(endpoint.to_bytes()) {
        return -1;
    }
    let Some(url) = request_url(
        endpoint.to_bytes(),
        // SAFETY: the wire callback lends a terminated method until open returns.
        unsafe { CStr::from_ptr(method) }.to_bytes(),
    ) else {
        return -1;
    };
    let mut cfg = Config([0; HTTP_CONFIG_SIZE]);
    let p = cfg.0.as_mut_ptr();
    // SAFETY: checked ESP-IDF offsets select fields in the aligned, zeroed
    // config. Init copies the URL and no event handler borrows state.
    // Header and the signed-length-bounded body live through synchronous send.
    unsafe {
        p.add(HTTP_CONFIG_url)
            .cast::<Text>()
            .write(url.as_ptr().cast());
        p.add(HTTP_CONFIG_method)
            .cast::<u32>()
            .write(HTTP_METHOD_POST as u32);
        p.add(HTTP_CONFIG_timeout_ms).cast::<i32>().write(30000);
        p.add(HTTP_CONFIG_disable_auto_redirect).write(1);
        state.client = esp_http_client_init(&cfg);
        send(state.client, header, data, len)
    }
}
