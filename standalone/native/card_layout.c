#include "card_layout.h"
#include <ctype.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <limits.h>

#define MAX_TEXT 1024u
#define MAX_FIELDS 32u
#define MAX_LINES 128u

typedef struct { uint32_t text[MAX_TEXT]; size_t len; } text_t;
typedef struct { size_t start, length; } line_t;
static const unsigned sizes[] = {10, 12, 14, 16, 18, 20, 24, 28, 32, 40, 48, 64};

static uint32_t utf8(const unsigned char **cursor, const unsigned char *end)
{
    uint32_t code = *(*cursor)++;
    if (code < 128) return code;
    unsigned more;
    if ((code & 0xe0) == 0xc0) { code &= 31; more = 1; }
    else if ((code & 0xf0) == 0xe0) { code &= 15; more = 2; }
    else if ((code & 0xf8) == 0xf0) { code &= 7; more = 3; }
    else return '?';
    for (unsigned i = 0; i < more; i++) {
        if (*cursor == end || (**cursor & 0xc0) != 0x80) return '?';
        code = (code << 6) | (*(*cursor)++ & 63);
    }
    if (code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) return '?';
    return code;
}

static bool entity(const unsigned char **cursor, const unsigned char *end, uint32_t *code)
{
    const unsigned char *p = *cursor;
    const unsigned char *stop = memchr(p, ';', (size_t)(end - p));
    if (!stop || stop - p > 12) return false;
    size_t n = (size_t)(stop - p);
    struct { const char *name; uint32_t value; } named[] = {
        {"amp", '&'}, {"lt", '<'}, {"gt", '>'}, {"quot", '"'}, {"apos", '\''}, {"nbsp", ' '}, {"deg", 176},
    };
    for (unsigned i = 0; i < sizeof(named) / sizeof(named[0]); i++) {
        if (strlen(named[i].name) == n && !memcmp(p, named[i].name, n)) {
            *code = named[i].value; *cursor = stop + 1; return true;
        }
    }
    if (n > 1 && p[0] == '#') {
        char digits[13];
        memcpy(digits, p + 1, n - 1); digits[n - 1] = 0;
        char *tail;
        bool hex = digits[0] == 'x' || digits[0] == 'X';
        unsigned long value = strtoul(digits + hex, &tail, hex ? 16 : 10);
        if (*tail || !value || value > 0x10ffff) return false;
        *code = (uint32_t)value; *cursor = stop + 1; return true;
    }
    return false;
}

