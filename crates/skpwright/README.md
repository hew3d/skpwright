<img src="https://raw.githubusercontent.com/hew3d/skpwright/main/brand/banner.png" alt="Skpwright" width="560">

# skpwright

Clean-room reader and writer for the SketchUp `.skp` format, every
release: 3 to 8 and 2013 to 2027.
Reads meshes, materials (solid and textured, including embedded images
and per-corner UVs), the component/group hierarchy with transforms,
layers, scenes, guides, attribute dictionaries, and the document's
settings (camera, rendering options, shadows, units, styles and
watermarks, fonts, and text/dimension annotations), with one runtime
dependency (a DEFLATE decoder) and **no Trimble SDK anywhere in its
lineage**.

Every format fact derives from observed `.skp` files, their COLLADA
exports, and public knowledge of MFC `CArchive` serialization. The
evidence corpus and the full format specification live in the
[repository](https://github.com/hew3d/skpwright);
[`docs/SKP_FORMAT.md`](https://github.com/hew3d/skpwright/blob/main/docs/SKP_FORMAT.md)
is detailed enough to build an independent parser.

## Reading a model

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
    for id in model.faces(skpwright::Entities::Root) {
        let face = model.face(id).expect("a listed handle resolves");
        let corners: Vec<[f64; 3]> = face.outer().points().collect();
        println!("{} corners, normal {:?}", corners.len(), face.normal());
    }
    Ok(())
}
```

`Model` has no public field. Each entity (material, layer, definition,
instance, face, edge, vertex, scene, style and the rest) has a handle
that stays valid until the entity is removed, a view with one accessor
per property, and a mutator with one setter per property. The root's
entities and each definition's are separate lists
(`Entities::Root`, `Entities::Definition(id)`). The camera, rendering
options, shadows and units are plain values. `walk` visits the
placement tree with composed transforms, `effective_material` and
`uv_map` give the inherited material and the UV pair of a point of a
face, and `diagnostics()` lists what the read could not take (an empty
desync set is the clean-parse signal). Every length is `f64` inches,
as the file stores it; `skpwright::METERS_PER_INCH` converts. `inspect`
identifies a file (container, version, release, revision) without
building its model.

**Supported:** releases 3 to 8 and 2013 to 2020 (`{3.x}` to `{20.x}`),
which share the stream container, one MFC `CArchive` object stream, and
releases 2021 to 2027 (`{21.x}` to `{27.x}`), which share the archive
container, a ZIP archive of tagged records that the format
specification calls the 2026 container; both read and written. All
produce the same `Model`, and `Model::release()` reports which release a
model was read from. Every 2017 corpus file but `section-plane-deactivated.skp`
and `attr-nested.skp` has a 2026 twin that reads equivalent to it, and the COLLADA-oracle
tests run on both containers. Production-scale models read on both paths
(a 464 MB release-2017 house in 12 s and 2 GB, a local model outside the
repository); a process too small to hold a model gets a named
out-of-memory error instead of aborting, and a damaged record is skipped
and reported rather than failing the file.

## Building and changing a model

```rust,no_run
use skpwright::{Color, Entities, Model, WriteOptions};

fn main() -> Result<(), skpwright::Error> {
    let mut model = Model::new();
    let m = skpwright::INCHES_PER_METER;
    let square = [[0.0, 0.0, 0.0], [m, 0.0, 0.0], [m, m, 0.0], [0.0, m, 0.0]];
    let face = model.add_face(Entities::Root, &square, &[])?;
    let red = model.add_material("Red", Color::new(200, 30, 30, 255))?;
    model.face_mut(face).expect("it was just added").set_front_material(Some(red))?;
    model.write("square.skp", &WriteOptions::default())?;
    Ok(())
}
```

`add_face` welds its points to the vertices already there and creates
the missing edges. Removing an entity removes or clears everything
that referred to it, so no call leaves a model the writers refuse for
a dangling reference.

## Writing a model

```rust,no_run
use skpwright::{Model, Release, WriteOptions};

fn main() -> Result<(), skpwright::Error> {
    let model = Model::read("model.skp")?;
    model.write("out.skp", &WriteOptions::default())?;       // release 2027

    let for_2013 = WriteOptions::new().release(Release::R2013);
    for note in model.write("old.skp", &for_2013)? {
        eprintln!("{note}");                                 // what release 2013 could not hold
    }

    // The file SketchUp 2023 saves, in memory.
    let written = model.to_bytes(&WriteOptions::new().release(Release::R2023))?;
    println!("{} bytes", written.bytes.len());
    Ok(())
}
```

`Model::write` and `Model::to_bytes` author a file of any release 3 to
8 or 2013 to 2027 from any model, release 2027 unless `WriteOptions`
names another. Writing to an earlier release drops what it cannot hold
and reports each drop as a note. `Document` opens a file of either
container, writes it back byte for byte and takes edits that change one
field: a vertex, an instance's transform, the hidden flag, a solid
material's color. The free function `verify` checks a file against
everything known of its format.

Errors carry a kind a program can test (`Error::kind()`: not a SketchUp
file, unsupported release, truncated, damaged, I/O and others). The API
shown here is the stable one; the optional `unstable` feature exposes
internals with no stability promise.

Every observed file of releases 3 to 6 and 2013 to 2016 was written by
SketchUp Make 2017 saving to that release, so a few layout details of
those releases are marked candidate in the spec. Releases 2021 to 2025
are read from saves by third parties and written as one build of each
year. Each release other than 2017 and 2026 has a smaller evidence set
(`corpus/README.md` and the support matrix of the README in the
repository).

See [`docs/SDK.md`](https://github.com/hew3d/skpwright/blob/main/docs/SDK.md)
for the full guide, and the companion crates
[`skpwright-cli`](https://crates.io/crates/skpwright-cli) (command-line
tool) and [`skpwright-capi`](https://crates.io/crates/skpwright-capi)
(C ABI).

## License

GPL-3.0-only. Contributions must satisfy the clean-room policy in
[`CONTRIBUTING.md`](https://github.com/hew3d/skpwright/blob/main/CONTRIBUTING.md).
