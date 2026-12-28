#!/usr/bin/env bash
# Download public model/runtime files once. No Anki data is read by this script.
set -euo pipefail
if [[ $# -ne 1 || $(uname -sm) != "Linux x86_64" ]]; then
    echo "Usage on Linux x86-64: $0 MODEL_DIRECTORY" >&2
    exit 2
fi
source_dir=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
cd "$1"
runtime=sherpa-onnx-v2.0.4-linux-x64-shared-lib
model=kokoro-multi-lang-v1_1
base=https://github.com/k2-fsa/sherpa-onnx/releases/download
fetch_checked() {
    local name=$1 url=$2 hash=$3
    if [[ ! -f $name ]]; then
        curl --fail --location --retry 3 --output "$name.part" "$url"
        echo "$hash  $name.part" | sha256sum --check -
        mv "$name.part" "$name"
    fi
    echo "$hash  $name" | sha256sum --check -
}
fetch_checked sdk.tar.bz2 "$base/v2.0.4/$runtime.tar.bz2" aa6c181dc00285bb56ad0c9d7dcce77e536d44e265f96cb87da29cc8761ab242
fetch_checked c-api.h https://raw.githubusercontent.com/k2-fsa/sherpa-onnx/v2.0.4/sherpa-onnx/c-api/c-api.h 584fab7e0a2e5efc2655fcf181f5949bf2fb506fbec0994c042cdf57b3ed277b
fetch_checked kokoro.tar.bz2 "$base/tts-models/$model.tar.bz2" 6875844c082121da6e448dcb1e7f22f579042589e48611907a7d4913e88bed62
tar -xjf sdk.tar.bz2
tar -xjf kokoro.tar.bz2
cc=${CC:-cc}
"$cc" -std=c11 -O2 -Wall -Wextra -I. "$source_dir/kokoro.c" \
    -L"$PWD/$runtime/lib" -Wl,-rpath,"$PWD/$runtime/lib" \
    -Wl,--no-as-needed -lstdc++ -lsherpa-onnx-c-api -o inkboy-kokoro
echo "Worker: $PWD/inkboy-kokoro"
echo "Model:  $PWD/$model"
