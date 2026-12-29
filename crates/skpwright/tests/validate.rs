//! `Model::validate`: one test per probe condition (design D3, D4, D5),
//! the order of findings, and the effect per release.
//!
//! The effects are what SketchUp was seen to do with each probe file.
#![cfg(feature = "unstable")]

use std::f64::consts::{FRAC_PI_2, FRAC_PI_3};

use skpwright::unstable::raw::{GeometryRun, Material, MeshEdge, MeshFace, RawModel};
use skpwright::{
    Camera, Color, CurveArc, DefinitionId, DefinitionKind, EdgeId, Effect, Entities, EntityId,
    Finding, FindingKind, GuideData, InstanceId, Model, OwnerId, Release, Subject, Transform,
    WriteEnv, WriteOptions, METERS_PER_INCH,
};

use Effect::{Altered, Kept, NotObserved, Refused};

/// The edge of the square and the box, inches.
const L: f64 = 39.37;
/// The number of edges of an arc.
const SEGMENTS: usize = 12;
/// A face is reported when a vertex lies further than this from its plane.
const PLANE_THRESHOLD_IN: f64 = 1e-3;
/// An edge shorter than this is reported.
const SHORT_THRESHOLD_IN: f64 = 1e-2;
/// The threshold of `NormalDisagrees` is not settled; it lies under this.
const NORMAL_THRESHOLD_BOUND_DEG: f64 = 1.0;

type P = [f64; 3];

const ROOT: Entities = Entities::Root;

// ---- helpers ---------------------------------------------------------

fn square_at(x: f64, z: f64) -> [P; 4] {
    [[x, 0.0, z], [x + L, 0.0, z], [x + L, L, z], [x, L, z]]
}

fn square() -> [P; 4] {
    square_at(0.0, 0.0)
}

fn lifted(by: f64, x: f64) -> [P; 4] {
    let mut q = square_at(x, 0.0);
    q[2][2] = by;
    q
}

fn with_square() -> Model {
    let mut m = Model::new();
    m.add_face(ROOT, &square(), &[]).unwrap();
    m
}

fn raw_edit(m: Model, edit: impl FnOnce(&mut RawModel)) -> Model {
    let mut raw = m.into_raw();
    edit(&mut raw);
    Model::from_raw(raw)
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

fn vertex_at(run: &GeometryRun, p: P) -> usize {
    let want = p.map(|x| x * METERS_PER_INCH);
    run.mesh
        .vertices
        .iter()
        .position(|v| (0..3).all(|k| (v[k] - want[k]).abs() < 1e-9))
        .expect("a vertex")
}

fn of_kind(all: &[Finding], kind: FindingKind) -> Vec<&Finding> {
    all.iter().filter(|f| f.kind == kind).collect()
}

/// Every finding of `m` is of `kind`, there is at least one, and each has
/// the two effects and a message.
#[track_caller]
fn only(m: &Model, kind: FindingKind, stream: Effect, archive: Effect) -> Vec<Finding> {
    let all = m.validate();
    assert!(!all.is_empty(), "no finding, expected {kind:?}");
    for f in &all {
        assert_eq!(f.kind, kind, "{all:#?}");
        assert_eq!((f.in_stream, f.in_archive), (stream, archive), "{f:?}");
        assert!(!f.message.is_empty(), "{f:?}");
    }
    all
}

#[track_caller]
fn single(m: &Model, kind: FindingKind, stream: Effect, archive: Effect) -> Finding {
    let mut all = only(m, kind, stream, archive);
    assert_eq!(all.len(), 1, "{all:#?}");
    all.remove(0)
}

#[track_caller]
fn none(m: &Model) {
    let all = m.validate();
    assert!(all.is_empty(), "{all:#?}");
}

fn first_face(m: &Model) -> Subject {
    Subject::Owner(OwnerId::Face(m.faces(ROOT).next().expect("a face")))
}

fn face_subjects(m: &Model) -> Vec<Subject> {
    m.faces(ROOT)
        .map(|f| Subject::Owner(OwnerId::Face(f)))
        .collect()
}

fn entity(within: Entities, id: EntityId) -> Subject {
    Subject::Entity { within, id }
}

fn add_box(m: &mut Model, within: Entities) {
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
        m.add_face(within, &face, &[]).unwrap();
    }
}

/// A definition holding the square, placed once in the root.
fn placed_square(m: &mut Model, name: &str, t: Transform) -> (DefinitionId, InstanceId) {
    let d = m.add_definition(name, DefinitionKind::Component).unwrap();
    m.add_face(Entities::Definition(d), &square(), &[]).unwrap();
    let i = m.add_instance(ROOT, d, t).unwrap();
    (d, i)
}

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
        let mut body = kind.to_vec();
        body.extend(data);
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    // A zlib stream of one stored block: the filter byte and one red pixel.
    let data = [0x78, 0x01, 0x01, 4, 0, 0xfb, 0xff, 0, 255, 0, 0, 3, 1, 1, 0];
    chunk(&mut out, b"IDAT", &data);
    chunk(&mut out, b"IEND", &[]);
    out
}

// ---- controls --------------------------------------------------------

#[test]
fn a_new_model_has_no_finding() {
    none(&Model::new());
}

#[test]
fn the_controls_have_no_finding() {
    none(&with_square());
    let mut m = Model::new();
    add_box(&mut m, ROOT);
    none(&m);
    let mut m = Model::new();
    let d = m
        .add_definition("Probe", DefinitionKind::Component)
        .unwrap();
    add_box(&mut m, Entities::Definition(d));
    let mirrored = [
        -1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 80.0, 0.0, 0.0, 1.0,
    ];
    m.add_instance(ROOT, d, Transform(mirrored)).unwrap();
    none(&m);
}

#[test]
fn a_hole_inside_its_face_has_no_finding() {
    let mut m = Model::new();
    let hole = [
        [10.0, 10.0, 0.0],
        [20.0, 10.0, 0.0],
        [20.0, 20.0, 0.0],
        [10.0, 20.0, 0.0],
    ];
    m.add_face(ROOT, &square(), &[&hole]).unwrap();
    none(&m);
}

// ---- P01 -------------------------------------------------------------

#[test]
fn p01_a_lift_up_to_the_threshold_is_not_reported() {
    for (by, x) in [(1e-6, 0.0), (1e-4, 0.0), (1e-3, 0.0), (1e-3, 1e6)] {
        assert!(by <= PLANE_THRESHOLD_IN);
        let mut m = Model::new();
        m.add_face(ROOT, &lifted(by, x), &[]).unwrap();
        none(&m);
    }
}

#[test]
fn p01_a_face_that_is_not_planar_is_altered_in_both() {
    for (by, x) in [(1e-2, 0.0), (0.1, 0.0), (1.0, 0.0), (1e-2, 1e6)] {
        let mut m = Model::new();
        m.add_face(ROOT, &lifted(by, x), &[]).unwrap();
        let f = single(&m, FindingKind::NonPlanarFace, Altered, Altered);
        assert_eq!(f.subject, first_face(&m), "lift {by} at {x}");
    }
}

