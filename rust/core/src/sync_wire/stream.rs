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

struct Reader {
    read: Read,
    context: *mut c_void,
}

unsafe fn receive(
    reader: Reader,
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
        // SAFETY: read is paired with its open context and may fill at most the supplied BUFFER bytes.
        let count = unsafe { (reader.read)(reader.context, input.0, BUFFER) };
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
            // SAFETY: count was bounded above. The input and output allocations are distinct and the decoder is live.
            remaining = unsafe { ZSTD_decompressStream(decoder.0, &mut outgoing, &mut incoming) };
            if error(remaining)
                || outgoing.pos > limit - total
                || (incoming.pos == previous && outgoing.pos == 0)
            {
                return None;
            }
            // SAFETY: the decoder initialized this prefix and the sink may borrow it only until return.
            if outgoing.pos != 0 && !unsafe { sink(context, output.0, outgoing.pos) } {
                return None;
            }
            total += outgoing.pos;
        }
    }
    Some(received && remaining == 0)
}
struct Request {
    method: *const c_char,
    header: *const c_char,
    json: *const c_char,
    length: usize,
}

unsafe fn request(transport: &Transport, request: Request, response: ResponseSink) -> Option<bool> {
    let Request {
        method,
        header,
        json,
        length,
    } = request;
    let (open, read, close) = (transport.open?, transport.read?, transport.close?);
    // SAFETY: length has already been capped at MAX_REQUEST (1 MiB), below the codec input limit.
    let bound = unsafe { ZSTD_compressBound(length) };
    let compressed = Buffer::allocate(bound)?;
    let input = Buffer::allocate(BUFFER)?;
    let output = Buffer::allocate(BUFFER)?;
    let decoder = Decoder::new()?;
    // SAFETY: decoder is a fresh, exclusive context. The pinned codec accepts a 22-bit window cap.
    if error(unsafe { ZSTD_DCtx_setParameter(decoder.0, WINDOW_LOG_MAX, 22) }) {
        return None;
    }
    // SAFETY: json supplies length bytes and the separate destination has the codec’s full bound.
    let compressed_length = unsafe { ZSTD_compress(compressed.0, bound, json.cast(), length, 1) };
    if error(compressed_length) {
        return None;
    }
    // SAFETY: both strings and the compressed byte range stay live through this synchronous open.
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
    let reader = Reader {
        read,
        context: transport.context,
    };
    // SAFETY: HTTP 200 opened the reader. Its guard, decoder and both BUFFER-byte
    // allocations remain live until the final synchronous sink call returns.
    unsafe { receive(reader, &input, &output, &decoder, response) }
}
/// # Safety
/// Transport and callbacks must be valid for the request. Method/header are C
/// strings. JSON must contain length readable bytes. The read callback must
/// initialize exactly the reported prefix within capacity. Callbacks must
/// not retain borrowed buffers, and close must accept a failed open attempt.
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
    // SAFETY: any non-null table is aligned and initialized for the full synchronous request.
    let (Some(transport), Some(sink)) = (unsafe { transport.as_ref() }, sink) else {
        return false;
    };
    // SAFETY: the validated inputs and caller-owned contexts outlive the request and its cleanup guard.
    unsafe {
        request(
            transport,
            Request {
                method,
                header,
                json,
                length,
            },
            ResponseSink {
                limit,
                sink,
                context,
            },
        )
    }
    .unwrap_or(false)
}
