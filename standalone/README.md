# InkBoy Anki — offline reviewer

This fork of [kuslota/InkBoy](https://github.com/kuslota/InkBoy) adds a focused
offline Anki reviewer to the **Waveshare ESP32-S3-ePaper-1.54 V2** (8 MB flash,
8 MB PSRAM). It uses the existing 200 × 200 display, two board buttons and
optional InkBoy controller. Games retain the original emulator and display path.

Earlier firmware verified direct AnkiWeb download and review synchronization on hardware using disposable uploads. The Rust HTTP transport still needs a hardware sync test. Pronunciation and review controls have host tests and an ESP32-S3 build; physical speaker output remains to be verified.

## What is supported

- Ordinary field-only Basic and reversed templates are inferred automatically.
- Shared Anki card templates can declare reusable native layout components by
  field name. New decks can combine them without firmware changes.
- Offline review with a checksummed, flushed SD-card journal; direct AnkiWeb
  HTTPS metadata, collection downloads and incremental review synchronization.
- Optional offline PCM audio, declared by the template. Original sound tags
  are preferred; a template can also nominate text for local speech generation.

### Template layouts

Add an invisible HTML comment to the **front card template** in Anki's Cards
editor. `@{Field name}` resolves the corresponding field in the note type,
so field positions and deck names are irrelevant. Layouts sync via AnkiWeb.

```html
<!-- inkboy:v2:front=text(@{Front});back=text(@{Back},@{Explanation})|voice(@{Example},@{Audio},@{Example}) -->
```

A `|` separates sections. Each section may occupy multiple pages if its text
is long. Labels are literal text and may contain spaces (no commas, pipes,
semicolons, or parentheses). `-` denotes an absent optional field.

| Component | Arguments |
| --- | --- |
| `text` | One to six fields; short fields are grouped adaptively |
| `hero` | Primary field, heading, prompt label |
| `detail` | Primary, subtitle, body, fallback body, recorded audio, speech source, heading |
| `context` | Primary, secondary, tertiary, recorded audio, speech source, three individual headings, combined heading |
| `compare` | Category, source quantity, target unit, result field |
| `precision` | Category, source quantity, result field |
| `voice` | Display field, recorded audio, speech source |

The quantity components render mixed numbers with stacked numerator and
denominator. A result can contain `data-precision`, `data-label`, and
`data-ref` attributes for exact/rounded values and optional references;
existing `data-uc` markup is also supported. The detail and context components
provide the same large typography and overflow pagination for any language
or subject. The older v1 templates and note-field descriptors remain readable.

Complex filters, conditionals, literal prompts, and custom HTML require an
explicit comment. Arbitrary JavaScript, cloze generation, images and filtered
decks remain outside the native renderer's scope. New notes and template
metadata sync automatically; new glyphs outside the installed font coverage
need an updated atlas. Use a licensed font covering the scripts you study.

Standard FSRS-6 and SM-2 learning/review states are implemented, but interval
fuzz, full desktop queue ordering and some scheduling edge cases differ.
The client never performs a full collection upload.

## Build and install

Clone with submodules and use ESP-IDF 6.1 and the Espressif Rust toolchain described in the [quick start](../README.md#1-build-and-flash):

```sh
git clone --recurse-submodules --branch main https://github.com/jaredforrest/InkBoy-Anki.git
cd InkBoy-Anki
cargo run --locked -p inkboy-tools -- fetch-dependencies
idf.py set-target esp32s3
idf.py build
```

The existing Waveshare V2 layout has a 3 MiB app partition. Use
[flashing.md](../docs/flashing.md) for device recovery and flashing. An app
image at `0x10000` requires the compatible partition table. On an already
installed InkBoy, only flash the app to preserve settings.

## SD card setup

Use a FAT32 SD card and generate the bitmap font assets locally with the Rust host tools. Install Cargo, a native C toolchain, and zlib development headers for the bundled font library. Choose a licensed font covering Chinese and pinyin,
such as Source Han Sans or Noto Sans CJK. To limit the generated glyphs, supply
a read-only copy of your collection.

```sh
cargo run --locked -p inkboy-tools -- build-fonts assets/inkboy/fonts \
    --font /path/to/licensed-cjk-font.otf \
    --collection /path/to/collection.anki2 \
    --license /path/to/OFL.txt
(cd assets && zip -r ../sd-assets.zip inkboy/fonts)
cargo run --locked -p inkboy-tools -- provision /path/to/sd --assets sd-assets.zip
```

When setup asks for AnkiWeb credentials they are used for authentication and
the returned sync key is saved to the card. The existing `standalone.cfg` can supply Wi-Fi credentials during reprovisioning. Keep the SD and config private.

Insert the card and start Anki from Home. The first entry synchronizes network
time and downloads the collection. Subsequent reviews work offline. Sync is
attempted daily or when leaving Anki with pending reviews. Full collection
downloads and multiple HTTPS operations can take a minute or more.

The Anki menu lists Review All, each supported deck from the local collection,
and Sync Now. Sync refreshes the deck list and reflects deck renames and deletions.

## Controls

| Input | Action |
| --- | --- |
| BOOT tap on question | Reveal answer |
| BOOT tap on answer | Replay available pronunciation; cancel unfinished rating clicks |
| BOOT hold | Previous page |
| PWR tap before final page | Next page |
| PWR 1 / 2 / 3 / 4 taps on final answer | Easy / Good / Hard / Again |
| PWR hold | Exit |
| Controller directions on final answer | Explicitly select rating |
| Controller A or Start | Reveal; confirm an explicitly selected rating |

BOOT never submits a rating. A rating selected with PWR commits after the
click gap (four taps are unambiguous). The footer changes from page navigation
to the rating buttons on the last answer page.

## Four-shade text on the 1.54-inch V2

For anti-aliased text, use firmware with IBF2 support, add `--four-shade`
to the `build-fonts` command above and select **Fast grayscale**. Install the
regenerated fonts in `inkboy/fonts`. Keep the previous set for older firmware.
Without the flag the generator still writes compatible one-bit IBF1 files.

The optional IBF2 files pack four pixels per byte, starting with the low
two bits. FreeType coverage becomes white, light gray, dark gray or black.
The reader preserves a 5,000-byte binary frame and uses an extra 8,800 bytes
of external RAM for the 200 × 176 card body. The 24-row footer stays binary
and can change independently. Old fonts, Fast dithered and Standard Waveshare
keep binary text. This uses the existing grayscale waveforms. Physical
contrast, settling time and ghosting with these fonts still need device tests.

## Optional audio and pronunciation

The speaker uses the existing mono 31,250 Hz PCM output. Copy recordings from
a read-only Anki collection and media directory using FFmpeg:

```sh
cargo run --locked -p inkboy-tools -- prepare-audio /path/to/collection.anki2 /path/to/collection.media /path/to/sd
```

For Mandarin, [prepare speech offline with Kokoro](../tools/mandarin/README.md).
The computer can generate both word and example audio, with optional corrections
for ambiguous readings. Recorded media still takes priority.

For the Piper workflow, install [Piper](https://github.com/OHF-Voice/piper1-gpl)
with a compatible voice for the language and add
`--tts-model /path/to/voice.onnx`. The tool generates the missing clips declared by the templates without
editing the Anki collection. Synthesized speech can mispronounce polyphonic
characters. The audio cache is optional and private. A section with a recorded
audio or speech-source field plays its clip when first displayed. BOOT replays
the current pronunciation. The existing sound toggle and volume apply.

## Review storage and sync

The downloaded collection is read-only on the device. Every review appends a
checksummed record containing the updated card state, revlog entry and deck
counter delta. Sync rebases pending journal entries on a downloaded snapshot,
merges daily deck statistics, and confirms review IDs in a server download
before deleting the journal. A lost response after server commit can be
deduplicated on retry; interrupted snapshot replacement retains a backup.
The device retains pending history when synchronization fails.

## Tests

The repository contains native scheduling, journal, wire protocol,
renderer, safe button-state, and game/display host tests. Native tests
use disposable collections and an official local Anki sync server. Run the
existing InkBoy tests from the root with `sh tools/run_tests.sh`. For standalone
tests, set `INKBOY_FONT_DIR` to a prepared font directory and run
`sh standalone/run_host_tests.sh`. The script builds and runs the Rust
renderer and journal tests, checks scheduling against synthetic reference
values captured from official Anki 26.11, and runs the review protocol against the official sync server. Set
`ANKI_SYNC_SERVER` to a standalone server executable, or set `PYTHON` to the
interpreter with the official Anki package installed. The standalone reviewer
tests and their runner are written in Rust.

Physical measurements on a Waveshare V2 with the original integrated build
showed 59.7 emulated fps before and after Anki, and approximately 29 display
samples/s. The validated HTTPS sync configuration keeps ordinary allocations
in PSRAM and uses software certificate hashing. The game is checkpointed
and serialized in PSRAM to free graphics buffers during Anki. All review
upload tests were performed against a disposable sync server.

The dependency script downloads the pinned versions into the ignored vendor directory.
Dependencies and licenses are listed in [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md).
