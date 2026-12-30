#!/usr/bin/env nu
# Run in the extracted asset directory.
def main [] {
    let lib = ($env.PWD | path join sherpa-onnx-v2.0.4-linux-x64-shared-lib lib)
    let source = ($env.FILE_PWD | path join kokoro.rs)
    let rustc = ($env.RUSTC? | default rustc)
    let paths = [-L $"native=($lib)" -C $"link-arg=-Wl,-rpath,($lib)"]
    let libs = [-C 'link-arg=-Wl,--no-as-needed' -C link-arg=-lstdc++ -C link-arg=-lsherpa-onnx-c-api]
    ^$rustc --edition 2024 -D warnings -O $source ...$paths ...$libs -o inkboy-kokoro
}
