# Legacy years on the shared 2017 core

Design for reading and writing every CArchive-container release (3 to 8,
2013 to 2017) through the one grammar that serves release 17 today, with
release-specific code and spec text only for what the bytes show to
differ. The order of work is 2016, 2015, then 2013/2014, then 8, 7 … 3.

## 0. What the evidence and the code say

Checked by reading the code and probing bytes (offsets in committed files):

- `file17.rs` is already a release-agnostic grammar in all but five
  places. Every layout is one function over the symmetric codec `Ar`
  (`ar17.rs`); the only release-specific facts it encodes are the
  persistent-id field (`Ar::pid`, called from `pre()` and `layer()`),
  the five root words (`File17.root: [u32; 5]`), the two 3-byte zero
  runs of an entity container (`Space.a3`, `Space.b3`), the `u16` before
  the scene list (`File17.scenes_pre`), and the classification-schema
  list (`File17.schemas`). Class tags are learned per file, schema
  numbers are written from the file's own `CVersionMap` (`File17::write`
  → `Ar::set_schema`), and in-stream schemas that differ from the map are
  kept (`File17.declared`). Nothing in a layout branches on a class's
  schema number.
- The spec's §14 deltas map onto exactly those places. 2016 vs 2017: pid
  fields absent, 3 root words instead of 5 (`corpus/2016/box.skp` 0x7b7:
  `02 00 00 00 b0 04 00 00 06 00 00 00 ff ff …`; 2017 0x7bb holds the
  next pid and a zero before `ff ff`), 2-byte zero runs, no `u16`
  before the scenes, CLayer without its second pid. 2015 = 2016 with
  `CSketchUpModel` 24. 2014 = 2015 with `CArcCurve` 2. 2013 = 2014 minus
  the three `CSchema*` classes, minus the 16-byte instance GUID
  (`Instance17.guid`), minus the schema list: the `CSchemaZipFile` of
  `corpus/2014/box.skp` is the last object in the file (u32 `1` at
  0x11676, ZIP from 0x11746 for 59619 bytes = EOF 131113), so the 2013
  tail simply ends at the anti-aliased-textures byte. Release 8 = 2013
  with `CArcCurve` 1. Releases 3 to 7 change bodies: the first stream
  difference of each boundary lies in a named class (§14), and the root
  words are two in releases 3 to 5 (`corpus/3/box.skp` 0x5e9: `02 00 00
  00 b0 04 00 00 ff ff`) and three from release 6.
- The 0.5/0.65 display-settings value (§14) is `xray_opacity`
  (`settings.rs` `RO_FIELDS`, offset 179): a value the `Model` carries,
  so the writer needs no release rule for it.
- `Model::parse` (`model.rs` 353–387) sends every non-`{17.` version to
  `parse_walk`; `doc17::grammar` (`doc17.rs` 43–58) refuses them with
  "the grammar is that of release 17", which `verify_both.rs`
  `an_older_file_is_named_as_such` asserts for all 90 checkpoint files.
  `Document17::open` keys its setters by pid and skips pid 0; a 2016
  file read today would have no editable entity.
- Evidence sets. Full 92-file same-session saves exist read-only in
  `skpwright-evidence/years-run/saves/{2013,2014,2017}` and
  `v8run/{3,4,5,6,7,8,2013}`. **No full 2015 or 2016 set exists
  anywhere persistent**: `report/adj_2014_2015.json` and
  `adj_2015_2016.json` (92 entries each) survive from a scratchpad run,
  but the files were never committed (git history holds only the 18
  checkpoint files). The classifier tools (`tools/vmap.py`, `vdiff2.py`,
  `ydiff.py`, `adj.py`, `gate.py`) survive and are reusable.

## 1. The grammar, parameterised by a `Release`

New module `crates/skpwright/src/release.rs`, re-exported as
`skpwright::Release`:

