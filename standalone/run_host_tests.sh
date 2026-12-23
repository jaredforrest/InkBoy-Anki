#!/bin/sh
# Run the Rust compatibility suite with the official Anki sync server.
# Set ANKI_SYNC_SERVER to its executable; otherwise use the installed Anki
# package server entry point. Requires Cargo, a C compiler and generated fonts.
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
# Match the production SQLite and Zstandard feature set, including the
# restricted outbound compression strategies. The server remains unrestricted.
set --
while IFS= read -r define; do
    set -- "$@" "-D$define"
done < standalone/codec-defines.txt
"$CC" -shared -fPIC -O2 -D_GNU_SOURCE "$@" \
    -Istandalone/vendor/sqlite -Istandalone/vendor/zstd -Istandalone/native -I"$cjson" \
    $(find standalone/native -name '*.c' ! -name esp_transport.c -print) \
    "$cjson/cJSON.c" standalone/vendor/sqlite/sqlite3.c \
    standalone/vendor/zstd/common/*.c standalone/vendor/zstd/compress/*.c standalone/vendor/zstd/decompress/*.c \
    -Wl,--whole-archive "$work/rust/release/libinkboy_ffi.a" -Wl,--no-whole-archive \
    -lm -ldl -pthread -o "$work/native.so"
export INKBOY_NATIVE_LIB="$work/native.so" PYTHON
"$CARGO" test --locked -p inkboy-tools --test anki_sync -- --ignored
