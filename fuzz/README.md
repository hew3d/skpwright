# Fuzzing

Five [cargo-fuzz](https://rust-fuzz.github.io/book/cargo-fuzz.html) targets.
Their bodies are in `crates/skpwright/tests/hostile/mod.rs`, which also says
how the first input byte frames a file for `parse`, `roundtrip` and `use`.

- `parse`: every bytes entry point.
- `roundtrip`: parse, write at the model's release and the latest, parse again.
- `use`: parse, then every read-side call.
- `edit`: edit a model as the input says, then write and read it.
- `json`: load a JSON document, then every read-side call.

Each body runs on a thread with a 512 KiB stack. The first read of an
input runs under limits of 2^24 units of work and 256 MiB of memory. A read of a file the target itself wrote runs at 16 times those, and
`parse`'s ledger runs at the defaults. These are test settings, chosen so that a run is fast; they
are not advice for a service. The build has overflow checks and debug
assertions on, and no sanitizer: the library forbids `unsafe`, and a
sanitizer enlarges the stack frames the targets measure.

For `parse`, `roundtrip` and `use` the first input byte frames the rest:
as a file, as the `model.dat` of an archive built from a committed
template, or as another entry of a template. `edit` reads its first
byte as a choice of starting model and its next two as the release.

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

## A find

A crash, a timeout and an out-of-memory stop are all finds. Fix the
cause, then commit the minimized input, framing byte included, as
`crates/skpwright/tests/data/hostile/<target>-<short hash>.bin`, 64 KiB
at most. `cargo test -p skpwright --features unstable --test robustness`
runs each committed find through the body its name gives. A crash
fails there before the fix and passes after it; a timeout or an
out-of-memory find is checked by running the target on it. The C, command-line, JavaScript and
Python tests pass every file of that directory to their own surface as
it is, framing byte and all. That holds each surface to one more hostile
input; it does not reproduce the find.

## A counted campaign

A change to the readers, the writers or the targets is checked by a
campaign before a release:

- One unit is one target for four hours with six processes
  (`-fork=6 -max_total_time=14400`).
- A find is fixed, and that target's four hours start again. A run
  stopped early counts for nothing; its corpus is kept.
- A change to a target's body, its framing or its seeds voids that
  target's run. A change to the library does not: each target then runs
  30 minutes more on the final commit.
- The campaign is done when each target has a clean four hours and a
  clean 30 minutes on the final commit.

On macOS a run with `-fork` stops at the first find. So a campaign, on
either system, runs each target in a loop until its time is spent, with
`-ignore_crashes=1 -ignore_timeouts=1 -ignore_ooms=1`, and is judged by
what `fuzz/artifacts/<target>/` holds. `-max_total_time` is wall time
and includes the first pass over the seeds.

## The daily run

`.github/workflows/fuzz.yml` runs each target for 30 minutes every day
and on request, with the flags of the first command in this file apart
from the time, and without `-fork`. It keeps the corpus between runs and uploads what
`fuzz/artifacts/` holds. It is not part of `scripts/ci.sh`.
