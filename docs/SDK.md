# Using the Skpwright SDK

Skpwright reads and writes SketchUp `.skp` files without the Trimble SDK:
releases 3 to 8 and 2013 to 2020 (the stream container) and releases
2021 to 2027 (the archive container, which the format specification
calls the 2026 container). One library and one API serve both, and
every file comes out as the same `Model`. The stream container is
`{3.x}` to `{20.x}`; the archive container is `{21.0.339}` to
`{27.0.267}` in the observed files. The core is a pure-Rust library
with two dependencies, a DEFLATE decoder and a JSON parser; a CLI, a C
ABI and packages for JavaScript and Python are built on top of it. Each
of the three has the whole API, and a model prints as a JSON document
that loads back as the same model.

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
skpwright = "0.11"
```

The core crate has two runtime dependencies, both pure Rust: a DEFLATE
decoder (`miniz_oxide`) and a JSON parser (`serde_json`).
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

The enums and the value structs of the stable API are
`#[non_exhaustive]`, so a later release can add a variant or a field.
`Color` and `Transform` are the exceptions. A `match` on one of the
enums needs a wildcard arm, and a value struct is made with
`Default::default()` or its named constructor and then assigned to,
never with a struct literal.

### Reading a model

```rust,no_run
use skpwright::Model;

fn main() -> Result<(), skpwright::Error> {
    let model = Model::read("model.skp")?;          // from a path

    let bytes = std::fs::read("model.skp").expect("the file is read");
    let same = Model::parse(&bytes)?;               // from memory
    assert_eq!(model.version(), same.version());

    println!(
        "{} ({} definitions, {} materials)",
        model.version(),
        model.definitions().count(),
        model.materials().count()
    );
    for id in model.materials() {
        let material = model.material(id).expect("a listed handle resolves");
        println!("{}: {:?}", material.name(), material.color());
    }
    Ok(())
}
```

A stream file that ends before its records do can still read: the
reader that follows the whole-file read builds what it can, and
`model.is_cut_short()` is `true`. The flag reports that the whole-file
read ran out of data, which is not the same as the file being cut:

- `true` also comes from a whole file with a damaged count or string
  length that reaches past the end of the data.
- `false` also comes from a cut file that the whole-file read refuses
  for another reason before it reaches the cut, and from one whose
  version names no release that read holds.

A cut archive file does not read: `Model::parse` returns
`ErrorKind::Damaged`, and the flag is always `false` for a model read
from that container. `Diagnostic::WholeFileRefused` carries the
reader's own wording of why the whole-file read stopped.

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
`inspect` returns that error when the open fails.
`detect_container(bytes)` answers the container question alone and
never fails: it returns `Container::Unknown` for anything else.

Bytes of neither container give one of three kinds, chosen by the
header alone. `inspect`, `Model::parse`, `Model::read` and
`Document::parse` agree on the kind:

| the bytes begin with | kind |
|---|---|
| no SketchUp header | `ErrorKind::NotSketchUp` |
| a SketchUp header whose version names a release | `ErrorKind::Damaged` |
| a SketchUp header whose version names no release | `ErrorKind::UnsupportedRelease` |

The second and third messages hold the version. A file whose body was
overwritten, or that was cut off just after its header, is the usual
`Damaged` case. `verify` and `repack` do not make the distinction and
return `NotSketchUp` for all three.

`header_version(bytes)` returns the version string of a SketchUp
header, such as `{17.3.116}`, whatever follows the header, and `None`
for bytes that do not begin with one. A program can use it to say
which SketchUp wrote a file that does not open.

### Handles, views and values

`Model` has no public field. Everything in it is one of two sorts.

An **entity** has a handle: a small `Copy` value such as `MaterialId`,
`FaceId` or `InstanceId`. A handle stays valid until its entity is
removed, whatever else is added, removed or reordered, and the model
never issues a removed entity's handle again. Handles are allocated as
the file is read, so the same bytes and the same calls give the same
handles.
A handle belongs to the model that issued it and to that model's
clones; used on another model it is not detected, and the call returns
`None`, `ErrorKind::NoSuchEntity` or some entity of that model.

A **value** is a plain struct with public fields that holds no index:
`Camera`, `RenderingOptions`, `ShadowInfo`, `Units`, `Dictionary`,
`FaceTexture`, `PbrMaterial` and the like. A value may hold handles.

Each kind of entity is reached the same way. For a kind that belongs
to the model, such as a material:

| call | gives |
|---|---|
| `model.materials()` | every `MaterialId`, in file order |
| `model.material(id)` | `Option<MaterialRef>`, a view with one accessor per property; `None` for a removed entity |
| `model.add_material(..)` | a new one and its handle |
| `model.material_mut(id)` | `Option<MaterialMut>`, with a setter per property |
| `model.remove_material(id)` | removes it and everything that goes with it |

A kind that lives in an entity list takes the list as an argument:
`model.faces(Entities::Root)` or
`model.faces(Entities::Definition(id))`. The root's list and each
definition's list are separate, and `model.entities_of(entity)` says
which one holds an entity.

| handle | entity | lives in |
|---|---|---|
| `MaterialId`, `LayerId`, `LayerFolderId`, `DefinitionId` | material, layer (tag), layer folder, component, group or image definition | the model |
| `SceneId`, `StyleId`, `FontId`, `WatermarkId`, `ClassificationId` | as named | the model |
| `HatchPatternId`, `EnvironmentId`, `SnapId`, `ProcedureId` | the features added after 2017 | the model |
| `VertexId`, `EdgeId`, `FaceId`, `CurveId` | mesh elements, and curves and arcs | an entity list |
| `InstanceId`, `ImageId` | a placement of a component or group, a placed image | an entity list |
| `SectionPlaneId`, `GuidePointId`, `PolylineId`, `GuideId` | as named | an entity list |
| `TextId`, `DimensionId`, `RadialDimensionId` | annotations | an entity list |

`EntityId` is an enum over the handles of an entity list, and
`OwnerId` over everything that can own attribute dictionaries.

Iteration order is part of the API. Every iterator gives its entities
in the same order on every read of the same bytes, so a position in
that order found in one read names the same entity in the next. Seven
iterators promise more for a model as read: `definitions()`,
`materials()`, `layers()`, `scenes()` and `styles()`, and
`instances(within)` and `images(within)` for each entity list, give
the order of the file's own lists, so the nth material is the nth
material the file stores. The other iterators keep one order across
reads and do not say which. Both promises hold for a model as read
and not changed.

Model-wide accessors:

| method | contents |
|---|---|
| `version()`, `guid()` | the header's version string and the model GUID. `guid()` is `Some` for every file read and `None` for a model built in code; `version()` is then empty |
| `container()` | the layout the model was read from: `Container::Stream` or `Container::Archive`; `Container::Unknown` for a model built in code |
| `release()`, `revision()`, `min_revision()` | the release the version names; the model revision of an archive file; the lowest revision that holds every feature the model uses |
| `diagnostics()`, `read_in_part()` | every anomaly the read recorded, and whether any of them means part of the file was not read |
| `read_lost_content()` | whether the read may have lost or misplaced part of what the model draws: entities, definitions and placements, or the materials, layers and texture placement they use. `true` for a file cut short, and for a resync, a truncation, a fall back to the byte scan, a newer revision, an unresolved shared texture, materials linked by position, a definition id used twice, or a skipped record that stands for drawn content or whose class is not known. A loss in the document settings, styles, scenes or environments does not count. `read_in_part()` does not include this call: a fall back to the byte scan makes this one `true` and can leave `read_in_part()` `false`, and a skipped style does the reverse. A write does not restore what a read skipped, so check this before overwriting the file the model was read from |
| `is_cut_short()` | whether the read of a stream file ran out of data, as it does for a file that ends before its records do ("Reading a model" has the caveats); `false` for an archive file and a model built in code |
| `save_history()`, `features_used()` | an archive file's save entries; the post-2017 features in use |
| `thumbnail()`, `preview()` | the model's two images, `Option<&[u8]>`, with `set_thumbnail` and `set_preview` |
| `camera()`, `rendering()`, `shadows()`, `units()`, `axes()`, `animation()` | the current view and the document settings, each with a setter |
| `default_layer()`, `active_layer()`, `active_style()`, `selected_scene()`, `current_material()` | the handles the document singles out |
| `attributes(owner)` | every attribute dictionary of an owner, in order |
| `walk(limit)`, `placement_count(limit)` | the placement tree (see "The placement tree") |
| `to_json()`, `Model::from_json(text)` | the model as a JSON document, and the model a document holds ("The JSON document") |
| `mesh_json()` | the meshes and the composed scene as JSON, in meters |

`to_json()` prints the model's state as it stands, changed or not.
`mesh_json()` of a model that was read and not changed is the mesh of
the file as read. For a model changed through the API, or built in
code, it is the mesh of that model written as the latest release and
read back.
`mesh_json()` returns a `Result`: it fails with `ErrorKind::Limit` when
the scene or its text passes the model's limits, and with the write's
error when the model cannot be written.

### Geometry

Every length the API takes or returns is `f64` inches, the unit the
file stores. `METERS_PER_INCH` (0.0254) and `INCHES_PER_METER` are the
conversion constants. A coordinate set through the API is written with
exactly the bits given, in both containers, and a vertex reads back
with those bits. Other lengths are stored with the given bits too. A
camera's eye, target and parallel height, the axes origin, a guide, a
guide point, a pushpin leader's offset, an anchor, a dimension's
offset, an arc's center, axes and radius, a polyline's points, a font's
height and a snap's position read back from a file as the inches it
stores. The fog distances are given in meters; the inches a file stores
for them are written back while the meters are as read.

```rust,no_run
use skpwright::{Entities, Model};

fn main() -> Result<(), skpwright::Error> {
    let model = Model::read("box.skp")?;
    let root = Entities::Root;
    println!(
        "v={} e={} f={}",                       // a 1 m box drawn in the model: 8 / 12 / 6
        model.vertices(root).count(),
        model.edges(root).count(),
        model.faces(root).count()
    );
    for id in model.faces(root) {
        let face = model.face(id).expect("a listed handle resolves");
        let corners: Vec<[f64; 3]> = face.outer().points().collect();
        println!(
            "{} corners, {} hole(s), normal {:?}",
            corners.len(),
            face.holes().count(),
            face.normal()
        );
    }
    for id in model.definitions() {
        let definition = model.definition(id).expect("a listed handle resolves");
        let inside = definition.entities();
        println!("{}: {} face(s)", definition.name(), model.faces(inside).count());
    }
    Ok(())
}
```

A face is an outer `Loop` and the loops of its holes. The outer loop
runs counter-clockwise about the face's normal and each hole clockwise,
as the file stores them and as SketchUp gives them. An edge has two
ends (`EdgeRef::ends`), the soft, smooth and hidden flags, and the
curve it belongs to, if any. A curve's members are the edges that name
it. `CurveRef::edges` gives them in chain order from the curve's first
end, the same in both containers: the end a 2021+ file names, and in a
stream file the end SketchUp starts from. A closed curve runs from its
first edge away from its last. A curve that is an arc also holds a
`CurveArc`.

Real files hold loops SketchUp's tools do not draw, and the readers
keep them. A loop can run out and back along one edge, so one vertex
appears twice in it. A hole can have two corners and bound no area;
`validate` reports its face as `FaceWithoutArea`, and a write goes
through. So it does where the edge has no length and the two corners
are one vertex. In a stream file the outer loop is the one the file marks as
outer, also where a hole has more area. A loop is given as the file
stores it: `validate` reports an outer loop that runs against the
normal as `NormalDisagrees`, and does not check a hole's direction. A
loop's edges need not join into a ring: `validate` reports such a loop as
`OpenLoop`. A write keeps it while the loop and its edges are as read.
Once they are not, the write leaves its face out, with a note. A face
stored with no loop at all is left out, with `Diagnostic::Skipped { class: "face" }`.

A face holds a list of texture placements. `FaceRef::textures()`
returns them in file order as `&[FaceTexture]`, and
`FaceRef::texture()` returns the first, or `None` for a face with
none. Nearly every face holds one or none; files outside the corpus
hold up to four. An edge can hold placements too:
`EdgeRef::textures()` returns them, an empty slice for nearly every
edge. Which placement of several SketchUp applies, and what a placement
on an edge does, is not established, so the API gives the list as
stored and attaches no meaning to its order. `uv_map` and the mesh
JSON use a face's first placement.

A section plane holds a unit normal and an offset in inches
(`SectionPlaneRef::plane`), in the frame of its own entity list.
`model.active_section_plane(within)` is the plane that cuts that list.
Both containers record it for every list, the model's and each
definition's. A stream file can name as active a plane whose persistent
id is 0; `active_section_plane` returns `None` for that list, a write
back to the stream container keeps the plane active while the list's
planes are as read, and `set_active_section_plane(within, None)` clears
it.

An instance or a mesh element has a persistent id
(`persistent_id()`), which is what a `Document` setter takes. Ids are 0
in a file read by the byte-scan fallback. Vertices are numbered apart
from every other entity, so a vertex and an edge can share an id
without naming each other.

### The placement tree

`model.walk(limit)` visits every placement path of the model, depth
first in file order. It uses no recursion, handles any depth, and does
not descend into a definition that is already on the path, so a
definition that places itself terminates. Each `Visit` gives the path
of instances from the root, the innermost instance and the transform
to the root's coordinates.

