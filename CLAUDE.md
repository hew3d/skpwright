# Skpwright — Agent Instructions

## What this project is

A **clean-room** specification and reader for the SketchUp `.skp` format,
for which no public spec exists. The deliverable is the stream container of releases 3 to 8 and
2013 to 2020 (`{3.x}` to `{20.x}`, spec §2–§14, laid out as release 2017
writes it with §14 deriving the others) and the 2026 container of
releases 2021 to 2027 (`{21.0.339}` to `{27.0.267}`, revisions 8 to 18,
spec §16, with §16.17 to §16.26 for the features added after 2017 and
§16.27 for what each build writes). Releases 2021 to 2025 are read from
third-party saves (`corpus/2021` to `corpus/2025`) and written per
release (README support matrix). Both containers are
first-class; both readers must produce the same `Model`.
Deliverables: the format spec (`docs/SKP_FORMAT.md` + `ksy/skp.ksy`), the
Rust SDK (`crates/skpwright` + CLI + C ABI), the JavaScript and Python
packages (`bindings/`), the website with its in-browser converter
(`site/`), and the evidence corpus.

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
   `cargo test --workspace --release --exclude skpwright-api-tests` (plus `-p skpwright-api-tests`) and `scripts/verify.sh` green on
   the whole corpus. COLLADA exports are ground truth for coordinates,
   connectivity, material RGBA, and UVs (a 1 m box must yield 8 vertices
   / 12 edges / 6 faces).
4. **Public writing style.** Docs, comments, and commit messages are
   concise, impersonal, and independent of dates. Conventional Commits
   titles; no AI attribution or co-author trailers in commits.
5. **The guiding rule.** Skpwright must handle any file that SketchUp
   handles, even if the file is technically not correct. It knows what
   is invalid and accepts it the way SketchUp does. `Model::validate`
   reports what is invalid; `probes/` holds what SketchUp was seen to
   do with it.

## Layout

```
corpus/2027/         one-change files saved by SketchUp 2027, one per post-2017 feature (README lists purposes)
corpus/2026/         the 2026 corpus: 2017 corpus models saved by SketchUp 2026 (README lists purposes)
corpus/2017/         authored minimal pairs (README lists purposes)
corpus/3/ … 8/ 2013/ … 2016/ 2018/ … 2020/   SketchUp releases 3 to 8 and 2013–2016, 2018–2020 saves, one directory per release, each holding the checkpoint set (corpus/README.md)
corpus/2021/ … 2025/ third-party saves of SketchUp 2021 to 2025, whole and unmodified, under their own licenses (each README lists origin, license, hash, label, revision, rules witnessed)
corpus/saves-2021-2025.sha256   hashes of 267 more confirmed saves of 2021 to 2025, not committed (opt-in test, SKPWRIGHT_SAVES21_DIR)
corpus/saves-2026.sha256   hashes of the 92 confirmed saves of 2026 behind the release 26 rows, not committed (opt-in test saves26, SKPWRIGHT_SAVES21_DIR)
corpus/real-files.sha256   hashes of 44 files that witness a candidate rule of spec §18, not committed (opt-in test real_files, SKPWRIGHT_CENSUS_DIR)
corpus/builds.sha256   hashes of five stream files of unusual builds, not committed (opt-in test, SKPWRIGHT_BUILDS_DIR)
corpus/model/        ground truth keyed by 2017 file name: .dae (COLLADA), .json (content dump)
corpus/truth/        what SketchUp Make 2017 reports about each stream file of releases 3 to 2017, the Make 2017 pairs and theater-2017: 313 gzipped content dumps, the oracle for the public getters (README; format in tools/truth_check.py)
corpus/third-party/  the benchmark model in both containers (stream and 2026)
corpus/pairs/        the one-change pairs the spec cites as Make 2017 / web-app pairs (README maps each)
probes/              what SketchUp did with invalid content: the manifest of probe files and SketchUp's saves that show a change (README; spec §17). Outside corpus/ so that nothing walking the corpus reads a broken file
docs/                SKP_FORMAT.md (the spec — read first), SDK.md, DEVELOPMENT.md
ksy/                 skp.ksy — Kaitai grammar (header + record catalogue)
crates/              skpwright (core), skpwright-cli, skpwright-capi
bindings/            wasm (the npm package), python (the Python package); outside the workspace
site/                the website: a static Astro project with the in-browser converter
tools/               Python instruments; frozen reference parser (differential oracle); saves_facts.py and build_table.py measure the build table from a collection of saves
scripts/verify.sh    Kaitai + reference-parser verification
scripts/ci.sh        the whole CI pipeline, the file GitHub's workflow runs
scripts/ci-local.sh  runs ci.sh on a clean copy of a commit: an Ubuntu container here, a Mac over ssh
scripts/dist/        release build and publish scripts (docs/DEVELOPMENT.md, "Releasing")
```

