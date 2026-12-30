//! The probe files: one small model per condition whose treatment by
//! SketchUp is unknown, written for each container, and a check of what a
//! save of SketchUp's still holds.
//!
//! ```text
//! cargo run --release -p skpwright --features unstable --example probes -- write DIR
//! cargo run --release -p skpwright --features unstable --example probes -- check DIR/manifest.json NAME FILE
//! ```
//!
//! `write` writes every probe and `DIR/manifest.json`. The same bytes come
//! out of every run. The probes of unrecognized content (design D8,
//! `d8-*`) are made from a corpus file of the latest release, with an
//! entry or a record no file holds added. `check` reads `FILE` and prints its counts and
//! `present` or `absent` for the condition of the probe `NAME` (with or
//! without the `-2017` or `-latest` ending). A file that is not read whole
//! prints `unreadable` and the exit status is 1.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, PI};
use std::fmt::Write as _;

use skpwright::unstable::raw::{GeometryRun, Material, MeshEdge, MeshFace, RawModel};
use skpwright::unstable::{ArchiveDocument, Record};
use skpwright::{
    Anchor, Camera, Color, Container, CurveArc, DefinitionId, DefinitionKind, DimensionData,
    EdgeId, Entities, Error, GuideData, Model, Release, TextData, Transform, WriteEnv,
    WriteOptions, METERS_PER_INCH,
};

/// The edge of the square and the box, inches.
const L: f64 = 39.37;
/// The number of edges of an arc probe.
const SEGMENTS: usize = 12;

type P = [f64; 3];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Case {
    /// P01: the lift of one corner, and the offset of the square along x.
    NonPlanar(f64, f64),
    SelfCrossing,
    /// P03: a hole beside the face, or across its boundary.
    Hole(bool),
    /// P04: the second face reversed or not.
    Duplicate(bool),
    ShortEdge(f64),
    ZeroEdge,
    CoincidentVertices,
    NoArea,
    /// P09: degrees off the loop's normal.
    Normal(f64),
    NanTransform,
    NanGuide,
    InfiniteEye,
    NanVertex,
    /// P11: all three axes zero, or only z.
    Singular(bool),
    SelfPlacement,
    NameCharacters,
    DuplicateName,
    ZeroSize,
    ZeroGuide,
    ZeroPlane,
    ArcOffChain,
    /// P18: sheared, else elliptical.
    ArcNotCircular(bool),
    ArcRadius,
    /// P17: a half circle of four edges by its arc's start angle, one the
    /// public API accepts and whose chain is not the parameter order.
    ArcStart(f64),
    /// A square with its normal down.
    Down,
    NanUp,
    NanTextureSize,
    NanDimension,
    NanText,
    Square,
    Box,
    Mirrored,
}

struct Probe {
    /// The name without the release ending.
    name: String,
    kind: &'static str,
    round: &'static str,
    case: Case,
}

fn probes() -> Vec<Probe> {
    let mut out = Vec::new();
    let mut add = |name: &str, kind, round, case| {
        out.push(Probe {
            name: name.to_string(),
            kind,
            round,
            case,
        })
    };
    for (v, d) in [
        ("1e-6", 1e-6),
        ("1e-4", 1e-4),
        ("1e-3", 1e-3),
        ("1e-2", 1e-2),
        ("0.1", 0.1),
        ("1", 1.0),
    ] {
        add(
            &format!("p01-{v}"),
            "NonPlanarFace",
            "1",
            Case::NonPlanar(d, 0.0),
        );
    }
    add(
        "p01-1e-3-far",
        "NonPlanarFace",
        "1",
        Case::NonPlanar(1e-3, 1e6),
    );
    add("p02-bowtie", "SelfCrossingLoop", "1", Case::SelfCrossing);
    add("p03-beside", "HoleOutsideFace", "1", Case::Hole(false));
    add("p03-across", "HoleOutsideFace", "1", Case::Hole(true));
    add("p04-same", "DuplicateFace", "1", Case::Duplicate(false));
    add("p04-reversed", "DuplicateFace", "1", Case::Duplicate(true));
    for (v, d) in [
        ("1e-9", 1e-9),
        ("1e-6", 1e-6),
        ("1e-4", 1e-4),
        ("1e-3", 1e-3),
        ("1e-2", 1e-2),
    ] {
        add(&format!("p05-{v}"), "ShortEdge", "1", Case::ShortEdge(d));
    }
    add("p06-edge", "ZeroLengthEdge", "1", Case::ZeroEdge);
    add(
        "p07-vertices",
        "CoincidentVertices",
        "1",
        Case::CoincidentVertices,
    );
    add("p08-collinear", "FaceWithoutArea", "1", Case::NoArea);
    for (v, d) in [
        ("1deg", 1.0),
        ("5deg", 5.0),
        ("30deg", 30.0),
        ("opposite", 180.0),
    ] {
        add(&format!("p09-{v}"), "NormalDisagrees", "1", Case::Normal(d));
    }
    for (v, d) in [("0.1deg", 0.1), ("0.001deg", 0.001)] {
        add(&format!("p09-{v}"), "NormalDisagrees", "2", Case::Normal(d));
    }
    add("p10-instance", "NonFiniteValue", "1", Case::NanTransform);
    add("p10-guide", "NonFiniteValue", "1", Case::NanGuide);
    add("p10-camera", "NonFiniteValue", "1", Case::InfiniteEye);
    add("p10-vertex", "NonFiniteValue", "1", Case::NanVertex);
    add(
        "p11-one-axis",
        "SingularTransform",
        "1",
        Case::Singular(false),
    );
    add(
        "p11-all-axes",
        "SingularTransform",
        "1",
        Case::Singular(true),
    );
    add("p12-self", "SelfPlacement", "1", Case::SelfPlacement);
    add(
        "p13-control-chars",
        "NameCharacters",
        "1",
        Case::NameCharacters,
    );
    add("p14-duplicate", "DuplicateName", "1", Case::DuplicateName);
    add("p15-zero-size", "TextureWithoutSize", "1", Case::ZeroSize);
    add("p16-guide", "ZeroDirection", "1", Case::ZeroGuide);
    add("p16-section", "ZeroDirection", "1", Case::ZeroPlane);
    add("p17-offset", "ArcOffChain", "2", Case::ArcOffChain);
    add(
        "p18-elliptical",
        "ArcNotCircular",
        "2",
        Case::ArcNotCircular(false),
    );
    add(
        "p18-sheared",
        "ArcNotCircular",
        "2",
        Case::ArcNotCircular(true),
    );
    add("p19-radius", "ArcRadiusMismatch", "2", Case::ArcRadius);
    add("p17-far-end", "ArcOffChain", "2", Case::ArcStart(2.9));
    add("p17-inside", "ArcOffChain", "2", Case::ArcStart(0.6));
    add("p10-camera-up", "NonFiniteValue", "2", Case::NanUp);
    add(
        "p10-texture-size",
        "NonFiniteValue",
        "2",
        Case::NanTextureSize,
    );
    add("p10-dimension", "NonFiniteValue", "2", Case::NanDimension);
    add("p10-text", "NonFiniteValue", "2", Case::NanText);
    add("c3-down", "Control", "2", Case::Down);
    add("c1-square", "Control", "1 and 2", Case::Square);
    add("c1-box", "Control", "1 and 2", Case::Box);
    add("c2-mirrored", "Control", "1", Case::Mirrored);
    out
}

