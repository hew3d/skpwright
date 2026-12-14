# corpus/2027 — files saved by SketchUp 2027

Authored one-change files saved by SketchUp 2027 (27.0.267), header version `{27.0.267}`. Each adds one post-2017 feature to the same base model (the third-party `Chris` component and a unit cube).

## Hatch patterns

| file | purpose |
|---|---|
| `f-hatch-pattern.skp` | one pattern from a one-line `.pat`: fill colour (200,30,30), uv scale 2 and 3, rotation 0.5 |
| `i-hatch-attrs.skp` | one pattern: fill colour (200,10,30), uv scale 2 and 3, rotation 30 |
| `i-hatch-two.skp` | two patterns, the second from a three-line `.pat` with dash lists |
| `i-hatch-texture.skp` | one pattern with a texture image besides its lines |
| `f-material-hatch.skp` | a material that uses a pattern |
| `f-section-hatch.skp` | a section plane that uses a pattern |
| `g-group-hatch.skp`, `i-group-hatch2.skp` | a group that uses a pattern (two names) |
| `g-render-hatch.skp` | the rendering options' section hatch set to a pattern |
| `i-render-hatch.skp` | the same with a three-line pattern, fill colour (1,2,3), uv scale 1.5 and 2.5, rotation 15 |

## Layer folders, layer line styles and page behaviour

| file | purpose |
|---|---|
| `f-layer-folder.skp` | folder "Folder A" holding layer "InA" and the subfolder "Sub B" (hidden), which holds layer "InB"; layer "Loose" in no folder |
| `k-folder-hidden.skp` | one empty folder "F", not visible; nothing else changed |
| `k-folder-newpages.skp` | one empty folder "F", not visible on new pages; nothing else changed |
| `f-layer-linestyle.skp` | layer "Dashed" with line style "Dash" and layer "Dots" with "Dot" |
| `k-layer-ls-all.skp` | twelve layers "L0" to "L11", each with the stock line style of the same index |
| `f-layer-pagebehavior.skp` | layer "PB" with page behaviour 1 (0 is the default) |

## Rendering options

| file | purpose |
|---|---|
| `g-render-ao.skp` | ambient occlusion on, distance 2.5, intensity 0.8, multiplier 1.5, colour in use, colour (10,20,30) |
| `j-ao-vals.skp` | ambient occlusion distance 7.5, intensity 0.25, multiplier 2.0, set without turning it on |
| `j-sec-fillcolor.skp` | section fill colour (11,22,33), section cut colour (44,55,66) |
| `j-sec-defaultfill.skp` | default section fill style enabled; nothing else changed |
| `j-horizon.skp` | horizon colour (90,80,70) |
| `g-render-hidden.skp` | hidden geometry and hidden objects shown |

## Coordinate reference system

| file | purpose |
|---|---|
| `g-crs.skp` | name "TestCRS", description "a crs", eastings 500000, northings 4000000, height 12.5, scale 0.9996, x axis (0.6, 0.8), map zone "Zone 10" |

## Physically based materials

Every file below adds a material `P` (colour (100,150,200)) to the base model unless noted; SketchUp 2027 gives it `pbrPromoState="2"` and an unused `trans="0.5"`.

| file | purpose |
|---|---|
| `m-plain.skp` | the material `P` and nothing else set: the baseline for the single-property files |
| `m-metal.skp` | metallic factor 0.25 |
| `m-normal_style_opengl.skp` | normal map style OpenGL (`normalMapStyle` 0; DirectX, the default, is 1) |
| `m-tex-metallic.skp` | metallic texture `tex.png` (4x4 RGBA source): stored as a gray PNG, workflow becomes 1, metalness enabled |
| `m-tex-normal.skp` | normal texture from the same source: stored as an RGB PNG, workflow becomes 1, normal map enabled |
| `m-alpha.skp` | opacity 0.4 (`trans` 0.6, `useTrans` 1); no physically based property set |
| `f-material-pbr.skp` | material `Pbr`, colour (180,180,40), metallic factor 0.7, roughness factor 0.3 (workflow stays 0) |
| `m-rough.skp` | roughness factor 0.75 |
| `m-nscale.skp` | normal scale 2.5 |
| `m-aostr.skp` | occlusion strength 0.9 |
| `m-en-metalness.skp` | metalness enabled with no image: workflow becomes 1 |
| `m-tex-roughness.skp` | roughness texture from the same source as `m-tex-metallic`: stored as a gray PNG, workflow becomes 1 |
| `g-pbr-full.skp` | material `PbrFull`: workflow metallic-roughness, factors 0.7 and 0.3, normal scale 0.6, occlusion strength 0.4, DirectX normal style, all four slots set to the same `tex.png` (stored as `tex.png`, `tex_1.png`, `tex_2.png`, `tex_3.png`), all four maps enabled |

