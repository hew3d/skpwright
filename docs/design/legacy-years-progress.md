# Legacy years: progress

Notes appended as each release of WP7–WP12 of
`legacy-years-shared-core.md` lands. Evidence sets: the same-session
saves `years-run/v8run/{3,4,5,6,7,8,2013}` (92 files each) and the
checkpoint sets `corpus/<release>`. Offsets are cited in committed
files only; the few structures no committed file holds are marked † and
cited in the same-session saves, pinned by `corpus/years-run.sha256`.

## Release 8 (WP7)

- Grammar: release 8 joins `GRAMMAR`; no new predicate. Every layout
  is that of 2013: all 92 `v8run/8` files and the 9 of `corpus/8` read
  whole and reproduce byte for byte (101 files), and each reads to the
  same records as its same-session `v8run/2013` save once header,
  version map and root words are set aside (92 of 92).
- Version map: `CArcCurve` schema 1 against 2 in 2013 (the u32 at 0x71
  in `corpus/8/box.skp`, 0x73 in `corpus/2013/box.skp`); no body
  differs with it, so no layout reads the schema.
- Header: the version string `{8.0.1}` is one UTF-16 unit shorter than
  `{13.0.1}`, so the GUID sits at 0x32 and every later offset is 2
  bytes lower; the header reader already takes the strings as written.
- Model: each file reads to the model of its 2013 save and of its 2017
  original (checkpoint set), ids aside; instance identifiers and
  classifications are empty, as in 2013.
- Writer: `from_model_for(model, R8)` writes `{8.0.1}` with the release
  8 map and the 2013 downgrade notes (instance identifiers,
  classifications).
- Tests: `SKPWRIGHT_YEARS_DIR` now also finds `v8run` (inside the named
  directory, or beside it when the directory is `saves`), whose
  baseline is its `2013` set. 874 files round-trip; 460 are compared
  record by record with their baselines; `years.rs` reads 505 files as
  their newer saves.
- Not re-checked here: SketchUp's opening of written release 8 files
  (acceptance runs belong to the SketchUp driver).

## Release 7 (WP8)

- Grammar: release 7 joins `GRAMMAR` with three predicates; all 92
  `v8run/7` files and the 9 of `corpus/7` read whole and reproduce byte
  for byte (101 files), and each reads to the same records as its
  same-session `v8run/2013` save once the fields release 7 lacks are
  set aside (92 of 92).
- Version map: `CBackgroundImage` 9, `CRenderingOptions` 35,
  `CViewPage` 11 (u32 at 0x109, 0x549, 0x6d3 in both box files).
- `rendering_len` (§10.7): the display-settings block is 187 bytes.
  Release 8 adds 19 bytes `00 01 <f64 1.0> 01 <f64 0.8>` at +187 of
  every block (`corpus/8/box.skp` 0x2215, the document's block, which
  starts at 0x215a; one more per scene that stores display settings):
  the back-edges byte (+187) and the match-photo settings (+188 to
  +205). The only body difference in 85 of 92 pairs.
- `scene_has_thumbnail` (§10.10): a release 7 scene ends with its
  matched-photo pointer. Release 8 adds the thumbnail flags (`00 00`
  in `corpus/8/match-photo.skp`, ending the zero run before the
  selected-scene pointer at 0x11996) and, under `01 01`, the thumbnail
  (`corpus/8/annotation-order.skp`: `01 01 01 <u32 len> <PNG>` per
  scene, flags at 0x110bda and 0x112679). Every pair with scenes shows it.
- `photo_tail_len` (§10.10): the zero run that ends a `CBackgroundImage`
  is 32 bytes, 36 in release 8 (`corpus/7/match-photo.skp`: 4 zero
  bytes at 0x1197d of the release 7 file, inside a zero run). **Candidate** for
  the place inside the run; the bytes are equal either way.
- Model: the fields past the block's end read as the default
  document's (`back_edges` false, photo settings on at 1.0 and 0.8),
  which are also the values every release 8 save of the 92 holds; scene
  thumbnails read as none.
