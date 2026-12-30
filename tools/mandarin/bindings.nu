#!/usr/bin/env nu
# Regenerate with bindgen 0.72.1 on Linux x86-64 using the verified SDK header.
def main [header: path] {
    let digest = '584fab7e0a2e5efc2655fcf181f5949bf2fb506fbec0994c042cdf57b3ed277b'
    if (open --raw $header | hash sha256) != $digest {
        error make {msg: 'Unexpected sherpa-onnx v2.0.4 header digest'}
    }
    let notice = '// @generated from sherpa-onnx v2.0.4 c-api.h, Copyright (c) 2023 Xiaomi Corporation'
    let names = [CreateOfflineTts DestroyOfflineTts OfflineTtsGenerateWithConfig
        DestroyOfflineTtsGeneratedAudio WriteWave]
    let allowed = ('SherpaOnnx(' + ($names | str join '|') + ')')
    let flags = [--rust-target 1.85 --rust-edition 2024 --no-doc-comments --no-derive-debug]
    ^bindgen $header ...$flags --raw-line $notice --allowlist-function $allowed
}