## Format facts to keep straight (details in docs/SKP_FORMAT.md)

- The whole payload is ONE MFC `CArchive` from 0x50 with a single shared
  1-based store map; back-references are GLOBAL and the pre-model slot
  base is calibrated per file from structural anchors (§4s / spec §3.2).
- Every entity body starts `<attr-container ptr> <pid mask> <pid>`.
- A dictionary holds nested dictionaries in both containers: in a stream
  file on the `CAttributeNamed`'s own attribute pointer, stored before
  its name and entries (spec §10.5); in a 2021+ file in its `0x36b0`
  record, or as nested XML for a material (§16.8, §16.6). They read into
  `Dictionary::children`, 16 levels at most.
- Coordinates are f64 inches; `1 m = 39.37007874015748"`.
- A face's outer loop runs counter-clockwise about its normal and a hole
  clockwise, in both containers and in the `Model`. A curve's members
  are given in chain order from its first end, which a 2021+ file names
  and a stream file implies (spec §6.3, §6.4).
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
  `corpus/2027/rev-*`, `n-*`). Meta `0x73` is a second gate: 1 opens, 1000
  is refused (two files).
- The 2021+ container has one record layout. Releases differ by BUILD,
  not by revision alone, in which records, meta values, XML names and
  style items a file holds (revision 17 names two record sets). The
  rules include the five records every 2027 save holds (`records-27`)
  and the two preview rules (`material-thumbnail`, `layer-preview`). The
  build table (`builds.rs`, spec §16.27) has a row per (label, revision,
  desktop or web line). The reader has no revision branch and reads by
  absence; the writer follows a row. Public rows: 2021 `{21.1.332}` r11,
  2022 `{22.0.354}` r13, 2023 `{23.1.315}` r13, 2024 `{24.0.594}` r14,
  2025 `{25.0.634}` r17, 2026 `{26.2.0}` r17 (web), 2027 `{27.0.267}`
  r18. By content the writer picks `{26.2.0}`, or `{27.0.267}` for a
  feature first seen at 27.
- A model read from the 2021+ container carries values the public model
  has no field for in the hidden `Model::carried`; the writer uses each
  only while its owner (position, name, content) is as read, else the
  row default (`docs/WRITING.md`).
- Only a confirmed save is evidence for a release (definition in spec
  §16). A count over the pinned saves is cited as "N of 267 confirmed
  saves outside the corpus"; a pinned file is never named, and a
  third-party file's stored path is never quoted.
- Post-2017 features (spec §16.17–§16.26): hatch patterns, layer
  folders, line styles, physically based materials, environments, the
  coordinate reference system, snaps, procedures. They read into
  `Model.features` (`features.rs`, `archive_read_features.rs`, `archive_build_features.rs`); most of
  their state is archive XML (`hatchpatterns/`, `environments/`,
  `materials/`) beside a few `model.dat` records. A field authored once
  is a candidate. First releases: current-settings style, its modified
  flag and layer line styles 2021; layer folders and page extras 2022;
  physically based materials 2025; the rest 2027.
- Releases 2018 to 2020 are the stream container (spec §14.5): the 2017
  layout plus a section plane's name and symbol, a tail count, bytes in
  the display settings, a layer's line-style pointer, the list of twelve
  dash patterns and the layer-folder list after the active layer.

## Method

- A getter is right when it gives what SketchUp reports for the file
  (`corpus/truth`). A dump is no evidence for a byte layout: a fix found
  through one still cites the corpus file and offset. A mismatch is
  fixed, given a rule with its reason on the table row, or listed as a
  named candidate; none is left unexplained (`docs/DEVELOPMENT.md`,
  "The content dumps").
- Diff minimal pairs, but byte-diffs only align for same-length in-place
  edits; structural changes shift all later offsets — anchor on typed
  exact coordinates searched as f64 inches instead.
