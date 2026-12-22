# Using the Skpwright SDK

Skpwright reads and writes SketchUp `.skp` files without the Trimble SDK:
releases 3 to 8 and 2013 to 2020 (the stream container) and releases
2021 to 2027 (the archive container, which the format specification
calls the 2026 container). One library and one API serve both, and
every file comes out as the same `Model`. The stream container is
`{3.x}` to `{20.x}`; the archive container is `{21.0.339}` to
`{27.0.267}` in the observed files. The core is a pure-Rust library
whose only dependency is a DEFLATE decoder; a CLI, a C ABI and packages
for JavaScript and Python are built on top of it, and any language that
can parse JSON can consume the C ABI's output.

| release | container | read | written |
|---|---|---|---|
| 3, 4, 5, 6, 7, 8 | stream | yes | yes |
| 2013, 2014, 2015, 2016, 2017, 2018, 2019, 2020 | stream | yes | yes |
| 2021, 2022, 2023, 2024, 2025 | archive, revisions 8 to 17 | yes | yes, each as one build of its year |
| 2026 and 2027 (`{26.2.0}`, `{27.0.267}`) | archive, revisions 17 and 18 | yes | yes |

Every release is written by `Model::write` and `Model::to_bytes` with
the release named in `WriteOptions`, and over the C ABI by
`skpwright_write_target` and `skpwright_write_release`. With no release
named, every entry point writes 2027.

