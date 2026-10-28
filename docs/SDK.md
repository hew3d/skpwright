# Using the OpenSKP SDK

OpenSKP reads and writes SketchUp `.skp` files without the Trimble SDK,
for every release: 3, 4, 5, 6, 7, 8, 2013, 2014, 2015, 2016, 2017 and
2026. One library and one API serve all of them, and every file comes out
as the same `Model`. Releases 3 to 8 and 2013 to 2017 share the stream
container (`{3.x}` to `{17.x}`); the 2026 container (`{26.x}`) is what
current SketchUp saves. The core is a pure-Rust library whose only
dependency is a DEFLATE decoder; a CLI and a C ABI are built on top of
it, and any language that can parse JSON can consume the C ABI's output.

| release | container | read | written |
|---|---|---|---|
| 3, 4, 5, 6, 7, 8 | stream | yes | yes (`Model::write_as`, `openskp_write_release`) |
| 2013, 2014, 2015, 2016, 2017 | stream | yes | yes (`Model::write_as`, `openskp_write_release`) |
| 2026 | 2026 | yes | yes (`Model::write`, `openskp_write`) |

SketchUp numbered its releases 3 to 8 and then by year from 2013, so
there are no releases 9 to 12. See "Caveats" at the end for the evidence
behind each release.

Read support covers concrete meshes (world-space capable), the
component/group hierarchy with transforms, materials (solid and textured,
including embedded images and per-corner UVs), layers, per-entity
visibility, scenes, guides, attribute dictionaries, annotations, and the
document's settings, on both containers; the test suite checks every
2026 corpus file against its release-2017 original and against the
COLLADA export both share. Writing is supported for both containers: a
lossless `Document` (2026) or `StreamDocument` (any release 3 to 2017)
that round-trips a file byte for byte and takes surgical edits, and
`Model::write`, which authors a 2026 file, and `Model::write_as`, which
authors a file of any release from 3 to 2017, both from any model,
including one read from another release (see "Writing"
below and `docs/WRITING.md`).

## The Rust crate

```toml
[dependencies]
openskp = "0.5"
```

The core crate's only runtime dependency is a pure-Rust DEFLATE decoder.

### Reading a model

```rust
let model = openskp::Model::read("model.skp")?;          // from a path
let model = openskp::Model::parse(&bytes)?;              // from memory

println!("{} ({} definitions, {} materials)",
         model.version, model.definitions.len(), model.materials.len());
```

`Model` exposes the document as plain data:

| field / method | contents |
|---|---|
| `version`, `model_guid` | header identification (`model_guid` is `Some` for every file read, from the stream container's header or a 2026 file's `meta/meta.dat`, and `None` only for a model built in code) |
| `container` | which file layout the model was read from: `Container::Stream` or `Container::Zip` |
| `definitions` | component/group definitions (`name`, `guid`, map slot, `behaviour`, `timestamp`) |
| `instances` | placements: persistent id (`pid`), definition ref, 13-value transform, name, global store-map `slot` |
| `geometry` | per-definition/root `GeometryRun`s: resolved `Topology` counts, a materialized `Mesh`, child `PlacedInstance`s, placed `SectionPlane`s, `GuidePoint`s and 3D `Polyline`s |
| `materials`, `layers`, `guides`, `attributes`, `images` | appearance and document data |
| `scenes` | the document's named views, as typed `Scene`s (see below) |
| `camera`, `rendering`, `shadows`, `units` | the current view and document settings: `Camera`, `RenderingOptions`, `ShadowInfo`, `Units` |
| `styles`, `active_style`, `watermarks` | saved `Style`s, the index into `styles` of the active one, and the current view's `Watermark`s |
| `fonts`, `texts`, `dimensions`, `radial_dimensions` | annotation entities: `Font`s, and `Text`/`Dimension`/`RadialDimension` entities that index into `fonts` |
| `diagnostics` | every anomaly the walk recorded — an empty desync set is the clean-parse signal |
| `scene()` | the composed instance tree as `Node`s with world transforms, inherited materials, visibility |
| `material_of(slot)`, `layer_of(slot)`, `applied_size_of(slot)` | resolve store-map slot references from meshes/instances |
| `to_json()`, `mesh_json()` | the whole model, or per-run meshes + composed scene, as JSON |

