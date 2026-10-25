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
  - `ar17.rs`, `file17.rs`, `read17.rs` — the 2017 container: the
    symmetric codec, the grammar of the whole file, and the reader that
    builds the model from it; the path for every release 17 file, and
    the one the 2017 writer writes by.
  - `walk2.rs` — the continuous single-archive walk with deterministic
    slot-base calibration; serves a release 17 file the grammar
    refuses (one holding a structure that is not decoded).
  - `walk.rs` / `resolve.rs` — the legacy run-based walk and modal-base
    back-reference voting; frozen, serves releases 3 to 8 and 2013–2016 degraded reads.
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
| 5 | Hardening: persistent-id bitmask, big-tag escapes, version degradation for releases 3 to 8 and 2013–2016, stress-scale walks |
| 6 | The single-archive model: the continuous walk, whole-model COLLADA equivalence, the third-party benchmark, and the C ABI mesh surface |
| 7 | Writing: the lossless 2026 document, the zlib-exact encoder, authoring from a `Model`, surgical edits, SketchUp acceptance |
| 8 | Writing 2017: the whole-file grammar on a symmetric codec, its byte-identical round trip, authoring from a `Model` |

## Acceptance state

The current test suite is the acceptance record
(`cargo test --workspace --release` + `scripts/verify.sh`):

- Every 2017-era corpus file reads whole by the grammar, and reads the
  same by the continuous walk with zero desync diagnostics; the legacy
  fallback serves releases 3 to 8 and 2013–2016 only.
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
- Every 2017 corpus file reproduces byte for byte through the
  whole-file grammar, and every corpus model of either container
  writes as a 2017 and as a 2026 file that reads back equivalent.

Beyond the corpus, `crates/openskp/tests/external_models.rs` is an
opt-in check against production-scale third-party `.skp` files that
cannot be redistributed and must never be added to the repository or
corpus. Point `OPENSKP_EXTERNAL_MODELS` at a local directory of them —

```sh
OPENSKP_EXTERNAL_MODELS=/path/to/models cargo test --workspace --release
```

— and every 2017 file there must read exactly, with no desync, and every `<name> (2026).skp` next to a `<name>.skp` must read
equivalent to it. Unset (the default), the test passes vacuously.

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
- **Releases 3 to 8 and 2013–2016 body decode.** The container parses today; class bodies
  differ per release. The `(class, schema range)` registry is the
  intended landing zone; an evidence corpus per release would be needed.
- **Remaining record fields.** The unknowns of `SKP_FORMAT.md` §15 —
  camera intrinsics, dimension tail semantics, layer tail fields —
  plus corpus files for what no file holds yet (a finite guide
  segment, an arc saved by 2013/14 to widen `CArcCurve`'s schema
  range).
- **Typed C accessors.** The C ABI currently exposes JSON plus counts;
  typed accessors can be added as consumers appear.
- **Ergonomics.** Publishing the crate to a registry; iterator-style
  mesh traversal; optional serde derives behind a feature gate.
