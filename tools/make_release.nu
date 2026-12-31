#!/usr/bin/env nu
def build-firmware [] {
    if (which idf.py | is-not-empty) {
        ^idf.py build
    } else {
        let idf = ($env.IDF_PATH? | default '' | path join tools idf.py)
        if ($env.IDF_PATH? | is-empty) or not ($idf | path exists) {
            error make {msg: 'ESP-IDF is not active. Activate ESP-IDF v6.1 first.'}
        }
        ^python $idf build
    }
}

def check-release [version: string] {
    if $version !~ '^[a-zA-Z0-9][a-zA-Z0-9._-]*$' {
        error make {msg: 'Invalid release version. Start with a letter or digit, then use letters, digits, . _ or -'}
    }
    if (git status --porcelain | is-not-empty) {
        error make {msg: 'Working tree is not clean. Commit or stash your changes.'}
    }
    if (git submodule status | lines | any {|line| $line =~ '^[-+U]' }) {
        error make {msg: 'A submodule is missing or differs from the recorded commit. Check git submodule status.'}
    }

}

def main [version: string] {
    cd ($env.FILE_PWD | path join ..)
    check-release $version
    build-firmware
    nu tools/run_tests.nu
    cargo run --locked -p inkboy-tools -- check-safety --config sdkconfig

    let image = $"dist/inkboy-($version).bin"
    let app = $"dist/inkboy-($version)-app.bin"
    if not ('build/inkboy.bin' | path exists) {
        error make {msg: 'build/inkboy.bin is missing'}
    }
    mkdir dist
    rm -f $image $app
    cp build/inkboy.bin $app
    cargo run --locked -p inkboy-tools -- merge-image build $image

    cd dist
    let digests = (glob inkboy-*.bin | sort | each {|file|
        let digest = (open --raw $file | hash sha256)
        $"($digest)  ($file | path basename)"
    })
    $digests | str join (char nl) | $in + (char nl) | save -f SHA256SUMS
    ls
    print (open --raw SHA256SUMS)
}