### Geometry

Coordinates are exposed in **metres** (the file stores f64 inches;
`openskp::INCH` is the conversion constant). A `Mesh` holds vertices,
edges with soft/smooth flags, and faces as ordered vertex rings (outer
ring plus hole rings, wound to agree with the decoded plane normal).
`Mesh::vertices_in` keeps each vertex's inches as the file stores them:
about a fifth of real coordinates share a metre value with a
neighbouring inch value, so a writer stores the file's own inches while
they still give the vertex's metres, and an unedited vertex keeps its
bits. A program that moves a vertex changes `vertices` only.

```rust
for run in &model.geometry {
    let t = &run.topology;                 // a 1 m box: 8 / 12 / 6
    println!("v={} e={} f={}", t.vertices, t.edges, t.faces);
}
```

Each `Instance`/`PlacedInstance` carries the placing object's persistent
id (`pid`) — the join key into `Scene::hidden_entities` — and, on a
stream-container file read exactly, its global store-map `slot`; `slot` is `None` on
the byte-scan fallback and on 2026 files, and `pid` is `0` on
the byte-scan fallback. `GeometryRun` also carries `sections: Vec<SectionPlane>`
— the section planes placed directly in that run, in the run's LOCAL
frame (unit normal `plane[0..3]`, offset `plane[3]`, inches), read on
both containers; `Scene::active_section_planes` names them by `pid`, and
`GeometryRun::active_section` is the `pid` of the plane currently cutting
that run's entity list (the model's own active cut, outside any scene).
The 2026 container records it for every container (`0x1394`); a
stream-container file records the root list's in the root tail (§4l), so
there it is read for the root run only and is `None` for definitions.

### World space and UVs

`Model::scene()` composes transforms down the instance tree. For textured
faces, `MeshFace::uv_xform(side, applied_size)` returns the projection
that maps face positions to UVs — matching SketchUp's own COLLADA export
per corner:

```rust
for node in model.scene() {
    // node.world: row-major 4x4; node.material: inherited material slot
    // node.hidden / node.layer: visibility inputs
}
```