```rust
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Release(u8);               // 3..=8, 13..=17; ordered by number
impl Release {
    pub const R3..R8, R2013..R2017;
    pub fn of_version(s: &str) -> Option<Release>;   // "{16.0.1}" → R2016
    pub fn number(self) -> u8;
    pub fn version_string(self) -> &'static str;     // the string the writer puts in the header
    pub fn grammar(self) -> bool;                    // file17 has every layout of this release
    // layout predicates, one per measured difference (§14):
    pub fn has_pids(self) -> bool            { self >= R2017 }
    pub fn root_words(self) -> usize         { match n { 3..=5 => 2, 6..=16 => 3, _ => 5 } }
    pub fn space_pad(self) -> usize          { if self >= R2017 { 3 } else { 2 } }
    pub fn has_scenes_pre(self) -> bool      { self >= R2017 }
    pub fn instance_has_guid(self) -> bool   { self >= R2014 }
    pub fn has_schema_list(self) -> bool     { self >= R2014 }
    pub fn version_map(self) -> Vec<(&'static str, u32)>;  // Appendix C, by delta
}
```

Rules:

- **One predicate per measured difference, named for the field, never
  for the release.** A layout says `if ar.release().has_scenes_pre()`,
  not `if release == 2017`. New predicates are added as releases 7 … 3
  are decoded (`rendering_len`, `has_styles` (≥ 6), `has_attributes`
  (≥ 4), `has_ftc` (≥ 4), `has_camera_class` (≥ 4), …); each cites the
  §14 item it implements.
- **The version map is one table plus deltas, as §14 states it.**
  `build17::VERSION_MAP` (the 2017 list) moves to `release.rs` as the
  base; a `const DELTAS: &[(Release, &[(&str, Option<u32>)])]` applies
  cumulatively downward (`None` removes a class; the list stays
  alphabetical, which is the order every release uses). A unit test
  asserts `Release::version_map(r)` equals `skpwright::inventory` of
  `corpus/<r>/box.skp` for every release, order included.

Codec (`ar17.rs`): `Ar` gains `release: Release`; `Ar::reader(d, pos,
release)`, `Ar::collector(d, pos, release)`, `Ar::writer(release)`,
`Ar::release()`. `Ar::pid` becomes a no-op in both directions when
`!release.has_pids()` (reads nothing, writes nothing, leaves the value):
the persistent id joins the big-tag escape and string escalation as a
protocol fact the codec owns, so `pre()` and `layer()` need no change.
`Collected` gains `release` so `read17::entity` can see it.

Grammar (`file17.rs`):

- `File17` gains `pub release: Release`. `read_with` parses the header
  with `crate::header::parse_header` before building the `Ar`, derives
  the release, and refuses one with `!grammar()` using the `UNSUPPORTED`
  prefix and a message naming the release and the releases the grammar
  covers (this replaces the guard in `doc17::grammar`, which is deleted).
  `write` builds `Ar::writer(self.release)`.
- `archive()`: `for v in f.root[..rel.root_words()]`;
  `ar.u16(&mut f.scenes_pre)` under `has_scenes_pre`; `ar.ptrs(&mut
  f.schemas)` under `has_schema_list` (writing a non-empty `schemas`
  into a release without the list is an error, the builder never does
  it). `space()`: `ar.bytes(&mut v.a3[..rel.space_pad()])`, same for
  `b3`. `Body::Instance`: `ar.bytes(&mut v.guid)` under
  `instance_has_guid`. Field types do not change; the arrays keep their
  2017 size and unused bytes stay zero.
- `Default for File17` keeps `release: R2017`, `version: "{17.3.116}"`.

Reader (`read17.rs`): `entity(b, f, release)` — when `!has_pids()`,
every entity's `pid` is its store-map slot (`Frame.id`), never 0.
Everything downstream (`Document17::open` sites, scene `hidden_entities`,
dimension anchors, `instance_names`) keys by pid and keeps working; the
ids are unique within a file and stable across re-reads of the same
bytes. This synthesis lives in model building, not in the grammar:
`File17` stays a faithful byte model (its `Pre.pid` stays 0).

Dispatch (`model.rs` `Model::parse`): `Release::of_version(&hdr.version)
.is_some_and(Release::grammar)` selects `parse_grammar`; otherwise
`parse_walk` as today. A grammar failure still falls back to the walk
with `Diagnostic::WholeFileRefused`. `walk2.rs`, `entity.rs`, `walk.rs`
and `extract.rs` are not touched: they serve only files the grammar
refuses.

