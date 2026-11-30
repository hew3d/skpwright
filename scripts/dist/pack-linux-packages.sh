#!/usr/bin/env bash
# Make the .deb and the .rpm from the static binary that build-tool.sh built,
# without building it again. Needs cargo-deb and cargo-generate-rpm; the
# package contents are in crates/skpwright-cli/Cargo.toml.
#
#   scripts/dist/pack-linux-packages.sh [<musl triple>]

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

TRIPLE="${1:-$(default_tool_triple)}"
V="$(workspace_version)"
case "$TRIPLE" in
    x86_64-unknown-linux-musl) deb_arch=amd64 rpm_arch=x86_64 ;;
    aarch64-unknown-linux-musl) deb_arch=arm64 rpm_arch=aarch64 ;;
    *) die "the packages hold the musl binary; $TRIPLE is not a Linux musl triple" ;;
esac
bin="$TARGET_DIR/$TRIPLE/dist/skpwright"
[ -f "$bin" ] || die "no $bin; run build-tool.sh $TRIPLE first"
need_tool cargo-deb
need_tool cargo-generate-rpm
mkdir -p "$OUT"
cd "$ROOT"

deb="$OUT/skpwright_${V}_$deb_arch.deb"
rpm="$OUT/skpwright-$V-1.$rpm_arch.rpm"
rm -f "$deb" "$rpm"
before="$(sha256_hex "$bin")"

cargo deb --no-build --no-strip --profile dist --target "$TRIPLE" \
    -p skpwright-cli --output "$deb"
cargo generate-rpm -p crates/skpwright-cli --profile dist --target "$TRIPLE" \
    --output "$rpm"

[ "$(sha256_hex "$bin")" = "$before" ] || die "packaging changed $bin"
[ -f "$deb" ] || die "cargo deb left no $deb"
[ -f "$rpm" ] || die "cargo generate-rpm left no $rpm"

# Both packages must hold the very binary that was built, and the tool's own
# README.md and LICENSE. Other files of those names exist in the repository.
readme="$ROOT/crates/skpwright-cli/README.md"
license="$ROOT/LICENSE"

# An rpm's header lists the SHA-256 of every file, so no rpm tool is needed.
need_tool python3
python3 -I "$DIST_SCRIPTS/check-rpm.py" "$rpm" \
    "/usr/bin/skpwright=$bin" \
    "/usr/share/doc/skpwright/README.md=$readme" \
    "/usr/share/licenses/skpwright/LICENSE=$license"

if command -v dpkg-deb >/dev/null 2>&1; then
    make_stage
    dpkg-deb -x "$deb" "$STAGE"
    cmp "$STAGE/usr/bin/skpwright" "$bin" || die "$deb does not hold $bin"
    cmp "$STAGE/usr/share/doc/skpwright/README.md" "$readme" ||
        die "$deb does not hold the tool's README.md"
    cmp "$STAGE/usr/share/doc/skpwright/LICENSE" "$license" ||
        die "$deb does not hold the LICENSE"
    if runs_here "$TRIPLE"; then
        said="$("$STAGE/usr/bin/skpwright" --version)"
        [ "$said" = "skpwright $V" ] || die "the .deb's binary says \"$said\""
        echo "unpacked .deb: $said"
    fi
fi

write_sha256 "$deb"
write_sha256 "$rpm"
echo "packed: $deb"
echo "packed: $rpm"
