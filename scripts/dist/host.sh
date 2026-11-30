#!/usr/bin/env bash
# Everything a developer machine can build of a release, for its own platform,
# into target/dist-out/ (emptied first). On Linux: the tool archive, the .deb,
# the .rpm, the C archive, the npm tarball, a wheel and the source
# distribution. On macOS and Windows: all but the .deb and the .rpm. The C
# archive is tried with smoke-capi.sh on Linux and macOS.

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

run() {
    echo "==> $*"
    "$BASH" "$DIST_SCRIPTS/$1" "${@:2}"
}

tool="$(default_tool_triple)"
library="$(host_triple)"
rm -rf "$OUT"
run check-version.sh
run build-tool.sh "$tool"
run build-capi.sh "$library"
if [ "$(uname -s)" = Darwin ]; then
    run sign-macos.sh "$TARGET_DIR/$tool/dist/skpwright" \
        "$TARGET_DIR/$library/dist/libskpwright.dylib"
fi
run pack-tool.sh "$tool"
case "$tool" in
    *-linux-musl) run pack-linux-packages.sh "$tool" ;;
esac
run pack-capi.sh "$library"
if ! is_windows_triple "$library"; then
    run smoke-capi.sh
fi
run pack-npm.sh
run pack-wheel.sh
ls -l "$OUT"