Builder (`build17.rs`): `from_model(model)` becomes
`from_model_for(model, release)` (`from_model` = `R2017`). `Builder`
carries the release; `build()` sets `f.release`, `f.version` (the
model's own `{17.*}` string is kept only when the target is 2017, as
now), `f.version_map` from `release.version_map()`, and skips `schemas`
when `!has_schema_list()`. Pid allocation stays as it is: the codec
drops pids for releases without them, and `root[3]` is never written
there.

## 2. Verification

The 2017 proof is "every corpus file reproduces byte for byte, and the
model equals the oracle"; it extends by making every release-dir a
first-class input and keeping the 92-file sets opt-in.

- `file17.rs` test `every_2017_file_round_trips_byte_for_byte` →
  `every_grammar_release_file_round_trips_byte_for_byte`: `files()` adds
  `corpus/<r>` for every `r` with `grammar()`, and every `.skp` two
  levels under `SKPWRIGHT_YEARS_DIR` (the evidence checkout's `years-run`:
  `saves/<year>/*.skp`, `v8run/<release>/*.skp`), bucketed by header
  version and filtered to grammar releases. `is_2017` → `is_grammar`.
- `verify_both.rs`: `corpus()` adds the grammar release dirs;
  `an_older_file_is_named_as_such` iterates only `!grammar()` releases
  and is deleted when none remain. `version_hardening.rs`:
  `pre_2017_versions_parse_with_diagnosed_degradation` asserts
  `Diagnostic::WholeFile` and no desync for grammar releases, the old
  assertions for the rest; `every_older_file_reads_without_panicking`
  keeps its nine-name checkpoint assertion unchanged (no legacy release
  writes pids, so `pid-stress.skp` never joins a set).
- New `crates/skpwright/tests/years.rs`: for every grammar release and
  checkpoint file, (a) `Model` ≡ the 2017 original by content through
  `common::assert_equivalent_geometry/_settings/_curves` with pids
  ignored (as the 2026 twins are compared), plus the per-release
  allowances of §4 below; (b) `Document17::from_model_for(Model(2017
  file), r)` verifies, reads back equivalent, and reports `release() ==
  r`; (c) a 2016 → Model → 2016 → Model round trip is equivalent. With
  `SKPWRIGHT_YEARS_DIR`, (a) and (b) run over the full sets.
- `oracle.json` / `differential.rs` stay 2017-only: the frozen reference
  has no geometry for other releases, and the twin equivalence plus
  `corpus/model/<name>.dae|.json` (keyed by name, serving every year)
  are the oracle for them.
- `scripts/verify.sh`: `tools/ksy_validate.py` and `walk_validate.py`
  take every file of every checkpoint set, not only each `box.skp`. The
  class-catalogue check (`class_tiers.rs`) gains Appendix C (§3).
- Acceptance by SketchUp: `resave17.rs` accepts any grammar release in
  the `-resaved` pair; written 2016/2015 (later 2013/2014, 8) files are
  opened and save-copied by SketchUp Make 2017 through the
  `sketchup-make-2017` skill, and the re-save must read equivalent.
- The public repo holds checkpoint sets only. The full sets are read
  from `SKPWRIGHT_YEARS_DIR`; the missing 2015/2016 sets are regenerated
  into the evidence repo (WP0) with a same-session 2017 baseline kept
  beside them.

## 3. Spec and grammar as deltas

`docs/SKP_FORMAT.md`:

- §14 is restructured, numbering preserved: **14.1 Releases** (one table:
  release, version string, header offsets, classes in the map, grammar
  status); **14.2 The 2013–2017 family** — the deltas rewritten as
  numbered rules, each naming the §4/§5/§7/§8 field it toggles with the
  offsets already cited (R1 pids, R2 root words, R3 container zero
  runs, R4 scene-list `u16`, R5 CLayer second pid, R6 instance GUID, R7
  schema list, R8 `CSchema*` classes, R9 schema numbers); **14.3
  Releases 3 to 8** — the existing per-boundary text, each boundary
  turning into rules as it is decoded; **14.4 Byte probes**.