/// The releases a probe is written for, with the ending of its names.
fn releases(case: Case) -> Vec<(&'static str, Release)> {
    let latest = ("latest", Release::LATEST);
    match case {
        // The stream container stores no radius.
        Case::ArcRadius => vec![latest],
        _ => vec![("2017", Release::R2017), latest],
    }
}

// ---- what the probes hold --------------------------------------------

fn square_at(x: f64, z: f64) -> [P; 4] {
    [[x, 0.0, z], [x + L, 0.0, z], [x + L, L, z], [x, L, z]]
}

fn lifted(by: f64, x: f64) -> [P; 4] {
    let mut q = square_at(x, 0.0);
    q[2][2] = by;
    q
}

const BOWTIE: [P; 4] = [
    [0.0, 0.0, 0.0],
    [L, L, 0.0],
    [L, 0.0, 0.0],
    [0.0, 20.0, 0.0],
];

fn hole(across: bool) -> [P; 4] {
    let (x0, x1) = if across { (30.0, 50.0) } else { (50.0, 60.0) };
    [
        [x0, 10.0, 0.0],
        [x1, 10.0, 0.0],
        [x1, 20.0, 0.0],
        [x0, 20.0, 0.0],
    ]
}

fn tilted(degrees: f64) -> P {
    if degrees == 180.0 {
        return [0.0, 0.0, -1.0];
    }
    let (s, c) = degrees.to_radians().sin_cos();
    [0.0, -s, c]
}

fn singular(all: bool) -> [f64; 13] {
    let (x, y) = if all { (0.0, 0.0) } else { (1.0, 1.0) };
    [x, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, 80.0, 0.0, 0.0, 1.0]
}

const MIRRORED: [f64; 13] = [
    -1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 80.0, 0.0, 0.0, 1.0,
];

const BAD_NAMES: [&str; 3] = [
    "Def\ta\nb\u{1}c",
    "Layer\ta\nb\u{1}c",
    "Material\ta\nb\u{1}c",
];
const TWIN_NAMES: [&str; 3] = ["Twin definition", "Twin layer", "Twin material"];

/// The center, x axis, y axis and radius of an arc probe as written.
fn arc_as_given(case: Case) -> (P, P, P, f64) {
    let (mut c, x, mut y, mut r) = ([0.0; 3], [L, 0.0, 0.0], [0.0, L, 0.0], L);
    match case {
        Case::ArcOffChain => c[0] = 0.01 * L,
        Case::ArcNotCircular(false) => y = [0.0, 0.6 * L, 0.0],
        Case::ArcNotCircular(true) => y = [L * FRAC_PI_3.cos(), L * FRAC_PI_3.sin(), 0.0],
        Case::ArcRadius => r = 1.1 * L,
        _ => {}
    }
    (c, x, y, r)
}

/// The vertices of a P17 half circle, in the order its chain is to hold
/// them: from the end nearer the arc's start angle.
fn half_chain(start: f64) -> Vec<P> {
    let mut out: Vec<P> = (0..=4)
        .map(|k| {
            let (s, c) = (PI * f64::from(k) / 4.0).sin_cos();
            [L * c, L * s, 0.0]
        })
        .collect();
    if start > FRAC_PI_2 {
        out.reverse();
    }
    out
}

/// Why a probe of a case is not written, if it is not.
fn unwritten(case: Case) -> Option<&'static str> {
    (case == Case::Normal(180.0)).then_some(
        "not written: a normal opposite its loop cannot express a disagreement: both \
         writers wind a loop to agree with its normal, so it is the same face wound \
         the other way",
    )
}

// ---- building --------------------------------------------------------

fn add_box(m: &mut Model, within: Entities) -> Result<(), Error> {
    let [a, b, c, d] = square_at(0.0, 0.0);
    let [e, f, g, h] = square_at(0.0, L);
    for face in [
        [a, d, c, b],
        [e, f, g, h],
        [a, b, f, e],
        [b, c, g, f],
        [c, d, h, g],
        [d, a, e, h],
    ] {
        m.add_face(within, &face, &[])?;
    }
    Ok(())
}

/// A definition holding the square, placed once in the root.
fn placed_square(
    m: &mut Model,
    name: &str,
    transform: Transform,
) -> Result<(DefinitionId, skpwright::InstanceId), Error> {
    let d = m.add_definition(name, DefinitionKind::Component)?;
    m.add_face(Entities::Definition(d), &square_at(0.0, 0.0), &[])?;
    let i = m.add_instance(Entities::Root, d, transform)?;
    Ok((d, i))
}

fn root(raw: &mut RawModel) -> &mut GeometryRun {
    raw.geometry
        .iter_mut()
        .find(|r| r.def_index.is_none())
        .expect("a root run")
}

/// A persistent id above every one the run uses.
fn spare_pid(run: &GeometryRun) -> u32 {
    let m = &run.mesh;
    m.vertex_pids
        .iter()
        .copied()
        .chain(m.edges.iter().map(|e| e.pid))
        .chain(m.faces.iter().map(|f| f.pid))
        .max()
        .unwrap_or(0)
        + 1000
}

fn put_vertex(run: &mut GeometryRun, p: P, pid: u32) -> u32 {
    let m = &mut run.mesh;
    m.vertices.push(p.map(|x| x * METERS_PER_INCH));
    m.vertices_in.push(p);
    m.vertex_pids.push(pid);
    (m.vertices.len() - 1) as u32
}

fn put_edge(run: &mut GeometryRun, v0: u32, v1: u32, pid: u32) {
    run.mesh.edges.push(MeshEdge {
        pid,
        v0,
        v1,
        ..Default::default()
    });
}

/// The index of the vertex at `p`.
fn vertex_at(run: &GeometryRun, p: P) -> u32 {
    let want = p.map(|x| x * METERS_PER_INCH);
    run.mesh
        .vertices
        .iter()
        .position(|v| (0..3).all(|k| (v[k] - want[k]).abs() < 1e-9))
        .expect("a vertex") as u32
}

