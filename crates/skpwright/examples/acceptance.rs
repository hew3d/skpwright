//! Write the acceptance files: models built, rebuilt and edited through the
//! stable API, each for release 2017 and for the latest release, with a
//! write environment of time 0 and seed 0. Prints each file's findings and write notes.
//!
//! ```text
//! cargo run --release -p skpwright --example acceptance -- DIR
//! ```
//!
//! A file the check of the write refuses is written unchecked, under a name
//! that ends in `-UNCHECKED`.

#![allow(clippy::field_reassign_with_default)]

use std::error::Error;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::path::{Path, PathBuf};

use skpwright::{
    Anchor, Camera, Color, CurveArc, DefinitionKind, DimensionData, Entities, EntityId,
    Environment, FaceId, FaceTexture, FontData, GuideData, HatchPattern, Model, ProcedureData,
    Release, RenderingOptions, SnapData, TextData, Transform, Watermark, WriteEnv, WriteOptions,
};

#[path = "../../skpwright-api-tests/tests/support/rebuild.rs"]
mod rebuild;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// A file name and what makes its model.
type File = (&'static str, fn() -> Result<Model>);

/// Two 1x1 PNGs, red and blue.
const PNG: [u8; 69] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0x21, 0x27, 0x07,
    0x00, 0x02, 0xb6, 0x01, 0x05, 0x0a, 0x5b, 0xa6, 0x06, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];
const PNG2: [u8; 69] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x90, 0x93, 0x3b, 0x01,
    0x00, 0x01, 0x62, 0x01, 0x05, 0x2f, 0xe6, 0x70, 0x8d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

/// One metre in inches.
const METRE: f64 = 39.37007874015748;

fn corpus(rel: &str) -> Result<Model> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    Model::read(&path).map_err(|e| format!("{rel}: {e}").into())
}

/// The six faces of a box, each wound to face outward; the face at -Z
/// first, then +Z, -Y, +X, +Y and -X.
fn add_box(m: &mut Model, within: Entities, at: [f64; 3], size: [f64; 3]) -> Result<[FaceId; 6]> {
    let p = |x: usize, y: usize, z: usize| {
        [
            at[0] + size[0] * x as f64,
            at[1] + size[1] * y as f64,
            at[2] + size[2] * z as f64,
        ]
    };
    let loops = [
        [p(0, 0, 0), p(0, 1, 0), p(1, 1, 0), p(1, 0, 0)],
        [p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)],
        [p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)],
        [p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), p(1, 0, 1)],
        [p(1, 1, 0), p(0, 1, 0), p(0, 1, 1), p(1, 1, 1)],
        [p(0, 1, 0), p(0, 0, 0), p(0, 0, 1), p(0, 1, 1)],
    ];
    let mut faces = Vec::with_capacity(6);
    for ring in &loops {
        faces.push(m.add_face(within, ring, &[])?);
    }
    Ok(faces.try_into().expect("six faces"))
}

fn built_box() -> Result<Model> {
    let mut m = Model::new();
    add_box(&mut m, Entities::Root, [0.0; 3], [METRE; 3])?;
    Ok(m)
}

fn built_louver() -> Result<Model> {
    let mut m = Model::new();
    let post = m.add_definition("Post", DefinitionKind::Component)?;
    add_box(
        &mut m,
        Entities::Definition(post),
        [0.0; 3],
        [2.0, 4.0, 48.0],
    )?;
    let slat = m.add_definition("Slat", DefinitionKind::Component)?;
    add_box(
        &mut m,
        Entities::Definition(slat),
        [0.0; 3],
        [30.0, 3.0, 0.5],
    )?;
    for x in [0.0, 32.0] {
        m.add_instance(Entities::Root, post, Transform::translation([x, 0.0, 0.0]))?;
    }
    for i in 0..12 {
        let at = [2.0, 0.5, 2.0 + 3.75 * f64::from(i)];
        m.add_instance(Entities::Root, slat, Transform::translation(at))?;
    }
    Ok(m)
}

