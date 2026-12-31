#!/usr/bin/env bash
# Build the npm package, every target of it, and pack it into
# skpwright-<version>.tgz. Needs wasm-pack, the wasm32-unknown-unknown target,
# Node and npm.
#
#   scripts/dist/pack-npm.sh

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

V="$(workspace_version)"
need_tool node
need_tool npm
cd "$ROOT"
# A package left from an earlier build holds nothing worth keeping.
rm -rf bindings/wasm/pkg
node bindings/wasm/build.mjs
# The manifest now exists, so its version is part of the check.
"$BASH" "$DIST_SCRIPTS/check-version.sh"

mkdir -p "$OUT"
archive="$OUT/skpwright-$V.tgz"
rm -f "$archive"
(cd bindings/wasm/pkg && npm pack --pack-destination "$OUT")
[ -f "$archive" ] || die "npm pack left no $archive"

listing="$(tar -tzf "$archive")"
for entry in package.json README.md LICENSE types/skpwright.d.ts \
    skpwright.schema.json \
    node/index.mjs node/skpwright.js node/skpwright_bg.wasm \
    bundler/skpwright.js bundler/skpwright_bg.wasm \
    web/skpwright.js web/skpwright_bg.wasm; do
    grep -qx "package/$entry" <<<"$listing" || die "the tarball lacks $entry"
done

write_sha256 "$archive"
echo "packed: $archive"
