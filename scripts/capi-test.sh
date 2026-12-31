#!/usr/bin/env bash
# Compile each program of crates/skpwright-capi/tests/c against the static
# library and the headers, and run it. build.c writes the files of its built
# models, which have to equal those of the Rust example.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release -p skpwright-capi
TARGET="${CARGO_TARGET_DIR:-target}"
OUT="$TARGET/capi-tests"
BUILT="$OUT/built"
EXAMPLE="$OUT/example"
rm -rf "$BUILT" "$EXAMPLE"
mkdir -p "$BUILT" "$EXAMPLE"

for source in crates/skpwright-capi/tests/c/*.c; do
  name="$(basename "$source" .c)"
  "${CC:-cc}" -std=c99 -Wall -Wextra -Werror -pedantic \
    -I crates/skpwright-capi/include "$source" \
    "$TARGET/release/libskpwright.a" -lm -lpthread -ldl -o "$OUT/$name"
  if [ "$name" = build ]; then
    "$OUT/$name" "$BUILT"
  else
    "$OUT/$name"
  fi
done

cargo run --quiet --release -p skpwright --example acceptance -- "$EXAMPLE" \
  >"$OUT/acceptance.log"
for file in "$BUILT"/*.skp; do
  cmp "$file" "$EXAMPLE/$(basename "$file")"
done
# A model the example wrote and build.c did not would pass unnoticed.
test "$(ls "$BUILT" | wc -l)" = "$(ls "$EXAMPLE"/built-*.skp | wc -l)"
echo "built files equal the example's: $(ls "$BUILT" | wc -l)"