static bool clean(text_t *out, const char *str, size_t length)
{
    const unsigned char *p = (const unsigned char *)str, *end = p + length;
    out->len = 0;
    bool space = false;
    while (p < end) {
        uint32_t cp;
        if (*p == '<') {
            const unsigned char *stop = memchr(p, '>', (size_t)(end - p));
            if (stop) { p = stop + 1; space = out->len != 0; continue; }
        }
        if (*p == '&') {
            p++;
            if (!entity(&p, end, &cp)) cp = '&';
        } else cp = utf8(&p, end);
        if (cp == ' ' || cp == '\t' || cp == '\r' || cp == '\n' || cp == 160) {
            space = out->len != 0; continue;
        }
        if (space) {
            if (out->len >= MAX_TEXT) return false;
            out->text[out->len++] = ' '; space = false;
        }
        if (out->len >= MAX_TEXT) return false;
        out->text[out->len++] = cp;
    }
    return true;
}
static bool field(text_t *out, const char *fields, unsigned ordinal)
{
    const char *start = fields;
    for (unsigned i = 0; i < ordinal; i++) {
        start = strchr(start, 31);
        if (!start) { out->len = 0; return true; }
        start++;
    }
    const char *end = strchr(start, 31);
    return clean(out, start, end ? (size_t)(end - start) : strlen(start));
}
static bool center(ink_font_t *font, uint8_t *frame, const uint32_t *text, size_t len,
                   int y, unsigned preferred, unsigned minimum)
{
    for (int i = (int)(sizeof(sizes) / sizeof(sizes[0])) - 1; i >= 0; i--) {
        if (sizes[i] > preferred || sizes[i] < minimum) continue;
        if (!ink_font_open(font, sizes[i])) return false;
        unsigned width = ink_font_width(font, text, len);
        if (width <= 184)
            return ink_font_draw(font, frame, (200 - (int)width) / 2, y, text, len);
    }
    return false;
}
static bool plain(ink_font_t *font, uint8_t *frame, const char *str, int x, int y, unsigned size, bool right)
{
    text_t *text = malloc(sizeof(*text));
    if (!text) return false;
    bool ok = clean(text, str, strlen(str)) && ink_font_open(font, size);
    if (ok) {
        unsigned width = ink_font_width(font, text->text, text->len);
        ok = width <= 184 && ink_font_draw(font, frame, right ? x - (int)width : x, y, text->text, text->len);
    }
    free(text);
    return ok;
}
static void line(uint8_t *frame, unsigned start, unsigned end, unsigned y)
{
    for (unsigned x = start; x <= end; x++) frame[y * 25 + x / 8] &= (uint8_t)~(0x80u >> (x % 8));
}
static bool header(ink_font_t *font, uint8_t *frame, const char *title)
{
    memset(frame, 255, INKBOY_FRAME_BYTES);
    for (unsigned y = 8; y <= 20; y++) line(frame, 8, 11, y);
    line(frame, 8, 192, 28);
    return plain(font, frame, "ANKI", 17, 7, 10, false) && plain(font, frame, title, 192, 7, 10, true);
}

/* Prefer word boundaries; Chinese and very long tokens break at glyph boundaries. */
static size_t wrap(ink_font_t *font, const text_t *text, unsigned size, line_t *lines, size_t capacity)
{
    if (!ink_font_open(font, size)) return 0;
    size_t start = 0, count = 0;
    while (start < text->len && count < capacity) {
        size_t end = start, space = start;
        while (end < text->len) {
            if (ink_font_width(font, text->text + start, end - start + 1) > 184) break;
            if (text->text[end] == ' ') space = end;
            end++;
        }
        if (end == start) end++;
        else if (end < text->len && space > start) end = space;
        lines[count++] = (line_t){start, end - start};
        start = end;
        while (start < text->len && text->text[start] == ' ') start++;
    }
    return start == text->len ? count : 0;
}
static bool block(ink_font_t *font, uint8_t *frame, text_t *text, int y, unsigned size, unsigned max_lines)
{
    line_t lines[MAX_LINES];
    size_t count = wrap(font, text, size, lines, MAX_LINES);
    if (!count && text->len) return false;
    if (count > max_lines) return false;
    for (size_t i = 0; i < count; i++)
        if (!center(font, frame, text->text + lines[i].start, lines[i].length, y + (int)i * (int)(size + 5), size, size)) return false;
    return true;
}

/* Precision notes keep the primary answer as normal HTML text. Parse only the
 * bounded Back field. Legacy conversions continue through their original path. */
static bool precision_attribute(text_t *out, const char *start, const char *end, const char *prefix)
{
    const char *match = strstr(start, prefix);
    if (!match || match >= end) return false;
    match += strlen(prefix);
    if (match >= end) return false;
    const char *stop = memchr(match, '"', (size_t)(end - match));
    return stop && stop > match && clean(out, match, (size_t)(stop - match));
}

static bool precision_label(ink_font_t *font, uint8_t *frame, const char *label, int y)
{
    uint32_t text[16];
    size_t n = strlen(label);
    if (n > sizeof(text)/sizeof(text[0])) return false;
    for (size_t i = 0; i < n; i++) text[i] = (unsigned char)label[i];
    return center(font, frame, text, n, y - 9, 10, 10);
}

/* A standalone numeric fraction is represented as an inline math box. Dates,
 * ratios with letters and unit slashes remain normal text. */
