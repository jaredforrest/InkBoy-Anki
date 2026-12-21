#include "sync_wire.h"
#include <stdlib.h>
#include <zstd.h>

#define BUFFER_SIZE 8192u
#define MAX_REQUEST (1024u * 1024u)

bool anki_wire_request(const anki_transport_t *transport, const char *method,
                       const char *header, const char *json, size_t json_length,
                       size_t output_limit, anki_sink_t sink, void *sink_context)
{
    if (!transport || !transport->open || !transport->read || !transport->close ||
        !method || !header || !json || !sink || json_length > MAX_REQUEST) return false;
    size_t bound = ZSTD_compressBound(json_length);
    void *compressed = malloc(bound);
    unsigned char *input = malloc(BUFFER_SIZE), *output = malloc(BUFFER_SIZE);
    ZSTD_DCtx *decoder = ZSTD_createDCtx();
    bool ok = false, opened = false;
    if (!compressed || !input || !output || !decoder) goto done;
    /* Anki's server normally uses a small zstd window. Cap it so a malicious
       or unsupported response cannot exhaust the ESP32's external RAM. */
    if (ZSTD_isError(ZSTD_DCtx_setParameter(decoder, ZSTD_d_windowLogMax, 22))) goto done;
    size_t length = ZSTD_compress(compressed, bound, json, json_length, 1);
    if (ZSTD_isError(length)) goto done;
    int status = transport->open(transport->context, method, header, compressed, length);
    opened = true;
    if (status != 200) goto done;
    size_t total = 0, remaining = 1;
    bool received = false;
    for (;;) {
        int count = transport->read(transport->context, input, BUFFER_SIZE);
        if (count < 0 || count > (int)BUFFER_SIZE) goto done;
        if (!count) break;
        received = true;
        ZSTD_inBuffer in = {input, (size_t)count, 0};
        while (in.pos < in.size) {
            ZSTD_outBuffer out = {output, BUFFER_SIZE, 0};
            size_t previous = in.pos;
            remaining = ZSTD_decompressStream(decoder, &out, &in);
            if (ZSTD_isError(remaining) || out.pos > output_limit - total ||
                (in.pos == previous && !out.pos)) goto done;
            if (out.pos && !sink(sink_context, output, out.pos)) goto done;
            total += out.pos;
        }
    }
    ok = received && remaining == 0;
done:
    if (opened) transport->close(transport->context);
    ZSTD_freeDCtx(decoder);
    free(output);
    free(input);
    free(compressed);
    return ok;
}
