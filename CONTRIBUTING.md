# Contributing to Skpwright

Thank you for your interest in Skpwright. Contributions are welcome, but
this project has two unusual constraints — a clean-room evidence policy
and a licensing grant — that every contribution must satisfy. Please
read this whole document before opening a pull request.

## The clean-room rule (non-negotiable)

Skpwright documents and reads the `.skp` format **without** the Trimble
SketchUp SDK. Every format fact in this repository derives from one of:

- observing `.skp` files (authored samples or contributed third-party files),
- SketchUp's own exports of those files — a COLLADA (`.dae`) export, or a
  dump of the model's content produced by a script in SketchUp's Ruby
  console — or
- general public knowledge of Microsoft MFC `CArchive` serialization.

Contributions must never introduce knowledge taken from the SketchUp C SDK,
the Ruby API implementation, SDK headers, SDK constants, decompiled
SketchUp binaries, or any material derived from those sources. If you have
studied the Trimble SDK's serialization internals, please do not contribute
format findings here — that protection is what makes this project
distributable.

SketchUp's Ruby console is an **instrument, not a witness**. Operating
SketchUp through it — saving a model as an older format version, drawing
a corpus sample with exact coordinates, exporting a model's vertices,
materials or settings as a second oracle beside COLLADA — reveals nothing
a menu or an export would not, so it is allowed and its scripts are
recorded with the corpus. What it must never be is evidence: an API
method, constant or property name, or a passage of the API documentation,
is never cited in support of a byte layout. An export describes the
*model*; the specification is about the *bytes*, and every claim about
them still needs a corpus file and offsets.

Practical consequences:

- **Cite evidence.** A format claim needs a corpus file and byte offsets
  (or a reproducible scan) backing it. Unverified inferences are marked as
  candidates, never stated as fact.
- **The corpus is the oracle.** No parser change merges unless
  `cargo test --workspace --release --exclude skpwright-api-tests`,
  `cargo test --release -p skpwright-api-tests` and `scripts/verify.sh`
  pass on the whole corpus. The api-tests crate runs on its own because
  a workspace run turns the `unstable` feature on and breaks its
  `compile_fail` doctests. `scripts/ci.sh` runs all of it, with the format
  check and clippy, as CI does; `scripts/ci-local.sh` runs it on a clean
  copy of your commit.
- **New corpus files** should be minimal pairs: drawn from the origin,
  along axes, with typed exact dimensions, and accompanied by a COLLADA
  export of the same basename. Note what the file isolates relative to an
  existing sample. A file someone else made is added only under one of
  the licenses `corpus/README.md` lists, whole and unmodified, with its
  notice.

## Licensing and the contributor grant

Skpwright is licensed under the **GNU General Public License v3.0 only**
(`GPL-3.0-only`, see `LICENSE`). The project additionally reserves the
right to offer the code under separate commercial license terms in the
future (dual licensing).

To keep that possible, contributions are accepted under the following
terms, which you agree to by submitting a contribution:

1. **Inbound license.** You license your contribution under GPL-3.0-only.
2. **Relicensing grant.** You additionally grant the project maintainer
   (Kurt Granroth) a perpetual, worldwide, non-exclusive, royalty-free
   right to relicense your contribution, in whole or in part, under other
   license terms, including proprietary or commercial terms. You retain
   copyright in your contribution and all rights to use it elsewhere.
3. **Developer Certificate of Origin.** Every commit must be signed off
   (`git commit -s`), certifying the [Developer Certificate of Origin
   v1.1](https://developercertificate.org/): that you wrote the change or
   otherwise have the right to submit it under these terms.

If you cannot agree to the relicensing grant, please open an issue to
discuss instead of submitting code.

The one exception is `brand/`, whose assets are licensed
[CC BY 4.0](brand/LICENSE); contributions there are accepted under
that license.

## Commit conventions

- Conventional Commits titles with an optional scope: `feat(sdk): …`,
  `docs(format): …`, `chore: …`.
- Write commit bodies for people: what changed and why, not a byte-level
  changelog — the diff carries the details.
- Sign off every commit (`git commit -s`).

## Style

- Documentation and comments are concise, impersonal, and independent of
  dates: state facts about the format and the code, not the narrative of
  discovering them.
- The core crate's runtime dependencies are its DEFLATE decoder and
  its JSON parser; test-only dependencies belong under
  `dev-dependencies`.
- Python tooling is standard-library only.
