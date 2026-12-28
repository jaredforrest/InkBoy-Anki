#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "preset_json.h"

typedef struct { const char *label; const char *text; size_t length; display_mode_t mode; preset_json_status_t expected; } decode_case_t;
#include "preset_json_format.h"
#include "preset_json_dark_sources.h"
#include "preset_json_light_sources.h"
#include "preset_json_black_routes.h"
#include "preset_json_white_routes.h"
#include "preset_json_gray_routes.h"
#include "preset_json_boundaries.h"
static void check_cases(const decode_case_t *cases, size_t count){
    for (size_t i=0;i<count;++i){
        const decode_case_t *c=&cases[i];
        char *copy = malloc(c->length + 1);
        memcpy(copy, c->text, c->length);
        copy[c->length] = 0;
        display_preset_t sentinel, preset;
        memset(&sentinel, 0xa5, sizeof(sentinel));
        preset = sentinel;
        preset_json_status_t status = preset_json_decode(copy, c->length, c->mode, &preset);
        if (status != c->expected) { fprintf(stderr, "case '%s': got %s\n", c->label, preset_json_status_name(status)); assert(0); }
        if (status == PRESET_JSON_OK) assert(display_preset_valid(&preset) && preset.mode == c->mode);
        else assert(!memcmp(&preset, &sentinel, sizeof(preset))); /* A rejected file never leaves partial values behind. */
        free(copy);
    }
}

static void decode_cases(void){
    check_cases(FORMAT_CASES,sizeof(FORMAT_CASES)/sizeof(FORMAT_CASES[0]));
    check_cases(DARK_SOURCES_CASES,sizeof(DARK_SOURCES_CASES)/sizeof(DARK_SOURCES_CASES[0]));
    check_cases(LIGHT_SOURCES_CASES,sizeof(LIGHT_SOURCES_CASES)/sizeof(LIGHT_SOURCES_CASES[0]));
    check_cases(BLACK_ROUTES_CASES,sizeof(BLACK_ROUTES_CASES)/sizeof(BLACK_ROUTES_CASES[0]));
    check_cases(WHITE_ROUTES_CASES,sizeof(WHITE_ROUTES_CASES)/sizeof(WHITE_ROUTES_CASES[0]));
    check_cases(GRAY_ROUTES_CASES,sizeof(GRAY_ROUTES_CASES)/sizeof(GRAY_ROUTES_CASES[0]));
    check_cases(BOUNDARIES_CASES,sizeof(BOUNDARIES_CASES)/sizeof(BOUNDARIES_CASES[0]));
}

static display_preset_t gray_preset(const char *name, const gray_profile_t *profile)
{
    display_preset_t p = {.mode = DISPLAY_GRAYSCALE, .gray = *profile};
    snprintf(p.name, sizeof(p.name), "%s", name);
    assert(display_preset_valid(&p));
    return p;
}

static void check_text(const display_preset_t *preset, const char *expected)
{
    char json[PRESET_JSON_MAX];
    size_t length;
    assert(preset_json_encode(preset, json, sizeof(json), &length));
    assert(length == strlen(json));
    if (strcmp(json, expected)) { fprintf(stderr, "--- got\n%s--- expected\n%s", json, expected); assert(0); }
    display_preset_t decoded;
    assert(preset_json_decode(json, length, preset->mode, &decoded) == PRESET_JSON_OK);
    assert(display_preset_same_settings(&decoded, preset) && !strcmp(decoded.name, preset->name));
}