## Environments

An environment is made from a 4x2 Radiance file `sky.hdr` (77 bytes).

| file | purpose |
|---|---|
| `g-env.skp` | environment `MySky`, rotation 0.5, skydome exposure 0.7, made current |
| `k-env-flags.skp` | environment `E1`, description "d1", sun link, use as sky and use for reflections off together, reflection exposure 0.3, made current |
| `k-env-two.skp` | environments `A1` and `B1`, `B1` made current |
| `k-env-same-name.skp` | environments `Same` and a second one that could not take the name (`sky`); none made current |

## Page environment

| file | purpose |
|---|---|
| `g-page-env.skp` | environment `sky` (unnamed, not made current), page `S1` with that environment and "use environment" on |
| `k-page-env-only.skp` | environment `sky` assigned to page `S1`, nothing else changed |
| `k-page-env-use-off.skp` | environment `PE` assigned to page `S1`, then the page's "use environment" switched off |

## Pages, snaps, annotations, glue and procedures

The `h-` files and `g-def-thumbcam`, `g-page-*` and `g-sections-two` use the same base model; the `proc-` files are made from two 40-inch cubes (`Group1` at the origin, `Group2` 20 inches along x) through the Solid Tools menu.

| file | purpose |
|---|---|
| `h-snap.skp` | one snap at (1, 2, 3) inches, direction (0, 0, 1), x axis (1, 0, 0) |
| `g-def-thumbcam.skp` | component `TC` with a thumbnail camera from (20, 20, 20) to the origin, up (0, 0, 1) |
| `h-dim-attached.skp` | a linear dimension with both ends attached to the two vertices of the first edge |
| `h-text-attached.skp` | the text "Note" attached to the first face at (5, 5, 0) inches |
| `h-text-font.skp` | the text "Note" at (5, 5, 5) inches in the font Arial, 14 points, bold |
| `h-glued.skp` | component `GL` with glue to surfaces on, an instance glued to the base cube's bottom face |
| `g-page-elemvis.skp` | page `S1` with the first face hidden on it |
| `g-page-folders.skp` | folder "Folder A" holding layer "InA"; page `S1`, then page `S2` with "InA" hidden |
| `g-sections-two.skp` | section planes A and B, B active, page `S1` saved with them |
| `k-page-anim-off.skp` | page `S1` left out of the animation; nothing else changed |
| `k-page-times.skp` | page `S1` with transition time 1.25 s and delay 3.5 s |
| `k-page-hidden-off.skp` | page `S1` with its "hidden" option off; nothing else changed |
| `k-page-camera-off.skp` | page `S1` with its camera option off; nothing else changed |
| `k-page-hidden_geometry-off.skp` | page `S1` with its hidden-geometry option off; nothing else changed |
| `j-camera-width.skp` | the view camera with an image width of 50 inches (`0x34c9`) |
| `j-guide-stipple.skp` | four guide lines with the dash patterns `-`, `.`, `_`, `-.-` (masks 0x3333, 0x8888, 0xF0F0, 0x1C47 at `0x426b`) |
| `j-ro-display-text-off.skp`, `j-ro-display-dims-off.skp`, `j-ro-profiles-only.skp` | one display option each changed from the box model: text off (`0x7344`), dimensions off (`0x7345`), draw profiles only (`0x7355`) |
| `j-ro-edge-type-1.skp`, `j-ro-edge-mode-2.skp` | the edge type 1 (`0x7342`, style item 1001) and the edge display mode 2 (`0x7341`, style item 1000) |
| `j-attr-style.skp` | a dictionary `d` (`k` = `v`) on the style's current settings (`0x01f4 > 0x0206 > 0x6978 > 0x697b > 0x6b6c`); the list entry stays without |
| `j-attr-axes.skp` | a dictionary on the axes (`0x01fc > 0x4650 > 0x07d0`) |
| `j-attr-shadow.skp` | a dictionary on the shadow settings (`0x0204 > 0x6590`) |
| `j-attr-linestyle.skp` | a dictionary on the first line style (`0x0208 > 0x4074 > 0x4075 > 0x4076`) |
| `j-attr-pagerendering.skp` | a dictionary on a page's own display settings (`0x0207 > 0x6d60 > 0x6d61 > 0x7148 > 0x714d > 0x733c`) |
| `j-attr-folder.skp` | a dictionary on a layer folder below the root (`0x01f8 > 0x3a98 > 0x3a9b > 0x3e80 > 0x3e83 > 0x3e80`) |
| `j-attr-hatch.skp` | a dictionary on a hatch pattern (`0x0211 > 0x7d00 > 0x7d01 > 0x7d0a`) |
| `j-attr-page.skp` | a dictionary on page `S1` itself (`0x0207 > 0x6d60 > 0x6d61 > 0x7148 > 0x6f54`), the value `x` |
| `j-crs-datum.skp`, `j-crs-vert.skp`, `j-crs-proj.skp`, `j-crs-tgl.skp`, `j-crs-cal.skp` | a coordinate reference system `C` (eastings 1, northings 2, height 3, scale 1) with one more field set: the geodetic datum `NAD83` (`0x7e99`), the vertical datum `NAVD88` (`0x7e9a`), the projection `UTM` (`0x7e9b`), the `tgl_id` `tgl-1` (`0x7e9f`), the calibration file name `cal.txt` (`0x7ea0`) |
| `j-crs-unit-feet.skp`, `j-crs-unit-us_survey_feet.skp` | the same system with its map unit set: the strings `foot` and `US survey foot` at `0x7e9d` (metres store `METRE`) |
| `j-snap-skew.skp`, `j-snap-tilt.skp`, `j-snap-two.skp` | snaps with a skew x axis (0.6, 0.8, 0) on the normal (0, 0, 1) at (4, 5, 6) inches; x axis (0, 0, 1) on the normal (1, 1, 0) normalised at (1, 2, 3); two snaps (the `0x7533` vector is the x axis crossed with the normal in all of them) |
| `proc-copyalong-entire.skp`, `proc-copyalong-corners.skp`, `proc-copyalong-segment.skp` | a group copied along a two-segment path by Procedures ▸ Copy Along (Entire Path, On Corners, Each Segment): `placement_mode` `entire_curve`, `corners`, `segments`; the stored parameters are the tool's defaults (count 8, gap 12, distribution `gap`, orientation `stairlike`) and the results 9, 2 and 9 placements |
| `proc-followme.skp` | a square profile extruded along a two-segment path by Procedures ▸ Follow Me with the profile and the path selected beforehand: the procedure `SU.Extrude` with an empty parameter string and one result group `Extrusion` |
| `proc-solid-union.skp`, `proc-solid-subtract.skp` | the two cubes combined by Solid Tools, union and subtract |


