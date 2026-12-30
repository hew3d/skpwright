# Development

How Skpwright was built, how its pieces fit together, and what is
deliberately parked. The format itself is specified in
[`SKP_FORMAT.md`](SKP_FORMAT.md); how to consume the SDK is in
[`SDK.md`](SDK.md).

## Method

The format was reverse engineered clean-room, with no Trimble SDK input,
from three kinds of evidence:

1. **Authored minimal pairs.** Files drawn from the origin along axes
   with typed exact dimensions, each isolating one feature against a
   named base file (see [`corpus/`](../corpus)). Known constants (e.g.
   1 m = 39.37007874015748") are searchable as f64 bit patterns, which
   turns "where is the coordinate?" into a deterministic query.
2. **SketchUp's own exports as ground truth.** The `.dae` export (in
   [`corpus/model/`](../corpus/model/)) of every geometry sample supplies exact coordinates, connectivity,
   material colors, and UVs to validate against. Where COLLADA is
   silent (scenes, guides, styles, document settings), a dump of the
   model's content scripted in SketchUp's Ruby console serves the same
   role. Both describe the model, not the file: the console drives
   SketchUp as the menus would, and nothing from the API's names or
   documentation is cited as evidence for a byte layout. A second set
   of dumps, one for every stream-container file up to 2017
   ([`corpus/truth/`](../corpus/truth/)), is the oracle for the public
   getters ("The content dumps" below).
3. **Public MFC `CArchive` knowledge.** The container is a standard MFC
   object stream; its tag protocol and string encodings are documented
   public behavior, which converted decoding from guessing into walking
   known conventions.

The features added after 2017 (`SKP_FORMAT.md` §16.17 to §16.26) were
decoded the same way, from files SketchUp 2027 saved. Each file adds one
feature, or changes one setting, in a fixed base model. SketchUp's Ruby
console is the instrument that makes the change, as the menus would; a
script says only which value was typed, and no name or constant of the
API is cited as evidence for a layout. The file is saved, its record tree
(`tools/skp26.py tree`) and archive entries are diffed against the base,
and the typed value (a name, a color, a number chosen to be unique) is
located in the changed bytes. A field that was authored once, with one
value, is marked **candidate**; a field is settled by a second file that
varies it alone (the `j-` and `k-` files of `corpus/2027`). Several
attempts left no trace in the saved file (a diffusion image, the open
group or component), and the specification records them as unknown
rather than as absent.

### Author a stream-container file with a console script

SketchUp Make 2017 is the one application here that saves the stream
container, and some content has no menu: nested attribute dictionaries
(`corpus/2017/attr-nested.skp`) are set from the Ruby console. Make 2017
runs on macOS and is driven through System Events (menus, dialogs, save
sheets), for which the terminal needs the Accessibility permission.

1. Copy the base file to a scratch directory and open the copy. Wait
   for the window titled `<name>.skp - SketchUp Make 2017`.
2. Open Window ▸ Ruby Console. The console is a floating window: raise
   it, set its text field to one line and press Return. Its output
   cannot be read from outside, so every script writes a log file.
3. Load the script by absolute path, then call it. The script checks
   that the active model is the scratch copy before it changes
   anything, because another document may be open.
4. File ▸ Save A Copy As…, with Go to Folder (Cmd-Shift-G) for the
   directory. Wait until the file stops growing.
5. Close the scratch document without saving, open the saved copy and
   have the script report what the model holds. Only this step shows
   what the file stored.
6. With the saved copy open, export the COLLADA file from the console.

The console creates a dictionary on a dictionary the way it creates one
on an object, and the model, a face and a material each take one. The
values a script sets are the file's known constants, as typed
dimensions are for geometry. A script is an instrument: nothing in it
is evidence for a byte.

Record bodies were decoded smallest-first (vertex → edge → face → solids
→ components → materials → UVs), each promoted into the spec only with a
corpus file and offsets as evidence. Three oracle tiers gate correctness:
by-construction values (typed dimensions), COLLADA equivalence, and a
full-scale third-party model.

Two practical lessons shaped the tooling: byte diffs only align for
same-length in-place edits (structural changes shift every later offset
and renumber the object map), and MFC streams have no record framing —
"skip an unknown record" is impossible without per-class knowledge, so
continue-past-unknown parsing has to be architected, not patched in.

## Architecture

- **`tools/` (Python, stdlib-only)** — the reverse-engineering
  instruments, kept as the frozen differential oracle:
  - `skptool.py` — byte-level analysis CLI (`id | classes | walk |
    classdelta | diff | window | strings16`).
  - `carchive.py` / `skpwalk.py` / `skpparse.py` — the frozen reference
    parser lineage; `tests/oracle.json` captures its output and the Rust
    parser must reproduce it.
  - `contwalk.py` — the living prototype of the continuous walk; new
    structures are usually decoded here first, then ported to Rust.
  - `extract_images.py`, `validate.py`, `ksy_validate.py`,
    `walk_validate.py` — extraction and validation harnesses.
  - `saves_facts.py`, `build_table.py` — measure what each build of 2021
    to 2027 writes from a local collection of saves, pin the confirmed
    ones, and write the table the conformance check holds written files
    to (see "The saves of 2021 to 2025").
  - `skp26_dump.py` — one fact per line about a 2021-and-later save
    (members, meta records, history, style items, watermark lists,
    material dictionaries), for diffing one file against another.
- **`ksy/skp.ksy`** — the Kaitai Struct grammar: the deterministic header
  and the formal record-type catalog. The entity stream itself is a
  stateful object graph (running map indexes, lazily defined classes)
  outside Kaitai's declarative model, so the grammar documents types
  while the hand-written walker does the decode.
- **`crates/skpwright`** — the reference implementation. Key seams:
  - `carchive.rs` — the MFC tag protocol, one shared store map, big-tag
    escapes, escalated strings.
  - `archive_read.rs`, `archive_settings.rs`, `zip.rs` — the 2026 container: the ZIP
    reader and the tagged record tree; the path every file of releases
    2021 to 2027 takes. The reader has no branch on the revision or the
    build: a record a build does not write is read as absent.
  - `features.rs`, `archive_read_features.rs`, `archive_build_features.rs` — the post-2017 features:
    the `Features` types, the reader that fills them from the record tree
    and the archive's XML entries, and the writer that puts them back
    (`docs/WRITING.md`).
  - `stream_ar.rs`, `stream_file.rs`, `stream_read.rs` — the stream container: the
    symmetric codec, the grammar of the whole file, and the reader that
    builds the model from it; the path for every file of releases 3 to
    8 and 2013 to 2020, and the one the writer writes by for them.
    `release.rs` holds the release-dependent predicates and the version
    maps (`SKP_FORMAT.md` §14).
  - `walk2.rs` — the continuous single-archive walk with deterministic
    slot-base calibration; serves a file of a release the grammar holds
    when the grammar refuses it (one holding a structure that is not
    decoded).
  - `walk.rs` / `resolve.rs` — the byte-scan fallback's run-based walk and modal-base
    back-reference voting; frozen, serves a stream-container file the
    grammar refuses and the continuous walk cannot read (a damaged file,
    or one of a version the grammar does not hold).
  - `entity.rs` — per-class body readers in a `(class, schema range)`
    registry with three tiers: Full (complete reader), Skip (exact
    extent), Resync (scan forward, loudly). Unexpected schema numbers
    downgrade instead of running a mismatched reader.
  - `extract.rs` — signature-based scanners for pre-model content the
    walk never meets (materials, scenes, options dictionaries).
  - `mesh.rs` / `model.rs` — mesh materialization (ring chaining,
    plane-oriented winding, UV transforms) and model assembly with JSON
    writers.
  - `archive_doc.rs`, `archive_tree.rs`, `deflate.rs`, `zip.rs` (writer half) — the
    lossless 2026 document: the owned record tree, the zlib-exact DEFLATE
    encoder and the archive writer (`docs/WRITING.md`).
  - `archive_build.rs`, `archive_xml.rs`, `archive_edit.rs` — authoring a 2026 document
    from a `Model`, the material/style documents and thumbnails it
    needs, and the surgical setters.
  - `builds.rs` — the build table: one row per build of 2021 to 2027
    (label, revision, desktop or web line) with the records, meta
    values, history entry and style items that build writes
    (`SKP_FORMAT.md` §16.27). The writer writes a release as its row.
  - Diagnostics are load-bearing: anomalies are recorded, never silent,
    and "zero desync diagnostics on every 2017 corpus file" is a standing
    regression test.
- **`crates/skpwright-cli`**, **`crates/skpwright-capi`** — thin
  consumers of the core (see `SDK.md`).

### The unstable tier