```rust,no_run
use skpwright::{Entities, Model, Side};

fn main() -> Result<(), skpwright::Error> {
    let model = Model::read("house.skp")?;
    let mut walk = model.walk(1_000_000);
    for visit in &mut walk {
        let instance = model.instance(visit.instance()).expect("a visited handle resolves");
        let Some(definition) = instance.definition() else { continue };
        let to_root = visit.transform();
        for id in model.faces(Entities::Definition(definition)) {
            let face = model.face(id).expect("a listed handle resolves");
            // A side the face does not paint shows the material of the
            // nearest painted instance on the path.
            let material = match face.front_material() {
                Some(own) => Some(own),
                None => model.effective_material(id, visit.path())?,
            };
            let corners: Vec<[f64; 3]> =
                face.outer().points().map(|p| to_root.apply(p)).collect();
            let uv = material
                .and_then(|m| model.uv_map(id, Side::Front, m))
                .and_then(|map| face.outer().points().next().map(|p| map.apply(p)));
            println!("{} corners, first UV {uv:?}", corners.len());
        }
    }
    if walk.truncated() {
        eprintln!("more than a million placements; the rest were not visited");
    }
    Ok(())
}
```

`placement_count(limit)` is the number of visits an unlimited walk
would make, or `None` when that is more than `limit`. Where no
definition reaches itself it is computed per definition without
walking.

`effective_material(face, path)` is the material of the nearest
instance on the path that has one, innermost first. It is the same for
both sides. The benchmark model's export confirms the rule; the format
specification (§9.4) calls it unproven beyond the observed cases.
`layers_visible(entity, path)` is false when the entity's layer, or
the layer of any instance on the path, is not visible. A folder's
hidden flag does not enter. Both return `ErrorKind::NoSuchEntity` when
the path is not a placement path that ends at the entity's list.

`uv_map(face, side, material)` returns the projection from a point of
the face, in inches in the face's own list, to the UV pair, matching
SketchUp's own COLLADA export per corner. It is `None` for a material
with no texture. `uv_map_sized(face, side, [width, height])` is the
same projection for a texture size the caller gives, in inches, in
place of a material's applied size. At twice the size every UV is
half. A size that is zero, negative or not finite gives `None`.

`Transform` is the stored thirteen numbers: a 3x3 block in row-major
order, a translation in inches and a weight. `to_matrix`, `then` and
`apply` do not read the weight, and `then` and `from_matrix` give a
transform whose weight is 1.

### Document settings

The current view and the display settings are values: `Camera`,
`RenderingOptions`, `ShadowInfo`, `Units`, `Axes`, `Animation`,
`TextDefaults` and `DimensionDefaults`. Lengths are inches and angles
degrees. Three things are not inches, and each is documented on its
item: `RenderingOptions::fog_start_m` and `fog_end_m` are meters, a
text's leader offset is screen space unless its leader is a pushpin, and
the coordinate reference's eastings, northings and height pass through as
stored. The `Units` of a stream file come from its `UnitsOptions` set
alone: a few real files repeat a unit key in `NamedOptions` with
another value, and which of the two SketchUp obeys is not established.

```rust,no_run
fn main() -> Result<(), skpwright::Error> {
    let model = skpwright::Model::read("model.skp")?;
    if let Some(camera) = model.camera() {
        println!("eye {:?} in, fov {} deg", camera.eye, camera.fov_deg);
    }
    println!("length unit {}", model.units().length_unit);
    for id in model.styles() {
        let style = model.style(id).expect("a listed handle resolves");
        println!("{}: {} watermark(s)", style.name(), style.watermarks().len());
    }
    for id in model.scenes() {
        let scene = model.scene(id).expect("a listed handle resolves");
        println!("{} hides {} layer(s)", scene.name(), scene.hidden_layers().len());
    }
    Ok(())
}
```

A setting the model does not hold (`camera()`, `rendering()` or
`shadows()` returning `None`) is written as the default document of the
target container. The two containers' defaults differ in a few values,
so an unset setting can read back differently from a stream file and
an archive file. Set it to get the same value in both.

`RenderingOptions` holds the full set of display-settings fields
(edges, profiles, background, sky and ground colors, section-plane
display, and more), including the Model Info ▸ Components settings
`component_axes` and `fade_rest_of_model` / `fade_similar_components`
(opacities 0 to 1). `style_view()` reduces it to the fields a saved
style records, and `section_planes()` / `section_cuts()` decode the
packed section-display bits. Its derived `Default` is all zero, a
wireframe without edges; `RenderingOptions::sketchup_default()` is the
display of SketchUp's default document. Archive-container records:
`docs/SKP_FORMAT.md` §16.10; stream-container layout: §10.7.

The options added after 2017 are `Option` fields: the horizon color
(`horizon_color`), the section fill (`section_fill`,
`section_fill_color`), the default section fill style
(`default_section_fill_style`) and ambient occlusion
(`ambient_occlusion`, `_distance`, `_intensity`, `_multiplier`,
`_color_enabled`, `_color`). They are `None` for a stream file and for
a file of a release that has no record for one, and an option left
`None` is written as the target container's default. The default
section fill style belongs to the model's display settings: a scene's
value is left out at 2027 with a note. A named style accepts it on; an
archive-container file writes it off in a named style, with a note,
and a stream-container file keeps it.

A **scene** holds its name, description, which parts it saves
(`SceneRef::saved`, a `SceneProperties`) and the parts themselves:
`camera`, `rendering`, `style`, `shadows`, `axes`, `hidden_entities`,
`active_section_planes`, `hidden_layers` and `environment`. Each
`SceneMut` setter keeps a part and its bit together: `Some` stores the
part and sets the bit, `None` clears both. For a list, `Some(&[])`
means "saved, nothing hidden". `hidden_entities` never lists a vertex,
and `set_hidden_entities` refuses one. A page read from a file older
than the environment property reads as saving it with no environment,
which is what a build that has the property stores;
`set_environment(None)` means the page does not save it, so do not
call it to keep such a page.

`hidden_entities()` and `active_section_planes()` give one entity for
each persistent id the scene stores, and more than one entity can hold
an id: a group and a guide point, for instance.
`hidden_entity_persistent_ids()` and
`active_section_plane_persistent_ids()` give the ids themselves, in the
stored order, including an id that no entity holds. With them a caller
can hide every holder of an id.

`Model::set_current_style(record)` sets or removes the current-settings
style record of an archive-container file: a name, a description and
the modified flag. The name and the description are stored as given.
The flag is the model's own value: `Model::style_modified()` reads it,
with a record or without, `Model::set_style_modified` sets it, and both
readers and both writers hold it, in every release that has styles
(6 and later). It is written as held and is not worked out from the
settings, with one exception: on a model read from the archive
container, an edit of the current settings can change it. The record's name is the name of its folder in the
archive, so a name that the active style's folder already has, or that
holds a character a folder name cannot, is changed when the file is
written, with a note (`Look` becomes `Look1`).

A scene of a stream-container file of 2017 or earlier holds flags past
the seven properties every release shares, and they are not decoded.
`SceneRef::stream_flags()` reads them and `SceneMut::set_stream_flags`
sets them; `saved()` does not show them. A write for 2017 or earlier
stores them. A newer scene word has no place for most of them, and a
write for 2018 or later gives one `StreamSceneFlags` note counting the
scenes that lose a set flag.

`Model::relationships(within)` gives the pairs of entities that a
container's file ties together, as handles, and `add_relationship` adds
a pair. What a relationship means is not decoded. A stored pair whose
id names no entity, or more than one, is not listed and stays in the
file. `relationships(Entities::Root)` is filled from a stream file as
from an archive file: real stream files tie entities of the model's
own list together.

`SceneMut::set_saved(properties)` sets the word `saved()` returns, for
what the part setters cannot say: one of the three hidden bits without
the others, a page that saves the environment and names none, a style
name on a page that does not save style and fog, and the bits no part
belongs to. Set the parts first. A bit given off drops its part; a bit
given on for a camera, display settings, shadows or axes the scene
does not hold is not taken. A word with the hidden-geometry bit and no
bit above 64 other than the environment bit is a 2017 word: a write to
an archive-container file gives it all three hidden bits.

`model.text_defaults()` and `model.dimension_defaults()` are the
defaults of new texts and dimensions: fonts as `Option<FontId>`, an
`arrow` style (0 none, 1 slash, 2 dot, 3 closed, 4 open) and colors;
dimensions also hold `aligned` and `text_position` (0 above, 1
centered, 3 below). `model.anti_aliased_textures()` is `Option<bool>`.
All three are `None` only when the record could not be located.

`model.geo_location()` is the model's geo-location as a `GeoLocation`:
latitude, longitude, north angle, the model translation as stored, and
the uses-georeferencing flag. `set_geo_location` writes it where the
writers read it.

A **text** or a **dimension** holds an `Anchor` for what it is attached
to: nothing, a point, a vertex, an edge's midpoint, a point on an edge
or on a face, where two edges meet, or an arc's center. An anchor on
an entity holds the entity and the path of instances down to it. Three
anchor values are stored numbers the API does not vouch for:
`OnEdge`'s parameter is a fraction of the edge counted from its first
end, which rests on one sample, and the points of `OnFace` and
`EdgesMeet` are as stored, in a unit and frame that are not decoded.
`Anchor::Other` is an anchor the API cannot express; it can be read
and stored back, not built.

A file of any release from 3 to 2020 is read whole by its grammar
(`Diagnostic::WholeFile`): every record in the place the format gives
it, nothing searched for. A file the grammar refuses, one holding a
structure that is not decoded and named in
`Diagnostic::WholeFileRefused`, is served by the continuous walk. Two
cases stand apart (spec §2, §14.6). A stream file labeled 21 whose
class map is that of the one such build seen is read whole by release
2020's layouts; `Model::version()` is its label and `Model::release()`
is `None`. A file whose strings are 8-bit is read by the grammar or
not at all, so `Model::parse` and `Document::parse` return an error of
kind `UnsupportedRelease` that names the form.

The **byte-scan fallback** is used only when both fail, for a damaged
stream file or one of a version the grammar does not hold, and is
recorded as a diagnostic. It reads less: no texts, dimensions or
fonts, no scene id lists, and every persistent id 0 except on a
placement the reader makes for geometry with no owner, which gets an id
nothing else in the model has. A model read this way is for reading. A write of one read from a file of release 2017 or
later is refused. From an earlier release it is written, and the
definitions found in the file are written empty, because the fallback
ties a definition to its geometry in a way the writers do not follow. A
definition the reader made for geometry with no owner is written with
its geometry.

### Build and change a model

`Model::new()` is an empty model with the default layer. Geometry
comes from points: `add_face` takes the outer loop and the loops of
the holes, welds each point to the vertex at exactly the same place,
and creates the edges that are not there yet. A hole may be given
in either direction; the face holds it clockwise about its normal.

```rust,no_run
use skpwright::{Camera, Color, Entities, Model, Release, Transform, WriteOptions};

fn main() -> Result<(), skpwright::Error> {
    let mut model = Model::new();

    // A group holding a 1 m cube. Each face runs counter-clockwise seen
    // from outside, so its front faces out.
    let (group, instance) = model.add_group(Entities::Root, "Box", Transform::IDENTITY)?;
    let inside = Entities::Definition(group);
    let m = skpwright::INCHES_PER_METER;
    let quads: [[[f64; 3]; 4]; 6] = [
        [[0.0, 0.0, 0.0], [0.0, m, 0.0], [m, m, 0.0], [m, 0.0, 0.0]],
        [[0.0, 0.0, m], [m, 0.0, m], [m, m, m], [0.0, m, m]],
        [[0.0, 0.0, 0.0], [m, 0.0, 0.0], [m, 0.0, m], [0.0, 0.0, m]],
        [[0.0, m, 0.0], [0.0, m, m], [m, m, m], [m, m, 0.0]],
        [[0.0, 0.0, 0.0], [0.0, 0.0, m], [0.0, m, m], [0.0, m, 0.0]],
        [[m, 0.0, 0.0], [m, m, 0.0], [m, m, m], [m, 0.0, m]],
    ];
    let mut faces = Vec::new();
    for quad in &quads {
        faces.push(model.add_face(inside, quad, &[])?);
    }
    assert_eq!(model.vertices(inside).count(), 8);
    assert_eq!(model.edges(inside).count(), 12);

    // A layer for the instance, and paint for the top face.
    let walls = model.add_layer("Walls")?;
    model.instance_mut(instance).expect("it was just added").set_layer(walls)?;
    let red = model.add_material("Red", Color::new(200, 30, 30, 255))?;
    model.face_mut(faces[1]).expect("it was just added").set_front_material(Some(red))?;

    // A scene that saves a camera and hides the layer.
    let scene = model.add_scene("Scene 1")?;
    let mut camera = Camera::default();
    camera.eye = [100.0, 100.0, 100.0];
    camera.target = [0.0, 0.0, 0.0];
    camera.up = [0.0, 0.0, 1.0];
    camera.perspective = true;
    camera.fov_deg = 35.0;
    let mut page = model.scene_mut(scene).expect("it was just added");
    page.set_camera(Some(camera))?;
    page.set_hidden_layers(Some(&[walls]))?;

    model.write("box-2017.skp", &WriteOptions::new().release(Release::R2017))?;
    model.write("box.skp", &WriteOptions::default())?;       // release 2027
    Ok(())
}
```

The rules every `add_` call and setter follows:

