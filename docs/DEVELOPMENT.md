# Development

How OpenSKP was built, how its pieces fit together, and what is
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
   documentation is cited as evidence for a byte layout.
3. **Public MFC `CArchive` knowledge.** The container is a standard MFC
   object stream; its tag protocol and string encodings are documented
   public behavior, which converted decoding from guessing into walking
   known conventions.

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
- **`ksy/skp.ksy`** — the Kaitai Struct grammar: the deterministic header
  and the formal record-type catalogue. The entity stream itself is a
  stateful object graph (running map indexes, lazily defined classes)
  outside Kaitai's declarative model, so the grammar documents types
  while the hand-written walker does the decode.
- **`crates/openskp`** — the reference implementation. Key seams:
  - `carchive.rs` — the MFC tag protocol, one shared store map, big-tag
    escapes, escalated strings.
  - `read26.rs`, `settings26.rs`, `zip.rs` — the 2026 container: the ZIP
    reader and the tagged record tree; the path every current SketchUp
    file takes.
  - `ar17.rs`, `file17.rs`, `read17.rs` — the stream container: the
    symmetric codec, the grammar of the whole file, and the reader that
    builds the model from it; the path for every file of releases 3 to
    8 and 2013 to 2017, and the one the writer writes by for them.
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
  - `doc26.rs`, `tree26.rs`, `deflate.rs`, `zip.rs` (writer half) — the
    lossless 2026 document: the owned record tree, the zlib-exact DEFLATE
    encoder and the archive writer (`docs/WRITING.md`).
  - `build26.rs`, `xml26.rs`, `edit26.rs` — authoring a 2026 document
    from a `Model`, the material/style documents and thumbnails it
    needs, and the surgical setters.
  - Diagnostics are load-bearing: anomalies are recorded, never silent,
    and "zero desync diagnostics on every 2017 corpus file" is a standing
    regression test.
- **`crates/openskp-cli`**, **`crates/openskp-capi`** — thin consumers of
  the core (see `SDK.md`).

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

## Acceptance state

The current test suite is the acceptance record
(`cargo test --workspace --release` + `scripts/verify.sh`):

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
- The class catalogue in the spec is machine-checked against the
  format's own `CVersionMap` inventory.
- Every remaining unknown byte range is catalogued in `SKP_FORMAT.md`
  §15.
- Every corpus file of every release reproduces byte for byte through
  the whole-file grammar, and every corpus model of either container
  writes as a 2026 file and as a file of each release from 3 to 2017
  that reads back equivalent.
- SketchUp acceptance of written releases: for each release from 3 to
  8 and 2013 to 2016, corpus models converted with `openskp convert
  --to <release>` were opened in SketchUp Make 2017 (driven through the
  accessibility API, as `docs/WRITING.md` describes for release 2017),
  saved as a copy, and closed: every file opened without a dialog, every
  copy passes `openskp verify`, and SketchUp's content dump of each
  opened model (entity counts by type, vertices, materials, layers,
  definitions, scenes) matched the dump of the 2017 original. Coverage:
  every corpus model for releases 3 and 2013 to 2016 and the 2017
  control; for releases 4 to 8 the five-model smoke set (`box`,
  `layers`, `instance-scaled`, `annotation-order`, `match-photo`) plus
  `dimension` and `dimension-radius-arc`. The saved copies and dumps are
  kept outside the repository with the pinned save sets.

Beyond the corpus, `crates/openskp/tests/external_models.rs` is an
opt-in check against production-scale third-party `.skp` files that
cannot be redistributed and must never be added to the repository or
corpus. Point `OPENSKP_EXTERNAL_MODELS` at a local directory of them —

```sh
OPENSKP_EXTERNAL_MODELS=/path/to/models cargo test --workspace --release
```

— and every 2017 file there must read exactly, with no desync, and every `<name> (2026).skp` next to a `<name>.skp` must read
equivalent to it. Unset (the default), the test passes vacuously.

The releases before 2017 (3 to 8 and 2013 to
2016) have a second opt-in check, `crates/openskp/tests/years.rs`. The
committed checkpoint sets (`corpus/3` … `corpus/8`, `corpus/2013` …
`corpus/2016`) are always read against `corpus/2017`;
`OPENSKP_YEARS_DIR` adds the full same-session sets —

```sh
OPENSKP_YEARS_DIR=/path/to/years cargo test --workspace --release --test years
```

— a list of evidence roots (separated as `PATH` is), each holding both
a `saves` and a `v8run` directory, each directory a release or baseline
holding one `.skp` per model of `corpus/2017` (92 files):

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