The core crate has a feature, `unstable`, off by default. With it the
module `skpwright::unstable` exists and holds the items exempt from the
stability promise (the container-level documents, the build and
revision tables, the record and layout inspectors, the mutation hooks);
the methods of `Release` and `Model` that belong to it are `pub(crate)`
without it (`unstable_pub!` in `macros.rs`). The feature `mutation`
implies it. The core's own tests and examples name those items, so
`cargo test -p skpwright` without the feature fails to compile on
purpose: add `--features unstable`. Workspace-wide commands need
nothing, because the command-line tool depends on the core with the
feature. `crates/skpwright-api-tests` depends on the core with default
features only and proves the stable tier.

## Provenance conventions in source comments

- `§4x`-style anchors cite format facts; they resolve via
  `SKP_FORMAT.md` Appendix B.
- `Phase N.M` labels cite the development plan that drove the work,
  summarized below. They mark why a test or seam exists; the numbering is
  historical.

| phase | delivered |
|---|---|
| 0 | Architecture: version/container context, the `(class, schema)` reader registry, tiered read outcomes, recorded diagnostics, MFC string escalation, removal of all default-template assumptions |
| 1 | Structural segmentation: entity-list count framing, the definition-list prelude, structural list discovery replacing cluster heuristics |
| 2 | Class-body coverage: dimensions, text, fonts, section planes, construction points, images; the class-tier checklist |
| 3 | Semantics: concrete mesh API, face→material linkage, scene hierarchy with composed transforms, per-entity hidden/layer flags, texture bytes |
| 4 | UVs: the `CFaceTextureCoords` body, pin lists, and the projective UV formula |
| 5 | Hardening: persistent-id bitmask, big-tag escapes, version degradation for releases 3 to 8, stress-scale walks |
| 6 | The single-archive model: the continuous walk, whole-model COLLADA equivalence, the third-party benchmark, and the C ABI mesh surface |
| 7 | Writing: the lossless 2026 document, the zlib-exact encoder, authoring from a `Model`, surgical edits, SketchUp acceptance |
| 8 | Writing 2017: the whole-file grammar on a symmetric codec, its byte-identical round trip, authoring from a `Model` |
| 9 | Releases 2018 to 2020 in the same grammar, and the features of the 2026 container added after 2017 (`Model::features`) |
| 10 | Releases 2021 to 2025: third-party saves in the corpus, the build table and the writer that follows it, the conformance and rebuild checks |

## Acceptance state

The current test suite is the acceptance record
(`cargo test --workspace --release --exclude skpwright-api-tests`,
`cargo test --release -p skpwright-api-tests` + `scripts/verify.sh`):

- Every 2017-era corpus file reads whole by the grammar, and reads the
  same by the continuous walk with zero desync diagnostics; the byte-scan
  fallback serves only a file the grammar refuses and the continuous
  walk cannot read.
- `house.skp` ≡ `house.dae` in world space (vertices, face rings,
  materials, UVs, node tree); `house-plus.skp` ≡ `house.skp` with its
  annotations surfacing as data only.
- The third-party benchmark: 41,725 world vertices and 26,918 face rings
  match the model's COLLADA export exactly in both directions, with all
  7,649 textured faces' UVs reproduced.
- The class catalog in the spec is machine-checked against the
  format's own `CVersionMap` inventory.
- Every remaining unknown byte range is cataloged in `SKP_FORMAT.md`
  §15.
- The public getters give what SketchUp Make 2017 reports for each of
  the 313 stream-container files of releases 3 to 2017 that have a
  content dump, value by value, and for 217 conversions of those files
  against the dump of the original. `read_truth_coverage.txt` names
  what is compared and what is not, and seven mismatches are held as
  named candidates ("The content dumps").
- Every corpus file of every release reproduces byte for byte through
  the whole-file grammar, the checkpoint sets of 2018, 2019 and 2020
  included, and every corpus model of either container writes as a 2026
  file and as a file of each release from 3 to 2020 that reads back
  equivalent.
- The files of `corpus/2027` read as authored,
  `Document::parse(b)?.to_bytes()? == b` for each, and each model writes to a file that reads back to an
  equal `Features` (`crates/skpwright/tests/post2017_hatch.rs`,
  `post2017_layers_render.rs`, `post2017_pbr_env.rs`,
  `post2017_pages_misc.rs`). Single-option files not in the corpus are
  read from an authoring folder when it exists.
- Every 2026-container file reads with its model revision, a revision
  above 18 as 18 with a diagnostic (SketchUp 2027 desktop refuses a hand-edited one; no real file exists), and a model writes by content
  (revision 17, or 18 for what only 18 holds), at the revision asked
  for, 17 leaving out what only 18 holds, or as the release asked for
  (`crates/skpwright/tests/revision_archive.rs`, spec §16.27).
- Every committed save of 2021 to 2025 reads with no diagnostic and no
  unknown record, verifies, and reproduces byte for byte through a
  repack and through a rewrite of its record tree
  (`tests/saves_committed.rs`).
- Each committed save of 2021 to 2025, rebuilt from its model at its own
  row of the build table and at every row with identical rules,
  conforms to the row, reads back to the content it was written from
  and keeps the rule values it started with. A file written for each
  release 2021 to 2027 from the 2017 corpus models conforms to its row
  (`tests/rebuild_years.rs`, `tests/conformance_self.rs`).
- The second mutation matrix shows the committed saves tell every value
  of the build table from a wrong one, apart from the cells the test
  lists by name (`tests/mutation_builds.rs`, below).
- Five real stream files outside the corpus, pinned by hash, read whole
  by the grammar and repack byte for byte when `SKPWRIGHT_BUILDS_DIR`
  is set: a stream build labeled 21, a build labeled 2020 without the
  group block, an early build of release 7, a release 3 file with 8-bit
  strings and a release 8 file with attribute value type `0x14`. No
  committed file holds their structures; synthetic files hold the rules
  in the default test run ("The five stream files pinned by hash").
- SketchUp acceptance of written releases: for each release from 3 to
  8 and 2013 to 2016, corpus models converted with `skpwright convert
  --to <release>` were opened in SketchUp Make 2017 (driven through the
  accessibility API, as `docs/WRITING.md` describes for release 2017),
  saved as a copy, and closed: every file opened without a dialog, every
  copy passes `skpwright verify`, and SketchUp's content dump of each
  opened model (entity counts by type, vertices, materials, layers,
  definitions, scenes) matched the dump of the 2017 original. Coverage:
  every corpus model for releases 3 and 2013 to 2016 and the 2017
  control; for releases 4 to 8 the five-model smoke set (`box`,
  `layers`, `instance-scaled`, `annotation-order`, `match-photo`) plus
  `dimension` and `dimension-radius-arc`. The saved copies and dumps are
  kept outside the repository with the pinned save sets.
- SketchUp 2027 acceptance of releases 2018, 2019 and 2020 and of the
  post-2017 features: models written by `skpwright convert --to <release>`
  and files authored with `Model::features` were opened in SketchUp 2027
  and re-saved, and the re-save matched the written file in content apart
  from the thumbnails SketchUp regenerates. The checkpoint sets of
  `corpus/2018` to `corpus/2020` were written by SketchUp 2027 itself
  (`corpus/README.md`).
- SketchUp web app acceptance of releases 2021 to 2025: the committed
  saves, a file written for each release with `skpwright convert --to
  <year>` and a committed save of each rebuilt at its own row were opened
  from the device, with no error, and downloaded as SKP. The app saves
  `{27.0.0}` at revision 18; each download matched its upload in content
  apart from what the app changes on a re-save of an untouched save too
  (`SKP_FORMAT.md` §16.28).
- SketchUp web app acceptance of the per-row output and the carried
  values (`docs/WRITING.md`): `box.skp` and `house.skp` written for 2026
  and 2027, a committed save of each release 2021 to 2025 and
  `theater-2026.skp` rebuilt at their own rows, files written with
  material and layer previews, an edited file with one thumbnail and a
  file with none, each with its integrity word computed, and rebuilds
  with nested dictionaries and watermarks. Every file opened with no
  error or integrity warning. The downloads of the rebuilds matched
  their controls in content and kept the material dictionaries, style
  descriptions, previews and nested dictionaries. The download of a
  written 2017 model differs from the download of the 2017 file itself
  by an empty `SU_DefinitionSet` dictionary on each definition, which
  the app adds when it converts a stream file. Nested dictionaries
  written from the model went through as three files made from
  `corpus/2017/attr-nested.skp`: written for 2027, that file written
  back as 2017, and `corpus/2027/attr-nested.skp` with `a` of each
  `outer` changed from 1 to 7. Each opened with no error or integrity
  warning, and each download holds every level (`outer` > `inner` >
  `leaf` on the model, `outer` > `inner` on the face and the material),
  the third with 7 in all three. The environment of
  `corpus/2027/g-env.skp` is kept in the download; the app has no
  environment panel, so it was not checked on screen. The app writes the
  option sets in its own order and drops an empty `PrintOptions`, from
  an original save too, so the order written is not something this
  check shows.
