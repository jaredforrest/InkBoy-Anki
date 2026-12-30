# Offline Mandarin for InkBoy-Anki

The computer synthesizes speech, then the existing reviewer plays mono
31,250 Hz PCM files from `inkboy/audio`. No model runs on the ESP32. No
account, network connection or firmware change is needed for playback.

## Set up once

The Linux x86-64 helper uses [Kokoro v1.1-zh](https://huggingface.co/hexgrad/Kokoro-82M-v1.1-zh)
and [sherpa-onnx](https://k2-fsa.github.io/sherpa/onnx/tts/all/Chinese-English/kokoro-multi-lang-v1_1.html).
The setup script downloads and verifies the model archive, runtime and matching
C header. Use a dedicated directory outside the repository. The worker links
to that location, so rerun setup if you move it. You need Nushell 0.117, curl,
tar, bzip2, a linker, libstdc++, FFmpeg and Rust 2024 host build tools.

The worker is Rust and calls the pinned upstream speech runtime. Its generated
SDK declarations include compile-time layout checks. Maintainers with
bindgen 0.72.1 and libclang can reproduce them on Linux x86-64 with
`nu tools/mandarin/bindings.nu "$assets/c-api.h" > sdk.new.rs` and compare
the result to `tools/mandarin/sdk.rs`. Normal builds use the checked-in copy.

Run these commands in the checkout. Choose an empty staging directory before
copying the result to the SD card.

```sh
assets="$PWD/../inkboy-kokoro"
tools/mandarin/setup-linux-x64.nu "$assets"
cargo build --locked -p inkboy-tools
mkdir -p ../mandarin-cache
target/debug/inkboy-tools prepare-audio \
  /path/to/collection.anki2 /path/to/collection.media ../mandarin-cache \
  --kokoro "$assets/kokoro-multi-lang-v1_1" \
  --kokoro-worker "$assets/inkboy-kokoro" \
  --kokoro-voice 8 --kokoro-jobs 2
```

After setup the command runs locally. Keep the collection, pronunciation
files and cache private. Merge the generated `inkboy/audio` folder into
the SD card's matching folder. Back up files with matching names first.
The name is derived from the original note field or recording tag, so
regenerating with another speaker replaces the audio under the same key.
The program reads the Anki database without writing to it.

## Which cards play audio?

The existing [InkBoy template](../../standalone/README.md#template-layouts)
must declare a speech source in a detail, context or voice section, or use
the supported legacy language layout. A word and an example sentence can
each have a clip. Repeated fields share one file. Available original media
takes priority. Kokoro handles missing clips with a Han character in their
speech source. This is a script check, so use a Mandarin collection when
other languages also use Han characters. Piper remains a separate option.
The tool does not invent audio fields for arbitrary templates.

* Speaker 8 is the default. Choose 3–102 for another Chinese voice.
* One persistent worker is the default. Each worker loads its own model.
  Start with one or two if memory is limited.
* Use `--resume` only to continue the same batch with the same settings.
  It reuses nonempty, even-length PCM files within the duration limit,
  including files from other voices if you mix destinations.
* Speech input is limited to 200 characters and 60 seconds per clip.
  Check the output for unfamiliar names, numbers, polyphonic characters
  and mixed languages. Synthesis and individual pronunciations can fail.

## Correct a reading

Pass `--readings /private/readings.json` to select a spoken substitute for
an exact field after HTML removal, entity decoding and trimming. For example,
this file selects cháng for an isolated 长 without altering 长大. The second
entry sets the pronunciation of 谁 to shéi using this model's tokens.

```json
{
  "长": "常",
  "谁": ["ㄕ", "ㄟ", "2", "."]
}
```

Token arrays use the extracted model's `lexicon-zh.txt` and `tokens.txt`
conventions. Include final punctuation. These are model tokens, not Pinyin.
Two cards with identical speech-source text share a cache key even if their
meanings differ. Use distinct source fields for those readings.

## Verify locally

```sh
cargo test --locked -p inkboy-tools --lib audio::
INKBOY_KOKORO="$assets" cargo test --locked -p inkboy-tools --test mandarin -- --ignored
```

The integration test creates disposable notes, renders speech through the
native worker, checks recording priority, deduplication and resume behavior,
and compares the database bytes before and after the run.
