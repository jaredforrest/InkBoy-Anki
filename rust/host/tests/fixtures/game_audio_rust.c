#include <assert.h>
#include <string.h>
#include "game_audio.h"
#include "fake_audio_hw.h"
#include "host_fakes.h"

static int16_t samples[GAME_AUDIO_BLOCK_SAMPLES + 1] = {1, 2, 3};

static void start(void) {
    host_fakes_reset();
    fake_audio_hw_reset();
}
static void play(void) {
    game_audio_set_enabled(true);
    game_audio_set_playing(true);
}

#include "audio_setup.h"
static void bus_ownership(void) {
    start();
    assert(game_audio_init(31250) == ESP_OK);
    assert(fake_audio_bus_created == 1 &&
           fake_audio_bus_deleted == 1); /* Probe created and released its own bus. */
    play();
    host_task_run(host_task_find("game_audio"));
    assert(fake_audio_bus_created == 2 && fake_audio_bus_deleted == 1);
    game_audio_shutdown();
    assert(fake_audio_bus_created == 2 && fake_audio_bus_deleted == 2);

    start();
    fake_audio_bus_exists = true;
    assert(game_audio_init(31250) == ESP_OK);
    play();
    host_task_run(host_task_find("game_audio"));
    game_audio_shutdown();
    assert(fake_audio_bus_created == 0 && fake_audio_bus_deleted == 0);
    assert(host_log_count("hardware ready") == 1);
}

static void output_ready(void) {
    start();
    assert(game_audio_init(31250) == ESP_OK && !game_audio_output_ready());
    play();
    assert(!game_audio_output_ready());
    host_task_run(host_task_find("game_audio"));
    assert(game_audio_output_ready());
    game_audio_set_playing(false);
    assert(!game_audio_output_ready());
    game_audio_shutdown();
}

static void playback_regs(void) {
    assert(GAME_AUDIO_ES8311_PLAYBACK_REG_COUNT == 6);
    assert(game_audio_es8311_playback_regs[0].reg == 0x0f &&
           game_audio_es8311_playback_regs[0].value == 0x84);
    assert(game_audio_es8311_playback_regs[4].reg == 0x13 &&
           game_audio_es8311_playback_regs[4].value == 0x00);
    assert(game_audio_es8311_playback_regs[5].reg == 0x00 &&
           game_audio_es8311_playback_regs[5].value == 0x84);
}

static void rates(void) {
    start();
    /* 40 MHz / 256 = 156250 Hz, so only its integer divisions inside 8-48 kHz are exact. */
    static const unsigned bad[] = {0, 6250, 8000, 22050, 32000, 44100, 48000, 78125};
    for (unsigned i = 0; i < sizeof bad / sizeof bad[0]; ++i)
        assert(game_audio_init(bad[i]) == ESP_ERR_INVALID_ARG);
    assert(host_tasks_created == 0 && fake_audio_queue_length == 0);
    assert(game_audio_init(15625) == ESP_OK && fake_audio_std.clk_cfg.sample_rate_hz == 15625);
    game_audio_shutdown();
    assert(game_audio_init(31250) == ESP_OK && fake_audio_std.clk_cfg.sample_rate_hz == 31250);
    game_audio_shutdown();
}

static void submit(void) {
    start();
    assert(game_audio_init(31250) == ESP_OK);
    game_audio_submit(samples, 100);
    assert(fake_audio_queued == 0); /* Not playing. */
    play();
    game_audio_submit(samples, GAME_AUDIO_BLOCK_SAMPLES + 1);
    game_audio_submit(samples, 0);
    game_audio_submit(NULL, 10);
    assert(fake_audio_queued == 0);
    game_audio_submit(samples, GAME_AUDIO_BLOCK_SAMPLES);
    assert(fake_audio_queued == 1);
    for (unsigned i = 0; i < 6; ++i)
        game_audio_submit(samples, 523);
    assert(fake_audio_queued == 4);
    game_audio_shutdown();
    assert(fake_audio_queue_length == 4);
}

int main(int argc, char **argv) {
    (void)argc;
    static const struct {
        const char *name;
        void (*run)(void);
    } cases[] = {{"defaults", defaults},
                 {"configured", configured},
                 {"rejected", rejected},
                 {"no_switches", no_switches},
                 {"bus_ownership", bus_ownership},
                 {"playback_regs", playback_regs},
                 {"output_ready", output_ready},
                 {"rates", rates},
                 {"submit", submit}};
    for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; ++i)
        if (!strcmp(argv[1], cases[i].name)) {
            cases[i].run();
            return 0;
        }
    return 1;
}