- SketchUp web app check of a GIF texture under a `.gif` entry: a 2027
  conversion of one stream file outside the corpus was opened from the
  device, with no alert and no integrity warning, and the texture showed
  in the Materials panel. No face was inspected. The download stores the
  same bytes under `.jpg` (`SKP_FORMAT.md` §8.2).

A third-party file is added to the corpus only under MIT, Apache-2.0,
BSD-2-Clause, BSD-3-Clause, CC0-1.0, CC-BY-4.0 or GPL-3.0, whole and
unmodified, with its notice. A file under any other terms (share-alike,
non-commercial, no-derivatives, GPL-2.0, or no license stated) is pinned
by hash only and never committed.

Beyond the corpus, `crates/skpwright/tests/external_models.rs` is an
opt-in check against production-scale third-party `.skp` files that
cannot be redistributed and are never added to the repository or
corpus. Point `SKPWRIGHT_EXTERNAL_MODELS` at a local directory of them:

```sh
SKPWRIGHT_EXTERNAL_MODELS=/path/to/models cargo test --release -p skpwright --features unstable --test external_models -- --nocapture
```

The test reads every file under the directory whose name ends `.skp`,
except names ending `~.skp`, once each, and gives each one outcome:

| outcome | condition | the run |
|---|---|---|
| not SketchUp | no container is detected, `Model::parse` returns an error, and the file does not begin with the `SketchUp Model` string record | accepts it |
| refused | a container is detected and `verify` returns an error, or no container is detected in a file that begins with the `SketchUp Model` string record | fails unless the file is on the exceptions list |
| read | `verify` passes; a stream file reads whole by the grammar with no desync, some definition or geometry, a camera, and an edge or an arc on every radial dimension; an archive file parses with some definition or geometry | accepts it |
| failure | a panic, a read of more than 120 seconds, or a file whose `verify` passes and that misses a condition of *read* | fails |

The run also fails when fewer than 20 files read, so a wrong directory
cannot pass. It examines every file before it fails, then prints the
count of each outcome and each failing file with its SHA-256, path and
message. That output is local and shows paths; anything committed gives
the hash.

`crates/skpwright/tests/external_exceptions.txt` lists the files that
must be refused: one SHA-256 per line, no names, after comment lines
starting `#`. A refused file that is not listed fails the run, which is
how a regression in the reader shows. A listed file whose `verify`
passes fails it too, so the list cannot go stale. A listed file that is
not in the directory is ignored.

Files over 100 MiB are skipped and counted unless
`SKPWRIGHT_EXTERNAL_LARGE=1`. With `SKPWRIGHT_EXTERNAL_MODELS` unset
(the default) the run is skipped and the test passes.

The releases before 2017 (3 to 8 and 2013 to
2016) have a second opt-in check, `crates/skpwright/tests/years.rs`. The
committed checkpoint sets (`corpus/3` … `corpus/8`, `corpus/2013` …
`corpus/2016`) are always read against `corpus/2017`;
`SKPWRIGHT_YEARS_DIR` adds the full same-session sets —

```sh
SKPWRIGHT_YEARS_DIR=/path/to/years cargo test --workspace --release --test years
```

— a list of evidence roots (separated as `PATH` is), each holding both
a `saves` and a `v8run` directory, each directory a release or baseline
holding one `.skp` per model of `corpus/2017` but `attr-nested.skp`
(92 files):

```
years/saves/2013 … 2016     the releases 2013 to 2016
years/saves/2017, 2017b     the 2017 baselines
years/v8run/3 … 8           releases 3 to 8
years/v8run/2013            their baseline, saved in the same session
```

The named directory is the root (`years`), or `saves` or `v8run`
inside it, whose parent is taken; a root without both directories fails. Every
file in a release directory must read whole by the grammar, reproduce
byte for byte, and read to the model of its baseline, with what the
release cannot hold set aside (`SKP_FORMAT.md` §14); the baseline of
`saves` is its 2017 save, that of `v8run` its 2013 save (the baseline
is the newest release the directory holds when it has no 2017 set).
The same files check the writer: each model written as each release
must verify and read back. Unset, only the checkpoint sets run. Every
manifest entry of `corpus/years-run.sha256` (`python3 -I
tools/years_manifest.py write|check <years-run>`) must be on disk under
the root with its hash, and no other `.skp` (any case of the extension;
symbolic links are skipped) may be under its `saves` or `v8run`, which
pins the external evidence without committing its bytes: a changed
file, an unlisted file, or a listed file or directory that is missing
fails the test naming it.

The writer has the same kind of check on `SKPWRIGHT_WRITE_MODELS`, a
list of directories (separated as `PATH` is), each searched one level
deep: every 2017 file there must reproduce byte for byte through the
whole-file grammar, a file with an undecoded structure being named and
counted, and every model must write as a 2017 file that passes the
grammar and reads back. `SKPWRIGHT_WRITE_MAX_BYTES` bounds the size of
the files read. `SKPWRIGHT_VARIANTS_DIR` writes the files of the
SketchUp acceptance procedure (`docs/WRITING.md`) into a directory,
and `SKPWRIGHT_RESAVE17_PAIRS` compares SketchUp Make 2017's saves with
the files they were saved from.

## The saves of 2021 to 2025

Releases 2021 to 2025 are measured from saves by third parties. Only a
**confirmed save** is
evidence for what a release writes (`SKP_FORMAT.md` §16 defines it: a
header label alone can be copied by any tool). 25 confirmed saves under
an admitted license are committed in `corpus/2021` to `corpus/2025`.
The 267 others are pinned in `corpus/saves-2021-2025.sha256`, one
SHA-256 per line and no file name. `crates/skpwright/tests/saves21.rs`
reads them when `SKPWRIGHT_SAVES21_DIR` names the root of the
collection they were measured in, finding each by its hash in the
collection's `MANIFEST.tsv` (its columns are given under "The five
stream files pinned by hash"):

```sh
SKPWRIGHT_SAVES21_DIR=/path/to/collection cargo test --release -p skpwright --features unstable --test saves21
```

Each listed file must be there with its hash, verify, reproduce byte for
byte and read with no unknown record; a missing or changed file fails
the test, which gives its hash, and files the list does not hold are
ignored. Unset,
the test passes without running. The 92 confirmed saves of 2026 behind
the counts of the release 26 rows are pinned the same way in
`corpus/saves-2026.sha256` and read from the same collection:

```sh
SKPWRIGHT_SAVES21_DIR=/path/to/collection cargo test --release -p skpwright --features unstable --test saves26
```

It counts by build what the saves hold (the face bit `0x40`, meta
`0x70`, `0x76` and `0x77`, section `0x0213`, style items 8101 and 8104,
the option sets in file order) and compares the counts with those the
spec states (§16.27). A spec claim cites committed files and
offsets. A count over the pinned saves is written as "N of 267 confirmed
saves outside the corpus"; a pinned file is never named, and the saved
path a third-party file stores is never quoted.

The measurement is repeatable from a collection:

```sh
cargo build --release -p skpwright --features unstable --example facts
python3 -I tools/saves_facts.py COLLECTION target/release/examples/facts OUT [--list corpus/saves-2021-2025.sha256]
python3 -I tools/saves_facts.py corpus target/release/examples/facts OUTC
python3 -I tools/build_table.py OUT/tables.json OUTC/tables.json crates/skpwright/tests/common/build_table.rs
```

Those four commands regenerate the build table and are run again after a
change to either tool or to the collection; the generated file is never
edited by hand. `build_table.py` formats it with `rustfmt`, or with the
binary `$RUSTFMT` names.

`saves_facts.py` classifies every file, tabulates each rule by build and
writes the pinned list; `build_table.py` writes the table the
conformance check (`tests/common/conformance.rs`) holds written files
to. That table and the writer's (`builds.rs`) are kept apart on purpose:
neither is derived from the other, so a wrong row in one fails against
the other.

A written file **conforms** to a row when it reads back to the content
it was written from apart from noted drops; every rule has the row's
value; it holds no (parent, tag) pair that no confirmed save holds, and
none whose rule is off at the row; its header bytes, meta tag order and
history entry shape are the row's; its XML names and style items are
within the row's sets; its archive members are in the saves' order; and
`verify` passes. Byte equality with a save is not the standard: a
rebuilt file renumbers ids and reorders entities. The third-party files
have no COLLADA export or content dump, and `scripts/verify.sh` does not
cover them.

Two examples serve the same checks by hand: `cargo run --release -p
skpwright --features unstable --example rebuild -- IN OUT` writes a file anew from its model
at its own row and prints the notes, and `--example compare --
[--saved] [--list] ORIGINAL OTHER` compares two files by content.
`--list` prints every difference instead of stopping at the first, and
exits 1 when there is one.

