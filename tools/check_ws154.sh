#!/bin/sh
# Keep GCC 16's -Werror=misleading-indentation and the upstream sanitizers.
# Remove this workaround when the pinned fixture separates the loop and assertion.
set -eu
cd "$(dirname "$0")"
module=../components/esp32-ws154
fixture=tests/test_fast_display_grayscale.py
if [ "$(git hash-object "$module/$fixture")" != "53450cf6b5d813ef99631b86ce50df2df3275943" ]; then
    echo "WS154 fixture changed. Running the upstream checks unmodified."
    exec sh "$module/check-host.sh"
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -R "$module/check-host.sh" "$module/components" "$module/tests" "$module/tools" "$work/"
echo "Applying ws154-gcc16.patch to the temporary grayscale test fixture"
git -C "$work" apply --no-index --check <ws154-gcc16.patch
git -C "$work" apply --no-index <ws154-gcc16.patch
sh "$work/check-host.sh"