- A stream-container structure is a layout in
  `crates/skpwright/src/stream_file.rs`: the grammar reads the whole file and
  writes it back, so a layout is right when every file that holds the
  structure reproduces byte for byte. The model is built from the
  grammar (`stream_read.rs`); `walk2.rs` + `entity.rs` serve only files the
  grammar refuses. For the 2026 container: `tools/skp26.py` (+
  `skp26_check.py` against the 2017 decode), ported in `archive_read.rs`.
  `tools/skp26_dump.py` prints one archive file's entries, meta records,
  history and style items.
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
back byte for byte, the written files of every release up to 2017 were opened and re-saved by SketchUp Make 2017, and each re-save differs from the written file only where Make 2017 changes a file SketchUp itself saved: the style, model dictionaries and flags it adds to a file of releases 3 to 6, the instance GUID, dimension font and scene style it fills in, a texture's average color it recomputes, and the curves it drops from a release 3 file; the
mutation test shows the committed files detect every per-release rule
that reading them or writing them back consults. Every 2017 corpus file but `section-plane-deactivated.skp`, `attr-nested.skp`, `component-glued.skp`, `print-scale.skp` and `watermark-times.skp` has a 2026 twin. Every
twin (and theater-2026) reads equivalent to its 2017 original (geometry, scene, materials, layers,
UVs, scenes, guides, document settings, and `attributes` apart from the
area and volume keys and the engineering length format the conversion
changes; `images` differ by design), and
theater-2026 meets the theater
COLLADA oracle. The stream-container reader also reads production-scale
models beyond the corpus, checked by the opt-in
`crates/skpwright/tests/external_models.rs` against local third-party
files, and refuses the rest with a typed error. The checkpoint sets of releases 2018 to 2020 read whole and write
back byte for byte, and the files written for those releases and for the
post-2017 features were opened and re-saved by SketchUp 2027 with
matching content apart from the thumbnails it regenerates. Five real
stream files outside the corpus, pinned by hash and not committed, read
whole and repack byte for byte under the opt-in test (spec §2, §10.5,
§14.6: a stream body labelled 21, a 2020 build without the group block,
an early release 7 build, 8-bit strings at release 3, value type
`0x14`); their rules are candidates, held by synthetic tests. The committed
saves of 2021 to 2025 read whole with no diagnostic, verify and repack
byte for byte; each rebuilt from its content at its own row, and at
every row with identical rules, keeps its rule values and content; a
file written for each release 2021 to 2027 from the 2017 corpus models
conforms to its row; the mutation matrix over (rule, row) shows the
committed saves detect every cell not listed by name in the test; the
267 pinned saves pass the opt-in tests; and the SketchUp web app opened
a committed save of each release 2021 to 2025, rebuilt at its own row,
and files written for 2026 and 2027 with no error or integrity warning,
the downloads of the rebuilds matching their controls in content
(spec §16.28, `docs/DEVELOPMENT.md`). `corpus/2017/attr-nested.skp` and
the web app's conversion of it, `corpus/2027/attr-nested.skp`, read to
the same dictionary trees at every level; each keeps them through a
rebuild in either container, an edit, a move and a rename; and the
blocks and the material XML generated from the trees equal those the
twin stores. The web app opened that file written for 2027, written
back as 2017, and the twin with an edited entry, with no error or
integrity warning, and each download holds every level. The public
getters give what SketchUp Make 2017 reports for each of the 313 dumped
stream files, value by value, and for 217 conversions of them against
the original's dump (`tests/read_truth.rs`); `read_truth_coverage.txt`
lists each getter as checked or not, with the reason,
`read_truth_gaps.txt` the 79 values SketchUp reports that no getter
gives, and the test's `CANDIDATES` the seven mismatches whose rule is
not proven (`corpus/truth/README.md`). The census
(`tests/census_corpus.rs`) writes every committed file at its own
release, an archive file at its own build row, and compares it with the
original leaf by leaf: no file differs but by a named difference or by a
value the write reports in a note. The same check over a collection of
real files is opt-in (`tests/census_collection.rs`), and what a rewrite
still does not keep is listed in spec §18.1.
Remaining unknowns: `docs/SKP_FORMAT.md` §15, §16.16.

## Driving the SketchUp web app