- The field tables of §4, §5.1, §7.2, §8.3 get a release note on each
  conditional line (`release 17 only (§14 R1)`, `from 2014 (§14 R6)`).
  No section is copied.
- New **Appendix C, schema numbers by release**: class × release, the
  rendering of `Release::version_map`; `class_tiers.rs` checks it
  against `inventory()` of every `corpus/<r>/box.skp`. Appendix A keeps
  its 2017 column.
- Find-it-fix-it, with evidence: §14's 2013/2014 item says the
  `CSchemaZipFile` is inserted "before the scene list"; the bytes put it
  at the end of the file (above). Corrected in WP5.

`ksy/skp.ksy`: a `release` instance on the root (`version.value`:
first character after `{` is `1` for 13–17, else a single digit;
`substring(…).to_i`), then version-conditional fields: `entity_preamble`
`pid_mask`/`pid_bytes` `if: _root.release >= 17`;
`component_instance_body.guid` `if: _root.release >= 14`; a doc block
pointing at §14. The top-level `doc` names the releases covered.
Find-it-fix-it: `clayer_body.hidden` is `u4` where the bytes are `u8
hidden, u16 0, pid` (mask 0 on authored files); split it and make the
pid conditional.

## 4. Model and API

- `Model` gains no field. `Model::release(&self) -> Option<Release>`
  derives from `version`; `container` stays `Carchive2017` for every
  CArchive release (renaming the variant would break the API for a
  label). SDK.md documents: for a release before 2017, `pid` is the
  store-map slot — unique and stable for that file, not across
  SketchUp saves.
- Writing: `Document17::from_model_for(model, release)` and
  `from_model_for_with(model, release, env)`; `from_model`/`_with` keep
  meaning 2017. `Model::write_as(path, release)`. CLI: `convert --to
  <release>` takes `2026`, `2017`, `2016`, … `3` (grammar releases only;
  others are refused naming the covered set). C ABI:
  `skpwright_write_release(m, path, release: u32)`. `skpwright id` prints
  the release and whether the grammar covers it.