static bool digit(uint32_t cp) { return cp >= '0' && cp <= '9'; }

typedef struct { size_t start, slash, end; } fraction_t;
static bool next_fraction(const uint32_t *s, size_t len, size_t start, fraction_t *fraction)
{
    for (size_t i = start; i < len; i++) {
        if (!digit(s[i]) || (i && (digit(s[i-1]) || s[i-1] == '/' || s[i-1] == '.'))) continue;
        size_t slash = i;
        while (slash < len && digit(s[slash])) slash++;
        if (slash + 1 >= len || (s[slash] != '/' && s[slash] != 0x2044) || !digit(s[slash+1])) continue;
        size_t end = slash + 1;
        while (end < len && digit(s[end])) end++;
        if (end < len && (s[end] == '/' || s[end] == '.' || s[end] == 0x2044)) continue;
        *fraction = (fraction_t){i, slash, end};
        return true;
    }
    return false;
}

/* Fit the entire mixed number and its units as one centered run. The math box
 * is vertically aligned with the surrounding digits, with independent widths
 * for numerator and denominator. */
static bool stacked_quantity(ink_font_t *font, uint8_t *frame, const text_t *value,
                             int y, unsigned high, unsigned low)
{
    fraction_t fraction;
    if (!next_fraction(value->text, value->len, 0, &fraction)) return false;
    for (size_t k = sizeof(sizes)/sizeof(sizes[0]); k-- > 0;) {
        unsigned size = sizes[k];
        if (size > high || size < low) continue;
        unsigned small = 10;
        for (size_t i = 0; i < sizeof(sizes)/sizeof(sizes[0]); i++)
            if (sizes[i] <= size * 2 / 3) small = sizes[i];
        int middle = y - (int)size / 3;
        if (middle - (int)small - 3 < 30 || middle + (int)small + 5 >= 176) continue;
        unsigned width = 0;
        size_t pos = 0;
        while (next_fraction(value->text, value->len, pos, &fraction)) {
            if (!ink_font_open(font, size)) return false;
            width += ink_font_width(font, value->text + pos, fraction.start - pos);
            if (!ink_font_open(font, small)) return false;
            unsigned a = ink_font_width(font, value->text + fraction.start, fraction.slash - fraction.start);
            unsigned b = ink_font_width(font, value->text + fraction.slash + 1, fraction.end - fraction.slash - 1);
            width += (a > b ? a : b) + 4;
            pos = fraction.end;
        }
        if (!ink_font_open(font, size)) return false;
        width += ink_font_width(font, value->text + pos, value->len - pos);
        if (width > 182) continue;
        int x = (200 - (int)width) / 2;
        int top = y - (int)((size * 4 + 2) / 5);
        pos = 0;
        while (next_fraction(value->text, value->len, pos, &fraction)) {
            if (!ink_font_open(font, size) || !ink_font_draw(font, frame, x, top, value->text + pos, fraction.start - pos)) return false;
            x += (int)ink_font_width(font, value->text + pos, fraction.start - pos);
            if (!ink_font_open(font, small)) return false;
            unsigned a = ink_font_width(font, value->text + fraction.start, fraction.slash - fraction.start);
            unsigned b = ink_font_width(font, value->text + fraction.slash + 1, fraction.end - fraction.slash - 1);
            unsigned box = (a > b ? a : b) + 4;
            if (!ink_font_draw(font, frame, x + (int)(box-a)/2, middle-(int)small-3, value->text+fraction.start, fraction.slash-fraction.start) ||
                !ink_font_draw(font, frame, x + (int)(box-b)/2, middle+1, value->text+fraction.slash+1, fraction.end-fraction.slash-1)) return false;
            line(frame, (unsigned)x, (unsigned)x+box-1, (unsigned)middle);
            x += (int)box;
            pos = fraction.end;
        }
        return ink_font_open(font, size) && ink_font_draw(font, frame, x, top, value->text+pos, value->len-pos);
    }
    return false;
}