**The web app is SketchUp 2027, and it is the acceptance check.** A file
Skpwright writes is accepted when the web app opens it and its download
matches in content. The only SketchUp instances available are this web
app and SketchUp Make 2017. No newer desktop application exists here:
never plan a step that needs one. A Ruby console script runs in Make
2017, which saves the stream container only.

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

- The check to run when a change merges: `./scripts/ci-local.sh [--linux-only|--mac-only] [commit]`. It runs everything GitHub runs (`scripts/ci.sh`: format check, clippy twice, tests, mutation tests, the single-package stable-tier steps (clippy, api-tests, capi check, doc, semver-checks), `verify.sh` on Linux) on a clean copy of the commit, so commit first. The Mac run needs `SKPWRIGHT_CI_MAC` set to an ssh destination; exit 3 means nothing ran.
- Build/test: `cargo test --workspace --release --exclude skpwright-api-tests` (the api-tests crate runs alone as `cargo test --release -p skpwright-api-tests`: a workspace run turns `unstable` on and breaks its compile_fail doctests)
- Lint: `cargo clippy --workspace --all-targets -- -D warnings` (kept clean on the toolchain pinned in `rust-toolchain.toml`; a newer Rust is an edit to that file); also with `--features skpwright/mutation`
- Mutation matrix (release rules vs the checkpoint sets): `cargo test --release -p skpwright --features mutation --test mutation`
- Mutation matrix (build-table rules vs the saves of 2021 to 2025): `cargo test --release -p skpwright --features mutation --test mutation_builds`
- Verify grammar + reference parser: `./scripts/verify.sh`
- Getters against SketchUp's content dumps: `python3 tools/truth_check.py corpus/truth` (the dumps; no build), `cargo test --release -p skpwright --test read_truth` (`SKPWRIGHT_TRUTH_REPORT=<file>` lists every mismatch, `SKPWRIGHT_TRUTH_ONLY=<dir/name,...>` restricts the files)
- Analyze bytes: `python3 tools/skptool.py <cmd> corpus/2017/<file>.skp`
  (Python tooling is stdlib-only)
- Test against local production-scale files (never committed): `SKPWRIGHT_EXTERNAL_MODELS=<dir> cargo test --workspace --release --exclude skpwright-api-tests`
- Test against the pinned saves of 2021 to 2025 (never committed): `SKPWRIGHT_SAVES21_DIR=<collection root> cargo test --release -p skpwright --features unstable --test saves21 --test integrity_word --test nested_dictionaries`
- Test against the pinned saves of 2026 (never committed): `SKPWRIGHT_SAVES21_DIR=<collection root> cargo test --release -p skpwright --features unstable --test saves26`
- Census of the corpus (each file against its rewrite at its own release): `cargo test --release -p skpwright --features unstable --test census_corpus`; one file or directory by hand: `cargo run --release -p skpwright --features unstable --example census -- [--via] [--summary] PATH...`
- Census of a collection (never committed; Linux: one file per process, memory limit through `systemd-run`): `cargo build --release -p skpwright --features unstable --example census`, then `SKPWRIGHT_CENSUS_DIR=<root> cargo test --release -p skpwright --features unstable --test census_collection` (limits and exceptions in `docs/DEVELOPMENT.md`, "The census over a directory"; `--test real_files` reads the 44 pinned witnesses under the same variable)
- Test against the five pinned stream files (never committed): `SKPWRIGHT_BUILDS_DIR=<collection root> cargo test --release -p skpwright --features unstable --test builds_pinned` (and `--lib builds_tests` for the in-crate half)
- Compare the content of two files: `cargo run --release -p skpwright --features unstable --example compare -- [--saved] [--list] A B`
- Bindings (outside the workspace; relock both after a version change): `cargo test --locked --release --manifest-path bindings/wasm/Cargo.toml`, `node bindings/wasm/build.mjs`, `node --test bindings/wasm/test/*.test.mjs`; `maturin build --release --locked --manifest-path bindings/python/Cargo.toml --out target/wheels`, install the wheel, `pytest bindings/python/tests`
- Site (in `site/`): `pnpm install`, `pnpm build`, `pnpm check`, `pnpm test` (needs `cargo build --release -p skpwright-cli` or `SKPWRIGHT_CLI`, and Playwright's chromium, firefox and webkit). No `style` attribute, inline script or inline style in a page: the content security policy forbids them
- Release: `scripts/dist/host.sh` builds this machine's assets; the procedure is in `docs/DEVELOPMENT.md`