SketchUp numbered its releases 3 to 8 and then by year from 2013, so
there are no releases 9 to 12. See the
[support matrix](../README.md#support-matrix) and "Caveats" at the end
for the evidence behind each release.

Read support covers concrete meshes (world-space capable), the
component/group hierarchy with transforms, materials (solid and textured,
including embedded images and per-corner UVs), layers, per-entity
visibility, scenes, guides, attribute dictionaries, annotations, and the
document's settings, on both containers; the test suite checks every
2026 corpus file against its release-2017 original and against the
COLLADA export both share. Writing has two forms. `Model::write` authors
a file of any release from any model, including one read from another
release. `Document` keeps a file of either container byte for byte and
takes edits that change one field (see "Writing" below and
`docs/WRITING.md`).

## The Rust crate

```toml
[dependencies]
skpwright = "0.9"
```

The core crate's only runtime dependency is a pure-Rust DEFLATE decoder.
It contains no `unsafe` code, and its minimum supported Rust version is
1.100.

Every Rust example in this guide is a complete program that uses the
stable API only. The examples are compiled by the test suite and not
run.

### Stability

The stable API is what the crate exports with its default features:
everything this guide shows outside the section "The `unstable`
feature". Until 1.0, a minor release (0.x.0) may change it, and the
changelog lists each change with its replacement. From 1.0 on, a 1.x
release removes or changes nothing in the stable API, and the minimum
supported Rust version rises only in a minor release, never in a patch
release.

`ErrorKind`, `Container`, `Diagnostic`, `FileInfo` and `Written` are
`#[non_exhaustive]`: a later release can add a variant or a field, so a
`match` on one of the enums needs a wildcard arm. `Model`'s data
structs are not marked, and their public fields are the part of the API
most likely to change before 1.0.

### Reading a model

```rust,no_run
use skpwright::Model;

fn main() -> Result<(), skpwright::Error> {
    let model = Model::read("model.skp")?;          // from a path

    let bytes = std::fs::read("model.skp").expect("the file is read");
    let same = Model::parse(&bytes)?;               // from memory
    assert_eq!(model.version, same.version);

    println!(
        "{} ({} definitions, {} materials)",
        model.version,
        model.definitions.len(),
        model.materials.len()
    );
    Ok(())
}
```

To identify a file without building its model, call `inspect`:

```rust,no_run
use skpwright::{inspect, Container};

fn main() -> Result<(), skpwright::Error> {
    let bytes = std::fs::read("model.skp").expect("the file is read");
    let info = inspect(&bytes)?;
    match info.container {
        Container::Stream => println!("stream file, GUID {:?}", info.guid),
        Container::Archive => println!("archive file, revision {:?}", info.revision),
        _ => {}
    }
    match info.release {
        Some(release) => println!("{} is release {release}", info.version),
        None => println!("{} names no release", info.version),
    }
    Ok(())
}
```

`FileInfo` holds the container (never `Unknown`), the header's version
string, the release that string names (`None` when it names no release
of the file's container), the model revision of an archive file and the
model GUID of a stream file. A stream file is identified from its
header alone. An archive file is opened as a `Document` opens it, and
`inspect` returns that error when the open fails. Bytes of neither
container give `ErrorKind::NotSketchUp`. `detect_container(bytes)`
answers the container question alone and never fails: it returns
`Container::Unknown` for anything else.

`Model` exposes the document as plain data:

| field / method | contents |
|---|---|
| `version`, `model_guid` | header identification (`model_guid` is `Some` for every file read, from the stream container's header or an archive-container file's `meta/meta.dat`, and `None` only for a model built in code) |
| `container` | which file layout the model was read from: `Container::Stream` or `Container::Archive`; `Container::Unknown` for a model built in code |
| `revision`, `revision()` | the model revision of an archive-container file as a number, `Option<u16>`; `None` for any other model |
| `definitions` | component/group definitions (`name`, `guid`, map slot, `behavior`, `timestamp`) |
| `instances` | placements: persistent id (`pid`), definition ref, 13-value transform, name, global store-map `slot` |
| `geometry` | per-definition/root `GeometryRun`s: resolved `Topology` counts, a materialized `Mesh`, child `PlacedInstance`s, placed `SectionPlane`s, `GuidePoint`s and 3D `Polyline`s |
| `materials`, `layers`, `guides`, `images` | appearance and document data |
| `attributes` | the entries of the option sets (units, animation and similar settings) whose value is an integer, a double or a boolean, in stored order: `Attribute { key, value: AttrValue }`. The entries of attribute dictionaries are in `dictionaries` |
| `scenes` | the document's named views, as typed `Scene`s (see below) |
| `features` | what only the archive container holds: hatch patterns, layer folders, environments, physically based materials, the coordinate reference system, snaps, procedures and the newer page settings (see "Post-2017 features") |
| `camera`, `rendering`, `shadows`, `units` | the current view and document settings: `Camera`, `RenderingOptions`, `ShadowInfo`, `Units` |
| `styles`, `active_style`, `watermarks` | saved `Style`s, the index into `styles` of the active one, and the current view's `Watermark`s |
| `fonts`, `texts`, `dimensions`, `radial_dimensions` | annotation entities: `Font`s, and `Text`/`Dimension`/`RadialDimension` entities that index into `fonts` |
| `diagnostics` | every anomaly the walk recorded — an empty desync set is the clean-parse signal |
| `scene()` | the composed instance tree as `Node`s with world transforms, inherited materials, visibility |
| `material_of(slot)`, `layer_of(slot)`, `applied_size_of(slot)` | resolve store-map slot references from meshes/instances |
| `to_json()`, `mesh_json()` | the whole model, or per-run meshes + composed scene, as JSON |

### Geometry

Coordinates are exposed in **meters** (the file stores f64 inches;
`skpwright::INCH` is the conversion constant). A `Mesh` holds vertices,
edges with soft/smooth flags, and faces as ordered vertex rings (outer
ring plus hole rings, wound to agree with the decoded plane normal).
`Mesh::vertices_in` keeps each vertex's inches as the file stores them:
about a fifth of real coordinates share a meter value with a
neighboring inch value, so a writer stores the file's own inches while
they still give the vertex's meters, and an unedited vertex keeps its
bits. A program that moves a vertex changes `vertices` only.

```rust,no_run
fn main() -> Result<(), skpwright::Error> {
    let model = skpwright::Model::read("box.skp")?;
    for run in &model.geometry {
        let t = &run.topology;                 // a 1 m box: 8 / 12 / 6
        println!("v={} e={} f={}", t.vertices, t.edges, t.faces);
    }
    Ok(())
}
```

Each `Instance`/`PlacedInstance` carries the placing object's persistent
id (`pid`) — the join key into `Scene::hidden_entities` — and, on a
stream-container file read exactly, its global store-map `slot`; `slot` is `None` on
the byte-scan fallback and on archive-container files, and `pid` is `0` on
the byte-scan fallback. `GeometryRun` also carries `sections: Vec<SectionPlane>`
— the section planes placed directly in that run, in the run's LOCAL
frame (unit normal `plane[0..3]`, offset `plane[3]`, inches), read on
both containers; `Scene::active_section_planes` names them by `pid`, and
`GeometryRun::active_section` is the `pid` of the plane currently cutting
that run's entity list (the model's own active cut, outside any scene).
The archive container records it for every container (`0x1394`); a
stream-container file records the root list's in the root tail (§4l), so
there it is read for the root run only and is `None` for definitions.

### World space and UVs

`Model::scene()` composes transforms down the instance tree. For textured
faces, `MeshFace::uv_xform(side, applied_size)` returns the projection
that maps face positions to UVs — matching SketchUp's own COLLADA export
per corner:

```rust,no_run
fn main() -> Result<(), skpwright::Error> {
    let model = skpwright::Model::read("house.skp")?;
    for node in model.scene() {
        // node.world: row-major 4x4, translation in meters
        // node.material: the inherited material slot, 0 for none
        // node.hidden, node.layer: visibility inputs
        let name = node.definition.as_deref().unwrap_or("?");
        println!("{name}: {} child node(s)", node.children.len());
    }
    Ok(())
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
`MatchPhoto`, and `Behavior` (a definition's component behavior). Positions are in meters and angles in degrees,
matching the rest of the API; the one value kept in the document's
display unit is `Units::length_snap_length`.

```rust,no_run
fn main() -> Result<(), skpwright::Error> {
    let model = skpwright::Model::read("model.skp")?;
    if let Some(cam) = &model.camera {
        println!("eye {:?}, fov {} deg", cam.eye_m, cam.fov_deg);
    }
    println!("length unit {}", model.units.length_unit);
    for style in &model.styles {
        println!("{}: {} watermark(s)", style.name, style.watermarks.len());
    }
    Ok(())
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
Archive-container records: `docs/SKP_FORMAT.md` §16.10; stream-container layout: §10.7.
The options added after 2017 are `Option` fields, `None` for a
stream-container file and for a file of a release that has no record
for one (ambient occlusion before 2024, its color and multiplier
before 2026), and `Some` in every 2026 or 2027 file: the horizon
color (`horizon_color`), the default section fill style
(`default_section_fill_style`) and ambient occlusion
(`ambient_occlusion`, `_distance`, `_intensity`, `_multiplier`,
`_color_enabled`, `_color`; the three real values are `f32`, as stored).
The default section fill style is a setting of the model's display
settings: `features_used()` counts it there alone, and a scene's value
is not written.
`SceneProperties` gains `ENVIRONMENT` (512) and `POINT_CLOUD_DATA` (1024),
and `Anchor::kind` 7, a point on a face (§16.25).

`Model::axes` is the model axes (`origin_m`, and unit vectors `x`, `y`,
`z`), and `Model::text_defaults` / `Model::dimension_defaults` are the
defaults applied to newly created texts and dimensions: a `font` index
into `Model::fonts` (`None` when unset), an `arrow` style (0 none, 1
slash, 2 dot, 3 closed, 4 open), and RGBA colors — dimensions also
carry `aligned` (text aligned to the dimension line vs. the screen) and
`text_position` (0 above, 1 centered, 3 below). All three are `None`
only when the record could not be located; in a stream-container file they sit in
the document tail after the shadow record (`docs/SKP_FORMAT.md`
§10.11), in an archive-container file under `0x01fc` / `0x01fe` / `0x01ff` (§16.3,
§16.13). `Model::anti_aliased_textures` (Model Info ▸ Rendering) is
`Option<bool>` for the same reason, read from the style manager's tail
in the stream container (§10.11) and from `0x020c` in the archive
container (§16.3).

`Model::animation` (`Animation`: `transitions`, `transition_s`,
`delay_s` — seconds each scene is shown — and `loop_slideshow`) and
`Model::geo_located` (the model has a geo-location set) have no
settings record of their own in either container. `animation` is read
from the option-set entries in `Model::attributes` and defaults to
all-zero/`false` fields when they are absent. `geo_located` is set when
a dictionary in `Model::dictionaries`, at any depth, holds
`UsesGeoReferencing` set.

`scenes` changed in 0.4.0 from `Vec<String>` (names only) to
`Vec<Scene>`: each `Scene` carries its name, description, which parts
it saves (`Scene::saved: SceneProperties`), and the saved parts
themselves (`camera`, `rendering`, `style`, `shadows`, `axes`,
`hidden_entities`, `active_section_planes`, `hidden_layers`,
`in_animation`) — present exactly when `saved` reports that property.
`hidden_layers` holds indices into `Model::layers` (stream-container layout:
`docs/SKP_FORMAT.md` §10.10; archive container: §16.15). Code that only read
scene names now reads `scene.name` on each `Scene`.

`Text` and `Dimension` are annotation entities (persistent id, an
`Anchor` — what they're attached to: kind, point, and the anchored
entity's persistent id when one is stored — and a `font` index into
`Model::fonts`); `Definition` gained `behavior: Behavior` (glue,
cuts-opening, camera-facing, shadow flags) and `timestamp` (the
definition's last-edit time, UNIX seconds, 0 when unavailable).

A file of any release from 3 to 2020 is read whole by its grammar (`Diagnostic::WholeFile`):
every record in the place the format gives it, nothing searched for. A
file the grammar refuses — one holding a structure that is not decoded,
named in `Diagnostic::WholeFileRefused` — is served by the continuous
walk. Two cases stand apart (spec §2, §14.6). A stream file
labeled 21 whose class map is that of the one such build seen is read
whole by release 2020's layouts; `Model::version` is its label and
`Model::release()` is `None`. A file whose strings are 8-bit is read by
the grammar or not at all: the walk and the byte scans read the UTF-16
form only, so `Model::parse` and `Document::parse` return an error of
kind `UnsupportedRelease` that names the form. The **byte-scan fallback** — used only when both fail, for a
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

### Post-2017 features

`Model::features` (`Features`) holds what only the archive container
holds (`docs/SKP_FORMAT.md` §16.17 to §16.26). It is empty for every
stream-container file and for an archive-container file that uses none of it
(`Features::is_empty`), and the JSON of such a model has no `features`
key. Every reference inside it is an index: into `Features` itself (a
hatch pattern, an environment), or into `Model::layers`,
`materials`, `scenes`, `definitions` or `instances`. The writer refuses a
model whose index is out of range (`docs/WRITING.md`).

```rust,no_run
use skpwright::{HatchPattern, Model, WriteOptions};

fn main() -> Result<(), skpwright::Error> {
    let model = Model::read("model-2027.skp")?;
    let f = &model.features;
    for h in &f.hatch_patterns {
        println!("{}: color {:?}, {} line(s)", h.name, h.color, h.lines.len());
    }
    for &(layer, style) in &f.layer_line_styles {
        println!("{} draws with line style {style}", model.layers[layer].name);
    }
    if let Some(crs) = &f.crs {
        println!("{}: {} E, {} N", crs.name, crs.eastings, crs.northings);
    }

    // Authoring: a hatch pattern. A material, a section plane, an instance
    // or the display settings name it by its index in `hatch_patterns`.
    let mut m = Model::default();
    m.features.hatch_patterns.push(HatchPattern {
        name: "Diagonal".into(),
        color: [200, 30, 30],
        ..Default::default()
    });
    m.write("hatched.skp", &WriteOptions::default())?;   // release 2027
    Ok(())
}
```

| `Features` field | contents |
|---|---|
| `hatch_patterns` | `HatchPattern`s: `name`, `color` (RGB), `x_scale`, `y_scale`, `rotation` (degrees), `pat_name` (the `.pat` path, `None` without line data), `lines` (`HatchLine`: `angle`, `origin`, `shift`, `offset`, `dashes` as `(on, off)` pairs), `texture` (`HatchTexture`: `id`, `path`, `file_name`, `png`), `thumbnail` (the JPEG) |
| `material_hatch`, `instance_hatch` | `(material index, pattern index)` and `(index into Model::instances, pattern index)` |
| `SectionPlane::hatch` | the plane's pattern index, `Option<usize>` (a field of `Model::geometry[..].sections[..]`) |
| `render_hatch` | `Option<RenderHatch>`: the display settings' section hatch (`color` RGBA, scales, `rotation`, `pat_name`, `lines`, `texture_slots`); `None` while the defaults. `color` mirrors `section_fill_color`, which is the value a write takes |
| `layer_folders` | `LayerFolder`s at the top of the tree: `name`, `hidden`, `hidden_on_new_pages`, `layers` (indices into `Model::layers`), `folders` (subfolders). A layer in no folder is listed nowhere |
| `layer_line_styles` | `(layer index, line style index)`; the twelve stock styles are indices 0 to 11, 0 being `Solid Basic`. A file can hold more styles than those, and a writer leaves out a layer's index past 11 with a note naming the layer |
| `layer_page_behavior` | `(layer index, value)` for the layers whose value is not 0 |
| `crs` | `Option<Crs>`: `eastings`, `northings`, `height`, `x_axis` (2D), `scale`, `name`, `description`, `map_zone`, `unknown` (records not understood, kept as `(tag, bytes)`) |
| `material_pbr` | `(material index, PbrMaterial)`: `workflow`, `promo_state`, `enable_*` flags, `metallic_factor`, `roughness_factor`, `normal_map_style` (0 OpenGL, 1 DirectX), `normal_scale`, `occlusion_strength`, `base_color_factor`, `scale`, four `Option<PbrTexture>` slots (`metallic`, `roughness`, `normal`, `occlusion`; each with `id`, `path`, `file_name`, `png`), and the attributes and elements the reader does not type. A plain material is not listed. A material whose block is at the defaults apart from `promo_state` is listed, but is not counted by `features_used()` and takes no note when a write leaves the block out. A material with an occlusion slot also counts as `Feature::OcclusionMaps`, which a write for release 2026 leaves out with a note |
| `environments`, `current_environment` | `Environment`s (`name`, `description`, `rotation_angle`, `skybox_gain`, `reflection_gain`, `ibl_enabled`, `skybox_enabled`, `shadow_light_enabled`, `shadow_light_position`, `ibl_filename`, `image`, `hdr` bytes, `thumbnail` JPEG) and the index of the current one |
| `scene_environment` | `(scene index, PageEnvironment)`: `saved`, `environment`, `flag_a`, `flag_b`. A page that saves no environment choice is not listed |
| `scene_pages` | `(scene index, PageExtras)`: `hidden_layer_folders` (indices in pre-order), `display_name`, `transition_s`, `delay_s` (`None` = the model's). A page at the defaults is not listed |
| `snaps` | `Snap`s: `definition` (`None` for the model), `pid`, `position_m`, `normal`, `third_axis`, `x_axis`, `kind` |
| `procedures`, `procedure_kinds` | `Procedure`s (`definition`, `name`, `version`, `flags`, `parameters` as the stored JSON, `results` as `ProcedureResult`s) and the registry's `ProcedureKind`s (`name`, `description`) |

Fields marked candidate in the specification (`hidden_on_new_pages`,
`flag_a` and `flag_b`, `third_axis`, `kind`, `version`, `flags`) carry
the stored value without a stated meaning. Images and archive entries
(`png`, `hdr`, `thumbnail`) are the bytes the archive holds; the writer
writes them as given, and a missing one is left out of the file.

### Revisions

An archive-container file declares a model revision (`docs/SKP_FORMAT.md`
§16.27). The observed files hold 8 to 18: 8 and 11 in saves of 2021, 12
and 13 in 2022, 13 in 2023, 14 in 2024, 17 in 2025 and in the web app's
`{26.2.0}` files, 18 in SketchUp 2027's (`{27.0.267}`). Every one reads.
SketchUp 2027 opens a file of revision 18 or lower whatever its version
label; its desktop app refuses a hand-edited file of a higher one (the
web app accepted it; no real file above 18 exists).

The revision does not name what a file holds: two builds of revision 17
write different record sets. A write therefore names a release, and
takes the label, revision and record set of one build of its year:

| `Release` | label | revision |
|---|---|---|
| `R2021` | `{21.1.332}` | 11 |
| `R2022` | `{22.0.354}` | 13 |
| `R2023` | `{23.1.315}` | 13 |
| `R2024` | `{24.0.594}` | 14 |
| `R2025` | `{25.0.634}` | 17 |
| `R2026` | `{26.2.0}` | 17 |
| `R2027` | `{27.0.267}` | 18 |

`Model::revision()` is the revision of the file a model was read from,
as a number. `Feature::since` is the lower of revisions 17 and 18 that
holds a feature. It is 17 for the current-settings style record
(`CurrentStyle`), its modified flag (`ModifiedStyle`), layer line styles,
layer folders, page extras and physically based materials, which saves
before 2026 hold (the first three from 2021, the next two from 2022,
the last from 2025), and 18 for every other feature.
`Model::min_revision()` is the highest `since` among the features a
model uses, and 17 for a model that uses none. A file written for a
release before a feature's first leaves the feature out with a note.

```rust,no_run
use skpwright::{inspect, Model, Release, WriteOptions};

fn main() -> Result<(), skpwright::Error> {
    let model = Model::read("model-2026.skp")?;
    assert_eq!(model.revision(), Some(17));      // None for a stream-container model
    for e in model.save_history() {              // &[SaveEntry]: app, time, build
        println!("{} at {}", e.app, e.time);
    }
    println!("{:?} need revision {}", model.features_used(), model.min_revision());

    // A write names a release and takes that row of the table.
    let written = model.to_bytes(&WriteOptions::new().release(Release::R2023))?;
    let info = inspect(&written.bytes)?;
    assert_eq!(info.version, "{23.1.315}");
    assert_eq!(info.revision, Some(13));
    Ok(())
}
```

The stable API writes a release and nothing finer: it cannot ask for a
revision by number, and it does not pick a build by the model's
content. Both remain under the `unstable` feature.

A file of a revision above 18 (SketchUp 2027 desktop refuses a hand-edited
one; no real file exists) reads as 18 with
`Diagnostic::NewerRevision { revision, read_as, unknown_records }`; a
header revision byte that differs from `meta/meta.dat`'s is
`Diagnostic::RevisionMismatch { meta, header }`; a missing or damaged
`meta/meta.dat` is `Diagnostic::MalformedMeta { detail }`. All three are
informational (not `is_desync`), and are listed in the JSON `diagnostics`
(`newer_revision`, `revision_mismatch`, `malformed_meta`) of a file that has
them. So is `Diagnostic::SlackAfterLastRecord { at, len }` (JSON kind
`slack_after_last_record`) of a stream-container file that holds bytes after
its last record (spec §2). `Diagnostic::EarlierCopy { len }` (JSON kind
`earlier_copy`), also informational, marks an archive-container file that is two
whole files back to back: the last is read, and a write or a copy of it holds
that one alone, so it does not reproduce the input byte for byte.
`Diagnostic::UnknownCodePage { at, bytes }` (JSON kind
`unknown_code_page`), informational too, counts the string bytes of 0x80
and above in a stream file of the 8-bit string form (spec §2), the
first at `at`: their code page is unknown, and they are kept and written
back as read.
`Diagnostic::DictionaryNesting { owner, level }` (JSON kind
`dictionary_nesting`) reports attribute dictionaries a reader left out:
those nested more than 16 levels below the owner's own dictionaries, and
a stored dictionary a stream file reaches a second time. `level` is the
level of the first dictionary not read, the owner's own dictionaries
being level 0, so a cut at the depth limit reports 17. A reader reports
one per owner, and it counts as a desync, as `Skipped` does.
`Features::min_revision` covers the `Features` fields only; use
`Model::min_revision` for section-plane hatch and the default section fill style.

### Errors

Every fallible call returns `skpwright::Error`. Its `Display` text is
the message, `kind()` is an `ErrorKind` a program can test, and
`io_kind()` is the `std::io::ErrorKind` of a failed read or write of a
file.

```rust,no_run
use skpwright::{ErrorKind, Model};

fn main() -> Result<(), skpwright::Error> {
    match Model::read("model.skp") {
        Ok(model) => println!("{} definitions", model.definitions.len()),
        Err(e) => match e.kind() {
            ErrorKind::NotSketchUp => eprintln!("not a SketchUp file"),
            ErrorKind::Io if e.io_kind() == Some(std::io::ErrorKind::NotFound) => {
                eprintln!("no such file")
            }
            ErrorKind::Truncated | ErrorKind::Damaged => eprintln!("cannot be read: {e}"),
            _ => return Err(e),
        },
    }
    Ok(())
}
```

| `ErrorKind` | the call failed because |
|---|---|
| `NotSketchUp` | the bytes are not a `.skp` file of either container |
| `UnsupportedRelease` | the file or the target is of a release or form the library does not handle: a stream file of the 8-bit string form that the grammar refuses, a file `verify` or `repack` refuses by its release, a string given to `str::parse::<Release>` that is not one of the 21 names |
| `Truncated` | the data ends before a field or structure is complete, or a stored count or string length reaches past the end of the file. A file cut short and a file with a damaged count both give this kind |
| `Damaged` | the data is there and cannot be read: a malformed header, an archive without `model.dat`, a ZIP, CRC-32 or DEFLATE failure. `Document::verify` returns it for a document that reads and does not reproduce the given bytes |
| `Limit` | a length or count exceeds what the format can store |
| `InvalidModel` | the model cannot be written: an index out of range, a face ring that names two vertices with no edge between them, a character the release's string form cannot hold |
| `NoSuchEntity` | a `Document` setter was given an id or a material name the document does not hold |
| `InvalidInput` | an argument is not usable: an id that is not a vertex given to `set_vertex`, an id that names more than one entity in a stream document, an opacity that is not a number |
| `Io` | a file could not be read or written; `io_kind()` is `Some` for this kind and `None` for every other |
| `Internal` | a check the library runs on its own output failed. Report it as a bug |

`ErrorKind` is `#[non_exhaustive]`, so a `match` on it needs a wildcard
arm. Test the kind and not the message text. `Error` has no public
constructor and no public field; code that read the message through
`.0` calls `to_string()`.

`Model::parse` fails only when the container is unrecognized or
unusable: an archive-container file with no end-of-central-directory
record, no `model.dat`, an empty or unreadable `model.dat` (its single
top record cannot be framed) or an entry that fails its CRC-32; or a
stream-container file whose header is not a `.skp`. Out of memory is an
`Error`, not an abort, on both paths: the stream container's store map
and the archive reader's entry buffers are reserved fallibly, so a host
with a fixed memory budget (wasm) gets a message such as `"out of memory
while reading the model section at 0x… (N bytes in): the model is larger
than this process can hold"`. The stream store map is released before
texture extraction, to keep the peak below the model's final resident
size.

### Diagnostics

A file that `Model::parse` accepts is read to the end, and anomalies
are never silent: they land in `model.diagnostics`. On an archive-container file a damaged entity container, material
or settings section is skipped and recorded as `Diagnostic::Skipped`
(geometry before the damage survives), and a record tag the reader does
not know at the top level of `model.dat` or among an entity container's
children — where a newer release's additions would appear — is recorded
as `Skipped { class: "unknown … record 0x…" }` rather than dropped;
records inside settings sections are read by tag and unknown ones there
are not reported. A `material.xml` that is not UTF-8, an attribute value
in it of a type the reader does not map, and a material preview whose
entry cannot be read are each a `Skipped` too, and `verify` flags such a
file. On a
stream-container file the diagnostics are resyncs, skipped records, filtered runs and
fallback decisions.

An archive-container file's `model_guid` comes from `meta/meta.dat` and
is new on every save, its geometry-run offsets are positions in the
archive's `model.dat`, and `images` lists every PNG/JPEG entry in the
archive.

Every release of the stream container from 3 to 2020 (`{3.0.1}` … `{8.0.1}`,
`{13.0.1}` … `{20.0.1}`) is read by the same grammar, parameterized by
release, and gives the same `Model`; what a release cannot hold reads as the default document's value
(`docs/SKP_FORMAT.md` §14.4, "Model-level defaults"), and the content
differences that are SketchUp's behavior, not layout, stay (no
`dynamic_attributes` dictionary written by releases up to 6, camera aspect
ratio 0 up to release 5, no scene hidden layers in release 3). A
stream-container file whose version string is no release of that
container (9 to 12, or 21 and later) still reads, through the continuous
walk, with `Model::release()` `None`; only `verify`, `repack` and
writing refuse it by its release.

## Writing

A `Model` is written whole, as any release. A `Document` keeps a file's
bytes and changes one field at a time. `docs/WRITING.md` covers both.

### Write a model

```rust,no_run
use skpwright::{Model, Release, WriteEnv, WriteOptions};

fn main() -> Result<(), skpwright::Error> {
    // A file converts: read it, then write it as another release. A model
    // built in code, from Model::default(), is written the same way.
    let model = Model::read("model-2017.skp")?;
    model.write("model-2027.skp", &WriteOptions::default())?;   // release 2027

    // The notes list what the release cannot hold.
    let for_2016 = WriteOptions::new().release(Release::R2016);
    for note in model.write("for-2016.skp", &for_2016)? {
        eprintln!("{note}");
    }

    // The same in memory: the build `{23.1.315}`, revision 13.
    let written = model.to_bytes(&WriteOptions::new().release(Release::R2023))?;
    println!("{} bytes, {} note(s)", written.bytes.len(), written.notes.len());

    // With the save time and seed given, the same model and release
    // write the same bytes.
    let options = WriteOptions::new()
        .release(Release::R2015)
        .env(WriteEnv::new(1_700_000_000, 42));
    assert_eq!(model.to_bytes(&options)?.bytes, model.to_bytes(&options)?.bytes);
    Ok(())
}
```

`WriteOptions::new()`, which is also its `Default`, names
`Release::LATEST` (2027) and no env. `release(r)` names another: a
release in `Release::STREAM` writes a stream-container file, one in
`Release::ARCHIVE` an archive-container file of the build its row of
the table under "Revisions" names. `env(e)` fixes the save time (UNIX
seconds) and the seed for the GUIDs a write makes. Without an env each
write takes the system clock and a new seed when it runs, so one
`WriteOptions` value used for many files does not stamp them all with
one time. On `wasm32-unknown-unknown` the system env has time 0 and a
counter for the seed; pass an env there.

`Model::write(path, &options)` returns the notes as `Vec<Note>`.
`Model::to_bytes(&options)` returns a `Written` with the fields `bytes`
and `notes`. A `Note` is one sentence: `message()` borrows it and
`Display` prints it.

No stable call writes "by content". Before 0.9.0 `Model::write(path)`
chose between the builds `{26.2.0}` and `{27.0.267}` by what the model
held; `Model::write(path, &WriteOptions::default())` writes
`{27.0.267}` for every model.

### Edit a file in place

```rust,no_run
use skpwright::Document;

fn main() -> Result<(), skpwright::Error> {
    let bytes = std::fs::read("model.skp").expect("the file is read");
    let mut doc = Document::parse(&bytes)?;     // either container
    doc.verify(&bytes)?;                        // it reproduces the file
    assert_eq!(doc.to_bytes()?, bytes);

    // Ids come from the model the document decodes.
    let model = doc.model()?;
    if let Some(&pid) = model.geometry.iter().flat_map(|run| &run.mesh.vertex_pids).next() {
        doc.set_vertex(pid, [1.0, 2.0, 0.5])?;                 // meters
    }
    if let Some(instance) = model.instances.first() {
        let mut transform = instance.transform;
        transform[9] += 12.0;                                  // translation x, inches
        doc.set_transform(instance.pid, transform)?;
        doc.set_hidden(instance.pid, true)?;
    }
    doc.set_material_color("Wall", [200, 30, 30], 1.0)?;       // a solid material, by name

    doc.write("edited.skp")?;                   // every other byte unchanged
    Ok(())
}
```

`Document::parse(bytes)` and `Document::read(path)` open a file of
either container. `Document::from_model(&model, &options)` makes the
document of the file `Model::to_bytes` would write for the same
options; `Model::to_bytes` is that call followed by `to_bytes()` and
`notes()`.

| method | |
|---|---|
| `container()` | `Container::Stream` or `Container::Archive` |
| `version()` | the version string of the header |
| `release()` | the release the version names, `None` when it names no release of the document's container |
| `revision()` | the model revision of an archive document as a number; `None` for a stream document |
| `notes()` | for a document made by `from_model`, what the release left out; for a parsed one, what the parse worked around, which is nothing for a file SketchUp saved |
| `model()` | the same `Model` that `Model::parse` decodes |
| `verify(original)` | `Ok` when the whole format reads and writes back as `original`, the bytes the document was parsed from. A document that reads and does not reproduce `original` gives kind `Damaged`, naming the first difference; one that does not read gives the reader's kind, such as `Truncated`, `UnsupportedRelease` or `Limit` |
| `repack()` | rebuild the file from its records. For a file SketchUp saved no byte changes |
| `to_bytes()`, `write(path)` | the file |
| `set_vertex(pid, point_m)` | move a vertex, in meters |
| `set_transform(pid, transform)` | replace an instance's 13-value transform, as `Instance::transform` holds it |
| `set_hidden(pid, hidden)` | hide or show an element |
| `set_material_color(name, rgb, opacity)` | a solid material's color and its opacity, 0 to 1 |

An unedited `Document` writes the bytes it was opened from. Each setter
changes the bytes of its field and nothing else, so a document changed
by a setter fails `verify` against the bytes it was opened from. An
edited archive document keeps every entry's original DEFLATE stream
while the entry is untouched and re-encodes a changed one with the zlib
settings SketchUp uses, so `repack()` followed by `to_bytes()` still
reproduces a SketchUp file byte for byte. Persistent ids survive
authoring: an entity keeps its `pid`, so a scene's `hidden_entities`
written from one model still name the same entities when the file is
read again.

The setters differ by container in three ways:

- A stream document refuses an id the file reuses across definitions,
  with kind `InvalidInput`, since it cannot tell which entity is meant.
  An archive document edits the first match.
- On a stream document `set_hidden` accepts an edge, a face or an
  instance and refuses a vertex. On an archive document it accepts any
  drawing element.
- `Document::parse` needs every entity site of a stream file for its
  setters, so it refuses some stream files that the free function
  `verify` accepts.

`Document::parse` on a file that is two archive-container files back to
back opens the last one, as `Model::parse` reads it, and writes that
one alone.

`skpwright::verify(bytes)` holds a file of either container to
everything known of its format without opening a document, and
`skpwright::repack(bytes)` returns the file rebuilt from its records.
What a stream-container file written from a model carries and leaves
behind is listed in `docs/WRITING.md`, with what SketchUp Make 2017 was
found to accept.

Renaming a definition, showing or hiding a layer and setting the camera
work on archive documents only and are not in the stable `Document`.
They, the record tree and the archive's entries are under the
`unstable` feature.

### The `unstable` feature

The crate has one optional feature, `unstable`, off by default. With it
the module `skpwright::unstable` exists, and a few more methods on
`Release`, `Model` and `Document` become public. Nothing behind the
feature is covered by the stability statement: any release, a patch
release included, can change or remove it. The command-line tool and
the project's own tests use it; the C ABI, the npm package and the
Python package are built without it.

```toml
[dependencies]
skpwright = { version = "0.9", features = ["unstable"] }
```

A program that depends on it should pin the exact version
(`version = "=0.9.0"`).

```text
skpwright::unstable
    ArchiveDocument, StreamDocument    the two documents inside Document, with every method
    ArchiveTarget, Revision, Build     write by content, at revision 17 or 18, or as one build
    Record, Body                       the record tree of an archive's model.dat
    header_info(bytes)                 version and GUID from the header alone
    records(bytes)                     every record of a file, as text
    inventory(bytes), is_8bit_form(bytes), mfc_strlen, Stall, Ctx
    geometry_runs(bytes), geometry_runs_with_diagnostics(bytes)

Document::as_stream(), as_stream_mut(), as_archive(), as_archive_mut()
Model::to_archive(target), Model::to_archive_with(target, env)
Release::number(), version_string(), of_version(), grammar(), and the layout questions
```

```text
use skpwright::unstable::{ArchiveTarget, Revision};

// {26.2.0} at revision 17, or {27.0.267} at 18 when the model holds a
// feature first seen in SketchUp 2027 or was read at 18.
let (bytes, notes) = model.to_archive(ArchiveTarget::ByContent)?;
// Exactly revision 17, dropping what only 18 holds, with notes.
let (bytes, notes) = model.to_archive(ArchiveTarget::Revision(Revision::R17))?;

// The edits that archive documents alone take, and the record tree.
let mut doc = skpwright::Document::read("model-2027.skp")?;
let archive = doc.as_archive_mut().expect("an archive document");
archive.set_layer_visible("Furniture", false)?;
archive.rename_definition("Chair", "Stool")?;
archive.set_camera(&camera)?;
let mut root = archive.tree()?;            // skpwright::unstable::Record
archive.set_tree(&root);
```

`ArchiveDocument::tree` replaces the document's notes with those of the
parse it runs.

### What a write keeps

What `Model::write` does not carry: the undecoded records of
`docs/SKP_FORMAT.md` §16.16, which are written at the constant values
every corpus file shares, and, in an archive-container file, a stream-container definition's
point (`Definition::point_m`), for which the archive container has no record.
A `Document` edit keeps all of them.

A model read from an archive-container file also carries values the public
model has no field for: previews of materials and layers, option-set
order, a few bytes of the cameras and display settings, and the stored
bytes of each dictionary's nested dictionaries. They sit in a hidden field that is in no JSON
and no C structure. A write to the archive container puts each one back while the object
it belongs to keeps its name, its place in its list and its content, and
writes the release's default once that object is edited, renamed, moved
or removed. A stream-container write uses none of them. A face's plane
is carried the same way from a file of either container and written to
both, bit for bit, while the face's vertices and normal are as read
(`docs/WRITING.md`, "Values carried from a read file").

A `Dictionary` holds its nested dictionaries in `children`, each a
`Dictionary` with its own name, entries, flag and children, in stored
order. Both containers store them, both readers fill the field and both
writers write from it, so every level survives a conversion in either
direction, an edit, a move and a rename of the owner. Four limits
apply:

- A reader stops 16 levels below the owner's own dictionaries, with
  `Diagnostic::DictionaryNesting`. A writer leaves out what a model
  holds deeper than that, with a note counting the dictionaries. The
  deepest nesting measured in real files is 3 levels.
- The stack a write or `to_json` needs does not grow with the depth of
  a tree built in code. Cloning, comparing or dropping a tree nested
  thousands of levels deep can overflow the stack, depending on the
  thread's stack size.
- A stream release without attribute dictionaries leaves them all out;
  its note counts the children too.
- A file the stream grammar refuses is read on the continuous path,
  which yields no dictionaries, as before.

An archive-container write puts back the stored bytes of a nested block
while the dictionary, its children and its owner are as read, and
generates the block from `children` otherwise. A block can hold records
the model does not read; they survive only in the stored bytes, and a
write that generates the block, or writes a stream file, adds a note
counting the dictionaries that lost them. A `Document` keeps every
byte.

`Dictionary::new(name)` makes an empty dictionary. `Dictionary` is not
`#[non_exhaustive]`: a struct literal names `children` or ends with
`..Dictionary::new(name)`.

Attribute values of the types the stream container holds are read from
both containers, with two exceptions: `Value::Time`, `Bytes8`, `Vector`
and `Direction` are the archive records `0x38ac`, `0x38af`, `0x38b4` and
`0x38b5` (`docs/SKP_FORMAT.md` §16.8), and `Value::Float` and
`Value::Transform` have no known archive record.

`Value::Transform([f64; 13])` is the stream type `0x14`: nine row-major
matrix values, three of translation and one scalar, in stored order
(candidate, seen in one file; `docs/SKP_FORMAT.md` §10.5). It is read
at every stream release and written from release 8. A write to the archive
container or to a stream release below 8 leaves it out where it stands:
a transform in an array goes and the rest of the array stays.

The archive reader gives `Nil` for an attribute value it does not take,
with `Diagnostic::UnreadValue { at, bytes }` (JSON kind `unread_value`).
That covers a value record of a type the reader does not know, a known
type whose payload has the wrong size, and an array that holds either.
It is informational: the rest of the file is read in place, and a
archive-container write rebuilt from the model holds nil there.

`Model::selected_scene` is written as it stands: `None` selects
no scene in either container.

A write adds a note when it cannot keep something the model held:

- entries of a material's dictionaries whose type the reader does not
  map, once those dictionaries are edited;
- a `Value::Float` or `Value::Transform` written to the archive container,
  which has no known record for one, and a `Value::Transform` written
  to a stream release below 8;
- a `Nil`, time, eight-byte, vector, direction, transform or float value
  on a material, whose `material.xml` has no known code for it;
- characters XML 1.0 cannot carry, in any text that goes into one of the
  file's XML documents, counted in a note;
- `PrintOptions` pairs at a release whose files hold four option sets;
- a section hatch color that differs from `section_fill_color`, which
  is the value written;
- a scene's own default section fill style, which no file holds;
- dictionaries nested more than 16 levels deep;
- a source file whose dictionaries the reader cut at 16 levels: the note
  gives the number of owners, and the written file holds those levels
  only where an unedited block went back as stored;
- records the model does not read in a dictionary's nested block, when
  the block is not written back as read (the count includes a
  dictionary that was removed, which the writer cannot tell from one
  that was replaced);
- a non-zero `Dictionary::flag` on a material's dictionary or one of its
  children, which `material.xml` does not hold.

A write refuses, before it writes anything, a physically based slot path
or an environment image path that points into another folder or names
`material.xml` (a slot may share a member of another material's folder
when it holds the image to put there; a shared path read from a file
follows its material through renames and removals), an attribute key that repeats in one list or repeats an
attribute the writer writes itself, and two entries whose names differ
by case alone, and an environment name XML cannot carry. An environment
with an empty image path is written without an image. On read, a slot
path that leaves its folder or names no material's folder, and an
environment image path that points outside its own folder, is reported as
`Skipped` and its entry is not read.

Beyond geometry and settings, a model carries what the files store of
each object: `Model::dictionaries` holds the attribute dictionaries of
the model and its objects (`Attributes { owner: Owner, dictionaries }`,
each `Dictionary` a name, typed `Value` entries and its nested
dictionaries in `children`; a material's live in its `material.xml` in
the archive container, children as nested elements, which has no form for
`Dictionary::flag` and does not hold it); every drawing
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
`current_material`, `selected_scene`, `app_session_count`, `revision`
and `save_history`. Each of
these types except `Attributes`, `Guide`, `ImagePlacement`, `Material`,
`Style`, `Font` and `Camera` has a `Default`, so a program builds one by
naming the fields it sets; the fields added in 0.5.0 break a struct
literal that names every field.

## The command-line tool

```sh
cargo run -p skpwright-cli --release -- <command> [options] <file>...
```

```text
skpwright [global options] <command> [options] <file>...
```

Global options come before the command and apply to every command; a
command's own options come after it; the files come last. An option
after a file is refused, and `--` ends the options for a file whose name
starts with a dash.

| command | output |
|---|---|
| `skpwright convert [--to <release>] [--force] [--dry-run] <in> [<out>]` | the file as release 2027, the latest, unless `--to` names another: `3` … `8` or a year `2013` … `2027`; no other name is accepted. For a file that SketchUp 2017 opens, name `2017`. A year from 2021 to 2027 writes the file one build of that year saves; `<out>` defaults to `<name>-<release>.skp` beside the input (`<name>-5.skp` for release 5, `<name>-2013.skp` for 2013); the notes of what the release cannot hold go to stderr; `--dry-run` (`-n`) converts in memory, prints the output's name and then the notes, and writes nothing |
| `skpwright convert [--to <release>] [--force] [--dry-run] <dir> [<outdir>]` | every `.skp` file under `<dir>`, each at the same relative path under `<outdir>`, which defaults to `<dir>-<release>` beside `<dir>`; the rules follow the tables |
| `skpwright model <file>` | human-readable summary: definitions, geometry, materials, layers, settings, diagnostics |
| `skpwright id <file>` | version and model GUID; for an archive-container or unrecognized file the container; the release and whether it is read and written |
| `skpwright json <file>` | the full model as JSON on stdout |
| `skpwright mesh <file>` | concrete meshes + the composed scene as JSON on stdout |
| `skpwright verify [--records] <file>` | hold a file of either container to everything known of its format; `--records` prints every record |
| `skpwright copy [--repack] [--force] <in> <out>` | the same bytes back, for either container (a stream-container file is written as it stands); `--repack` writes the file anew from its content |

| global option | |
|---|---|
| `-q`, `--quiet` | errors only: no notes, no status lines |
| `-h`, `--help` | the help page; after a command, that command's page |
| `-V`, `--version` | the version |

Results go to stdout, notes and errors to stderr. A help page that was
asked for is output and exits 0; a command line that was not understood
prints what was wrong and the page to stderr. `convert` and `copy`
refuse to replace a file unless `--force` is given.

Given a directory, `convert` writes every file under
it as the same release (2027 without `--to`), at any depth, whose extension is `skp` in any letter case. It does
not enter a directory reached through a link; a link to a file is
converted. `<outdir>` must lie outside `<dir>` and, if it exists, be a
directory; otherwise the run exits 1 before any file is read. A file
that fails is reported and the run continues. A file fails when its
output would land inside `<dir>` or on an input of the run, when its
relative path equals an earlier file's with letter case ignored, or
when its output exists and `--force` is not given. A `.skp` link that
leads nowhere and a subdirectory that cannot be listed each count as
one failed file. The last line is `<n> converted, <m> failed`, or
`<n> would be converted, <m> failed` under `--dry-run`. The exit
status is 1 when a file failed or when `<dir>` holds no `.skp` file.

A dry run applies every check but two: it does not look for an existing
output, and it does not test whether the output can be written.

| exit status | |
|---|---|
| 0 | the command ran |
| 1 | a file could not be read, converted, verified or written |
| 2 | the command line was not understood |

The commands are the `skpwright_cli` library's (`skpwright_cli::run`),
which the binary calls with its arguments. That library exists for the
binary and its tests and is not a supported API.

The tool has no command for the in-place edits `Document` offers (move
a vertex, hide an edge, recolor a material); a program uses the library
for those.

## The C ABI

`skpwright-capi` builds `libskpwright` as both a static and a dynamic
library with the header
[`crates/skpwright-capi/include/skpwright.h`](../crates/skpwright-capi/include/skpwright.h):

```c
#include <stdio.h>
#include "skpwright.h"

skpwright_model *m = skpwright_open("model.skp");     /* or skpwright_parse(buf, len) */
if (!m) {
    fprintf(stderr, "%s\n", skpwright_last_error());
    return 1;
}
const char *from = skpwright_source(m);               /* "2017"; NULL if it names no release */
const char *json = skpwright_model_json(m);           /* owned by m */
const char *mesh = skpwright_mesh_json(m);            /* meshes + composed scene */

skpwright_write_target(m, "copy-2021.skp", "2021");   /* any release, by name; 0 on success */
skpwright_write_release(m, "copy-2016.skp", 2016);    /* any release, by number */
skpwright_write(m, "copy.skp");                       /* release 2027, the default */
const char *notes = skpwright_last_notes(m);          /* what the last write left out */

unsigned char *buf;
size_t len;
if (skpwright_write_buffer(m, "2017", &buf, &len) == 0) {
    /* len bytes at buf */
    skpwright_buffer_free(buf, len);
}
skpwright_free(m);
```

| function | |
|---|---|
| `skpwright_open(path)`, `skpwright_parse(data, len)` | a handle to the parsed model, or `NULL` |
| `skpwright_source(m)` | the release the file names itself as, `"3"` … `"8"` or `"2013"` … `"2027"`; `NULL` when it names none |
| `skpwright_model_json(m)`, `skpwright_mesh_json(m)` | the JSON surfaces below |
| `skpwright_write_target(m, path, target)` | a file for the release `target` names: `"3"` … `"8"`, `"2013"` … `"2027"`, and no other name |
| `skpwright_write_release(m, path, release)` | the same, with the release as a number: `3` … `8` or `2013` … `2027` |
| `skpwright_write_buffer(m, target, &out, &len)` | the same bytes in memory; free them with `skpwright_buffer_free(out, len)` |
| `skpwright_write(m, path)` | a release 2027 file, the default target, the same as `skpwright_write_target(m, path, "2027")` |
| `skpwright_last_notes(m)` | the notes of the last successful write through `m`, one per line |
| `skpwright_last_error()` | the message of the calling thread's most recent failed call |
| `skpwright_version()` | the library's version |
| `skpwright_definition_count(m)`, `skpwright_geometry_run_count(m)` | counts |
| `skpwright_free(m)` | release the handle |

Targets `"3"` to `"2020"` write the stream container, and `"2021"` to
`"2027"` the archive container as one build of that year, with what the
build does not hold left out and noted; `skpwright_write` writes 2027.

The write functions return 0 when the file or buffer is written, 1 for
a `NULL` argument or a path that is not UTF-8, 2 for an I/O error or a
model that cannot be written, and 3 for a target or release that names
none. On any failure `skpwright_write_buffer` sets `*out` to `NULL` and
`*len` to 0.

Every failing call sets the calling thread's error message, a `NULL`
handle passed to an accessor included. A successful call does not clear
it, so read `skpwright_last_error` only after a failure. A `NULL` that
is an answer (`skpwright_source` for a file that names no release,
`skpwright_last_notes` before any write) is not a failure and leaves
the message alone.

The JSON strings are owned by the handle and valid until
`skpwright_free`. The notes are valid until the next successful write
through the handle. The error message is valid until the thread's next
call into the library. `skpwright_source` and `skpwright_version`
return static strings. A buffer from `skpwright_write_buffer` belongs
to the caller and outlives the handle.

A handle is used by one thread at a time; different threads may use
their own handles at once.

Build and run the bundled smoke test, which prints what it reads from
the first file and writes it as a release 2026 file at the second path:

```sh
cargo build -p skpwright-capi --release
cc crates/skpwright-capi/examples/smoke.c \
   -I crates/skpwright-capi/include \
   -L target/release -lskpwright \
   -o /tmp/skpwright_smoke
LD_LIBRARY_PATH=target/release \
   /tmp/skpwright_smoke corpus/2017/box.skp /tmp/smoke-out.skp
```

`skpwright.pc.in` is the template of the pkg-config file a release
archive carries at its top level as `skpwright.pc`, beside `include/`
and `lib/`. Its prefix is the directory that holds it, so an unpacked
archive works with `PKG_CONFIG_PATH` set to the absolute path of the
unpacked directory and `pkg-config --cflags --libs skpwright`. On
Linux and macOS, where both libraries are present, `-lskpwright` links
the shared one, and the flags record the archive's `lib/` directory as
an rpath: the program runs without `LD_LIBRARY_PATH` or
`DYLD_LIBRARY_PATH`. With a relative `PKG_CONFIG_PATH` the rpath is
relative too, and the program finds the library only when run from the
directory it was built in. The program can be moved on the same
machine; it stops finding the library when the archive's `lib/`
directory is moved or is absent, as on another machine, and then needs
the shared library installed where the loader looks, or an rpath of
its own. For a static link there, name
`libskpwright.a` itself and add the system libraries that
`pkg-config --static --libs skpwright` lists after `-lskpwright`.
A Windows archive holds `skpwright.lib` (the static library),
`skpwright.dll` and `skpwright.dll.lib` (the DLL's import library):
name the one to link, and put `skpwright.dll` beside a program linked
to it, or on `PATH`.

All decoding and encoding lives in the Rust core; the C layer is a
binding only. The JSON accessors are the portable surface for reading;
typed accessors are added as consumers need them. The C ABI does not
expose `verify` and `repack`, a byte-for-byte copy, `Document`'s
in-place edits, file identification without parsing, or the thumbnail.

### The JSON surfaces

`skpwright_model_json` / `Model::to_json` emit the document: version,
GUID, definitions (name, guid, timestamp, behavior), instances
(persistent id, definition, translation, group flag), geometry-run
topology, materials (with texture metadata), layers, scenes (name,
description, saved-property bits, camera, rendering, style name,
shadows, axes, hidden-entity, active-section-plane and hidden-layer
index lists, in-animation flag), guides, attributes, images, the
document's `camera`, `rendering`, `shadows`, `units`, `axes`,
`text_defaults`, `dimension_defaults`, `anti_aliased_textures`,
`animation`, and `geo_located`, `styles` (with their `active_style`
index) and their watermarks, `watermarks` (the current view's), `fonts`,
`texts`, `dimensions`, `revision` (the archive container's model revision,
`null` for any other model), and any desync diagnostics. `container` is
`"stream"`, `"zip"` or `"unknown"`. A `features` object (every list of
`Model::features`, with image and archive entries reduced to their byte
counts) is present only while the model uses a post-2017 feature, so the
JSON of every earlier file is unchanged. A material's dictionaries read
from an archive-container file appear in `dictionaries` under the owner
`["material", i]`, and `styles[].description` is the description the
style's document holds. A dictionary object has a `children` array,
each element of the same shape, only when the dictionary holds nested
dictionaries, so the JSON of a file without them is unchanged. A
dictionary value is `[type, value]`, the type one of `nil`, `int`,
`float`, `double`, `bool`, `text`, `array`, `time`, `bytes`, `vector`,
`direction` and `transform` (13 numbers; the stream container only). A
number that is infinite or not a number is `null`.

The `attributes` array is `Model::attributes`: one `[key, type, value]`
per integer, double or boolean entry of the option sets, the type `int`,
`f64` or `bool`, in stored order. It holds no dictionary entry; those
are under `dictionaries`. `corpus/2017/box.skp` lists 14 entries.

Both readers build the list by one rule, with no limit on a number's
size. A stream file and its archive-container twin list the same entries
with three differences. The order is each container's own. SketchUp's
conversion adds `AreaUnit`, `VolumeUnit`, `AreaPrecision` and
`VolumePrecision`. It also stores the engineering length format
(`LengthFormat` 2) as decimal feet (`LengthFormat` 0, `LengthUnit` 1).
A stream file the grammar does not read whole is the exception: it is
scanned for entries, and its list holds dictionary entries as well,
numbers of magnitude 1e6 or more left out.

`skpwright_mesh_json` / `Model::mesh_json` emit render-ready data: per-run
vertices (meters), edges, faces as index rings with per-side material
slots and UV transforms, plus a `scene` array of leaves — run index,
row-major 4×4 world matrix, and the inherited material slot — for
world-space assembly in any language.

## JavaScript

The npm package `skpwright` is the library compiled to WebAssembly. It
needs Node 22 or later, or a browser, and has no dependencies. It is a
library and does not install the command-line tool.

```js
import { readFileSync, writeFileSync } from "node:fs";
import { inspect, open, targets } from "skpwright";

const bytes = readFileSync("chair.skp");
inspect(bytes);        // { container: "archive", target: "2026", version: "{26.2.0}", revision: 17 }
targets();             // ["3", …, "8", "2013", …, "2027"]

const model = open(bytes);
const { bytes: out, notes, target } = model.convert("2017");
writeFileSync(`chair-${target}.skp`, out);
model.free();
```

| | |
|---|---|
| `version()` | the package version |
| `targets()` | the name of every release a file can be written for, oldest first |
| `inspect(bytes)` | a `FileInfo`, without building a model |
| `open(bytes)` | a `Model` |
| `model.info` | the `FileInfo` of the file it was read from |
| `model.defaultTarget()` | `"2027"`, the default target, whatever the file |
| `model.convert(target, env?)` | `{ bytes, notes, target }`: the file for that release, what it could not hold, and the target's name |
| `model.toJson()`, `model.meshJson()` | the JSON surfaces of the C ABI section, as strings |
| `model.thumbnail()` | the file's thumbnail, or its preview image when it has none, as stored; `undefined` when it has neither |
| `model.free()` | release the model's memory now; without it the memory is released when the garbage collector finalizes the object, at a time it chooses |

A `FileInfo` is `{ container, target, version, revision }`. `container`
is `"stream"` or `"archive"` (the JSON surface calls the second
`"zip"`). `target` is the release the file names itself as, or `null`.
`revision` is the model revision of an archive-container file and `null`
for a stream file. `FileInfo` and the result of `convert` are plain
objects and pass through `postMessage`.

A target name is one of `targets()`; `"13"` to `"27"` also name 2013 to
2027. `convert` takes an optional `{ unixTime, seed }`: the save time
in whole seconds, which must fit an unsigned 32-bit integer, and a
`bigint` seed. With both given, the same model and target write the
same bytes. Without them the save time is the current time and the
seed comes from `crypto.getRandomValues`.

Every failure throws an `Error`. An unknown target name gives
`unknown target "<name>"`; bytes that are not a SketchUp file give
`not a SketchUp file`; any other message is the library's.

The package has three builds with one interface:

- `skpwright` in Node resolves to the Node build, by `import` or
  `require`.
- `skpwright` anywhere else resolves to the bundler build, which
  imports its `.wasm` file as a module and needs a bundler that
  supports that. It has not been run in a bundler.
- `skpwright/web` runs in a browser without a bundler. Its default
  export is an async initializer that must resolve before any other
  call:

  ```js
  import init, { open } from "skpwright/web";
  await init();          // fetches the .wasm beside the module
  ```

The package declares its entry points through `exports` only, so
TypeScript needs `moduleResolution` set to `node16`, `nodenext` or
`bundler`.

## Python

The Python package `skpwright` is the library as a native module, for
Python 3.10 and later. One wheel per platform serves every supported
Python version. It is a library and does not install the command-line
tool.

```python
import skpwright

skpwright.inspect("chair.skp")
# FileInfo(container='archive', target='2026', version='{26.2.0}', revision=17)

notes = skpwright.convert("chair.skp", "chair-2017.skp", "2017")

model = skpwright.open("chair.skp")
data, notes = model.convert("2024")          # bytes, list[str]
model.save("chair-8.skp", "8", force=True)   # the notes
```

| | |
|---|---|
| `skpwright.__version__` | the package version |
| `skpwright.TARGETS` | the name of every release a file can be written for, oldest first |
| `skpwright.inspect(source)` | a `FileInfo`, without building a model |
| `skpwright.open(source)` | a `Model` |
| `skpwright.convert(source, dest, to, *, force=False)` | read `source`, write it to `dest` for the release `to`, return the notes |
| `model.info` | the `FileInfo` of the file it was read from |
| `model.default_target()` | `"2027"`, the default target, whatever the file |
| `model.convert(to)` | `(bytes, notes)` |
| `model.save(path, to, *, force=False)` | write the file, return the notes |
| `model.to_json()`, `model.mesh_json()` | the JSON surfaces of the C ABI section, as strings |
| `model.thumbnail()` | the file's thumbnail, or its preview image when it has none, as stored; `None` when it has neither |

`source` is a path (`str` or `os.PathLike`) or the file's content as
`bytes`. Only `bytes` is taken as content: a `bytearray` or a
`memoryview` raises `TypeError`. A `FileInfo` has the attributes
`container` (`"stream"` or `"archive"`), `target`, `version` and
`revision`, with the meanings of the JavaScript section.

| exception | raised when |
|---|---|
| `ValueError` | `to` names no release; checked before anything is read or written |
| `FileExistsError` | `dest` or `path` exists and `force` is not set |
| `OSError` and its subclasses | a file cannot be read or written |
| `skpwright.Error` | the bytes are not a SketchUp file, or the library fails |

A `Model` does not change after it is read and can be used from
several threads. Reading, converting and saving release the global
interpreter lock.

## Guarantees and limits

- **Validated equivalence.** The test suite proves world-space vertex,
  face-ring, material, and UV equivalence against SketchUp's own COLLADA
  exports, from minimal pairs up to a 10.6 MB production model
  (`cargo test --workspace --release --exclude skpwright-api-tests`).
- **Supported releases.** Releases 3 to 8 and 2013 to 2027; every
  2026 corpus file reads equivalent to its release-2017 original in geometry, scene, materials, layers, UVs, scenes,
  guides, and document settings (camera, rendering options, shadows,
  units, styles, scenes' saved parts, axes, annotation defaults,
  anti-aliased textures, animation, and geo-location), and the
  archive-container benchmark meets the same COLLADA oracle. `images` (every archive
  image) legitimately differs between the two, as does the conversion's
  own added watermark (see `docs/SKP_FORMAT.md` §16.14). `attributes`
  holds the same entries in both, apart from the area and volume keys
  the conversion adds and the engineering length format it stores as
  decimal feet. ZIP entries over
  1 GiB, or claiming more compression than DEFLATE can reach, are
  refused. Every file of every release in the corpus reads whole by one
  grammar and writes back byte for byte (`docs/SKP_FORMAT.md` §14), the
  checkpoint sets of 2018, 2019 and 2020 among them. The committed saves
  of 2021 to 2025 read with no diagnostic and repack byte for byte.
- **Writing.** Releases 3 to 8 and 2013 to 2027. Archive container: `Document::parse(b)?.to_bytes()? == b`
  for every corpus file, with and without re-encoding every entry;
  every corpus model writes and reads back equivalent under the same
  harness that holds the two readers to each other; and SketchUp's
  re-saves of converted corpus files read equivalent to the written
  files. Stream container: every corpus file reproduces byte for byte from its
  records through a store map assigned anew; every corpus model of
  either container writes as a file of each release that reads back
  equivalent; a file takes same-length in-place edits.
  SketchUp Make 2017 opens the written files of every release up to
  2017, and its saves of them read equivalent to what was written;
  SketchUp 2027 opened and re-saved the files written as 2018, 2019 and
  2020 and those written with post-2017 features, with matching content
  apart from the thumbnails it regenerates (`docs/WRITING.md`, and the
  SketchUp acceptance record in `docs/DEVELOPMENT.md`). A file written
  for a release 2021 to 2025 holds the label, revision, records and XML
  names its build's saves hold; each committed save of those releases,
  rebuilt from its content at its own build, keeps them and its content.
  The SketchUp web app opened a committed save of each of those
  releases rebuilt at its own build, and files written for 2026 and
  2027, with no error or integrity warning; each download matched in
  content (`docs/SKP_FORMAT.md` §16.27).
- **Known limits of the archive style writer.** (1) From a
  stream-container model or one built in code, or where the active style
  was read without a style document, the active style's saved document is
  written from
  `Model::rendering` (as SketchUp's own conversion does), so its
  `styles` entry is not kept as given. A model read from the archive
  container otherwise keeps every style's stored settings, and editing
  `Model::rendering` does not change the active style. It also keeps the
  working style's document (`<name>_1`, the current settings as a style)
  as stored while `Model::rendering` is as read; after an edit of any
  setting its settings are written from `Model::rendering`, with the
  active style's strokes and unnamed items. (2) Style archive
  folders are made unique case-insensitively with a numeric suffix. A
  style whose folder name already ends in `_1`, or two names that differ
  only in case, get a suffixed folder (`Name1`, `Name_11`) rather than
  the `<name>_1` folder SketchUp would write for the current-settings
  document; the folder is recorded in the style record, and the reader
  does not depend on the `_1` suffix, but whether SketchUp does for a
  colliding name is unobserved.
- Some record contents remain unknown but are skipped with exact extents
  — see `docs/SKP_FORMAT.md` §15 and §16.9 for the inventory.

## Writing other releases

`Release` is the only way to name what a write produces. It has a
constant for each of the 21 releases, `Release::R3` to `Release::R8`
and `Release::R2013` to `Release::R2027`.

```rust,no_run
use skpwright::{Container, ErrorKind, Release};

fn main() -> Result<(), skpwright::Error> {
    assert_eq!(Release::ALL.len(), 21);                // oldest first
    assert_eq!(Release::STREAM.len(), 14);             // 3 to 8, 2013 to 2020
    assert_eq!(Release::ARCHIVE.len(), 7);             // 2021 to 2027
    assert_eq!(Release::LATEST, Release::R2027);

    let release: Release = "2017".parse()?;
    assert_eq!(release, Release::R2017);
    assert_eq!(release.name(), "2017");                // also its Display
    assert_eq!(release.container(), Container::Stream);
    assert_eq!(Release::of_name(2017), Some(release));

    let unknown = "17".parse::<Release>().unwrap_err();
    assert_eq!(unknown.kind(), ErrorKind::UnsupportedRelease);
    assert_eq!(unknown.to_string(), "unknown release \"17\"");
    Ok(())
}
```

The names are exactly the 21 the command-line tool and the bindings
take: `3` to `8` and `2013` to `2027`. `str::parse` compares strings,
so `03`, ` 2017` and `17` are errors; `Release::of_name` takes the same
names as numbers and returns `None` for any other, `13` to `27`
included. `Release::ALL` listed the fourteen stream-container releases
before 0.9.0; that list is now `Release::STREAM`.

`Model::release()` is the release of the file a model was read from, by
the major number of its version string, in either container: `R2016`
for a `{16.0.1}` file, `R2023` for a `{23.1.315}` one. It is `None` for a
model built in code and for a version string that is no release of the
file's container.

Before 2017 a file stores no persistent ids, so `pid` there is the
store-map slot: unique and stable for that file, not across SketchUp
saves. Writing such a model as release 2017 keeps the slot ids as pids.
`Model::write` and `Model::to_bytes` return a note for each loss,
among them the ids a release before 2017 does not store
(`persistent ids are not stored by release N; SketchUp assigns new ones`,
with the release's number, 13 for 2013),
for a model whose ids were saved by SketchUp; a model read from a
release before 2017 has no ids to lose. A release from 2021 to 2027 is
written as the build its row of the table under "Revisions" names, and
its notes list the features, style settings and material properties
that build does not hold (`release 2021 does not hold hatch patterns; 1
left out`). `Release::R2026` is the `{26.2.0}` build and
`Release::R2027` the `{27.0.267}` build.

`skpwright_write_release(model, path, release)` takes the release as its
year (`2013` … `2027`) or, for the stream container, as `3` … `8`, and returns 0 (written), 1
(NULL argument or a path that is not UTF-8), 2 (I/O or model error) or 3
(no such release: `9` to `27` as bare numbers, or any number no release
used); `skpwright_last_notes` returns the notes. A release 3 file, the
oldest, takes the most notes (no attribute dictionaries, texture
placements, styles, preview image and so on; `docs/SKP_FORMAT.md`
§14.4).

## Caveats

- **Provenance.** Every observed file of releases 3 to 6 and 2013 to 2016
  was written by SketchUp Make 2017 saving to that release; releases 7 and 8 have also been read from files SketchUp 7 and 8 themselves wrote, models outside the repository. Nothing written by SketchUp 3 to 6 has been seen, so a few
  layout details of those releases are marked candidate in the spec.
  Every observed file of 2018 to 2020 was written by SketchUp 2027 saving
  to that release, and the post-2017 features are pinned by files saved
  by SketchUp 2027 (`corpus/2027`). The files of 2021 to 2025 are saves
  by third parties, picked from the confirmed saves of each release
  (spec §16), and the 2025 files come from one source.
- **Evidence depth.** Release 2017 has 93 authored minimal pairs, COLLADA
  oracles and production-scale third-party models; 2026 has a twin of
  every 2017 file but two plus a production model, and the post-2017
  features have one-change files of their own; each other
  stream-container release has ten
  committed files (the checkpoint set, `corpus/README.md`; eleven from
  2018), a mutation test showing those files detect every per-release rule
  that reading them or writing them back consults (`docs/DEVELOPMENT.md`),
  and, for the releases before 2017, a pinned 92-file same-session save
  set checked when `SKPWRIGHT_YEARS_DIR` is set. Releases 2021 to 2025
  have four to six committed saves each, with no COLLADA export or
  content dump, a mutation matrix over what each build writes, and 267
  more confirmed saves pinned by hash and checked when
  `SKPWRIGHT_SAVES21_DIR` is set.
  Reading is the same code path within a container; the volume of
  evidence behind each release is not equal.