// ---- P02 to P04 ------------------------------------------------------

#[test]
fn p02_a_self_crossing_loop_is_kept() {
    let mut m = Model::new();
    let bowtie = [
        [0.0, 0.0, 0.0],
        [L, L, 0.0],
        [L, 0.0, 0.0],
        [0.0, 20.0, 0.0],
    ];
    m.add_face(ROOT, &bowtie, &[]).unwrap();
    let f = single(&m, FindingKind::SelfCrossingLoop, Kept, Kept);
    assert_eq!(f.subject, first_face(&m));
}

#[test]
fn p03_a_hole_outside_its_face_is_kept() {
    for (x0, x1) in [(50.0, 60.0), (30.0, 50.0)] {
        let hole = [
            [x0, 10.0, 0.0],
            [x1, 10.0, 0.0],
            [x1, 20.0, 0.0],
            [x0, 20.0, 0.0],
        ];
        let mut m = Model::new();
        m.add_face(ROOT, &square(), &[&hole]).unwrap();
        let f = single(&m, FindingKind::HoleOutsideFace, Kept, Kept);
        assert_eq!(f.subject, first_face(&m), "hole from {x0}");
    }
}

/// Every hole vertex off the outer loop is tested: here the first is inside
/// and a later one lies 2 in outside, and the hole meets the boundary at its
/// own vertices, so no edge crosses it.
#[test]
fn p03_a_later_hole_vertex_outside_is_reported() {
    let outer = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let hole = [
        [5.0, 5.0, 0.0],
        [10.0, 4.0, 0.0],
        [12.0, 5.0, 0.0],
        [10.0, 6.0, 0.0],
    ];
    let mut m = Model::new();
    m.add_face(ROOT, &outer, &[&hole]).unwrap();
    let f = single(&m, FindingKind::HoleOutsideFace, Kept, Kept);
    assert_eq!(f.subject, first_face(&m));
}

/// The lobes of a symmetric bow-tie cancel, so its Newell sum is zero. Its
/// edges cross all the same.
#[test]
fn p02_a_self_crossing_loop_without_net_area_is_reported() {
    let m = raw_edit(with_square(), |raw| {
        let run = root(raw);
        let pid = spare_pid(run);
        let points = [[50.0, 0.0], [60.0, 10.0], [60.0, 0.0], [50.0, 10.0]];
        let v: Vec<u32> = (0..4)
            .map(|k| {
                let [x, y] = points[k];
                put_vertex(run, [x, y, 0.0], pid + k as u32)
            })
            .collect();
        for k in 0..4 {
            put_edge(run, v[k], v[(k + 1) % 4], pid + 4 + k as u32);
        }
        run.mesh.faces.push(MeshFace {
            pid: pid + 8,
            outer: v,
            normal: [0.0, 0.0, 1.0],
            ..Default::default()
        });
    });
    let all = m.validate();
    let found = of_kind(&all, FindingKind::SelfCrossingLoop);
    assert_eq!(found.len(), 1, "{all:#?}");
    assert_eq!((found[0].in_stream, found[0].in_archive), (Kept, Kept));
    assert_eq!(found[0].subject, face_subjects(&m)[1]);
}

#[test]
fn p04_a_duplicate_face_is_kept() {
    for reversed in [false, true] {
        let mut m = with_square();
        let mut again = square();
        if reversed {
            again.reverse();
        }
        m.add_face(ROOT, &again, &[]).unwrap();
        let faces = face_subjects(&m);
        for f in only(&m, FindingKind::DuplicateFace, Kept, Kept) {
            assert!(faces.contains(&f.subject), "{f:?}");
        }
    }
}

// ---- P05, P06, P07, P08 ----------------------------------------------

fn short_edge(d: f64) -> (Model, EdgeId) {
    let mut m = with_square();
    let e = m.add_edge(ROOT, [L, 0.0, 0.0], [L + d, 0.0, 0.0]).unwrap();
    (m, e)
}

#[test]
fn p05_a_short_edge_is_altered_in_the_stream_and_kept_in_the_archive() {
    for d in [1e-9, 1e-6, 1e-4, 1e-3] {
        assert!(d < SHORT_THRESHOLD_IN);
        let (m, e) = short_edge(d);
        let f = single(&m, FindingKind::ShortEdge, Altered, Kept);
        assert_eq!(f.subject, Subject::Owner(OwnerId::Edge(e)), "{d}");
    }
}

/// The probe of 1e-2 in measures 9.99999999999801e-3 in, which SketchUp
/// kept: it is at the threshold, not under it.
#[test]
fn p05_an_edge_at_the_threshold_is_not_reported() {
    none(&short_edge(SHORT_THRESHOLD_IN).0);
    none(&short_edge(2.0 * SHORT_THRESHOLD_IN).0);
}

#[test]
fn p06_a_zero_length_edge_is_altered_in_both() {
    let m = raw_edit(with_square(), |raw| {
        let run = root(raw);
        let v = vertex_at(run, [L, 0.0, 0.0]) as u32;
        let pid = spare_pid(run);
        put_edge(run, v, v, pid);
    });
    let zero = m
        .edges(ROOT)
        .find(|&e| {
            let [a, b] = m.edge(e).unwrap().ends();
            a == b
        })
        .unwrap();
    let all = m.validate();
    let found = of_kind(&all, FindingKind::ZeroLengthEdge);
    assert_eq!(found.len(), 1, "{all:#?}");
    assert_eq!(
        (found[0].in_stream, found[0].in_archive),
        (Altered, Altered)
    );
    assert_eq!(found[0].subject, Subject::Owner(OwnerId::Edge(zero)));
    assert!(
        all.iter()
            .all(|f| matches!(f.kind, FindingKind::ZeroLengthEdge | FindingKind::ShortEdge)),
        "{all:#?}"
    );
}

#[test]
fn p07_coincident_vertices_are_kept() {
    let m = raw_edit(with_square(), |raw| {
        let run = root(raw);
        let pid = spare_pid(run);
        let twin = put_vertex(run, [L, 0.0, 0.0], pid);
        let far = put_vertex(run, [2.0 * L, 0.0, 0.0], pid + 1);
        put_edge(run, twin, far, pid + 2);
    });
    let twins: Vec<Subject> = m
        .vertices(ROOT)
        .filter(|&v| m.vertex(v).unwrap().point() == [L, 0.0, 0.0])
        .map(|v| Subject::Owner(OwnerId::Vertex(v)))
        .collect();
    assert_eq!(twins.len(), 2);
    for f in only(&m, FindingKind::CoincidentVertices, Kept, Kept) {
        assert!(twins.contains(&f.subject), "{f:?}");
    }
}

#[test]
fn p08_a_face_without_area_is_altered_in_the_stream_and_kept_in_the_archive() {
    let m = raw_edit(with_square(), |raw| {
        let run = root(raw);
        let pid = spare_pid(run);
        let v: Vec<u32> = (0..3)
            .map(|k| put_vertex(run, [50.0 + 10.0 * f64::from(k), 0.0, 0.0], pid + k))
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
    });
    let f = single(&m, FindingKind::FaceWithoutArea, Altered, Kept);
    assert_eq!(f.subject, face_subjects(&m)[1]);
}