The writer has the same kind of check on `OPENSKP_WRITE_MODELS`, a
list of directories (separated as `PATH` is), each searched one level
deep: every 2017 file there must reproduce byte for byte through the
whole-file grammar, a file with an undecoded structure being named and
counted, and every model must write as a 2017 file that passes the
grammar and reads back. `OPENSKP_WRITE_MAX_BYTES` bounds the size of
the files read. `OPENSKP_VARIANTS_DIR` writes the files of the
SketchUp acceptance procedure (`docs/WRITING.md`) into a directory,
and `OPENSKP_RESAVE17_PAIRS` compares SketchUp Make 2017's saves with
the files they were saved from.

## The mutation test

The checkpoint sets must be enough to tell every release rule from a
wrong one. `tests/mutation.rs` checks it:

```sh
cargo test --release -p openskp --features mutation --test mutation -- --nocapture
```

Each layout predicate of `Release` (`crates/openskp/src/release.rs`,
one per measured difference of `SKP_FORMAT.md` §14) is a `Rule`. A
cell is a rule at one release before 2017; the test makes one cell
wrong at a time: a presence negated, a length or range end one byte
longer, the display-settings parts of release 5 in place of those of
6 and later (release 6's before). The cargo feature `mutation` holds
the hooks: `openskp::mutation::set_mutation` picks the cell, and every
rule records the cells it is asked at (`consulted`,
`reset_consulted`). Without the feature each rule ends in an identity
call that compiles away, and nothing else changes.

A pass under the right rules handles every committed file of releases
3 to 8 and 2013 to 2016: `verify` (the grammar reads the file and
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
kills. It takes about 30 seconds.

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
a `pub fn` predicate of `Release` without one. Every comparison of a
release outside `release.rs` that decides a layout or what the writer
emits is such a predicate too (`stores_dynamic_attributes`,
`camera_stores_aspect`, `keeps_own_version`).

Some cells are killed by one file only (the test lists them): for
example `annotation-order.skp` alone kills `texture_has_byte` at 6 to
2016 and the dib, dimension and guide cells, and `match-photo.skp`
alone `photo_tail_len` at 7 to 2016 and `photo_has_size` at 6 to 2016.
Those files are load-bearing. The exact-set assertion on the checkpoint
names in `tests/years.rs` guards their presence, and the floor on the
number of twins does not.

Of the 430 cells, 374 are reachable and all are killed. The 56 others:

- Asked only in writing (21): `has_schema_list` at 3 to 6 and
  `scene_has_thumbnail` at 3 to 5, which the twin's notes or its read
  back kill (every file kills the first; `annotation-order.skp` alone
  the second); `keeps_own_version` at every older release, which every
  file kills; `photo_has_size` at 3 to 5, shadowed by `scene_has_photo`
  (no scene of those releases holds a matched photo), and
  `camera_tail_len` at 3, shadowed by `camera_is_object` (the camera
  has no tail there). No file kills these last four cells.
- Never asked (35): `run_len` at 3, `texture_has_byte` at 3 to 5,
  `photo_tail_len` at 3 to 6, `options_tail_len` at 7 to 2016 and
  `attribute_has_tail` at 3, each behind a rule that leaves the whole
  structure out at that release; and `stores_dynamic_attributes` and
  `camera_stores_aspect` at every older release, which only the content
  comparison of the unit tests asks (they decide what SketchUp leaves
  out of a file, not a layout).

## Parked / future work

Roughly in order of likely value:

- **Corpus files for what only local models hold.** The image formats
  other than JPEG and PNG have layouts read from production models that
  cannot be redistributed (`SKP_FORMAT.md` §8.2): each needs an authored
  file that varies one setting.
- **Releases 2018–2025.** Unobserved. `detect_container` reads any file
  whose header strings are followed by a ZIP archive as a 2026 file, and
  the 2026 reader reports record tags it does not know at the top level
  and in entity containers as diagnostics, so a file from those releases
  would parse with its structural differences listed rather than fail. Evidence would need saves from those releases.
- **Remaining 2026 unknowns.** `docs/SKP_FORMAT.md` §16.16. New 2026
  evidence is cheapest as web-app conversions of 2017 corpus files
  (`corpus/2026/README.md`); settings the web app cannot edit come from
  SketchUp Make 2017 pairs converted the same way.
- **Releases 3 to 8: candidates.** The layouts are decoded and every
  file of the sets reproduces; the places `SKP_FORMAT.md` §14.4 marks as
  candidates (zero-run splits, the shadow record's absent byte, a
  multi-edge curve's end pointers) need authored files that vary one
  field.
- **Remaining record fields.** The unknowns of `SKP_FORMAT.md` §15 —
  camera intrinsics, dimension tail semantics, layer tail fields —
  plus corpus files for what no file holds yet (a finite guide
  segment, an arc saved by 2013/14 to widen `CArcCurve`'s schema
  range).
- **Typed C accessors.** The C ABI currently exposes JSON plus counts;
  typed accessors can be added as consumers appear.
- **Ergonomics.** Publishing the crate to a registry; iterator-style
  mesh traversal; optional serde derives behind a feature gate.