- **Names** of layers, materials, definitions, scenes, styles, hatch
  patterns and environments are made unique by a suffix (`Walls#1`),
  and an empty name is replaced (`Tag`, `Material`, `Component`,
  `Group`, `Scene`, `Style`, `Pattern`, `Environment`). The call
  succeeds; read the name back. Other names are stored as given.
- **Persistent ids** are assigned by the model, one more than the
  greatest it holds, and have no setter. Before a call makes anything
  refer to an entity by id (a scene hiding it, an anchor, an instance
  name), an entity whose id is 0 or shared gets a new one, and
  everything that named it follows.
- **A setter given the value its getter returns changes nothing**: no
  bytes, and none of the values the file held that the model has no
  field for.
- **A reference** takes a handle and returns `NoSuchEntity` for a
  removed one. An unusable argument is `InvalidInput`. A change that
  would make the model unwritable is `InvalidModel`: a cycle of
  definitions through placements, images or procedure results. A
  definition placed directly in itself is accepted and reported by
  `validate`; both SketchUps crash on such a file, so a checked write
  refuses it ("Check a model against SketchUp").
- **Limits** are reported, not published: a model with no free
  material or layer slot returns `ErrorKind::Limit`. `add_section_plane`
  returns it when no section plane name is left.
- **Persistent ids** of new entities count on from the greatest in the
  model. `u32::MAX` is never handed out: when it would be next, a new
  entity takes an id below the greatest that nothing holds, and which
  one is not specified. A model that holds `u32::MAX` is written at
  every release. At a release that stores ids, 2017 to 2027, what holds
  it is written with another id and the write gives a
  `NoteKind::RenumberedPersistentId` note; the model keeps its id.
- **Nothing is validated beyond what each call states.** `add_face`
  accepts a loop that is not planar or crosses itself. Welding is by
  exact equality of the three coordinates. `Model::validate` reports
  what SketchUp will do with the result.

`add_curve(within, edges, arc)` joins edges that form one chain into a
curve. It puts the member edges in one directed chain and may turn an
edge end for end to do so; no face changes. An arc is stored as given:
center, normal, both axes, radius and both angles. The only arc it
refuses, with `InvalidInput`, is one holding a number that is not
finite. An open chain starts at the free end whose parameter on the
arc is nearer the start angle, the shorter way round; a closed chain
starts at the vertex nearest the start angle and runs toward
increasing parameter. `validate` reports an arc whose angles are not
those of its chain's ends (`ArcOffChain`), whose axes are not square
and equal (`ArcNotCircular`), or whose radius is not the length of its
x axis (`ArcRadiusMismatch`).

`FaceMut::reverse()` flips a face so that it looks the same from each
physical side: the normal is negated, the loops reversed, the two
sides' materials swapped, and every texture placement carried to the
other side. A textured face with no placement gains one, the identity.
SketchUp's own Reverse Faces keeps each material on its side instead.
`set_point` moves a vertex and leaves normals alone; `recompute_normal`
takes the normal from the outer loop.

`FaceTexture::fit(normal, pairs, size)` returns the matrix that puts
three or more points of a face at given UV coordinates (move, scale,
rotate, shear). A four-pin perspective placement can be read and
copied; it is not computed.

`FaceMut::set_textures(list)` stores the list as given, and an empty
list removes every placement. `FaceMut::set_texture(Some(t))` replaces
the first placement, or adds it to a face with none, and leaves the
others; `set_texture(None)` removes them all. `EdgeMut::set_textures(list)`
does for an edge what `set_textures` does for a face, and takes a
placement with pins. A list or a placement equal bit for bit to the
one held changes nothing. None of the four checks the numbers:
`validate` reports a number that is not finite in any placement of a
face or an edge as `NonFiniteValue`. An edge's placements follow the
edge through the calls that move, merge or remove it, as its
dictionaries do. `add_edge` along a face does not split the face, so
the face keeps its placements.

Both writers write every placement of a face and of an edge, in list
order. A stream release without attribute containers holds none: the
write leaves them out and its `ReleaseLacks(Capability::TexturePosition)`
note counts placements, on faces and edges. The stream container
stores at most four pins a side: a write to it keeps the first four of
each, and its `TexturePins` note counts the pins left out.

Materials: `add_material(name, color)` makes a solid one, with the
color's alpha as its opacity. `add_textured_material(name, image,
size)` takes a PNG, JPEG, BMP, TIFF or GIF and the size in inches one
repeat covers. A textured material holds a color, the average color of
its image and a colorized flag. On a colorized texture the color is the
tint and the average is held apart: `set_color` sets the tint's three
channels, `set_texture_average` the average's four, and neither moves
the other. On a texture that is not colorized the color is the stored
average, alpha included, as SketchUp reports it: `color()` equals
`texture_average()`, and either setter changes both. `set_color_alpha`
sets the alpha of the color and `set_colorized` the flag. Turned off,
the color becomes the average; turned on, both read as before. Those
two and `set_texture_average` return `InvalidInput` on a solid
material. A file holds a second color beside the average of a texture
that is not colorized, and the two can differ by rounding. No getter
gives the second: a write of a model read from a file keeps it,
`set_color` and `set_texture_average` set it too, and it is the color only where the file stores
no average. A color set on a texture built through the API leaves the
average to the writer, which puts the color there. The alpha of
`color()` is the stored byte, not the opacity: a stream-container file
holds it for a solid and for a textured material, and SketchUp's files
show it apart from the opacity (255 beside an opacity of 0.5 on a glass
of `corpus/third-party/theater-2017.skp`). An archive-container file
holds it for a texture's average and nowhere else: a solid read from
one holds the byte its opacity gives, and a write to one notes an alpha
it has no place for. `set_pbr`
refuses a texture whose `path` leaves the
material's folder; `PbrTexture::default()` has an empty path, which is
not valid, so give one such as `ao.png`. A path that collides with
another material's is refused when the model is written ("What a write
keeps").

Attribute dictionaries are read with `attributes(owner)` and replaced
with `set_attributes(owner, dictionaries)`. On the model itself the
call keeps the `GeoReference` dictionary, which holds the geo-location:
`set_attributes(OwnerId::Model, vec![])` removes every other dictionary
of the model and leaves that one. `set_geo_location` removes it.

### Remove and move

```rust,no_run
use skpwright::{Entities, Model, WriteOptions};

fn main() -> Result<(), skpwright::Error> {
    let mut model = Model::read("model.skp")?;

    let unused = model.remove_unused_materials();
    println!("{} unused material(s) removed", unused.len());

    // Remove the definition of the first instance: its entities and
    // every placement of it, anywhere, go with it.
    let first = model.instances(Entities::Root).next();
    if let Some(definition) = first.and_then(|i| model.instance(i)?.definition()) {
        model.remove_definition(definition)?;
    }

    // Keep the faces that are painted, in one pass.
    let painted: std::collections::HashSet<_> = model
        .faces(Entities::Root)
        .filter(|&f| model.face(f).is_some_and(|face| face.front_material().is_some()))
        .collect();
    model.retain_faces(Entities::Root, |f| painted.contains(&f))?;

    model.write("smaller.skp", &WriteOptions::default())?;
    Ok(())
}
```

A removal leaves nothing stale. A single reference to the removed
entity becomes none, a list loses the entry, and these go with it:

| removed | goes with it | otherwise |
|---|---|---|
| material | its PBR and hatch records, its dictionaries | whatever it painted is unpainted |
| layer | its line-style and page-behavior records, its dictionaries | everything on it moves to the default layer, which cannot be removed |
| layer folder | its dictionaries | its layers and subfolders move to its parent |
| definition | its entities, every placement of it, the annotations held for it, its dictionaries, its snaps and procedure | |
| instance, image | its name, dictionaries and hatch record; a text anchored only to it, a dimension both of whose ends are | |
| edge | every face that uses it, a radial dimension on it, its dictionaries | it leaves its curve; a curve or a vertex left with no edge is removed |
| face, curve | its dictionaries; for a curve, a radial dimension on one of its edges | its edges stay |
| scene | its page extras and environment entry, its dictionaries | the selected scene becomes none if it was this one |
| style | its dictionaries | a scene naming it keeps its display settings and loses the name; the active style becomes the first remaining |

An anchor that loses its entity is detached, not emptied: it becomes
`Anchor::Point` where the geometry put it (the vertex, the edge's
midpoint, the arc's center, the crossing of the two edges, or for a
point on a face the average of the face's corners, which is a point of
the face and not the point the text was attached at). The same
happens to anchors through an instance that `move_instance` moves or
`set_definition` repoints, and to anchors on an image that
`move_image` moves.

`retain_faces` and `retain_edges` cost time proportional to the list,
however many go; removing the same faces one at a time is quadratic.
`clear(within)` empties an entity list and keeps the definition, its
name, GUID, placements and dictionaries. `remove_unused_layers` and
`remove_unplaced_groups`
complete the set, and `make_persistent_ids_unique` gives every entity
its own id, vertices apart from the rest, and returns how many it
changed.

`move_instance(id, to)` moves a placement to another list, and
`move_image(id, to)` a placed image; nothing else moves between lists.
What moves keeps its handle, its dictionaries and its persistent id.
An instance keeps its name. An image keeps its definition, and with it
the picture and the material on the definition's face, and its own
name, paint (`ImageRef::material`), lock and identifier string. A scene
that hides it goes on hiding it.

A persistent id that something else has too is the exception, since a
scene names what it hides by id. An instance gets a new id when an
entity of the destination list that is not a vertex has its id; every
hidden list that holds the old id then holds the new one beside it. An
image gets a new id when anything that is not a vertex has its id, in
any list, a snap or a procedure's result included; a scene that hid the
image then names the new id, and a scene that hid the other holder
keeps the old one. Read `persistent_id()` after a move instead of
assuming it.

The repair covers the moved entity's own id in the hidden lists and
nothing else. A move can change the order in which definitions are
written, and an id that entities of two definitions share names the
first of them in that order, so a scene can come to hide the other. A
scene's active section planes can gain a plane that shared the moved
image's id. `make_persistent_ids_unique` before the move rules both
out.

Both calls return `ErrorKind::NoSuchEntity` for a handle or a
destination the model does not hold, and `ErrorKind::InvalidModel` for
a destination that would come to hold itself: for an image, its own
definition or a definition nested in it. The definition of another
image as destination is `ErrorKind::InvalidInput`, since nothing is
added to an image's definition. A move to the list that already holds
the entity does nothing.

Values the file held that the model has no field for (`docs/WRITING.md`,
"Values carried from a read file") follow their owner through
every one of these calls. Removing one material does not cost another
material its stored preview.

### What a release holds

```rust,no_run
use skpwright::{Capability, Feature, Release};

fn main() {
    for release in [Release::R2019, Release::R2020, Release::R2021, Release::R2022] {
        println!("{release}: {}", release.holds(Capability::LayerFolders));
    }                                            // false, true, false, true
    assert!(Release::R2027.holds_feature(Feature::Environments));
    for capability in Capability::ALL {
        println!("{}", capability.describe());
    }
}
```

`Release::holds(capability)` is true exactly when a file written for
that release reads back with the content and the write gives no note
about it. Each answer comes from the predicate the writer itself
consults. There is no "first release" accessor: layer folders are held
by 2020, not by 2021, and again from 2022, so a capability is a set of
releases. `holds_feature` answers the same for a `Feature`; a feature
counts as held when all of it is, so `Feature::PageExtras` is false
before 2022 although every release from 4 keeps a page's own
transition and delay.

### Post-2017 features

Hatch patterns, layer folders, line styles, physically based
materials, environments, the coordinate reference system, snaps and
procedures are what only the archive container holds
(`docs/SKP_FORMAT.md` §16.17 to §16.26). Each is reached like any
other entity or as a property of the entity it belongs to.

```rust,no_run
use skpwright::{Color, HatchPattern, Model, WriteOptions};