## Annotation defaults, dashes, style flag and the lists' dictionaries

| file | purpose |
|---|---|
| `n-base.skp` | the base model saved unchanged, for the files that change nothing |
| `n-text-leader-viewbased.skp` | Model Info ▸ Text ▸ Leader: View Based (`0x57ea` 1) |
| `n-dim-no-prefix.skp`, `n-dim-hide-foreshortened.skp`, `n-dim-hide-small.skp`, `n-dim-highlight.skp` | Expert Dimension Settings, one switch each: Show radius/diam prefix off (`0x5fbf`), Hide when foreshortened on (`0x5fc0`), Hide when too small on (`0x5fc2`), Highlight non-associated dimensions on (`0x5fbd`) |
| `n-ro-dashes-off.skp` | Styles ▸ Edit ▸ Edge Settings ▸ Dashes off (`0x734c`, style item 1016; the style's modified flag `0x697c` set) |
| `n-style-edge-colour.skp` | the edge colour mode set to 2 (by axis) without updating the style: `0x697c` 1 |
| `n-style-edge-colour-restored.skp` | the same mode set and set back before saving: `0x697c` 0 |
| `n-style-edge-colour-updated.skp` | the same mode set and the style updated: `0x697c` 0 |
| `n-ro-fog.skp` | fog on, a setting no style item holds: `0x697c` 0 |
| `n-diffusion-image.skp`, `n-overlay.skp` | a diffusion image added with opacity 0.3; an overlay registered and enabled: both hold `n-base.skp`'s entries but `meta.dat` |
| `n-attr-style-entry.skp` | a dictionary `d` (`k` = `v`) on the style of the list (`0x0206 > 0x6978 > 0x6979 > 0x6b6c`) |
| `n-attr-page-shadow.skp`, `n-attr-page-axes.skp` | a dictionary on page `S1`'s shadow settings (`0x7148 > 0x714e > 0x6590`) and on its axes (`0x7148 > 0x714f > 0x4650 > 0x07d0`) |
| `n-attr-materials.skp`, `n-attr-layers.skp`, `n-attr-definitions.skp`, `n-attr-pages.skp`, `n-attr-styles.skp`, `n-attr-linestyles.skp`, `n-attr-hatchpatterns.skp`, `n-attr-environments.skp` | a dictionary on a list itself, in an entity base that leads the list record: materials `0x30d4`, layers `0x3a98`, definitions `0x1770` (after its `0x0063`), pages `0x6d60` (with page `S1`), styles `0x6978`, line styles `0x4074`, hatch patterns `0x7d00`, environments `0x7918` |

The other single-option page files (`k-page-<option>-off`, one per page option) each clear one bit of the saved-properties word; the committed ones pin the camera, hidden-geometry and environment bits (`crates/skpwright/tests/post2017_pages_misc.rs`).

## Nested attribute dictionaries

| file | purpose |
|---|---|
| `attr-nested.skp` | `2017/attr-nested.skp` opened and downloaded by the SketchUp web app, header version `{27.0.0}`; not built from the base model of the files above. Every level is kept: three on the model and two on the face, as `0x36b0` blocks in `model.dat`; two on the material `attr-mat`, as nested `AttributeDictionaries` elements in its `material.xml` |

## Model revision (spec §16.27)

The `rev-resave-` files are SketchUp 2027's saves of an unmodified
source. The other `rev-` files are not authored: each is a SketchUp file
with one version field changed and nothing else, made with
`crates/skpwright/examples/stamp.rs` (the `meta/meta.dat` records,
rewritten at the same length with the integrity word recomputed, and the
header byte) or by rewriting the header label in place (same length,
outside the integrity word). The source is `f-hatch-pattern.skp`
(revision 18, `{27.0.267}`, one hatch pattern) or `corpus/2026/box.skp`
(revision 17, `{26.2.0}`). The last column is what SketchUp 2027
(27.0.267) did when the file was opened and saved again.

| file | source | changed | SketchUp 2027 |
|---|---|---|---|
| `rev-r74-0-box.skp` | `2026/box.skp` | `meta.dat` `0x74` 17 → 0 (header byte left at 17) | opens |
| `rev-r74-17-hatch.skp` | `f-hatch-pattern.skp` | `0x74` and header byte 18 → 17 | opens with the hatch pattern kept |
| `rev-r74-19-refused.skp` | `f-hatch-pattern.skp` | `0x74` 18 → 19 | does not open |
| `rev-hdr-99.skp` | `f-hatch-pattern.skp` | header byte 18 → 99 | opens |
| `rev-ver-25.skp` | `f-hatch-pattern.skp` | header label `{27.0.267}` → `{25.0.000}` | opens with the hatch pattern kept |
| `rev-r76-99.skp` | `f-hatch-pattern.skp` | `0x76` 26 → 99 | opens |
| `rev-r77-9.skp` | `f-hatch-pattern.skp` | `0x77` 3 → 9 | opens |
| `rev-resave-box.skp` | `2026/box.skp` | SketchUp 2027's save of the source | revision 18, `{27.0.267}`, the sections `0x0211`, `0x0215`, `0x0218` added empty; history `Pre SU 2021`, `SketchUp Web`, `SketchUp Client (MacQt) 27.0.267` |
| `rev-resave-hatch.skp` | `f-hatch-pattern.skp` | SketchUp 2027's save of the source | the history's last entry keeps its place with a new time; nothing appended |

Saves by SketchUp 2027 of the three files above that were stamped
(`rev-r74-0-box`, `rev-r74-17-hatch`, `rev-ver-25`) wrote revision 18 and
`{27.0.267}`; those saves were not committed.

The same run on files not committed: `0x74` 1, 5, 10, 14 and 16 on
`box.skp` open; 20, 40 and 99 on `f-hatch-pattern.skp` are refused, also
with the header byte set to the same value; header bytes 19, 20 and 40
open; the labels `{21.…}`, `{28.…}` and `{99.…}` on both sources open;
`0x76` 21 and 27 and `0x77` 1 open.