/* Split only between quantities, never between a fraction and its whole part
 * or a number and its unit. Each line shares a font and stays above the footer. */
static bool quantity(ink_font_t *font, uint8_t *frame, const text_t *value, int y,
                     unsigned high, unsigned low, unsigned max_double)
{
    if (stacked_quantity(font, frame, value, y, high, low)) return true;
    for (size_t k = sizeof(sizes) / sizeof(sizes[0]); k-- > 0;) {
        unsigned size = sizes[k];
        if (size > high || size < low) continue;
        if (!ink_font_open(font, size)) return false;
        unsigned full = ink_font_width(font, value->text, value->len);
        int top = y - (int)((size * 4 + 2) / 5);
        if (full <= 182)
            return center(font, frame, value->text, value->len, top, size, size);
        if (size > max_double || (size > low && full * (size - 2) <= 180 * size)) continue;
        size_t cut = 0;
        unsigned best = 183;
        for (size_t i = 1; i + 1 < value->len; i++) {
            const uint32_t *s = value->text;
            if (s[i] != ' ' || s[i - 1] < 'a' || s[i - 1] > 'z' ||
                s[i + 1] < '0' || s[i + 1] > '9') continue;
            unsigned a = ink_font_width(font, s, i);
            unsigned b = ink_font_width(font, s + i + 1, value->len - i - 1);
            unsigned wider = a > b ? a : b;
            if (wider < best) { cut = i; best = wider; }
        }
        if (cut) {
            int offset = (int)size / 2 + 2;
            return center(font, frame, value->text, cut, top - offset, size, size)
                && center(font, frame, value->text + cut + 1, value->len - cut - 1, top + offset, size, size);
        }
    }
    return false;
}

static bool precision_card(ink_font_t *font, uint8_t *frame, text_t text[4],
                           const char *fields, bool answer)
{
    const char *back = strchr(fields, 31);
    if (!back || !(back = strchr(back + 1, 31))) return false;
    back++;
    const char *end = strchr(back, 31);
    if (!end || strncmp(back, "<span ", 6)) return false;
    const char *tag = memchr(back, '>', (size_t)(end - back));
    if (!tag || !precision_attribute(&text[3], back, tag, "data-uc=\"")) return false;
    bool exact = text[3].len == 5 && text[3].text[0] == 'E';
    char category[25];
    if (text[0].len >= sizeof(category)) return false;
    for (size_t i = 0; i < text[0].len; i++) {
        if (text[0].text[i] > 127) return false;
        category[i] = (char)toupper((unsigned char)text[0].text[i]);
    }
    category[text[0].len] = 0;
    if (!header(font, frame, category)) return false;
    if (!answer) {
        if (!quantity(font, frame, &text[1], 75, 32, 16, 28)) return false;
        line(frame, 83, 117, 114);
        return precision_label(font, frame, "TO", 127)
            && quantity(font, frame, &text[2], 152, 24, 12, 0);
    }
    bool ref_exact = precision_attribute(&text[3], back, tag, "data-label=\"")
                      && text[3].len == 5 && text[3].text[0] == 'E';
    bool ref = precision_attribute(&text[3], back, tag, "data-ref=\"");
    if (!precision_label(font, frame, exact ? "EXACT" : "ROUNDED", ref ? 44 : 57) ||
        !quantity(font, frame, &text[2], ref ? 80 : 99, 32, 16, ref ? 24 : 28)) return false;
    if (!ref) return true;
    line(frame, 82, 118, 111);
    return precision_label(font, frame, ref_exact ? "EXACT" : "MORE DIGITS", 124)
        && quantity(font, frame, &text[3], 152, 18, 12, 16);
}

typedef enum { LAYOUT_UNSUPPORTED, LAYOUT_QUANTITY, LAYOUT_LANGUAGE, LAYOUT_FIELDS } layout_kind_t;
typedef struct {
    layout_kind_t kind;
    unsigned front[MAX_FIELDS], back[MAX_FIELDS], front_count, back_count;
    bool front_join[MAX_FIELDS], back_join[MAX_FIELDS];
} layout_t;