// ---- P09 -------------------------------------------------------------

fn tilted_face(degrees: f64) -> Model {
    let (s, c) = degrees.to_radians().sin_cos();
    raw_edit(with_square(), |raw| {
        root(raw).mesh.faces[0].normal = [0.0, -s, c];
    })
}

#[test]
fn p09_a_normal_off_the_loop_is_altered_in_both() {
    for degrees in [5.0, 30.0] {
        assert!(degrees > NORMAL_THRESHOLD_BOUND_DEG);
        let m = tilted_face(degrees);
        let all = m.validate();
        let found = of_kind(&all, FindingKind::NormalDisagrees);
        assert_eq!(found.len(), 1, "{all:#?}");
        assert_eq!(
            (found[0].in_stream, found[0].in_archive),
            (Altered, Altered)
        );
        assert_eq!(found[0].subject, first_face(&m));
        assert_eq!(all.len(), 1, "{all:#?}");
    }
}

#[test]
fn p09_the_loops_own_normal_is_not_reported() {
    none(&tilted_face(0.0));
}

// ---- a ring the writers keep ------------------------------------------

/// The square with the normal of its face set to `normal`.
fn square_with_normal(normal: [f64; 3]) -> Model {
    raw_edit(with_square(), |raw| {
        root(raw).mesh.faces[0].normal = normal;
    })
}

/// A normal exactly across the loop runs neither way about it.
#[test]
fn a_normal_exactly_across_the_loop_is_reported() {
    let m = square_with_normal([1.0, 0.0, 0.0]);
    let f = single(&m, FindingKind::NormalDisagrees, Altered, Altered);
    assert_eq!(f.subject, first_face(&m));
}

/// The writers refuse a zero normal, so the one finding is that of D4.
#[test]
fn a_zero_normal_is_reported_as_unwritable() {
    let m = square_with_normal([0.0; 3]);
    single(&m, FindingKind::Unwritable, Refused, Refused);
}

#[test]
fn a_nan_normal_is_reported_as_unwritable() {
    let m = square_with_normal([f64::NAN; 3]);
    single(&m, FindingKind::Unwritable, Refused, Refused);
}

// ---- P10 -------------------------------------------------------------

#[test]
fn p10_a_nan_vertex_is_refused_in_both() {
    let m = raw_edit(with_square(), |raw| {
        let run = root(raw);
        let v = vertex_at(run, [L, L, 0.0]);
        run.mesh.vertices[v][2] = f64::NAN;
        run.mesh.vertices_in[v][2] = f64::NAN;
    });
    let v = m
        .vertices(ROOT)
        .find(|&v| m.vertex(v).unwrap().point()[2].is_nan())
        .unwrap();
    let all = m.validate();
    let found = of_kind(&all, FindingKind::NonFiniteValue);
    assert_eq!(found.len(), 1, "{all:#?}");
    assert_eq!(
        (found[0].in_stream, found[0].in_archive),
        (Refused, Refused)
    );
    assert_eq!(found[0].subject, Subject::Owner(OwnerId::Vertex(v)));
}

#[test]
fn p10_a_nan_instance_transform_is_altered_in_both() {
    let mut t = Transform::translation([80.0, 0.0, 0.0]);
    t.0[0] = f64::NAN;
    let mut m = Model::new();
    let (_, i) = placed_square(&mut m, "Probe", t);
    let all = m.validate();
    let found = of_kind(&all, FindingKind::NonFiniteValue);
    assert_eq!(found.len(), 1, "{all:#?}");
    assert_eq!(
        (found[0].in_stream, found[0].in_archive),
        (Altered, Altered)
    );
    assert_eq!(found[0].subject, entity(ROOT, EntityId::Instance(i)));
}