Between two archive files `compare` checks every display setting, the
contents of `features`, the selected scene, the flat attributes, the
fonts, the archive's images, the layer and material links and the save
history. It leaves out the session count, the revision and the version,
which are the target's, the carried values, and the thumbnails and
previews, which the application regenerates. Between a stream file and
an archive file it compares what it always did, and the flat attributes
less what SketchUp's conversion changes: the area and volume keys it
adds and the engineering length format.

`--saved` is for a SketchUp save of `ORIGINAL` and leaves out what
SketchUp changes on every save: the app's own `watermarks/SketchUp.png`,
`LengthSnapLength` in the flat attributes, and the history
entry the save appended. For the history it drops the last entry of each
file, then the last entry of the longer one when the lengths differ by
one, and compares the rest. Across the two containers `--saved` compares
what it always did.

`tools/skp26_dump.py FILE` prints one archive file's entries in order,
its meta records, its history entries with their numbers and, per style
document, the items with their types and the watermark list.
`tests/common/build_table.rs` is generated by `tools/build_table.py`
from a collection of saves and is never edited by hand.

## The five stream files pinned by hash

Five real stream files hold structures no committed file holds: three
builds whose layout is not their release's, a release 3 file with 8-bit
strings, and a release 8 file with attribute value type `0x14`
(`SKP_FORMAT.md` §2, §10.5, §14.6). None is committed.
`corpus/builds.sha256` pins them, one `<sha256>  <tag>` line per file:

| tag | witnesses |
|---|---|
| `stream-21` | a stream body labeled 21, its group blocks ending in six zero bytes |
| `no-layer-group` | a build labeled 2020 with no `CLayerGroup` in its map and no group block |
| `early-7` | the early build of release 7: 179 bytes of display settings, no final byte |
| `ansi-3` | the 8-bit string form, and release 3's missing active-layer pointer |
| `attribute-transform` | attribute value type `0x14` |

The list holds no file name. The tests find each file by its hash in
the manifest of the collection it was measured in, `MANIFEST.tsv` at
the collection's root: tab-separated, the path under the root in the
first column and the SHA-256 in the sixth. They run when
`SKPWRIGHT_BUILDS_DIR` names that root:

```sh
SKPWRIGHT_BUILDS_DIR=/path/to/collection cargo test --release -p skpwright --features unstable --test builds_pinned
SKPWRIGHT_BUILDS_DIR=/path/to/collection cargo test --release -p skpwright --features unstable --lib builds_tests
```

`tests/builds_pinned.rs` requires each file to be there with its hash,
to read whole by the grammar with no desync, to repack to its own bytes
and to show its rule in the bytes or the model. The unit test
`the_pinned_files_hold_the_state_their_rules_describe`
(`src/stream_file/builds_tests.rs`) checks what only the grammar's own
structures show: the 8-bit flag, the space with an empty layer list and
no pointer, the 179-byte block. Unset, both pass without running; the
check that the list names each tag once always runs.

Without the collection, the rules are held by synthetic files. The
other tests of `builds_tests.rs` take a committed file and change it
into the structure: a map entry patched or removed, a group block cut
or lengthened, the display settings shortened, a definition's layer
list emptied, the file written again with 8-bit strings. The grammar
must read and reproduce the result, and refuse a group block or a
display-settings length that the map does not announce.
`tests/transform_value.rs` writes a model that holds a
`Value::Transform` as releases 8 and 2017 and reads it back equal, and
checks that a write below release 8 or to the 2026 container leaves
out exactly the transforms.

