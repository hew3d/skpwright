#!/usr/bin/env bash
# Build the C library, static and shared, with the dist profile, and record the
# system libraries a static link needs, as rustc names them for the target.
#
#   scripts/dist/build-capi.sh [<triple>]
#
# This is a cargo run of its own: the tool and the library are both named
# skpwright, and one run that builds both can collide on their outputs.

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

TRIPLE="${1:-$(host_triple)}"
set_target_rustflags "$TRIPLE"
cd "$ROOT"
dir="$TARGET_DIR/$TRIPLE/dist"
mkdir -p "$dir"
log="$dir/skpwright-capi.build.log"

# Cargo repeats a fresh unit's messages, so the list is printed on a rebuild
# that compiles nothing as well.
cargo rustc --locked --profile dist -p skpwright-capi --lib --target "$TRIPLE" \
    --color never -- --print native-static-libs 2>&1 | tee "$log"

libs="$(tr -d '\r' <"$log" | sed -n 's/^note: native-static-libs: //p' | tail -n 1)"
[ -n "$libs" ] || die "rustc printed no native-static-libs line"
printf '%s\n' "$libs" >"$dir/skpwright.native-static-libs"
echo "native-static-libs: $libs"

# rustc records the build directory as the dylib's install name; a program
# linked against it would look for it there.
case "$TRIPLE" in
    *-apple-darwin)
        install_name_tool -id @rpath/libskpwright.dylib "$dir/libskpwright.dylib"
        ;;
esac
