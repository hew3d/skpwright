# corpus/pairs — one-change pairs

The evidence behind the specification's "SketchUp Make 2017 pairs" and
"web-app pairs" (`docs/SKP_FORMAT.md`): each file is a save that differs
from its base by one setting, so a byte or record diff between the two
isolates that setting's field. Pairs promoted to `corpus/2017` and
`corpus/2026` under descriptive names are not repeated here (the table at
the end maps them). `crates/skpwright/tests/pairs.rs` reads every file
here whole, and every converted Make 2017 pair equivalent to its web-app
conversion.

All files are saves of `corpus/2017/box.skp` or `corpus/2026/box.skp`
(the 1 m box and the scale figure) with one change.

## `make2017/` — SketchUp Make 2017 pairs (release 17)

`style-baseline.skp` is `box.skp` saved again by SketchUp Make 2017 with
nothing changed; every other `style-<change>.skp` is that baseline with
one change made through the named dialog, saved as a copy. The 2026
forms of 91 of the 107 are in `make2017-web/`; `cam-parallel`,
`cam-twopoint`, the four `chris-*`, the five `fog-*`, `hide-rest`,
`hide-similar`, `new-style`, `update-style` and `text-endpoint-closed`
were not converted.

| files | dialog, change | spec |
|---|---|---|
| `edges-off`, `back-edges`, `profiles-off`, `profiles-width`, `depth-cue`, `depth-cue-width`, `extension`, `extension-length`, `endpoints`, `endpoints-length`, `jitter` | Styles ▸ Edit ▸ Edge: each checkbox and its value | §10.7, §16.10 |
| `edge-color`, `color-by-axis`, `color-by-layer`, `color-by-material` | Styles ▸ Edit ▸ Edge color | §10.7, §16.10 |
| `face-style-1`, `-2`, `-3`, `-5`, `front-color`, `back-color`, `xray`, `transparency-off`, `transparency-nicer` | Styles ▸ Edit ▸ Face | §10.7, §16.10 |
| `background-color`, `sky-off`, `sky-color`, `ground-on`, `ground-on-color`, `ground-on-transparency`, `ground-on-below-off` | Styles ▸ Edit ▸ Background | §10.7, §16.10 |
| `selected-color`, `locked-color`, `guides-color`, `guides-off`, `active-section-color`, `inactive-section-color`, `section-cut-color`, `section-cut-width`, `section-cuts-off`, `section-planes-on`, `hidden-geometry`, `axes-off`, `hide-rest`, `hide-similar`, `bg-photo-off`, `bg-photo-opacity`, `fg-photo-off`, `fg-photo-opacity` | Styles ▸ Edit ▸ Modeling, and the View menu | §10.7, §16.10 |
| `fog-on`, `fog-on-start`, `fog-on-end`, `fog-on-usebg-off`, `fog-on-usebg-off-color` | Window ▸ Fog | §10.7, §16.10 |
| `new-style`, `update-style`, `watermarks-off`, `wm-*` (tiled, stretched, positioned, positions 1/3/9, scale, blend, mask, background, overlay, two overlays, aspect lock off) | Styles: create and update a style; Watermark | §10.8, §16.14 |
| `shadow-on`, `shadow-on-nofaces`, `shadow-on-noground`, `shadow-on-edges`, `shadow-sun`, `shadow-time`, `shadow-date`, `shadow-light`, `shadow-dark` | Window ▸ Shadows | §10.9, §16.11 |
| `scene-add`, `scene-add2`, `scene-add-nohidgeom`, `scene-add-nolayers`, `scene-noanim`, `scene-nocam`, `scene-nostyle`, `scene-noshadow`, `scene-noaxes`, `scene-nosection`, `scene-shadow-on` | Window ▸ Scenes: add a scene with a property unticked | §10.10, §16.15 |
| `cam-parallel`, `cam-twopoint`, `fov-60`, `fov-50mm` | Camera menu; field of view | §10.6, §16.9 |
| `chris-facecam-off`, `chris-glue-any-cut`, `chris-glue-horiz`, `chris-shadowsun` | Components ▸ Edit on the scale figure's definition | §7.1, §16.5 |
| `dim-align-line`, `dim-text-above`, `dim-endpoint-closed`, `text-endpoint-closed`, `text-endpoint-dot` | Model Info ▸ Dimensions, Text | §10.11, §16.13 |
| `anim-off`, `anim-delay` | Model Info ▸ Animation | §10.5, §16.12 |

