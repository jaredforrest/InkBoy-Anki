#ifndef INKBOY_PROTOBUF_H
#define INKBOY_PROTOBUF_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct { const uint8_t *cursor, *end; } proto_reader_t;
typedef struct {
    unsigned field, wire;
    uint64_t integer;
    const uint8_t *bytes;
    size_t length;
} proto_field_t;

/* 1: field, 0: end, -1: malformed input. */
int proto_next(proto_reader_t *reader, proto_field_t *field);
bool proto_float(const proto_field_t *field, float *value);
#endif
