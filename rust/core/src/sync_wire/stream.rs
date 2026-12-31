use super::{
    BUFFER, Buffer, Decoder, Input, MAX_REQUEST, Opened, Output, Read, Sink, Transport,
    WINDOW_LOG_MAX, ZSTD_DCtx_setParameter, ZSTD_compress, ZSTD_compressBound,
    ZSTD_decompressStream, c_char, c_void, error,
};

struct ResponseSink {
    limit: usize,
    sink: Sink,
    context: *mut c_void,
}

unsafe fn receive(
    transport: &Transport,
    read: Read,
    input: &Buffer,
    output: &Buffer,
    decoder: &Decoder,
    response: ResponseSink,
) -> Option<bool> {
    let ResponseSink {
        limit,
        sink,
        context,
    } = response;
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
unsafe fn request(
    transport: &Transport,
    method: *const c_char,
    header: *const c_char,
    json: *const c_char,
    length: usize,
    response: ResponseSink,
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
    unsafe { receive(transport, read, &input, &output, &decoder, response) }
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
            transport,
            method,
            header,
            json,
            length,
            ResponseSink {
                limit,
                sink,
                context,
            },
        )
    }
    .unwrap_or(false)
}
