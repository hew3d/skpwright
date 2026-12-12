# Skpwright — Agent Instructions

## What this project is

A **clean-room** specification and reader for the SketchUp `.skp` format,
for which no public spec exists. The deliverable is the stream container of releases 3 to 8 and
2013 to 2020 (`{3.x}` to `{20.x}`, spec §2–§14, laid out as release 2017
writes it with §14 deriving the others) and the 2026 container that
SketchUp 2026 and 2027 save (`{26.2.0}`, `{27.0.267}`, spec §16, with
§16.17 to §16.26 for the features added after 2017). Releases 2021 to
2025 have no corpus files: two third-party files of 2021 and 2022 were
observed, none of 2023 to 2025 (README support matrix). Both containers are
first-class; both readers must produce the same `Model`.
Deliverables: the format spec (`docs/SKP_FORMAT.md` + `ksy/skp.ksy`), the
Rust SDK (`crates/skpwright` + CLI + C ABI), and the evidence corpus.

## Hard rules (non-negotiable)

1. **Clean-room only.** Every format fact must derive from observing
   `.skp` files (authored or third-party), SketchUp's own exports of
   them (COLLADA, or a model dump made through SketchUp's Ruby
   console), or public knowledge of Microsoft MFC `CArchive`
   serialization. **Never** use Trimble/SketchUp code — the C SDK,
   headers, constants, the Ruby API's implementation, or any
   SDK-derived knowledge; none of it may enter this repo. SketchUp's
   Ruby console is an instrument, never a witness: scripts may drive
   SketchUp (save a model as any format version, author corpus files,
   dump a model's content as an oracle) exactly as the menus would, but
   no API name, constant or documentation is ever cited as evidence
   for a byte layout. A spec claim cites corpus files and offsets only.
2. **Evidence-based claims.** Record offsets and the corpus file they
   came from. Mark inferred-but-unverified findings as candidates. Do not
   overstate.
3. **The corpus is the oracle.** No parser change lands without
   `cargo test --workspace --release` and `scripts/verify.sh` green on
   the whole corpus. COLLADA exports are ground truth for coordinates,
   connectivity, material RGBA, and UVs (a 1 m box must yield 8 vertices
   / 12 edges / 6 faces).
4. **Public writing style.** Docs, comments, and commit messages are
   concise, impersonal, and independent of dates. Conventional Commits
   titles; no AI attribution or co-author trailers in commits.

## Layout

```
corpus/2027/         one-change files saved by SketchUp 2027, one per post-2017 feature (README lists purposes)
corpus/2026/         the 2026 corpus: 2017 corpus models saved by SketchUp 2026 (README lists purposes)
corpus/2017/         authored minimal pairs (README lists purposes)
corpus/3/ … 8/ 2013/ … 2016/ 2018/ … 2020/   SketchUp releases 3 to 8 and 2013–2016, 2018–2020 saves, one directory per release, each holding the checkpoint set (corpus/README.md)
corpus/model/        ground truth keyed by 2017 file name: .dae (COLLADA), .json (content dump)
corpus/third-party/  the benchmark model in both containers (stream and 2026)
corpus/pairs/        the one-change pairs the spec cites as Make 2017 / web-app pairs (README maps each)
docs/                SKP_FORMAT.md (the spec — read first), SDK.md, DEVELOPMENT.md
ksy/                 skp.ksy — Kaitai grammar (header + record catalogue)
crates/              skpwright (core), skpwright-cli, skpwright-capi
tools/               Python instruments; frozen reference parser (differential oracle)
scripts/verify.sh    Kaitai + reference-parser verification
```

## Format facts to keep straight (details in docs/SKP_FORMAT.md)

- The whole payload is ONE MFC `CArchive` from 0x50 with a single shared
  1-based store map; back-references are GLOBAL and the pre-model slot
  base is calibrated per file from structural anchors (§4s / spec §3.2).
- Every entity body starts `<attr-container ptr> <pid mask> <pid>`.
- Coordinates are f64 inches; `1 m = 39.37007874015748"`.
- Class tags are per-file (lazy inline definition) — never hardcode them.
- Scale escalations exist and must stay exercised: `7F FF` big-tag past
  0x7FFF slots, u16→u32 prelude decl, 255-char string escalation, pid
  masks past 0xFFFF (spec §11).
- UVs: two row-major 3×3 projective matrices per face + pin lists; UV =
  inverse map ÷ material applied size; no FTC record = identity;
  instance-painted materials inherit down the scene (spec §9).
- Source comments cite `§4x` anchors (resolve via SKP_FORMAT.md
  Appendix B) and `Phase N` labels (resolve via DEVELOPMENT.md).
- 2026 (spec §16): header string records, then a ZIP whose
  `model.dat` is a tree of `u16 tag | u32 len | payload` records. Tags
  are type-scoped constants (unlike 2017 class tags); descend only into
  known containers (leaf payloads can tile as records). Persistent ids
  survive the 2017→2026 conversion except where the 2017 file held
  duplicates, so compare 2017/2026 pairs by content, not pid.
- The 2021+ container's open gate is the model-revision record (meta
  `0x74`): <=18 opens in SketchUp 2027, >=19 is refused. Header version
  strings/labels and meta `0x76`/`0x77` are ignored (spec §16.27;
  `corpus/2027/rev-*`, `n-*`).