Three edge values reached the saved model one step late: the depth-cue
width typed for `depth-cue-width` lands in `extension`, the extension
length typed for `extension-length` in `endpoints`, and the endpoints
length typed for `endpoints-length` in `jitter`. So `depth-cue-width`
equals `depth-cue`, and `extension-length` and `endpoints-length` differ
from their checkbox files only by the value carried from the step
before. The values are distinct, so each still maps to one field;
`profiles-width` changed on time. The text endpoint
"Closed Arrow" is the default, so `text-endpoint-closed` changes nothing
and serves as a control; `dim-endpoint-closed` does change the dimension
endpoint (1 to 3).

## `make2017-older/` — Make 2017 saves of one file as older releases

`style-wm-pos-9-<release>.skp` (releases 7, 8, 2013, 2014, 2015, 2016)
are `make2017/style-wm-pos-9.skp` saved as a copy in each older format
by SketchUp Make 2017: a file set whose current view lists a
watermark before release 2017, which fixes the order of the words around
the view's watermark list (spec §14 R2, item 9).

## `make2017-web/` — their web-app conversions (release 26)

`d17-<change>.skp` is the SketchUp web app's 2026 save of
`make2017/style-<change>.skp`, uploaded and downloaded unchanged; a
2017 pair's field and its 2026 record are paired by diffing both against
`d17-baseline.skp`. The conversion fills the 2026-only `AreaUnit` and
`VolumeUnit` options inconsistently (1 or 0), so those two differ between
any two conversions and carry no information.

## `webapp/` — web-app pairs (release 26)

Edits made in the SketchUp web app, each file saved after one change to
the previous one; `CHAIN.txt` lists every step as `base -> file` (every
file here is `box-<change>.skp`; the table drops the prefix). The chain
starts from the corpus `box.skp`; `box-redownload.skp` is `box.skp`
downloaded twice with no change, which shows the per-download noise (the
watermark time `0x2ee3`, the next-id counter).

| files | change | spec |
|---|---|---|
| `shadows-*`, `shadow-tz` | Shadows panel | §16.11 |
| `fog-*` | Fog | §16.10 |
| `disp-*` | Display panel: hidden objects and geometry, color by tag, section planes, cuts, fill and colors, axes, guides, true north, hide the rest of the model and similar components | §16.10, §16.11 |
| `cam-parallel`, `cam-twopoint`, `cam-fov` | Camera | §16.9 |
| `scene1`, `scene-*` | Scenes: add, describe, exclude from animation, untick each property | §16.15 |
| `tag-add`, `tag-red` | Tags: add one, change its color | §16.6 |
| `comp-create`, `comp-glue-*`, `comp-cut`, `comp-facecam`, `comp-shadowsun`, `inst-nocast`, `inst-norecv`, `inst-locked` | Components: create, behavior; an instance's shadow and lock flags | §16.4, §16.5 |
| `mat-alu`, `tool-paint` | Paint an aluminum material; save with the paint tool active | §16.6, §16.10 |
| `unit-*`, `area-yd`, `vol-gal` | Model Info ▸ Units | §16.12 |
| `text-new`, `text-end2`, `text-end2-applied`, `stext-*`, `ltext-*` | Screen text and leader text: create, font, size, style, endpoints, leader kinds | §16.13 |
| `dim-new`, `dim-closed-screen`, `dim-align0`, `dim-align1`, `dim-align2` | Dimension: create, endpoints, alignment | §16.13 |
| `sec-new` | Section plane | §16.4 |
| `sty-*` | Apply the built-in styles (wireframe, hidden line, shaded, shaded with textures, X-ray, construction documentation, jitter, airbrush) | §16.10, §16.14 |
| `box-from-2013` | Not a chain step: the web app's unsaved download of `corpus/2013/box.skp`. Its current-style items 2008 and 0x7378 hold 0.65 and 0.5, and the conversion adds two watermarks | §10.8, §16.14 |