fn some_camera() -> Camera {
    let mut c = Camera::default();
    c.eye = [100.0, 100.0, 100.0];
    c.up = [0.0, 0.0, 1.0];
    c.perspective = true;
    c.fov_deg = 35.0;
    c.scale_2d = 1.0;
    c
}

/// One entity of every kind the API creates, as `wp6_add.rs` of the API
/// tests builds it.
fn built_every_kind() -> Result<Model> {
    let t = |x: f64| Transform::translation([x, 0.0, 0.0]);
    let mut m = Model::new();
    let red = m.add_material("Red", Color::new(200, 30, 30, 255))?;
    m.add_textured_material("Brick", PNG.to_vec(), [10.0, 10.0])?;
    let folder = m.add_layer_folder("Folder", None)?;
    let walls = m.add_layer("Walls")?;
    m.layer_mut(walls)
        .ok_or("no layer")?
        .set_folder(Some(folder))?;
    let part = m.add_definition("Part", DefinitionKind::Component)?;
    m.add_guide_point(Entities::Definition(part), [1.0, 1.0, 1.0])?;
    let placed = m.add_instance(Entities::Root, part, t(10.0))?;
    let mut instance = m.instance_mut(placed).ok_or("no instance")?;
    instance.set_name("Placed")?;
    instance.set_layer(walls)?;
    instance.set_material(Some(red))?;
    let (inner, _) = m.add_group(Entities::Root, "Boxed", t(20.0))?;
    m.add_guide_point(Entities::Definition(inner), [2.0, 2.0, 2.0])?;
    m.add_image(Entities::Root, PNG2.to_vec(), [5.0, 5.0], t(30.0))?;
    m.add_guide(
        Entities::Root,
        [1.0, 2.0, 3.0],
        [0.0, 0.0, 1.0],
        GuideData::default(),
    )?;
    m.add_guide_point(Entities::Root, [4.0, 5.0, 6.0])?;
    let plane = m.add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -20.0])?;
    m.section_plane_mut(plane)
        .ok_or("no section plane")?
        .set_name("Cut")?;
    m.add_polyline(
        Entities::Root,
        &[[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
    )?;
    let mut font = FontData::default();
    font.family = "Arial".into();
    font.size_pt = 12;
    let font = m.add_font(font)?;
    let mut data = TextData::default();
    data.font = Some(font);
    m.add_text(Entities::Root, "note", Anchor::Point([7.0, 8.0, 9.0]), data)?;
    m.add_dimension(
        Entities::Root,
        Anchor::Point([0.0; 3]),
        Anchor::Point([10.0, 0.0, 0.0]),
        DimensionData::default(),
    )?;
    let style = m.add_style("Look", RenderingOptions::sketchup_default())?;
    m.set_active_style(Some(style))?;
    let scene = m.add_scene("View")?;
    let mut view = m.scene_mut(scene).ok_or("no scene")?;
    view.set_camera(Some(some_camera()))?;
    view.set_style(Some(style))?;
    view.set_hidden_layers(Some(&[walls]))?;
    view.set_hidden_entities(Some(&[EntityId::Instance(placed)]))?;
    let mut w = Watermark::default();
    w.name = "Mark".into();
    w.image_bytes = Some(PNG.to_vec());
    w.scale = 1.0;
    m.add_watermark(w)?;
    let mut c = skpwright::Classification::default();
    c.name = "IFC".into();
    c.data = vec![1, 2, 3];
    m.add_classification(c)?;
    let mut h = HatchPattern::default();
    h.name = "Cross".into();
    let h = m.add_hatch_pattern(h)?;
    m.material_mut(red)
        .ok_or("no material")?
        .set_hatch(Some(h))?;
    let mut e = Environment::default();
    e.name = "Dawn".into();
    let e = m.add_environment(e)?;
    m.set_current_environment(Some(e))?;
    m.add_snap(Some(part), SnapData::default())?;
    let mut p = ProcedureData::default();
    p.name = "proc".into();
    m.add_procedure(part, p)?;
    Ok(m)
}

/// A 1 m box with a texture positioned on the front of its top face, twice
/// the material's applied size and moved off the origin, and a second
/// material on that face's back.
fn built_textured() -> Result<Model> {
    let mut m = Model::new();
    let size = [10.0, 10.0];
    let brick = m.add_textured_material("Brick", PNG.to_vec(), size)?;
    let blue = m.add_material("Blue", Color::new(30, 60, 200, 255))?;
    let top = add_box(&mut m, Entities::Root, [0.0; 3], [METRE; 3])?[1];
    let pairs = [
        ([0.0, 0.0, METRE], [0.25, 0.25]),
        ([METRE, 0.0, METRE], [0.25 + METRE / 20.0, 0.25]),
        ([0.0, METRE, METRE], [0.25, 0.25 + METRE / 20.0]),
    ];
    let mut placed = FaceTexture::identity();
    placed.front = FaceTexture::fit([0.0, 0.0, 1.0], &pairs, size).ok_or("no placement")?;
    placed.flags = [1, 0];
    let mut face = m.face_mut(top).ok_or("no face")?;
    face.set_front_material(Some(brick))?;
    face.set_back_material(Some(blue))?;
    face.set_texture(Some(placed))?;
    Ok(m)
}

/// An arc of `segments` edges about `center` in the XY plane, from angle 0
/// to `end`, with every vertex on the circle. An `end` of a full turn
/// closes the chain.
fn add_arc(m: &mut Model, center: [f64; 3], radius: f64, end: f64, segments: u32) -> Result<()> {
    let point = |i: u32| {
        let a = end * f64::from(i) / f64::from(segments);
        [
            center[0] + radius * a.cos(),
            center[1] + radius * a.sin(),
            center[2],
        ]
    };
    let closed = end == TAU;
    let mut edges = Vec::new();
    for i in 0..segments {
        let next = if closed && i + 1 == segments {
            0
        } else {
            i + 1
        };
        edges.push(m.add_edge(Entities::Root, point(i), point(next))?);
    }
    let mut arc = CurveArc::default();
    arc.center = center;
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [radius, 0.0, 0.0];
    arc.y_axis = [0.0, radius, 0.0];
    arc.radius = radius;
    arc.start_rad = 0.0;
    arc.end_rad = end;
    m.add_curve(Entities::Root, &edges, Some(arc))?;
    Ok(())
}

fn built_arcs() -> Result<Model> {
    let mut m = Model::new();
    add_arc(&mut m, [0.0; 3], 20.0, TAU, 24)?;
    add_arc(&mut m, [60.0, 0.0, 0.0], 20.0, FRAC_PI_2, 6)?;
    Ok(m)
}

/// `built_every_kind` with an arc and its radial dimension: an input of the
/// generated getter and setter tests of the packages, which hold the `-latest`
/// file as `crates/skpwright-apigen/tests/data/built-every-kind.skp`. It is no
/// `built-*` model: the packages build each of those by hand.
pub(crate) fn every_kind_and_radial() -> Result<Model> {
    let mut m = built_every_kind()?;
    add_arc(&mut m, [100.0, 0.0, 0.0], 20.0, FRAC_PI_2, 6)?;
    let edge = m.edges(Entities::Root).last().ok_or("no edge")?;
    m.add_radial_dimension(Entities::Root, edge, Default::default())?;
    Ok(m)
}

fn rebuilt(rel: &str) -> Result<Model> {
    let source = corpus(rel)?;
    rebuild::rebuild_through_api(&source).map_err(|e| format!("{rel}: {e}").into())
}

fn house() -> Result<Model> {
    corpus("2017/house-plus.skp")
}

fn edited_move() -> Result<Model> {
    let mut m = house()?;
    let placed: Vec<_> = m.instances(Entities::Root).take(2).collect();
    let [moved, removed] = placed[..] else {
        return Err("house-plus places fewer than two instances".into());
    };
    let by = Transform::translation([0.0, -100.0, 0.0]);
    let to = m
        .instance(moved)
        .ok_or("no instance")?
        .transform()
        .then(&by);
    m.instance_mut(moved)
        .ok_or("no instance")?
        .set_transform(to)?;
    m.remove_instance(removed)?;
    Ok(m)
}

fn edited_paint() -> Result<Model> {
    let mut m = house()?;
    let green = m.add_material("Acceptance Green", Color::new(30, 160, 60, 255))?;
    // The faces of the model itself, then of the definitions it places.
    let placed = m
        .instances(Entities::Root)
        .filter_map(|i| m.instance(i)?.definition());
    let mut definitions = Vec::new();
    for d in placed {
        if !definitions.contains(&d) {
            definitions.push(d);
        }
    }
    let lists =
        std::iter::once(Entities::Root).chain(definitions.into_iter().map(Entities::Definition));
    let faces: Vec<FaceId> = lists.flat_map(|w| m.faces(w)).take(3).collect();
    if faces.len() != 3 {
        return Err("house-plus has fewer than three faces".into());
    }
    for f in faces {
        m.face_mut(f)
            .ok_or("no face")?
            .set_front_material(Some(green))?;
    }
    let other = m
        .layers()
        .find(|&l| l != m.default_layer() && l != m.active_layer());
    let layer = match other {
        Some(layer) => layer,
        None => {
            let layer = m.add_layer("Acceptance Hidden")?;
            let first = m.instances(Entities::Root).next().ok_or("no instance")?;
            m.instance_mut(first)
                .ok_or("no instance")?
                .set_layer(layer)?;
            layer
        }
    };
    m.layer_mut(layer).ok_or("no layer")?.set_visible(false)?;
    Ok(m)
}

fn edited_add() -> Result<Model> {
    let mut m = house()?;
    add_box(&mut m, Entities::Root, [-60.0, -60.0, 0.0], [20.0; 3])?;
    let at = Transform::translation([-100.0, -60.0, 0.0]);
    let (group, _) = m.add_group(Entities::Root, "Acceptance Group", at)?;
    add_box(&mut m, Entities::Definition(group), [0.0; 3], [20.0; 3])?;
    let scene = m.add_scene("Acceptance Scene")?;
    m.scene_mut(scene)
        .ok_or("no scene")?
        .set_camera(Some(some_camera()))?;
    Ok(m)
}

/// Print the findings of `m` and write it for both releases.
pub(crate) fn write_both(dir: &Path, name: &str, m: &Model) -> Result<()> {
    println!("{name}");
    let findings = m.validate();
    println!("  findings: {}", findings.len());
    for f in &findings {
        println!(
            "  finding: {:?}, stream {:?}, archive {:?}: {}",
            f.kind, f.in_stream, f.in_archive, f.message
        );
    }
    for (suffix, release) in [("2017", Release::R2017), ("latest", Release::LATEST)] {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(0, 0));
        let file = format!("{name}-{suffix}.skp");
        let (file, written) = match m.to_bytes(&options) {
            Ok(written) => (file, written),
            Err(e) => {
                println!("  {file}: refused: {e}");
                let file = format!("{name}-{suffix}-UNCHECKED.skp");
                (file, m.to_bytes(&options.unchecked())?)
            }
        };
        std::fs::write(dir.join(&file), &written.bytes)?;
        println!("  wrote {file}: {} notes", written.notes.len());
        for note in &written.notes {
            println!("    note: {note}");
        }
    }
    Ok(())
}

fn run(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let files: [File; 11] = [
        ("built-box", built_box),
        ("built-louver", built_louver),
        ("built-every-kind", built_every_kind),
        ("built-textured", built_textured),
        ("built-arcs", built_arcs),
        ("input-every-kind", every_kind_and_radial),
        ("rebuilt-house", || rebuilt("2017/house-plus.skp")),
        ("rebuilt-arcs", || rebuilt("2024/test_export.skp")),
        ("edited-move", edited_move),
        ("edited-paint", edited_paint),
        ("edited-add", edited_add),
    ];
    let mut failed = 0;
    for (name, make) in files {
        if let Err(e) = make().and_then(|m| write_both(dir, name, &m)) {
            println!("{name}: not written: {e}");
            failed += 1;
        }
    }
    match failed {
        0 => Ok(()),
        n => Err(format!("{n} models were not written").into()),
    }
}

fn main() {
    let Some(dir) = std::env::args_os().nth(1) else {
        eprintln!("usage: acceptance DIR");
        std::process::exit(2);
    };
    if let Err(e) = run(Path::new(&dir)) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