/* An optional note field describes the layout independently of its deck name.
 * The original two layouts are also available by explicit profile name. */
static bool ordinals(const char **p, const char *end, unsigned *out, bool *joined, unsigned *count)
{
    do {
        if (*p == end || **p < '0' || **p > '9' || *count == MAX_FIELDS) return false;
        unsigned value = 0;
        while (*p < end && **p >= '0' && **p <= '9') {
            value = value * 10 + (unsigned)(*(*p)++ - '0');
            if (value >= MAX_FIELDS) return false;
        }
        out[*count] = value;
        joined[*count] = *p < end && **p == '+';
        (*count)++;
        if (*p == end || (**p != ',' && **p != '+')) break;
        (*p)++;
    } while (true);
    return true;
}
static layout_t parse_layout(const char *start, const char *end, const char *fields, unsigned metadata_index)
{
    layout_t layout = {0};
    const char marker[] = "inkboy:v1:";
    if ((size_t)(end-start) < sizeof(marker)-1 || memcmp(start, marker, sizeof(marker)-1)) return layout;
    const char *p = start + sizeof(marker)-1;
    if (end-p == 8 && !memcmp(p, "quantity", 8)) layout.kind = LAYOUT_QUANTITY;
    else if (end-p == 8 && !memcmp(p, "language", 8)) layout.kind = LAYOUT_LANGUAGE;
    else if (end-p >= 6 && !memcmp(p, "front=", 6)) {
        p += 6;
        if (!ordinals(&p, end, layout.front, layout.front_join, &layout.front_count) || end-p < 6 || memcmp(p, ";back=", 6)) return (layout_t){0};
        p += 6;
        if (!ordinals(&p, end, layout.back, layout.back_join, &layout.back_count) || p != end) return (layout_t){0};
        layout.kind = LAYOUT_FIELDS;
        unsigned fields_count = 1;
        for (const char *f = fields; *f; f++) if (*f == 31) fields_count++;
        for (unsigned i = 0; i < layout.front_count; i++)
            if (layout.front[i] >= fields_count || layout.front[i] == metadata_index) return (layout_t){0};
        for (unsigned i = 0; i < layout.back_count; i++)
            if (layout.back[i] >= fields_count || layout.back[i] == metadata_index) return (layout_t){0};
    }
    return layout;
}

static layout_t note_layout(const char *deck, const char *fields, const char *metadata)
{
    if (metadata && *metadata) return parse_layout(metadata, metadata+strlen(metadata), fields, UINT_MAX);
    const char *start = fields;
    unsigned index = 0;
    const char marker[] = "inkboy:v1:";
    while (start && index < MAX_FIELDS) {
        const char *end = strchr(start, 31);
        if (!end) end = start + strlen(start);
        if ((size_t)(end-start) >= sizeof(marker)-1 && !memcmp(start, marker, sizeof(marker)-1))
            return parse_layout(start, end, fields, index);
        start = *end ? end + 1 : NULL;
        index++;
    }
    layout_t layout = {0};
    if (strstr(deck, "Unit Conversions")) layout.kind = LAYOUT_QUANTITY;
    else if (strstr(deck, "Mandarin Bridge")) layout.kind = LAYOUT_LANGUAGE;
    return layout;
}

bool inkboy_card_supported_layout(const char *deck, const char *fields, const char *metadata)
{
    return deck && fields && note_layout(deck, fields, metadata).kind != LAYOUT_UNSUPPORTED;
}

bool inkboy_card_supported(const char *deck, const char *fields)
{
    return inkboy_card_supported_layout(deck, fields, NULL);
}

/* A '+' group composes short related fields with a prominent first block.
 * If it cannot fit, the caller paginates its fields independently. */
