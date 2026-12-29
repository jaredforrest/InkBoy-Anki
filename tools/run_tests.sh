#!/bin/sh
cd "$(dirname "$0")" || exit 1
if [ ! -f ../managed_components/espressif__cjson/cJSON/cJSON.c ]; then
    echo "managed_components/espressif__cjson is missing. From the repository root, with ESP-IDF v6.1 activated, run:" >&2
    echo "    idf.py reconfigure" >&2
    exit 1
fi
cargo test --locked -p inkboy-tools -p inkboy-core -- --test-threads=2 || exit 1
cargo test --locked -p inkboy-core --features app,gray-plan,gray-ui,input-mapping,game-view,fast-display,controller || exit 1
exec sh ./check_ws154.sh
