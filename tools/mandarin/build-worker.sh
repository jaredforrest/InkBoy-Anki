#!/usr/bin/env bash
# Run in the extracted asset directory.
set -euo pipefail
source_dir=$(cd "$(dirname "$0")" && pwd)
lib="$PWD/sherpa-onnx-v2.0.4-linux-x64-shared-lib/lib"
"${RUSTC:-rustc}" --edition 2024 -D warnings -O "$source_dir/kokoro.rs" \
    -L "native=$lib" -C "link-arg=-Wl,-rpath,$lib" -C link-arg=-Wl,--no-as-needed \
    -C link-arg=-lstdc++ -C link-arg=-lsherpa-onnx-c-api -o inkboy-kokoro
