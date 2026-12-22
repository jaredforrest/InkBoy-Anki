#ifndef INKBOY_CARD_LAYOUT_H
#define INKBOY_CARD_LAYOUT_H
#include "font_atlas.h"

bool inkboy_card_supported(const char *deck_name, const char *fields);
bool inkboy_card_supported_layout(const char *deck_name, const char *fields, const char *metadata);
bool inkboy_render_card_with_media(const char *font_directory, const char *deck_name, const char *fields,
                                    const char *metadata, bool answer, unsigned page, unsigned *pages,
                                    unsigned *audio_field, unsigned *audio_source, uint8_t frame[INKBOY_FRAME_BYTES]);
bool inkboy_render_card_from_template(const char *font_directory, const char *deck_name, const char *fields,
                                      const char *metadata, bool answer, unsigned page, unsigned *pages,
                                      unsigned *audio_field, uint8_t frame[INKBOY_FRAME_BYTES]);

/* Render one page from a note's actual field string. Footer is supplied by the
 * existing InkBoy UI, so only rows 0..175 are rendered here. */
bool inkboy_render_card(const char *font_directory, const char *deck_name, const char *fields,
                       bool answer, unsigned page, unsigned *pages,
                       uint8_t frame[INKBOY_FRAME_BYTES]);
/* Reports the pronunciation field for the rendered page, or UINT_MAX if none. */
bool inkboy_render_card_with_audio(const char *font_directory, const char *deck_name, const char *fields,
                                  bool answer, unsigned page, unsigned *pages, unsigned *audio_field,
                                  uint8_t frame[INKBOY_FRAME_BYTES]);
#endif
