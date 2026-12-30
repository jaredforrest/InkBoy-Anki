# Development and releases

The repository scripts require Nushell 0.117 or newer.

Host tests compile the real firmware sources against fakes and need no hardware. They use cJSON from `managed_components/`, so run `idf.py reconfigure` once before the first run:

```sh
tools/run_tests.nu
cargo run --locked -p inkboy-tools -- check-safety --config sdkconfig
```

`inkboy-tools check-safety` fails if the display driver's command set changes. See [display command checks](how-it-works.md#what-the-safety-check-guards).

`tools/run_tests.nu` also runs `components/esp32-ws154/check-host.sh`. The module's tests need the native toolchain and the host Rust tools, and the Cargo safety command independently audits the application and component command surface.

GCC 16 flags misleading indentation in the pinned WS154 grayscale test. The runner checks the fixture's Git blob ID, then applies `tools/ws154-gcc16.patch` in a temporary copy to make the loop boundary explicit. The assertion, sanitizers and strict warnings stay enabled. The submodule remains untouched. Run `nu tools/check_ws154.nu` to repeat just these checks.

For the standalone reviewer, generate fonts as described in the [Anki guide](../standalone/README.md), set `INKBOY_FONT_DIR`, and run:

```sh
nu standalone/run_host_tests.nu
```

This exercises the renderer, scheduling, persistent review journal and the official Anki sync protocol with disposable collections. The official Anki server package, ESP-IDF utilities and the pinned WS154 host checks use Python.

## Target ABI checks

A normal `idf.py build` runs the host Rust generator in `cmake/target_abi.rs`. The isolated first-light build uses `main/gdem_layout.rs`. Both generators write C declarations in the build directory. ESP-IDF compiles them with the target compiler and active SDK headers. CMake reads the resulting object without running it or linking it into the firmware.

The production probe uses the same compiler options as the Anki component’s pinned Zstandard source. It checks native signatures, extracts the HTTP and TLS fields used by Rust and records Wi-Fi, Bluetooth and audio defaults. Unexpected pointer relocations fail the build. The Rust compiler checks application-owned layouts against the ESP32-S3 reference values in `rust/core/src/target_abi/player.rs` and `review.rs`.

The checks cover file flags, error numbers, directory entries, scalar and offset types, shared structure sizes, alignments and field offsets, and native function signatures. The Rust compiler also rejects inconsistent extern declarations. This guards against host/target and SDK configuration differences. For example, ESP-IDF's Picolibc uses an `O_CREAT` value of 64, while Newlib uses 512. The Rust download code uses the build's generated value for exclusive file creation.

The host runner tests native scheduling, rendering, review journals and the actual Anki synchronization protocol with disposable collections. These checks cannot measure real Wi-Fi, USB, Bluetooth, FATFS or e-paper behavior. Use the separately configured physical test build for those checks before releasing a new production firmware.

## Release images

Activate ESP-IDF and use a clean tree with the submodule at its committed revision. Explicitly disable diagnostics first: the release script builds with the existing build configuration.

```sh
idf.py -DINKBOY_DIAGNOSTICS=OFF reconfigure
tools/make_release.nu <version>
```

The script builds, runs host tests and the safety check, and writes `dist/inkboy-<version>.bin` (merged image at 0x0), `dist/inkboy-<version>-app.bin` (app only at 0x10000) and `dist/SHA256SUMS`. It stops on failure. See [flashing](flashing.md) for which image to use.

## Dependencies

The emulator and board support libraries are pinned in the `components/esp32-gameboy` and `components/esp32-ws154` Git submodules. Clone with `--recursive`. ESP-IDF downloads `espressif/cjson` and `espressif/usb` on first configure; versions are pinned in `dependencies.lock`.

For repeated flashing and serial logging, select Bluetooth so USB stays available across resets. See [flashing and recovery](flashing.md).

## Diagnostic build

`idf.py -B build-test -DINKBOY_DIAGNOSTICS=ON build` enables test-only USB input
commands (`ib boot 100`, `ib pwr 850`, `ib controller 00`, `ib usbstate`).
Use this only for development tests. The ordinary production build excludes
the diagnostic console and simulated input; explicitly build with
`-DINKBOY_DIAGNOSTICS=OFF` when returning to production.

## Menu display handover

Either board button pauses on its debounced press during gameplay. The emulator
and audio stop, the live panel context passes to the menu, and the existing
battery-save/checkpoint path runs before Home appears. Home rendering can use
fast updates rather than a game-exit clean followed by a menu-entry clean.
The menu refresh counter starts anew after continuous gameplay and retains its
bounded lifetime policy.

## Verification

Host checks cover GPIO debounce, tap/hold/release, held wake, chords, menu event
routing, safe confirmations, board-only decrease editing, framebuffer layout,
partial mapping, failed mapping commits, Settings persistence/rollback, game
handover followed by Home rendering, and existing save/checkpoint behavior.
The SSD1681 command/voltage safety check passes.

### Hardware verification

Earlier V2-board firmware checks covered settings navigation, mapping without full cleans, button pause/save, checkpoint reload and gameplay in both display modes. Observed command-to-Home times were 0.38 s grayscale and 0.34 s dithered. These timings are measurements from that build, not guarantees for every configuration.

The optimized Rust build also passed a physical 17-second grayscale benchmark with the bundled Big2Small ROM. It measured 59.72 emulated fps and 28.66 display samples/s, against 59.73 and 28.93 on the earlier C benchmark. Game suspend/restore succeeded. The current diagnostic build had approximately 100 kB internal heap free at Home, with a 40 kB minimum during gaming and direct AnkiWeb download. The download used a separate test snapshot, completed in 27.2 seconds and rendered both sides of sample cards in two decks without grading. Renderer CPU times were 94–277 ms; subsequent display updates took 34–243 ms. The first full display update took 2.07 seconds.

The Rust diagnostic image was tested on physical hardware. A complete production-firmware walkthrough, dithered-mode benchmark, controller and speaker checks remain pending.

The manual USB toggle was confirmed to show USB: PC and restore the Mac serial port. Opening the serial capture then reset the board and restored the saved USB-controller mode. Controller reconnect after the manual toggle still needs hardware verification.
