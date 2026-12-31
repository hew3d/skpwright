#!/usr/bin/env bash
# Build the Python wheel for this host and the source distribution, with
# maturin. The wheels of a release are built by maturin-action in
# release.yml, in the containers that give them their manylinux and musllinux
# tags; a wheel built here is tagged for the machine that built it.
#
#   scripts/dist/pack-wheel.sh

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

need_tool maturin
cd "$ROOT"
make_stage
mkdir -p "$OUT"
maturin build --release --locked --manifest-path bindings/python/Cargo.toml \
    --out "$STAGE"
maturin sdist --manifest-path bindings/python/Cargo.toml --out "$STAGE"

# Both hold the JSON schema of the documents.
need_tool python3
schema=skpwright/skpwright.schema.json
for file in "$STAGE"/*.whl "$STAGE"/*.tar.gz; do
    case "$file" in
        *.whl) listing="$(python3 -I -m zipfile -l "$file")" ;;
        *) listing="$(tar -tzf "$file")" ;;
    esac
    grep -q "$schema" <<<"$listing" || die "$(basename "$file") lacks $schema"
done
for file in "$STAGE"/*.whl "$STAGE"/*.tar.gz; do
    [ -f "$file" ] || die "maturin left no $file"
    cp "$file" "$OUT/"
    write_sha256 "$OUT/$(basename "$file")"
    echo "packed: $OUT/$(basename "$file")"
done
