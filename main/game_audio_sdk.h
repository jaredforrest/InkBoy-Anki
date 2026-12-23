#pragma once
#include "game_audio.h"

typedef struct {
    size_t count;
    size_t nonzero_count;
    uint32_t generation;
    int16_t samples[GAME_AUDIO_BLOCK_SAMPLES];
} audio_block_t;
