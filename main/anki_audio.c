#include "anki_audio.h"
#include "media_name.h"
#include "game_audio.h"
#include "gb_emulator.h"
#include "settings_ui.h"
#include "esp_timer.h"
#include <sys/stat.h>

#define AUDIO_DIR "/sdcard/inkboy/audio/"
#define AUDIO_MAX_SECONDS 60
#define AUDIO_STARTUP_US 250000
#define AUDIO_DRAIN_US 150000

static bool audio_path(const char *fields, unsigned ordinal, unsigned source, char path[sizeof(AUDIO_DIR) + 20])
{
    char name[21];
    if (!inkboy_media_name_with_source(fields, ordinal, source, name, sizeof(name))) return false;
    snprintf(path, sizeof(AUDIO_DIR) + 20, "%s%s", AUDIO_DIR, name);
    struct stat info;
    return stat(path, &info) == 0 && S_ISREG(info.st_mode) && info.st_size > 0 &&
           !(info.st_size % sizeof(int16_t)) &&
           info.st_size <= AUDIO_MAX_SECONDS * GB_AUDIO_SAMPLE_RATE * sizeof(int16_t);
}

bool anki_audio_available(const char *fields, unsigned ordinal, unsigned source)
{
    char path[sizeof(AUDIO_DIR) + 20];
    return settings_ui_sound_enabled() && audio_path(fields, ordinal, source, path);
}

void anki_audio_stop(anki_audio_t *audio)
{
    bool active = audio->file || audio->draining;
    if (audio->file) fclose(audio->file);
    *audio = (anki_audio_t){0};
    if (active) game_audio_set_playing(false);
}

void anki_audio_play(anki_audio_t *audio, const char *fields, unsigned ordinal, unsigned source)
{
    anki_audio_stop(audio);
    char path[sizeof(AUDIO_DIR) + 20];
    if (!settings_ui_sound_enabled() || !audio_path(fields, ordinal, source, path)) return;
    audio->file = fopen(path, "rb");
    if (!audio->file) return;
    game_audio_set_playing(true);
    /* The codec powers up asynchronously and drops data queued during startup. */
    audio->next = esp_timer_get_time() + AUDIO_STARTUP_US;
}

int64_t anki_audio_deadline(const anki_audio_t *audio, int64_t fallback)
{
    return (audio->file || audio->draining) && audio->next < fallback ? audio->next : fallback;
}

void anki_audio_poll(anki_audio_t *audio)
{
    int64_t now = esp_timer_get_time();
    if ((!audio->file && !audio->draining) || now < audio->next) return;
    if (audio->draining) { anki_audio_stop(audio); return; }

    int16_t samples[GAME_AUDIO_BLOCK_SAMPLES];
    size_t count = fread(samples, sizeof(*samples), GAME_AUDIO_BLOCK_SAMPLES, audio->file);
    if (count) game_audio_submit(samples, count);
    if (count < GAME_AUDIO_BLOCK_SAMPLES) {
        fclose(audio->file);
        audio->file = NULL;
        audio->draining = true;
        audio->next = now + AUDIO_DRAIN_US;
    } else {
        /* Pace at the existing DAC rate. Avoid a burst after a slow display update. */
        audio->next += (int64_t)count * 1000000 / GB_AUDIO_SAMPLE_RATE;
        if (audio->next < now) audio->next = now;
    }
}
