#include "protobuf.h"
#include <string.h>
#include <math.h>

static bool varint(proto_reader_t *reader, uint64_t *value)
{
    *value = 0;
    for (unsigned shift = 0; shift < 64; shift += 7) {
        if (reader->cursor == reader->end) return false;
        uint8_t byte = *reader->cursor++;
        if (shift == 63 && byte > 1) return false;
        *value |= (uint64_t)(byte & 127) << shift;
        if (!(byte & 128)) return true;
    }
    return false;
}

int proto_next(proto_reader_t *reader, proto_field_t *field)
{
    if (reader->cursor == reader->end) return 0;
    uint64_t key, length;
    memset(field, 0, sizeof(*field));
    if (!varint(reader, &key) || !(key >> 3) || (key >> 3) > 0x1fffffff) return -1;
    field->field = (unsigned)(key >> 3);
    field->wire = (unsigned)(key & 7);
    switch (field->wire) {
        case 0: return varint(reader, &field->integer) ? 1 : -1;
        case 1: length = 8; break;
        case 2: if (!varint(reader, &length)) return -1; break;
        case 5: length = 4; break;
        default: return -1;
    }
    if (length > (uint64_t)(reader->end - reader->cursor)) return -1;
    field->bytes = reader->cursor;
    field->length = (size_t)length;
    reader->cursor += length;
    return 1;
}

bool proto_float(const proto_field_t *field, float *value)
{
    if (field->wire != 5 || field->length != 4) return false;
    uint32_t bits = 0;
    for (unsigned i = 0; i < 4; i++) bits |= (uint32_t)field->bytes[i] << (i * 8);
    memcpy(value, &bits, sizeof(bits));
    return isfinite(*value);
}
