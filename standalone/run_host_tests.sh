#!/bin/sh
# Run the Rust compatibility suite with the official Anki sync server.
# Set ANKI_SYNC_SERVER to its executable; otherwise use the installed Anki
# package server entry point. Requires Cargo, a C compiler, zstd and fonts.
set -eu
cd "$(dirname "$0")/.."
: "${INKBOY_FONT_DIR:?Set INKBOY_FONT_DIR to the generated font directory}"
: "${CC:=cc}"
: "${PYTHON:=python3}"
: "${CARGO:=cargo}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM
"$CARGO" test --locked -p inkboy-tools --test renderer -- --ignored
"$CARGO" test --locked -p inkboy-tools --test journal --test anki_scheduler
"$CARGO" build --locked --release -p inkboy-ffi --target-dir "$work/rust"
cjson=managed_components/espressif__cjson/cJSON
test -f "$cjson/cJSON.c" || { echo 'Run idf.py reconfigure to fetch cJSON first.' >&2; exit 1; }
"$CC" -shared -fPIC -O2 -D_GNU_SOURCE -DINKBOY_SQLITE_OS_OTHER \
    -DSQLITE_OS_OTHER=1 -DSQLITE_THREADSAFE=0 -DSQLITE_TEMP_STORE=3 \
    -Istandalone/vendor/sqlite -Istandalone/vendor/zstd -Istandalone/native -I"$cjson" \
    $(find standalone/native -name '*.c' ! -name esp_transport.c -print) \
    "$cjson/cJSON.c" standalone/vendor/sqlite/sqlite3.c \
    -Wl,--whole-archive "$work/rust/release/libinkboy_ffi.a" -Wl,--no-whole-archive \
    -lzstd -lm -ldl -pthread -o "$work/native.so"
export INKBOY_NATIVE_LIB="$work/native.so" PYTHON
"$CARGO" test --locked -p inkboy-tools --test anki_sync -- --ignored
