#!/usr/bin/env bash
# Pack the tool built by build-tool.sh: skpwright, LICENSE and the tool's
# README.md at the top level of skpwright-<triple>-v<version>.tar.gz (.zip for
# Windows). On macOS, sign the binary (sign-macos.sh) before packing it.
#
#   scripts/dist/pack-tool.sh [<triple>]

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

TRIPLE="${1:-$(default_tool_triple)}"
V="$(workspace_version)"
exe=skpwright
ext=tar.gz
if is_windows_triple "$TRIPLE"; then
    exe=skpwright.exe
    ext=zip
fi
bin="$TARGET_DIR/$TRIPLE/dist/$exe"
[ -f "$bin" ] || die "no $bin; run build-tool.sh $TRIPLE first"

make_stage
cp "$bin" "$STAGE/$exe"
chmod 755 "$STAGE/$exe"
cp "$ROOT/LICENSE" "$STAGE/LICENSE"
cp "$ROOT/crates/skpwright-cli/README.md" "$STAGE/README.md"

archive="$OUT/skpwright-$TRIPLE-v$V.$ext"
pack_dir "$STAGE" "$archive"
write_sha256 "$archive"
echo "packed: $archive"