#[test]
fn p10_a_nan_guide_point_is_altered_in_both() {
    let mut m = with_square();
    let g = m
        .add_guide(
            ROOT,
            [f64::NAN, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            GuideData::default(),
        )
        .unwrap();
    let f = single(&m, FindingKind::NonFiniteValue, Altered, Altered);
    assert_eq!(f.subject, entity(ROOT, EntityId::Guide(g)));
}

fn with_camera(eye: P, up: P) -> Model {
    let mut m = with_square();
    let mut camera = Camera::default();
    camera.eye = eye;
    camera.target = [0.0, 0.0, 0.0];
    camera.up = up;
    m.set_camera(Some(camera)).unwrap();
    m
}

#[test]
fn p10_an_infinite_camera_eye_is_altered_in_the_stream_and_kept_in_the_archive() {
    let m = with_camera([f64::INFINITY, -100.0, 100.0], [0.0, 0.0, 1.0]);
    let f = single(&m, FindingKind::NonFiniteValue, Altered, Kept);
    assert_eq!(f.subject, Subject::Model);
}

#[test]
fn a_value_no_probe_covered_is_not_observed() {
    let m = with_camera([100.0, -100.0, 100.0], [f64::NAN, 0.0, 1.0]);
    let f = single(&m, FindingKind::NonFiniteValue, NotObserved, NotObserved);
    assert_eq!(f.subject, Subject::Model);
}

// ---- P11 to P16 ------------------------------------------------------

#[test]
fn p11_a_singular_transform_is_kept() {
    for all_axes in [false, true] {
        let (x, y) = if all_axes { (0.0, 0.0) } else { (1.0, 1.0) };
        let t = [x, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, 80.0, 0.0, 0.0, 1.0];
        let mut m = Model::new();
        let (_, i) = placed_square(&mut m, "Probe", Transform(t));
        let f = single(&m, FindingKind::SingularTransform, Kept, Kept);
        assert_eq!(f.subject, entity(ROOT, EntityId::Instance(i)));
    }
}

#[test]
fn p12_a_self_placement_is_refused_in_both() {
    let mut m = Model::new();
    let (d, _) = placed_square(&mut m, "Probe", Transform::IDENTITY);
    let inside = m
        .add_instance(
            Entities::Definition(d),
            d,
            Transform::translation([80.0, 0.0, 0.0]),
        )
        .unwrap();
    let f = single(&m, FindingKind::SelfPlacement, Refused, Refused);
    assert_eq!(
        f.subject,
        entity(Entities::Definition(d), EntityId::Instance(inside))
    );
}

#[test]
fn p13_names_with_control_characters_are_kept() {
    let mut m = Model::new();
    let (d, i) = placed_square(&mut m, "Def\ta\nb\u{1}c", Transform::IDENTITY);
    let layer = m.add_layer("Layer\ta\nb\u{1}c").unwrap();
    let material = m
        .add_material("Material\ta\nb\u{1}c", Color::new(200, 40, 40, 255))
        .unwrap();
    let mut inst = m.instance_mut(i).unwrap();
    inst.set_layer(layer).unwrap();
    inst.set_material(Some(material)).unwrap();
    let all = only(&m, FindingKind::NameCharacters, Kept, Kept);
    assert_eq!(all.len(), 3, "{all:#?}");
    for want in [
        OwnerId::Definition(d),
        OwnerId::Layer(layer),
        OwnerId::Material(material),
    ] {
        assert!(
            all.iter().any(|f| f.subject == Subject::Owner(want)),
            "{want:?}: {all:#?}"
        );
    }
}

/// Two definitions, two layers and two materials, each pair of one name.
fn twins() -> Model {
    let mut m = Model::new();
    for k in 0..2u8 {
        let t = Transform::translation([80.0 * f64::from(k), 0.0, 0.0]);
        let (_, i) = placed_square(&mut m, &format!("Twin definition{k}"), t);
        let layer = m.add_layer(&format!("Twin layer{k}")).unwrap();
        let color = Color::new(200, 40 + 160 * k, 40, 255);
        let material = m.add_material(&format!("Twin material{k}"), color).unwrap();
        let mut inst = m.instance_mut(i).unwrap();
        inst.set_layer(layer).unwrap();
        inst.set_material(Some(material)).unwrap();
    }
    raw_edit(m, |raw| {
        let same = |name: &mut String| {
            for twin in ["Twin definition", "Twin layer", "Twin material"] {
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
                Material::Solid { name, .. } | Material::Textured { name, .. } => same(name),
            }
        }
    })
}

#[test]
fn p14_duplicate_names_take_the_effects_of_their_kind_of_owner() {
    let m = twins();
    let all = m.validate();
    assert!(
        all.iter().all(|f| f.kind == FindingKind::DuplicateName),
        "{all:#?}"
    );
    let definitions: Vec<OwnerId> = m.definitions().map(OwnerId::Definition).collect();
    let materials: Vec<OwnerId> = m.materials().map(OwnerId::Material).collect();
    let layers: Vec<OwnerId> = m.layers().map(OwnerId::Layer).collect();
    for (owners, stream, archive) in [
        (definitions, Altered, Altered),
        (materials, Kept, Altered),
        (layers, Altered, Kept),
    ] {
        let found: Vec<&Finding> = all
            .iter()
            .filter(|f| matches!(f.subject, Subject::Owner(o) if owners.contains(&o)))
            .collect();
        assert!(!found.is_empty(), "{owners:?}: {all:#?}");
        for f in found {
            assert_eq!((f.in_stream, f.in_archive), (stream, archive), "{f:?}");
        }
    }
    assert!(
        all.iter().all(|f| matches!(f.subject, Subject::Owner(_))),
        "{all:#?}"
    );
}

#[test]
fn p15_a_texture_without_a_size_is_altered_in_the_archive() {
    let mut m = Model::new();
    let material = m
        .add_textured_material("Checker", png(), [10.0, 10.0])
        .unwrap();
    let face = m.add_face(ROOT, &square(), &[]).unwrap();
    m.face_mut(face)
        .unwrap()
        .set_front_material(Some(material))
        .unwrap();
    let m = raw_edit(m, |raw| {
        for material in &mut raw.materials {
            if let Material::Textured {
                applied_size_in, ..
            } = material
            {
                *applied_size_in = Some((0.0, 0.0));
            }
        }
    });
    let f = single(&m, FindingKind::TextureWithoutSize, Kept, Altered);
    let id = m.materials().next().unwrap();
    assert_eq!(f.subject, Subject::Owner(OwnerId::Material(id)));
}

#[test]
fn p16_a_guide_of_no_direction_is_altered_in_both() {
    let mut m = with_square();
    let g = m
        .add_guide(ROOT, [0.0, 0.0, 20.0], [0.0; 3], GuideData::default())
        .unwrap();
    let f = single(&m, FindingKind::ZeroDirection, Altered, Altered);
    assert_eq!(f.subject, entity(ROOT, EntityId::Guide(g)));
}

#[test]
fn p16_a_section_plane_of_no_normal_is_kept() {
    let mut m = with_square();
    let s = m.add_section_plane(ROOT, [0.0, 0.0, 0.0, -10.0]).unwrap();
    let f = single(&m, FindingKind::ZeroDirection, Kept, Kept);
    assert_eq!(f.subject, entity(ROOT, EntityId::SectionPlane(s)));
}

// ---- arcs -------------------------------------------------------------

/// A quarter arc of twelve edges drawn on the curve `x`, `y` about the
/// origin, given the arc `frame` then changes.
fn arc_model(x: P, y: P, frame: impl FnOnce(&mut CurveArc)) -> Model {
    let mut m = Model::new();
    let on = |k: usize| -> P {
        let (s, c) = (FRAC_PI_2 * k as f64 / SEGMENTS as f64).sin_cos();
        std::array::from_fn(|i| x[i] * c + y[i] * s)
    };
    let edges: Vec<EdgeId> = (0..SEGMENTS)
        .map(|k| m.add_edge(ROOT, on(k), on(k + 1)).unwrap())
        .collect();
    let mut arc = CurveArc::default();
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = x;
    arc.y_axis = y;
    arc.radius = L;
    arc.end_rad = FRAC_PI_2;
    frame(&mut arc);
    m.add_curve(ROOT, &edges, Some(arc)).unwrap();
    m
}

#[track_caller]
fn one_arc_finding(m: &Model, kind: FindingKind) {
    let all = m.validate();
    assert_eq!(all.len(), 1, "{all:#?}");
    assert_eq!(all[0].kind, kind);
    let curve = m.curves(ROOT).next().unwrap();
    assert_eq!(all[0].subject, Subject::Owner(OwnerId::Curve(curve)));
}

const X: P = [L, 0.0, 0.0];
const Y: P = [0.0, L, 0.0];

#[test]
fn an_arc_on_its_chain_has_no_finding() {
    none(&arc_model(X, Y, |_| {}));
}

#[test]
fn p17_an_arc_off_its_chain() {
    let m = arc_model(X, Y, |a| a.center = [0.05 * L, 0.0, 0.0]);
    one_arc_finding(&m, FindingKind::ArcOffChain);
}

#[test]
fn p18_an_arc_that_is_not_circular() {
    let elliptical = [0.0, 0.6 * L, 0.0];
    let sheared = [L * FRAC_PI_3.cos(), L * FRAC_PI_3.sin(), 0.0];
    for y in [elliptical, sheared] {
        one_arc_finding(&arc_model(X, y, |_| {}), FindingKind::ArcNotCircular);
    }
}

#[test]
fn p19_an_arc_whose_radius_is_not_that_of_its_x_axis() {
    let m = arc_model(X, Y, |a| a.radius = 1.1 * L);
    one_arc_finding(&m, FindingKind::ArcRadiusMismatch);
}

// ---- D4 --------------------------------------------------------------

#[test]
fn a_model_the_writers_refuse_has_one_finding() {
    let not_unit = |raw: &mut RawModel| root(raw).mesh.faces[0].normal = [0.0, 0.0, 2.0];
    let dangling = |raw: &mut RawModel| root(raw).mesh.edges[0].v1 = 999;
    for broken in [&not_unit as &dyn Fn(&mut RawModel), &dangling] {
        // A short edge too: no other check runs.
        let m = raw_edit(short_edge(1e-3).0, |raw| broken(raw));
        let f = single(&m, FindingKind::Unwritable, Refused, Refused);
        assert_eq!(f.subject, Subject::Model);
        let options = WriteOptions::new().env(WriteEnv::new(0, 0));
        let error = m.to_bytes(&options).unwrap_err();
        assert_eq!(f.message, error.to_string());
    }
}

// ---- D3 --------------------------------------------------------------

#[test]
fn findings_come_container_by_container_and_model_kinds_last() {
    let mut m = with_camera([f64::INFINITY, -100.0, 100.0], [0.0, 0.0, 1.0]);
    let a = m.add_definition("A", DefinitionKind::Component).unwrap();
    let b = m.add_definition("B", DefinitionKind::Component).unwrap();
    let mut short = |within| {
        m.add_edge(within, [200.0, 0.0, 0.0], [200.001, 0.0, 0.0])
            .unwrap()
    };
    // Filled in the opposite order to the one expected.
    let in_b = short(Entities::Definition(b));
    let in_a = short(Entities::Definition(a));
    let first = short(ROOT);
    let second = m
        .add_edge(ROOT, [300.0, 0.0, 0.0], [300.001, 0.0, 0.0])
        .unwrap();
    let subjects: Vec<Subject> = m.validate().into_iter().map(|f| f.subject).collect();
    let edge = |e| Subject::Owner(OwnerId::Edge(e));
    assert_eq!(
        subjects,
        [
            edge(first),
            edge(second),
            edge(in_a),
            edge(in_b),
            Subject::Model
        ]
    );
}

#[test]
fn the_effect_of_a_release_is_that_of_its_container() {
    let m = with_camera([f64::INFINITY, -100.0, 100.0], [0.0, 0.0, 1.0]);
    let f = single(&m, FindingKind::NonFiniteValue, Altered, Kept);
    for r in Release::ALL {
        let want = if r.container() == skpwright::Container::Stream {
            f.in_stream
        } else {
            f.in_archive
        };
        assert_eq!(f.effect(r), want, "{}", r.name());
    }
}

#[test]
fn every_kind_is_listed_once_and_described() {
    use FindingKind::*;
    let kinds = [
        NonPlanarFace,
        SelfCrossingLoop,
        HoleOutsideFace,
        DuplicateFace,
        ShortEdge,
        ZeroLengthEdge,
        CoincidentVertices,
        FaceWithoutArea,
        NormalDisagrees,
        OpenLoop,
        NonFiniteValue,
        SingularTransform,
        SelfPlacement,
        NameCharacters,
        DuplicateName,
        TextureWithoutSize,
        ZeroDirection,
        ArcOffChain,
        ArcNotCircular,
        ArcRadiusMismatch,
        Unwritable,
        Unchecked,
    ];
    assert_eq!(FindingKind::ALL.len(), kinds.len());
    let mut described = std::collections::HashSet::new();
    for k in kinds {
        assert_eq!(
            FindingKind::ALL.iter().filter(|&&x| x == k).count(),
            1,
            "{k:?}"
        );
        let text = k.describe();
        assert!(!text.is_empty() && !text.ends_with('.'), "{k:?}: {text}");
        assert!(described.insert(text), "{k:?}: {text} is used twice");
    }
    assert_eq!(NonPlanarFace.describe(), "faces that are not planar");
}

// ---- rulings of batch 3 -----------------------------------------------

// The specs build broken values by assigning one field of a default.
#[allow(clippy::field_reassign_with_default, clippy::type_complexity)]
mod fix1 {
    use std::path::Path;

    use skpwright::unstable::ArchiveDocument;
    use skpwright::{FaceTexture, FontData, GeoLocation, ShadowInfo, SnapData};

    use super::*;

    // ---- the plane of a face is its loop's own (items 1 and 3) --------

    #[test]
    fn a_flat_face_with_a_tilted_normal_is_planar() {
        for degrees in [5.0, 30.0] {
            let m = tilted_face(degrees);
            let f = single(&m, FindingKind::NormalDisagrees, Altered, Altered);
            assert_eq!(f.subject, first_face(&m), "{degrees}");
        }
    }

    /// The numbers a message holds, signs and exponents included.
    fn numbers(message: &str) -> Vec<f64> {
        message
            .split(|c: char| !(c.is_ascii_digit() || "+-.eE".contains(c)))
            .filter_map(|w| w.trim_end_matches('.').parse().ok())
            .collect()
    }

    /// The length is the greatest `|(v - v0) . (s - m)|` over the outer
    /// loop, `L sin(angle)` for the square tilted about its first edge.
    #[test]
    fn a_tilted_normal_is_told_as_a_length_and_an_angle() {
        for degrees in [5.0_f64, 30.0] {
            let all = tilted_face(degrees).validate();
            let found = of_kind(&all, FindingKind::NormalDisagrees);
            assert_eq!(found.len(), 1, "{all:#?}");
            let text = &found[0].message;
            let length = L * degrees.to_radians().sin();
            for want in [length, degrees] {
                assert!(
                    numbers(text).iter().any(|x| (x - want).abs() < 0.01 * want),
                    "no {want} in {text:?}"
                );
            }
            assert!(text.contains("inch") && text.contains("deg"), "{text:?}");
        }
    }

    // ---- committed thin faces (item 1) --------------------------------

    /// The faces of the file with one of `pids` have neither kind.
    #[track_caller]
    fn thin_faces_are_not_reported(file: &str, pids: &[u32]) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus")
            .join(file);
        let m = Model::read(path).unwrap();
        let mut faces = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let lists = std::iter::once(ROOT).chain(m.definitions().map(Entities::Definition));
        for within in lists {
            for id in m.faces(within) {
                let pid = m.face(id).unwrap().persistent_id();
                if pids.contains(&pid) {
                    seen.insert(pid);
                    faces.push((Subject::Owner(OwnerId::Face(id)), pid));
                }
            }
        }
        assert_eq!(seen.len(), pids.len(), "{file}: found {seen:?}");
        let wrong: Vec<String> = m
            .validate()
            .iter()
            .filter(|f| {
                matches!(
                    f.kind,
                    FindingKind::NormalDisagrees | FindingKind::NonPlanarFace
                )
            })
            .filter_map(|f| {
                let (_, pid) = faces.iter().find(|x| x.0 == f.subject)?;
                Some(format!("pid {pid}: {:?}: {}", f.kind, f.message))
            })
            .collect();
        assert!(wrong.is_empty(), "{file}: {wrong:#?}");
    }

    #[test]
    fn the_thin_triangles_of_tool_holder_are_not_reported() {
        thin_faces_are_not_reported("2021/tool_holder_4.skp", &[90660, 101452, 101453]);
    }

    #[test]
    fn the_slivers_of_theater_are_not_reported() {
        for file in [
            "third-party/theater-2017.skp",
            "third-party/theater-2026.skp",
        ] {
            thin_faces_are_not_reported(file, &[45200, 45346]);
        }
    }

    // ---- the pre-check sees what the archive writer sees (item 7a) ----

    /// `g-pbr-full` with its first slot named by its whole entry name, the
    /// form whose path follows the material's folder.
    fn whole_entry_slot() -> Model {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2027/g-pbr-full.skp");
        let mut doc = ArchiveDocument::open(&std::fs::read(path).unwrap()).unwrap();
        let entry = "materials/PbrFull/material.xml";
        let xml = String::from_utf8(doc.entry(entry).unwrap().to_vec()).unwrap();
        assert!(xml.contains("path=\"./tex.png\""), "{xml}");
        let xml = xml.replace("path=\"./tex.png\"", "path=\"materials/PbrFull/tex.png\"");
        doc.set_entry(entry, xml.into_bytes());
        Model::parse(&doc.write().unwrap()).unwrap()
    }

    #[test]
    fn a_renamed_material_with_a_pbr_slot_is_not_unwritable() {
        let mut m = whole_entry_slot();
        let id = m
            .materials()
            .find(|&id| m.material(id).unwrap().name() == "PbrFull")
            .expect("the material");
        m.material_mut(id).unwrap().set_name("Renamed").unwrap();
        // The archive writer writes it.
        let options = WriteOptions::new().env(WriteEnv::new(0, 0));
        m.to_bytes(&options).unwrap();
        let all = m.validate();
        assert!(
            of_kind(&all, FindingKind::Unwritable).is_empty(),
            "{all:#?}"
        );
    }

    // ---- a NaN vertex on no edge (item 7b) ----------------------------

    #[test]
    fn a_nan_vertex_on_no_edge_is_not_observed() {
        let m = raw_edit(with_square(), |raw| {
            let run = root(raw);
            let pid = spare_pid(run);
            put_vertex(run, [50.0, 0.0, f64::NAN], pid);
        });
        let v = m
            .vertices(ROOT)
            .find(|&v| m.vertex(v).unwrap().point()[2].is_nan())
            .unwrap();
        let f = single(&m, FindingKind::NonFiniteValue, NotObserved, NotObserved);
        assert_eq!(f.subject, Subject::Owner(OwnerId::Vertex(v)));
    }

    // ---- every number a writer writes (item 7c) -----------------------

    #[track_caller]
    fn not_finite(m: &Model) -> Vec<Finding> {
        only(m, FindingKind::NonFiniteValue, NotObserved, NotObserved)
    }

    #[test]
    fn a_nan_in_a_face_texture_placement_is_not_observed() {
        let breaks: [(&str, fn(&mut FaceTexture)); 4] = [
            ("front", |t| t.front[0] = f64::NAN),
            ("back", |t| t.back[4] = f64::INFINITY),
            ("front triple", |t| t.front_extra[1] = f64::NAN),
            ("pin", |t| t.back_pins.push([0.0, f64::NAN, 0.0, 0.0])),
        ];
        for (what, spoil) in breaks {
            let mut m = with_square();
            let face = m.faces(ROOT).next().unwrap();
            let mut t = FaceTexture::identity();
            spoil(&mut t);
            m.face_mut(face).unwrap().set_texture(Some(t)).unwrap();
            let all = not_finite(&m);
            assert_eq!(all.len(), 1, "{what}: {all:#?}");
            assert_eq!(all[0].subject, first_face(&m), "{what}");
        }
    }

    fn nan_shadows() -> ShadowInfo {
        let mut s = ShadowInfo::default();
        s.latitude = f64::NAN;
        s
    }

    #[test]
    fn a_nan_in_a_scenes_shadows_is_not_observed() {
        let mut m = with_square();
        let scene = m.add_scene("Scene").unwrap();
        m.scene_mut(scene)
            .unwrap()
            .set_shadows(Some(nan_shadows()))
            .unwrap();
        not_finite(&m);
    }

    #[test]
    fn a_nan_geo_location_is_not_observed() {
        let mut m = with_square();
        let mut location = GeoLocation::default();
        location.latitude = f64::NAN;
        m.set_geo_location(Some(location)).unwrap();
        not_finite(&m);
    }

    #[test]
    fn a_nan_in_the_display_settings_is_not_observed() {
        let mut m = with_square();
        let mut rendering = skpwright::RenderingOptions::default();
        rendering.fog_start_m = f64::NAN;
        m.set_rendering(Some(rendering)).unwrap();
        not_finite(&m);
    }

    #[test]
    fn a_nan_font_height_is_not_observed() {
        let mut m = with_square();
        let mut font = FontData::default();
        font.model_height = true;
        font.height = f64::NAN;
        m.add_font(font).unwrap();
        not_finite(&m);
    }

    #[test]
    fn a_nan_in_a_snap_is_not_observed() {
        let breaks: [(&str, fn(&mut SnapData)); 3] = [
            ("position", |s| s.position[0] = f64::NAN),
            ("normal", |s| s.normal[2] = f64::NAN),
            ("x axis", |s| s.x_axis[0] = f64::INFINITY),
        ];
        for (what, spoil) in breaks {
            let mut m = with_square();
            let mut snap = SnapData::default();
            spoil(&mut snap);
            m.add_snap(None, snap).unwrap();
            let all = m.validate();
            assert_eq!(all.len(), 1, "{what}: {all:#?}");
            assert_eq!(all[0].kind, FindingKind::NonFiniteValue, "{what}");
        }
    }

    #[test]
    fn a_nan_in_a_definitions_thumbnail_camera_is_not_observed() {
        let mut m = Model::new();
        let (d, _) = placed_square(&mut m, "Probe", Transform::IDENTITY);
        let mut camera = Camera::default();
        camera.eye = [f64::NAN, -100.0, 100.0];
        camera.up = [0.0, 0.0, 1.0];
        m.definition_mut(d)
            .unwrap()
            .set_thumbnail_camera(Some(camera))
            .unwrap();
        let all = not_finite(&m);
        assert_eq!(all.len(), 1, "{all:#?}");
        assert_eq!(all[0].subject, Subject::Owner(OwnerId::Definition(d)));
    }

    // ---- huge axes (audit finding 4) ----------------------------------

    fn placed(t: [f64; 13]) -> Model {
        let mut m = Model::new();
        placed_square(&mut m, "Probe", Transform(t));
        m
    }

    #[test]
    fn a_transform_with_huge_axes_is_not_singular() {
        for [x, y, z] in [[1e160, 1e160, 1e160], [1e200, 1.0, 1.0]] {
            none(&placed([
                x, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, z, 0.0, 0.0, 0.0, 1.0,
            ]));
        }
    }

    /// The control: two huge axes along one line.
    #[test]
    fn a_flat_transform_with_huge_axes_is_singular() {
        let h = 1e160;
        let m = placed([h, h, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        single(&m, FindingKind::SingularTransform, Kept, Kept);
    }
}

// ---- rulings of batch 4 -----------------------------------------------

// The specs build values by assigning fields of a default.
#[allow(clippy::field_reassign_with_default)]
mod fix2 {
    use std::f64::consts::{PI, TAU};

    use skpwright::{Anchor, DimensionData, TextData};

    use super::*;

    /// The threshold of `ArcOffChain` in radians. The implementer sets this
    /// one value to that of the constant in `validate.rs`.
    const ARC_ANGLE_THRESHOLD_RAD: f64 = 8e-4;
    const _: () = assert!(ARC_ANGLE_THRESHOLD_RAD > 0.0 && ARC_ANGLE_THRESHOLD_RAD <= 1e-2);

    /// Stream, then archive.
    const ARC_OFF_EFFECTS: (Effect, Effect) = (Altered, Altered);

    fn options(release: Release) -> WriteOptions {
        WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(0, 0))
    }

    fn notes(m: &Model, release: Release) -> Vec<String> {
        let written = m.to_bytes(&options(release)).unwrap();
        written
            .notes
            .iter()
            .map(|n| n.message().to_string())
            .collect()
    }

    /// Whether a checked write adds the note of `kind`.
    fn noted(m: &Model, release: Release, kind: FindingKind) -> bool {
        let want = format!(
            "1 {}: SketchUp changes or drops these when it opens the file",
            kind.describe()
        );
        notes(m, release).contains(&want)
    }

    // ---- ArcOffChain: an angle (item 1) -------------------------------

    /// The quarter arc with its stored angles moved from 0 and pi/2.
    fn turned(start: f64, end: f64) -> Model {
        arc_model(X, Y, |a| {
            a.start_rad = start;
            a.end_rad = FRAC_PI_2 + end;
        })
    }

    #[track_caller]
    fn off(m: &Model) -> Finding {
        one_arc_finding(m, FindingKind::ArcOffChain);
        single(
            m,
            FindingKind::ArcOffChain,
            ARC_OFF_EFFECTS.0,
            ARC_OFF_EFFECTS.1,
        )
    }

    /// The message gives the angle, in radians or degrees, and, when
    /// `distance` is some, the distance in inches.
    #[track_caller]
    fn tells(f: &Finding, angle: f64, distance: Option<f64>) {
        let text = &f.message;
        let numbers: Vec<f64> = text
            .split(|c: char| !(c.is_ascii_digit() || "+-.eE".contains(c)))
            .filter_map(|w| w.trim_end_matches('.').parse().ok())
            .collect();
        let held = |want: f64| numbers.iter().any(|x| (x - want).abs() < 0.01 * want);
        assert!(
            (text.contains("rad") && held(angle))
                || (text.contains("deg") && held(angle.to_degrees())),
            "no angle {angle} in {text:?}"
        );
        if let Some(d) = distance {
            assert!(
                text.contains("inch") && held(d),
                "no {d} inches in {text:?}"
            );
        }
    }

    /// The distance between two points of the circle `angle` apart.
    fn chord(angle: f64) -> f64 {
        2.0 * L * (angle / 2.0).sin()
    }

    #[test]
    fn an_arc_turned_past_the_threshold_is_reported() {
        for by in [0.05, 0.1, -0.1] {
            let f = off(&turned(by, by));
            tells(&f, f64::abs(by), Some(chord(f64::abs(by))));
        }
    }

    #[test]
    fn an_arc_turned_by_twice_the_threshold_is_reported() {
        let by = 2.0 * ARC_ANGLE_THRESHOLD_RAD;
        off(&turned(by, by));
    }

    #[test]
    fn an_arc_turned_by_half_the_threshold_is_not_reported() {
        let by = 0.5 * ARC_ANGLE_THRESHOLD_RAD;
        for by in [by, -by] {
            none(&turned(by, by));
        }
    }

    /// The greater of the two differences counts: here the start is on the
    /// chain and the distance from it is zero.
    #[test]
    fn an_arc_whose_end_angle_alone_is_off_is_reported() {
        for by in [0.1, -0.1] {
            tells(&off(&turned(0.0, by)), 0.1, None);
        }
        tells(&off(&turned(0.1, 0.3)), 0.3, Some(chord(0.1)));
    }

    #[test]
    fn an_arc_whose_start_angle_alone_is_off_is_reported() {
        tells(&off(&turned(0.1, 0.0)), 0.1, Some(chord(0.1)));
    }

    /// Angles are compared the shorter way round.
    #[test]
    fn a_whole_turn_more_is_on_the_chain() {
        none(&turned(TAU, TAU));
        none(&turned(-TAU, 0.0));
        let short = TAU - 0.5 * ARC_ANGLE_THRESHOLD_RAD;
        none(&turned(short, short));
    }

    /// The order the chain is drawn in does not matter: the free end nearest
    /// the start angle is the start.
    #[test]
    fn an_arc_on_a_chain_drawn_backwards_is_not_reported() {
        let mut m = Model::new();
        let on = |k: usize| -> P {
            let (s, c) = (FRAC_PI_2 * k as f64 / SEGMENTS as f64).sin_cos();
            [L * c, L * s, 0.0]
        };
        let edges: Vec<EdgeId> = (0..SEGMENTS)
            .rev()
            .map(|k| m.add_edge(ROOT, on(k + 1), on(k)).unwrap())
            .collect();
        let mut arc = CurveArc::default();
        arc.normal = [0.0, 0.0, 1.0];
        arc.x_axis = X;
        arc.y_axis = Y;
        arc.radius = L;
        arc.end_rad = FRAC_PI_2;
        m.add_curve(ROOT, &edges, Some(arc)).unwrap();
        none(&m);
    }

    /// The probes `p17-far-end` and `p17-inside`: a half circle of four
    /// edges from 0 to pi under an arc of half a turn from `start`.
    fn half(start: f64) -> Model {
        let mut m = Model::new();
        let on = |k: usize| -> P {
            let (s, c) = (PI * k as f64 / 4.0).sin_cos();
            [L * c, L * s, 0.0]
        };
        let edges: Vec<EdgeId> = (0..4)
            .map(|k| m.add_edge(ROOT, on(k), on(k + 1)).unwrap())
            .collect();
        let mut arc = CurveArc::default();
        arc.normal = [0.0, 0.0, 1.0];
        arc.x_axis = X;
        arc.y_axis = Y;
        arc.radius = L;
        arc.start_rad = start;
        arc.end_rad = start + PI;
        m.add_curve(ROOT, &edges, Some(arc)).unwrap();
        m
    }

    #[test]
    fn the_p17_ranges_are_reported() {
        none(&half(0.0));
        // Nearest free end of the start: the one at pi, then the one at 0.
        tells(&off(&half(2.9)), PI - 2.9, Some(chord(PI - 2.9)));
        tells(&off(&half(0.6)), 0.6, Some(chord(0.6)));
    }

    /// A circle of 24 edges under an arc from `start` to `end`.
    fn circle(start: f64, end: f64) -> Model {
        let mut m = Model::new();
        let on = |k: usize| -> P {
            let (s, c) = (TAU * (k % 24) as f64 / 24.0).sin_cos();
            [L * c, L * s, 0.0]
        };
        let edges: Vec<EdgeId> = (0..24)
            .map(|k| m.add_edge(ROOT, on(k), on(k + 1)).unwrap())
            .collect();
        let mut arc = CurveArc::default();
        arc.normal = [0.0, 0.0, 1.0];
        arc.x_axis = X;
        arc.y_axis = Y;
        arc.radius = L;
        arc.start_rad = start;
        arc.end_rad = end;
        m.add_curve(ROOT, &edges, Some(arc)).unwrap();
        m
    }

    /// A closed chain has no free end: the start alone is measured, against
    /// the nearest vertex.
    #[test]
    fn a_closed_chain_is_measured_at_its_start_alone() {
        none(&circle(0.0, TAU));
        none(&circle(0.0, PI));
        none(&circle(TAU / 24.0 * 7.0, TAU));
        let f = off(&circle(0.1, 0.1 + TAU));
        tells(&f, 0.1, Some(chord(0.1)));
    }

    #[test]
    fn an_arc_off_its_chain_adds_a_note_in_both() {
        let m = turned(0.1, 0.1);
        for release in [Release::R2017, Release::LATEST] {
            assert!(noted(&m, release, FindingKind::ArcOffChain), "{release:?}");
        }
    }

    // ---- the other arc rows -------------------------------------------

    #[test]
    fn an_arc_that_is_not_circular_is_kept() {
        let elliptical = [0.0, 0.6 * L, 0.0];
        let sheared = [L * FRAC_PI_3.cos(), L * FRAC_PI_3.sin(), 0.0];
        for y in [elliptical, sheared] {
            let m = arc_model(X, y, |_| {});
            single(&m, FindingKind::ArcNotCircular, Kept, Kept);
        }
    }

    #[test]
    fn a_radius_mismatch_is_altered_in_the_archive() {
        let m = arc_model(X, Y, |a| a.radius = 1.1 * L);
        single(&m, FindingKind::ArcRadiusMismatch, NotObserved, Altered);
        let kind = FindingKind::ArcRadiusMismatch;
        assert!(!noted(&m, Release::R2017, kind));
        assert!(noted(&m, Release::LATEST, kind));
    }

    // ---- the NaN rows (item 3) ----------------------------------------

    #[test]
    fn a_nan_applied_size_is_kept_in_the_stream_and_altered_in_the_archive() {
        let mut m = Model::new();
        let material = m
            .add_textured_material("Checker", png(), [10.0, 10.0])
            .unwrap();
        let face = m.add_face(ROOT, &square(), &[]).unwrap();
        m.face_mut(face)
            .unwrap()
            .set_front_material(Some(material))
            .unwrap();
        let m = raw_edit(m, |raw| {
            for material in &mut raw.materials {
                if let Material::Textured {
                    applied_size_in, ..
                } = material
                {
                    *applied_size_in = Some((f64::NAN, f64::NAN));
                }
            }
        });
        let all = m.validate();
        let found = of_kind(&all, FindingKind::NonFiniteValue);
        assert_eq!(found.len(), 1, "{all:#?}");
        assert_eq!((found[0].in_stream, found[0].in_archive), (Kept, Altered));
        let id = m.materials().next().unwrap();
        assert_eq!(found[0].subject, Subject::Owner(OwnerId::Material(id)));
        assert!(
            all.iter().all(|f| matches!(
                f.kind,
                FindingKind::NonFiniteValue | FindingKind::TextureWithoutSize
            )),
            "{all:#?}"
        );
    }

    fn with_dimension(start: P) -> (Model, Subject) {
        let mut m = with_square();
        let d = m
            .add_dimension(
                ROOT,
                Anchor::Point(start),
                Anchor::Point([L, 0.0, 0.0]),
                DimensionData::default(),
            )
            .unwrap();
        (m, entity(ROOT, EntityId::Dimension(d)))
    }

    fn with_text(anchor: P) -> (Model, Subject) {
        let mut m = with_square();
        let t = m
            .add_text(ROOT, "Probe", Anchor::Point(anchor), TextData::default())
            .unwrap();
        (m, entity(ROOT, EntityId::Text(t)))
    }

    #[test]
    fn a_nan_dimension_point_is_kept_in_both() {
        let (m, subject) = with_dimension([f64::NAN, 0.0, 0.0]);
        let f = single(&m, FindingKind::NonFiniteValue, Kept, Kept);
        assert_eq!(f.subject, subject);
    }

    #[test]
    fn a_nan_text_point_is_kept_in_both() {
        let (m, subject) = with_text([f64::NAN, 0.0, 0.0]);
        let f = single(&m, FindingKind::NonFiniteValue, Kept, Kept);
        assert_eq!(f.subject, subject);
    }

    /// The controls: the rows are of the points alone.
    #[test]
    fn another_nan_value_of_an_annotation_is_not_observed() {
        let (m, subject) = with_dimension([0.0; 3]);
        let m = raw_edit(m, |raw| raw.dimensions[0].offset_m = f64::NAN);
        let f = single(&m, FindingKind::NonFiniteValue, NotObserved, NotObserved);
        assert_eq!(f.subject, subject);

        let (m, subject) = with_text([0.0; 3]);
        let m = raw_edit(m, |raw| raw.texts[0].leader_offset[0] = f64::NAN);
        let f = single(&m, FindingKind::NonFiniteValue, NotObserved, NotObserved);
        assert_eq!(f.subject, subject);
    }

    // ---- the camera's up vector (item 3) ------------------------------

    fn camera_up(up: P) -> Camera {
        let mut camera = Camera::default();
        camera.eye = [100.0, -100.0, 100.0];
        camera.target = [0.0, 0.0, 0.0];
        camera.up = up;
        camera
    }

    /// Whether a write says that it replaced a camera's up vector.
    fn says_up(m: &Model, release: Release) -> bool {
        notes(m, release).iter().any(|n| {
            let n = n.to_lowercase();
            n.contains("camera") && n.contains("up vector")
        })
    }

    #[test]
    fn a_replaced_up_vector_of_the_camera_is_noted() {
        for bad in [f64::NAN, f64::INFINITY] {
            let mut m = with_square();
            m.set_camera(Some(camera_up([0.0, 0.0, bad]))).unwrap();
            single(&m, FindingKind::NonFiniteValue, NotObserved, NotObserved);
            for release in [Release::R2017, Release::LATEST] {
                assert!(says_up(&m, release), "{release:?} {bad}");
                let unchecked = m.to_bytes(&options(release).unchecked()).unwrap();
                let messages: Vec<_> = unchecked.notes.iter().map(|n| n.message()).collect();
                assert_eq!(messages, notes(&m, release), "the note is the writer's");
            }
        }
    }

    #[test]
    fn a_replaced_up_vector_of_a_scene_camera_is_noted() {
        let mut m = with_square();
        let scene = m.add_scene("Scene").unwrap();
        m.scene_mut(scene)
            .unwrap()
            .set_camera(Some(camera_up([f64::NAN, 0.0, 1.0])))
            .unwrap();
        for release in [Release::R2017, Release::LATEST] {
            assert!(says_up(&m, release), "{release:?}");
        }
    }

    #[test]
    fn a_finite_up_vector_is_not_noted() {
        let mut m = with_square();
        m.set_camera(Some(camera_up([0.0, 0.0, 1.0]))).unwrap();
        for release in [Release::R2017, Release::LATEST] {
            assert!(!says_up(&m, release), "{release:?}");
        }
    }
}
