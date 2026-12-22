# InkBoy Anki — offline reviewer

This fork of [kuslota/InkBoy](https://github.com/kuslota/InkBoy) adds a focused
offline Anki reviewer to the **Waveshare ESP32-S3-ePaper-1.54 V2** (8 MB flash,
8 MB PSRAM). It uses the existing 200 × 200 display, two board buttons and
optional InkBoy controller. Games retain the original emulator and display path.

Direct AnkiWeb download and review synchronization have been tested on physical hardware using disposable review uploads. Pronunciation and review controls have host tests and an ESP32-S3 build; physical speaker output remains to be verified.

## What is supported

- Mandarin Bridge: field 0 Hanzi, 2 pinyin, 3/18 meaning, 5 example, 7 example
  pinyin, 8 translation. It renders the question, meaning and example on
  separate 200 × 176 pixel pages. Long text is paginated.
- Unit Conversions: six-field note layout (category, input, answer, source
  unit, target unit, variant). The answer can include `data-uc`, `data-label`,
  and `data-ref` attributes for rounded and additional precision. Legacy notes
  remain compatible.
- Offline review with a checksummed, flushed SD-card journal; direct AnkiWeb
  HTTPS metadata, collection downloads and incremental review synchronization.
- Optional Mandarin audio from an offline PCM cache. Original audio references
  in fields 4 and 6 are preferred; otherwise a locally generated clip can be
  keyed by the word or example text. No account or real deck content is bundled.

Numeric fractions within quantities are set vertically with a horizontal bar,
including mixed numbers and precision references.

### Other decks

Ordinary field-only Basic and reversed templates are inferred automatically
from the existing Anki front and back templates. InkBoy uses the exact
card's field ordinals, including the reverse card. Complex templates can
choose how to present their content by adding one HTML comment to the **front
card template** in Anki's Cards editor, for example:

```html
<!-- inkboy:v1:front=0;back=1+2,3 -->
```

The zero-based field ordinals identify what to display. `+` groups related
fields with a prominent first block, while `,` starts another page. If a
group is too long, it is paginated. In Anki, the comment is invisible and
syncs with the note type; it applies to every card using that template. A
Basic note can simply use `<!-- inkboy:v1:front=0;back=1 -->`. Metadata in a
note field is still recognized for older collections.

The reusable `<!-- inkboy:v1:quantity -->` and `<!-- inkboy:v1:language -->`
profiles preserve the structured quantity and language layouts above. These
profiles specify the field order expected by the renderer. The historical
deck names are recognized for unannotated notes, preserving existing cards.
No per-note change is needed to use shared template metadata. The deck picker
reads supported deck names from the snapshot.

Complex filters, conditionals, literal prompts, and custom HTML require an
explicit comment. Arbitrary JavaScript, cloze generation, images and filtered
decks remain outside the native renderer's scope. Use a licensed font atlas
covering the scripts you study, or generate one from the full collection. New
notes and template metadata sync automatically; new glyphs outside the
installed font coverage need an updated atlas.

Standard FSRS-6 and SM-2 learning/review states are implemented, but interval
fuzz, full desktop queue ordering and some scheduling edge cases differ.
The client never performs a full collection upload.

## Build and install

Clone with submodules and use ESP-IDF 6.1:

```sh
git clone --recurse-submodules --branch standalone-anki https://github.com/jaredforrest/InkBoy-Anki.git
cd InkBoy-Anki
python standalone/fetch_native_dependencies.py
idf.py set-target esp32s3
idf.py build
```

The existing Waveshare V2 layout has a 3 MiB app partition. Use
[flashing.md](../docs/flashing.md) for device recovery and flashing. An app
image at `0x10000` requires the compatible partition table. On an already
installed InkBoy, only flash the app to preserve settings.

## SD card setup

Use a FAT32 SD card and generate the bitmap font assets locally. Install Python
dependencies `Pillow`, `fonttools` and `anki` (matching the Anki version used
with your collection). Choose a licensed font covering Chinese and pinyin,
such as Source Han Sans or Noto Sans CJK. To limit the generated glyphs, supply
a read-only copy of your collection.

```sh
python standalone/build_fonts.py assets/inkboy/fonts \
    --font /path/to/licensed-cjk-font.otf \
    --collection /path/to/collection.anki2 \
    --license /path/to/OFL.txt
(cd assets && zip -r ../sd-assets.zip inkboy/fonts)
python standalone/provision.py /path/to/sd --assets sd-assets.zip
```

When setup asks for AnkiWeb credentials they are used for authentication and
the returned sync key is saved to the card. The existing `standalone.cfg` can supply Wi-Fi credentials during reprovisioning. Keep the SD and config private.

Insert the card and start Anki from Home. The first entry synchronizes network
time and downloads the collection. Subsequent reviews work offline. Sync is
attempted daily or when leaving Anki with pending reviews. Full collection
downloads and multiple HTTPS operations can take a minute or more.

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

## Optional Mandarin pronunciation

The speaker uses the existing mono 31,250 Hz PCM output. Copy recordings from
a read-only Anki collection and media directory using FFmpeg:

```sh
python standalone/prepare_audio.py /path/to/collection.anki2 /path/to/collection.media /path/to/sd
```

If the notes have no sound tags, install [Piper](https://github.com/OHF-Voice/piper1-gpl)
with a compatible Mandarin voice and add
`--tts-model /path/to/voice.onnx`. The script generates missing word and
sentence clips locally without editing the Anki collection. Synthesized
speech can mispronounce polyphonic characters, so verify against the card's
pinyin. The audio cache is optional and private. The first meaning page plays
the word, and the first example page plays the sentence. BOOT replays the
current pronunciation. The existing sound toggle and volume apply.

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
tests, build the native shared library and run `standalone/run_host_tests.sh`
with a font directory prepared as above.

Physical measurements on a Waveshare V2 with the original integrated build
showed 59.7 emulated fps before and after Anki, and approximately 29 display
samples/s. The validated HTTPS sync configuration keeps ordinary allocations
in PSRAM and uses software certificate hashing. The game is checkpointed
and serialized in PSRAM to free graphics buffers during Anki. All review
upload tests were performed against a disposable sync server.

The dependency script downloads the pinned versions into the ignored vendor directory.
Dependencies and licenses are listed in [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md).
