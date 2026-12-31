#!/usr/bin/env bash
# Pack the C library built by build-capi.sh into
# skpwright-c-<triple>-v<version>.tar.gz (.zip for Windows): include/, lib/,
# skpwright.pc, skpwright.schema.json and LICENSE at the top level. On macOS, sign the shared library
# (sign-macos.sh) before packing it.
#
#   scripts/dist/pack-capi.sh [<triple>]

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

TRIPLE="${1:-$(host_triple)}"
V="$(workspace_version)"
dir="$TARGET_DIR/$TRIPLE/dist"
ext=tar.gz
# A program linked with the flags of skpwright.pc finds the shared library in
# the unpacked archive. ${libdir} is for pkg-config to expand.
# shellcheck disable=SC2016
rpath=' -Wl,-rpath,${libdir}'
case "$TRIPLE" in
    *-linux-*) libraries="libskpwright.a libskpwright.so" ;;
    *-apple-darwin) libraries="libskpwright.a libskpwright.dylib" ;;
    # The static library, the DLL and the DLL's import library.
    *-pc-windows-msvc)
        libraries="skpwright.lib skpwright.dll skpwright.dll.lib"
        ext=zip
        rpath=""
        ;;
    *) die "no C archive is defined for $TRIPLE" ;;
esac
[ -f "$dir/skpwright.native-static-libs" ] ||
    die "run build-capi.sh $TRIPLE first"
libs="$(cat "$dir/skpwright.native-static-libs")"

make_stage
mkdir -p "$STAGE/include" "$STAGE/lib"
cp "$ROOT/crates/skpwright-capi/include/"*.h "$STAGE/include/"
for library in $libraries; do
    [ -f "$dir/$library" ] || die "no $dir/$library; run build-capi.sh $TRIPLE first"
    cp "$dir/$library" "$STAGE/lib/"
done
cp "$ROOT/LICENSE" "$STAGE/LICENSE"
cp "$ROOT/api/skpwright.schema.json" "$STAGE/"

# The comment lines of the template are about the template. The list is
# escaped for use as a sed replacement.
escaped="$(printf '%s' "$libs" | sed 's/[\\&|]/\\&/g')"
{
    echo "# pkg-config file of the skpwright C library for $TRIPLE. Unpack the"
    echo "# archive anywhere and set PKG_CONFIG_PATH to that directory."
    tr -d '\r' <"$ROOT/crates/skpwright-capi/skpwright.pc.in" |
        sed '/^#/d' |
        sed -e "s|@VERSION@|$V|g" -e "s|@LIBS_PRIVATE@|$escaped|g" \
            -e "s|@LIBS_RPATH@|$rpath|g"
} >"$STAGE/skpwright.pc"
if grep -q '@[A-Z_]*@' "$STAGE/skpwright.pc"; then
    die "skpwright.pc.in has a placeholder that was not filled"
fi

archive="$OUT/skpwright-c-$TRIPLE-v$V.$ext"
pack_dir "$STAGE" "$archive"
write_sha256 "$archive"
echo "packed: $archive"
