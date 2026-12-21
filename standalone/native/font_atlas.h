#ifndef INKBOY_FONT_ATLAS_H
#define INKBOY_FONT_ATLAS_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#define INKBOY_FRAME_BYTES 5000u

typedef struct {
    FILE *file;
    uint8_t *index;
    uint32_t count;
    unsigned size;
    long file_size;
    const char *directory;
} ink_font_t;

void ink_font_close(ink_font_t *font);
bool ink_font_open(ink_font_t *font, unsigned size);
unsigned ink_font_width(ink_font_t *font, const uint32_t *text, size_t length);
bool ink_font_draw(ink_font_t *font, uint8_t frame[INKBOY_FRAME_BYTES], int x, int y,
                   const uint32_t *text, size_t length);
#endif
