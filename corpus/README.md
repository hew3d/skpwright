# Corpus

The evidence base for the format documentation and the test suite. Every
format claim in `docs/SKP_FORMAT.md` traces back to bytes in these files,
and the SDK's acceptance tests parse all of them.

## Layout

| directory | contents |
|---|---|
| [`2027/`](2027/) | Files saved by SketchUp 2027, each adding one feature of the 2026 container that did not exist in 2017 (hatch patterns, layer folders, physically based materials, environments and others) to one base model. Purposes in [`2027/README.md`](2027/README.md). |
| [`2026/`](2026/) | The 2026 corpus: the 2017 corpus models saved by the SketchUp web app (`{26.2.0}`), the 2026 container. Five 2017 files have no twin here: `section-plane-deactivated.skp`, `attr-nested.skp`, `print-scale.skp`, `component-glued.skp` and `watermark-times.skp`. Each file reads equivalent to its 2017 original, and the COLLADA-oracle tests run on both containers. |
| [`2017/`](2017/) | SketchUp 2017 (v17.3.116) files authored as minimal pairs, each isolating one format feature. Three of them witness values a rewrite keeps, which real files outside the corpus hold: `print-scale.skp` (the `Print.*` pairs of `NamedOptions`), `component-glued.skp` (a relationship of the model's own list; COLLADA export in [`model/`](model/)) and `watermark-times.skp` (two watermarks of one image, `watermark-source.png`, that differ in load time). |
| [`3/`](3/) … [`8/`](8/), [`2013/`](2013/) … [`2016/`](2016/) | SketchUp releases 3 to 8 and 2013–2016 saves, one directory per release: whole-file read and write coverage for every release (the grammar of spec §14 holds 3 to 8 and 2013–2020). Each holds the checkpoint set below, written by SketchUp Make 2017 from the same-named 2017 models; `3/` holds one more file, `attr-nested.skp` ([`3/README.md`](3/README.md)). |
| [`2018/`](2018/), [`2019/`](2019/), [`2020/`](2020/) | SketchUp 2018, 2019 and 2020 saves (spec §14.5), the checkpoint set below written by SketchUp 2027 with its save-copy option for the release, from the same-named 2017 models. |
| [`2021/`](2021/) … [`2025/`](2025/) | SketchUp 2021 to 2025 saves by third parties, the 2026 container, whole and unmodified: 6, 5, 4, 4 and 6 files. Each directory's README lists origin, author, license, sha256, label, revision and the build-table rules each file witnesses. See "Saves of 2021 to 2025" below. |
| [`saves-2021-2025.sha256`](saves-2021-2025.sha256) | The hashes of 267 more confirmed saves of 2021 to 2025 that are not committed. |
| [`saves-2026.sha256`](saves-2026.sha256) | The hashes of the 92 confirmed saves of 2026 behind the counts of the release 26 rows, not committed. |
| [`real-files.sha256`](real-files.sha256) | The hashes of 44 files that are not committed, each a witness of a rule the spec states as a candidate (spec §18). A line is a sha256, two spaces and a tag for the rule. |
| [`builds.sha256`](builds.sha256) | The hashes of five stream files that are not committed, each the one witness of a structure no committed file holds. See "Stream files pinned by hash" below. |
| [`model/`](model/) | Ground truth keyed by 2017 file name: `.dae` (SketchUp's COLLADA export) and `.json` (SketchUp's content dump). Serves every year's twin. See [`model/README.md`](model/README.md). |
| [`truth/`](truth/) | What SketchUp Make 2017 reports about each stream-container file of releases 3 to 2017, of `pairs/make2017`, `pairs/make2017-older` and `pairs/anchors`, and about `third-party/theater-2017.skp`: 313 content dumps as gzipped JSON, every property the console offers, nothing cut short. The oracle for the public getters. See [`truth/README.md`](truth/README.md). |
| [`third-party/`](third-party/) | A full-scale real production model used as the stress/validation benchmark. |

## Checkpoint set

A stream-container release other than 2017 is represented by ten files (eleven from 2018), not by
a twin of every 2017 file. The base set is the fewest 2017 models that
together exercise every feature the whole 2017 corpus exercises (every
class a file declares, every model feature SketchUp's content dump
shows, and the string-length escalation), proposed by
`tools/checkpoint_set.py` as a greedy cover with `box.skp` pinned first.
Admission beyond that cover is derived from coverage: a file joins a
release's set when the mutation test (`docs/DEVELOPMENT.md`) needs it to
detect a wrong per-release rule, or when it is the only committed model
whose content a rule's model-level reading depends on. A wrong rule is
detected when the grammar refuses a committed file or rewrites it to
other bytes, when the model read differs from the 2017 twin's, or when
writing the file back as its release changes.

| file | contributes |
|---|---|
| `box.skp` | the spec's reference model: faces, edges, a definition, the default layer and material |
| `annotation-order.skp` | dimensions, text, section plane, image, construction geometry, arcs and curves, groups with transforms and paint, soft/smooth/hidden edges, hidden and back-painted faces, textured and translucent materials, nested definitions, relationships |
| `single-line.skp` | the smallest records and non-default length units |
| `layers.skp` | several layers, one hidden |
| `instance-scaled.skp` | a mirrored instance transform |
| `geo-located.skp` | a manual geo-location |
| `face-with-hole.skp` | a face with an inner loop |
| `match-photo.skp` | a background image and a scene with a perspective camera |
| `long-name.skp` | a string past 255 characters |
| `render-aa-off.skp` | the only model whose anti-aliased-textures setting is not the default, so the only file whose model shows whether a release before 7 is read with that setting absent (the mutation test's write-back checks detect the same wrong rule from every file) |
| `section-plane.skp` | releases 2018 to 2020 only: a section plane with the name and symbol those releases hold, and the tail count of a model with one plane (2) |
| `layer-pagebehavior.skp`, `page-times.skp`, `camera-width.skp` | releases 2018 to 2020 only: a layer whose page behavior is 1 (the layer's last u32), a page with its own transition 1.25 s and delay 3.5 s (the page's two f64 before the matched photo, −1 when unset), a camera with an image width of 50 inches (the first f64 of the camera tail) |
| `guide-stipple.skp` | releases 2018 to 2020 only: four guide lines with dash patterns (`-`, `.`, `_`, `-.-`) in the first two bytes of the guide's tail |
| `layer-linestyle.skp` | releases 2019 and 2020 only: two layers with a dash pattern (`Dash`, `Dot`), the first holding the pattern object the list of twelve refers back to |
| `settings-dictionaries.skp` | releases 2019 and 2020 only, from the box model: a dictionary `d` whose entry `k` names its owner on the material, layer, scene, style and line-style lists, a style of the list, the current settings, the axes, the shadow settings, a line style, page `S1` and its display, shadow and axes settings, the display settings, and (2020) a layer folder `F`: the entity preambles of §4 and §16.8 |
| `edge-dashes-off.skp` | releases 2019 and 2020 only, from the box model: Styles ▸ Edit ▸ Edge Settings ▸ Dashes off, the display-settings byte 2019 adds at +7, and the style's changed flag |
| `annotation-defaults.skp` | releases 2019 and 2020 only, from the box model: Model Info ▸ Text ▸ Leader View Based and the Expert Dimension Settings Show radius/diam prefix off, Hide when foreshortened on, Hide when too small on (§10.11) |
| `layer-folder.skp` | release 2020 only: a folder holding a layer and a hidden subfolder with one, and a layer in no folder |
| `layer-folders-two.skp`, `layer-folders-nested.skp`, `layer-folder-hidden.skp` | release 2020 only: two top-level folders (one hidden, with two layers in the first), three folders nested with the middle one hidden, one hidden top-level folder |

`pid-stress.skp` joins a release's set only when that release writes
persistent ids, since its escalations (pid masks, the big-tag escape)
need them. The deltas the spec states for a release were measured on
same-session saves of every 2017 file, of which the checkpoint set is
committed (the full saves are pinned by `years-run.sha256`, see
`docs/DEVELOPMENT.md`); the spec cites offsets in committed files, and
marks † the few structures only a full save holds, naming that
manifest.

## SketchUp 2027 files

[`2027/`](2027/) is not a twin of the 2017 corpus. It holds files saved
by SketchUp 2027 (`{27.0.267}`, the 2026 container) from one base model,
the third-party `Chris` component and a unit cube, each adding one
feature that did not exist in 2017 or changing one setting of it: a
hatch pattern, a layer folder, a physically based property, an
environment, an ambient occlusion value, a page option. A feature that
needed an input file used a small one: a one- or three-line `.pat` file,
a 4x4 PNG, a 4x2 Radiance image. The files have no `.dae` or `.json`
ground truth in [`model/`](model/): the values each one was authored
with are in [`2027/README.md`](2027/README.md) and are asserted by
`crates/skpwright/tests/post2017_*.rs`, and spec §16.17 to §16.26 cites
the offsets. Some authoring attempts left no trace in the saved file and
have no file here (a diffusion image, an open group), which the spec
records as unknown (§16.16).

Beside them, the `rev-` files are one of those files or
`2026/box.skp` with one version field of the container changed (the
model revision, the header's revision byte or label, a `meta/meta.dat`
field), each with what SketchUp 2027 did on opening it, and SketchUp
2027's re-saves of the two sources; they pin the model revision of spec
§16.27 and are asserted by `crates/skpwright/tests/revision_archive.rs`.

## Saves of 2021 to 2025

[`2021/`](2021/) to [`2025/`](2025/) hold files this project did not
make: saves by SketchUp 2021 to 2025 that their authors published,
committed whole and unmodified under their upstream names. They are the
evidence for what each build of those releases writes (spec §16.27).
Only a confirmed save counts (the spec defines it), because any tool can
copy a version label. The picks put a committed file on both sides of
every rule of the build table where an admitted file exists, with a
desktop and a web save per release where both exist. The files of these
five directories are as small as that coverage allows, and none is over
1 MB: the largest is 535,398 bytes.

The files have no `.dae` or `.json` ground truth in [`model/`](model/)
and `scripts/verify.sh` does not cover them. Each reads with no
diagnostic, verifies, reproduces byte for byte, and is rebuilt from its
content at its own build (`crates/skpwright/tests/saves_committed.rs`,
`rebuild_years.rs`).

`saves-2021-2025.sha256` pins the 267 confirmed saves whose licenses
keep them out of the repository: 114 of 2021, 90 of 2022, 17 of 2023, 33
of 2024 and 13 of 2025. Each line is a sha256; the list holds no file
name. `crates/skpwright/tests/saves21.rs` reads the saves when
`SKPWRIGHT_SAVES21_DIR` names the root of the collection they were
measured in, finding each by its hash in the collection's
`MANIFEST.tsv` (`docs/DEVELOPMENT.md`).

`saves-2026.sha256` pins the 92 confirmed saves of 2026, of which 28
are of the web build `{26.2.0}` and 64 of seven desktop builds. The
spec cites a count over them as "N of 92" (§16). The list has the same
form, one sha256 per line and no file name.
`crates/skpwright/tests/saves26.rs` reads the saves under the same
`SKPWRIGHT_SAVES21_DIR`, counts by build what each holds, and compares
the counts with those behind the rows of release 26 (spec §16.27).

## Stream files pinned by hash

`builds.sha256` pins five real stream files that are not committed. Each
is the only file seen with its structure, so the spec states the rule
as a candidate (spec §2, §10.5, §14.6). A line is a sha256, two spaces
and a tag for what the file witnesses; the list holds no file name.

| tag | label | witnesses |
|---|---|---|
| `stream-21` | `{21.0.0}` | a stream-container body labeled 21: release 2020's layout with a group block one byte longer |
| `no-layer-group` | `{20.0.0}` | a build labeled 2020 whose class map lists no `CLayerGroup`, with no group block |
| `early-7` | `{7.0.4591}` | an early build of release 7 with release 6's display settings and no final byte |
| `ansi-3` | `{3.1.33}` | 8-bit strings throughout, and no active-layer pointer after an empty layer list |
| `attribute-transform` | `{8.0.11752}` | an attribute value of type `0x14`, 13 doubles |

`crates/skpwright/tests/builds_pinned.rs` reads them when
`SKPWRIGHT_BUILDS_DIR` names the root of the collection that holds
them, finding each by its hash in the collection's `MANIFEST.tsv`
(`docs/DEVELOPMENT.md`). Each must read whole by the grammar and repack
byte for byte. Without the collection the rules are tested on synthetic
files made from committed ones.

## Authoring conventions

Minimal-pair files are drawn from the origin, along the axes, with **typed
exact dimensions** (a line entered as `1m`, a box as `1m,1m,1m`). Endpoints
are then known constants that can be located deterministically in the byte
stream as IEEE-754 f64 inches (`1 m = 39.37007874015748"`). Each file
changes one thing relative to a named base file; each geometry file ships a
same-basename `.dae` in [`model/`](model/) as ground truth for coordinates,
connectivity, material colors, and UVs.

## Provenance

All `.skp` files were saved by retail SketchUp releases from models built
for this project, except `third-party/` and `2021/` to `2025/` (see their
READMEs). Files that use
SketchUp's bundled material library embed the corresponding texture images
exactly as SketchUp saved them: the embedded bytes are part of the format
under test. The texture folders that SketchUp's COLLADA exporter writes
alongside a `.dae` are not kept in the repository — nothing in the test
suite or the specification reads them, and `.gitignore` excludes them so a
re-export cannot reintroduce them. A `.dae` whose `<init_from>` names an
absent image file is expected.

## Licensing

The files in `2021/` to `2025/` are third-party files under the licenses
that each directory's README lists, with the author and origin of each.
Where a license requires its notice to travel with the file (MIT), the
source's license file is in that directory's `LICENSES/`. Those files
hold their authors' names, thumbnails and textures as saved.

A third-party file is added to the corpus only under MIT, Apache-2.0,
BSD-2-Clause, BSD-3-Clause, CC0-1.0, CC-BY-4.0 or GPL-3.0, whole and
unmodified, with its notice. A file under any other terms (share-alike,
non-commercial, no-derivatives, GPL-2.0, or no license stated) is pinned
by hash only and never committed.

The rest of the corpus is covered by the repository's GPL-3.0-only license except for
third-party content embedded in the `.skp` files, which is not the
project's to license and is outside the GPL grant:

- Textures from SketchUp's bundled material library and the default
  template's scale-figure component are Trimble Content. They appear here
  as SketchUp wrote them into saved models, the use the SketchUp end-user
  license agreement permits ("in connection with the normal course of the
  operation of such Software"), and they remain Trimble's.
- Textures embedded in `third-party/theater-2017.skp` were supplied by the
  model's author.

Model and component thumbnails embedded in those `.skp` files are
SketchUp's renders of the project's own geometry.
