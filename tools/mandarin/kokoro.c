// Optional host worker. Build against sherpa-onnx v2.0.4's c-api.h.
// Run in the model directory. The Rust host sends one UTF-8 line per clip
// and consumes the private WAV before requesting another.
#include "c-api.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int synthesize(const SherpaOnnxOfflineTts *tts, SherpaOnnxGenerationConfig gen, char *text,
                      const char *output) {
    // A leading tab marks a validated, explicit pronunciation override.
    // Ordinary text arrives with whitespace collapsed by the Rust host.
    const char *tokens[128];
    int32_t n = 0;
    gen.tokens = NULL;
    gen.tokens_lens = NULL;
    gen.tokens_num_sentences = 0;
    if (text[0] == '\t') {
        for (char *part = strtok(text + 1, " "); part; part = strtok(NULL, " ")) {
            if (n == 128)
                return 4;
            tokens[n++] = part;
        }
        if (!n)
            return 4;
        gen.tokens = tokens;
        gen.tokens_lens = &n;
        gen.tokens_num_sentences = 1;
    }
    int status = 0;
    const SherpaOnnxGeneratedAudio *a =
        SherpaOnnxOfflineTtsGenerateWithConfig(tts, text, &gen, NULL, NULL);
    if (!a || a->n <= 0 || a->sample_rate != 24000 || a->n > 60 * 24000 ||
        !SherpaOnnxWriteWave(a->samples, a->n, a->sample_rate, output))
        status = 5;
    if (a)
        SherpaOnnxDestroyOfflineTtsGeneratedAudio(a);
    return status;
}

int main(int argc, char **argv) {
    if (argc != 3)
        return 2;
    char *end;
    long voice = strtol(argv[1], &end, 10);
    if (*end || voice < 3 || voice > 102)
        return 2;

    SherpaOnnxOfflineTtsConfig config = {0};
    config.model.kokoro.model = "model.onnx";
    config.model.kokoro.voices = "voices.bin";
    config.model.kokoro.tokens = "tokens.txt";
    config.model.kokoro.lexicon = "lexicon-zh.txt,lexicon-us-en.txt";
    config.model.kokoro.length_scale = 1;
    config.model.num_threads = 1;
    config.model.provider = "cpu";
    config.max_num_sentences = 1;
    config.silence_scale = 0.3f;
    config.rule_fsts = "date-zh.fst,number-zh.fst,phone-zh.fst";
    const SherpaOnnxOfflineTts *tts = SherpaOnnxCreateOfflineTts(&config);
    if (!tts)
        return 3;
    SherpaOnnxGenerationConfig gen = {0};
    gen.sid = (int32_t)voice;
    gen.speed = 1;
    gen.silence_scale = 0.3f;

    int status = 0;
    char text[4096];
    while (fgets(text, sizeof(text), stdin)) {
        char *nl = strchr(text, '\n');
        if (!nl || nl == text) {
            status = 4;
            break;
        }
        *nl = 0;
        status = synthesize(tts, gen, text, argv[2]);
        if (status || puts("ok") < 0 || fflush(stdout))
            break;
    }
    SherpaOnnxDestroyOfflineTts(tts);
    return status;
}