## `anchors/` — dimension anchors (release 17)

Saves by SketchUp Make 2017 of a corpus file with one dimension drawn
with the Dimension tool, saved as a copy (§10.1):

| file | base, dimension | shows |
|---|---|---|
| `dim-midpoint.skp` | `corpus/2017/box.skp`; from the midpoint of a top edge (the tool's midpoint inference) to a top corner | an anchor of kind 4 naming the edge |
| `dim-second-instance.skp` | `corpus/2017/box-component-two-instances.skp`; between the two top front corners of the second placement (persistent id 4809) | instance paths naming that placement |

## `probe/` — probes

| files | what | spec |
|---|---|---|
| `rendering-dictionary.skp`, `-26` | A box written by Skpwright whose display settings carry an attribute dictionary, and the web app's save of it | §10.7, §16.10 |
| `shadow-probe.skp`, `-26` | A box written by Skpwright with daylight saving on, north turned to (0.6, 0.8, 0) and north shown, and the web app's save of it | §10.9, §16.11 |
| `true-north-web.skp` | `box.skp` with Display ▸ True North turned on in the web app | §16.11 |

## `save2020/` — 2020 saves (release 20)

`n-base.skp`, `n-diffusion-image.skp` and `n-overlay.skp` are SketchUp
2027 saves, with its save-copy option for the 2020 format, of the files of
the same names in `corpus/2027`. The three differ only in the 16-byte id
at 0x34 and the byte at 0xc4 of the header (spec §16.22).

## `probe/style-f32-8.skp`

`corpus/8/box.skp` with two style items of value type 6 (a four-byte
float) added after the last item of its style: the ambient-occlusion
distance (8102, 2.5) and intensity (8103, 0.8) that a third-party file of
release 8 carries. The minimal witness that a type 6 style value is read
and written as stored (spec §10.8). Built by editing the bytes of
`box.skp`, not saved by SketchUp.

## Promoted pairs

These pairs are in the corpus under descriptive names, each with its 2026
twin of the same name in `corpus/2026`:

| pair | corpus file |
|---|---|
| `style-anim-transition` | `corpus/2017/animation.skp` |
| `style-comp-axes` | `corpus/2017/component-axes.skp` |
| `style-comp-fade-rest` | `corpus/2017/component-fade.skp` |
| `style-comp-fade-similar` | `corpus/2017/component-fade-similar.skp` |
| `style-dim-color` | `corpus/2017/dimension-color.skp` |
| `style-dim-endpoint-none` | `corpus/2017/dimension-arrow-none.skp` |
| `style-dim-text-centered` | `corpus/2017/dimension-defaults.skp` |
| `style-geo-manual` | `corpus/2017/geo-located.skp` |
| `style-render-aa-off` | `corpus/2017/render-aa-off.skp` |
| `style-scene-desc-nohidgeom` | `corpus/2017/scene-properties.skp` |
| `style-text-endpoint-none` | `corpus/2017/text-arrow-none.skp` |
| `style-text-leader-color` | `corpus/2017/text-defaults.skp` |
| `style-text-screen-color` | `corpus/2017/text-screen-color.skp` |
| `style-units-engineering` | `corpus/2017/units-engineering.skp` |
| `scene-no-camera` | `corpus/2017/scene-no-camera.skp` |
