#!/usr/bin/env nu
# Keep the upstream test driver, sanitizers and GCC 16 warnings intact.
def main [] {
    cd $env.FILE_PWD
    let component = '../components/esp32-ws154'
    let fixture = ($component | path join tests test_fast_display_grayscale.py)
    let pinned = '53450cf6b5d813ef99631b86ce50df2df3275943'
    if (git hash-object $fixture | str trim) != $pinned {
        print 'WS154 fixture changed. Running the upstream checks unmodified.'
        ^sh ($component | path join check-host.sh)
        return
    }
    let work = (mktemp -d)
    try {
        for item in [check-host.sh components tests tools] {
            cp -r ($component | path join $item) $work
        }
        let patch = ($env.FILE_PWD | path join ws154-gcc16.patch)
        git -C $work apply --no-index --check $patch
        git -C $work apply --no-index $patch
        ^sh ($work | path join check-host.sh)
    } finally {
        rm -rf $work
    }
}
