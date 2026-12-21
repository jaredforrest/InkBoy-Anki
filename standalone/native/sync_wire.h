#ifndef INKBOY_SYNC_WIRE_H
#define INKBOY_SYNC_WIRE_H
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

/* Transport opens a POST request and provides the raw compressed response. */
typedef struct {
    void *context;
    int (*open)(void *context, const char *method, const char *header,
                const void *payload, size_t length);
    int (*read)(void *context, void *buffer, size_t capacity);
    void (*close)(void *context);
} anki_transport_t;

typedef bool (*anki_sink_t)(void *context, const void *data, size_t length);

/* Decode protocol 11 response incrementally, enforcing an output limit. */
bool anki_wire_request(const anki_transport_t *transport, const char *method,
                       const char *header, const char *json, size_t json_length,
                       size_t output_limit, anki_sink_t sink, void *sink_context);
#endif
