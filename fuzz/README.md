# Fuzzing

Five [cargo-fuzz](https://rust-fuzz.github.io/book/cargo-fuzz.html) targets.
Their bodies are in `crates/skpwright/tests/hostile/mod.rs`, which also says
how the first input byte frames a file for `parse`, `roundtrip` and `use`.

- `parse`: every bytes entry point.
- `roundtrip`: parse, write at the model's release and the latest, parse again.
- `use`: parse, then every read-side call.
- `edit`: edit a model as the input says, then write and read it.
- `json`: load a JSON document, then every read-side call.

The package is its own workspace root, outside the main workspace.

An input of `json` is the JSON text, or the text, one 0 byte and the packed
values of a carried section. For the second form
`unstable::document_with_section` seals the values with this build's print
and the document's roster, so the load restores them and does not ignore
them. The loader's checks are unchanged.

The seeds of `json` are what the CLI's `json` command prints for the seed
files: a `.json` seed, and beside it a `.section` seed in the second form.
Build the CLI before the seeds, or the script leaves them out:

```sh
cargo build --release -p skpwright-cli
```

The packed values are those of the build that printed them. After a change
of build, run `tools/fuzz_seeds.py` again before a campaign.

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

`edit` reads its input as a list of calls, and also takes `-len_control=0`.
Without it the fuzzer keeps to inputs of a few bytes: an eleven-minute run
without the flag left 292 of the 302 editing functions unreached.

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
