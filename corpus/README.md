# Corpus

The evidence base for the format documentation and the test suite. Every
format claim in `docs/SKP_FORMAT.md` traces back to bytes in these files,
and the SDK's acceptance tests parse all of them.

## Layout

| directory | contents |
|---|---|
| [`2027/`](2027/) | Files saved by SketchUp 2027, each adding one feature of the 2026 container that did not exist in 2017 (hatch patterns, layer folders, physically based materials, environments and others) to one base model. Purposes in [`2027/README.md`](2027/README.md). |
| [`2026/`](2026/) | The 2026 corpus: every 2017 corpus model saved by the SketchUp web app (`{26.2.0}`), the 2026 container. Each file reads equivalent to its 2017 original, and the COLLADA-oracle tests run on both containers. |
| [`2017/`](2017/) | SketchUp 2017 (v17.3.116) files authored as minimal pairs, each isolating one format feature. |
| [`3/`](3/) … [`8/`](8/), [`2013/`](2013/) … [`2016/`](2016/) | SketchUp releases 3 to 8 and 2013–2016 saves, one directory per release: whole-file read and write coverage for every release (the grammar of spec §14 holds 3 to 8 and 2013–2020). Each holds the checkpoint set below, written by SketchUp Make 2017 from the same-named 2017 models. |
| [`2018/`](2018/), [`2019/`](2019/), [`2020/`](2020/) | SketchUp 2018, 2019 and 2020 saves (spec §14.5), the checkpoint set below written by SketchUp 2027 with its save-copy option for the release, from the same-named 2017 models. |
| [`model/`](model/) | Ground truth keyed by 2017 file name: `.dae` (SketchUp's COLLADA export) and `.json` (SketchUp's content dump). Serves every year's twin. See [`model/README.md`](model/README.md). |
| [`third-party/`](third-party/) | A full-scale real production model used as the stress/validation benchmark. |

## Checkpoint set

A release other than 2017, 2026 and 2027 is represented by ten files (eleven from 2018), not by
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
| `layer-pagebehavior.skp`, `page-times.skp`, `camera-width.skp` | releases 2018 to 2020 only: a layer whose page behaviour is 1 (the layer's last u32), a page with its own transition 1.25 s and delay 3.5 s (the page's two f64 before the matched photo, −1 when unset), a camera with an image width of 50 inches (the first f64 of the camera tail) |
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
§16.27 and are asserted by `crates/skpwright/tests/revision26.rs`.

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
for this project, except `third-party/` (see its README). Files that use
SketchUp's bundled material library embed the corresponding texture images
exactly as SketchUp saved them: the embedded bytes are part of the format
under test. The texture folders that SketchUp's COLLADA exporter writes
alongside a `.dae` are not kept in the repository — nothing in the test
suite or the specification reads them, and `.gitignore` excludes them so a
re-export cannot reintroduce them. A `.dae` whose `<init_from>` names an
absent image file is expected.

## Licensing

The corpus is covered by the repository's GPL-3.0-only license except for
third-party content embedded in the `.skp` files, which is not the
project's to license and is outside the GPL grant:

- Textures from SketchUp's bundled material library and the default
  template's scale-figure component are Trimble Content. They appear here
  as SketchUp wrote them into saved models, the use the SketchUp end-user
  license agreement permits ("in connection with the normal course of the
  operation of such Software"), and they remain Trimble's.
- Textures embedded in `third-party/theater-2017.skp` were supplied by the
  model's author.

Model and component thumbnails embedded in every `.skp` are SketchUp's
renders of the project's own geometry.