- Downgrade is a report, not a refusal (`Document17::notes()`), one note
  per loss: ids when `!has_pids()` ("persistent ids are not stored by
  release N; SketchUp assigns new ones"), instance GUIDs when
  `!instance_has_guid()`, classifications when `!has_schema_list()`,
  and, from release 7 down, whatever a decoded boundary shows a release
  cannot hold (styles and watermarks before 6, UV placements and
  attribute dictionaries before 4). References survive every downgrade:
  scene hidden-entity lists and annotation anchors are object pointers
  in the file, not pids.
- Reading older releases: 2016/2015 lose nothing but stored ids; 2013
  and 8 additionally read empty instance GUIDs and no classifications.
  A 2016 model written as 2017 keeps its slot ids as pids
  (`Pids::keep`), which SketchUp accepts (ids need only be unique).

## 5. Work packages

Every package ends with the full gate (`cargo test --workspace
--release`, `cargo clippy --workspace --all-targets -- -D warnings`,
`./scripts/verify.sh`) and the standing adversarial review (grammar and
codec packages at the full shape; docs and CLI packages at the
Haiku-finder tier). No package runs git; the lead commits.

| # | package | model | depends on | acceptance |
|---|---|---|---|---|
| WP0 | Regenerate the 2015 and 2016 full sets: drive SketchUp Make 2017 over all 92 `corpus/2017` files (one open document, save-copy as 2015, 2016 and a 2017 baseline) into `skpwright-evidence/years-run/saves/{2015,2016,2017-b}`; run `tools/adj.py` 2015↔2016 and 2014↔2015 | Haiku (driving, fixed script); Sonnet checks a surprising FAIL | Kurt's desktop and his OK to write into the evidence repo | 92 + 92 files, `skpwright id` gives `{15.0.1}`/`{16.0.1}`; the adjacency classifier reproduces the vmap-only result of the saved reports |
| WP1 | `Release` + parameterised codec and grammar, 2017 unchanged: `release.rs`, `Ar.release` and `pid` no-op, `File17.release`, conditional fields in `archive`/`space`/`Instance`, `read17::entity` slot ids, `Model::parse` dispatch, `doc17::grammar` guard removed, `from_model_for`; `grammar()` true for 17 only | Opus | — | gate green; every 2017 file still byte-identical; `version_map(r)` == `inventory(corpus/<r>/box.skp)` for all ten releases |
| WP2 | Turn on 2016 and 2015: `grammar()` true for 16, 15; round-trip test over `corpus/2015`, `corpus/2016` (+ `SKPWRIGHT_YEARS_DIR`); fix what the round trip names; `years.rs` (a)–(c); `version_hardening`/`verify_both` updates | Opus | WP1 | 18 checkpoint files byte-identical; each ≡ its 2017 original by content; 2016 and 2015 files written from every 2017 corpus model verify and read back equivalent |
| WP3 | API and tools: `from_model_for(_with)`, `Model::write_as`, `convert --to <release>`, `skpwright_write_release`, `id` output, SDK.md | Sonnet | WP2 | CLI tests for each `--to`; refusal message names covered releases |
| WP4 | SketchUp acceptance of written 2016/2015: write the checkpoint models as 2016 and 2015, open and save-copy each in Make 2017, compare through `resave17.rs` extended to any grammar release | Haiku (driving) + Sonnet (comparison, triage) | WP2, WP3 | every written file opens; every re-save reads equivalent to what was written; `SKPWRIGHT_RESAVE17_PAIRS` run recorded |
| WP5 | Spec and grammar for the family: §14 restructure, release notes on §4/§5.1/§7.2/§8.3 lines, Appendix C + `tools/version_maps.py` (new) + `class_tiers.rs` extension, the "before the scene list" correction, ksy `release` instance and conditional fields, `clayer_body` fix, `verify.sh` over all checkpoint files, corpus READMEs | Sonnet (text, ksy) + Haiku (table rows, README rows, offsets check) | WP2 | `verify.sh` green on all 90 + 92 corpus files; `class_tiers` passes for all releases; every offset cited is in a committed file |
| WP6 | 2013 and 2014: `instance_has_guid`, `has_schema_list`, the three class deltas; round trip over `corpus/2013`, `corpus/2014`, `saves/2013`, `saves/2014` (202 files); downgrade notes for GUIDs and classifications; `years.rs` allowances; Make 2017 acceptance of written 2013/2014 | Opus (grammar) + Haiku (driving) | WP2 | all files byte-identical; ≡ twin minus GUIDs/classifications; written files open and re-save equivalent |
| WP7 | Release 8: version string, `CArcCurve` 1; round trip over `corpus/8` + `v8run/8` (101 files) | Opus | WP6 | as WP6; the spec's "reopened describes the same model" claim re-checked on the written files |
| WP8 | Release 7: Haiku runs `vdiff2`-style classification over `v8run/7` vs `v8run/8` (92 pairs) to localise `CRenderingOptions` 35→36 (expected: the 206-byte block), `CViewPage` 11→12, `CBackgroundImage` 9→10; Opus adds predicates (`rendering_len`, scene fields) and layouts; spec 14.3 boundary → rules | Haiku (classifier) + Opus (layouts) + Sonnet (spec) | WP7 | 101 files byte-identical; content ≡ twin with the losses the boundary shows, each a `notes()` entry |
| WP9 | Release 6: `CAttributeNamed` 0 (the `four`/`tail` bytes), `CComponentBehavior` 4, `CBackgroundImage` 1, `CRenderingOptions` 32, `CSketchUpModel` 18; same shape as WP8 | Haiku + Opus + Sonnet | WP8 | as WP8 |
| WP10 | Release 5: no `CSkpStyle`/`CWatermarkManager`/`CBackgroundImage` (document tail without styles), `CCamera` 4, `CDib` 2, `CDimensionLinear` 4, `CSkFont` 0, `CTexture` 4, `CViewPage` 9, `CRenderingOptions` 28, `CSketchUpModel` 12, two root words; in-stream `CDib` schema 3 against the map's 2 goes through `declared` | Haiku + Opus + Sonnet | WP9 | as WP8; `has_styles` downgrade notes |
| WP11 | Release 4: `CComponentInstance` 3, `CDrawingElement` 8, `CRenderingOptions` 25 | Haiku + Opus + Sonnet | WP10 | as WP8 |
| WP12 | Release 3: no attributes, camera class, `CFaceTextureCoords`, `CPageList`; `CEntity` 2, `CLayer` 1, `CCurve` 3, `CConstructionLine` 0, `CThumbnail` 0, `CViewPage` 6, `CComponentBehavior` 3, `CRenderingOptions` 22, `CSketchUpModel` 10 | Haiku + Opus + Sonnet | WP11 | as WP8; UV and attribute downgrade notes |
| WP13 | Close-out: `an_older_file_is_named_as_such` deleted, DEVELOPMENT.md/CLAUDE.md acceptance state, README, `docs/WRITING.md` tables, CHANGELOG entry | Sonnet + Haiku | WP12 | docs name no unsupported CArchive release; gate green |

WP0 can run in parallel with WP1; WP3/WP5 in parallel after WP2; WP6
onward are sequential because each boundary's predicates build on the
previous release's layouts. Fable's part is this document, the forks
below, and re-planning when a boundary from WP8 down shows a structure
the predicate model cannot express.

## 6. Decisions and risks

Decisions taken here (auditable):

1. **Synthesised ids for pid-less releases are the store-map slot.** The
   alternative (pid 0 everywhere) breaks `Document17` setters, scene
   hidden-entity lists and anchors in the `Model`, all keyed by pid.
   Slot ids are unique and reproducible per file; written to 2017 they
   become real pids. Documented in SDK.md, not hidden behind a flag.
2. **No new `Model` field; `Model::release()` is a method.** Avoids
   another struct-literal break (SDK.md records the 0.5.0 one) and the
   string is the source of truth the readers already set.
3. **`Container::Carchive2017` keeps its name.** It is the same
   container for every release 3 to 2017; `Release` carries the layout.
4. **Predicates, not release comparisons, in layouts**, so a release's
   grammar is the set of §14 rules it satisfies and a new boundary adds
   rules rather than branches.
5. **Version strings written are the ones Make 2017's save-copy writes**
   (`{16.0.1}` …), the only observed strings. Reading accepts any
   `{16.*}` etc.
6. **The oracle for other releases is the 2017 twin and
   `corpus/model/`**, not an extended `oracle.json`: the frozen reference
   tools cannot be extended by rule.
7. **`Ar::pid` is a codec no-op for pid-less releases** rather than a
   branch in every layout: the id field is a protocol fact like string
   escalation.
8. **Downgrade reports, never refuses**, mirroring Make 2017's own
   save-copy (it drops classifications and GUIDs silently; we list them).

Risks:

- Only Make 2017's save-copy output is observed for releases ≤ 2016. A
  file saved by SketchUp 2013–2016 itself may hold structures Make 2017
  never writes (e.g. a classification schema in a real 2014 file). The
  grammar refuses what it cannot frame and names it, so the failure
  mode is a refusal, not a misread; `SKPWRIGHT_WRITE_MODELS`-style opt-in
  runs on any such files are the mitigation.
- Whether SketchUp 2016/2015 (the applications) open our files is
  unverifiable here; Make 2017 opening them is the oracle available.
- The 2015/2016 full sets must be regenerated (WP0); until then WP2
  rests on 18 checkpoint files plus the saved reports' conclusion that
  `box.skp` shows every rule and the other 91 add counts only.
- Releases 3 to 7 may show a structure the predicate model cannot
  express (a class present in one release only, with its own object
  layout). That is still one layout function and a `Body` variant, not
  a second grammar; the risk is schedule, not design.
- The Kaitai `release` expression must compile under the pinned
  compiler (`tools/compile_ksy.js`); the fallback is a `release` derived
  from the version record's byte length and first digit.
- `CDib` schema 2 (releases ≤ 5) may lack the JPEG quality word; WP10
  must measure it before touching `dib()`.
- `walk2`/`entity.rs` stay as the fallback for refused files only; they
  never learn the new releases, which is intended (the grammar is the
  reader) and must be stated in DEVELOPMENT.md.
