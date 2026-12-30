<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/lockup-dark.svg">
  <img src="brand/lockup.svg" alt="Skpwright" width="360">
</picture>

# Skpwright

**An open, clean-room reader, writer and specification for the SketchUp `.skp`
file format: releases 3 to 8 and 2013 to 2020 (the stream container) and
releases 2021 to 2027 (the 2026 container), read and written through one
library. The evidence behind each release is in the
[support matrix](#support-matrix).**

SketchUp's native format has no public specification. Skpwright documents
the two containers, reads any file into one model, and writes that model
back out as a file of any of those releases:

- **A format specification** — [`docs/SKP_FORMAT.md`](docs/SKP_FORMAT.md)
  plus the Kaitai Struct grammar [`ksy/skp.ksy`](ksy/skp.ksy), detailed
  enough to build an independent parser.
- **A Rust SDK** — [`crates/skpwright`](crates/skpwright), a pure-Rust
  library (its dependencies are a DEFLATE decoder and a JSON parser)
  that reads meshes, materials, UVs, hierarchy, layers, scenes,
  attributes, and the document's settings (camera, rendering options,
  shadows, units, styles, watermarks, and text/dimension annotations),
  and writes a model as a file of any release 3 to 8 or 2013 to 2027, or
  edits a file in place. A model prints as a JSON document that loads
  back as the same model.
- **A CLI and a C ABI** — `skpwright`, which converts a file, or every
  file under a directory, between the supported releases, summarizes it,
  prints it as JSON and builds a file from that JSON
  (`skpwright --help`; a file converts to release 2027 unless `--to`
  names another), and `libskpwright` with a plain-C header that has the
  whole API for every other language.
- **An evidence corpus** — [`corpus/`](corpus/), the authored minimal
  pairs, per-release checkpoint sets, third-party saves of releases 2021
  to 2025 and ground-truth exports behind every format claim, doubling
  as the test suite's oracle.

Everything derives from observing `.skp` files, SketchUp's own exports
of them (COLLADA, and model dumps scripted in its Ruby console), and
public knowledge of MFC `CArchive` serialization and the ZIP format.
**No Trimble SDK, headers, or SDK-derived knowledge is used**; SketchUp
is only ever operated, never read — see the clean-room policy in
[`CONTRIBUTING.md`](CONTRIBUTING.md).

## The format in one paragraph

Every observed release is stored in one of two containers. Both begin with the
same two UTF-16 string records, which carry the version string
(`{3.x}` … `{8.x}`, `{13.x}` … `{27.x}`).

The **stream container** holds releases 3 to 8 and 2013 to 2020
(`{3.x}` to `{20.x}`): after the header comes one uncompressed **MFC
`CArchive` object stream** with a single shared object map, where classes
are defined lazily inline and object references index that map. The
layout in §2–§13 is written as release 2017 writes it; §14 derives every
other release from it as delta rules.

The **2026 container** holds releases 2021 to 2027 (`{21.x}` to
`{27.x}`): a ZIP archive follows the header strings. Its `model.dat` is a tree of
tagged records (`u16 tag | u32 length | payload`) holding the entities,
their persistent ids, transforms, and every document setting; materials
are XML files next to their texture images.

Both store the same model: a half-edge kernel (`CVertex` / `CEdge` /
`CEdgeUse` / `CLoop` / `CFace`) in **f64 inches**, components and groups
placing shared definitions through 13-value transforms, and textures
mapped through per-face projective matrices. The full account is in
[`docs/SKP_FORMAT.md`](docs/SKP_FORMAT.md): §2–§14 for the stream
container, §16 for the 2026 container.

## Install

With a Rust toolchain:

```sh
cargo install skpwright-cli    # the skpwright command
```

