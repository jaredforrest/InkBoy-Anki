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
                           const char *fields, unsigned result_field, bool answer)
{
    const char *back = fields;
    for (unsigned i = 0; i < result_field; i++) {
        back = strchr(back, 31);
        if (!back) return false;
        back++;
    }
    const char *end = strchr(back, 31);
    if (!end) end = back + strlen(back);
    if (end-back < 6 || strncmp(back, "<span ", 6)) return false;
    const char *tag = memchr(back, '>', (size_t)(end - back));
    if (!tag || (!precision_attribute(&text[3], back, tag, "data-precision=\"") &&
        !precision_attribute(&text[3], back, tag, "data-uc=\""))) return false;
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

typedef enum { LAYOUT_UNSUPPORTED, LAYOUT_FIELDS } layout_kind_t;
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
    if (end-p >= 6 && !memcmp(p, "front=", 6)) {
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

static const char *layout_metadata(const char *fields, const char *metadata, const char **end, unsigned *index)
{
    if (metadata && *metadata) { *end = metadata+strlen(metadata); *index = UINT_MAX; return metadata; }
    const char *start = fields;
    for (*index = 0; start && *index < MAX_FIELDS; (*index)++) {
        *end = strchr(start, 31);
        if (!*end) *end = start+strlen(start);
        if (*end-start >= 10 && (!memcmp(start,"inkboy:v1:",10) || !memcmp(start,"inkboy:v2:",10))) return start;
        start = **end ? *end+1 : NULL;
    }
    return NULL;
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
    return drawn || page == UINT_MAX;
}

/* Layouts are sequences of reusable sections, declared by a shared card
 * template. Field names are resolved by the collection reader. */
typedef enum {
    SECTION_TEXT,
    SECTION_COMPARE,
    SECTION_PRECISION,
    SECTION_HERO,
    SECTION_DETAIL,
    SECTION_CONTEXT,
    SECTION_VOICE
} section_kind_t;
typedef struct {
    section_kind_t kind;
    unsigned fields[6], count;
    char labels[4][48];
} section_t;

static const char quantity_v1[] = "inkboy:v2:front=compare(0,1,4,2);back=precision(0,1,2)";
static const char language_v1[] =
    "inkboy:v2:front=hero(0,MANDARIN,SAY IT / DEFINE "
    "IT);back=detail(0,2,18,3,4,0,MEANING)|context(5,7,8,6,5,EXAMPLE,PRONUNCIATION,TRANSLATION,IN CONTEXT)";

static bool same_span(const char *begin, const char *end, const char *literal)
{
    return (size_t)(end - begin) == strlen(literal) && !memcmp(begin, literal, (size_t)(end - begin));
}

static const char *upgrade_metadata(const char *start, const char **end)
{
    if (!start) return NULL;
    if (same_span(start, *end, "inkboy:v1:quantity"))
        start = quantity_v1;
    else if (same_span(start, *end, "inkboy:v1:language"))
        start = language_v1;
    else
        return start;
    *end = start + strlen(start);
    return start;
}

static bool parse_section(const char **cursor, const char *end, section_t *section, unsigned fields_count,
                          unsigned metadata_index)
{
    const char *start = *cursor, *open = memchr(start, '(', (size_t)(end - start));
    if (!open) return false;
    struct {
        const char *name;
        section_kind_t kind;
        unsigned fields, labels;
    } formats[] = {
        {"text", SECTION_TEXT, 0, 0},   {"compare", SECTION_COMPARE, 4, 0}, {"precision", SECTION_PRECISION, 3, 0},
        {"hero", SECTION_HERO, 1, 2},   {"detail", SECTION_DETAIL, 6, 1},   {"context", SECTION_CONTEXT, 5, 4},
        {"voice", SECTION_VOICE, 3, 0},
    };
    unsigned format = 0;
    while (format < sizeof(formats) / sizeof(formats[0]) && !same_span(start, open, formats[format].name))
        format++;
    if (format == sizeof(formats) / sizeof(formats[0])) return false;
    memset(section, 0, sizeof(*section));
    section->kind = formats[format].kind;
    unsigned required = formats[format].fields, labels = formats[format].labels;
    const char *p = open + 1;
    unsigned arguments = 0;
    for (;;) {
        const char *stop = p;
        while (stop < end && *stop != ',' && *stop != ')')
            stop++;
        if (stop == end || stop == p) return false;
        if (section->kind == SECTION_TEXT || arguments < required) {
            if (section->count == 6) return false;
            unsigned value = 0;
            if (same_span(p, stop, "-"))
                value = UINT_MAX;
            else {
                for (const char *q = p; q < stop; q++) {
                    if (*q < '0' || *q > '9') return false;
                    value = value * 10 + (unsigned)(*q - '0');
                    if (value >= MAX_FIELDS) return false;
                }
                if (value >= fields_count || value == metadata_index) return false;
            }
            section->fields[section->count++] = value;
        } else {
            unsigned n = arguments - required;
            if (n >= labels || stop - p >= (ptrdiff_t)sizeof(section->labels[n])) return false;
            memcpy(section->labels[n], p, (size_t)(stop - p));
        }
        arguments++;
        if (*stop == ')') {
            p = stop + 1;
            break;
        }
        p = stop + 1;
    }
    if (section->kind == SECTION_TEXT ? !section->count : arguments != required + labels) return false;
    if (p < end) {
        if (*p != '|' || p + 1 == end) return false;
        p++;
    }
    *cursor = p;
    return true;
}

static bool side_span(const char *metadata, const char *end, bool answer, const char **start, const char **stop)
{
    const char prefix[] = "inkboy:v2:front=";
    if ((size_t)(end - metadata) < sizeof(prefix) - 1 || memcmp(metadata, prefix, sizeof(prefix) - 1)) return false;
    const char *front = metadata + sizeof(prefix) - 1;
    const char *split = memchr(front, ';', (size_t)(end - front));
    if (!split || end - split < 6 || memcmp(split, ";back=", 6)) return false;
    *start = answer ? split + 6 : front;
    *stop = answer ? end : split;
    return *start < *stop;
}

static unsigned field_count(const char *fields)
{
    unsigned count = 1;
    for (const char *p = fields; *p; p++)
        if (*p == 31) count++;
    return count;
}

static bool validate_sections(const char *metadata, const char *end, const char *fields, unsigned index)
{
    for (unsigned side = 0; side < 2; side++) {
        const char *p, *stop;
        if (!side_span(metadata, end, side, &p, &stop)) return false;
        unsigned count = 0;
        while (p < stop) {
            section_t section;
            if (++count > 32 || !parse_section(&p, stop, &section, field_count(fields), index)) return false;
        }
    }
    return true;
}

bool inkboy_card_supported_layout(const char *deck, const char *fields, const char *metadata)
{
    (void)deck;
    if (!fields) return false;
    const char *end;
    unsigned index;
    const char *start = upgrade_metadata(layout_metadata(fields, metadata, &end, &index), &end);
    if (!start) return false;
    if (end - start >= 10 && !memcmp(start, "inkboy:v2:", 10)) return validate_sections(start, end, fields, index);
    return parse_layout(start, end, fields, index).kind != LAYOUT_UNSUPPORTED;
}

bool inkboy_card_supported(const char *deck, const char *fields)
{
    return inkboy_card_supported_layout(deck, fields, NULL);
}

static bool section_field(text_t *text, const char *fields, unsigned ordinal)
{
    if (ordinal == UINT_MAX) {
        text->len = 0;
        return true;
    }
    return field(text, fields, ordinal);
}

static bool render_quantity(ink_font_t *font, uint8_t *frame, text_t text[4], const char *fields,
                            const section_t *section)
{
    bool answer = section->kind == SECTION_PRECISION;
    unsigned result = section->fields[answer ? 2 : 3];
    if (!section_field(&text[0], fields, section->fields[0]) || !section_field(&text[1], fields, section->fields[1]) ||
        !section_field(&text[2], fields, section->fields[2]) || !text[1].len || !text[2].len)
        return false;
    if (result != UINT_MAX && precision_card(font, frame, text, fields, result, answer)) return true;
    if (!header(font, frame, answer ? "RESULT" : "CONVERT")) return false;
    for (size_t i = 0; i < text[0].len; i++)
        if (text[0].text[i] >= 'a' && text[0].text[i] <= 'z') text[0].text[i] -= 32;
    if (!ink_font_draw(font, frame, 9, 36, text[0].text, text[0].len)) return false;
    if (answer) {
        if (!stacked_quantity(font, frame, &text[2], 99, 32, 18) &&
            !center(font, frame, text[2].text, text[2].len, 69, 32, 18) && !block(font, frame, &text[2], 55, 20, 2))
            return false;
        line(frame, 82, 118, 119);
        return center(font, frame, text[1].text, text[1].len, 134, 16, 10);
    }
    if (!stacked_quantity(font, frame, &text[1], 97, 32, 18) &&
        !center(font, frame, text[1].text, text[1].len, 67, 32, 20) && !block(font, frame, &text[1], 52, 20, 2) &&
        !block(font, frame, &text[1], 43, 16, 3))
        return false;
    line(frame, 82, 118, 116);
    return plain(font, frame, "TO", 94, 124, 10, false) && center(font, frame, text[2].text, text[2].len, 143, 20, 12);
}

static bool detail_lines(ink_font_t *font, const char *fields, const section_t *section, text_t text[4],
                         line_t lines[MAX_LINES], size_t *count)
{
    if (!section_field(&text[0], fields, section->fields[0]) || !text[0].len ||
        !section_field(&text[1], fields, section->fields[1]) || !section_field(&text[2], fields, section->fields[2]) ||
        (!text[2].len && !section_field(&text[2], fields, section->fields[3])))
        return false;
    *count = wrap(font, &text[2], 16, lines, MAX_LINES);
    return *count || !text[2].len;
}

static bool render_detail(ink_font_t *font, uint8_t *frame, text_t text[4], const char *fields,
                          const section_t *section, unsigned page, unsigned global_page, unsigned total)
{
    line_t lines[MAX_LINES];
    size_t count;
    if (!detail_lines(font, fields, section, text, lines, &count)) return false;
    char heading[64];
    snprintf(heading, sizeof(heading), "%s %u/%u", section->labels[0], global_page + 1, total);
    if (!header(font, frame, heading)) return false;
    if (!page) {
        bool compact = count >= 3;
        if (!center(font, frame, text[0].text, text[0].len, 35, compact ? 40 : 48, 24) ||
            !center(font, frame, text[1].text, text[1].len, compact ? 82 : 91, 20, 12))
            return false;
        line(frame, 67, 133, compact ? 110 : 122);
        for (size_t i = 0; i < count && i < 3; i++)
            if (!center(font, frame, text[2].text + lines[i].start, lines[i].length,
                        (compact ? 117 : 129) + (int)i * 18, 16, 16))
                return false;
    } else {
        size_t start = 3 + (size_t)(page - 1) * 5;
        for (size_t i = start; i < count && i < start + 5; i++)
            if (!center(font, frame, text[2].text + lines[i].start, lines[i].length, 43 + (int)(i - start) * 24, 16,
                        16))
                return false;
    }
    return true;
}

static bool context_lines(ink_font_t *font, const char *fields, const section_t *section, text_t text[4],
                          size_t counts[3])
{
    const unsigned sizes[3] = {24, 14, 12};
    line_t lines[MAX_LINES];
    for (unsigned i = 0; i < 3; i++) {
        if (!section_field(&text[i], fields, section->fields[i])) return false;
        counts[i] = wrap(font, &text[i], sizes[i], lines, MAX_LINES);
        if (text[i].len && !counts[i]) return false;
    }
    return true;
}

static unsigned context_pages(const size_t counts[3], unsigned pages[3], bool *separate)
{
    *separate = counts[0] > 2 || counts[1] > 2 || counts[2] > 2;
    pages[0] = (unsigned)((counts[0] + 3) / 4);
    pages[1] = (unsigned)((counts[1] + 5) / 6);
    pages[2] = (unsigned)((counts[2] + 5) / 6);
    if (!counts[0]) return 0;
    return *separate ? pages[0] + pages[1] + pages[2] : 1;
}

static bool render_context(ink_font_t *font, uint8_t *frame, text_t text[4], const char *fields,
                           const section_t *section, unsigned page, unsigned global_page, unsigned total)
{
    size_t counts[3];
    unsigned pages[3];
    bool separate;
    if (!context_lines(font, fields, section, text, counts) || !context_pages(counts, pages, &separate)) return false;
    char heading[64];
    if (separate) {
        unsigned group = 0;
        while (group < 2 && page >= pages[group]) {
            page -= pages[group];
            group++;
        }
        const unsigned sizes[3] = {24, 14, 12}, rows[3] = {4, 6, 6};
        unsigned size = sizes[group];
        line_t lines[MAX_LINES];
        size_t count = wrap(font, &text[group], size, lines, MAX_LINES);
        snprintf(heading, sizeof(heading), "%s %u/%u", section->labels[group], global_page + 1, total);
        if (!count || !header(font, frame, heading)) return false;
        size_t start = (size_t)page * rows[group];
        for (size_t i = start; i < count && i < start + rows[group]; i++)
            if (!center(font, frame, text[group].text + lines[i].start, lines[i].length,
                        39 + (int)(i - start) * (int)(size + 7), size, size))
                return false;
        return true;
    }
    snprintf(heading, sizeof(heading), "%s %u/%u", section->labels[3], global_page + 1, total);
    return header(font, frame, heading) &&
           (block(font, frame, &text[0], 39, 24, 2) || block(font, frame, &text[0], 39, 18, 2)) &&
           block(font, frame, &text[1], 106, 14, 2) && block(font, frame, &text[2], 146, 12, 2);
}

static bool render_text_section(ink_font_t *font, uint8_t *frame, text_t *value, const char *fields,
                                const section_t *section, bool answer, unsigned page, unsigned *pages)
{
    layout_t layout = {.kind = LAYOUT_FIELDS};
    unsigned count = section->kind == SECTION_VOICE ? 1 : section->count;
    layout.front_count = layout.back_count = count;
    for (unsigned i = 0; i < count; i++) {
        if (section->fields[i] == UINT_MAX) return false;
        layout.front[i] = layout.back[i] = section->fields[i];
        layout.front_join[i] = layout.back_join[i] = i + 1 < count;
    }
    return generic_card(font, frame, fields, &layout, answer, page, pages, value);
}

static bool measure_section(ink_font_t *font, text_t text[4], const char *fields, const section_t *section, bool answer,
                            unsigned *pages)
{
    switch (section->kind) {
    case SECTION_TEXT:
    case SECTION_VOICE:
        return render_text_section(font, NULL, text, fields, section, answer, UINT_MAX, pages);
    case SECTION_DETAIL: {
        line_t lines[MAX_LINES];
        size_t count;
        if (!detail_lines(font, fields, section, text, lines, &count)) return false;
        *pages = 1 + (count > 3 ? (unsigned)((count - 3 + 4) / 5) : 0);
        return true;
    }
    case SECTION_CONTEXT: {
        size_t counts[3];
        unsigned sections[3];
        bool separate;
        if (!context_lines(font, fields, section, text, counts)) return false;
        *pages = context_pages(counts, sections, &separate);
        return true;
    }
    default:
        *pages = 1;
        return true;
    }
}

static bool render_sections(ink_font_t *font, uint8_t *frame, text_t text[4], const char *fields, const char *metadata,
                            const char *end, unsigned index, bool answer, unsigned page, unsigned *pages,
                            unsigned *audio_field, unsigned *audio_source)
{
    const char *p, *stop;
    if (!side_span(metadata, end, answer, &p, &stop)) return false;
    unsigned total = 0, local_page = 0;
    bool found = false;
    section_t selected = {0};
    while (p < stop) {
        section_t section;
        unsigned count = 0;
        if (!parse_section(&p, stop, &section, field_count(fields), index) ||
            !measure_section(font, text, fields, &section, answer, &count))
            return false;
        if (page >= total && page - total < count) {
            selected = section;
            local_page = page - total;
            found = true;
        }
        total += count;
    }
    *pages = total;
    if (!found) return false;
    unsigned sound = UINT_MAX, source = UINT_MAX;
    bool ok = false;
    switch (selected.kind) {
    case SECTION_COMPARE:
    case SECTION_PRECISION:
        ok = render_quantity(font, frame, text, fields, &selected);
        break;
    case SECTION_HERO:
        ok = section_field(&text[0], fields, selected.fields[0]) && text[0].len &&
             header(font, frame, selected.labels[0]) && center(font, frame, text[0].text, text[0].len, 52, 64, 28);
        if (ok) {
            line(frame, 79, 121, 137);
            ok = clean(&text[1], selected.labels[1], strlen(selected.labels[1])) &&
                 center(font, frame, text[1].text, text[1].len, 148, 12, 10);
        }
        break;
    case SECTION_DETAIL:
        sound = selected.fields[4];
        source = selected.fields[5];
        ok = render_detail(font, frame, text, fields, &selected, local_page, page, total);
        break;
    case SECTION_CONTEXT:
        sound = selected.fields[3];
        source = selected.fields[4];
        ok = render_context(font, frame, text, fields, &selected, local_page, page, total);
        break;
    case SECTION_VOICE:
        sound = selected.fields[1];
        source = selected.fields[2]; /* fall through */
    case SECTION_TEXT: {
        unsigned ignored;
        ok = render_text_section(font, frame, text, fields, &selected, answer, local_page, &ignored);
        break;
    }
    }
    if (audio_field) *audio_field = sound;
    if (audio_source) *audio_source = source;
    return ok;
}

bool inkboy_render_card_with_media(const char *font_directory, const char *deck_name, const char *fields,
                                   const char *metadata, bool answer, unsigned page, unsigned *pages,
                                   unsigned *audio_field, unsigned *audio_source, uint8_t frame[INKBOY_FRAME_BYTES])
{
    (void)deck_name;
    if (audio_field) *audio_field = UINT_MAX;
    if (audio_source) *audio_source = UINT_MAX;
    if (!font_directory || !fields || !pages || !frame) return false;
    const char *end;
    unsigned index;
    const char *start = upgrade_metadata(layout_metadata(fields, metadata, &end, &index), &end);
    if (!start) return false;
    ink_font_t font = {.directory = font_directory};
    text_t *text = calloc(4, sizeof(*text));
    if (!text) return false;
    bool ok = false;
    if (end - start >= 10 && !memcmp(start, "inkboy:v2:", 10)) {
        if (validate_sections(start, end, fields, index))
            ok = render_sections(&font, frame, text, fields, start, end, index, answer, page, pages, audio_field,
                                 audio_source);
    } else {
        layout_t layout = parse_layout(start, end, fields, index);
        if (layout.kind == LAYOUT_FIELDS) ok = generic_card(&font, frame, fields, &layout, answer, page, pages, text);
    }
    ink_font_close(&font);
    free(text);
    return ok;
}

bool inkboy_render_card_from_template(const char *font_directory, const char *deck_name, const char *fields,
                                      const char *metadata, bool answer, unsigned page, unsigned *pages,
                                      unsigned *audio_field, uint8_t frame[INKBOY_FRAME_BYTES])
{
    return inkboy_render_card_with_media(font_directory, deck_name, fields, metadata, answer, page, pages, audio_field,
                                         NULL, frame);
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