static unsigned grouped_height(ink_font_t *font, const char *fields, const unsigned *order,
                               unsigned count, text_t *value, uint8_t *frame, int y)
{
    unsigned height = 0, shown = 0;
    for (unsigned i = 0; i < count; i++) {
        if (!field(value, fields, order[i])) return 0;
        if (!value->len) continue;
        unsigned size = shown == 0 ? 28 : shown == 1 ? 18 : 14;
        line_t lines[MAX_LINES];
        size_t rows = wrap(font, value, size, lines, MAX_LINES);
        if (!rows) return 0;
        if (shown) height += 7;
        unsigned stride = size + 4;
        if (height + rows * stride > 136) return 0;
        if (frame) {
            for (size_t row = 0; row < rows; row++)
                if (!center(font, frame, value->text + lines[row].start, lines[row].length,
                            y+(int)height+(int)row*(int)stride, size, size)) return 0;
        }
        height += (unsigned)rows * stride;
        shown++;
    }
    return height;
}

/* Each selected field is one or more pages. Large short prompts and answers
 * use the available space; longer fields wrap and paginate at readable size. */
static bool generic_card(ink_font_t *font, uint8_t *frame, const char *fields, const layout_t *layout,
                         bool answer, unsigned page, unsigned *pages, text_t *value)
{
    const unsigned *order = answer ? layout->back : layout->front;
    const bool *joined = answer ? layout->back_join : layout->front_join;
    unsigned count = answer ? layout->back_count : layout->front_count;
    unsigned total = 0;
    bool drawn = false;
    for (unsigned i = 0; i < count; i++) {
        unsigned last = i;
        while (last + 1 < count && joined[last]) last++;
        if (last > i) {
            unsigned height = grouped_height(font, fields, order+i, last-i+1, value, NULL, 0);
            if (height) {
                if (page == total) {
                    if (!header(font, frame, answer ? "ANSWER" : "QUESTION") ||
                        !grouped_height(font, fields, order+i, last-i+1, value, frame, 34+(140-(int)height)/2)) return false;
                    drawn = true;
                }
                total++;
                i = last;
                continue;
            }
        }
        if (!field(value, fields, order[i])) return false;
        if (!value->len) continue;
        line_t lines[MAX_LINES];
        size_t n = wrap(font, value, 18, lines, MAX_LINES);
        if (!n) return false;
        unsigned section_pages = (unsigned)((n + 5) / 6);
        if (page >= total && page-total < section_pages) {
            if (!header(font, frame, answer ? "ANSWER" : "QUESTION")) return false;
            if (n == 1 && (stacked_quantity(font, frame, value, 110, 40, 18) ||
                center(font, frame, value->text, value->len, 65, 40, 18))) {
                drawn = true;
            } else {
                size_t first = (size_t)(page-total)*6;
                size_t rows = n-first < 6 ? n-first : 6;
                int y = 39 + (int)(6-rows)*11;
                for (size_t row = 0; row < rows; row++)
                    if (!center(font, frame, value->text+lines[first+row].start, lines[first+row].length,
                                y+(int)row*22, 18, 18)) return false;
                drawn = true;
            }
        }
        total += section_pages;
    }
    *pages = total;
    return drawn;
}

