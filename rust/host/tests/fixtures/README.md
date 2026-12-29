# Hardware-free regression scenarios

Run `cargo test --locked -p inkboy-tools --test legacy -- --test-threads=2`.
Append a test name before `--test-threads` for a focused pass. The host
requires Rust, a C compiler with AddressSanitizer and UndefinedBehaviorSanitizer,
and binutils. Set `CC`, `RUSTC` or `OBJCOPY` to select specific tools. Initialize
both submodules and fetch the managed cJSON dependency with `idf.py reconfigure`
before running the preset scenarios.

Each manifest entry selects one driver, optional hardware fakes and production
modules. One executable is built per entry. Every scenario runs in a separate
process with a fresh scratch directory in `HOST_TEST_DIR`. Mutable fake state
belongs to that process and assumes synchronous callbacks.

The host runner builds the release version of `inkboy-core` with the selected
features and links the Rust driver and callbacks into one static library.
`host_app_stubs.rs` is compiled separately so only its fallback symbols are
weakened. C drivers, upstream reference implementations and remaining C
dependencies use the sanitizers. The Rust code uses normal release compilation
with assertions enabled through explicit `assert!` calls.

The serial planner and recovery cases compile the pinned upstream C sources
under separate reference symbols. They compare production Rust output and
internal state against those independent implementations. The video conversion
case compares the two upstream emulator conversion paths. These host checks
do not validate a panel, controller, SD card or firmware image on a device.
