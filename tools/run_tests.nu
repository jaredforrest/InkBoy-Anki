#!/usr/bin/env nu
def main [] {
    cd $env.FILE_PWD
    if not ('../managed_components/espressif__cjson/cJSON/cJSON.c' | path exists) {
        error make {msg: 'Missing cJSON. Activate ESP-IDF v6.1 and run idf.py reconfigure at the repository root.'}
    }
    cargo test --locked -p inkboy-tools -p inkboy-core -- --test-threads=2
    let features = 'app,gray-plan,gray-ui,input-mapping,game-view,fast-display,controller'
    cargo test --locked -p inkboy-core --features $features
    nu ./check_ws154.nu
}