A spec claim about these files is a candidate with a count ("1 of 7,948
stream files outside the corpus"). A pinned file is never named, and
positions are given relative to a structure.

## Finding fields the readers do not decode

A completeness sweep with a SketchUp that can set properties from a script
(an instrument; no API is evidence): from one saved base model, make a
copy per property, change that one property, save it, and compare the
typed model (`cargo run --release -p skpwright --features unstable --example modeldump <file>` prints the
whole `Model` with `Debug`) of the copy with the base's, a second save of
the base subtracting what a save changes by itself (thumbnails, GUIDs).
A copy whose file changed but whose typed model did not names a field not
yet decoded. The same copies saved for 2018, 2019 and 2020 and compared
the same way show which fields the stream container stores. The sweeps
that found the post-2017 fields covered every key of the rendering
options, the shadow settings, the units and page options, a property or
two of every entity type, an attribute dictionary on every kind of
owner, and the per-page rendering and shadow settings.

`SKPWRIGHT_POST2017_DIR` (SketchUp 2027's 2018, 2019 and 2020 saves of the
2017 models, `tests/years.rs`) and `SKPWRIGHT_TWINS27_DIR`
(its 2026-container saves of the same models, `tests/twins27.rs`) name
local evidence that is not committed.

## The content dumps

`corpus/truth` holds what SketchUp Make 2017 reports about each
stream-container corpus file of releases 3 to 2017, the one-change
pairs it saved and `theater-2017`: 313 dumps, one gzipped JSON file
each. [`corpus/truth/README.md`](../corpus/truth/README.md) describes
them, and the docstring of `tools/truth_check.py` is their format.
`python3 tools/truth_check.py corpus/truth` checks the set and needs no
build.

`cargo test --release -p skpwright --test read_truth` compares the
dumps with the stable public API. One table (`tests/read_truth/`, a
module per group of kinds) has a row per dump key: the getter, how the
two values are compared, and the first release that stores the field.
The default comparison is equality of bits. A row that allows a
difference says why, with the largest difference measured over all
dumps.

A mismatch ends in one of these, and none is passed over:

| outcome | where it is recorded |
|---|---|
| the reader was wrong | fixed, with a test of its own |
| SketchUp changes the content on open | `REPAIRED`, with the `FindingKind` that `validate` gives for it |
| SketchUp works the value out or assigns it on open | a rule on the row, with the reason |
| the file's release does not store the field | the first release on the row |
| seen exactly, on too few objects to prove a rule | `CANDIDATES`, with its count and the file that would settle it |
| not explained | `UNEXPLAINED`, which is empty |

`REPAIRED` is empty too. Three lists beside the table keep the result
readable:

- `crates/skpwright/tests/read_truth_coverage.txt`: one line per
  public getter or field, `checked <kind>.<key>` or `unchecked
  <reason>`. A table row without a line fails the test, and so does a
  `checked` line that never compared a value in a full run.
- `crates/skpwright/tests/read_truth_gaps.txt`: the dump keys no getter
  gives. A dump key that is in neither the table nor this file fails
  the test. `docs/UNDECODED.md` prints the file as its second section.
- `CONVERTED` (`tests/read_truth/conversions.rs`): what a conversion to
  another release or container is known to change, by key, with the
  reason.

To add a getter to the check, add a row to the module of its kind and
change its coverage line to `checked`. A dump for a new file is made
by the console script that made the others, which is not in this
repository; the checker's docstring is the contract a script must
meet. The output is gzipped as the README says and the checker run. A
change to what the script writes raises its number and means every
dump is made again.

## The census

The census compares a file with what Skpwright writes back from it,
leaf by leaf. A leaf is a path, the entity that owns the value, and a
number, a string, a list of entity ids or the length and hash of bytes.
A stream file is walked from the grammar; an archive file from the
record trees of `model.dat` and `meta/meta.dat` and from its XML
entries. Each file is written at its own release, an archive file at
its own build row.

`cargo test --release -p skpwright --features unstable --test census_corpus`
runs it over every `.skp` under `corpus/`. A difference fails the test
unless it is identity (a GUID, a save time), rounding on a path that
`ROUNDING` lists (none; an entry takes a design ruling),
counted by a note of the write, or listed by name in `ALLOWED`
(`tests/common/census.rs`). `ALLOWED` holds edited probes and saves
that SketchUp itself refuses.

A named difference is one the census passes because a table in
`tests/common/census.rs` names its path and gives the reason. There are
four kinds. Identity is a value that belongs to the save and not to the
model: a GUID, a version label, a thumbnail added where the file held
none, and in the save history what the write sets there. The source's
last history entry decides that: where it names the writing application
its time alone may change, and where it names another one entry of the
application's own may be added. Every other entry is compared whole.
Rounding is an f64 within `ROUNDING` of the source. Order is a list
whose order the format does not fix (`ORDER_FREE`). Spelling is two
encodings of one value: a full circle's end angle of 2π or one with the
same bits as its start, a watermark list that is empty or holds only the
model marker, an empty `PrintOptions` set. An order or spelling entry is
added only with proof that both sides decode to equal values. Two f64
are equal when their bits are. Every difference that is not named and
not counted by a note is a loss, and nothing excuses a loss: `ALLOWED`
names no file outside the corpus, and the exceptions list below cannot
hold one. A value the reader reports lost is no exception: where the
written file holds another, it is a loss.

An object with no persistent id is compared under a stand-in, a hash cut
to a small range, so two objects can be given one number. The number
alone never pairs two objects: they pair by whole content (their own
leaves, what they hold and what refers to them), then by the leaf that
refers to them, and definitions and their own layers by name and content,
not by the order they are written in. A build with no row is a label and,
where the label also names a build with one, a revision
(`UNLISTED_BUILDS`).

`cargo run --release -p skpwright --features unstable --example census -- [--via] [--summary] PATH...`
prints the comparison for any file or directory: one line per
difference, then an aggregate by class, path and kind, then the kinds
of the notes the writes returned. `--via` first writes each file
through the other container and reads it again. That mode reports and
is not a test. To check one file alone, run the example on it;
`--summary` prints the aggregate, the notes and the number of files of
each outcome.

### The census over a directory

A collection of files that cannot be committed is checked by an opt-in
test. Build the example, then name the root of the collection:

```sh
cargo build --release -p skpwright --features unstable --example census
SKPWRIGHT_CENSUS_DIR=<root> cargo test --release -p skpwright --features unstable --test census_collection
```

The test runs the example once for every `.skp` under the root, one
file per process, so that one large file cannot take the run down.
Unset, it passes without running. On Linux with `systemd-run` each
process runs under a memory limit and a time limit. Without
`systemd-run` only the time limit applies, and the test says so.

| variable | default | what it sets |
|---|---|---|
| `SKPWRIGHT_CENSUS_BIN` | `target/release/examples/census` | the example to run |
| `SKPWRIGHT_CENSUS_MEMORY` | `8G` | the memory limit of one process |
| `SKPWRIGHT_CENSUS_TIMEOUT` | 1200 | the time limit of one process, in seconds |
| `SKPWRIGHT_CENSUS_SCRATCH` | the system's temporary directory | where a process keeps its leaves while it compares. Not a tmpfs: its pages count against the memory limit |
| `SKPWRIGHT_CENSUS_JOBS` | 1 | processes at once. Each may use the whole memory limit |
| `SKPWRIGHT_CENSUS_TRACE` | unset | set, the example prints the memory used after each pass |

Each file ends in one of eight outcomes, and the test prints the total of
each: compared with no loss, loss, read in part, compared with named
differences, read whole and not written, not SketchUp, refused, over the
limit. A file read in part is compared like any other, and a loss in it
is a loss. The test fails on a loss, and passes a file that compares
with no loss or is not SketchUp. A file with one of the other five
outcomes fails unless `crates/skpwright/tests/census_exceptions.txt`
lists its SHA-256 with that outcome. A line is the hash, the outcome
(`in-part`, `named`, `not-written`, `refused` or `over-limit`) and the
reason. A listed file that ends in another outcome fails too, so a line
is removed when its file compares, or when a write of it starts to
succeed. For a failing file the test prints the hash and the first five
loss lines, never a name.

`crates/skpwright/tests/census_differences.txt` lists the differences
excused in an `in-part` or a `named` file: the file's hash, then each
difference with its kind, its number and its leaf path. The number of a
`shortened` list is the number of ids it lost. Any other difference in
the file is a loss. So is a listed path that no longer differs, or that
differs by another number.

`corpus/real-files.sha256` pins 44 files of such a collection, each the
witness of one rule (spec §18). With the same `SKPWRIGHT_CENSUS_DIR`,
which must then hold a `MANIFEST.tsv` that maps hashes to paths,
`cargo test --release -p skpwright --features unstable --test real_files`
finds each by its hash, writes it back at its own release and checks
the value its line is about before and after.

`census -- catalogue PATH...` prints the tables of
`archive_catalogue.rs`: every (parent, tag) pair of `model.dat` and
`meta/meta.dat`, and every entry-name pattern, that an archive file
under the paths holds or that the writer writes from one at any build
row. The reader carries or reports whatever lies outside them
(`docs/WRITING.md`, "Values carried from a read file"), and a test
fails when a committed file does. After adding corpus files, paste the
command's output over the tables and keep the pair (0x7158, 0x2135) of
`MODEL_PAIRS`: it is added by hand, because no committed file holds the
inline scene preview.

What is carried or dropped without being understood is listed in
`docs/UNDECODED.md`, counted over `corpus/`. It is generated, and a test
compares it with what the command prints:
`cargo run --release -p skpwright --features unstable --example census -- undecoded >docs/UNDECODED.md`.
`skpwright verify --undecoded <file>` prints the rows of one file.

## The mutation test

The checkpoint sets must be enough to tell every release rule from a
wrong one. `tests/mutation.rs` checks it:

```sh
cargo test --release -p skpwright --features mutation --test mutation -- --nocapture
```

Each layout predicate of `Release` (`crates/skpwright/src/release.rs`,
one per measured difference of `SKP_FORMAT.md` §14) is a `Rule`. A
cell is a rule at one release other than 2017 (3 to 8, 2013 to 2016 and
2018 to 2020); the test makes one cell wrong at a time: a presence
negated, a length or range end one byte longer, the display-settings parts of release 5 in place of those of
6 and later (release 6's before). The cargo feature `mutation` holds
the hooks: `skpwright::unstable::mutation::set_mutation` picks the cell, and every
rule records the cells it is asked at (`consulted`,
`reset_consulted`). Without the feature each rule ends in an identity
call that compiles away, and nothing else changes.

A pass under the right rules handles every committed file of releases
3 to 8, 2013 to 2016 and 2018 to 2020: `verify` (the grammar reads the file and
writes it back to the same bytes) and the model read whole; the cells
this asks are the reachable ones, and reachability is measured, never
listed. The pass then writes the model back as its release and as 2017,
and writes each file's `corpus/2017` twin as the release, as
`tests/years.rs` does with every 2017 model; the cells only those ask
are unreachable by layout. A cell is killed when, with it wrong, some
file of its release is refused or rewritten to other bytes (`grammar`);
reads to a model not equivalent to the one the right rules give, which
`tests/years.rs` holds to the 2017 twin (`model`); writes back with
notes or to a model that differs (`write-back`); or its twin writes
down to another model (`twin`). The test tags each kill with the
criterion. A twin's downgrade notes (`twin-notes`) come from the same
predicates they are compared against, so a cell killed by them alone is
not counted; it is printed apart. The comparisons run under the right
rules, so a kill is always the library's handling of a committed file.
Every reachable cell must be killed by another criterion; the test
prints how many files kill each cell, and which cells only one file
kills. It takes about 45 seconds.

A rule that is computed from others (`thumbnail_run_len`,
`space_run_len` and `dimension_defaults_range` call `run_len`;
`option_sets_after_axes` calls `has_option_sets`) is killed through its
inputs as well: a kill of the outer cell may come from the input's
cell, so the outer cell shows only that the corpus tells the whole
chain from a wrong one. Likewise a kill of `run_len` may come from the
site in `thumbnail_run_len` alone.

A surviving cell means the corpus cannot tell that rule from a wrong
one at that release. The fix is a file that kills it: a SketchUp save
of that release, made by the corpus conventions and added to every
release's checkpoint set (`corpus/README.md`), never a file the writer
made and never a weaker check. A new predicate gets a `Rule` and the
same trailing call as the others; a unit test of `release.rs` fails for
a predicate of `Release` (a `fn` taking `self` in `unstable_pub!`)
without one. Every comparison of a
release outside `release.rs` that decides a layout or what the writer
emits is such a predicate too (`stores_dynamic_attributes`,
`camera_stores_aspect`, `keeps_own_version`).

Two lists in the test name what no committed file can show, each entry
with its reason, and the test fails when either goes stale:

- `UNKILLABLE` lists cells that are asked and survive. An entry that a
  file comes to kill, or that is no longer asked, fails the test until
  it is removed, and a survivor that is not listed fails it as before.
  It holds one cell, `early_build` at release 6: a release 6 file holds
  release 6's display settings whichever way that answer goes.
- `NEVER_ASKED` lists rules no committed file asks at any release. A
  rule asked nowhere must be listed, so a new rule cannot pass as a row
  of `-`, and a listed rule that is asked fails the test. It holds
  `stores_dynamic_attributes`, `camera_stores_aspect` and
  `empty_layers_have_active`: no committed file has a space with an
  empty layer list.

The rules of `SKP_FORMAT.md` §14.6 are in the matrix under four names.
`group_run_len`, `early_build` and `view_has_aa_byte` are asked at
every release that reaches their structure, and the committed files
kill the release's own answer: a group run one byte longer at 2020, an
early build at any release but 6, a final byte added or missing.
`space_has_groups`
asks the file's map in place of the release and is killed as before.
The other branch of each (the six-byte run, the early build's layout,
the absent group block) and `empty_layers_have_active` are not cells:
no committed file takes them. They are held by the synthetic tests and
the pinned files of "The five stream files pinned by hash".

Some cells are killed by one file only (the test lists them): for
example `annotation-order.skp` alone kills `texture_has_byte` at 6 to
2016 and the dib, dimension and guide cells, and `match-photo.skp`
alone `photo_tail_len` at 7 to 2016 and `photo_has_size` at 6 to 2016.
Those files are load-bearing. The exact-set assertion on the checkpoint
names in `tests/years.rs` guards their presence, and the floor on the
number of twins does not.

Of the 676 cells, 562 are reachable and all are killed. The 114 others:

- Asked only in writing (27): `has_schema_list` at 3 to 6 and
  `scene_has_thumbnail` at 3 to 5, which the twin's notes or its read
  back kill (every file kills the first; `annotation-order.skp` alone
  the second); `keeps_own_version` at every release but 2017, which
  every file kills; `photo_has_size` at 3 to 5, shadowed by
  `scene_has_photo` (no scene of those releases holds a matched photo),
  and `camera_tail_len` at 3, shadowed by `camera_is_object` (the camera
  has no tail there). No file kills these last four cells.
- Never asked (87): `run_len` at 3, `texture_has_byte` at 3 to 5,
  `photo_tail_len` at 3 to 6, `options_tail_len` at 7 to 2020 and
  `attribute_has_tail` at 3, each behind a rule that leaves the whole
  structure out at that release; `has_tail_count` at 3 to 2013,
  `has_line_styles` at 3 to 5 and `line_style_has_second_id` at 3 to
  2016 and 2018, behind the rules that leave the whole structure out
  (the schema list, the style list, the dash patterns); and
  `stores_dynamic_attributes` and `camera_stores_aspect` at every
  release but 2017, which only the content comparison of the unit tests
  asks (they decide what SketchUp leaves out of a file, not a layout).

### The build table

A second matrix does the same for the writer of releases 2021 to 2027,
whose rules are rows of the build table and not predicates of `Release`:

```sh
cargo test --release -p skpwright --features mutation --test mutation_builds -- --nocapture
```

A cell is one value of one row: each of the 17 rule flags, the label,
the revision, the line, meta `0x76`, `0x77` and `0x70`, the build word,
each required XML name left out and one outside the row's set added,
each required style item left out and an item no save holds (9999)
added. `skpwright::unstable::build_mutation::set_mutation` makes one cell wrong. A
cell is killed when a committed save of that row, or of a row with
identical rules, fails the rebuild check of `tests/rebuild_years.rs`
with it wrong: the rebuilt file no longer conforms, no longer reads
back to its content, or no longer keeps the rule values the save
started with.

Of the 3650 cells, 3328 are killed. The test lists the other 322 by
name with the reason, and fails when the list and the survivors differ
either way:

- 212 are every cell of two rows no committed file stands for (`24.0.0`
  web, `24.0.483`): no committed save is of those builds or of a build
  with the same rules.
- 42 are the two page rules (`page-715b`, `page-715c`) at 21 rows whose
  committed saves hold no scene, so a rebuild writes no page. The rows
  written for releases 2021 to 2024 are among them.
- 32 are `material-thumbnail` and 32 `layer-preview`: no committed save
  of those rules holds a preview, so a rebuild has none to write and
  none to leave out.
- 4 are the build word at `25.0.571`, `25.0.575`, `26.2.0` web and
  `27.0.267`: every committed save of those rules was last saved by the
  row's own application, so a rebuild updates that history entry and
  appends none. The last two rows differ in `records-27`, so a save of
  one no longer stands for the other.

The fix for a listed cell is a confirmed save under an admitted license
that kills it, never a file the writer made. CI runs both matrices.

## Hostile input

The library promises that no file makes it panic, overflow a 1 MiB
stack, or pass the limits of its read (`docs/SDK.md`, "Hostile input").
Five things hold it to that.

- **Lints.** The crate denies the operations that panic: `unwrap`,
  `expect`, `panic!` and their kin, and on the read path indexing,
  unchecked arithmetic and narrowing casts. `tools/panic_sites.py`, run by `scripts/ci.sh` on Linux, fails on two
  kinds of site the lints do not see, in the code before a file's first
  `#[cfg(test)]`: an assertion, and a map indexed as `name[&key]`.
- **The budget.** Every read carries one `Budget` (`src/budget.rs`)
  made from its `ReadOptions`. A reader charges work as it reads and
  memory before it allocates, and a charge past a limit is
  `ErrorKind::Limit`. A new loop over file data charges work; a new
  allocation sized by file data charges memory first. A write charges
  only the repeated-bytes counter (`src/repeats.rs`).
- **The hostile files.** `crates/skpwright/tests/data/hostile/` holds
  generated files, each built to reach one limit or cap, and the
  committed fuzz finds. `tests/robustness.rs` runs them through the
  library on 512 KiB threads, and each package runs them through its
  own surface.
- **The checked profile.** `[profile.checked]` is the release profile
  with overflow checks and debug assertions. `scripts/ci.sh` runs
  `robustness` and `deep_nesting` under it.
- **The fuzz targets.** `fuzz/README.md` gives the five targets, how to
  run one, how a find is recorded, and the campaign that precedes a
  release.

The default limits were set from a measurement of the corpus, the probe
files and a collection of real files: no file is refused, and the
nearest real file is 9.5 times under the memory limit and 14.8 times
under the work limit. A change that adds a charge is measured again on
the corpus; its largest read today takes 39,779,042 units of work and
154,869,764 bytes.

Read time is part of the check. A change to a reader's inner loop is
timed against the commit before it on `theater-2017` and
`theater-2026`, 25 alternated runs each, and holds within 10 percent.

## The bindings

The JavaScript and Python packages are the crates `skpwright-wasm`
(`bindings/wasm`) and `skpwright-python` (`bindings/python`). Both sit
outside the Cargo workspace, as `fuzz/` does: each has its own
`Cargo.lock`, depends on the core crate by path and version, and is not
published to crates.io. `cargo test --workspace --release` does not
reach them, so each has its own commands.

**JavaScript.** Needs `wasm-pack`, the `wasm32-unknown-unknown` target
and Node 22 or later.

```sh
cargo test --locked --release --manifest-path bindings/wasm/Cargo.toml
node bindings/wasm/build.mjs               # pkg/{node,bundler,web} and the manifest
node --test bindings/wasm/test/*.test.mjs
```

The crate's logic is in plain functions that also compile natively,
which is what `cargo test` runs. `build.mjs` runs wasm-pack once per
target and writes what wasm-pack does not: the ESM entry for Node, the
package manifest with its `exports`, the types, the README and the
license. `build.mjs --target web` builds that target alone. The Node
tests load the built package from `bindings/wasm/pkg`; the pattern must
name the files, because `node --test` does not take a directory.

**Python.** Needs maturin 1.9.4 or later and Python 3.10 or later.

```sh
python -m venv .venv && . .venv/bin/activate
python -m pip install "maturin>=1.9.4,<2" pytest
maturin build --release --locked --manifest-path bindings/python/Cargo.toml --out target/wheels
python -m pip install --force-reinstall target/wheels/*.whl
pytest bindings/python/tests
```

The crate has no Rust tests; pytest, run against the installed wheel,
is its test. The wheel is `abi3`, so one build serves every Python from
3.10 on.

**Versions and lock files.** Both binding crates carry the workspace's
version, and so do `bindings/python/pyproject.toml` and the pin on the
core crate in each binding's `Cargo.toml`. The npm manifest is
generated from the wasm crate's version. The builds run with
`--locked`, so a version change must be followed by a relock of the
workspace and both bindings:

```sh
cargo update --workspace
cargo update --workspace --manifest-path bindings/wasm/Cargo.toml
cargo update --workspace --manifest-path bindings/python/Cargo.toml
```

`scripts/dist/check-version.sh` fails while any of these disagree.

## The API table and the generated files

The C functions, the JavaScript and Python classes, their declarations
and one test per package are generated from one table of the stable
Rust API. `crates/skpwright-apigen` is the generator; it is in the
workspace and is not published.

| file | what it is |
|---|---|
| `api/overlay.toml` | written by hand: what a signature cannot say about an item (a package's own name for it, an exclusion with its reason, the JSON key a getter is checked against). Its head lists the keys |
| `api/surface.json` | generated: every stable item with its signature, its documentation and its overlay entry |
| `api/skpwright.schema.json` | generated: the schema of the JSON document |

```sh
cargo run --release -p skpwright-apigen -- extract     # the crate and overlay.toml -> surface.json
cargo run --release -p skpwright-apigen -- generate    # surface.json -> every generated file
cargo run --release -p skpwright-apigen -- check       # what CI runs
cargo run --release -p skpwright-apigen -- validate PATH...
```

- `extract` builds the rustdoc JSON of the core crate with the pinned
  toolchain and joins it with the overlay. A toolchain update that
  changes the format of that JSON needs the matching `rustdoc-types`;
  `extract` says so and exits 2.
- `generate` writes `crates/skpwright-capi/include/skpwright_api.h`,
  `src/generated/` of the C crate and of both binding crates,
  `bindings/wasm/types/skpwright.d.ts`, the Python package's modules
  and stubs under `bindings/python/python/skpwright/`, the schema copy
  beside them, and the generated tests (`tests/c/d9.c`,
  `test/generated.test.mjs`, `tests/test_generated.py`).
- `check` fails when `surface.json` or a generated file differs from
  what the crate and the overlay give, and when a public item has no
  rule. A new public item of the core crate therefore fails CI until it
  is extracted, generated and, where its form needs one, given an
  overlay entry.
- `validate` holds JSON files, or every one under a directory, to the
  schema. CI runs it over the document of every corpus file, which
  `cargo run --release -p skpwright --features unstable --example
  json_documents -- corpus <dir>` writes, and over the fixtures.

**A generated file is never edited by hand.** Each starts with
``Generated by `skpwright-apigen generate`; do not edit.`` Change the
crate's signature or documentation, the overlay or the generator, then
run `extract` and `generate` and commit the results with the change.
What a package writes by hand sits beside the generated files: `lib.rs`
and `support` in each binding crate, `skpwright.h` and `src/lib.rs` in
the C crate.

The generated test of each package calls every getter on three corpus
files and compares what it gives with the value at the getter's key in
the file's JSON document, so the JSON reader and writer, which the
generator does not write, check the generated calls.

The schema and the two fixture documents are written by tests of the
core crate:

```sh
SKPWRIGHT_UPDATE_JSON_SCHEMA=1 cargo test --release -p skpwright --features unstable --test json_schema
SKPWRIGHT_UPDATE_JSON_FIXTURES=1 cargo test --release -p skpwright --features unstable --test json_fixtures
```

Run `generate` after the first, which copies the schema into the wheel.
`crates/skpwright/tests/json_fixtures/` holds the document of one
stream file and one archive file. A change to either is a change to the
JSON that every consumer sees, and belongs in the changelog.

`tests/json_corpus.rs` holds the JSON to its promise for every corpus
file that reads whole: the model loaded from its document writes the
bytes and the notes of the model as read, at the file's own release, at
2017 and at 2027.

**The C programs.** `scripts/capi-test.sh` compiles each program of
`crates/skpwright-capi/tests/c` as C99 with `-Wall -Wextra -Werror
-pedantic` against the static library, and runs it. `build.c` writes
the files of the models it builds, which have to equal those of the
Rust example `acceptance`. CI runs the script on Linux and macOS.

**Fuzzing.** `fuzz/` has five targets; `fuzz/README.md` says how to run
one. The fifth, `json`, loads its input as a JSON document and then
makes every read-side call. Its seeds are the documents the
command-line tool's `json` prints for the seed files:
`tools/fuzz_seeds.py` writes them when the release build of the tool
exists (`SKPWRIGHT_CLI` names another), and leaves them out otherwise.

## Releasing

A release is built by `release.yml` from a tag, reviewed as a draft,
and sent to the package channels by `publish.yml` when the draft is
published. Registry publishes cannot be undone, so nothing leaves
GitHub until a person has looked at the draft.

### The scripts

The build logic is in `scripts/dist/`; the workflow steps call it.
The assets of a release go to `target/dist-out/`, each with a `.sha256`
file holding the line `sha256sum` prints. The build scripts leave their
binaries under `target/<triple>/dist/`, where the pack scripts take
them from, and `render-packages.sh` writes to `target/dist-packages/`.

| script | |
|---|---|
| `host.sh` | everything this machine can build of a release, for its own platform: the tool archive, the C archive, the npm tarball, a wheel and the source distribution, and on Linux the `.deb` and the `.rpm` |
| `check-version.sh [<tag>]` | fails unless every place that states the version agrees: the workspace version, the pins between the crates, both binding crates, the three lock files, `pyproject.toml`, the npm manifest when it has been built, the newest heading of `CHANGELOG.md`, and the tag |
| `build-tool.sh`, `pack-tool.sh` | the tool, built with the `dist` profile (static musl on Linux), and its archive |
| `pack-linux-packages.sh` | the `.deb` and the `.rpm`, made from the binary already built |
| `build-capi.sh`, `pack-capi.sh`, `smoke-capi.sh` | the C library, its archive with `skpwright.pc`, and a test that builds `examples/smoke.c` against the unpacked archive |
| `pack-npm.sh`, `pack-wheel.sh` | the npm tarball; a wheel for this host and the source distribution |
| `sign-macos.sh` | signs and notarizes the macOS binaries before they are packed |
| `check-assets.sh` | fails unless a directory holds exactly the assets of a release, each with a correct `.sha256` |
| `release-notes.sh`, `release-notes.md` | the body of the draft, from the template |
| `check-rpm.py` | checks the contents of the `.rpm` from its header |
| `draft-release.sh` | creates the draft and attaches the assets; never touches a published release |
| `render-packages.sh` | the Homebrew formula, the Scoop manifest and the winget manifests of a release |
| `publish-check-source.sh` | fails unless the tag is still at the commit the release's assets were built from |
| `publish-crates.sh`, `publish-npm.sh`, `publish-repo.sh` | the publish steps of `publish.yml` |
| `test-check-version.sh` | tests of the version check |
| `test-publish.sh` | tests of the rendering, the draft script, the source check, the publish scripts and the winget login step, run against fake registries and a local repository; also a lint that every workflow job that calls `gh` names a repository |

Before tagging, run the two tests and `host.sh`:

```sh
scripts/dist/test-check-version.sh
scripts/dist/test-publish.sh
scripts/dist/host.sh
```

`host.sh` needs what the scripts it calls need: the musl target and
`cargo-deb` and `cargo-generate-rpm` on Linux, `wasm-pack` and Node,
and maturin.

### The procedure

1. **Bump the version.** Set it in the workspace `Cargo.toml`, in the
   pins between the crates, in both binding crates and in
   `pyproject.toml`; relock the workspace and both bindings; give
   `CHANGELOG.md` a heading for the version in place of `[Unreleased]`,
   and update the links at its foot. Commit as `chore(release): v<version>`.
   `check-version.sh v<version>` must pass. Without a tag argument it
   also accepts `[Unreleased]` as the newest heading.
2. **Dry run, when the workflows or scripts changed.** Push a branch
   named `release-dry-run/<anything>`. `release.yml` runs every build
   and the asset check and creates no release; the workflow's artifacts
   are the result.
3. **Tag.** Push the tag `v<version>`. `release.yml` builds every asset
   and creates one draft release that holds them, with the body from
   `release-notes.md`. When a job fails for a reason outside the code
   (a runner, a network, a service), run the failed jobs again from the
   run's page: a second run for the same tag replaces the draft's
   assets and keeps its title and body. A re-run builds the tagged
   commit, so it cannot pick up a fix. When the code or a script has to
   change, commit the fix and prove it on a `release-dry-run/` branch
   first. Building it as a release then needs either a new version or
   the same tag moved to the fixed commit; moving a tag is the
   repository owner's decision, and is possible only while the release
   is still a draft. After a tag moves, `release.yml` must run again
   for it, so that the draft's assets and its record of the commit
   they were built from match the tag.
4. **Review the draft.** Check the asset list, download and run at
   least one tool archive, and edit the body. The template cannot tell
   whether the macOS binaries were notarized: if the run printed the
   notice that they were signed ad hoc, correct that line. The body
   ends with a hidden line, `<!-- built-from: <commit> -->`, that
   records the commit the assets were built from. Leave it in place.
5. **Publish the draft.** `publish.yml` then publishes the three crates
   to crates.io in dependency order, the npm tarball, and the wheels
   and source distribution to PyPI, writes the Homebrew formula and
   the Scoop manifest, and submits the version to winget. Each channel
   is its own job and can be run again alone.

   The crates job first runs `check-version.sh` on the tag and
   `publish-check-source.sh`, and refuses to publish when the tag is no
   longer at the commit the draft records. The other channels still
   publish the draft's assets. A version that crates.io, npm or PyPI
   already has is a notice, not a failure. The Homebrew and Scoop jobs
   accept only a numeric version, may write the same version again,
   and never replace a newer one: that is a notice and the job is
   skipped. They fail when the file on the repository's `main` cannot
   be read. What winget does with a version it already has is decided
   by the tool the action runs and has not been observed.

### What the workflows need

**Secrets.** A channel whose secret is missing prints a notice and is
skipped; the others still run.

| secret | used for |
|---|---|
| `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY` | signing the macOS tool and shared library with the Developer ID; without them they are signed ad hoc |
| `APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_CONTENT` | notarization; without them the binaries are not notarized |
| `APPLE_TEAM_ID` | part of the shared set; not read |
| `PACKAGES_TOKEN` | writing `Formula/skpwright.rb` to `hew3d/homebrew-tap` and `bucket/skpwright.json` to `hew3d/scoop-bucket` |
| `WINGET_TOKEN` | submitting to winget, through a fork of `microsoft/winget-pkgs` under the organization that owns the repository; the token's account must be able to push to that fork |

Windows binaries are not signed.

**Trusted publishers.** crates.io, npm and PyPI publish through the
job's OIDC token, and no registry token is stored. Each registry must
name `publish.yml` of this repository as a trusted publisher: on
crates.io for each of the three crates, on PyPI for `skpwright` (a
pending publisher serves before the project exists), and on npm for
`skpwright`.

**First versions by hand.** npm accepts a trusted publisher only for a
package that exists, so the first npm version is published by hand
from the release's tarball. winget's action needs one accepted
version, so the first is submitted by hand from the manifests
`render-packages.sh` writes under `target/dist-packages/manifests/`.

**The Homebrew tap is shared.** `publish-repo.sh` changes only the one
file it is given. Any other workflow that writes to
`hew3d/homebrew-tap` must leave `Formula/` in place.

The site lists a channel only once its first version is out.

## The site

The website is a static Astro project in `site/`: the pages, and the
converter that runs the library in the visitor's browser. It is a pnpm
package of its own, with its own lockfile and Node version
(`site/.node-version`), and is not a member of the root `package.json`.

```
site/src/pages/         one file a page
site/src/components/    the header, footer, FAQ list and the converter's markup
site/src/layouts/       the two page layouts
site/src/content/       site.ts (every page's text) and faq/ (one file a question)
site/src/converter/     the converter: the page script, the Worker, strings.ts
site/src/styles/        tokens.css (colors, type, spacing), fonts.css (the font faces) and global.css
site/src/config.ts      addresses and the install channels
site/src/wasm/pkg/      the web build of the npm package; built, not committed
site/public/            _headers (the response headers), brand/ (the icon and the social image) and fonts/
site/tests/             the Playwright suite
site/wrangler.jsonc     the deployment
```

### Build and test

Needs Node at the version in `site/.node-version`, pnpm, and what
`bindings/wasm/build.mjs` needs: `wasm-pack` and the
`wasm32-unknown-unknown` target.

```sh
cd site
pnpm install
pnpm build        # builds the web target of bindings/wasm, then the site into dist/
pnpm check        # astro check: types and templates
pnpm test         # Playwright, against the built site
pnpm dev          # the development server
```

`pnpm build` first runs `bindings/wasm/build.mjs --target web` and
copies the result to `src/wasm/pkg`, so the converter is always built
from the same checkout as the pages.

The tests run against `dist/`, served by `scripts/serve.mjs` with the
headers of `dist/_headers` applied, so the content security policy is
enforced as it is in production. Build before testing. They need two
more things:

- The three browsers: `pnpm exec playwright install chromium firefox webkit`
  (with `--with-deps` on a machine that lacks their system libraries).
- The command-line tool, which checks every file the converter
  produces with `skpwright verify`. The tests look for
  `target/release/skpwright`, built by
  `cargo build --release -p skpwright-cli`; `SKPWRIGHT_CLI` names
  another binary.

### What the policy forbids

`site/public/_headers` sets a content security policy under which the
page's code can fetch only from the site's own origin. The build
therefore emits no inline script, no inline style and no `style`
attribute. In a component or a page, do not use a `style` attribute,
`define:vars`, `is:inline`, Astro's `<Code>` component, or a Markdown
table with column alignment: each writes inline styles. The site sets
no cookie and uses no storage API. The tests assert all of this on the
built site.

### What is not yet known

`site/src/config.ts` holds the site's address, the contact address for
commercial licensing, and the install channels. Each channel has a
`live` flag, and a page shows a channel's command only when it is
true. Set a flag once the channel's first version is out. Direct
downloads are shown whatever the flags say.

The site wears the project's brand, whose master files and rules are
in the repository's `brand/` folder (`brand/README.md`). The site
holds it in five places:

- `src/styles/tokens.css` holds every color, for both color schemes,
  with the type, spacing and widths. No other stylesheet holds a color
  literal.
- `src/styles/fonts.css` declares the font faces. Their files are in
  `public/fonts/` with their licenses, and `public/fonts/README.md`
  records each file's source, version and hash.
- `public/brand/logo.svg` is the site's icon, a byte-for-byte copy of
  `brand/icon-small.svg`. A test holds the two equal, so change the
  file in `brand/` and copy it.
- `public/brand/social.png` is the social image, 1200 × 630: the
  composition of `brand/social.png` laid out for that size.
- The header and the footer draw the mark, the wordmark and the
  dovetail strip as inline SVG and live text. Their fills come from
  classes, so they follow the color scheme.

The color scheme follows the system setting; a toggle would need an
inline script. The home page's script loads every declared font face
before it shows the converter as ready, so no font is fetched after
that point.

Every string a visitor reads is in `src/content/site.ts`,
`src/content/faq/` or `src/converter/strings.ts`.

### Deployment

The site deploys to Cloudflare as a Worker with static assets and no
script (`site/wrangler.jsonc`). `site.yml` builds and tests the site on
every push that touches `site/` or `bindings/wasm/`. A manual dispatch
of the workflow, or publishing a release, also deploys what that run
built and tested. The deploy needs the secrets `CLOUDFLARE_API_TOKEN`
and `CLOUDFLARE_ACCOUNT_ID`; while either is missing it prints a notice
and is skipped.

To deploy from a checkout, with the same two values in the
environment:

```sh
cd site
pnpm build && pnpm test
pnpm exec wrangler deploy
```

Until the site has a domain it is served at its `workers.dev` address.
The domain is one `routes` entry with `custom_domain` set, shown as a
comment in `wrangler.jsonc`, plus `siteUrl` in `config.ts`.

Three settings of the domain's zone must be turned off in the
Cloudflare dashboard before the domain goes live: Web Analytics
automatic setup, Email Address Obfuscation, and Rocket Loader. Each
injects a script into the pages, which would break the privacy
statements, and the policy does not stop the second, because
Cloudflare serves it from the site's own origin.

## Parked / future work

Roughly in order of likely value:

- **Corpus files for what only local models hold.** The image formats
  other than JPEG and PNG have layouts read from production models that
  cannot be redistributed (`SKP_FORMAT.md` §8.2): each needs an authored
  file that varies one setting.
- **Saves of 2021 to 2025 the corpus lacks.** A committed save of
  `{25.0.634}`, the build release 2025 is written as; a save with a
  scene for the rows of 2021 to 2024; a save with a material preview
  and a web save with a layer preview; a save for each of the two rows
  the mutation matrix lists whole (`24.0.0` web, `24.0.483`). Each needs
  a confirmed save under an admitted license.
- **Nested dictionaries: forms with one witness.** The nested
  `AttributeDictionaries` element of a `material.xml` is seen in one
  2027 save and written at every row from 2021, and the second form of
  an empty nested block is seen in one save outside the corpus
  (`SKP_FORMAT.md` §16.6, §16.8).
- **Where the 2026-container writer differs from saves.** `docs/WRITING.md`
  lists what a written file leaves behind and where it differs from a
  save of its release: the saved path, one-thumbnail files, a JPEG
  preview outside 2025 and custom line styles.
- **The integrity word of a file no save shows.** The rule is a
  candidate for a file with no thumbnail or no `meta/meta.dat`, and a
  few files that are not confirmed saves hold a word it does not give
  (`SKP_FORMAT.md` §16.16).
- **Remaining 2026 unknowns.** `docs/SKP_FORMAT.md` §16.16. New 2026
  evidence is cheapest as web-app conversions of 2017 corpus files
  (`corpus/2026/README.md`); settings the web app cannot edit come from
  SketchUp Make 2017 pairs converted the same way, and what only newer
  releases hold from one-change files saved by SketchUp 2027
  (`corpus/2027/README.md`).
- **Releases 3 to 8: candidates.** The layouts are decoded and every
  file of the sets reproduces; the places `SKP_FORMAT.md` §14.4 marks as
  candidates (zero-run splits, the shadow record's absent byte) need
  authored files that vary one field.
- **Remaining record fields.** The unknowns of `SKP_FORMAT.md` §15 —
  camera intrinsics, dimension tail semantics, layer tail fields —
  plus corpus files for what no file holds yet (a finite guide
  segment, an arc saved by 2013/14 to widen `CArcCurve`'s schema
  range).
- **Typed C accessors.** The C ABI currently exposes JSON plus counts;
  typed accessors can be added as consumers appear.
- **Ergonomics.** Publishing the crate to a registry; iterator-style
  mesh traversal; optional serde derives behind a feature gate.