Releases from 0.7.0 on attach prebuilt files to their page under
[GitHub releases](https://github.com/hew3d/skpwright/releases):

- the command-line tool for Linux (x86_64 and arm64, static), macOS
  (Apple silicon and Intel) and Windows (x86_64 and arm64), and as a
  `.deb` and an `.rpm`;
- the C library for the same platforms, with its header and a
  pkg-config file;
- the npm package and the Python wheels.

Each file has a `.sha256` beside it. The Windows downloads are not
signed.

The same releases feed Homebrew, Scoop, winget, npm, PyPI and
`cargo binstall`. Each of those is listed here with its command once
its first version is out.

## Quick start

```sh
git clone https://github.com/hew3d/skpwright
cd skpwright

cargo run -p skpwright-cli --release -- model corpus/2026/house-plus.skp
cargo run -p skpwright-cli --release -- mesh  corpus/2026/box.skp   # JSON out
cargo run -p skpwright-cli --release -- model corpus/2017/house.skp  # stream container, release 2017
cargo run -p skpwright-cli --release -- model corpus/8/box.skp       # stream container, release 8
cargo run -p skpwright-cli --release -- convert --to 2013 corpus/2026/box.skp out.skp
cargo run -p skpwright-cli --release -- convert --to 2023 corpus/2017/box.skp out.skp
cargo run -p skpwright-cli --release -- convert --to 2021 --dry-run corpus/2017/house.skp  # names the output, writes nothing
```

As a library:

```rust
use skpwright::{Entities, Model};

let model = Model::read("model.skp")?;              // any observed release
let root = Entities::Root;
// a 1 m box drawn in the model: 8 vertices / 12 edges / 6 faces
println!("{} faces", model.faces(root).count());
for face in model.faces(root) {
    let corners: Vec<[f64; 3]> = model.face(face).unwrap().outer().points().collect();
}
for visit in model.walk(1_000_000) {
    // each placement, with its transform to the root, in inches
}
```

From C (or anything that speaks JSON):

```c
skpwright_model *m = skpwright_open("model.skp");
const char *mesh = skpwright_mesh_json(m);    /* meshes + composed scene */
if (mesh) puts(mesh);                         /* NULL: skpwright_last_error() says why */
skpwright_free(m);
```

See [`docs/SDK.md`](docs/SDK.md) for the full API tour.

## How correctness is established

The corpus is the oracle. Every decoded structure is validated three
ways: **by construction** (files authored with typed exact dimensions, so
the right bytes are knowable in advance), **against COLLADA** (SketchUp's
own exports provide ground-truth coordinates, connectivity, colors, and
UVs), and **at scale** (a 10.6 MB production model must match its export
exactly — 41,725 world vertices, 26,918 face rings, and 7,649 textured
faces' UVs do).

```sh
cargo test --workspace --release --exclude skpwright-api-tests   # the acceptance suite
cargo test --release -p skpwright-api-tests   # the stable API and the SDK guide's examples
./scripts/verify.sh                  # Kaitai grammar + reference-parser checks
./scripts/ci.sh                      # everything CI runs, in CI's order
./scripts/ci-local.sh                # the same, on a clean copy of the last commit
```

`scripts/ci.sh` is the pipeline GitHub runs: the format check, clippy,
the tests, the mutation tests and, on Linux, `verify.sh`. Its inputs are
pinned: the Rust toolchain in `rust-toolchain.toml`, the Node tools in
`package-lock.json` and the Python tools in `tools/requirements.txt`.

`scripts/ci-local.sh` runs that pipeline on a clean copy of a commit, so
uncommitted changes are not tested. It runs in an Ubuntu container
(podman or docker), and on a Mac over ssh when `SKPWRIGHT_CI_MAC` names
one. `--linux-only` and `--mac-only` pick one.

To run `verify.sh` alone, run `npm ci` once and create the venv:
`python3 -m venv .venv && .venv/bin/python -m pip install -r tools/requirements.txt`.

## Support matrix

The stream container (releases 3 to 8 and 2013 to 2020) is read and written
through one grammar, and every one of its releases has files SketchUp
wrote. The 2026 container (a ZIP archive holding `model.dat`) holds
releases 2021 to 2027: the observed files run from `{21.0.339}`
(revision 8) to `{27.0.267}` (revision 18). The container has one record
layout. What differs from one release to the next is which records,
`meta/meta.dat` values and XML names each build writes, and spec §16.27
tabulates those by build.

The model revision in `meta/meta.dat`, not the version label, is the
gate on opening a file: SketchUp 2027 opened every revision tried up to
18 under every label tried. A hand-edited file of revision 19 or above
was refused by SketchUp 2027 desktop (the web app accepted it); no real
file above 18 exists. The reader reads any revision (one above 18 as 18,
with a diagnostic; records are length-framed and unknown tags are
reported).

The writer writes each release 2021 to 2027 as one build of that year,
with the build's label, revision and record set:

| release | written as | revision |
|---|---|---|
| 2021 | `{21.1.332}` | 11 |
| 2022 | `{22.0.354}` | 13 |
| 2023 | `{23.1.315}` | 13 |
| 2024 | `{24.0.594}` | 14 |
| 2025 | `{25.0.634}` | 17 |
| 2026 | `{26.2.0}` (the web app) | 17 |
| 2027 | `{27.0.267}` | 18 |

With no release asked for, a model is written as release 2027.
SketchUp 2027's "save as 2021" option writes the `{27.0.267}` format
unchanged, so a file saved that way is a 2027 file.

Status words: *native files in corpus* (files a SketchUp release wrote
are committed and read whole), *confirmed saves outside the corpus*
(files a SketchUp release wrote that their licenses keep out of the
repository, pinned by hash in
[`corpus/saves-2021-2025.sha256`](corpus/saves-2021-2025.sha256) and
read whole by an opt-in test), *written by Skpwright and accepted by
SketchUp N* (a file Skpwright wrote was opened and re-saved by SketchUp
N with matching content), *conforms to the build table* (a written file
holds the label, revision, records and XML names that the saves of its
build hold, and each committed save rebuilt at its own build keeps its
content; spec §16.27).

| release | container | read evidence | write evidence |
|---|---|---|---|
| 3, 4, 5, 6, 7, 8 | stream (§14.4) | native files in corpus (10 per release, written by SketchUp Make 2017 saving to the release) | written by Skpwright and accepted by SketchUp Make 2017 |
| 2013 to 2016 | stream (§14.2) | native files in corpus (10 per release, written by SketchUp Make 2017) | written by Skpwright and accepted by SketchUp Make 2017 |
| 2017 | stream (§2-§13) | native files in corpus (96 authored pairs, third-party models) | written by Skpwright and accepted by SketchUp Make 2017 |
| 2018 | stream (§14.5) | native files in corpus (SketchUp 2027's save of each of the 92 2017 models read equivalent, 15 committed) | written by Skpwright (all 92 models) and accepted by SketchUp 2027 with matching content |
| 2019 | stream (§14.5) | as 2018 (16 committed) | as 2018 |
| 2020 | stream (§14.5) | as 2018 (20 committed) | as 2018 |
| 2021 | 2026 (§16) | native files in corpus (6 third-party saves, `{21.0.339}` to `{21.1.332}`); 114 of 267 confirmed saves outside the corpus | written by Skpwright (`convert --to 2021`) and conforms to the build table; a committed save of the release rebuilt at its own build was opened by the SketchUp web app, its download matching in content |
| 2022 | 2026 (§16) | native files in corpus (5 third-party saves, `{22.0.0}` to `{22.1.0}`); 90 of 267 confirmed saves outside the corpus | as 2021 (`convert --to 2022`) |
| 2023 | 2026 (§16) | native files in corpus (4 third-party saves, `{23.0.0}` to `{23.1.340}`); 17 of 267 confirmed saves outside the corpus | as 2021 (`convert --to 2023`) |
| 2024 | 2026 (§16) | native files in corpus (4 third-party saves, `{24.0.0}` to `{24.0.595}`); 33 of 267 confirmed saves outside the corpus | as 2021 (`convert --to 2024`) |
| 2025 | 2026 (§16) | native files in corpus (6 third-party saves, `{25.0.571}` and `{25.0.575}`); 13 of 267 confirmed saves outside the corpus | as 2021 (`convert --to 2025`) |
| 2026 (`{26.2.0}`) | 2026 (§16) | native files in corpus (91, saved by the web app; no hatch, environment, CRS or procedure sections) | written by Skpwright and accepted by the SketchUp web app with no integrity warning, its download matching in content |
| 2027 (`{27.0.267}`) | 2026 (§16) | native files in corpus (88 one-change files, SketchUp Pro 2027; its saves of the 92 2017 models read equivalent) | written by Skpwright (every corpus file) and accepted by the SketchUp web app with no integrity warning, its download matching in content |

Notes: a file whose header strings are followed by a ZIP archive is read as
the 2026 container whatever its version string. Releases before 2017 were
checked against the full 92-file same-session save sets (outside the
repository, pinned by hash) as well as the committed checkpoint sets.
Writing to an earlier release drops what that release cannot hold and
reports each drop as a note. Any `Model` writes as any release 3 to 8 or
2013 to 2027. The web app, which itself saves `{27.0.0}` at revision 18,
opened the committed saves of 2021 to 2025 and the files written for
those releases with no error, and its downloads match the uploads in
content apart from what it changes on any re-save (spec §16.28). A
file's version string is `{A.B.C}`: `A` is the release and `B.C` the
saving build. In the stream container the build changes the layout of
no committed file (spec §2); in the 2026 container it decides which
records a file holds, and the model revision is the gate. Five more
kinds of real stream file read whole and copy byte for byte: a stream
body labeled 21, a build labeled 2020 without the layer-folder block,
an early build of release 7, a release 3 file with 8-bit strings and a
release 8 file with a 13-number attribute value. One file of each was
seen; none is committed, their hashes are in
[`corpus/builds.sha256`](corpus/builds.sha256), and the spec marks
their rules as candidates (§2, §10.5, §14.6).

- **Reading at scale.** Every 2017 corpus file but five has a 2026 twin (`section-plane-deactivated.skp`, `attr-nested.skp`, `component-glued.skp`, `print-scale.skp` and `watermark-times.skp` have none); each twin
  reads equivalent to its original (geometry, hierarchy, materials,
  layers, UVs, scenes, guides, document settings), and the COLLADA-oracle
  tests run on both containers. The 2026 reader is the faster and lighter
  of the two (a 122 MB production model: 1.2 s and 384 MB as a 60 MB 2026
  file, 2.2 s and 544 MB as the release 2017 original). The stream
  container's walk reads production-scale models well beyond the corpus
  (a 464 MB third-party house in 12 s and 2 GB; these are local models
  outside the repository, see `SKPWRIGHT_EXTERNAL_MODELS` in
  [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md)) with no desync; a process
  that cannot hold the model gets a named out-of-memory error instead of
  aborting.
- **Damaged records.** A damaged record is skipped and reported as a
  diagnostic; a record tag this reader does not know, at the top level or
  in an entity container, is reported rather than dropped.
- **Writing 2026-container files.** A file of any release 2021 to 2027
  round-trips byte for byte through the lossless `Document` (its DEFLATE
  streams re-encoded exactly). Any `Model` — read from either container
  or built by another program — writes with `Model::write` or
  `skpwright convert --to <year>` as a file of any release 2021 to
  2027, release 2027 unless another is named. SketchUp 2027 and the web
  app opened and re-saved the written files with matching content, and
  they read back equivalent. Writing to a release drops what its build does
  not hold and reports each drop as a note. A `Document` takes surgical
  edits (a color, a transform, a coordinate) that change one record and
  nothing else ([`docs/WRITING.md`](docs/WRITING.md)).
- **Writing stream-container files.** Every byte of a stream-container
  file is read as records and written back identical through a store map
  assigned anew, so any `Model` also writes as a file of any release 3 to
  2020 (`Model::write`, `skpwright convert --to <release>`) and reads
  back equivalent. Every written release up to 2017 was opened and
  re-saved by SketchUp Make 2017 without a dialog, with matching content,
  and the releases 2018 to 2020 by SketchUp 2027
  ([`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md), SketchUp acceptance). Writing to
  an earlier release drops what that release cannot hold and reports each
  drop as a note. A `Document` takes in-place edits byte for byte.
  What a written file carries, what it leaves behind and what is unknown
  is inventoried in [`docs/WRITING.md`](docs/WRITING.md).
- **Post-2017 features.** What the 2026 container holds beyond the
  2017 model (hatch patterns, layer folders and line styles, physically
  based materials, environments, ambient occlusion, a coordinate
  reference system, snaps and Solid Tools results, and the newer page
  settings) reads into `Model::features` and writes back, pinned by the
  one-change files of [`corpus/2027`](corpus/2027/) and specified in
  `docs/SKP_FORMAT.md` §16.17 to §16.26. Layer line styles are in saves
  from release 2021, layer folders and the newer page settings from
  2022, physically based materials from 2025, and the rest from 2027
  (§16.27). A file written for a release before a feature's first leaves
  the feature out with a note per kind, and so does a stream-container
  file, which holds none of it.
- **Values the model has no field for.** A file of releases 2021 to 2027
  read into a `Model` and written again keeps its material dictionaries,
  style descriptions, the previews of
  its materials and layers, and a set of smaller values, each for as
  long as the object it belongs to is unedited
  ([`docs/WRITING.md`](docs/WRITING.md), "Values carried from a read
  file").

**Caveats.** Every observed file of releases 3 to 6 and 2013 to 2016 was
written by SketchUp Make 2017 saving to that release; releases 7 and 8 have also been read from files SketchUp 7 and 8 themselves wrote, models outside the repository;
nothing written by SketchUp 3 to 6 themselves has been seen, so a few
layout details of those releases are marked candidate in the spec. Release
2017 has 96 authored minimal pairs, COLLADA oracles and production-scale
third-party models, and 2026 has a twin of every 2017 file but five plus a
production model; each other stream-container release has ten committed
files (eleven from 2018; the checkpoint set,
[`corpus/README.md`](corpus/README.md)),
a mutation test showing those files detect every per-release rule that
reading them or writing them back consults (`docs/DEVELOPMENT.md`), and
the releases before 2017 also a pinned 92-file same-session save set
checked when `SKPWRIGHT_YEARS_DIR` is set. The files of 2018 to 2020 were
written by SketchUp 2027 saving to that release. Releases 2021 to 2025
each have four to six saves by third parties, committed whole. Those
files have no COLLADA export or content dump and are outside
`verify.sh`: they are held by byte-for-byte reproduction, by rebuilding
each from its content at its own build, by a second mutation matrix over
the build table (`docs/DEVELOPMENT.md`), and by 267 more confirmed saves
pinned by hash and checked when `SKPWRIGHT_SAVES21_DIR` is set. No
committed file is of `{25.0.634}`, the build release 2025 is written as:
the committed 2025 files are of two earlier builds with the same rules.
Reading is the same code path within a container; the volume of evidence
behind each release is not equal.

## Repository layout

```
docs/       SKP_FORMAT.md (the spec) · SDK.md (using the SDK) · DEVELOPMENT.md
ksy/        skp.ksy — Kaitai Struct grammar (header + record catalog)
crates/     skpwright (core library) · skpwright-cli · skpwright-capi (C ABI)
corpus/     the evidence base: authored 2017 minimal pairs and their 2026
            twins, a checkpoint set for each other stream release (3 to
            8 and 2013–2016, 2018–2020), third-party saves of 2021–2025
            and the hash list of those not committed, one-change files
            saved by SketchUp 2027, ground-truth exports in model/, a
            full-scale third-party benchmark in both containers (see
            corpus/README.md)
tools/      Python analysis instruments and the frozen reference parser
scripts/    ci.sh (the CI pipeline), ci-local.sh (runs it on a clean copy),
            verify.sh
```

## License

GPL-3.0-only — see [`LICENSE`](LICENSE). Alternative commercial licensing
may be offered in the future; contributions are accepted under the terms
in [`CONTRIBUTING.md`](CONTRIBUTING.md), which keep that possible.

The brand assets in [`brand/`](brand/) (the logo, the mark and the
icons) are licensed separately under [CC BY 4.0](brand/LICENSE).

SketchUp is a trademark of Trimble Inc. This project is independent of
and unaffiliated with Trimble; it interoperates with the `.skp` format
based on clean-room analysis of files. Texture images embedded in the
corpus `.skp` files are third-party content outside the GPL grant, and
the files in `corpus/2021` to `corpus/2025` are their authors' work
under the licenses each directory's README lists — see
[`corpus/README.md`](corpus/README.md#licensing).