fn main() -> Result<(), skpwright::Error> {
    let model = Model::read("model-2027.skp")?;
    for id in model.hatch_patterns() {
        let pattern = model.hatch_pattern(id).expect("a listed handle resolves").data();
        println!("{}: color {:?}, {} line(s)", pattern.name, pattern.color, pattern.lines.len());
    }
    for id in model.layers() {
        let layer = model.layer(id).expect("a listed handle resolves");
        if let Some(style) = layer.line_style() {
            println!("{} draws with line style {style}", layer.name());
        }
    }
    if let Some(crs) = model.coordinate_reference() {
        println!("{}: {} E, {} N", crs.name, crs.eastings, crs.northings);
    }

    // Authoring: a hatch pattern, and a material that uses it.
    let mut built = Model::new();
    let mut pattern = HatchPattern::default();
    pattern.name = "Diagonal".into();
    pattern.color = [200, 30, 30];
    let hatch = built.add_hatch_pattern(pattern)?;
    let wall = built.add_material("Wall", Color::new(200, 200, 200, 255))?;
    built.material_mut(wall).expect("it was just added").set_hatch(Some(hatch))?;
    built.write("hatched.skp", &WriteOptions::default())?;   // release 2027
    Ok(())
}
```

| feature | read | change |
|---|---|---|
| hatch patterns | `hatch_patterns()`, `HatchPatternRef::data()` (a `HatchPattern`: `name`, `color`, scales, `rotation`, `pat_name`, `lines`, `texture`, `thumbnail`); `MaterialRef::hatch`, `InstanceRef::hatch`, `SectionPlaneRef::hatch`; `model.render_hatch()` | `add_hatch_pattern`, `set_data`, the three `set_hatch`, `set_render_hatch` |
| layer folders | `layer_folders()` in pre-order, `LayerFolderRef::{parent, folders, layers}`, `LayerRef::folder`; `SceneRef::page_extras()` for the folders a page hides | `add_layer_folder(name, parent)`, `LayerMut::set_folder`, `SceneMut::set_hidden_folders`. A folder is not re-parented |
| line styles | `LayerRef::line_style()`, the stored index; the twelve stock styles are 0 to 11, 0 being `Solid Basic`. A file stores no list of styles | `LayerMut::set_line_style`, which takes 0 to 11 |
| physically based materials | `MaterialRef::pbr()`, a `PbrMaterial` | `MaterialMut::set_pbr` |
| environments | `environments()`, `EnvironmentRef::data()`, `model.current_environment()`, `SceneRef::environment()` | `add_environment`, `set_current_environment`, `SceneMut::set_environment` |
| coordinate reference system | `model.coordinate_reference()`, a `Crs`, its values as stored | `set_coordinate_reference` |
| snaps | `snaps()`, `SnapRef` (`definition()` is `None` for the model itself) | `add_snap(definition, data)`, `SnapMut` |
| procedures | `procedures()`, `ProcedureRef`, `model.procedure_kinds()` | `add_procedure(definition, data)`, `ProcedureMut` |
| page settings | `SceneRef::page_extras()`: `display_name`, `transition_s`, `delay_s`, `hidden_layer_folders` | `SceneMut::set_display_name`, `set_transition_s`, `set_delay_s`, `set_hidden_folders` |

Watermarks, hatch patterns, environments and classifications are
value-shaped: the view has `name()` and `data()`, which returns the
whole value, and the mutator has `set_name` and `set_data`.

Fields marked candidate in the specification (`hidden_on_new_pages`,
`third_axis`, a snap's `kind`, a procedure's `version` and `flags`, a
dimension's `variant`) carry the stored value without a stated
meaning. A few stored values whose meaning is not decoded at all have
no accessor; they are kept as read and are reachable under the
`unstable` feature. Images and archive entries (`png`, `hdr`,
`thumbnail`) are the bytes the archive holds; the writer writes them
as given, and a missing one is left out of the file.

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
The modified flag is the exception among these: every release that has
styles holds it, the stream releases from 6 included, so
`Release::holds_feature(Feature::ModifiedStyle)` is false for releases
3 to 5 alone.

A model read from a file of 2021 to 2027 and written at that file's
release is written as the file's own build, with its label and layout,
not as the row above. A file of `{24.0.553}` written with
`Release::R2024` stays `{24.0.553}`. A model built in code, and a write
at any other release, takes the release's row (`docs/WRITING.md`, "The
revision").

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
informational (not `is_desync`), and are listed in the JSON document's
`source.diagnostics`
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

### Hostile input

No file can make the library panic, overflow a stack of 1 MiB, or use
work or memory past the limits of the read. A file that is cut, damaged
or built to do harm gives a typed error or a model read in part. This
holds for `detect_container`, `inspect`, `verify`, `repack`,
`Model::parse`, `Model::read`, `Document::parse`, `Document::read`, and
every stable call on what they return. The crate denies the operations
that panic, and five fuzz targets run the entry points, the read-side
calls, the edits and the writers (`fuzz/README.md`).

**Two limits bound a read.** Work is counted in units: a byte read, an
object visited, one turn of an inner loop. Memory is counted in bytes as
the read asks for them, and nothing is given back, so the count runs
ahead of what the process holds: a file that counted 7.25 GB held under
1.6 GB. Neither limit is a time: a file counts the same on every run and on
every machine of the same word size. Memory is counted from the sizes
of the library's types, so a 32-bit build counts less than a 64-bit one
for the same file.

| limit | default | largest real file measured | margin |
|---|---|---|---|
| work | 2^34 units | 1,164,467,016 | 14.8 times |
| memory, 64-bit | 64 GiB | 7,252,122,624 | 9.5 times |
| memory, 32-bit and WebAssembly | 8 GiB | 4,242,007,577 | 2 times |

The measurement covers the corpus and 8,521 files of a collection of
real models. None is refused at the defaults.

A read past a limit returns `ErrorKind::Limit` with a message that names
the limit, such as "the read passed its work limit of 17179869184
units". It gives nothing partial, and the second reader is not tried.
A scene that fits the memory limit and not the address space, which
can happen in WebAssembly, is refused with "the scene does not fit in
memory" where the library sees the allocation fail, and can otherwise
end the instance ("JavaScript").

**Set lower limits for files from strangers.** The defaults are sized so
that no real file is refused, not to protect a machine. A file of a few
kilobytes can place one component millions of times: one real file of
7,388 bytes expands to 8,388,606 placements, and its `mesh_json` takes
21 seconds and 4 GB. The 64-bit defaults allow about 15 times that work and that memory
before they refuse a file.
`ReadOptions` sets the limits of one read:

```rust,no_run
use skpwright::{ErrorKind, Model, ReadOptions};

fn main() -> Result<(), skpwright::Error> {
    let bytes = std::fs::read("upload.skp").expect("the file is read");
    let options = ReadOptions::new().work(1 << 28).memory(1 << 30);
    match Model::parse_with(&bytes, &options) {
        Ok(model) => println!("{} definitions", model.definition_count()),
        Err(e) if matches!(e.kind(), ErrorKind::Limit) => println!("refused: {e}"),
        Err(e) => return Err(e),
    }
    Ok(())
}
```

The values above read every file of this repository's corpus, whose
largest read takes 39,779,042 units and 154,869,764 bytes. A limit of 0 refuses every file a call has to read (`inspect_with` of a
stream file reads only its header and still answers), `u64::MAX` is no
limit, and a limit may be set above
its default. `Model::read_with`, `Document::parse_with`,
`Document::read_with`, `inspect_with`, `verify_with` and `repack_with`
take the same options; the plain forms use `ReadOptions::new()`.
`read_with` counts the file's length against the memory limit and does
not read a longer file.

**A model keeps the limits it was read under.** `limits()` returns them
and `set_limits` replaces them, on `Model` and on `Document`. A clone
keeps them, `Model::new()` has the defaults, and `Document::model` and
`Document::from_model` hand them on. The later calls that do work in
proportion to the file run under them:

| call | past a limit |
|---|---|
| `Model::validate` | returns the findings so far, then one `FindingKind::Unchecked` |
| `Model::mesh_json` | `Err` of kind `Limit` |
| `Model::to_bytes`, `Model::write`, `Document::from_model` | `Err` of kind `Limit` when the check before the write stops ("Write a model") |
| `Model::to_json` of a changed model | the JSON of the model as it stands, with no error |
| `Document::model` | `Err` of kind `Limit`: it is a second read |
| `Model::walk(limit)`, `placement_count(limit)` | stop at the `limit` they are given |

`inspect` of a stream file and `detect_container` do constant work and
count nothing.

**What the guarantee leaves out.**

- A write counts no work or memory of its own. It is bounded by the
  model it is given, and by one counter: a write that would repeat more
  than 256 MiB of values that many things share, such as one long name
  on a million placements, is refused with `Limit`. The largest real
  file repeats 635,891 bytes. Writing a 465 MB file peaked at 9.6 GB of
  resident memory.
- `Document::verify`, `repack`, `to_bytes`, `write` and the setters of
  an opened `Document` are held to no limit. The document was read
  under one.
- Views and editing calls are not counted. Each is linear in the model
  or close to it, but a few editing calls are linear per call, so a
  long series of them is quadratic: renaming an environment or a style, `make_persistent_ids_unique`,
  `add_relationship`, `save_environment`, `set_hatch`,
  `set_procedure_kind_description`, and adding a placement to a model
  with hatch patterns or to a definition with a procedure. The cycle check of
  placement additions grows as m^1.5 over m additions. No file can cause this; only a caller's own loop
  can.
- Three steps are not counted yet. A file with a cycle among
  definitions that each place many others takes about 6 seconds to
  refuse at the defaults. A file built for it can make a writer's search
  for anchors slower than linear in time, with memory still linear. And one step of reading an archive reads its entry table before any
  limit is checked.
- Cloning, comparing, dropping or printing a `Dictionary` or `Value`
  that code has nested thousands of levels deep can overflow the stack.
  No file gives such a tree: every reader stops at a fixed depth, 80
  levels at most.
- A depth or count the format caps gives that cap's own result, a
  refusal or a part left out with a diagnostic, and not `Limit`.
- Items of the `unstable` feature carry no guarantee.
- The shipped build wraps on integer overflow where the code allows it.
  The fuzz targets and the core library's tests of hostile files and of
  deep nesting run a build that traps it.

**The stack.** The library needs 1 MiB of stack on the calling thread
and starts no thread of its own. Its tests run on threads of 512 KiB.

**A deadline.** There is no limit in seconds. To hold a read to a time,
run it on a thread and stop waiting for it:

```rust,no_run
use skpwright::Model;
use std::{sync::mpsc, thread, time::Duration};

fn main() {
    let bytes = std::fs::read("upload.skp").expect("the file is read");
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let read = Model::parse(&bytes).map(|model| model.definition_count());
        let _ = send.send(read);
    });
    match receive.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok(count)) => println!("{count} definitions"),
        Ok(Err(e)) => println!("{e}"),
        Err(_) => println!("no answer in 10 seconds"),
    }
}
```

The abandoned thread runs on until it finishes or reaches a limit, so
set the limits as well: they bound what it can still cost.

### Errors

Every fallible call returns `skpwright::Error`. Its `Display` text is
the message, `kind()` is an `ErrorKind` a program can test, and
`io_kind()` is the `std::io::ErrorKind` of a failed read or write of a
file.

```rust,no_run
use skpwright::{ErrorKind, Model};

