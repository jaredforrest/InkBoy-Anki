//! Protocol 11 streaming wire codec. Transport and compression stay behind
//! the existing callback and pinned Zstandard interfaces.
use core::ffi::{c_char, c_int, c_void};

const BUFFER: usize = 8192;
const MAX_REQUEST: usize = 1024 * 1024;
const WINDOW_LOG_MAX: c_int = 100;

type Open =
    unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, *const c_void, usize) -> c_int;
type Read = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> c_int;
type Close = unsafe extern "C" fn(*mut c_void);
type Sink = unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> bool;

#[repr(C)]
pub struct Transport {
    pub(crate) context: *mut c_void,
    pub(crate) open: Option<Open>,
    pub(crate) read: Option<Read>,
    pub(crate) close: Option<Close>,
}
crate::target_abi::layout!(Transport, ANKI_TRANSPORT_T_SIZE, ANKI_TRANSPORT_T_ALIGN,
    context => ANKI_TRANSPORT_T_context,
    open => ANKI_TRANSPORT_T_open,
    read => ANKI_TRANSPORT_T_read,
    close => ANKI_TRANSPORT_T_close,
);

#[repr(C)]
struct Input {
    source: *const c_void,
    size: usize,
    pos: usize,
}
crate::target_abi::layout!(Input, ZSTD_INBUFFER_SIZE, ZSTD_INBUFFER_ALIGN,
    source => ZSTD_INBUFFER_src,
    size => ZSTD_INBUFFER_size,
    pos => ZSTD_INBUFFER_pos,
);
#[repr(C)]
struct Output {
    destination: *mut c_void,
    size: usize,
    pos: usize,
}
crate::target_abi::layout!(Output, ZSTD_OUTBUFFER_SIZE, ZSTD_OUTBUFFER_ALIGN,
    destination => ZSTD_OUTBUFFER_dst,
    size => ZSTD_OUTBUFFER_size,
    pos => ZSTD_OUTBUFFER_pos,
);

unsafe extern "C" {
    fn malloc(bytes: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
    fn ZSTD_compressBound(size: usize) -> usize;
    fn ZSTD_compress(
        destination: *mut c_void,
        capacity: usize,
        source: *const c_void,
        size: usize,
        compression_level: c_int,
    ) -> usize;
    fn ZSTD_isError(code: usize) -> u32;
    fn ZSTD_createDCtx() -> *mut c_void;
    fn ZSTD_freeDCtx(decoder: *mut c_void) -> usize;
    fn ZSTD_DCtx_setParameter(decoder: *mut c_void, parameter: c_int, value: c_int) -> usize;
    fn ZSTD_decompressStream(decoder: *mut c_void, output: *mut Output, input: *mut Input)
    -> usize;
}

struct Buffer(*mut c_void);
impl Buffer {
    fn allocate(size: usize) -> Option<Self> {
        // SAFETY: malloc accepts a byte count. No access occurs until the returned pointer is checked.
        let pointer = unsafe { malloc(size) };
        (!pointer.is_null()).then(|| Self(pointer))
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: Buffer owns the unmodified malloc base. No callback retains it after return.
        unsafe { free(self.0) };
    }
}

struct Decoder(*mut c_void);
impl Decoder {
    fn new() -> Option<Self> {
        // SAFETY: the constructor takes no inputs. Only its non-null result becomes a decoder.
        let pointer = unsafe { ZSTD_createDCtx() };
        (!pointer.is_null()).then(|| Self(pointer))
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: the unique context came from ZSTD_createDCtx and all stream calls have returned.
        unsafe { ZSTD_freeDCtx(self.0) };
    }
}

struct Opened {
    close: Close,
    context: *mut c_void,
}
impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: the guard is installed once per open attempt and dropped while its transport is still live.
        unsafe { (self.close)(self.context) };
    }
}

fn error(code: usize) -> bool {
    // SAFETY: the classifier accepts all size_t values, including encoded failures.
    unsafe { ZSTD_isError(code) != 0 }
}

mod stream;
pub use stream::{Request, anki_send_request};
