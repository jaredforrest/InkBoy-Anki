#include "font_atlas.h"
#include <stdlib.h>
#include <string.h>

#define ENTRY_SIZE 16u
#define HEADER_SIZE 12u

static uint32_t u32(const uint8_t *bytes)
{
    return (uint32_t)bytes[0] | (uint32_t)bytes[1] << 8 | (uint32_t)bytes[2] << 16 | (uint32_t)bytes[3] << 24;
}
static unsigned u16(const uint8_t *bytes) { return bytes[0] | (unsigned)bytes[1] << 8; }
static int i8(uint8_t byte) { return byte < 128 ? byte : (int)byte - 256; }

void ink_font_close(ink_font_t *font)
{
    if (font->file) fclose(font->file);
    free(font->index);
    font->file = NULL;
    font->index = NULL;
    font->count = font->size = 0;
}
bool ink_font_open(ink_font_t *font, unsigned size)
{
    if (font->file && font->size == size) return true;
    ink_font_close(font);
    if (!font->directory) return false;
    char path[256];
    int n = snprintf(path, sizeof(path), "%s/font-%u.ibf", font->directory, size);
    if (n < 0 || (size_t)n >= sizeof(path)) return false;
    font->file = fopen(path, "rb");
    if (!font->file) return false;
    uint8_t header[HEADER_SIZE];
    if (fseek(font->file, 0, SEEK_END)) goto fail;
    font->file_size = ftell(font->file);
    if (font->file_size < (long)HEADER_SIZE || fseek(font->file, 0, SEEK_SET) ||
        fread(header, 1, sizeof(header), font->file) != sizeof(header) ||
        memcmp(header, "IBF1", 4) || u32(header + 4) != size) goto fail;
    font->count = u32(header + 8);
    if (!font->count || font->count > 65536 ||
        (size_t)font->file_size < HEADER_SIZE + (size_t)font->count * ENTRY_SIZE) goto fail;
    size_t bytes = (size_t)font->count * ENTRY_SIZE;
    font->index = malloc(bytes);
    if (!font->index || fread(font->index, 1, bytes, font->file) != bytes) goto fail;
    uint32_t previous = 0;
    for (uint32_t i = 0; i < font->count; i++) {
        const uint8_t *entry = font->index + i * ENTRY_SIZE;
        uint32_t code = u32(entry);
        if (i && code <= previous) goto fail;
        previous = code;
        size_t bitmap = ((entry[10] + 7u) / 8u) * entry[11];
        if (u32(entry + 4) > (size_t)font->file_size - HEADER_SIZE - bytes ||
            bitmap > (size_t)font->file_size - HEADER_SIZE - bytes - u32(entry + 4)) goto fail;
    }
    font->size = size;
    return true;
fail:
    ink_font_close(font);
    return false;
}
static const uint8_t *find(ink_font_t *font, uint32_t cp)
{
    size_t lo = 0, hi = font->count;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        const uint8_t *entry = font->index + mid * ENTRY_SIZE;
        uint32_t code = u32(entry);
        if (code == cp) return entry;
        if (code < cp) lo = mid + 1; else hi = mid;
    }
    return cp == '?' ? NULL : find(font, '?');
}
unsigned ink_font_width(ink_font_t *font, const uint32_t *text, size_t length)
{
    unsigned width = 0;
    for (size_t i = 0; i < length; i++) {
        const uint8_t *entry = find(font, text[i]);
        if (entry) width += u16(entry + 8);
    }
    return width;
}
static void black(uint8_t *frame, int x, int y)
{
    if (x >= 0 && x < 200 && y >= 0 && y < 176)
        frame[y * 25 + x / 8] &= (uint8_t)~(0x80u >> (x % 8));
}
bool ink_font_draw(ink_font_t *font, uint8_t frame[INKBOY_FRAME_BYTES], int x, int y,
                   const uint32_t *text, size_t length)
{
    if (!font->file || !font->index) return false;
    for (size_t i = 0; i < length; i++) {
        const uint8_t *entry = find(font, text[i]);
        if (!entry) return false;
        unsigned width = entry[10], height = entry[11], stride = (width + 7) / 8;
        size_t offset = HEADER_SIZE + (size_t)font->count * ENTRY_SIZE + u32(entry + 4);
        if (fseek(font->file, (long)offset, SEEK_SET)) return false;
        for (unsigned row = 0; row < height; row++) {
            uint8_t bits[32];
            if (stride > sizeof(bits) || fread(bits, 1, stride, font->file) != stride) return false;
            for (unsigned col = 0; col < width; col++)
                if (!(bits[col / 8] & (0x80u >> (col % 8))))
                    black(frame, x + i8(entry[12]) + (int)col, y + i8(entry[13]) + (int)row);
        }
        x += (int)u16(entry + 8);
    }
    return true;
}