- Writer: `from_model_for(model, R7)` truncates every block to 187
  bytes and writes scenes without thumbnail fields; notes: "scene
  thumbnails are not stored by release 7", and "display settings are
  not stored by release 7: <fields>" when the model sets a field past
  +186 otherwise than the default document.
- Tests: 975 files round-trip, 552 compared with their baselines;
  `years.rs` allowances `as_held_by` (thumbnails, block tail) and the
  two notes.

## Release 6 (WP9)

- Grammar: release 6 joins `GRAMMAR`; all 92 `v8run/6` files and the 9
  of `corpus/6` read whole and reproduce byte for byte (101 files), and
  each reads to the same records as its same-session `v8run/2013` save
  once the fields release 6 lacks are set aside and the objects are
  numbered as a release 6 file numbers them (92 of 92).
- Version map: `CAttributeNamed` 0, `CBackgroundImage` 1,
  `CComponentBehavior` 4, `CRenderingOptions` 32, `CSketchUpModel` 18.
  Each change maps onto a rule below; `CViewPage` keeps 11 and its own
  layout.
- `thumbnail_run_len` (§4): the run after the document thumbnail is 10
  bytes (`01 00 00 00` and six zero bytes) in releases 4 to 6, 14 from
  7 to 2016 (all 92 files of each of 4, 5, 6, 7).
- `has_option_sets` / `option_sets_after_axes` (§4, §10.5): in release
  6 the empty string after the run is followed by the camera: no
  option-set block, no `ModelProperties` container, no preview image.
  The option sets (version `2`, 4 sets) sit inside the 69-byte zero run
  after the axes, after its first 63 bytes (`corpus/6/box.skp`: axes end
  with their shown flag at 0xf6b4, version at 0xf6f4, 6 zero bytes after
  the sets, dimension
  font at 0xf98a; same in all 92 files of 4, 5 and 6). **Candidate**
  for the split, the run being all zero.
- `rendering_len` (§10.7): the block is 179 bytes, ending before the
  x-ray opacity (+179); `corpus/6/box.skp` block from 0xf49 to 0xffb,
  the 8-byte tail `00 00 00 00 01 00 00 00` at 0xffc.
- `attribute_has_tail` (§10.5): no u32 after a dictionary's entries
  (`CAttributeNamed` 0; `ff fe ff 00 09 80` at 0x1057).
