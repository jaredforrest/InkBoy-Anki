#!/usr/bin/env nu
# Exercise the Rust reviewer against the official Anki sync server.
def link-native [work: path] {
    let cjson = 'managed_components/espressif__cjson/cJSON'
    let source = ($cjson | path join cJSON.c)
    if not ($source | path exists) {
        error make {msg: 'Run idf.py reconfigure to fetch cJSON first.'}
    }
    let defines = (open --raw standalone/codec-defines.txt | lines | each {|line| $"-D($line)" })
    let includes = [-Istandalone/vendor/sqlite -Istandalone/vendor/zstd $"-I($cjson)"]
    let codecs = ([common compress decompress] | each {|folder|
        glob $"standalone/vendor/zstd/($folder)/*.c" | sort
    } | flatten)
    let archive = ($work | path join rust release libinkboy_ffi.a)
    let linker = ['-Wl,--whole-archive' $archive '-Wl,--no-whole-archive' -lm -ldl -pthread]
    let cc = ($env.CC? | default cc)
    let src = [$source standalone/vendor/sqlite/sqlite3.c ...$codecs]
    ^$cc -shared -fPIC -O2 -D_GNU_SOURCE ...$defines ...$includes ...$src ...$linker -o ($work | path join native.so)
}

def main [] {
    cd ($env.FILE_PWD | path join ..)
    if ($env.INKBOY_FONT_DIR? | is-empty) {
        error make {msg: 'Set INKBOY_FONT_DIR to the generated font directory'}
    }
    let cargo = ($env.CARGO? | default cargo)
    $env.PYTHON = ($env.PYTHON? | default python3)
    let work = (mktemp -d)
    try {
        ^$cargo test --locked -p inkboy-tools --test renderer -- --ignored
        ^$cargo test --locked -p inkboy-tools --test journal --test anki_scheduler
        ^$cargo build --locked --release -p inkboy-ffi --target-dir ($work | path join rust)
        link-native $work
        $env.INKBOY_NATIVE_LIB = ($work | path join native.so)
        ^$cargo test --locked -p inkboy-tools --test anki_sync -- --ignored
    } finally {
        rm -rf $work
    }
}
