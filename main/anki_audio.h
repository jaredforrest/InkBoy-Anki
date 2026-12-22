#pragma once

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

typedef struct {
    FILE *file;
    int64_t next;
    bool draining;
} anki_audio_t;

/* Anki audio is optional local 31,250 Hz signed 16-bit mono PCM. */
bool anki_audio_available(const char *fields, unsigned ordinal, unsigned source);
void anki_audio_play(anki_audio_t *audio, const char *fields, unsigned ordinal, unsigned source);
void anki_audio_stop(anki_audio_t *audio);
void anki_audio_poll(anki_audio_t *audio);
int64_t anki_audio_deadline(const anki_audio_t *audio, int64_t fallback);