- `definition_has_extra` (§7.1): no u32 between a definition's
  behaviour bits and its kind (`CComponentBehavior` 4; the template
  figure's definition ends `01` + 4 zero bytes before `CThumbnail` at
  0xc716; a group's definition in `box-group.skp`† ends `01 00 00 00`).
- `photo_has_size` (§10.10, `CBackgroundImage` 1): path, `01`, scale,
  points, then the image; no zero words, size, time or zero run
  (`corpus/6/match-photo.skp` object at 0xf8ce: path ends 0xf933, f64
  1.0, 12 points from 0xf941, `CDib` at 0xfa61).
- `has_view_watermarks` (§4): no view watermark list and no
  anti-aliased-textures byte; every release 6 file ends with the
  style-changed u32 and 3 zero bytes (`01 00 00 00` in the three files
  whose style is changed, among the committed ones
  `corpus/6/match-photo.skp`; the flag is 0 in `corpus/7/render-aa-off.skp`
  only, at 0x115f4). **Candidate** for which bytes are the run.
- Content difference, not a layout: SketchUp writes no
  `dynamic_attributes` dictionary into a release 6 file (0 occurrences
  in every `v8run/4..6` box, 1 in 7, 8 and 2013). The record and model
  comparisons drop them from the newer save; the writer keeps them.
- Grammar correction found here, applying to every release: the 5
  bytes before the style list (4 before 2017) are a pointer to the
  current view's matched photo and a 3-byte (2-byte) zero run, not a
  zero run: `corpus/2017/match-photo.skp` 0x13125 `4e 0a` = slot 2638,
  the scene's `CBackgroundImage` (at 0x1262f); `corpus/6/match-photo.skp`
  0x10614 `4a 0a`. `File17.view_photo` holds it; every other file has a
  null pointer there.
- Model: no preview, no `ModelProperties`, `anti_aliased_textures`
  `None`, dictionary flags 0, `Behaviour::extra` 0, matched-photo width,
  height and time 0, x-ray opacity and the fields past +178 at the
  default document's.
- Writer notes (only when something is lost): the preview image, the
  `ModelProperties` dictionary, anti-aliased textures off, nonzero
  dictionary flags, nonzero `Behaviour::extra`, matched-photo sizes and
  times, scene thumbnails, display settings past the block.
- Tests: 1076 files round-trip; 644 compared record by record
  (`release_neutral` now writes the newer file as the older release and
  reads it back, so slots number alike); `years.rs` 4 tests over 707
  files; workspace 267 tests green.

## Release 5 (WP10)

- Grammar: release 5 joins `GRAMMAR`; all 92 `v8run/5` files and the 9
  of `corpus/5` read whole and reproduce byte for byte (101 files), and
  each reads to the same records as its `v8run/2013` save once the
  fields release 5 lacks are set aside (92 of 92).
- Version map: no `CBackgroundImage`, `CSkpStyle`, `CSkpStyleManager`,
  `CWatermarkManager`; `CCamera` 4, `CDib` 2, `CDimension` 0,
  `CDimensionLinear` 4, `CRenderingOptions` 28, `CSkFont` 0,
  `CSketchUpModel` 12, `CTextStyle` 4, `CTexture` 4, `CViewPage` 9.
  Two root words (`2`, `1200`), as `root_words` already held.
- `camera_tail_len` (§10.6, `CCamera` 4): 8 zero bytes after the
  description, not 33; no two-point-perspective byte, 2D zoom or pan
  (`corpus/5/box.skp` camera at 0xdf2, description 0xe8a, display
  settings' preamble 0xe96). A read camera is unzoomed (zoom 1).
- `rendering_parts` (§10.7, `CRenderingOptions` 28): the block holds
  2017 offsets +0..+86 and +121..+177 (144 bytes): no fog (+87..+108),
  no axes and guides switches (+109..+120), no watermark switch (+178)
  (`corpus/5/box.skp` block from 0xe98: the fade `… e0 3f` at +77, the
  two hide bytes, the sky colour `c6 cd d0 ff` at 0xeef; ends with the
  locked colour at 0xf27). The model's fields there read as the
  default document's.
- `rendering_tail_len` (§4): 4 zero bytes after the document's block,
  not `00 00 00 00 01 00 00 00` (0xf28..0xf2b, then the model's
  attribute container at 0xf2c).
- `font_tail_len` (§10.1, `CSkFont` 0): 6 bytes after the name (bold,
  italic, u32 size), no model-height byte or height
  (`corpus/5/box.skp`, "Tahoma" ending at 0xf8b8 then `00 00 0c 00 00
  00` and the dimension defaults `00 01 05 00 00 00 0a …`).
- `has_screen_text` (§10.11, `CTextStyle` 4): text defaults are 18
  bytes, no screen text colour and no screen font (`corpus/5/box.skp`
  text defaults from 0xf8fc; the font list from 0xf90e).
- `has_styles` (§4, §10.8): the file ends with the font list
  (`corpus/5/box.skp` ends at 0xf915); scenes hold no style pointer
  (`corpus/5/annotation-order.skp`: the first scene's block ends with
  the locked colour at 0xc24a3, the shadow settings follow).
- `texture_image_object` (§8.1, `CTexture` 4): no texture attribute
  pointer and no `CDib` object: a byte `01`, then the image's subtype,
  length and data in place (`corpus/5/annotation-order.skp`: `01 01 01
  00 00 00 40 46 00 00` after the name ending at 0x41fb, JPEG at
  0x4205).
- `dib_has_quality` (§8.2, `CDib` 2): no quality word after a JPEG
  (the f64 120 of the applied size follows the 17984 bytes).
- `dimension_has_font` (§10.11, `CDimension` 0): no font, alignment
  byte or arrow word after a dimension's text, linear or radial
  (`corpus/5/annotation-order.skp` at 0xc1a9e: text 0xc1ac0, first
  anchor 0xc1ac4).
- `dimension_has_text_position` (`CDimensionLinear` 4): no text
  position word at the end (`corpus/5/annotation-order.skp`: offset f64
  at 0xc1b50 and a zero f64, next object at 0xc1b60).
- `scene_has_photo` (§10.10, `CViewPage` 9): no matched-photo pointer;
  instead one more byte, `01` in every scene of the 92 files, before
  the animation byte (`corpus/5/annotation-order.skp`: `01 01` at
  0xc27d6, f64 −1, f64 −1, then the selected scene `7e 6d` at 0xc27e8). **Candidate** for which
  of the two bytes is the animation flag; `Scene17.one` holds the
  other.
- Content difference, not a layout: SketchUp writes the camera's
  aspect ratio (+129 of the body) as 0 into release 5 files
  (`match-photo.skp`, both cameras; 4:3 in release 6).
- Model: no styles, active style or style watermarks, no matched
  photos, dimension fonts/alignment/arrows/text positions at their
  defaults, no screen font or colour, fonts without model height, no
  two-point perspective, no JPEG qualities.
- Writer notes: styles, matched photos, dimension style fields, screen
  text, font heights, two-point perspective, JPEG qualities, and the
  display settings outside the block's parts.
- Tests: `release_neutral` now flattens the file into a table of
  objects, edits them, and writes it back as the older release with
  each object placed at its first reference (`Ar::pending`, test only);
  1177 files round-trip, 736 compared record by record, `years.rs`
  808 files; workspace 267 tests green. `common::assert_equivalent_*`
  accepts two models without styles.

## Release 4 (WP11)

- Grammar: release 4 joins `GRAMMAR`; all 92 `v8run/4` files and the 9
  of `corpus/4` read whole and reproduce byte for byte (101 files), and
  each reads to the same records as its `v8run/2013` save once the
  fields release 4 lacks are set aside (92 of 92).
- Version map: `CComponentInstance` 3, `CDrawingElement` 8,
  `CRenderingOptions` 25 (u32 at 0x19b, 0x325, 0x521 in both box
  files).
- `drawbase_has_locked` (§5.2, `CDrawingElement` 8): no locked byte
  before the layer pointer of any drawing element
  (`corpus/5/annotation-order.skp` instance at 0xa386a: `00 01 01` and
  five zero bytes up to the layer pointer at 0xa3905; release 4, 0xa0547:
  `00 00 01 01` and four, the pointer at 0xa05e1; one byte fewer before
  every layer pointer, the box's first edge at 0x1682 of release 5).
- `instance_has_name` (§7.2, `CComponentInstance` 3): no name string
  after the transform of an instance, group or image
  (`corpus/4/annotation-order.skp` instance at 0xa0547: transform ends
  0xa064b, six zero bytes follow; release 5, 0xa386a: the empty name
  after 0xa396f).
- `rendering_parts` (§10.7, `CRenderingOptions` 25): +0..+44,
  +56..+86, +121..+173 (129 bytes): no depth cue or endpoints
  (`00 04 00 00 00 00 07 00 00 00 00` at 0xec5 of the release 5 box)
  and no locked colour (`ff 00 00 ff` at 0xf24 of release 5).
  **Candidate** for the first gap's place by a byte, its edges being
  zero bytes.
- Model: instance names empty, nothing locked, the depth-cue,
  endpoint and locked-colour settings at the default document's.
- Writer notes: instance names, locks, and the display settings outside
  the block's parts.
- Tests: 1278 files round-trip, 828 compared record by record,
  `years.rs` 909 files; workspace 267 tests green; `verify.sh` green.

## Release 3 (WP12)

- Grammar: release 3 joins `GRAMMAR`; every release of the container
  but 2018–2020 is now a grammar release. All 92 `v8run/3` files and
  the 9 of `corpus/3` read whole and reproduce byte for byte (101
  files), and each reads to the model of its `v8run/2013` save by
  content (`years.rs`). The record-by-record comparison is not run for
  release 3: SketchUp 3 writes a definition's vertices and edges in
  another order (`box.skp`, the template figure's definition) and
  rounds the view direction its own way (last bit), so records differ
  in order though not in content.
- Version map: 45 classes; no `CAttribute*`, `CCamera`,
  `CFaceTextureCoords`, `CPageList`; `CComponentBehavior` 3,
  `CConstructionLine` 0, `CCurve` 3, `CEntity` 2, `CLayer` 1,
  `CRenderingOptions` 22, `CSketchUpModel` 10, `CThumbnail` 0,
  `CViewPage` 6.
- `has_attributes` (§5.1, `CEntity` 2): no attribute-container pointer
  in any preamble; the display settings start with the face style
  (`corpus/3/box.skp` 0xda4). No dictionaries, no texture placements
  (`CFaceTextureCoords` lives in a face's container).
- `camera_is_object` (§10.6): no `CCamera` object; a camera's first
  129 body bytes in place of the pointer (codec `Ar::inline`: no tag,
  no slot), the second triple the unit view direction, not the target
  (0xd3b: (−0.123, 0.952, −0.282), the direction to the release 4
  file's target). The model reads the target one inch along it.
- `thumbnail_run_len`: 7 bytes (`01 00 00 00`, 3 zero bytes) in all 92.
- `rendering_parts`: +0..+44, +56..+86, +121..+124, +129..+173 (125
  bytes): the 4 bytes between the sky and ground colours are absent too
  (sky `c6 cd d0 ff` then ground `d2 d0 b9 ff`).
- `space_run_len` (§4, §7.1): no zero runs in an entity container (the
  model's drawing base at 0xe25, the material count at 0xe2e), none
  after a definition's point, none before the scene list or the font
  list. **Candidate** for the definition's exact bytes.
- `definition_has_bits` (`CComponentBehavior` 3): no behaviour byte
  (the template figure's definition: `01` and 34 zero bytes after the
  timestamp at 0xa47d, thumbnail at 0xa4a4; release 4 holds 38 bytes there, from
  0xc337 to 0xc361).
- `layer_has_words` (`CLayer` 1): no u16 after the hidden byte, no u32
  at the end ("Layer0" at 0xe84; 17 bytes after the empty string).
- `curve_has_ends` (`CCurve` 3): two edge pointers before the curve's
  byte: the first edge (the one the curve is read in) and the last
  edge, written in the curve where it is new (`box.skp` 0xfa2 `0d 00
  0d 00`; `arc.skp`† 0xccc7 `f2 09 0c 80`: the arc's first edge and its
  last, ending at (39.37, 0, 0)). The writer links them through
  `file17::link_curve_ends` (first and last edge in stream order) and
  writes the file flattened (`write_flat`), each object where its first
  reference falls.
- `model_shadow_tail_len`: the document's shadow record holds 13 bytes
  after the north vector, a scene's 14 (`corpus/3/match-photo.skp` the
  document's record at 0xd433, the count at 0xd43c, against the count at
  0xf387 of `corpus/4/match-photo.skp`; `scene-no-camera.skp`† time at
  0xd3c1). **Candidate** for the absent byte.
- `has_selected_scene` (no `CPageList`): no selected-scene pointer.
- `scene_has_pair` (`CViewPage` 6): no two f64 after the animation byte
  (`corpus/3/match-photo.skp` scene ends `01 01 01` at 0xd55b; release 4
  holds the pair at 0xf4c5 of `corpus/4/match-photo.skp`).
- `guide_has_tail` (`CConstructionLine` 0): a guide line ends with its
  direction (`corpus/3/annotation-order.skp` 0xa2812); it reads as unbounded (±1e30, the
  bounds of the release 4 save).
- `options_tail_len`: 4 zero bytes after the option sets, not 6.
- `dimension_defaults_range`: the first 58 bytes (`ff 03 00 00 00`
  ending them before the text font at 0xd6b5).
- Content differences, not layouts: no scene hidden layers
  (`two-scenes.skp`†), camera aspect 0 (as in 4 and 5).
- Writer notes: attribute dictionaries, texture placements (counted as
  the builder leaves them out), and those of releases 4 to 8.
- Tests: 1379 files round-trip (101 per release 3 to 8), 828 compared
  record by record (releases 4 to 2016), `years.rs` 1010 files;
  workspace 267 tests, clippy, fmt and `verify.sh` green.