/// The model of a case, and whether the public API alone made it.
fn build(case: Case) -> Result<(Model, bool), Error> {
    let mut m = Model::new();
    let at = Entities::Root;
    let square = square_at(0.0, 0.0);
    let public = |m| Ok((m, true));
    let raw_edit = |m: Model, edit: &dyn Fn(&mut RawModel)| {
        let mut raw = m.into_raw();
        edit(&mut raw);
        Ok((Model::from_raw(raw), false))
    };
    match case {
        Case::NonPlanar(by, x) => {
            m.add_face(at, &lifted(by, x), &[])?;
            public(m)
        }
        Case::SelfCrossing => {
            m.add_face(at, &BOWTIE, &[])?;
            public(m)
        }
        Case::Hole(across) => {
            m.add_face(at, &square, &[&hole(across)])?;
            public(m)
        }
        Case::Duplicate(reversed) => {
            m.add_face(at, &square, &[])?;
            let mut again = square;
            if reversed {
                again.reverse();
            }
            m.add_face(at, &again, &[])?;
            public(m)
        }
        Case::ShortEdge(d) => {
            m.add_face(at, &square, &[])?;
            m.add_edge(at, [L, 0.0, 0.0], [L + d, 0.0, 0.0])?;
            public(m)
        }
        Case::ZeroEdge => {
            m.add_face(at, &square, &[])?;
            raw_edit(m, &|raw| {
                let run = root(raw);
                let v = vertex_at(run, [L, 0.0, 0.0]);
                let pid = spare_pid(run);
                put_edge(run, v, v, pid);
            })
        }
        Case::CoincidentVertices => {
            m.add_face(at, &square, &[])?;
            raw_edit(m, &|raw| {
                let run = root(raw);
                let pid = spare_pid(run);
                let twin = put_vertex(run, [L, 0.0, 0.0], pid);
                let far = put_vertex(run, [2.0 * L, 0.0, 0.0], pid + 1);
                put_edge(run, twin, far, pid + 2);
            })
        }
        Case::NoArea => {
            m.add_face(at, &square, &[])?;
            raw_edit(m, &|raw| {
                let run = root(raw);
                let pid = spare_pid(run);
                let v: Vec<u32> = (0..3)
                    .map(|k| {
                        let p = [50.0 + 10.0 * f64::from(k), 0.0, 0.0];
                        put_vertex(run, p, pid + k)
                    })
                    .collect();
                for k in 0..3 {
                    put_edge(run, v[k], v[(k + 1) % 3], pid + 3 + k as u32);
                }
                run.mesh.faces.push(MeshFace {
                    pid: pid + 6,
                    outer: v,
                    normal: [0.0, 0.0, 1.0],
                    ..Default::default()
                });
            })
        }
        Case::Normal(degrees) => {
            m.add_face(at, &square, &[])?;
            raw_edit(m, &|raw| root(raw).mesh.faces[0].normal = tilted(degrees))
        }
        Case::NanTransform => {
            let mut t = Transform::translation([80.0, 0.0, 0.0]);
            t.0[0] = f64::NAN;
            placed_square(&mut m, "Probe", t)?;
            public(m)
        }
        Case::NanGuide => {
            m.add_face(at, &square, &[])?;
            m.add_guide(
                at,
                [f64::NAN, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                GuideData::default(),
            )?;
            public(m)
        }
        Case::InfiniteEye => {
            m.add_face(at, &square, &[])?;
            let mut camera = Camera::default();
            camera.eye = [f64::INFINITY, -100.0, 100.0];
            camera.target = [0.0, 0.0, 0.0];
            camera.up = [0.0, 0.0, 1.0];
            m.set_camera(Some(camera))?;
            public(m)
        }
        Case::NanVertex => {
            m.add_face(at, &square, &[])?;
            raw_edit(m, &|raw| {
                let run = root(raw);
                let v = vertex_at(run, [L, L, 0.0]) as usize;
                run.mesh.vertices[v][2] = f64::NAN;
                run.mesh.vertices_in[v][2] = f64::NAN;
            })
        }
        Case::Singular(all) => {
            placed_square(&mut m, "Probe", Transform(singular(all)))?;
            public(m)
        }
        Case::SelfPlacement => {
            let (d, _) = placed_square(&mut m, "Probe", Transform::IDENTITY)?;
            m.add_instance(
                Entities::Definition(d),
                d,
                Transform::translation([80.0, 0.0, 0.0]),
            )?;
            public(m)
        }
        Case::NameCharacters => {
            let (_, i) = placed_square(&mut m, BAD_NAMES[0], Transform::IDENTITY)?;
            let layer = m.add_layer(BAD_NAMES[1])?;
            let material = m.add_material(BAD_NAMES[2], Color::new(200, 40, 40, 255))?;
            let mut inst = m.instance_mut(i).expect("the instance");
            inst.set_layer(layer)?;
            inst.set_material(Some(material))?;
            public(m)
        }
        Case::DuplicateName => {
            for k in 0..2u8 {
                let t = Transform::translation([80.0 * f64::from(k), 0.0, 0.0]);
                let (_, i) = placed_square(&mut m, &format!("{}{k}", TWIN_NAMES[0]), t)?;
                let layer = m.add_layer(&format!("{}{k}", TWIN_NAMES[1]))?;
                let color = Color::new(200, 40 + 160 * k, 40, 255);
                let material = m.add_material(&format!("{}{k}", TWIN_NAMES[2]), color)?;
                let mut inst = m.instance_mut(i).expect("the instance");
                inst.set_layer(layer)?;
                inst.set_material(Some(material))?;
            }
            raw_edit(m, &|raw| {
                let same = |name: &mut String| {
                    for twin in TWIN_NAMES {
                        if name.starts_with(twin) {
                            *name = twin.to_string();
                        }
                    }
                };
                raw.definitions.iter_mut().for_each(|d| same(&mut d.name));
                raw.instances
                    .iter_mut()
                    .filter_map(|i| i.definition.as_mut())
                    .for_each(same);
                raw.layers.iter_mut().for_each(|l| same(&mut l.name));
                for material in &mut raw.materials {
                    match material {
                        Material::Solid { name, .. } | Material::Textured { name, .. } => {
                            same(name)
                        }
                    }
                }
            })
        }
        Case::ZeroSize => {
            let material = m.add_textured_material("Checker", png(), [10.0, 10.0])?;
            let face = m.add_face(at, &square, &[])?;
            m.face_mut(face)
                .expect("the face")
                .set_front_material(Some(material))?;
            raw_edit(m, &|raw| {
                for material in &mut raw.materials {
                    if let Material::Textured {
                        applied_size_in, ..
                    } = material
                    {
                        *applied_size_in = Some((0.0, 0.0));
                    }
                }
            })
        }
        Case::ZeroGuide => {
            m.add_face(at, &square, &[])?;
            m.add_guide(at, [0.0, 0.0, 20.0], [0.0; 3], GuideData::default())?;
            public(m)
        }
        Case::ZeroPlane => {
            m.add_face(at, &square, &[])?;
            m.add_section_plane(at, [0.0, 0.0, 0.0, -10.0])?;
            public(m)
        }
        Case::ArcOffChain | Case::ArcNotCircular(_) | Case::ArcRadius => {
            // The edges are drawn on the curve the frame will name, then
            // made a curve with a circular arc, whose start they share,
            // and the arc is changed after that.
            let (_, x, y, _) = arc_as_given(case);
            let on = |k: usize| -> P {
                let (s, c) = (FRAC_PI_2 * k as f64 / SEGMENTS as f64).sin_cos();
                std::array::from_fn(|i| x[i] * c + y[i] * s)
            };
            let edges = (0..SEGMENTS)
                .map(|k| m.add_edge(at, on(k), on(k + 1)))
                .collect::<Result<Vec<EdgeId>, Error>>()?;
            let mut arc = CurveArc::default();
            arc.normal = [0.0, 0.0, 1.0];
            arc.x_axis = [L, 0.0, 0.0];
            arc.y_axis = [0.0, L, 0.0];
            arc.radius = L;
            arc.end_rad = FRAC_PI_2;
            m.add_curve(at, &edges, Some(arc))?;
            raw_edit(m, &|raw| {
                let (c, x, y, r) = arc_as_given(case);
                let arc = root(raw).curves[0].arc.as_mut().expect("an arc");
                arc.set_center_in(c);
                arc.set_x_axis_in(x);
                arc.set_y_axis_in(y);
                arc.set_radius_in(r);
            })
        }
        Case::ArcStart(start) => {
            // Edges from the parameter's zero, whatever the chain order.
            let points = half_chain(0.0);
            let edges = points
                .windows(2)
                .map(|w| m.add_edge(at, w[0], w[1]))
                .collect::<Result<Vec<EdgeId>, Error>>()?;
            let mut arc = CurveArc::default();
            arc.normal = [0.0, 0.0, 1.0];
            arc.x_axis = [L, 0.0, 0.0];
            arc.y_axis = [0.0, L, 0.0];
            arc.radius = L;
            arc.start_rad = start;
            arc.end_rad = start + PI;
            m.add_curve(at, &edges, Some(arc))?;
            public(m)
        }
        Case::Down => {
            let mut down = square;
            down.reverse();
            m.add_face(at, &down, &[])?;
            public(m)
        }
        Case::NanUp => {
            m.add_face(at, &square, &[])?;
            let mut camera = Camera::default();
            camera.eye = [100.0, -100.0, 100.0];
            camera.target = [0.0, 0.0, 0.0];
            camera.up = [0.0, 0.0, f64::NAN];
            m.set_camera(Some(camera))?;
            public(m)
        }
        Case::NanTextureSize => {
            let material = m.add_textured_material("Checker", png(), [10.0, 10.0])?;
            let face = m.add_face(at, &square, &[])?;
            m.face_mut(face)
                .expect("the face")
                .set_front_material(Some(material))?;
            raw_edit(m, &|raw| {
                for material in &mut raw.materials {
                    if let Material::Textured {
                        applied_size_in, ..
                    } = material
                    {
                        *applied_size_in = Some((f64::NAN, f64::NAN));
                    }
                }
            })
        }
        Case::NanDimension => {
            m.add_face(at, &square, &[])?;
            m.add_dimension(
                at,
                Anchor::Point([f64::NAN, 0.0, 0.0]),
                Anchor::Point([L, 0.0, 0.0]),
                DimensionData::default(),
            )?;
            public(m)
        }
        Case::NanText => {
            m.add_face(at, &square, &[])?;
            let anchor = Anchor::Point([f64::NAN, 0.0, 0.0]);
            m.add_text(at, "Probe", anchor, TextData::default())?;
            public(m)
        }
        Case::Square => {
            m.add_face(at, &square, &[])?;
            public(m)
        }
        Case::Box => {
            add_box(&mut m, at)?;
            public(m)
        }
        Case::Mirrored => {
            let d = m.add_definition("Probe", DefinitionKind::Component)?;
            add_box(&mut m, Entities::Definition(d))?;
            m.add_instance(Entities::Root, d, Transform(MIRRORED))?;
            public(m)
        }
    }
}

// ---- reading back ----------------------------------------------------

fn containers(m: &Model) -> Vec<Entities> {
    std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .collect()
}

#[derive(Default)]
struct Counts {
    vertices: usize,
    edges: usize,
    faces: usize,
    curves: usize,
    instances: usize,
    definitions: usize,
}

fn counts(m: &Model) -> Counts {
    let mut n = Counts {
        definitions: m.definitions().count(),
        ..Default::default()
    };
    for c in containers(m) {
        n.vertices += m.vertices(c).count();
        n.edges += m.edges(c).count();
        n.faces += m.faces(c).count();
        n.curves += m.curves(c).count();
        n.instances += m.instances(c).count();
    }
    n
}

fn distance(a: P, b: P) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// The outer loops and holes of every face.
fn faces(m: &Model) -> Vec<(Vec<P>, Vec<Vec<P>>, P)> {
    let mut out = Vec::new();
    for c in containers(m) {
        for id in m.faces(c) {
            let f = m.face(id).expect("a face");
            out.push((
                f.outer().points().collect(),
                f.holes().map(|h| h.points().collect()).collect(),
                f.normal(),
            ));
        }
    }
    out
}

/// The same points, in any order.
fn same_points(a: &[P], b: &[P], within: f64) -> bool {
    a.len() == b.len()
        && b.iter()
            .all(|&q| a.iter().any(|&p| distance(p, q) <= within))
}

/// The same ring: from any start, either way round.
fn same_ring(a: &[P], b: &[P], within: f64) -> bool {
    let n = a.len();
    n == b.len()
        && (0..n).any(|s| {
            (0..n).all(|k| distance(a[(s + k) % n], b[k]) <= within)
                || (0..n).all(|k| distance(a[(s + n - k) % n], b[k]) <= within)
        })
}

fn transforms(m: &Model) -> Vec<[f64; 13]> {
    containers(m)
        .into_iter()
        .flat_map(|c| m.instances(c).collect::<Vec<_>>())
        .map(|i| m.instance(i).expect("an instance").transform().0)
        .collect()
}

fn names(m: &Model) -> [Vec<String>; 3] {
    [
        m.definitions()
            .map(|d| m.definition(d).expect("a definition").name().to_string())
            .collect(),
        m.layers()
            .map(|l| m.layer(l).expect("a layer").name().to_string())
            .collect(),
        m.materials()
            .map(|x| m.material(x).expect("a material").name().to_string())
            .collect(),
    ]
}

/// The distance from an arc's start to the nearer free end of its edges.
fn off_chain(m: &Model, edges: &[EdgeId], arc: &CurveArc) -> f64 {
    let mut uses = std::collections::HashMap::new();
    for &e in edges {
        for v in m.edge(e).expect("an edge").ends() {
            *uses.entry(v).or_insert(0) += 1;
        }
    }
    let (s, c) = arc.start_rad.sin_cos();
    let start: P = std::array::from_fn(|k| arc.center[k] + arc.x_axis[k] * c + arc.y_axis[k] * s);
    uses.iter()
        .filter(|x| *x.1 == 1)
        .map(|x| distance(m.vertex(*x.0).expect("a vertex").point(), start))
        .fold(f64::INFINITY, f64::min)
}

fn non_finite_point(anchor: &Anchor) -> bool {
    matches!(anchor, Anchor::Point(p) if p.iter().any(|x| !x.is_finite()))
}

/// Whether the condition of a case is there, and what was measured.
fn present(case: Case, m: &Model) -> (bool, String) {
    let mut detail = String::new();
    let yes = match case {
        Case::NonPlanar(by, x) => {
            let want = lifted(by, x);
            for (outer, ..) in faces(m) {
                let z = outer.iter().map(|p| p[2]).fold(0.0, f64::max);
                let _ = write!(
                    detail,
                    "face of {} vertices, greatest z {z:e}; ",
                    outer.len()
                );
            }
            faces(m).iter().any(|f| same_points(&f.0, &want, 1e-9))
        }
        Case::SelfCrossing => faces(m).len() == 1 && same_ring(&faces(m)[0].0, &BOWTIE, 1e-9),
        Case::Hole(across) => faces(m)
            .iter()
            .any(|f| f.1.len() == 1 && same_points(&f.1[0], &hole(across), 1e-9)),
        Case::Duplicate(_) => {
            let want = square_at(0.0, 0.0);
            let n = faces(m)
                .iter()
                .filter(|f| same_points(&f.0, &want, 1e-9))
                .count();
            let _ = write!(detail, "{n} faces on the square");
            n >= 2
        }
        Case::ShortEdge(d) => {
            let mut shortest = f64::INFINITY;
            let mut found = false;
            for c in containers(m) {
                for e in m.edges(c) {
                    let [a, b] = m.edge(e).expect("an edge").ends();
                    let p = |v| m.vertex(v).expect("a vertex").point();
                    let length = distance(p(a), p(b));
                    shortest = shortest.min(length);
                    found |= (length - d).abs() <= 1e-12;
                }
            }
            let _ = write!(detail, "shortest edge {shortest:e} in");
            found
        }
        Case::ZeroEdge => containers(m).into_iter().any(|c| {
            m.edges(c).any(|e| {
                let [a, b] = m.edge(e).expect("an edge").ends();
                a == b
            })
        }),
        Case::CoincidentVertices => containers(m).into_iter().any(|c| {
            let points: Vec<P> = m
                .vertices(c)
                .map(|v| m.vertex(v).expect("a vertex").point())
                .collect();
            points
                .iter()
                .enumerate()
                .any(|(i, p)| points[i + 1..].contains(p))
        }),
        Case::NoArea => faces(m)
            .iter()
            .any(|f| f.0.len() == 3 && f.0.iter().all(|p| p[1].abs() <= 1e-9 && p[0] >= 49.0)),
        Case::Normal(degrees) => {
            let want = tilted(degrees);
            for f in faces(m) {
                let _ = write!(detail, "normal {:?}; ", f.2);
            }
            faces(m).iter().any(|f| distance(f.2, want) <= 1e-12)
        }
        Case::NanTransform => transforms(m)
            .iter()
            .any(|t| t.iter().any(|x| !x.is_finite())),
        Case::NanGuide => containers(m).into_iter().any(|c| {
            m.guides(c).any(|g| {
                let g = m.guide(g).expect("a guide");
                g.point().iter().any(|x| !x.is_finite())
            })
        }),
        Case::InfiniteEye => {
            let eye = m.camera().map(|c| c.eye);
            let _ = write!(detail, "eye {eye:?}");
            eye.is_some_and(|e| e.iter().any(|x| !x.is_finite()))
        }
        Case::NanVertex => containers(m).into_iter().any(|c| {
            m.vertices(c).any(|v| {
                let v = m.vertex(v).expect("a vertex");
                v.point().iter().any(|x| !x.is_finite())
            })
        }),
        Case::Singular(_) | Case::Mirrored => {
            let want = match case {
                Case::Singular(all) => singular(all),
                _ => MIRRORED,
            };
            let all = transforms(m);
            let _ = write!(detail, "transforms {all:?}");
            all.iter()
                .any(|t| t.iter().zip(want).all(|(a, b)| (a - b).abs() <= 1e-9))
        }
        Case::SelfPlacement => m.definitions().any(|d| {
            m.instances(Entities::Definition(d))
                .any(|i| m.instance(i).expect("an instance").definition() == Some(d))
        }),
        Case::NameCharacters => {
            let all = names(m);
            let _ = write!(detail, "names {all:?}");
            let mut want = BAD_NAMES.map(String::from);
            // The archive container keeps a material's name in XML, which
            // cannot carry U+0001: the writer leaves it out there.
            if m.container() == Container::Archive {
                want[2] = want[2].replace('\u{1}', "");
            }
            (0..3).all(|k| all[k].contains(&want[k]))
        }
        Case::DuplicateName => {
            let all = names(m);
            let _ = write!(detail, "names {all:?}");
            (0..3).all(|k| all[k].iter().filter(|n| *n == TWIN_NAMES[k]).count() >= 2)
        }
        Case::ZeroSize => {
            let sizes: Vec<[f64; 2]> = m
                .materials()
                .filter_map(|x| m.material(x).expect("a material").texture())
                .map(|t| t.size())
                .collect();
            let _ = write!(detail, "texture sizes {sizes:?}");
            sizes.contains(&[0.0, 0.0])
        }
        Case::ZeroGuide => containers(m).into_iter().any(|c| {
            m.guides(c)
                .any(|g| m.guide(g).expect("a guide").direction() == [0.0; 3])
        }),
        Case::ZeroPlane => containers(m).into_iter().any(|c| {
            m.section_planes(c).any(|s| {
                let s = m.section_plane(s).expect("a section plane");
                let [a, b, c, _] = s.plane();
                [a, b, c] == [0.0; 3]
            })
        }),
        Case::ArcOffChain | Case::ArcNotCircular(_) | Case::ArcRadius => {
            let (_, x, y, r) = arc_as_given(case);
            let mut found = false;
            for c in containers(m) {
                for id in m.curves(c) {
                    let curve = m.curve(id).expect("a curve");
                    let edges = curve.edges();
                    let Some(arc) = curve.arc() else {
                        let _ = write!(detail, "plain curve of {} edges; ", edges.len());
                        continue;
                    };
                    let off = off_chain(m, &edges, &arc);
                    let _ = write!(
                        detail,
                        "arc of {} edges, center {:?}, x {:?}, y {:?}, radius {}, \
                         start {off:e} in off the chain; ",
                        edges.len(),
                        arc.center,
                        arc.x_axis,
                        arc.y_axis,
                        arc.radius
                    );
                    found |= edges.len() == SEGMENTS
                        && match case {
                            Case::ArcOffChain => off > 1e-6,
                            Case::ArcRadius => (arc.radius - r).abs() <= 1e-9 * r,
                            _ => distance(arc.x_axis, x) <= 1e-9 && distance(arc.y_axis, y) <= 1e-9,
                        };
                }
            }
            found
        }
        Case::ArcStart(start) => {
            let chain = half_chain(start);
            let mut found = false;
            for c in containers(m) {
                for id in m.curves(c) {
                    let curve = m.curve(id).expect("a curve");
                    // In file order, which the condition is about.
                    let ends: Vec<[P; 2]> = m
                        .edges(c)
                        .filter(|&e| m.edge(e).expect("an edge").curve() == Some(id))
                        .map(|e| {
                            let ends = m.edge(e).expect("an edge").ends();
                            ends.map(|v| m.vertex(v).expect("a vertex").point())
                        })
                        .collect();
                    let Some(arc) = curve.arc() else {
                        let _ = write!(detail, "plain curve of {} edges; ", ends.len());
                        continue;
                    };
                    let _ = write!(
                        detail,
                        "arc from {} to {}, center {:?}, x {:?}, y {:?}, edges {ends:?}; ",
                        arc.start_rad, arc.end_rad, arc.center, arc.x_axis, arc.y_axis
                    );
                    found |= ends.len() + 1 == chain.len()
                        && ends
                            .iter()
                            .zip(chain.windows(2))
                            .all(|(e, want)| same_points(e, want, 1e-6));
                }
            }
            found
        }
        Case::Down => {
            for f in faces(m) {
                let _ = write!(detail, "normal {:?}; ", f.2);
            }
            faces(m)
                .iter()
                .any(|f| distance(f.2, [0.0, 0.0, -1.0]) <= 1e-12)
        }
        Case::NanUp => {
            let up = m.camera().map(|c| c.up);
            let _ = write!(detail, "up {up:?}");
            up.is_some_and(|u| u.iter().any(|x| !x.is_finite()))
        }
        Case::NanTextureSize => {
            let sizes: Vec<[f64; 2]> = m
                .materials()
                .filter_map(|x| m.material(x).expect("a material").texture())
                .map(|t| t.size())
                .collect();
            let _ = write!(detail, "texture sizes {sizes:?}");
            sizes.iter().flatten().any(|x| !x.is_finite())
        }
        Case::NanDimension => {
            let anchors: Vec<Anchor> = containers(m)
                .into_iter()
                .flat_map(|c| m.dimensions(c).collect::<Vec<_>>())
                .flat_map(|d| {
                    let d = m.dimension(d).expect("a dimension");
                    [d.start(), d.end()]
                })
                .collect();
            let _ = write!(detail, "dimension anchors {anchors:?}");
            anchors.iter().any(non_finite_point)
        }
        Case::NanText => {
            let anchors: Vec<Anchor> = containers(m)
                .into_iter()
                .flat_map(|c| m.texts(c).collect::<Vec<_>>())
                .map(|t| m.text(t).expect("a text").anchor())
                .collect();
            let _ = write!(detail, "text anchors {anchors:?}");
            anchors.iter().any(non_finite_point)
        }
        Case::Square | Case::Box => {
            let n = counts(m);
            let want = if case == Case::Box {
                (8, 12, 6)
            } else {
                (4, 4, 1)
            };
            (n.vertices, n.edges, n.faces) == want
        }
    };
    (yes, detail)
}

// ---- files -----------------------------------------------------------

/// A 2 by 2 checker as a PNG, its pixels in one stored deflate block.
fn png() -> Vec<u8> {
    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0u32, |mut c, &b| {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
            }
            c
        })
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let body = [kind.as_slice(), data].concat();
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    }
    let rows: [u8; 14] = [0, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255];
    let (a, b) = rows.iter().fold((1u32, 0u32), |(a, b), &x| {
        let a = (a + u32::from(x)) % 65521;
        (a, (b + a) % 65521)
    });
    let mut zlib = vec![0x78, 0x01, 0x01, 14, 0, !14, 0xFF];
    zlib.extend(rows);
    zlib.extend(((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &[0, 0, 0, 2, 0, 0, 0, 2, 8, 2, 0, 0, 0]);
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// SHA-256 (FIPS 180-4) in hex.
fn sha256(data: &[u8]) -> String {
    let primes: Vec<u32> = (2u32..)
        .filter(|n| (2..*n).take_while(|d| d * d <= *n).all(|d| n % d != 0))
        .take(64)
        .collect();
    let frac = |x: f64| ((x - x.floor()) * 4_294_967_296.0) as u32;
    let k: Vec<u32> = primes.iter().map(|&p| frac(f64::from(p).cbrt())).collect();
    let mut h: [u32; 8] = std::array::from_fn(|i| frac(f64::from(primes[i]).sqrt()));
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend((data.len() as u64 * 8).to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes(word.try_into().expect("4 bytes"));
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let [a, b, c, d, e, f, g, last] = v;
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = last
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g];
        }
        for (x, y) in h.iter_mut().zip(v) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

fn counts_json(n: &Counts) -> serde_json::Value {
    serde_json::json!({
        "vertices": n.vertices,
        "edges": n.edges,
        "faces": n.faces,
        "curves": n.curves,
        "instances": n.instances,
        "definitions": n.definitions,
    })
}

// ---- the probes of unrecognized content (design D8) ------------------

/// The source of the D8 probes: the smallest file of `corpus/2027`.
const D8_SOURCE: &str = "corpus/2027/n-style-edge-colour-restored.skp";
/// The entry the `d8-entry` probe adds.
const D8_ENTRY: &str = "extra/unknown.bin";
/// The record the `d8-record` probe adds, last under `0x01f4`, and the
/// `d8-meta` probe last under the top record of `meta/meta.dat`.
const D8_RECORD: u16 = 0x7fff;
/// The entry the `d8-meta` probe changes.
const D8_META: &str = "meta/meta.dat";

#[derive(Debug, Clone, Copy, PartialEq)]
enum D8 {
    Control,
    Entry,
    Record,
    Meta,
}

/// The D8 probes: name, kind, how made, the condition as written.
fn d8_probes() -> [(&'static str, &'static str, &'static str, D8, String); 4] {
    [
        (
            "d8-control",
            "Control",
            "corpus file, unmodified",
            D8::Control,
            format!("{D8_SOURCE}, byte for byte"),
        ),
        (
            "d8-entry",
            "Unrecognized",
            "raw",
            D8::Entry,
            format!("added entry {D8_ENTRY}, 16 bytes 00..0f"),
        ),
        (
            "d8-record",
            "Unrecognized",
            "raw",
            D8::Record,
            format!("added child {D8_RECORD:#06x}, 4 bytes 01 02 03 04, last under 0x01f4"),
        ),
        (
            "d8-meta",
            "Unrecognized",
            "raw",
            D8::Meta,
            format!("added child {D8_RECORD:#06x}, 4 bytes 01 02 03 04, last under the top record 0x0064 of {D8_META}"),
        ),
    ]
}

/// The bytes of a D8 probe.
fn d8_bytes(which: D8) -> Result<Vec<u8>, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(D8_SOURCE);
    let source = std::fs::read(&path).map_err(|e| format!("{D8_SOURCE}: {e}"))?;
    let mut doc = ArchiveDocument::open(&source).map_err(|e| e.to_string())?;
    match which {
        D8::Control => return Ok(source),
        D8::Entry => doc.set_entry(D8_ENTRY, (0u8..16).collect()),
        D8::Record => {
            let mut top = doc.tree().map_err(|e| e.to_string())?;
            if let Some(kids) = top.children_mut() {
                kids.push(Record::leaf(D8_RECORD, vec![1, 2, 3, 4]));
            }
            doc.set_tree(&top);
        }
        D8::Meta => {
            let mut meta = doc.entry(D8_META).ok_or("no meta.dat")?.to_vec();
            let added = Record::leaf(D8_RECORD, vec![1, 2, 3, 4]).to_bytes();
            // The top record is the whole entry; its length grows.
            let length = (meta.len() - 6 + added.len()) as u32;
            meta.extend(added);
            meta[2..6].copy_from_slice(&length.to_le_bytes());
            doc.set_entry(D8_META, meta);
        }
    }
    doc.write().map_err(|e| e.to_string())
}

/// Whether `file` holds the addition of a D8 probe; a control's condition is
/// that it reads whole.
fn d8_present(which: D8, file: &[u8]) -> bool {
    let Ok(mut doc) = ArchiveDocument::open(file) else {
        return false;
    };
    match which {
        D8::Control => Model::parse(file).is_ok_and(|m| !m.read_in_part()),
        D8::Entry => doc.entry(D8_ENTRY).is_some(),
        D8::Record => doc
            .tree()
            .is_ok_and(|top| top.children().iter().any(|r| r.tag == D8_RECORD)),
        D8::Meta => doc.entry(D8_META).is_some_and(meta_holds_added),
    }
}

/// Whether a child of the top record of `meta.dat` has the added tag.
fn meta_holds_added(meta: &[u8]) -> bool {
    let mut rest = meta.get(6..).unwrap_or_default();
    while let [a, b, c, d, e, f, tail @ ..] = rest {
        if u16::from_le_bytes([*a, *b]) == D8_RECORD {
            return true;
        }
        let length = u32::from_le_bytes([*c, *d, *e, *f]) as usize;
        rest = tail.get(length..).unwrap_or_default();
    }
    false
}

/// The manifest entries of the D8 probes, each written to `dir`; `observed`
/// gives the observations an earlier manifest recorded.
fn write_d8(
    dir: &std::path::Path,
    observed: impl Fn(&str) -> Option<serde_json::Value>,
) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    for (base, kind, made, which, detail) in d8_probes() {
        let name = format!("{base}-latest");
        let mut entry = serde_json::json!({
            "name": name,
            "kind": kind,
            "round": "D8",
            "release": "latest",
            "made": made,
            "written": false,
            "file": null,
            "sha256": null,
            "bytes": null,
            "counts": null,
            "present_as_written": null,
            "detail_as_written": null,
            "notes": [],
            "error": null,
            "observations": { "make2017": null, "web": null },
        });
        if let Some(seen) = observed(&name) {
            entry["observations"] = seen;
        }
        let made = d8_bytes(which).and_then(|b| match Model::parse(&b) {
            Ok(m) => Ok((b, m)),
            Err(e) => Err(e.to_string()),
        });
        match made {
            Ok((bytes, m)) if d8_present(which, &bytes) => {
                let file = format!("{name}.skp");
                std::fs::write(dir.join(&file), &bytes).expect("write the probe");
                entry["written"] = true.into();
                entry["file"] = file.into();
                entry["sha256"] = sha256(&bytes).into();
                entry["bytes"] = bytes.len().into();
                entry["counts"] = counts_json(&counts(&m));
                entry["present_as_written"] = true.into();
                entry["detail_as_written"] = detail.into();
            }
            Ok(_) => entry["error"] = "not written: the file does not hold the condition".into(),
            Err(e) => entry["error"] = e.into(),
        }
        out.push(entry);
    }
    out
}

fn write(dir: &str) {
    let dir = std::path::Path::new(dir);
    std::fs::create_dir_all(dir).expect("the directory");
    let mut entries = Vec::new();
    let mut refused = 0;
    // Observations recorded in an earlier manifest outlast a new run.
    let earlier: serde_json::Value = std::fs::read_to_string(dir.join("manifest.json"))
        .map(|text| serde_json::from_str(&text).expect("the earlier manifest is json"))
        .unwrap_or_default();
    let observed = |name: &str| {
        let all = earlier["probes"].as_array()?;
        let probe = all.iter().find(|p| p["name"] == name)?;
        probe.get("observations").cloned()
    };
    for probe in probes() {
        for (ending, release) in releases(probe.case) {
            let name = format!("{}-{ending}", probe.name);
            let options = WriteOptions::new()
                .release(release)
                .env(WriteEnv::new(0, 0))
                .unchecked();
            let mut entry = serde_json::json!({
                "name": name,
                "kind": probe.kind,
                "round": probe.round,
                "release": ending,
                "made": null,
                "written": false,
                "file": null,
                "sha256": null,
                "bytes": null,
                "counts": null,
                "present_as_written": null,
                "detail_as_written": null,
                "notes": [],
                "error": null,
                "observations": { "make2017": null, "web": null },
            });
            if let Some(seen) = observed(&name) {
                entry["observations"] = seen;
            }
            if let Some(reason) = unwritten(probe.case) {
                refused += 1;
                entry["error"] = reason.into();
                entries.push(entry);
                continue;
            }
            let written = build(probe.case).and_then(|(m, public)| {
                entry["made"] = if public { "public API" } else { "raw" }.into();
                m.to_bytes(&options)
            });
            match written {
                Ok(written) => {
                    let bytes = written.bytes;
                    let notes: Vec<String> = written
                        .notes
                        .iter()
                        .map(|n| n.message().to_string())
                        .collect();
                    entry["notes"] = notes.into();
                    let back = Model::parse(&bytes).map(|m| {
                        let (yes, detail) = present(probe.case, &m);
                        entry["counts"] = counts_json(&counts(&m));
                        entry["present_as_written"] = yes.into();
                        entry["detail_as_written"] = detail.into();
                        yes && !m.read_in_part()
                    });
                    // A file that does not hold the condition is no probe
                    // of it.
                    if matches!(back, Ok(true)) {
                        let file = format!("{name}.skp");
                        std::fs::write(dir.join(&file), &bytes).expect("write the probe");
                        entry["written"] = true.into();
                        entry["file"] = file.into();
                        entry["sha256"] = sha256(&bytes).into();
                        entry["bytes"] = bytes.len().into();
                    } else {
                        refused += 1;
                        entry["error"] = match back {
                            Ok(_) => {
                                "not written: the writer's file does not hold the condition".into()
                            }
                            Err(e) => format!("not written: not read back: {e}").into(),
                        };
                    }
                }
                Err(e) => {
                    refused += 1;
                    entry["error"] = e.to_string().into();
                }
            }
            entries.push(entry);
        }
    }
    let d8 = write_d8(dir, observed);
    refused += d8.iter().filter(|e| e["written"] != true).count();
    entries.extend(d8);
    // Rows of the acceptance model's files and of uploads written once are
    // recorded by hand.
    let recorded = earlier["probes"].as_array().cloned().unwrap_or_default();
    let recorded = recorded
        .into_iter()
        .filter(|p| p["made"] == ACCEPTANCE || p["made"] == UPLOAD);
    let generated = entries.len();
    entries.extend(recorded);
    let kept = entries.len() - generated;
    let total = entries.len();
    let manifest = serde_json::json!({ "probes": entries });
    let text = serde_json::to_string_pretty(&manifest).expect("json") + "\n";
    std::fs::write(dir.join("manifest.json"), text).expect("write the manifest");
    println!(
        "{} written, {refused} not written, {kept} kept",
        total - refused - kept
    );
}

fn check(manifest: &str, name: &str, file: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(manifest).map_err(|e| format!("{manifest}: {e}"))?;
    let listed: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{manifest}: {e}"))?;
    let name = name.trim_end_matches(".skp");
    let base = name
        .strip_suffix("-2017")
        .or_else(|| name.strip_suffix("-latest"))
        .unwrap_or(name);
    let held = listed["probes"].as_array().is_some_and(|all| {
        all.iter().any(|p| {
            p["name"]
                .as_str()
                .is_some_and(|n| n == name || n.rsplit_once('-').is_some_and(|x| x.0 == name))
        })
    });
    if base == "built-every-kind" {
        if !held {
            return Err(format!("no probe {name} in {manifest}"));
        }
        return check_classification(file);
    }
    if let Some((.., which, _)) = d8_probes().into_iter().find(|p| p.0 == base) {
        if !held {
            return Err(format!("no probe {name} in {manifest}"));
        }
        return check_d8(which, file);
    }
    let probe = probes().into_iter().find(|p| p.name == base);
    let (true, Some(probe)) = (held, probe) else {
        return Err(format!("no probe {name} in {manifest}"));
    };
    let m = match Model::read(file) {
        Ok(m) if !m.read_in_part() => m,
        Ok(_) => {
            println!("unreadable");
            return Err(format!("{file}: read in part only"));
        }
        Err(e) => {
            println!("unreadable");
            return Err(format!("{file}: {e}"));
        }
    };
    let n = counts(&m);
    println!(
        "vertices {} edges {} faces {} curves {} instances {} definitions {}",
        n.vertices, n.edges, n.faces, n.curves, n.instances, n.definitions
    );
    let (yes, detail) = present(probe.case, &m);
    if !detail.is_empty() {
        println!("{detail}");
    }
    println!("{}", if yes { "present" } else { "absent" });
    Ok(())
}

/// The `made` value of a row recorded from a file of the acceptance example.
const ACCEPTANCE: &str = "examples/acceptance.rs";

/// The `made` value of a row recorded from a file written once and uploaded.
const UPLOAD: &str = "recorded upload";

/// `check` of the acceptance model's row: the counts, and whether `file`
/// holds a classification schema.
fn check_classification(file: &str) -> Result<(), String> {
    let m = match Model::read(file) {
        Ok(m) if !m.read_in_part() => m,
        Ok(_) => {
            println!("unreadable");
            return Err(format!("{file}: read in part only"));
        }
        Err(e) => {
            println!("unreadable");
            return Err(format!("{file}: {e}"));
        }
    };
    let n = counts(&m);
    println!(
        "vertices {} edges {} faces {} curves {} instances {} definitions {}",
        n.vertices, n.edges, n.faces, n.curves, n.instances, n.definitions
    );
    let yes = m.classifications().next().is_some();
    println!("{}", if yes { "present" } else { "absent" });
    Ok(())
}

/// `check` of a D8 probe: the counts, and whether `file` holds its addition.
fn check_d8(which: D8, file: &str) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let m = match Model::parse(&bytes) {
        Ok(m) if !m.read_in_part() => m,
        Ok(_) => {
            println!("unreadable");
            return Err(format!("{file}: read in part only"));
        }
        Err(e) => {
            println!("unreadable");
            return Err(format!("{file}: {e}"));
        }
    };
    let n = counts(&m);
    println!(
        "vertices {} edges {} faces {} curves {} instances {} definitions {}",
        n.vertices, n.edges, n.faces, n.curves, n.instances, n.definitions
    );
    let yes = d8_present(which, &bytes);
    println!("{}", if yes { "present" } else { "absent" });
    Ok(())
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["write", dir] => write(dir),
        ["check", manifest, name, file] => {
            if let Err(e) = check(manifest, name, file) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("usage: probes write DIR | probes check MANIFEST NAME FILE");
            std::process::exit(2);
        }
    }
}