- Post-2017 features (spec §16.17–§16.26): hatch patterns, layer
  folders, line styles, physically based materials, environments, the
  coordinate reference system, snaps, procedures. They read into
  `Model.features` (`features.rs`, `read26x.rs`, `build26x.rs`); most of
  their state is archive XML (`hatchpatterns/`, `environments/`,
  `materials/`) beside a few `model.dat` records. A field authored once
  is a candidate.
- Releases 2018 to 2020 are the stream container (spec §14.5): the 2017
  layout plus a section plane's name and symbol, a tail count, bytes in
  the display settings, a layer's line-style pointer, the list of twelve
  dash patterns and the layer-folder list after the active layer.

## Method

- Diff minimal pairs, but byte-diffs only align for same-length in-place
  edits; structural changes shift all later offsets — anchor on typed
  exact coordinates searched as f64 inches instead.
- A stream-container structure is a layout in
  `crates/skpwright/src/file17.rs`: the grammar reads the whole file and
  writes it back, so a layout is right when every file that holds the
  structure reproduces byte for byte. The model is built from the
  grammar (`read17.rs`); `walk2.rs` + `entity.rs` serve only files the
  grammar refuses. For the 2026 container: `tools/skp26.py` (+
  `skp26_check.py` against the 2017 decode), ported in `read26.rs`.
- `tools/carchive.py` / `skpwalk.py` / `skpparse.py` are FROZEN — they
  are the differential oracle (`crates/skpwright/tests/oracle.json`),
  not a place for new capability.
- `tools/skptool.py` is the byte-level analysis CLI. CAUTION: its
  `window` command has printed wrong regions before — cross-check with
  `xxd -s <offset>`.

## Corpus authoring conventions

Draw from the origin, along axes, typing exact dimensions (line `1m`; box
`1m,1m,1m`) so endpoints are known constants. One isolated change per
file, named against its base pair; export a same-basename `.dae`. Keep
file names stable; document each file's purpose in `corpus/2017/README.md`.

## Acceptance state

Every 2017-era corpus file reads whole by the grammar and reproduces
byte for byte from it, and parses zero-desync on the continuous path;
`house.skp` ≡ `house.dae` and `house-plus.skp` ≡ `house.skp` in world
space; the third-party benchmark matches its export exactly (vertices,
face rings, materials, all textured faces' UVs); the spec's class
catalogue is machine-checked against `CVersionMap`. Every release's committed files read whole by the one grammar and write
back byte for byte, the written files of every release up to 2017 were
opened and re-saved by SketchUp Make 2017 with matching content, and the
mutation test shows the committed files detect every per-release rule
that reading them or writing them back consults. Every 2017 corpus file but `section-plane-deactivated.skp` has a 2026 twin, and every
twin (and theater-2026) reads equivalent to its 2017 original (geometry, scene, materials, layers,
UVs, scenes, guides, document settings; `images`/`attributes` differ by
design), and
theater-2026 meets the theater
COLLADA oracle. The stream-container reader also reads production-scale
models beyond the corpus, checked by the opt-in
`crates/skpwright/tests/external_models.rs` against local third-party
files. The checkpoint sets of releases 2018 to 2020 read whole and write
back byte for byte, and the files written for those releases and for the
post-2017 features were opened and re-saved by SketchUp 2027 with
matching content apart from the thumbnails it regenerates. Releases 2021
to 2025 are supported: they use the 2026 container, whose gate is the
model revision, and the writer's revision 17 is the lowest it emits (the
observed files of 2021 and 2022 hold revisions 8 and 13; spec §16.27).
Remaining unknowns: `docs/SKP_FORMAT.md` §15, §16.16.

## Driving the SketchUp web app

**Never save to Trimble Connect without explicit approval in chat.** Get
files out with menu ▸ Download ▸ SKP (or an export) only. This rules out
the Save button, Save as, Ctrl/Cmd+S, and Share, which asks to save
first. Approval covers the one save it names. Work in a new blank model
or an uploaded local file (**Open from device**), never in a model already
stored in Trimble Connect. If a step cannot be done without saving, stop
and ask.

The app (app.sketchup.com) is driven through Claude in Chrome, from Linux
or macOS. What works, and what to watch:

- With more than one browser connected, the session has to ask which.
- Closing the promo banner changes the layout: take a new screenshot
  before the next click, or it can land on Share.
- Draw with the keyboard: `r`, click the origin, move the pointer, type
  `1m,1m` and Return; `p`, click the face, move up, type `1m` and Return.
  Metric input is accepted in the inch template.
- Check a box by triple-clicking it: Entity Info reads 18 entities.
- A new model holds a scale figure and its materials; delete it before
  drawing a corpus file.
- Downloads arrive in `~/Downloads`. Uploading a file and downloading it
  again needs no save (`corpus/2026/README.md`). Downloading a newly
  drawn, never saved model is untried.
- Check the result with `cargo run --release -p skpwright-cli -- verify`
  (also `model`, `mesh`). A box drawn this way read back as `{27.0.0}`,
  model revision 18.

## Commands

- Build/test: `cargo test --workspace --release`
- Lint: `cargo clippy --workspace --all-targets -- -D warnings` (kept clean on current stable); also with `--features skpwright/mutation`
- Mutation matrix (release rules vs the checkpoint sets): `cargo test --release -p skpwright --features mutation --test mutation`
- Verify grammar + reference parser: `./scripts/verify.sh`
- Analyze bytes: `python3 tools/skptool.py <cmd> corpus/2017/<file>.skp`
  (Python tooling is stdlib-only)
- Test against local production-scale files (never committed): `SKPWRIGHT_EXTERNAL_MODELS=<dir> cargo test --workspace --release`
