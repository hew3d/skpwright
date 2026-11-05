# Fuzzing

Two [cargo-fuzz](https://rust-fuzz.github.io/book/cargo-fuzz.html) targets:

- `parse_bytes`: every public bytes entry point must return `Ok` or `Err`.
- `roundtrip`: parse, convert to the same release, parse the result again.

The package is its own workspace root, outside the main workspace.

```sh
cargo install cargo-fuzz        # once; needs a nightly toolchain
mkdir -p fuzz/corpus/parse_bytes fuzz/corpus/roundtrip
find corpus -name '*.skp' -size -300k -exec cp {} fuzz/corpus/parse_bytes/ \;
cp fuzz/corpus/parse_bytes/* fuzz/corpus/roundtrip/
cargo +nightly fuzz run parse_bytes fuzz/corpus/parse_bytes -- -max_len=400000
cargo +nightly fuzz run roundtrip   fuzz/corpus/roundtrip   -- -max_len=400000
```

File names in the corpus directories are not unique across releases; copy
with a prefix if collisions matter. A crash is written to
`fuzz/artifacts/<target>/`; reproduce with
`cargo +nightly fuzz run <target> <artifact>`.