static void exact_text_and_values(void)
{
    check_text(display_preset_default(DISPLAY_DITHERED), "{\012  \042format\042: \042inkboy-preset-v1\042,\012  \042mode\042: \042dithered\042,\012  \042name\042: \042Default\042,\012  \042settings\042: { \042black_pulses\042: 8, \042white_pulses\042: 8 }\012}\012");
    check_text(display_preset_default(DISPLAY_GRAYSCALE), "{\012  \042format\042: \042inkboy-preset-v1\042,\012  \042mode\042: \042grayscale\042,\012  \042name\042: \042Default\042,\012  \042settings\042: {\012    \042doses\042: {\012      \042K\042: [0, 2, 4, 7],\012      \042D\042: [4, 0, 2, 6],\012      \042L\042: [4, 3, 0, 5],\012      \042W\042: [7, 6, 3, 0]\012    },\012    \042retarget_percent\042: 100,\012    \042scan_policy\042: \042auto\042,\012    \042strength\042: \042stock\042,\012    \042pair_hold\042: true,\012    \042holds\042: {\012      \042K\042: [true, true, true, false],\012      \042D\042: [false, true, true, false],\012      \042L\042: [false, true, true, false],\012      \042W\042: [false, true, true, true]\012    },\012    \042history\042: \042both\042,\012    \042weak_white_to_light\042: \042normal\042,\012    \042routes\042: {\012      \042L>K>L\042: { \042return\042: -1, \042reverse_percent\042: 150 },\012      \042D>K>D\042: { \042return\042: 0, \042reverse_percent\042: null },\012      \042D>W>D\042: { \042return\042: 0, \042reverse_percent\042: null },\012      \042L>W>L\042: { \042return\042: 0, \042reverse_percent\042: null },\012      \042D>L>D\042: { \042return\042: 0, \042reverse_percent\042: null },\012      \042L>D>L\042: { \042return\042: 0, \042reverse_percent\042: null }\012    }\012  }\012}\012");
    static const gray_profile_t alt = {.version=3,.tuning={1,{{0,1,12,3},{5,0,6,7},{8,9,0,10},{11,2,4,0}},4,1},.strength=2,.immediate=0,.holds_lo=109,.holds_hi=165,.adaptive={2,2,{-3,3,0,2,-1,1},{50,0,75,200,125,175}}};
    display_preset_t preset = gray_preset("Alt Two", &alt);
    check_text(&preset, "{\012  \042format\042: \042inkboy-preset-v1\042,\012  \042mode\042: \042grayscale\042,\012  \042name\042: \042Alt Two\042,\012  \042settings\042: {\012    \042doses\042: {\012      \042K\042: [0, 1, 12, 3],\012      \042D\042: [5, 0, 6, 7],\012      \042L\042: [8, 9, 0, 10],\012      \042W\042: [11, 2, 4, 0]\012    },\012    \042retarget_percent\042: 150,\012    \042scan_policy\042: \042one\042,\012    \042strength\042: \042-11V\042,\012    \042pair_hold\042: false,\012    \042holds\042: {\012      \042K\042: [true, false, true, true],\012      \042D\042: [false, true, true, false],\012      \042L\042: [true, false, true, false],\012      \042W\042: [false, true, false, true]\012    },\012    \042history\042: \042reversals\042,\012    \042weak_white_to_light\042: \0428.8V\042,\012    \042routes\042: {\012      \042L>K>L\042: { \042return\042: -3, \042reverse_percent\042: 50 },\012      \042D>K>D\042: { \042return\042: 3, \042reverse_percent\042: null },\012      \042D>W>D\042: { \042return\042: 0, \042reverse_percent\042: 75 },\012      \042L>W>L\042: { \042return\042: 2, \042reverse_percent\042: 200 },\012      \042D>L>D\042: { \042return\042: -1, \042reverse_percent\042: 125 },\012      \042L>D>L\042: { \042return\042: 1, \042reverse_percent\042: 175 }\012    }\012  }\012}\012");
    display_preset_t decoded;
    assert(preset_json_decode("{\012  \042format\042: \042inkboy-preset-v1\042,\012  \042mode\042: \042grayscale\042,\012  \042name\042: \042Alt Two\042,\012  \042settings\042: {\012    \042doses\042: {\012      \042K\042: [0, 1, 12, 3],\012      \042D\042: [5, 0, 6, 7],\012      \042L\042: [8, 9, 0, 10],\012      \042W\042: [11, 2, 4, 0]\012    },\012    \042retarget_percent\042: 150,\012    \042scan_policy\042: \042one\042,\012    \042strength\042: \042-11V\042,\012    \042pair_hold\042: false,\012    \042holds\042: {\012      \042K\042: [true, false, true, true],\012      \042D\042: [false, true, true, false],\012      \042L\042: [true, false, true, false],\012      \042W\042: [false, true, false, true]\012    },\012    \042history\042: \042reversals\042,\012    \042weak_white_to_light\042: \0428.8V\042,\012    \042routes\042: {\012      \042L>K>L\042: { \042return\042: -3, \042reverse_percent\042: 50 },\012      \042D>K>D\042: { \042return\042: 3, \042reverse_percent\042: null },\012      \042D>W>D\042: { \042return\042: 0, \042reverse_percent\042: 75 },\012      \042L>W>L\042: { \042return\042: 2, \042reverse_percent\042: 200 },\012      \042D>L>D\042: { \042return\042: -1, \042reverse_percent\042: 125 },\012      \042L>D>L\042: { \042return\042: 1, \042reverse_percent\042: 175 }\012    }\012  }\012}\012", 924, DISPLAY_GRAYSCALE, &decoded) == PRESET_JSON_OK);
    assert(!memcmp(&decoded.gray, &alt, sizeof(alt)) && !decoded.black_pulses && !decoded.white_pulses);
    static const gray_profile_t default_gray = {.version=3,.tuning={1,{{0,2,4,7},{4,0,2,6},{4,3,0,5},{7,6,3,0}},2,0},.strength=0,.immediate=1,.holds_lo=103,.holds_hi=230,.adaptive={3,0,{-1,0,0,0,0,0},{150,0,0,0,0,0}}};
    assert(!memcmp(&display_preset_default(DISPLAY_GRAYSCALE)->gray, &default_gray, sizeof(default_gray)));
}

static void encoder_limits(void)
{
    char json[PRESET_JSON_MAX];
    size_t length;
    const display_preset_t *gray = display_preset_default(DISPLAY_GRAYSCALE);
    assert(preset_json_encode(gray, json, sizeof(json), &length) && length < PRESET_JSON_MAX && length < PRESET_FILE_MAX);
    for (size_t size = 1; size <= length; ++size) assert(!preset_json_encode(gray, json, size, NULL));
    assert(preset_json_encode(gray, json, length + 1, NULL));
    display_preset_t bad = *gray;
    bad.gray.strength = 4;
    assert(!preset_json_encode(&bad, json, sizeof(json), &length));
    bad = *display_preset_default(DISPLAY_DITHERED);
    bad.white_pulses = 9;
    assert(!preset_json_encode(&bad, json, sizeof(json), &length));
    assert(!preset_json_encode(NULL, json, sizeof(json), &length) && !preset_json_encode(gray, NULL, 10, &length));
    for (unsigned i = 0; i <= PRESET_JSON_BAD_VALUE; ++i) assert(strcmp(preset_json_status_name((preset_json_status_t)i), "unknown"));
    assert(!strcmp(preset_json_status_name((preset_json_status_t)99), "unknown"));
}

int main(int argc, char **argv)
{
    assert(argc == 2);
    if (!strcmp(argv[1], "decode")) decode_cases();
    else if (!strcmp(argv[1], "text")) exact_text_and_values();
    else if (!strcmp(argv[1], "limits")) encoder_limits();
    else assert(0);
    return 0;
}
