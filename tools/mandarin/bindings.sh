#!/usr/bin/env bash
# Regenerate with bindgen 0.72.1 on Linux x86-64 using the verified SDK header.
set -euo pipefail
echo "584fab7e0a2e5efc2655fcf181f5949bf2fb506fbec0994c042cdf57b3ed277b  $1" | sha256sum --check - >&2
bindgen "$1" --rust-target 1.85 --rust-edition 2024 --no-doc-comments --no-derive-debug \
    --raw-line '// @generated from sherpa-onnx v2.0.4 c-api.h, Copyright (c) 2023 Xiaomi Corporation' \
    --allowlist-function 'SherpaOnnx(CreateOfflineTts|DestroyOfflineTts|OfflineTtsGenerateWithConfig|DestroyOfflineTtsGeneratedAudio|WriteWave)'
