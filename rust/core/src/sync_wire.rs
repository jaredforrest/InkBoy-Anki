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
        let pointer = unsafe { malloc(size) };
        (!pointer.is_null()).then_some(Self(pointer))
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { free(self.0) };
    }
}

struct Decoder(*mut c_void);
impl Decoder {
    fn new() -> Option<Self> {
        let pointer = unsafe { ZSTD_createDCtx() };
        (!pointer.is_null()).then_some(Self(pointer))
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { ZSTD_freeDCtx(self.0) };
    }
}

struct Opened {
    close: Close,
    context: *mut c_void,
}
impl Drop for Opened {
    fn drop(&mut self) {
        unsafe { (self.close)(self.context) };
    }
}

fn error(code: usize) -> bool {
    unsafe { ZSTD_isError(code) != 0 }
}

unsafe fn request(
    transport: &Transport,
    method: *const c_char,
    header: *const c_char,
    json: *const c_char,
    length: usize,
    limit: usize,
    sink: Sink,
    context: *mut c_void,
) -> Option<bool> {
    let (open, read, close) = (transport.open?, transport.read?, transport.close?);
    let bound = unsafe { ZSTD_compressBound(length) };
    let compressed = Buffer::allocate(bound)?;
    let input = Buffer::allocate(BUFFER)?;
    let output = Buffer::allocate(BUFFER)?;
    let decoder = Decoder::new()?;
    if error(unsafe { ZSTD_DCtx_setParameter(decoder.0, WINDOW_LOG_MAX, 22) }) {
        return None;
    }
    let compressed_length = unsafe { ZSTD_compress(compressed.0, bound, json.cast(), length, 1) };
    if error(compressed_length) {
        return None;
    }
    let status = unsafe {
        open(
            transport.context,
            method,
            header,
            compressed.0,
            compressed_length,
        )
    };
    let _opened = Opened {
        close,
        context: transport.context,
    };
    if status != 200 {
        return None;
    }
    let (mut total, mut remaining) = (0, 1);
    let mut received = false;
    loop {
        let count = unsafe { read(transport.context, input.0, BUFFER) };
        if count < 0 || count as usize > BUFFER {
            return None;
        }
        if count == 0 {
            break;
        }
        received = true;
        let mut incoming = Input {
            source: input.0,
            size: count as usize,
            pos: 0,
        };
        while incoming.pos < incoming.size {
            let mut outgoing = Output {
                destination: output.0,
                size: BUFFER,
                pos: 0,
            };
            let previous = incoming.pos;
            remaining = unsafe { ZSTD_decompressStream(decoder.0, &mut outgoing, &mut incoming) };
            if error(remaining)
                || outgoing.pos > limit - total
                || (incoming.pos == previous && outgoing.pos == 0)
            {
                return None;
            }
            if outgoing.pos != 0 && !unsafe { sink(context, output.0, outgoing.pos) } {
                return None;
            }
            total += outgoing.pos;
        }
    }
    Some(received && remaining == 0)
}

/// # Safety
/// Transport and callbacks must be valid for the request. Method/header are C
/// strings; JSON must contain length readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_wire_request(
    transport: *const Transport,
    method: *const c_char,
    header: *const c_char,
    json: *const c_char,
    length: usize,
    limit: usize,
    sink: Option<Sink>,
    context: *mut c_void,
) -> bool {
    if method.is_null() || header.is_null() || json.is_null() || length > MAX_REQUEST {
        return false;
    }
    let (Some(transport), Some(sink)) = (unsafe { transport.as_ref() }, sink) else {
        return false;
    };
    unsafe {
        request(
            transport, method, header, json, length, limit, sink, context,
        )
    }
    .unwrap_or(false)
}