fn main() -> Result<(), skpwright::Error> {
    match Model::read("model.skp") {
        Ok(model) => println!("{} definitions", model.definition_count()),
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
| `NotSketchUp` | the bytes do not begin with a SketchUp header. `verify` and `repack` also return it for a header over a body of neither container |
| `UnsupportedRelease` | the file or the target is of a release or form the library does not handle: a stream file of the 8-bit string form that the grammar refuses, a file `verify` or `repack` refuses by its release, a header whose version names no release over a body of neither container, a string given to `str::parse::<Release>` that is not one of the 21 names |
| `Truncated` | the data ends before a field or structure is complete, or a stored count or string length reaches past the end of the file. A file cut short and a file with a damaged count both give this kind |
| `Damaged` | the data is there and cannot be read: a malformed header, a header of a known release over a body of neither container, an archive without `model.dat`, a ZIP, CRC-32 or DEFLATE failure. `Document::verify` returns it for a document that reads and does not reproduce the given bytes |
| `Limit` | a length or count exceeds what the format can store; a read passed the work or memory limit of its `ReadOptions`, which the message names; a write would repeat more than 256 MiB of shared values; or the check before a write stopped at the work limit ("Hostile input") |
| `InvalidModel` | the model cannot be written: an index out of range, a face ring that names two vertices with no edge between them, a character the release's string form cannot hold; or a checked write of a model that holds something the target's SketchUp does not open ("Write a model") |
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
are never silent: they land in `model.diagnostics()`. On an archive-container file a damaged entity container, material
or settings section is skipped and recorded as `Diagnostic::Skipped`
(geometry before the damage survives). A record the reader does not
know is never dropped in silence. One at file level, which is where a
newer release's additions would appear, is carried and written back
with no diagnostic: a child of the top record of `model.dat` or of
`meta/meta.dat`, a child of a settings section, or an archive entry
whose name fits no known pattern. Any other unknown record is a
`Skipped { class: "unknown … record 0x…" }`, and so is an entry in a
known folder that nothing in the file names. A face or an edge the
reader cannot build is a `Skipped` of class `face` or `edge`: a face
with no loop or with a loop of fewer than three uses that does not
close, a stream edge whose
ends do not resolve, an archive edge without both ends. A placement
record that does not read is one of class `face texture` or
`edge texture`, and a value the reader does not keep inside an edge's
placement or a face's second is one of class `undecoded placement`.
Each makes `read_in_part()` true.
`Diagnostic::NewerRevision::unknown_records` counts the carried and the
skipped records together. A write of a model with such a `Skipped`
adds an `UnreadRecords` note with their count. A `material.xml` that is not UTF-8, an attribute value
in it of a type the reader does not map, and a material preview whose
entry cannot be read are each a `Skipped` too, and `verify` flags such a
file. On a
stream-container file the diagnostics are resyncs, skipped records, filtered runs and
fallback decisions.

The byte-scan fallback can find vertices, edges or faces in an entity
list that neither the model root nor any definition owns. The reader
places them. A list stored outside any definition joins the model's own
entities. A list stored as a definition's gets a definition of its own
(`Component#1` and so on), placed once in the model at the origin with
no rotation or scale, unless a placement the fallback found already
names it. The position and the name are the reader's: the transform and
the name the file gave that geometry are lost. Where the only placements
that name such a definition are ones the read did not reach, the
definition can have no placement reachable from the model root.

A read that places geometry adds one
`Skipped { class: "geometry with no owner, placed by the reader" }`, whose
`at` is where the first of those lists starts and whose `bytes` is the
length of all of them together. It makes `read_in_part()` true, and the
`ReadInPart` note of a write says that the geometry is written where the
reader placed it. A byte-scan read that places nothing has no such
diagnostic: `ContinuousFallback` is the one diagnostic every byte-scan
read holds, and it does not make `read_in_part()` true. A model built in
code never has the `Skipped`, and one loaded from JSON has it only where
its read did.

Some records and fields have the same value in every file SketchUp was
seen to write, and the writers write that value as a constant. A file
that holds another value there is read whole and the value is kept: the
model carries it, and `Diagnostic::UnusualValue { class, at, count }`
names the constant, the first place it differs and how many values
differ. An `UnusualValue` does not make `Model::read_in_part()` true.
The attribute dictionaries of a layer color's material and a watermark
record's background byte that disagrees with its place in the list are
two such values: each is kept and reported this way.
A 2021+ file that gives two definitions the same id is reported this way
too, with the class `definition id used twice`. Each definition is read
with its own entities, every reference to the id means the first of
them, and a write gives each later one an id of its own.
Some constants are not kept: one that names another object, one that
follows from a value the model holds, the type and the texture flag of a
layer's textured material, a string that is not valid UTF-16, and the
differing values of two watermark records that are written as one.
Another value there is a `Skipped` whose `class` starts with `constant`,
counted in the `UnreadRecords` note of a write.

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

### Check a model against SketchUp

`Model::validate()` lists what a model holds that SketchUp refuses,
changes, or keeps although SketchUp would not create it. It changes
nothing and returns no error.

```rust,no_run
use skpwright::{Effect, Model, Release};

fn main() -> Result<(), skpwright::Error> {
    let model = Model::read("model.skp")?;
    for finding in model.validate() {
        // What SketchUp Make 2017 does with it in a release 2017 file.
        if finding.effect(Release::R2017) != Effect::Kept {
            println!("{:?} {:?}: {}", finding.kind, finding.subject, finding.message);
        }
    }
    Ok(())
}
```

A `Finding` has five public fields:

| field | |
|---|---|
| `kind` | a `FindingKind`, one per condition |
| `subject` | what holds it: `Subject::Owner(OwnerId)` for a definition, material, layer, style, scene, face, vertex, edge or curve; `Subject::Entity { within, id }` for anything else in an entity list; `Subject::Model` for a value of the model, such as its camera |
| `in_stream` | the `Effect` in a stream-container file: what SketchUp Make 2017 did with the condition in a release 2017 file |
| `in_archive` | the `Effect` in an archive-container file: what the SketchUp web app did with it in a file of the latest release |
| `message` | one sentence with the measure |

`Finding::effect(release)` picks `in_stream` or `in_archive` by the
release's container. Each effect was observed at one release of its
container; applying it to the container's other releases is an
extrapolation.

| `Effect` | SketchUp |
|---|---|
| `Kept` | opens the file, and its own save still holds the condition |
| `Altered` | opens the file and changes or drops what holds the condition |
| `Refused` | does not open the file, or crashes |
| `NotObserved` | was not shown a file with the condition |

The kinds, with the effect in a stream-container file and then in an
archive-container file:

| `FindingKind` | reported when | stream | archive |
|---|---|---|---|
| `NonPlanarFace` | a vertex lies more than 2e-3 in from the plane of the face's outer loop | `Altered` | `Altered` |
| `SelfCrossingLoop` | two edges of a loop cross | `Kept` | `Kept` |
| `HoleOutsideFace` | a hole vertex lies outside the outer loop, or a hole edge crosses it | `Kept` | `Kept` |
| `DuplicateFace` | a face has the outer-loop vertices of an earlier face | `Kept` | `Kept` |
| `ShortEdge` | an edge is shorter than 1.0056e-3 in | `Altered` | `Kept` |
| `ZeroLengthEdge` | an edge's two ends are one vertex | `Altered` | `Altered` |
| `CoincidentVertices` | two vertices of an entity list have bit-equal points | `Kept` | `Kept` |
| `FaceWithoutArea` | a loop bounds no area | `Altered` | `Kept` |
| `NormalDisagrees` | the stored normal leans more than 2e-3 in from the outer loop's across the face, or the outer loop is stored running against it | `Altered` | `Altered` |
| `OpenLoop` | the edge uses of a loop read from a file do not close | `NotObserved` | `NotObserved` |
| `NonFiniteValue` | a number is NaN or infinite | by value, below | |
| `SingularTransform` | an instance's transform has an axis of no length or a determinant near zero | `Kept` | `Kept` |
| | an image's transform is singular in the same way | `NotObserved` | `NotObserved` |
| `SelfPlacement` | a definition places itself | `Refused` | `Refused` |
| `NameCharacters` | the name of a definition, a layer or a material holds a character below U+0020 | `Kept` | `Kept` |
| | another name does | `NotObserved` | `NotObserved` |
| `DuplicateName` | two things of a kind have one name | by kind, below | |
| `TextureWithoutSize` | a texture's applied size is not above zero | `Kept` | `Altered` |
| `ZeroDirection` | a guide's direction is zero | `Altered` | `Altered` |
| | a section plane's normal is zero | `Kept` | `Kept` |
| `ArcOffChain` | an arc's start or end angle is more than 8e-4 rad from that of its chain's end | `Altered` | `Altered` |
| `ArcNotCircular` | an arc's axes are not square and equal in length | `Kept` | `Kept` |
| `ArcRadiusMismatch` | an arc's radius is not the length of its x axis | `NotObserved` | `Altered` |
| `Unwritable` | the model fails the check both writers make before they write | `Refused` | `Refused` |

| `NonFiniteValue` in | stream | archive |
|---|---|---|
| a vertex an edge uses | `Refused` | `Refused` |
| an instance's transform | `Altered` | `Altered` |
| a guide's point | `Altered` | `Altered` |
| the camera's eye | `Altered` | `Kept` |
| a texture's applied size | `Kept` | `Altered` |
| a dimension's or a text's point | `Kept` | `Kept` |
| anything else | `NotObserved` | `NotObserved` |

| `DuplicateName` of | stream | archive |
|---|---|---|
| definitions | `Altered` | `Altered` |
| materials | `Kept` | `Altered` |
| layers | `Altered` | `Kept` |
| anything else | `NotObserved` | `NotObserved` |

One case is not reported: a hole edge that leaves a concave outer loop
between two hole vertices that both lie on the loop. No vertex is
outside and no edge crosses, so `HoleOutsideFace` does not see it.

A kind that is `Kept` in both containers is still reported: the model
is unusual, and the caller may want to know. A measured kind reports
only past its threshold. Each threshold is the greatest value SketchUp
was seen to keep, in a probe or in a committed file it saved.
`FindingKind::ALL` lists the kinds and `describe()` gives each as a
plural phrase ("faces that are not planar").

Findings come in a fixed order: the model's own entity list, then each
definition's in the order of `definitions()`, then what belongs to no
entity list. A model that fails the check both writers make before
they write gives the single finding `Unwritable` with that check's
message, and nothing else is checked. A refusal a writer makes later,
while it writes, is not reported: definitions that place each other
through another definition, for one.

Every effect rests on a file SketchUp was given. The files, their
hashes and what each SketchUp did are in `probes/` and in
`docs/SKP_FORMAT.md` §17.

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
`Display` prints it. Match on `kind()`, not on the text. A `NoteKind`
says what was lost: `ReleaseLacks(Capability)` and
`ReleaseLacksFeature(Feature)` for content the release does not hold,
`SketchUpAlters(FindingKind)` for a condition SketchUp changes on
opening, `CarriedValueReplaced(CarriedFamily)` for values of the file
read that are not in the written file as read, and 57 kinds without a
payload, such as `ArcRadius`, `StyleSettings`, `ReadInPart` and
`UnreadRecords`. `count()` is the number of things lost where the
message gives one, and `subject()` the one material, layer, scene,
style or definition the note is about, where there is exactly one.
`NoteKind::ALL` and `CarriedFamily::ALL` list every kind and family,
`describe()` names each as a noun phrase, and both enums are
`#[non_exhaustive]`.

A write gives at most one `CarriedValueReplaced` note per family, with
the summed count. A write of a model whose read lost something
(`Model::read_in_part()`) adds one `ReadInPart` note that counts the
diagnostics behind it, and one `UnreadRecords` note that counts the
records and archive entries the reader did not know.

A saved style's `settings` share a type with the model's display
settings, and the writer does not write some of its fields to a saved
style: fog with its color, distances and background switch, the two
component fades and hides, the component axes, and the optional edge
type, text, dimensions, profiles-only and dashes switches. Set these
with `Model::set_rendering`. On a saved style they are not written, and a
write gives one `StyleSettings` note counting the styles that hold a
value there which is neither what a read gives nor that of
`RenderingOptions::sketchup_default()`. The note names the fields, and
the style when there is one.

`docs/UNDECODED.md` is the ledger of what a file can hold that
Skpwright carries or drops without understanding it, counted over the
corpus; `skpwright verify --undecoded <file>` prints the rows one file
contributes.

**A write is checked.** `Model::write`, `Model::to_bytes` and
`Document::from_model` run `validate` first and act on each finding's
effect for the target release:

- `Refused`: the write fails with `ErrorKind::InvalidModel` and the
  message "SketchUp does not open a file with this: " followed by the
  first such finding and, when there are more, their count. Nothing is
  written.
- `Altered`: the write succeeds and adds one note per kind, after the
  writer's own: "3 very short edges: SketchUp changes or drops these
  when it opens the file".
- `Kept` and `NotObserved` add nothing.

The check runs under the model's limits. Where it stops at the work
limit, its last finding is `Unchecked` and the write fails with
`ErrorKind::Limit` and the message "validation stopped at the work
limit of N units". Nothing is written.

`WriteOptions::unchecked()` writes without the check: no finding stops
the write and none adds a note. The writer still refuses what it
cannot write. Use it for a model that holds a refused condition on
purpose, or when you know more about the target SketchUp than the
probes show.
It does not lift the limit on repeated bytes ("Hostile input").

```rust,no_run
use skpwright::{Model, Release, WriteOptions};

fn main() -> Result<(), skpwright::Error> {
    let model = Model::read("model.skp")?;
    let options = WriteOptions::new().release(Release::R2017).unchecked();
    model.write("for-2017.skp", &options)?;
    Ok(())
}
```

`Model::to_json`, `Model::mesh_json`, `Document::to_bytes`,
`Document::write` and the `unstable` raw writes are not checked: a
`Document` writes the file it holds, and only `Document::from_model`
checks the model it is made from. `Model::mesh_json` is still held to the model's limits. The C ABI and the JavaScript
and Python packages write through the checked path and offer no
unchecked write.

No stable call writes "by content". Before 0.9.0 `Model::write(path)`
chose between the builds `{26.2.0}` and `{27.0.267}` by what the model
held; `Model::write(path, &WriteOptions::default())` writes
`{27.0.267}` for every model.

### Edit a file in place

```rust,no_run
use skpwright::{Document, Entities};

fn main() -> Result<(), skpwright::Error> {
    let bytes = std::fs::read("model.skp").expect("the file is read");
    let mut doc = Document::parse(&bytes)?;     // either container
    doc.verify(&bytes)?;                        // it reproduces the file
    assert_eq!(doc.to_bytes()?, bytes);

    // Ids come from the model the document decodes.
    let model = doc.model()?;
    if let Some(vertex) = model.vertices(Entities::Root).next() {
        let pid = model.vertex(vertex).expect("a listed handle resolves").persistent_id();
        doc.set_vertex(pid, [1.0, 2.0, 0.5])?;                 // meters
    }
    if let Some(id) = model.instances(Entities::Root).next() {
        let instance = model.instance(id).expect("a listed handle resolves");
        let mut transform = instance.transform();
        transform.0[9] += 12.0;                                // translation x, inches
        doc.set_transform(instance.persistent_id(), transform.0)?;
        doc.set_hidden(instance.persistent_id(), true)?;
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
`Release`, `Model` and `Document` become public. `unstable::raw` holds
the structure of a file as the readers give it and the writers take
it: `RawModel` and the structs it is made of, with public fields, mixed
units (meters and inches) and the file's own linkage by slot and
index. `Model` wraps one. Nothing behind the
feature is covered by the stability statement: any release, a patch
release included, can change or remove it. The command-line tool and
the project's own tests use it; the C ABI, the npm package and the
Python package are built without it.

```toml
[dependencies]
skpwright = { version = "0.11", features = ["unstable"] }
```

A program that depends on it should pin the exact version
(`version = "=0.11.0"`).

```text
skpwright::unstable
    ArchiveDocument, StreamDocument    the two documents inside Document, with every method
    ArchiveTarget, Revision, Build     write by content, at revision 17 or 18, or as one build
    Record, Body                       the record tree of an archive's model.dat
    header_info(bytes)                 version and GUID from the header alone
    records(bytes)                     every record of a file, as text
    inventory(bytes), is_8bit_form(bytes), mfc_strlen, Stall, Ctx
    geometry_runs(bytes), geometry_runs_with_diagnostics(bytes)
    raw::RawModel and its structs      the model as the file shapes it

Document::as_stream(), as_stream_mut(), as_archive(), as_archive_mut()
Model::from_raw(raw), as_raw(), into_raw()
RawModel::to_archive(target), to_archive_with(target, env), check_coherent(), scene()
Release::number(), version_string(), of_version(), grammar(), and the layout questions
```

```text
use skpwright::unstable::{ArchiveTarget, Revision};

// {26.2.0} at revision 17, or {27.0.267} at 18 when the model holds a
// feature first seen in SketchUp 2027 or was read at 18.
let (bytes, notes) = model.as_raw().to_archive(ArchiveTarget::ByContent)?;
// Exactly revision 17, dropping what only 18 holds, with notes.
let (bytes, notes) = model.as_raw().to_archive(ArchiveTarget::Revision(Revision::R17))?;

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

`Model::from_raw` accepts any `RawModel`, coherent or not. A reference
that resolves to nothing reads as none (a material) or as the default
layer; geometry that no definition names is not reachable through
handles and is written as it stands. `RawModel::check_coherent` says
whether every index, slot and id in a raw model names something.
`RawModel::scene()` builds its tree from file offsets, so it answers
for a model as read and not for one built or changed in code; `walk`
answers for both.

In `unstable::raw`, `MeshFace::textures` is a boxed slice of
`FaceTexture`, empty for a face with no placement; it replaces
`MeshFace::texture`. `RawModel::edge_textures` maps an `Owner::Edge` to
the edge's placements, and `Owner` is `Ord`.

### What a write keeps

`Model::write` keeps a value the writers would write as a constant: the
undecoded records of `docs/SKP_FORMAT.md` §16.16 and the stream fields
like them, which hold the same value in every corpus file. A file with
another value in one of them keeps it through a write to the container
it was read from, while the owner of the value is as read. A write to
the other container, or after the owner changed, writes the constant and
adds a `CarriedValueReplaced(CarriedFamily::Constant)` note with the
count. Some constants are not kept, and the reader reports each
(Diagnostics, above). `docs/UNDECODED.md` lists each constant and each
value carried or dropped without being understood, counted over the
corpus.

One value has no place in the other container: a stream-container
definition's point (`DefinitionRef::point`, `DefinitionMut::set_point`),
for which the archive container has no record. The write notes a point
that is not zero. A `Document` edit keeps everything.

A model read from a file also carries values the public
model has no field for: previews of materials and layers, the option
sets a file holds and their order, the values a build's saves differ in
(meta `0x70`, the items of a style document, a face's undecoded flag
bit), a loop's stored edge uses where its corners do not give them,
edges a stream file stores without ends or outside every list, a stream
camera's up vector as stored, a few bytes of the cameras and display
settings, the stored
bytes of each dictionary's nested dictionaries, the order of each
container's entities, the persistent ids of materials, layers, styles,
scenes and the other objects that have one, and the records and archive
entries of an archive-container file that the reader does not know.
They sit in hidden fields that no getter returns; the JSON document
holds them as its opaque `carried` section. A write puts each one back while the object
it belongs to keeps its name, its place in its list and its content, and
writes the release's default once that object is edited, renamed, moved
or removed. A value that is not written as read, because its owner
changed or the target has no place for it, is counted in a
`CarriedValueReplaced` note of its family. A model built in code
carries nothing, so its writes hold the writer's defaults and give no
such note
(`docs/WRITING.md`, "Values carried from a read file").

A write renders no image. The model's thumbnail and preview, and the
thumbnails of definitions and scenes, are the images the file held or
the caller set, and a write keeps a stored one while the image itself
is as read. After an edit of the geometry the written file still shows
the old picture until SketchUp saves it again; `set_thumbnail` and
`set_preview` replace the model's two. A model with neither is written
with a flat placeholder.

A model read from a file of 2021 to 2027 and written at that file's
release keeps what saves of one build differ in: meta `0x70`, the
option sets the file held and their order, the items of each style
document while the style is as read, and bit `0x40` of each face that
had it. A new face is written with the bit clear. The desktop builds of
2026 are known to the build table and are written only for a model
read from a file of that build; `Release::R2026` otherwise writes the
web app's build, as before.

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

`Dictionary::new(name)` makes an empty dictionary; assign its
`entries` and `children` afterwards. `Dictionary` is
`#[non_exhaustive]`, like every value struct.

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

`Model::selected_scene()` is written as it stands: `None` selects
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
- the option sets of a stream file written to another release or to the
  archive container: the `Print.*` pairs of `NamedOptions` and an
  `AxisOptions` set stay at the release they were read from, and one
  note counts the sets;
- texture placements written to a stream release without attribute
  containers, counted over faces and edges;
- a model thumbnail or preview that is a JPEG, written to a release
  other than 2025 and other than the one it was read from;
- a section hatch color that differs from `section_fill_color`, which
  is the value written;
- a scene's own default section fill style, which no file holds;
- a named style's default section fill style written to the archive
  container, where a named style holds it off;
- a camera's up vector that is not finite, which both writers replace;
- an arc's radius that is not the length of its x axis, written to the
  stream container, which stores none;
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
each object. `attributes(owner)` returns the attribute dictionaries of
the model or of one of its objects, each `Dictionary` a name, typed
`Value` entries and its nested dictionaries in `children`. A
material's dictionaries live in its `material.xml` in the archive
container, which has no form for `Dictionary::flag` and does not hold
it. Every drawing element (text, dimension, guide, guide point,
section plane, edge) has its layer, material and hidden flag, and
every one, faces and placed images included, says whether it casts and
receives shadows. An instance has its GUID and lock, a definition its
thumbnail and the camera that rendered it, a scene its thumbnail and
matched photo, a style its strokes and the items its settings do not
name, a font its model height, and the model its thumbnail, preview,
classifications, active layer, current material and selected scene.

## The JSON document

`Model::to_json` prints a model as one JSON object and `Model::from_json`
loads it back as the same model. A file read, printed, loaded and
written gives the bytes and the notes that the file read and written
gives. The test suite holds that for every corpus file: at the file's
own release, at 2017 and at 2027.

```rust,no_run
use skpwright::{Error, Model, Release, WriteOptions};

fn main() -> Result<(), Error> {
    let model = Model::read("house.skp")?;
    let text = model.to_json();

    let loaded = Model::from_json(&text)?;
    for note in &loaded.notes {
        eprintln!("{}", note.message());
    }
    let options = WriteOptions::new().release(Release::R2017);
    loaded.model.write("house-2017.skp", &options)?;
    Ok(())
}
```

| call | |
|---|---|
| `Model::to_json()` | the document as a `String`: the model's state as it stands. No file is written to make it |
| `Model::to_json_with(&JsonOptions)` | the same with parts left out. `JsonOptions` has `binary` and `carried`, both `true` by default |
| `Model::from_json(text)` | a `Loaded`, read within the default limits |
| `Model::from_json_with(text, &ReadOptions)` | the same within the limits given; past one it fails with `ErrorKind::Limit` |
| `Loaded::model`, `Loaded::notes` | the model, and what the load ignored |
| `Loaded::handle(label)` | the handle text of the entity made for a label of the document |

The document is in inches, like the API, and every number is printed so
that it reads back as the same `f64`. Images and thumbnails are inside
it as base64, so a document can be several times the size of its file.
The schema is
[`api/skpwright.schema.json`](../api/skpwright.schema.json) (JSON
Schema, draft 2020-12). The npm package, the wheel and the C archive
each carry a copy, and the test suite holds every corpus file's
document to it.

A model loaded from JSON has no file behind it: it counts as changed,
like a model built in code.

### What the document holds

| key | holds |
|---|---|
| `skpwright` | `{"schema": 1}`. Any other number is refused |
| `source` | what the model knows of the file it was read from: `container`, `version`, `revision`, `save_history`, `diagnostics`, `is_cut_short`. Absent for a model built in code |
| `model` | the model-wide values: `guid`, `thumbnail`, `preview`, `camera`, `rendering`, `shadows`, `units`, `axes`, `animation`, `options`, the active layer and style, the current material, the text and dimension defaults |
| `materials`, `layers`, `layer_folders`, `definitions`, `scenes`, `styles`, `fonts`, `watermarks`, `classifications`, `hatch_patterns`, `environments`, `snaps`, `procedures` | one array per kind, in stored order |
| `guides`, `texts`, `dimensions`, `radial_dimensions` | the same; each element names its entity list in `within` |
| `geometry` | one element per entity list: `within`, then `vertices`, `edges`, `faces`, `curves`, `polylines`, `guide_points`, `section_planes`, `instances`, `images` |
| `links`, `instance_rows` | the numbers a file uses to tie a face to its material or a placement to its definition |
| `attributes` | the attribute dictionaries, as one list of `{"owner", "dictionaries"}` in stored order |
| `carried` | the values of the file that no key shows, as one opaque string |

A key is named as the getter that returns its value: a face has
`outer`, `holes`, `normal`, `front_material`, `back_material`, `layer`,
`hidden` and `textures`, as `FaceRef` does. A stored value with no
getter has a key in the same style, and a field nobody has decoded sits
in its element's `undecoded` object. Nothing that can be worked out is
written: no count, no bound, no reverse link. A key whose value is the
default is left out.

Values have one shape each, in the document and in every package:

- A number that is not finite is the string `"NaN"`, `"Infinity"` or
  `"-Infinity"`; a NaN with unusual bits is `"NaN:<hex>"`.
- A 64-bit integer is a decimal string.
- An enum without a payload is its name in snake case
  (`"component"`). One with a payload is an object with `type` and the
  payload's fields, or `value` for an unnamed field.
- A struct is an object with one key per field. A `Color` is
  `{"r", "g", "b", "a"}`.
- Bytes are a base64 string.
- A dictionary's entries are an array of `{"key", "value"}`, and a
  value is `{"type": "int", "value": 3}`. A list inside a list is a bare
  array.

### Labels and references

Every element whose kind has a handle has an `"id"`, a label that is
unique in the document. One element refers to another by its label:

```json
{"id": "face:root/0", "outer": ["vertex:root/0", "vertex:root/1", "vertex:root/2"],
 "front_material": "material:3", "layer": "layer:1"}
```

`to_json` uses the handle's text as the label (`material:3`,
`edge:root/12`, `face:4/3`). A document written by hand can use any
string. A loaded model gives its entities new handles, numbered in
document order, and `Loaded::handle` gives the handle made for a label.
For a document printed from a model as read, each handle is its label.

`within` is `"root"` for the model's own entity list, or a definition's
label. A missing `layer` is the default layer.

A reference that names nothing, which a file can hold, is
`{"raw": <number>}` with the stored number. `to_json` writes it only
where a label would not read back as the same number.

### Write a document by hand

A missing key takes the value that `Model::new` or the kind's `add_*`
call gives. An element needs its `id` and the arguments of that call:

```json
{
  "skpwright": {"schema": 1},
  "materials": [
    {"id": "red", "name": "Red", "color": {"r": 200, "g": 30, "b": 30, "a": 255}}
  ],
  "layers": [{"id": "walls", "name": "Walls"}],
  "geometry": [
    {
      "within": "root",
      "vertices": [
        {"id": "a", "point": [0, 0, 0]},
        {"id": "b", "point": [39.37007874015748, 0, 0]},
        {"id": "c", "point": [39.37007874015748, 39.37007874015748, 0]},
        {"id": "d", "point": [0, 39.37007874015748, 0]}
      ],
      "edges": [
        {"id": "ab", "ends": ["a", "b"]},
        {"id": "bc", "ends": ["b", "c"]},
        {"id": "cd", "ends": ["c", "d"]},
        {"id": "da", "ends": ["d", "a"]}
      ],
      "faces": [
        {"id": "floor", "outer": ["a", "b", "c", "d"], "holes": [],
         "front_material": "red", "layer": "walls"}
      ]
    }
  ]
}
```

`skpwright build` writes that as a file with one square face, and
`skpwright validate` finds nothing in it.

The loader restores what the document holds and applies none of the
rules of the `add_*` calls:

- It makes no edge for a face. Edges are elements of their own.
- It does not weld points, make a name unique or refuse a definition
  placed in itself. `Model::validate` reports such content and a
  checked write refuses what SketchUp refuses, as for a file.
- A missing `persistent_id` is the next free number, given in document
  order.
- Without `links`, the document's layers come after the default layer,
  as after `add_layer`, so the first one listed is `layer:1`.
- Without `geometry`, each definition gets an empty entity list.
- A default covers an element's own keys. A procedure listed without
  `model.procedure_kinds` loads without the kind that `add_procedure`
  would add.

### What a load refuses

A load fails with `ErrorKind::InvalidInput` and a message that starts
with the place, as `/materials/0: the key "name" is missing`. It
refuses:

- text that is not JSON, or JSON nested more than 128 levels deep;
- a schema number other than 1;
- a key the schema does not have at that place;
- a value of the wrong type;
- a label given twice, and a reference to a label no element has;
- a label of the wrong kind where the file stores one kind only: a
  `geometry` element's `active_section_plane` names a section plane of
  that element, or is `{"raw": <number>}`;
- a byte value that was left out (`binary: false`).

It checks nothing else.

### Lengths

A file stores lengths in inches, and the model also holds each in
meters. Where the two do not convert into each other bit for bit, the
element has a `stored` object that holds the exact pair beside the key:

```json
{"point": [12.5, 0, 0], "stored": {"point": {"meters": [0.3175, 0, 0]}}}
```

Edit the key and the `stored` entry for it is dropped on load. The fog
distances of the rendering settings are `fog_start_m` and `fog_end_m`,
in meters, as the Rust fields are.

### The carried section

A model read from a file carries values that the public model has no
field for ("What a write keeps"). `to_json` prints them as the string
`carried`, and `from_json` restores them, so a write of the loaded
model keeps what a write of the read model keeps.

- The section cannot be read or edited by hand.
- It belongs to the version of the library that wrote it. Another
  version may ignore it.
- It belongs to the document's elements as written. Adding, removing,
  moving or relabelling an element makes the load ignore the whole
  section. Changing a value does not: the write then replaces what
  that one owner carried and says so in a `CarriedValueReplaced` note.
- A section that is ignored, for any of these reasons or because it is
  damaged, gives one note of kind `NoteKind::CarriedSectionIgnored` in
  `Loaded::notes`, and the model loads as one built in code would.
- `carried: false` leaves the section out.

### Leave the bytes out

With `binary: false`, every byte value is `{"omitted": <length>}`, the
carried section included. That document is for reading and comparing:
`from_json` refuses it at the first omitted value.

### The option sets

`model.options` holds the option sets: one `{"key", "value"}` per
integer, double or boolean entry, the value's `type` one of `int`,
`f64` and `bool`, in stored order. It holds no dictionary entry; those
are under `attributes`. `corpus/2017/box.skp` lists 14 entries.

Both readers build the list by one rule, with no limit on a number's
size. A stream file and its archive-container twin list the same entries
with three differences. The order is each container's own. SketchUp's
conversion adds `AreaUnit`, `VolumeUnit`, `AreaPrecision` and
`VolumePrecision`. It also stores the engineering length format
(`LengthFormat` 2) as decimal feet (`LengthFormat` 0, `LengthUnit` 1).
A stream file the grammar does not read whole is the exception: it is
scanned for entries, and its list holds dictionary entries as well,
numbers of magnitude 1e6 or more left out.

### The mesh JSON

`Model::mesh_json` is a second, write-only text for renderers, in
meters: per-run vertices, edges, faces as index rings with per-side
material slots and UV transforms, plus a `scene` array of leaves (run
index, row-major 4×4 world matrix and the inherited material slot) for
world-space assembly in any language. It returns an error past the
model's limits. Nothing loads it.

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
| `skpwright convert [--to <release>] [--force] [--dry-run] [--unchecked] <in> [<out>]` | the file as release 2027, the latest, unless `--to` names another: `3` … `8` or a year `2013` … `2027`; no other name is accepted. For a file that SketchUp 2017 opens, name `2017`. A year from 2021 to 2027 writes the file one build of that year saves; `<out>` defaults to `<name>-<release>.skp` beside the input (`<name>-5.skp` for release 5, `<name>-2013.skp` for 2013); the notes of what the release cannot hold go to stderr; `--dry-run` (`-n`) converts in memory, prints the output's name and then the notes, and writes nothing |
| `skpwright convert [--to <release>] [--force] [--dry-run] [--unchecked] <dir> [<outdir>]` | every `.skp` file under `<dir>`, each at the same relative path under `<outdir>`, which defaults to `<dir>-<release>` beside `<dir>`; the rules follow the tables |
| `skpwright model <file>` | human-readable summary: definitions, geometry, materials, layers, settings, diagnostics |
| `skpwright id <file>` | version and model GUID; for an archive-container or unrecognized file the container; the release and whether it is read and written |
| `skpwright json [--no-binary] [--no-carried] <file>` | the JSON document of the model on stdout ("The JSON document"). `--no-binary` prints each byte value as its length and `--no-carried` leaves the carried section out; a document printed with `--no-binary` does not load |
| `skpwright build [--to <release>] [--force] <in.json> <out.skp>` | the file of a JSON document, as release 2027 unless `--to` names another. The options come before the two files. `--force` (`-f`) replaces `<out.skp>`. A document that does not load fails with the place in it, such as `/materials/0/color`, and nothing is written; the notes of the load and of the write go to stderr |
| `skpwright mesh <file>` | concrete meshes + the composed scene as JSON on stdout |
| `skpwright validate <file>` | what SketchUp refuses or changes in the model: one line per finding, tab-separated (the kind, what holds it, `stream=<effect>`, `archive=<effect>`, the message), then `<n> findings` |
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

`convert` checks the model before it writes, as a checked write does
("Write a model"). A file that holds something the target's SketchUp
does not open is not written and fails with "SketchUp does not open a
file with this"; in a directory run it counts as one failed file. What
SketchUp changes is printed with the notes. `--unchecked` writes
without the check, in file mode, directory mode and under `--dry-run`.
`copy` copies bytes and checks nothing.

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
| 3 | `validate` found a finding that is `Altered` or `Refused` in either container |

The commands are the `skpwright_cli` library's (`skpwright_cli::run`),
which the binary calls with its arguments. That library exists for the
binary and its tests and is not a supported API.

The tool has no command for the in-place edits `Document` offers (move
a vertex, hide an edge, recolor a material); a program uses the library
for those.

## The API in C, JavaScript and Python

The C library and the two packages have every call of the stable Rust
API. Their functions, declarations and comments are generated from one
table of that API, [`api/surface.json`](../api/surface.json), so a call
has the same arguments in each. A value crosses as follows:

| Rust | C | JavaScript | Python |
|---|---|---|---|
| number, `bool` | the C type | `number`, `boolean` | `int`, `float`, `bool` |
| `u64`, `i64` | the C type | `bigint` out; `bigint` or `number` in | `int` |
| string | `const char *` in; `char *` out, freed with `skpwright_string_free` | `string` | `str` |
| bytes | pointer and length in; out freed with `skpwright_buffer_free` | `Uint8Array` | `bytes` |
| `[f64; 3]`, `Transform` | doubles in a row | array | tuple |
| handle | a struct per kind | its text | its text |
| `Entities`, `EntityId`, `OwnerId` | their text | their text | their text |
| enum without a payload | a C enum with fixed numbers | the name in snake case | the name in snake case |
| `Release` | its name, `"2017"` | its name | its name |
| struct, enum with a payload, view such as `Loop` | JSON text | object | `dict` |
| `Option<T>` | `NULL`, or a flag `out_present` | `undefined` | `None` |
| list of numbers, handles or strings | pointer and count; out freed with `skpwright_list_free` | array | `list` |
| tuple | several `out` parameters | array | tuple |
| enumeration such as `faces(within)` | a list of handles | array of entity objects | list of entity objects |
| `walk(limit)` | JSON text of `{visits, truncated}` | the object | the `dict` |
| `uv_map(..).apply(point)` | `uv_at` | `uvAt` | `uv_at` |
| function or constant of a value type | `skpwright_<type>_<function>` | member of an object named as the type | function of a submodule named as the type |
| `WriteOptions`, `ReadOptions`, `JsonOptions` | JSON text, or `NULL` | object | `dict` |
| path | `const char *` | not offered | `str` or `os.PathLike` |

The JSON text, the objects and the dicts all have the shape the value
has in the JSON document.

These parts of the Rust API are left out:

- `Document`, `repack` and `repack_with`, the byte level.
- `UvMap`, with `Model::uv_map` and `Model::uv_map_sized`: `uv_at`
  applies the map, and takes the size as an optional argument.
- The getters of `ReadOptions` for its two limits: the options are a
  plain value with the keys `work` and `memory`.
- `Model::read` and `Model::write` in JavaScript, which has no paths.
- The `unstable` module.

Each package also keeps the calls it had before, unchanged.

## The C ABI

`skpwright-capi` builds `libskpwright` as both a static and a dynamic
library with the header
[`crates/skpwright-capi/include/skpwright.h`](../crates/skpwright-capi/include/skpwright.h).
The functions of the first versions read a file and write it for
another release:

```c
#include <stdio.h>
#include "skpwright.h"

skpwright_model *m = skpwright_open("model.skp");     /* or skpwright_parse(buf, len) */
if (!m) {
    fprintf(stderr, "%s\n", skpwright_last_error());
    return 1;
}
const char *from = skpwright_source(m);               /* "2017"; NULL if it names no release */
const char *json = skpwright_model_json(m);           /* the JSON document; owned by m */
const char *mesh = skpwright_mesh_json(m);            /* meshes + composed scene; NULL past a limit */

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
| `skpwright_model_json(m)` | the JSON document ("The JSON document") |
| `skpwright_mesh_json(m)` | the mesh JSON ("The JSON document"); `NULL` with `skpwright_last_error()` set when the scene passes a limit, and a later call tries again |
| `skpwright_write_target(m, path, target)` | a file for the release `target` names: `"3"` … `"8"`, `"2013"` … `"2027"`, and no other name |
| `skpwright_write_release(m, path, release)` | the same, with the release as a number: `3` … `8` or `2013` … `2027` |
| `skpwright_write_buffer(m, target, &out, &len)` | the same bytes in memory; free them with `skpwright_buffer_free(out, len)` |
| `skpwright_write(m, path)` | a release 2027 file, the default target, the same as `skpwright_write_target(m, path, "2027")` |
| `skpwright_last_notes(m)` | the notes of the last successful write through `m`, one per line |
| `skpwright_last_error()` | the message of the calling thread's most recent failed call |
| `skpwright_version()` | the library's version |
| `skpwright_definition_count(m)`, `skpwright_geometry_run_count(m)` | counts |
| `skpwright_free(m)` | release the handle |

The C ABI reads with the default limits ("Hostile input"). A read past one returns `NULL` from `skpwright_open` and
`skpwright_parse`; a write refused by one returns 2. In both cases
`skpwright_last_error()` gives the message.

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

The JSON strings are owned by the handle. Each is valid until the next
call that changes the model or frees it. The notes are valid until the
next successful write through the handle. The error message is valid until the thread's next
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

### Read, build and change a model

`skpwright.h` includes `skpwright_api.h`, which is generated from the
Rust API. Every stable call that reads, builds or changes a model has a
function there: `skpwright_model_<method>` for a method of `Model`,
`skpwright_<kind>_<method>` for a method of an entity, taking the model
and the entity's handle, and `skpwright_<type>_<function>` for the
functions of a value type. The comment on each is the first paragraph
of the Rust documentation.

```c
#include <stdio.h>
#include "skpwright.h"

int main(void) {
    skpwright_model *m = NULL;
    if (skpwright_model_read("house.skp", &m) != 0) {
        fprintf(stderr, "%d: %s\n", skpwright_last_error_kind(), skpwright_last_error());
        return 1;
    }

    skpwright_layer_id_t *layers = NULL;
    size_t count = 0;
    skpwright_model_layers(m, &layers, &count);
    for (size_t i = 0; i < count; i++) {
        char *name = NULL;
        skpwright_layer_name(m, layers[i], &name);
        puts(name);
        skpwright_string_free(name);
    }
    skpwright_list_free(layers);

    skpwright_material_id_t red;
    skpwright_model_add_material(m, "Red", "{\"r\":200,\"g\":30,\"b\":30,\"a\":255}", &red);

    const double square[] = {0, 0, 0,  40, 0, 0,  40, 40, 0,  0, 40, 0};
    skpwright_face_id_t face;
    skpwright_model_add_face(m, "root", square, 4, NULL, NULL, 0, &face);
    skpwright_face_set_front_material(m, face, &red);

    char *notes = NULL;
    if (skpwright_model_write(m, "house-2017.skp", "{\"release\":\"2017\"}", &notes) != 0) {
        fprintf(stderr, "%s\n", skpwright_last_error());
    }
    skpwright_string_free(notes);
    skpwright_free(m);
    return 0;
}
```

These functions share one set of rules, which the head of the header
also states:

- **Results.** A function returns 0, or 100 plus the number of a
  `skpwright_error_kind_t`. `skpwright_last_error()` has the message and
  `skpwright_last_error_kind()` the number. What a call gives goes
  through its last parameters, named `out`. They are set to zero or
  `NULL` before anything else, so after a failure there is nothing to
  free. Pass `NULL` for an `out` that is not wanted.
- **Handles.** A handle is a struct of numbers passed by value:
  `{n}`, or `{within, n}` for a kind that lives in an entity list,
  where `within` is the definition's number or `SKPWRIGHT_ROOT`. A call
  on a handle whose entity is gone fails with
  `SKPWRIGHT_ERROR_KIND_NO_SUCH_ENTITY`. `skpwright_id_format` and
  `skpwright_id_parse` turn a handle into its text (`"edge:4/3"`,
  `"material:7"`) and back.
- **Containers and owners** are text: `"root"` or `"definition:4"` for
  an entity list, `"model"`, `"scene_rendering:3"` or a handle's text
  for an owner of attributes.
- **Memory.** Free a string with `skpwright_string_free`, bytes with
  `skpwright_buffer_free`, and a list with `skpwright_list_free`, which
  frees the strings of a list of strings too. A string passed in stays
  the caller's.
- **Structured values** such as a color, a camera or a list of
  dictionaries are JSON text in the shape they have in the JSON
  document. An argument holds every key of its type, and an unknown
  key is refused. Options are the same text with each key optional, or
  `NULL` for the defaults: `{"release":"2017","unchecked":true}` for a write,
  `{"work":"1000000","memory":"268435456"}` for a read. A release is
  its name, `"8"` or `"2017"`.
- **Optional values.** `NULL` stands for an absent pointer. A value
  that is no pointer comes back with a flag beside it, `out_present`.
- **Coordinates** are doubles in a row, three to a point, with the
  number of points beside them. The holes of a face are all their
  points in one array, with an array of the length of each. A transform
  is 13 doubles and a matrix 16, row by row.
- **Enums** are C enums named `skpwright_<name>_t`.

`skpwright_model_from_json` gives the model, the notes of the load as
JSON text and the labels as a JSON object of label to handle text.
`skpwright_model_to_json_with` takes `{"binary":false}` and
`{"carried":false}`. `skpwright_model_to_bytes` and
`skpwright_model_write` take the write options and give typed notes as
JSON text; without `"env"` they use the clock and a fresh seed, and
`{"env":{"unix_time":0,"seed":"0"}}` makes the bytes repeatable.
`skpwright_model_write` replaces a file that exists.

The functions of the first table keep their own conventions: they
return a pointer or 0 to 3, and the strings they return belong to the
handle.

All decoding and encoding lives in the Rust core; the C layer is a
binding only. `Document`'s in-place edits, `repack`, a byte-for-byte
copy and `UvMap` have no C function: `skpwright_model_uv_at` gives the
texture coordinates of a point, for `uv_map` and `uv_map_sized` alike.

## JavaScript

The npm package `skpwright` is the library compiled to WebAssembly. It
needs Node 22 or later, or a browser, and has no dependencies. It is a
library and does not install the command-line tool.

```js
import { readFileSync, writeFileSync } from "node:fs";
import { Model, open } from "skpwright";

const model = open(readFileSync("house.skp"));
for (const layer of model.layers()) console.log(layer.id(), layer.name());

const red = model.addMaterial("Red", { r: 200, g: 30, b: 30, a: 255 });
const face = model.addFace("root", [[0, 0, 0], [40, 0, 0], [40, 40, 0], [0, 40, 0]], []);
model.face(face).setFrontMaterial(red);

const { bytes, notes } = model.toBytes({ release: "2017" });
writeFileSync("house-2017.skp", bytes);

const { model: again, labels } = Model.fromJson(model.toJson());
model.free();
```

The package has every call of the Rust API under the same name in
camel case, and its declarations (`types/skpwright.d.ts`) are generated
from the Rust API with the first paragraph of each call's
documentation.

- **The model.** `new Model()` is `Model::new`, `open(bytes)` and
  `Model.parse(bytes)` read a file, and `Model.fromJson(text)` loads a
  JSON document. Each takes `ReadOptions` as an optional last argument.
- **Entities.** Each kind has a class named as the kind: `Material`,
  `Layer`, `Face`. `model.material(id)` returns one, or `undefined`,
  and `model.materials()` returns them all. An entity object has the
  getters and the setters of that kind as methods, and `id()`. A method
  of an object whose entity was removed throws with kind
  `no_such_entity`.
- **Handles** are their text: `"material:7"`, `"edge:root/12"`,
  `"face:4/3"`. An entity list is `"root"` or `"definition:4"`.
- **Values.** A struct is a plain object in the shape of the JSON
  document, with snake_case keys: `{ r, g, b, a }`,
  `{ release: "2017", env: { unix_time: 0, seed: 0n } }`. An argument
  holds every key of its type, the keys of the options apart, and an
  unknown key throws. Bytes are a
  `Uint8Array`. Inside an object a 64-bit integer comes back as a
  decimal string and is taken as a string, a `bigint` or a whole
  number; a number that is not finite comes back as its name. A point
  is an array of three numbers.
- **Value types.** The functions and constants of a value type are
  members of an object named as the type: `Transform.translation(v)`,
  `Release.latest()`, `WriteEnvironment.system()`. A constant is a
  function, and a method of a value takes the value first:
  `Release.name("2017")`.
- **Errors.** A call that fails throws a `SkpwrightError`, an `Error`
  with `kind`: `"invalid_input"`, `"no_such_entity"`, `"limit"` and the
  other names of `ErrorKind` in snake case.

| | |
|---|---|
| `model.toBytes(options?)` | `{ bytes, notes }`: the file and typed notes. `options` is `{ release, env, unchecked }`, each optional; the release defaults to 2027 |
| `model.toJson()`, `model.toJsonBytes()` | the JSON document as a string, or as a `Uint8Array` of its UTF-8 text |
| `model.toJsonWith({ binary, carried })` | the document with parts left out |
| `Model.fromJson(text, options?)` | `{ model, notes, labels }`; `text` is a string or a `Uint8Array`, and `labels` maps each label of the document to the handle made for it |
| `model.validate()` | the findings |
| `model.uvAt(face, side, material, point, size?)` | the texture coordinates of a point on a face; it stands for `uv_map` and `uv_map_sized` |
| `model.storedThumbnail()` | the Rust `thumbnail`: the stored thumbnail alone |
| `model.free()` | release the model's memory now. Every later call on it and on its entity objects throws with kind `invalid_input`. Without it the memory is released when the garbage collector finalizes the object |

A JavaScript string holds about 512 million characters. A larger
document needs `toJsonBytes` and a `Uint8Array` given to `fromJson`.

Without `env`, `toBytes` takes the save time from the host's clock and
the seed from `crypto.getRandomValues`. The package has no call that
takes a path: `Model.read` and `Model.write` are left out. `Document`,
`repack` and `UvMap` are not in the package.

The calls the package had before are unchanged:

| | |
|---|---|
| `version()` | the package version |
| `targets()` | the name of every release a file can be written for, oldest first |
| `inspect(bytes)` | a `FileInfo`, without building a model |
| `model.info` | the `FileInfo` of the file it was read from, with `null` in each place for a model that was not read from a file |
| `model.defaultTarget()` | `"2027"`, the default target, whatever the file |
| `model.convert(target, env?)` | `{ bytes, notes, target }`: the file for that release, what it could not hold as strings, and the target's name |
| `model.meshJson()` | the mesh JSON, as a string; throws when the scene passes a limit or the text is longer than the engine's longest string |
| `model.thumbnail()` | the file's thumbnail, or its preview image when it has none, as stored; `undefined` when it has neither |

A `FileInfo` is `{ container, target, version, revision }`. `container`
is `"stream"` or `"archive"`. `target` is the release the file names
itself as, or `null`. `revision` is the model revision of an
archive-container file and `null` for a stream file. `FileInfo` and the
result of `convert` are plain objects and pass through `postMessage`.

The package reads with the default limits ("Hostile input"), 8 GiB of
memory in WebAssembly. A read or a write past one
throws an `Error` with the library's message. Two failures are not the
library's. A file near the 4 GiB a WebAssembly instance can address can
end the instance with a `WebAssembly.RuntimeError`; make a new instance
after one. And `meshJson` of a large scene can pass the engine's longest
string, about 512 MB of text in V8, which throws and leaves the instance
usable.

A target name is one of `targets()`. `convert` takes an optional
`{ unixTime, seed }`: the save time in whole seconds, which must fit an
unsigned 32-bit integer, and a `bigint` seed. With both given, the same
model and target write the same bytes.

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
`bundler`. `skpwright/skpwright.schema.json` is the schema of the JSON
document.

## Python

The Python package `skpwright` is the library as a native module, for
Python 3.10 and later. One wheel per platform serves every supported
Python version. It is a library and does not install the command-line
tool.

```python
import skpwright
from skpwright import Model

model = skpwright.open("house.skp")
for layer in model.layers():
    print(layer.id(), layer.name())

red = model.add_material("Red", {"r": 200, "g": 30, "b": 30, "a": 255})
face = model.add_face("root", [(0, 0, 0), (40, 0, 0), (40, 40, 0), (0, 40, 0)], [])
model.face(face).set_front_material(red)

notes = model.write("house-2024.skp", {"release": "2024"})

loaded = Model.from_json(model.to_json())
again, labels = loaded["model"], loaded["labels"]
```

The package has every call of the Rust API under the same name, and
its stubs (`__init__.pyi`, with `py.typed`) are generated from the Rust
API with the first paragraph of each call's documentation.

- **The model.** `Model()` is `Model::new`. `skpwright.open(source)`
  reads a file from a path or from `bytes`, `Model.read(path)` and
  `Model.parse(data)` do one each, and `Model.from_json(text)` loads a
  JSON document. Each takes read options as an optional last argument.
- **Entities.** Each kind has a class named as the kind: `Material`,
  `Layer`, `Face`. `model.material(id)` returns one, or `None`, and
  `model.materials()` returns them all. An entity object has the
  getters and the setters of that kind as methods, and `id()`. Two
  objects for one entity of one model are equal and hash alike. A
  method of an object whose entity was removed raises with kind
  `no_such_entity`.
- **Handles** are their text: `"material:7"`, `"edge:root/12"`,
  `"face:4/3"`. An entity list is `"root"` or `"definition:4"`.
- **Values.** A struct is a `dict` in the shape of the JSON document,
  typed as a `TypedDict`: `{"r": 200, "g": 30, "b": 30, "a": 255}`,
  `{"release": "2017", "env": {"unix_time": 0, "seed": 0}}`. An
  argument holds every key of its type, the keys of the options apart,
  and an unknown key raises. An enum
  without a payload is its name in snake case. Bytes are `bytes`. A
  point is a tuple of three floats, and a list or a tuple is taken for
  one. A 64-bit integer inside a `dict` comes back as a decimal string
  and is taken as a string or an `int`.
- **Value types.** The functions and constants of a value type are in
  a submodule named as the type in snake case:
  `skpwright.transform.translation(v)`, `skpwright.release.latest()`,
  `skpwright.write_env.system()`. A constant is a function, and a
  method of a value takes the value first.
- **Errors.** A call that fails raises `skpwright.Error`, whose `kind`
  is `"invalid_input"`, `"no_such_entity"`, `"limit"` or another name
  of `ErrorKind` in snake case.

| | |
|---|---|
| `model.to_bytes(options=None)` | `{"bytes", "notes"}`: the file and typed notes. `options` is `{"release", "env", "unchecked"}`, each optional; the release defaults to 2027 |
| `model.write(path, options=None)` | write the file, replacing one that exists, and return the typed notes |
| `model.to_json()`, `model.to_json_bytes()` | the JSON document as a `str`, or as `bytes` of its UTF-8 text |
| `model.to_json_with({"binary", "carried"})` | the document with parts left out |
| `Model.from_json(text, options=None)` | `{"model", "notes", "labels"}`; `text` is a `str` or `bytes`, and `labels` maps each label of the document to the handle made for it |
| `model.validate()` | the findings |
| `model.uv_at(face, side, material, point, size=None)` | the texture coordinates of a point on a face; it stands for `uv_map` and `uv_map_sized` |
| `model.stored_thumbnail()` | the Rust `thumbnail`: the stored thumbnail alone |

An `env` needs both `unix_time` and `seed`. Without `env`, a write
takes the save time from the clock and a fresh seed. `Document`,
`repack` and `UvMap` are not in the package.

The calls the package had before are unchanged:

| | |
|---|---|
| `skpwright.__version__` | the package version |
| `skpwright.TARGETS` | the name of every release a file can be written for, oldest first |
| `skpwright.inspect(source)` | a `FileInfo`, without building a model |
| `skpwright.convert(source, dest, to, *, force=False)` | read `source`, write it to `dest` for the release `to`, return the notes as strings |
| `model.info` | the `FileInfo` of the file it was read from, with `None` in each place for a model that was not read from a file |
| `model.default_target()` | `"2027"`, the default target, whatever the file |
| `model.convert(to)` | `(bytes, notes)`, the notes as strings |
| `model.save(path, to, *, force=False)` | write the file, return the notes as strings |
| `model.mesh_json()` | the mesh JSON, as a string; raises `skpwright.Error` when the scene passes a limit |
| `model.thumbnail()` | the file's thumbnail, or its preview image when it has none, as stored; `None` when it has neither |

`source` is a path (`str` or `os.PathLike`) or the file's content as
`bytes`. Only `bytes` is taken as content: a `bytearray` or a
`memoryview` raises `TypeError`. A `FileInfo` has the attributes
`container` (`"stream"` or `"archive"`), `target`, `version` and
`revision`, with the meanings of the JavaScript section.

These calls keep their exceptions:

| exception | raised when |
|---|---|
| `ValueError` | `to` names no release; checked before anything is read or written |
| `FileExistsError` | `dest` or `path` exists and `force` is not set |
| `OSError` and its subclasses | a file cannot be read or written |
| `skpwright.Error` | the bytes are not a SketchUp file, a read or a write passed a limit ("Hostile input"; the package reads with the defaults), or the library fails |

A `Model` can be used from several threads. Calls that read it may
overlap. A call that changes it while another call on it runs raises
`RuntimeError`. Reading, loading, converting and writing release the
global interpreter lock.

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
  decimal feet. A ZIP entry is bounded by the memory limit of the read, and one that
claims more compression than DEFLATE can reach is refused. Every file of every release in the corpus reads whole by one
  grammar and writes back byte for byte (`docs/SKP_FORMAT.md` §14), the
  checkpoint sets of 2018, 2019 and 2020 among them. The committed saves
  of 2021 to 2025 read with no diagnostic and repack byte for byte.
- **Hostile input.** No file makes the library panic, overflow a 1 MiB
  stack, or pass the work and memory limits of its read; a file past a
  limit is refused with `ErrorKind::Limit`. The section "Hostile input"
  gives the defaults, what they leave out, and how to lower them.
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
  `Model::rendering()` (as SketchUp's own conversion does), so its
  `styles` entry is not kept as given. A model read from the archive
  container otherwise keeps every style's stored settings, and editing
  `Model::rendering()` does not change the active style. It also keeps the
  working style's document (`<name>_1`, the current settings as a style)
  as stored while `Model::rendering()` is as read; after an edit of any
  setting its settings are written from `Model::rendering()`, with the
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
- **Evidence depth.** Release 2017 has 96 authored minimal pairs, COLLADA
  oracles and production-scale third-party models; 2026 has a twin of
  every 2017 file but five plus a production model, and the post-2017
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