A material's `opacity` changed in 0.5.0: the file stores a
transparency, and `opacity` is now one minus it (0.4 returned the stored
value, so house.skp's tinted glass read 0.52 where it now reads 0.48).
Only a value of 0.5 reads the same in both.

### Document settings

`Model` carries the document's saved view and display settings as typed
structs, shared by both readers: `Camera`, `RenderingOptions`,
`ShadowInfo`, `Units`, `Style`, `Watermark`, `Axes`, `TextDefaults`,
`DimensionDefaults`, `Animation`, `SceneProperties`, `Scene`, `Font`,
`Anchor`, `Leader`, `Text`, `Dimension`, `RadialDimension`, `Strokes`,
`MatchPhoto`, and `Behaviour` (a definition's component behaviour). Positions are in metres and angles in degrees,
matching the rest of the API; the one value kept in the document's
display unit is `Units::length_snap_length`.

```rust
if let Some(cam) = &model.camera {
    println!("eye {:?}, fov {} deg", cam.eye_m, cam.fov_deg);
}
println!("length unit {}", model.units.length_unit);
for style in &model.styles {
    println!("{}: {} watermark(s)", style.name, style.watermarks.len());
}
```

`RenderingOptions` holds the full set of display-settings fields
(edges, profiles, shadows-on-faces-style toggles, background/sky/ground
colors, section-plane display, and more), including the Model Info ▸
Components settings `component_axes` (show component axes while
editing) and `fade_rest_of_model` / `fade_similar_components`
(opacities 0–1); `style_view()` reduces it to just the fields a saved
style records — component editing isn't one of them — and
`section_planes()` / `section_cuts()` decode the packed section-display
bits. A `Style` pairs a `RenderingOptions` with its own `Watermark`s.
2026 records: `docs/SKP_FORMAT.md` §16.10; stream-container layout: §10.7.

`Model::axes` is the model axes (`origin_m`, and unit vectors `x`, `y`,
`z`), and `Model::text_defaults` / `Model::dimension_defaults` are the
defaults applied to newly created texts and dimensions: a `font` index
into `Model::fonts` (`None` when unset), an `arrow` style (0 none, 1
slash, 2 dot, 3 closed, 4 open), and RGBA colors — dimensions also
carry `aligned` (text aligned to the dimension line vs. the screen) and
`text_position` (0 above, 1 centred, 3 below). All three are `None`
only when the record could not be located; in a stream-container file they sit in
the document tail after the shadow record (`docs/SKP_FORMAT.md`
§10.11), in a 2026 file under `0x01fc` / `0x01fe` / `0x01ff` (§16.3,
§16.13). `Model::anti_aliased_textures` (Model Info ▸ Rendering) is
`Option<bool>` for the same reason, read from the style manager's tail
in the stream container (§10.11) and from `0x020c` in 2026 (§16.3).

`Model::animation` (`Animation`: `transitions`, `transition_s`,
`delay_s` — seconds each scene is shown — and `loop_slideshow`) and
`Model::geo_located` (the model has a geo-location set) are read from
the model's attribute dictionary in both containers rather than a
dedicated settings record; `animation` defaults to all-zero/`false`
fields when the corresponding attributes are absent.

`scenes` changed in 0.4.0 from `Vec<String>` (names only) to
`Vec<Scene>`: each `Scene` carries its name, description, which parts
it saves (`Scene::saved: SceneProperties`), and the saved parts
themselves (`camera`, `rendering`, `style`, `shadows`, `axes`,
`hidden_entities`, `active_section_planes`, `hidden_layers`,
`in_animation`) — present exactly when `saved` reports that property.
`hidden_layers` holds indices into `Model::layers` (stream-container layout:
`docs/SKP_FORMAT.md` §10.10; 2026: §16.15). Code that only read
scene names now reads `scene.name` on each `Scene`.

`Text` and `Dimension` are annotation entities (persistent id, an
`Anchor` — what they're attached to: kind, point, and the anchored
entity's persistent id when one is stored — and a `font` index into
`Model::fonts`); `Definition` gained `behaviour: Behaviour` (glue,
cuts-opening, camera-facing, shadow flags) and `timestamp` (the
definition's last-edit time, UNIX seconds, 0 when unavailable).

A file of any release from 3 to 2017 is read whole by its grammar (`Diagnostic::WholeFile`):
every record in the place the format gives it, nothing searched for. A
file the grammar refuses — one holding a structure that is not decoded,
named in `Diagnostic::WholeFileRefused` — is served by the continuous
walk. The **byte-scan fallback** — used only when both fail, for a
stream-container file the grammar refuses and the continuous walk
cannot read (a damaged file, or one of a version the grammar does not
hold), and recorded as a diagnostic when it triggers — cannot resolve these as fully: it leaves `texts`, `dimensions`,
and `fonts` empty, and scene entity-id lists (`hidden_entities`,
`active_section_planes`, `hidden_layers`) empty. Instances and placed
components on the fallback carry `pid = 0` and `slot = None`, since it
cannot resolve persistent ids or global map slots. `camera`, `rendering`,
`shadows`, `units`, `styles`, `watermarks`, `axes`, `text_defaults`,
`dimension_defaults`, `anti_aliased_textures`, `animation`, and
`geo_located` are unaffected, except that the `font` index inside
`text_defaults`/`dimension_defaults` comes back `None` unless the tail
happens to redefine that font inline (fonts otherwise come from the
map, which the fallback doesn't have).

### Error handling and diagnostics

`Model::parse` fails only when the container is unrecognized or
unusable: a 2026 archive with no end-of-central-directory record, no
`model.dat`, an empty or unreadable `model.dat` (its single top record
cannot be framed) or an entry that fails its CRC-32; or a stream-container file whose
header is not a `.skp`. Out of memory is an `Error`, not an abort, on both paths:
the stream container's store map and the 2026 reader's entry buffers are
reserved fallibly, so a host with a fixed memory budget (wasm) gets a
message such as `"out of memory while reading the model section at 0x…
(N bytes in): the model is larger than this process can hold"`. The stream
store map is released before texture extraction, to keep the peak below
the model's final resident size.

Everything else parses, and anomalies are never silent: they land in
`model.diagnostics`. On a 2026 file a damaged entity container, material
or settings section is skipped and recorded as `Diagnostic::Skipped`
(geometry before the damage survives), and a record tag the reader does
not know at the top level of `model.dat` or among an entity container's
children — where a newer release's additions would appear — is recorded
as `Skipped { class: "unknown … record 0x…" }` rather than dropped;
records inside settings sections are read by tag and unknown ones there
are not reported. On a
stream-container file the diagnostics are resyncs, skipped records, filtered runs and
fallback decisions.

`openskp::header_info` identifies any SketchUp file's version (and, for
the stream container, releases 3 to 2017, its model GUID) from the header alone, even ones the
reader then refuses. `detect_container` tells the 2026 container
(`Container::Zip`) from the stream container (`Container::Stream`); both
read to the same `Model`. A 2026 file's `model_guid` comes from
`meta/meta.dat` and is new on every save, its geometry-run offsets are
positions in the archive's `model.dat`, and `images` lists every PNG/JPEG
entry in the archive.

Every release of the stream container from 3 to 2017 (`{3.0.1}` … `{8.0.1}`,
`{13.0.1}` … `{17.x}`) is read by the same grammar, parameterised by
release, and gives the same `Model`; what a release cannot hold reads as the default document's value
(`docs/SKP_FORMAT.md` §14.4, "Model-level defaults"), and the content
differences that are SketchUp's behaviour, not layout, stay (no
`dynamic_attributes` dictionary written by releases up to 6, camera aspect
ratio 0 up to release 5, no scene hidden layers in release 3). A file whose version string is no release of the container (2018 and
later; nothing of 2018 to 2025 has been observed) still reads, through
the continuous walk, with `Model::release()` `None`; only `verify`,
`records`, `repack` and writing refuse it by its release.

## Writing

Three levels, all in `docs/WRITING.md`:

```rust
// 1. Lossless document: the same bytes back, and surgical edits.
let mut doc = openskp::Document::read("model.skp")?;   // 2026 files only
doc.set_material_color("Wall", [200, 30, 30], 1.0)?;   // one document attribute
doc.set_vertex(pid, [1.0, 2.0, 0.5])?;                 // one record (metres)
doc.set_transform(instance_pid, transform)?;           // one record
doc.set_hidden(pid, true)?;
doc.set_layer_visible("Furniture", false)?;
doc.rename_definition("Chair", "Stool")?;
doc.set_camera(&camera)?;
doc.write_to("edited.skp")?;                           // every other byte unchanged

// 2. Authoring from a Model, as any release: a file converts, a
//    Model built in code (from Model::default()) writes.
let model = openskp::Model::read("model-2017.skp")?;
model.write("new-2026.skp")?;                          // == Document::from_model(&model)?.write_to(..)
let model = openskp::Model::read("warehouse-2026.skp")?;
model.write_as("for-make-2017.skp", openskp::Release::R2017)?;  // == StreamDocument::from_model(&model, Release::R2017)?.write_to(..)

// A stream-container file of any release the grammar holds (3 to 8, 2013 to
// 2017: `Release::ALL`). The notes list what the release cannot hold;
// a release the container never had (2018 and later) is an error naming
// those that are written.
let notes = model.write_as("for-2016.skp", openskp::Release::R2016)?;   // Vec<String>
let (bytes, notes) = model.to_release(openskp::Release::R2015)?;        // the same, in memory
// With the save time and seed given, the same model and release write the same
// bytes (otherwise each call draws a new seed for the GUIDs it makes):
let env = openskp::WriteEnv { unix_time: 1_700_000_000, seed: 42 };
let (bytes, notes) = model.to_release_with(openskp::Release::R2015, env)?;  // also write_as_with
let sd = openskp::StreamDocument::from_model(&model, openskp::Release::R2016)?;
assert_eq!(model.release(), None);   // read from a 2026 file; Some(Release::R2017) for model-2017.skp

// 3. The record tree, for anything the setters do not cover.
let mut root = doc.tree()?;                            // openskp::Record
root.path_mut(&[0x01fa, 0x34bc])...;
doc.set_tree(&root);
```

`Document::model()` decodes the same `Model` as `Model::parse`. `Document`
keeps every entry's original DEFLATE stream while the entry is untouched
and re-encodes a changed one with the same zlib settings SketchUp uses, so
`Document::repack()` followed by `write()` still reproduces a SketchUp
file byte for byte. Persistent ids survive authoring: an entity keeps its
`pid`, so a scene's `hidden_entities` written from one model still name
the same entities when the file is read again.

A stream-container file takes in-place edits through `StreamDocument`, which keeps the
file byte for byte and offers the same setters for vertex coordinates,
instance transforms, the hidden flag and a solid material's colour and
opacity (each changes only the bytes of that field). An id the file
reuses across definitions is refused, since the setter could not tell
which entity is meant.

`StreamDocument::from_model(&model, release)` authors a stream-container
file of the release named: every object of the stream written through
one store map, by the layouts that reproduce SketchUp's own files byte
for byte. `StreamDocument::notes()` lists
what the model held that the file could not take (an annotation
anchored to an entity the model does not hold, a watermark without its
image). `StreamDocument::verify()` holds any stream-container file to the whole
grammar, `StreamDocument::records()` prints its records, and
`StreamDocument::repack()` writes the file anew from them.
`Document::verify(file)` and `Document::records()` do the same for a
2026 file, held to its archive and to the record tree of `model.dat`;
`openskp::verify(bytes)` and `openskp::records(bytes)` take a file of
either container. What a
stream-container file written from a model carries and leaves behind is listed in
`docs/WRITING.md`, with what SketchUp Make 2017 was found to accept.

What `Model::write` does not carry: the undecoded records of
`docs/SKP_FORMAT.md` §16.16, which are written at the constant values
every corpus file shares, and, in a 2026 file, a stream-container definition's
point (`Definition::point_m`), for which the 2026 container has no record.
A `Document` edit keeps all of them.

Beyond geometry and settings, a model carries what the files store of
each object: `Model::dictionaries` holds the attribute dictionaries of
the model and its objects (`Attributes { owner: Owner, dictionaries }`,
each `Dictionary` a name and typed `Value` entries); every drawing
element — text, dimension, guide, guide point, section plane, edge —
has its `layer`, `material` and `hidden`; every one, faces, edges and
placed images included, whether it `casts_shadows` and
`receives_shadows`; a `PlacedInstance` its `guid` and `locked`; a `Definition` its
`thumbnail`, `thumbnail_camera`, `flag` and `point_m`; a `Scene` its
`thumbnail` and `match_photo`; a `Style` its `strokes` and the `items`
its settings do not name; a `Material` its
`colorize_type`; a `GuidePoint` its `flag`; a `Text` whether its
`leader_hidden`; a `Font` its `model_height` and `height_m`; a
`Camera` its `aspect_ratio`, `scale_2d` and `offset_2d`; the model its
`thumbnail` and `preview`, `classifications`, `active_layer`,
`current_material`, `selected_scene` and `app_session_count`. Each of
these types except `Attributes`, `Guide`, `ImagePlacement`, `Material`,
`Style`, `Font` and `Camera` has a `Default`, so a program builds one by
naming the fields it sets; the fields added in 0.5.0 break a struct
literal that names every field.

## The command-line tool

```sh
cargo run -p openskp-cli --release -- <command> [options] <file>...
```

```
openskp [global options] <command> [options] <file>...
```

Global options come before the command and apply to every command; a
command's own options come after it; the files come last. An option
after a file is refused, and `--` ends the options for a file whose name
starts with a dash.

| command | output |
|---|---|
| `openskp convert [--to <release>] [--force] <in> [<out>]` | the file as another release: a 2026 file as release 2017 (which SketchUp 2017 and later open), any other as 2026; `--to` names 2026 or a release of the stream container (`2017`, `2016`, `2015`, by year or number: `3` … `8`, `2013` … `2017`, `13` … `17`; any other release is refused); `<out>` defaults to `<name>-<release>.skp` beside the input (`<name>-5.skp` for release 5, `<name>-2013.skp` for 2013); the notes of what the release cannot hold go to stderr |
| `openskp model <file>` | human-readable summary: definitions, geometry, materials, layers, settings, diagnostics |
| `openskp id <file>` | version and model GUID; for a 2026 or unrecognised file the container, for a stream-container file the release and whether it is read and written |
| `openskp json <file>` | the full model as JSON on stdout |
| `openskp mesh <file>` | concrete meshes + the composed scene as JSON on stdout |
| `openskp verify [--records] <file>` | hold a file of either container to everything known of its format; `--records` prints every record |
| `openskp copy [--repack] [--force] <in> <out>` | the same bytes back, for either container (a stream-container file is written as it stands); `--repack` writes the file anew from its content |

| global option | |
|---|---|
| `-q`, `--quiet` | errors only: no notes, no status lines |
| `-h`, `--help` | the help page; after a command, that command's page |
| `-V`, `--version` | the version |

Results go to stdout, notes and errors to stderr. A help page that was
asked for is output and exits 0; a command line that was not understood
prints what was wrong and the page to stderr. `convert` and `copy`
refuse to replace a file unless `--force` is given.

| exit status | |
|---|---|
| 0 | the command ran |
| 1 | a file could not be read, converted, verified or written |
| 2 | the command line was not understood |

The commands are the `openskp_cli` library's (`openskp_cli::run`), which
the binary calls with its arguments.

The tool has no command for the in-place edits the library offers
(`StreamDocument` and `Document`: move a vertex, hide an edge, recolour a
material, set the camera); a program uses the library for those.

## The C ABI

`openskp-capi` builds `libopenskp` as both a static and a dynamic library
with the header [`crates/openskp-capi/include/openskp.h`](../crates/openskp-capi/include/openskp.h):

```c
#include "openskp.h"

openskp_model *m = openskp_open("model.skp");     /* or openskp_parse(buf, len) */
if (m) {
    const char *json = openskp_model_json(m);     /* owned by m */
    const char *mesh = openskp_mesh_json(m);      /* meshes + composed scene */
    openskp_write(m, "copy-2026.skp");             /* 2026; 0 on success */
    openskp_write_release(m, "copy-2017.skp", 2017); /* any release 3 to 2017; 0 on success */
    openskp_write_release(m, "copy-2016.skp", 2016); /* 0; 3 = release not written */
    /* ... */
    openskp_free(m);
}
```

Build and run the bundled smoke test:

```sh
cargo build -p openskp-capi --release
cc crates/openskp-capi/examples/smoke.c \
   -I crates/openskp-capi/include \
   -L target/release -lopenskp \
   -o /tmp/openskp_smoke
/tmp/openskp_smoke corpus/2017/box.skp
```

All decoding lives in the Rust core; the C layer is a binding only.
Returned strings are owned by the handle and valid until `openskp_free`.
The JSON accessors are the portable surface — typed accessors are added
as consumers need them.

The C ABI covers reading, the JSON surfaces and writing a model as
2026 or as any release 3 to 2017. It does not yet expose what the Rust crate adds
beyond that: `verify`, `records` and `repack`, a byte-for-byte copy,
the document layers' in-place edits, or the notes a write produces.

### The JSON surfaces

`openskp_model_json` / `Model::to_json` emit the document: version, GUID,
definitions (name, guid, timestamp, behaviour), instances (persistent
id, definition, translation, group flag), geometry-run topology,
materials (with texture metadata), layers, scenes (name, description,
saved-property bits, camera, rendering, style name, shadows, axes,
hidden-entity, active-section-plane and hidden-layer index lists,
in-animation flag), guides, attributes, images, the document's
`camera`, `rendering`, `shadows`, `units`, `axes`, `text_defaults`,
`dimension_defaults`, `anti_aliased_textures`, `animation`, and
`geo_located`, `styles` (with their `active_style` index) and their
watermarks, `watermarks` (the current view's), `fonts`, `texts`,
`dimensions`, and any desync diagnostics. `container` is
`"stream"`, `"zip"` or `"unknown"`.

`openskp_mesh_json` / `Model::mesh_json` emit render-ready data: per-run
vertices (metres), edges, faces as index rings with per-side material
slots and UV transforms, plus a `scene` array of leaves — run index,
row-major 4×4 world matrix, and the inherited material slot — for
world-space assembly in any language.

## Guarantees and limits

- **Validated equivalence.** The test suite proves world-space vertex,
  face-ring, material, and UV equivalence against SketchUp's own COLLADA
  exports, from minimal pairs up to a 10.6 MB production model
  (`cargo test --workspace --release`).
- **Supported releases.** Releases 3 to 8, 2013 to 2017 and 2026; every
  2026 corpus file reads equivalent to its release-2017 original in geometry, scene, materials, layers, UVs, scenes,
  guides, and document settings (camera, rendering options, shadows,
  units, styles, scenes' saved parts, axes, annotation defaults,
  anti-aliased textures, animation, and geo-location), and the 2026
  benchmark meets the same COLLADA oracle. `images` (every archive
  image) and `attributes` (explicitly typed in 2026, a byte scan in 2017)
  legitimately differ between the two, as does the conversion's own
  added watermark (see `docs/SKP_FORMAT.md` §16.14). ZIP entries over
  1 GiB, or claiming more compression than DEFLATE can reach, are
  refused. Every file of every release in the corpus reads whole by one
  grammar and writes back byte for byte (`docs/SKP_FORMAT.md` §14).
- **Writing.** Every release. 2026: `Document::open(b).write() == b`
  for every corpus file, with and without re-encoding every entry;
  every corpus model writes and reads back equivalent under the same
  harness that holds the two readers to each other; and SketchUp's
  re-saves of converted corpus files read equivalent to the written
  files. Stream container: every corpus file reproduces byte for byte from its
  records through a store map assigned anew; every corpus model of
  either container writes as a file of each release that reads back
  equivalent; a file takes same-length in-place edits.
  SketchUp Make 2017 opens the written files of every release, and its
  saves of them read equivalent to what was written (`docs/WRITING.md`,
  and the SketchUp acceptance record in `docs/DEVELOPMENT.md`).
- Some record contents remain unknown but are skipped with exact extents
  — see `docs/SKP_FORMAT.md` §15 and §16.9 for the inventory.

## Writing other releases

`Model::release()` is the release of the stream container a model was read
from (`None` for 2026, or a model built in code). Before 2017 a file
stores no persistent ids, so `pid` there is the store-map slot: unique and
stable for that file, not across SketchUp saves. Writing such a model as
release 2017 keeps the slot ids as pids. `Model::write_as` and `Model::to_release`
return a note for each loss, among them the ids a release before 2017 does
not store (`persistent ids are not stored by release N; SketchUp assigns
new ones`), for a model whose ids were saved by SketchUp; a model read
from a release before 2017 has no ids to lose. `openskp_write_release(model, path, release)` takes
the release as the number in its version string (`3` … `8`, `13` … `17`)
or as the year (`2013` … `2017`) and returns 0 (written), 1 (NULL
argument or a path that is not UTF-8), 2 (I/O or model error) or 3
(release not written: 2018 and later, or any number no release used); the
notes are not returned over the C ABI. Every release from 3 to 2017 is
written, so a release 3 file, the oldest, takes the most notes (no
attribute dictionaries, texture placements, styles, preview image and so
on; `docs/SKP_FORMAT.md` §14.4).

## Caveats

- **Provenance.** Every observed file of releases 3 to 6 and 2013 to 2016
  was written by SketchUp Make 2017 saving to that release; releases 7 and 8 have also been read from files SketchUp 7 and 8 themselves wrote, models outside the repository. Nothing written by SketchUp 3 to 6 has been seen, so a few
  layout details of those releases are marked candidate in the spec.
  Releases 2018 to 2025 are unobserved.
- **Evidence depth.** Release 2017 has 92 authored minimal pairs, COLLADA
  oracles and production-scale third-party models; 2026 has a twin of
  every 2017 file but one plus a production model; each other release has ten
  committed files (the checkpoint set, `corpus/README.md`), a pinned
  92-file same-session save set checked when `OPENSKP_YEARS_DIR` is set,
  and a mutation test showing those files detect every per-release rule that reading them or writing them back consults (`docs/DEVELOPMENT.md`).
  Reading is the same code path for all releases; the volume of evidence
  behind each is not equal.
