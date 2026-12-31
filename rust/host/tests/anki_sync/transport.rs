use super::*;
#[repr(C)]
pub(super) struct Transport {
    pub(super) context: *mut c_void,
    pub(super) open: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *const c_char,
        *const c_void,
        usize,
    ) -> c_int,
    pub(super) read: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> c_int,
    pub(super) close: unsafe extern "C" fn(*mut c_void),
}
#[repr(C)]
pub(super) struct Client {
    pub(super) transport: Transport,
    pub(super) key: *const c_char,
    pub(super) session: *const c_char,
}
pub(super) struct Adapter {
    pub(super) endpoint: String,
    pub(super) response: Vec<u8>,
    pub(super) offset: usize,
    pub(super) drop_finish: bool,
    pub(super) drop_current: bool,
    pub(super) truncate: bool,
    pub(super) downloads: usize,
}
impl Adapter {
    pub(super) fn new(endpoint: String) -> Self {
        Self {
            endpoint,
            response: vec![],
            offset: 0,
            drop_finish: false,
            drop_current: false,
            truncate: false,
            downloads: 0,
        }
    }
}
pub(super) unsafe extern "C" fn connect(
    ctx: *mut c_void,
    method: *const c_char,
    head: *const c_char,
    data: *const c_void,
    len: usize,
) -> c_int {
    // SAFETY: The test lends its Adapter via UnsafeCell to one synchronous callback at a time.
    let adapter = unsafe { &mut *ctx.cast::<Adapter>() };
    // SAFETY: Wire methods are C literals retained for the duration of connect.
    let method = unsafe { CStr::from_ptr(method) }.to_str().unwrap();
    if method == "download" {
        adapter.downloads += 1;
    }
    // SAFETY: The request owns its terminated header until connect returns.
    let head = unsafe { CStr::from_ptr(head) }.to_str().unwrap();
    // SAFETY: The wire layer lends len readable payload bytes for this synchronous request.
    let body = unsafe { slice::from_raw_parts(data.cast::<u8>(), len) };
    let (code, response) = request(&adapter.endpoint, method, head, body);
    adapter.response = response;
    adapter.offset = 0;
    adapter.drop_current = adapter.drop_finish && method == "finish";
    if adapter.drop_current {
        adapter.drop_finish = false;
    }
    if adapter.truncate {
        adapter.response.truncate(adapter.response.len() / 2);
    }
    code
}
pub(super) unsafe extern "C" fn read(
    ctx: *mut c_void,
    buffer: *mut c_void,
    capacity: usize,
) -> c_int {
    // SAFETY: The context is the same live adapter used by connect, which returned before read.
    let adapter = unsafe { &mut *ctx.cast::<Adapter>() };
    if adapter.drop_current {
        return -1;
    }
    let count = (adapter.response.len() - adapter.offset)
        .min(capacity)
        .min(251);
    // SAFETY: Count fits the remaining response and the separate caller-owned buffer.
    unsafe {
        ptr::copy_nonoverlapping(
            adapter.response.as_ptr().add(adapter.offset),
            buffer.cast(),
            count,
        );
    }
    adapter.offset += count;
    count as c_int
}
pub(super) unsafe extern "C" fn close(_: *mut c_void) {}
pub(super) unsafe extern "C" fn sink(ctx: *mut c_void, buffer: *const c_void, len: usize) -> bool {
    // SAFETY: The wire closure lends its Vec exclusively. The incoming chunk is separate.
    unsafe {
        (&mut *ctx.cast::<Vec<u8>>()).extend_from_slice(slice::from_raw_parts(buffer.cast(), len));
    }
    true
}
