#pragma once
#include <stdbool.h>
#include <stdint.h>

/* Changed game images acknowledged by the display, not emulator frames or
 * repeated completion scans. Overlay-only updates never contribute. */
typedef struct {
    int64_t window_start;
    unsigned frames, tenths;
} player_fps_t;
void player_fps_reset(player_fps_t *p, int64_t now);
void player_fps_presented(player_fps_t *p);
bool player_fps_poll(player_fps_t *p, int64_t now);