bool inkboy_render_card_from_template(const char *font_directory, const char *deck_name, const char *fields,
                                  const char *metadata, bool answer, unsigned page, unsigned *pages, unsigned *audio_field,
                                  uint8_t frame[INKBOY_FRAME_BYTES])
{
    if (audio_field) *audio_field = UINT_MAX;
    if (!font_directory || !deck_name || !fields || !pages || !frame) return false;
    ink_font_t font = {.directory = font_directory};
    text_t *text = calloc(4, sizeof(*text));
    bool ok = false;
    if (!text) return false;
    layout_t layout = note_layout(deck_name, fields, metadata);
    if (layout.kind == LAYOUT_FIELDS) {
        ok = generic_card(&font, frame, fields, &layout, answer, page, pages, text);
    } else if (layout.kind == LAYOUT_QUANTITY) {
        *pages = 1;
        if (page || !field(&text[0], fields, 0) || !field(&text[1], fields, 1) ||
            !field(&text[2], fields, answer ? 2 : 4) || !text[1].len || !text[2].len) goto done;
        if (precision_card(&font, frame, text, fields, answer)) {
            ok = true;
            goto done;
        }
        if (!header(&font, frame, answer ? "RESULT" : "CONVERT")) goto done;
        for (size_t i = 0; i < text[0].len; i++) if (text[0].text[i] >= 'a' && text[0].text[i] <= 'z') text[0].text[i] -= 32;
        if (!ink_font_draw(&font, frame, 9, 36, text[0].text, text[0].len)) goto done;
        if (answer) {
            if (!stacked_quantity(&font, frame, &text[2], 99, 32, 18) &&
                !center(&font, frame, text[2].text, text[2].len, 69, 32, 18) &&
                !block(&font, frame, &text[2], 55, 20, 2)) goto done;
            line(frame, 82, 118, 119);
            ok = center(&font, frame, text[1].text, text[1].len, 134, 16, 10);
        } else {
            if (!stacked_quantity(&font, frame, &text[1], 97, 32, 18) &&
                !center(&font, frame, text[1].text, text[1].len, 67, 32, 20) &&
                !block(&font, frame, &text[1], 52, 20, 2) &&
                !block(&font, frame, &text[1], 43, 16, 3)) goto done;
            line(frame, 82, 118, 116);
            if (!plain(&font, frame, "TO", 94, 124, 10, false)) goto done;
            ok = center(&font, frame, text[2].text, text[2].len, 143, 20, 12);
        }
    } else if (layout.kind == LAYOUT_LANGUAGE) {
        if (!field(&text[0], fields, 0) || !text[0].len) goto done;
        if (!answer) {
            *pages = 1;
            if (page || !header(&font, frame, "MANDARIN") ||
                !center(&font, frame, text[0].text, text[0].len, 52, 64, 28)) goto done;
            line(frame, 79, 121, 137);
            ok = plain(&font, frame, "SAY IT / DEFINE IT", 48, 148, 12, false);
        } else {
            if (!field(&text[1], fields, 2) || !field(&text[2], fields, 18) ||
                (!text[2].len && !field(&text[2], fields, 3)) || !field(&text[3], fields, 5)) goto done;
            line_t lines[MAX_LINES];
            size_t count = wrap(&font, &text[2], 16, lines, MAX_LINES);
            if (!count && text[2].len) goto done;
            unsigned meanings = 1 + (count > 3 ? (unsigned)((count - 3 + 4) / 5) : 0);
            text_t *context_text = calloc(2, sizeof(*context_text));
            if (!context_text) goto done;
            /* Determine whether the example fits a single balanced page; if
               not, allocate separate pages without clipping any words. */
            line_t probe[MAX_LINES];
            size_t chinese_count = wrap(&font, &text[3], 24, probe, MAX_LINES);
            bool context_ok = field(&context_text[0], fields, 7) && field(&context_text[1], fields, 8);
            size_t pinyin_count = context_ok ? wrap(&font, &context_text[0], 14, probe, MAX_LINES) : 0;
            size_t translation_count = context_ok ? wrap(&font, &context_text[1], 12, probe, MAX_LINES) : 0;
            if (!context_ok || (text[3].len && !chinese_count) || (context_text[0].len && !pinyin_count) ||
                (context_text[1].len && !translation_count)) { free(context_text); goto done; }
            bool separate = chinese_count > 2 || pinyin_count > 2 || translation_count > 2;
            unsigned chinese_pages = (unsigned)((chinese_count + 3) / 4);
            unsigned pinyin_pages = (unsigned)((pinyin_count + 5) / 6);
            unsigned translation_pages = (unsigned)((translation_count + 5) / 6);
            *pages = meanings + (text[3].len ? separate ? chinese_pages + pinyin_pages + translation_pages : 1 : 0);
            free(context_text);
            if (page >= *pages) goto done;
            if (audio_field) *audio_field = page < meanings ? 4 : 6;
            char heading[48];
            snprintf(heading, sizeof(heading), "MEANING %u/%u", page + 1, *pages);
            if (page == 0) {
                bool compact = count >= 3;
                if (!header(&font, frame, heading) ||
                    !center(&font, frame, text[0].text, text[0].len, 35, compact ? 40 : 48, 24) ||
                    !center(&font, frame, text[1].text, text[1].len, compact ? 82 : 91, 20, 12)) goto done;
                line(frame, 67, 133, compact ? 110 : 122);
                for (size_t i = 0; i < count && i < 3; i++)
                    if (!center(&font, frame, text[2].text + lines[i].start, lines[i].length,
                                (compact ? 117 : 129) + (int)i * 18, 16, 16)) goto done;
                ok = true;
            } else if (page < meanings) {
                if (!header(&font, frame, heading)) goto done;
                size_t start = 3 + (size_t)(page - 1) * 5;
                for (size_t i = start; i < count && i < start + 5; i++)
                    if (!center(&font, frame, text[2].text + lines[i].start, lines[i].length, 43 + (int)(i - start) * 24, 16, 16)) goto done;
                ok = true;
            } else if (separate) {
                unsigned subpage = page - meanings;
                text_t *value = &text[3];
                const char *title = "EXAMPLE";
                unsigned size = 24, rows = 4;
                if (subpage >= chinese_pages) {
                    subpage -= chinese_pages;
                    value = &text[0]; title = "PRONUNCIATION"; size = 14; rows = 6;
                    if (!field(value, fields, 7)) goto done;
                    if (subpage >= pinyin_pages) {
                        subpage -= pinyin_pages;
                        value = &text[1]; title = "TRANSLATION"; size = 12; rows = 6;
                        if (!field(value, fields, 8)) goto done;
                    }
                }
                size_t line_count = wrap(&font, value, size, lines, MAX_LINES);
                snprintf(heading, sizeof(heading), "%s %u/%u", title, page + 1, *pages);
                if (!line_count || !header(&font, frame, heading)) goto done;
                size_t start = (size_t)subpage * rows;
                for (size_t i = start; i < line_count && i < start + rows; i++)
                    if (!center(&font, frame, value->text + lines[i].start, lines[i].length, 39 + (int)(i - start) * (int)(size + 7), size, size)) goto done;
                ok = true;
            } else {
                snprintf(heading, sizeof(heading), "IN CONTEXT %u/%u", page + 1, *pages);
                if (!header(&font, frame, heading) ||
                    !field(&text[0], fields, 7) || !field(&text[1], fields, 8)) goto done;
                if (!block(&font, frame, &text[3], 39, 24, 2) && !block(&font, frame, &text[3], 39, 18, 2)) goto done;
                if (!block(&font, frame, &text[0], 106, 14, 2)) goto done;
                ok = block(&font, frame, &text[1], 146, 12, 2);
            }
        }
    }
done:
    ink_font_close(&font);
    free(text);
    return ok;
}


bool inkboy_render_card_with_audio(const char *font_directory, const char *deck_name, const char *fields,
                                  bool answer, unsigned page, unsigned *pages, unsigned *audio_field,
                                  uint8_t frame[INKBOY_FRAME_BYTES])
{
    return inkboy_render_card_from_template(font_directory, deck_name, fields, NULL,
                                            answer, page, pages, audio_field, frame);
}


bool inkboy_render_card(const char *font_directory, const char *deck_name, const char *fields,
                       bool answer, unsigned page, unsigned *pages, uint8_t frame[INKBOY_FRAME_BYTES])
{
    return inkboy_render_card_with_audio(font_directory, deck_name, fields, answer,
                                         page, pages, NULL, frame);
}
