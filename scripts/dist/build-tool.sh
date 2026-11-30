#!/usr/bin/env bash
# Build the command-line tool with the dist profile.
#
#   scripts/dist/build-tool.sh [<triple>]
#
# Without a triple: this host's, as static musl on Linux. A binary that runs
# on this host is asked for its version.

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

TRIPLE="${1:-$(default_tool_triple)}"
V="$(workspace_version)"
set_target_rustflags "$TRIPLE"
cd "$ROOT"
cargo build --locked --profile dist -p skpwright-cli --target "$TRIPLE"

bin="$TARGET_DIR/$TRIPLE/dist/skpwright"
if is_windows_triple "$TRIPLE"; then bin="$bin.exe"; fi
[ -f "$bin" ] || die "the build left no $bin"

case "$TRIPLE" in
    *-linux-musl)
        # A static binary names no program interpreter and needs no library.
        need_tool readelf
        if readelf -lW "$bin" | grep -q INTERP || readelf -dW "$bin" | grep -q '(NEEDED)'; then
            die "$bin is not statically linked"
        fi
        echo "static: $bin"
        ;;
esac

if runs_here "$TRIPLE"; then
    said="$("$bin" --version | tr -d '\r')"
    [ "$said" = "skpwright $V" ] || die "$bin says \"$said\", not \"skpwright $V\""
    echo "version: $said"
else
    notice "$TRIPLE does not run on $(host_triple); its version was not asked"
fi
