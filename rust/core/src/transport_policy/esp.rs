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
    if method.is_null() {
        return -1;
    }
    // SAFETY: the synchronous transport has exclusive access until it starts the SDK request.
    let state = unsafe { &mut *context.cast::<Context>() };
    if state.active_endpoint[0] == 0
        // SAFETY: endpoint is external to the context and active_endpoint is the entire destination.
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
    // SAFETY: open receives terminated strings and a borrowed body for this
    // synchronous transaction. No borrow of state spans the SDK callbacks.
    let mut status = unsafe { inkboy_http_open_once(context, method, header, payload, length) };
    // SAFETY: the transport method is a C string throughout both attempts.
    let method = unsafe { CStr::from_ptr(method) };
    // SAFETY: header dispatch has returned and the caller still owns the context.
    let state = unsafe { &*context.cast::<Context>() };
    let redirect = state.redirect[0] != 0;
    log_request(method, status, Stage::Initial { redirect });
    if status == 308 && redirect && matches!(method.to_bytes(), b"meta" | b"hostKey") {
        let endpoint = state.redirect;
        // SAFETY: close releases the old handle before reuse. The copied
        // endpoint was validated and terminated by event(), and neither
        // the method, header nor body borrows storage from the old client.
        unsafe {
            inkboy_http_close(context);
            (*context.cast::<Context>()).active_endpoint = endpoint;
            status = inkboy_http_open_once(context, method.as_ptr(), header, payload, length);
        }
        log_request(method, status, Stage::Shard);
    }
    status
}
enum Stage {
    Initial { redirect: bool },
    Shard,
}
fn log_request(method: &CStr, status: c_int, stage: Stage) {
    let tag = c"anki-https".as_ptr();
    // SAFETY: both static formats consume a live C string followed by
    // one c_int for each %d. The logger does not retain method.
    unsafe {
        match stage {
            Stage::Initial { redirect } => http::esp_log_write(
                3,
                tag,
                c"%s HTTP %d redirect=%d\n".as_ptr(),
                method.as_ptr(),
                status,
                redirect as c_int,
            ),
            Stage::Shard => http::esp_log_write(
                3,
                tag,
                c"%s shard HTTP %d\n".as_ptr(),
                method.as_ptr(),
                status,
            ),
        }
    }
}
/// # Safety
/// Supply a dedicated, zero-initialized context with endpoint pointing
/// to a separate live C string. Keep both stable until the last close.
/// Serialize open/read/close and keep all request buffers disjoint from
/// context and client storage. Method and header must be C strings.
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
use http::{inkboy_http_close, inkboy_http_open_once, inkboy_http_read};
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
