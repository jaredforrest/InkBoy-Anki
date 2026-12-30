#!/usr/bin/env nu
# Download only public model/runtime files. Never read Anki data.
def verify [name: path digest: string] {
    if (open --raw $name | hash sha256) != $digest {
        error make {msg: $"Digest mismatch for ($name)"}
    }
}

def fetch [name: string url: string digest: string] {
    if not ($name | path exists) {
        let part = $"($name).part"
        ^curl --fail --location --retry 3 --output $part $url
        verify $part $digest
        mv $part $name
    }
    verify $name $digest
}

def main [directory: path] {
    if $nu.os-info.name != linux or $nu.os-info.arch != x86_64 {
        error make {msg: 'This worker requires Linux x86_64'}
    }
    mkdir $directory
    cd $directory
    let runtime = 'sherpa-onnx-v2.0.4-linux-x64-shared-lib'
    let model = 'kokoro-multi-lang-v1_1'
    let base = 'https://github.com/k2-fsa/sherpa-onnx/releases/download'
    let header = 'https://raw.githubusercontent.com/k2-fsa/sherpa-onnx/v2.0.4/sherpa-onnx/c-api/c-api.h'
    let sdk = 'aa6c181dc00285bb56ad0c9d7dcce77e536d44e265f96cb87da29cc8761ab242'
    let weights = '6875844c082121da6e448dcb1e7f22f579042589e48611907a7d4913e88bed62'
    fetch sdk.tar.bz2 $"($base)/v2.0.4/($runtime).tar.bz2" $sdk
    fetch c-api.h $header 584fab7e0a2e5efc2655fcf181f5949bf2fb506fbec0994c042cdf57b3ed277b
    fetch kokoro.tar.bz2 $"($base)/tts-models/($model).tar.bz2" $weights
    ^tar -xjf sdk.tar.bz2
    ^tar -xjf kokoro.tar.bz2
    nu ($env.FILE_PWD | path join build-worker.nu)
    print $"Worker: ($env.PWD)/inkboy-kokoro"
    print $"Model:  ($env.PWD)/($model)"
}
