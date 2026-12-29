# Fuzzing

Four [cargo-fuzz](https://rust-fuzz.github.io/book/cargo-fuzz.html) targets.
Their bodies are in `crates/skpwright/tests/hostile/mod.rs`, which also says
how the first input byte frames a file.

- `parse`: every bytes entry point.
- `roundtrip`: parse, write at the model's release and the latest, parse again.
- `use`: parse, then every read-side call.
- `edit`: edit a model as the input says, then write and read it.

The package is its own workspace root, outside the main workspace.

The toolchain and cargo-fuzz are pinned. The default toolchain stays as
`rust-toolchain.toml` says.
The pins install and run on macOS on arm64 and on Linux on x86_64.

```sh
rustup toolchain install nightly-2026-12-23 --profile minimal -c llvm-tools-preview
cargo install cargo-fuzz --version 0.13.2 --locked
python3 tools/fuzz_seeds.py
cargo +nightly-2026-12-23 fuzz run --sanitizer none parse -- \
    -max_len=400000 -timeout=25 -rss_limit_mb=1024 -dict=fuzz/skp.dict \
    -max_total_time=600
```

A find is written to `fuzz/artifacts/<target>/`; reproduce it with
`cargo +nightly-2026-12-23 fuzz run --sanitizer none <target> <artifact>`.

While a body runs, its input is kept in
`fuzz/artifacts/<target>/running-<process id>`. A stack overflow kills the
process before the fuzzer can write an artifact, so that file is then the
input of the find, and replays like an artifact. A run stopped from outside
leaves one too.

A run is clean only when it finished and `fuzz/artifacts/<target>/` holds
no new file, `running-*` included. The `-max_total_time=600` bound ends a clean run, so it prints
`Done N runs`. Finished means `Done N runs`, or with
`-fork` `INFO: exiting: 0`. Neither line nor the exit status is enough
alone: on macOS a run with `-fork` stops at the first find and exits 0, and
a stack overflow while it merges the seeds still ends in `exiting: 0`.
