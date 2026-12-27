//! D8: geometry from points and loops, curves, moving a vertex, and the
//! parts of R6 that need edges. Final place: `tests/wp7_geometry.rs`.

mod common;

use std::path::{Path, PathBuf};

use skpwright::unstable::raw::{Arc, GeometryRun, Material, Mesh, RawModel};
use skpwright::{
    Anchor, CurveArc, DefinitionKind, DimensionData, Entities, EntityId, ErrorKind, FaceId,
    FaceTexture, MaterialId, Model, RadialDimensionData, Release, Side, TextData, Transform,
    WriteEnv, WriteOptions,
};

#[path = "common/arcs.rs"]
mod arcs;

fn coherent(m: &Model) {
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
}

fn write(m: &Model, release: Release) -> RawModel {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    RawModel::parse(&m.to_bytes(&options).unwrap().bytes).unwrap()
}

/// Takes the placement identifiers out of a model read back, after
/// checking them: an empty one is filled by each write (C5, F2), so the
/// two containers differ there and two writes of one do not.
fn without_guids(m: &Model, release: Release) -> RawModel {
    fn guids(m: &RawModel) -> Vec<String> {
        let placed = m.geometry.iter().flat_map(|r| &r.placed);
        let results = m.features.procedures.iter().flat_map(|p| &p.results);
        placed
            .map(|p| p.guid.clone())
            .chain(m.instances.iter().map(|r| r.guid.clone()))
            .chain(results.map(|r| r.guid.clone()))
            .collect()
    }
    let mut read = write(m, release);
    let held = guids(&read);
    for g in &held {
        assert!(
            g.len() == 32 && g.chars().all(|c| c.is_ascii_hexdigit()),
            "{release:?}: {g:?}"
        );
    }
    assert_eq!(held, guids(&write(m, release)), "{release:?}");
    for run in &mut read.geometry {
        run.placed.iter_mut().for_each(|p| p.guid.clear());
    }
    read.instances.iter_mut().for_each(|r| r.guid.clear());
    for p in &mut read.features.procedures {
        p.results.iter_mut().for_each(|r| r.guid.clear());
    }
    read
}

/// D4: the stored inches are complete and give the metres.
fn inches_complete(run: &GeometryRun) {
    let mesh = &run.mesh;
    assert_eq!(mesh.vertices_in.len(), mesh.vertices.len());
    for (a, b) in mesh.vertices_in.iter().zip(&mesh.vertices) {
        assert_eq!(a.map(|c| (c * 0.0254).to_bits()), b.map(f64::to_bits));
    }
}

/// The outer loop runs counter-clockwise about its face's normal and each
/// hole clockwise.
fn wound(run: &GeometryRun) {
    for f in &run.mesh.faces {
        for (k, ring) in std::iter::once(&f.outer).chain(&f.holes).enumerate() {
            let p: Vec<_> = ring
                .iter()
                .map(|&i| run.mesh.vertices[i as usize])
                .collect();
            let mut n = [0.0; 3];
            for (i, a) in p.iter().enumerate() {
                let b = p[(i + 1) % p.len()];
                n[0] += (a[1] - b[1]) * (a[2] + b[2]);
                n[1] += (a[2] - b[2]) * (a[0] + b[0]);
                n[2] += (a[0] - b[0]) * (a[1] + b[1]);
            }
            let dot: f64 = (0..3).map(|k| n[k] * f.normal[k]).sum();
            assert!(
                if k == 0 { dot > 0.0 } else { dot < 0.0 },
                "loop {k} wound the wrong way about its normal"
            );
        }
    }
}

const S: f64 = 39.37007874015748;

fn cube_faces() -> [[[f64; 3]; 4]; 6] {
    let v = |x: u8, y: u8, z: u8| [x as f64 * S, y as f64 * S, z as f64 * S];
    [
        [v(0, 0, 0), v(0, 1, 0), v(1, 1, 0), v(1, 0, 0)],
        [v(0, 0, 1), v(1, 0, 1), v(1, 1, 1), v(0, 1, 1)],
        [v(0, 0, 0), v(1, 0, 0), v(1, 0, 1), v(0, 0, 1)],
        [v(1, 0, 0), v(1, 1, 0), v(1, 1, 1), v(1, 0, 1)],
        [v(1, 1, 0), v(0, 1, 0), v(0, 1, 1), v(1, 1, 1)],
        [v(0, 1, 0), v(0, 0, 0), v(0, 0, 1), v(0, 1, 1)],
    ]
}

#[test]
fn a_cube_of_six_faces_welds() {
    let mut m = Model::new();
    for f in cube_faces() {
        m.add_face(Entities::Root, &f, &[]).unwrap();
        coherent(&m);
    }
    assert_eq!(m.vertices(Entities::Root).count(), 8);
    assert_eq!(m.edges(Entities::Root).count(), 12);
    assert_eq!(m.faces(Entities::Root).count(), 6);
    let run = &m.as_raw().geometry[0];
    inches_complete(run);
    wound(run);
    let f = &run.mesh.faces[0];
    assert_eq!(
        (f.front_material, f.back_material, f.layer),
        (None, None, 0)
    );
    assert!(f.texture.is_none());
    for release in [Release::R2017, Release::LATEST] {
        let read = write(&m, release);
        let t = &read.geometry[0].mesh;
        assert_eq!(
            (t.vertices.len(), t.edges.len(), t.faces.len()),
            (8, 12, 6),
            "{release:?}"
        );
    }
}

#[test]
fn loops_are_cleaned_welded_and_wound() {
    let mut m = Model::new();
    let square = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [-0.0, 10.0, -0.0],
        [0.0, 0.0, 0.0],
    ];
    let face = m.add_face(Entities::Root, &square, &[]).unwrap();
    assert_eq!(m.face(face).unwrap().outer().len(), 4);
    assert_eq!(m.face(face).unwrap().normal(), [0.0, 0.0, 1.0]);
    // Negative zero welds to zero.
    m.add_edge(Entities::Root, [0.0, 10.0, 0.0], [0.0, 20.0, 0.0])
        .unwrap();
    assert_eq!(m.vertices(Entities::Root).count(), 5);
    let same = m
        .add_edge(Entities::Root, [10.0, 0.0, 0.0], [0.0, 0.0, 0.0])
        .unwrap();
    assert_eq!(m.edges(Entities::Root).next(), Some(same));
    for bad in [
        vec![[0.0; 3], [1.0, 0.0, 0.0]],
        vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0; 3]],
        vec![[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
    ] {
        let err = m.add_face(Entities::Root, &bad, &[]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        coherent(&m);
    }
    let err = m.add_edge(Entities::Root, [1.0; 3], [1.0; 3]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
}

#[test]
fn a_hole_given_in_either_direction_stores_one_form() {
    let outer = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let hole = [
        [2.0, 2.0, 0.0],
        [4.0, 2.0, 0.0],
        [4.0, 4.0, 0.0],
        [2.0, 4.0, 0.0],
    ];
    let mut back = hole;
    back.reverse();
    let rings = |h: &[[f64; 3]]| {
        let mut m = Model::new();
        m.add_face(Entities::Root, &outer, &[h]).unwrap();
        coherent(&m);
        let run = m.as_raw().geometry[0].clone();
        wound(&run);
        let f = &run.mesh.faces[0];
        let points: Vec<_> = f.holes[0]
            .iter()
            .map(|&i| common::key(run.mesh.vertices[i as usize]))
            .collect();
        (run.mesh.vertices.len(), common::ring(points))
    };
    assert_eq!(rings(&hole), rings(&back));
}

#[test]
fn reverse_move_and_recompute() {
    let mut m = Model::new();
    let square = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let face = m.add_face(Entities::Root, &square, &[]).unwrap();
    let red = m
        .add_material(
            "Red",
            skpwright::Color {
                r: 200,
                g: 0,
                b: 0,
                a: 255,
            },
        )
        .unwrap();
    m.face_mut(face)
        .unwrap()
        .set_front_material(Some(red))
        .unwrap();
    m.face_mut(face).unwrap().reverse().unwrap();
    coherent(&m);
    assert_eq!(m.face(face).unwrap().normal(), [0.0, 0.0, -1.0]);
    assert_eq!(m.face(face).unwrap().back_material(), Some(red));
    assert_eq!(m.face(face).unwrap().front_material(), None);
    wound(&m.as_raw().geometry[0]);
    let v: Vec<_> = m.vertices(Entities::Root).collect();
    let taken = m.point(v[1]).unwrap();
    assert_eq!(
        m.set_point(v[0], taken).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    let normal = m.face(face).unwrap().normal();
    for i in [2, 3] {
        let p = m.point(v[i]).unwrap();
        m.set_point(v[i], [p[0], p[1], 1.0 / 3.0]).unwrap();
    }
    coherent(&m);
    assert_eq!(m.face(face).unwrap().normal(), normal, "not recomputed");
    m.face_mut(face).unwrap().recompute_normal().unwrap();
    assert_ne!(m.face(face).unwrap().normal(), normal);
    let run = &m.as_raw().geometry[0];
    inches_complete(run);
    assert!(run.mesh.vertices_in.iter().any(|p| p[2] == 1.0 / 3.0));
}

/// `tests/author_built.rs` `built()` made through the API.
fn built() -> Model {
    let mut m = Model::new();
    let red = m
        .add_material(
            "Red",
            skpwright::Color {
                r: 200,
                g: 30,
                b: 30,
                a: 255,
            },
        )
        .unwrap();
    let parts = m.add_layer("Parts").unwrap();
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    let cube = |m: &mut Model, within, size: f64, paint| {
        for f in cube_faces() {
            let points = f.map(|p| p.map(|c| c / S * size * S));
            let face = m.add_face(within, &points, &[]).unwrap();
            m.face_mut(face).unwrap().set_front_material(paint).unwrap();
        }
    };
    cube(&mut m, Entities::Definition(part), 0.5, None);
    cube(&mut m, Entities::Root, 1.0, Some(red));
    for x in [2.0, 3.0] {
        let i = m
            .add_instance(
                Entities::Root,
                part,
                Transform::translation([x * S, 0.0, 0.0]),
            )
            .unwrap();
        m.instance_mut(i).unwrap().set_layer(parts).unwrap();
    }
    coherent(&m);
    m
}

#[test]
fn a_built_box_model_is_the_hand_built_one() {
    let m = built();
    for release in [Release::R2017, Release::LATEST] {
        let read = write(&m, release);
        let root = read
            .geometry
            .iter()
            .find(|r| r.def_index.is_none())
            .unwrap();
        let part = read
            .geometry
            .iter()
            .find(|r| r.def_index.is_some())
            .unwrap();
        for run in [root, part] {
            let t = &run.mesh;
            assert_eq!((t.vertices.len(), t.edges.len(), t.faces.len()), (8, 12, 6));
        }
        assert_eq!(root.placed.len(), 2);
        let far = part
            .mesh
            .vertices
            .iter()
            .map(|v| v[0].max(v[1]).max(v[2]))
            .fold(0.0f64, f64::max);
        assert!((far - 0.5).abs() < 1e-12);
        for f in &root.mesh.faces {
            assert_eq!(
                common::mat_name(&read, f.front_material).as_deref(),
                Some("Red")
            );
        }
        let mut xs: Vec<f64> = read.scene().iter().map(|n| n.world[3]).collect();
        xs.sort_by(f64::total_cmp);
        assert!((xs[0] - 2.0).abs() < 1e-9 && (xs[1] - 3.0).abs() < 1e-9);
    }
    let a = without_guids(&m, Release::R2017);
    let b = without_guids(&m, Release::LATEST);
    common::assert_equivalent_geometry(&a, &b, "built", true);
}

fn skp_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            skp_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "skp") {
            out.push(path);
        }
    }
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// A point of a mesh, by position: rounded off the halves that typed
/// lengths fall on.
type Point = [i64; 3];

fn point(mesh: &Mesh, v: u32) -> Point {
    mesh.vertices[v as usize].map(|c| (c * 1e6 + 0.123).round() as i64)
}

fn inches(mesh: &Mesh, v: u32) -> [f64; 3] {
    mesh.vertices[v as usize].map(|c| c / 0.0254)
}

fn arc_of(a: &Arc) -> CurveArc {
    let mut out = CurveArc::default();
    out.center = a.center_m.map(|c| c / 0.0254);
    out.normal = a.normal;
    out.x_axis = a.x_axis_m.map(|c| c / 0.0254);
    out.y_axis = a.y_axis_m.map(|c| c / 0.0254);
    out.radius = a.radius_m / 0.0254;
    out.start_rad = a.start_rad;
    out.end_rad = a.end_rad;
    out
}

/// `arc_of` with the lengths in the inches the writer of `release` takes
/// for them: the stream writer's divide by the reader's inches per meter,
/// the archive writer's by the meters per inch, each moved to the neighbor
/// that reads back as the very meters.
fn arc_as_written(a: &Arc, release: Release) -> CurveArc {
    let inches = |m: f64| {
        let stream = release == Release::R2017;
        let read = |x: f64| if stream { x / S } else { x * 0.0254 };
        let guess = if stream { m * S } else { m / 0.0254 };
        if read(guess) == m {
            return guess;
        }
        (1..=4u64)
            .flat_map(|d| {
                [
                    guess.to_bits().wrapping_add(d),
                    guess.to_bits().wrapping_sub(d),
                ]
            })
            .map(f64::from_bits)
            .find(|&x| read(x) == m)
            .unwrap_or(guess)
    };
    let mut out = arc_of(a);
    out.center = a.center_m.map(inches);
    out.x_axis = a.x_axis_m.map(inches);
    out.y_axis = a.y_axis_m.map(inches);
    out.radius = inches(a.radius_m);
    out
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

fn arc_start(a: &CurveArc) -> [f64; 3] {
    let (sin, cos) = a.start_rad.sin_cos();
    std::array::from_fn(|k| a.center[k] + a.x_axis[k] * cos + a.y_axis[k] * sin)
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d: [f64; 3] = std::array::from_fn(|k| a[k] - b[k]);
    dot(d, d).sqrt()
}

/// E1.b: the arc starts at an end of the chain, or at any vertex of a
/// closed one.
fn starts_on_the_chain(a: &CurveArc, mesh: &Mesh, members: &[[u32; 2]]) -> bool {
    let mut uses = std::collections::HashMap::new();
    for &v in members.iter().flatten() {
        *uses.entry(v).or_insert(0) += 1;
    }
    let closed = uses.values().all(|&n| n == 2);
    uses.iter()
        .filter(|x| closed || *x.1 == 1)
        .any(|x| distance(inches(mesh, *x.0), arc_start(a)) <= 1e-6)
}

/// The members, in the order of the edge list, already run as `add_curve`
/// leaves them: one directed chain from the arc's start towards its end.
fn in_order(a: &CurveArc, mesh: &Mesh, members: &[[u32; 2]]) -> bool {
    let Some(first) = members.first() else {
        return false;
    };
    let next = inches(mesh, first[1]);
    let angle = arcs::parameter(a.center, a.x_axis, a.y_axis, next) - a.start_rad;
    members.windows(2).all(|w| w[0][1] == w[1][0])
        && distance(inches(mesh, first[0]), arc_start(a)) <= 1e-6
        && angle.rem_euclid(std::f64::consts::TAU) < std::f64::consts::PI
}

/// The positions in the edge list of each curve's members.
fn members_of(mesh: &Mesh, curves: usize) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); curves];
    for (at, e) in mesh.edges.iter().enumerate() {
        if let Some(list) = e.curve.and_then(|c| out.get_mut(c as usize)) {
            list.push(at);
        }
    }
    out
}

fn bare(mesh: Mesh) -> RawModel {
    let mut raw = RawModel::default();
    raw.geometry.push(GeometryRun {
        mesh,
        ..Default::default()
    });
    raw
}

fn ends_of(mesh: &Mesh, at: &[usize]) -> Vec<[u32; 2]> {
    at.iter()
        .map(|&i| [mesh.edges[i].v0, mesh.edges[i].v1])
        .collect()
}

/// A curve's edges whichever way and in whichever order they run.
fn edge_set(mesh: &Mesh, ends: &[[u32; 2]]) -> Vec<[Point; 2]> {
    let mut out: Vec<_> = ends
        .iter()
        .map(|e| {
            let mut p = e.map(|v| point(mesh, v));
            p.sort_unstable();
            p
        })
        .collect();
    out.sort_unstable();
    out
}

/// E1.2: field by field, the lengths a twin holds within 8 units in the
/// last place and the radius within 1e-12 relative.
fn same_arc(a: &CurveArc, b: &CurveArc) -> bool {
    let near = |a: [f64; 3], b: [f64; 3]| {
        a.iter()
            .zip(b)
            .all(|(&x, y)| x == y || (x.to_bits() as i64).abs_diff(y.to_bits() as i64) <= 8)
    };
    near(a.center, b.center)
        && near(a.x_axis, b.x_axis)
        && near(a.y_axis, b.y_axis)
        && (a.radius - b.radius).abs() <= 1e-12 * a.radius.abs()
        && a.normal == b.normal
        && (a.start_rad, a.end_rad) == (b.start_rad, b.end_rad)
}

/// What a file holds of the curves and their member edges, apart from ids;
/// an arc's radius beside the rest, which is compared by bits.
fn curve_records(m: &RawModel) -> Vec<(String, f64)> {
    let run = &m.geometry[0];
    let mesh = &run.mesh;
    let members = members_of(mesh, run.curves.len());
    let mut out: Vec<_> = run
        .curves
        .iter()
        .zip(members)
        .map(|(c, at)| {
            let edges: Vec<_> = at
                .iter()
                .map(|&i| {
                    let e = &mesh.edges[i];
                    let ends = [e.v0, e.v1].map(|v| mesh.vertices[v as usize].map(f64::to_bits));
                    (ends, e.soft, e.smooth, e.hidden)
                })
                .collect();
            let mut arc = c.arc.clone();
            let radius = arc
                .as_mut()
                .map_or(0.0, |a| std::mem::take(&mut a.radius_m));
            (format!("{} {arc:?} {edges:?}", c.members), radius)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    out
}

/// E1: every curve of every committed file, made again from its edges
/// shuffled and turned about.
#[test]
fn curves_rebuilt_from_shuffled_edges_read_back_the_same() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files = Vec::new();
    skp_files(&corpus, &mut files);
    files.sort();
    let (mut made, mut own_order) = (0, 0);
    let mut rng = Rng(0x1234_5678);
    for path in files {
        let Ok(original) = RawModel::read(&path) else {
            continue;
        };
        let name = path.display();
        for run in original.geometry.iter().filter(|r| !r.curves.is_empty()) {
            let n = run.mesh.edges.len();
            let members = members_of(&run.mesh, run.curves.len());

            // Shuffled and turned.
            let mut order: Vec<usize> = (0..n).collect();
            for i in (1..n).rev() {
                order.swap(i, rng.below(i + 1));
            }
            let mut mesh = run.mesh.clone();
            mesh.faces.clear();
            let mut to = vec![0; n];
            for (at, &from) in order.iter().enumerate() {
                let mut e = run.mesh.edges[from];
                to[from] = at;
                (e.curve, e.layer, e.material) = (None, 0, None);
                if rng.below(2) == 1 {
                    std::mem::swap(&mut e.v0, &mut e.v1);
                }
                mesh.edges[at] = e;
            }
            let mut m = Model::from_raw(bare(mesh));
            let all: Vec<_> = m.edges(Entities::Root).collect();
            let mut given = Vec::new();
            for (curve, at) in run.curves.iter().zip(&members) {
                let mut edges: Vec<_> = at.iter().map(|&i| all[to[i]]).collect();
                for i in (1..edges.len()).rev() {
                    edges.swap(i, rng.below(i + 1));
                }
                let arc = curve.arc.as_ref().map(arc_of);
                let ends = ends_of(&run.mesh, at);
                m.add_curve(Entities::Root, &edges, arc.clone())
                    .unwrap_or_else(|e| panic!("{name}: {arc:?}: {e}"));
                // An arc off its chain has no vertex at its start.
                let on_chain = arc
                    .as_ref()
                    .is_some_and(|a| starts_on_the_chain(a, &run.mesh, &ends));
                given.push((edge_set(&run.mesh, &ends), at.len(), arc, on_chain));
                made += 1;
            }
            coherent(&m);
            for release in [Release::R2017, Release::LATEST] {
                let read = write(&m, release);
                let held = &read.geometry[0];
                let mesh = &held.mesh;
                let mut got: Vec<_> = held
                    .curves
                    .iter()
                    .zip(members_of(mesh, held.curves.len()))
                    .map(|(c, at)| {
                        let ends = ends_of(mesh, &at);
                        // E1.3.
                        assert!(
                            ends.windows(2).all(|w| w[0][1] == w[1][0]),
                            "{name} {release:?}: {ends:?} is not one chain"
                        );
                        let arc = c.arc.as_ref().map(arc_of);
                        if let Some(a) = &arc {
                            let fault = arcs::fault(
                                &ends,
                                |v| inches(mesh, v),
                                a.center,
                                a.x_axis,
                                a.y_axis,
                                a.start_rad,
                            );
                            assert_eq!(fault, None, "{name} {release:?}: {a:?}");
                        }
                        let first = inches(mesh, ends[0][0]);
                        (edge_set(mesh, &ends), c.members as usize, arc, first)
                    })
                    .collect();
                assert_eq!(got.len(), given.len(), "{name} {release:?}");
                for (edges, count, arc, on_chain) in &given {
                    let at = got.iter().position(|x| {
                        x.0 == *edges
                            && x.1 == *count
                            && match (&x.2, arc) {
                                (None, None) => true,
                                (Some(a), Some(b)) => same_arc(a, b),
                                _ => false,
                            }
                    });
                    let at = at.unwrap_or_else(|| panic!("{name} {release:?}: {arc:?} is gone"));
                    if let (true, Some(a)) = (*on_chain, &got[at].2) {
                        let first = got[at].3;
                        assert!(
                            distance(first, arc_start(a)) <= 1e-6,
                            "{name} {release:?}: {a:?} starts elsewhere"
                        );
                    }
                    got.swap_remove(at);
                }
            }

            // E1.4: the arcs the file already holds in order, unshuffled,
            // are written as the file's own are.
            let kept: Vec<usize> = (0..run.curves.len())
                .filter(|&c| {
                    let ends = ends_of(&run.mesh, &members[c]);
                    run.curves[c]
                        .arc
                        .as_ref()
                        .is_some_and(|a| in_order(&arc_of(a), &run.mesh, &ends))
                })
                .collect();
            if kept.is_empty() {
                continue;
            }
            let mut mesh = run.mesh.clone();
            mesh.faces.clear();
            for e in &mut mesh.edges {
                (e.curve, e.layer, e.material) = (None, 0, None);
            }
            let mut own = bare(mesh.clone());
            for (i, &c) in kept.iter().enumerate() {
                for &at in &members[c] {
                    own.geometry[0].mesh.edges[at].curve = Some(i as u32);
                }
                own.geometry[0].curves.push(run.curves[c].clone());
            }
            let own = Model::from_raw(own);
            for release in [Release::R2017, Release::LATEST] {
                let mut m = Model::from_raw(bare(mesh.clone()));
                let all: Vec<_> = m.edges(Entities::Root).collect();
                for &c in &kept {
                    let edges: Vec<_> = members[c].iter().map(|&i| all[i]).collect();
                    let arc = run.curves[c].arc.as_ref();
                    let arc = arc.map(|a| arc_as_written(a, release));
                    m.add_curve(Entities::Root, &edges, arc)
                        .unwrap_or_else(|e| panic!("{name}: {e}"));
                }
                let got = curve_records(&write(&m, release));
                let want = curve_records(&write(&own, release));
                assert_eq!(got.len(), want.len(), "{name} {release:?}");
                for (got, want) in got.iter().zip(&want) {
                    assert_eq!(got.0, want.0, "{name} {release:?}");
                    assert!(
                        (got.1 - want.1).abs() <= 1e-12 * want.1.abs(),
                        "{name} {release:?}: {} {}",
                        got.1,
                        want.1
                    );
                }
            }
            own_order += kept.len();
        }
    }
    eprintln!("{made} made, {own_order} arcs in the file's own order");
    assert!(made > 80_000 && own_order > 400);
}

/// An arc of radius 10 about the origin from 0 to a half turn.
fn half() -> (CurveArc, Vec<[f64; 3]>) {
    let mut arc = CurveArc::default();
    arc.center = [0.0; 3];
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [10.0, 0.0, 0.0];
    arc.y_axis = [0.0, 10.0, 0.0];
    arc.radius = 10.0;
    arc.start_rad = 0.0;
    arc.end_rad = std::f64::consts::PI;
    let points = (0..=4)
        .map(|i| {
            let a = std::f64::consts::PI * i as f64 / 4.0;
            [10.0 * a.cos(), 10.0 * a.sin(), 0.0]
        })
        .collect();
    (arc, points)
}

fn arc_edges(m: &mut Model, points: &[[f64; 3]]) -> Vec<skpwright::EdgeId> {
    points
        .windows(2)
        .map(|w| m.add_edge(Entities::Root, w[0], w[1]).unwrap())
        .collect()
}

/// The curve's arc as given, its members run from the chain end nearest
/// the arc's start.
fn holds_as_given(m: &Model, curve: skpwright::CurveId, arc: &CurveArc) {
    assert_eq!(m.curve(curve).unwrap().arc().as_ref(), Some(arc));
    let run = &m.as_raw().geometry[0];
    let ends: Vec<_> = (run.mesh.edges.iter())
        .filter(|e| e.curve.is_some())
        .map(|e| [e.v0, e.v1])
        .collect();
    let fault = arcs::fault(
        &ends,
        |v| inches(&run.mesh, v),
        arc.center,
        arc.x_axis,
        arc.y_axis,
        arc.start_rad,
    );
    assert_eq!(fault, None, "{arc:?}");
}

/// The one arc a written file holds. The stream container stores no
/// radius: it is read as the length of the x axis.
fn arc_read_back(m: &Model, release: Release, arc: &CurveArc) {
    let read = write(m, release);
    let got: Vec<_> = read.geometry[0]
        .curves
        .iter()
        .filter_map(|c| c.arc.as_ref().map(arc_of))
        .collect();
    assert_eq!(got.len(), 1, "{release:?}");
    let mut want = arc.clone();
    if release == Release::R2017 {
        want.radius = dot(arc.x_axis, arc.x_axis).sqrt();
    }
    let got = &got[0];
    let near =
        |a: [f64; 3], b: [f64; 3], within: f64| (0..3).all(|k| (a[k] - b[k]).abs() <= within);
    assert!(
        near(got.center, want.center, 1e-9)
            && near(got.normal, want.normal, 0.0)
            && near(got.x_axis, want.x_axis, 1e-9)
            && near(got.y_axis, want.y_axis, 1e-9)
            && (got.radius - want.radius).abs() <= 1e-9
            && (got.start_rad, got.end_rad) == (want.start_rad, want.end_rad),
        "{release:?}: {got:?} for {want:?}"
    );
}

#[test]
fn a_curve_is_one_chain_of_free_edges_with_any_finite_arc() {
    let mut m = Model::new();
    let (arc, points) = half();
    let e = arc_edges(&mut m, &points);
    let kind = |r: Result<skpwright::CurveId, skpwright::Error>| r.unwrap_err().kind();
    assert_eq!(
        kind(m.add_curve(Entities::Root, &[e[0], e[2]], None)),
        ErrorKind::InvalidInput
    );
    let branch = m
        .add_edge(Entities::Root, points[1], [0.0, 0.0, 5.0])
        .unwrap();
    assert_eq!(
        kind(m.add_curve(Entities::Root, &[e[0], e[1], branch], None)),
        ErrorKind::InvalidInput
    );
    let mut bad = arc.clone();
    bad.start_rad = f64::NAN;
    assert_eq!(
        kind(m.add_curve(Entities::Root, &e, Some(bad))),
        ErrorKind::InvalidInput
    );
    // A start off the chain, before its first vertex and just past it, and
    // a radius that is not the length of the x axis.
    let mut arcs_given = Vec::new();
    for start in [-0.5, 0.3] {
        let mut off = arc.clone();
        off.start_rad = start;
        arcs_given.push(off);
    }
    for radius in [10.001, 10.0 * (1.0 + 1e-8), 10.0 * (1.0 - 1e-8)] {
        let mut two = arc.clone();
        two.radius = radius;
        arcs_given.push(two);
    }
    for given in arcs_given {
        let mut m = m.clone();
        let curve = m
            .add_curve(
                Entities::Root,
                &[e[2], e[0], e[3], e[1]],
                Some(given.clone()),
            )
            .unwrap_or_else(|e| panic!("{given:?}: {e}"));
        coherent(&m);
        holds_as_given(&m, curve, &given);
        for release in [Release::R2017, Release::LATEST] {
            arc_read_back(&m, release, &given);
        }
    }
    coherent(&m);
    let curve = m
        .add_curve(Entities::Root, &[e[2], e[0], e[3], e[1]], Some(arc))
        .unwrap();
    coherent(&m);
    assert_eq!(m.curve(curve).unwrap().edges().len(), 4);
    assert_eq!(
        kind(m.add_curve(Entities::Root, &e[..1], None)),
        ErrorKind::InvalidInput
    );
}

/// A sheared arc, one axis longer than the other and not square to it,
/// runs from its start in both containers. The angle of a point's
/// projections onto such axes does not order it.
#[test]
fn a_sheared_arc_is_one_chain_from_its_start() {
    let mut arc = CurveArc::default();
    arc.center = [0.0; 3];
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [13.582, 0.0, 0.0];
    let along = -6.889 * 10.0 / 13.582;
    arc.y_axis = [along, (9.594f64 * 9.594 - along * along).sqrt(), 0.0];
    arc.radius = 13.582;
    arc.start_rad = 0.0;
    arc.end_rad = 1.5 * std::f64::consts::PI;
    let points: Vec<[f64; 3]> = (0..=12)
        .map(|i| {
            let (sin, cos) = (arc.end_rad * f64::from(i) / 12.0).sin_cos();
            std::array::from_fn(|k| arc.x_axis[k] * cos + arc.y_axis[k] * sin)
        })
        .collect();
    let mut m = Model::new();
    let mut edges = arc_edges(&mut m, &points);
    edges.reverse();
    edges.swap(2, 7);
    let curve = m
        .add_curve(Entities::Root, &edges, Some(arc.clone()))
        .unwrap();
    coherent(&m);
    holds_as_given(&m, curve, &arc);
    for release in [Release::R2017, Release::LATEST] {
        let read = write(&m, release);
        let mesh = &read.geometry[0].mesh;
        let ends: Vec<_> = (mesh.edges.iter())
            .filter(|e| e.curve.is_some())
            .map(|e| [e.v0, e.v1])
            .collect();
        assert_eq!(ends.len(), 12, "{release:?}");
        let fault = arcs::fault(
            &ends,
            |v| inches(mesh, v),
            arc.center,
            arc.x_axis,
            arc.y_axis,
            arc.start_rad,
        );
        assert_eq!(fault, None, "{release:?}");
        arc_read_back(&m, release, &arc);
    }
}

/// A full circle whose start lies between two vertices is run from the
/// nearer one toward increasing parameter.
#[test]
fn a_circle_starts_at_the_vertex_nearest_its_start() {
    let (mut arc, _) = half();
    arc.end_rad = std::f64::consts::TAU;
    let step = std::f64::consts::TAU / 12.0;
    let points: Vec<[f64; 3]> = (0..12)
        .map(|i| {
            let (sin, cos) = (step * f64::from(i)).sin_cos();
            [10.0 * cos, 10.0 * sin, 0.0]
        })
        .collect();
    for start in [0.1, 0.4, -0.1] {
        let mut arc = arc.clone();
        arc.start_rad = start;
        arc.end_rad = start + std::f64::consts::TAU;
        let mut m = Model::new();
        let edges: Vec<_> = (0..12)
            .rev()
            .map(|i| {
                m.add_edge(Entities::Root, points[(i + 1) % 12], points[i])
                    .unwrap()
            })
            .collect();
        let curve = m
            .add_curve(Entities::Root, &edges, Some(arc.clone()))
            .unwrap();
        coherent(&m);
        holds_as_given(&m, curve, &arc);
        for release in [Release::R2017, Release::LATEST] {
            let read = write(&m, release);
            let mesh = &read.geometry[0].mesh;
            let ends: Vec<_> = (mesh.edges.iter())
                .filter(|e| e.curve.is_some())
                .map(|e| [e.v0, e.v1])
                .collect();
            let fault = arcs::fault(
                &ends,
                |v| inches(mesh, v),
                arc.center,
                arc.x_axis,
                arc.y_axis,
                arc.start_rad,
            );
            assert_eq!(fault, None, "{start} {release:?}");
        }
    }
}

/// An arc whose start is nearer the far end of its chain than the near
/// one: `add_curve` runs the chain from the far end, and a written file is
/// to hold it that way.
#[test]
fn an_arc_nearer_the_far_end_of_its_chain_is_written_as_one_chain() {
    let (mut arc, points) = half();
    arc.start_rad = 2.9;
    arc.end_rad = 2.9 + std::f64::consts::PI;
    written_as_one_chain(&points, &arc);
}

/// An arc whose start lies inside its chain, more than half an edge past
/// the first vertex: the middle of the first edge is behind the start, and
/// by parameter it sorts last.
#[test]
fn an_arc_starting_past_the_middle_of_its_first_edge_is_written_as_one_chain() {
    let (mut arc, points) = half();
    arc.start_rad = 0.6;
    arc.end_rad = 0.6 + std::f64::consts::PI;
    written_as_one_chain(&points, &arc);
}

/// `add_curve` takes the arc over the points and both containers hold it
/// as one chain from the end nearest its start.
fn written_as_one_chain(points: &[[f64; 3]], arc: &CurveArc) {
    let mut m = Model::new();
    let edges = arc_edges(&mut m, points);
    let curve = m
        .add_curve(Entities::Root, &edges, Some(arc.clone()))
        .unwrap();
    holds_as_given(&m, curve, arc);
    for release in [Release::R2017, Release::LATEST] {
        let read = write(&m, release);
        let mesh = &read.geometry[0].mesh;
        let ends: Vec<_> = (mesh.edges.iter())
            .filter(|e| e.curve.is_some())
            .map(|e| [e.v0, e.v1])
            .collect();
        let fault = arcs::fault(
            &ends,
            |v| inches(mesh, v),
            arc.center,
            arc.x_axis,
            arc.y_axis,
            arc.start_rad,
        );
        assert_eq!(fault, None, "{release:?}");
    }
}

/// R6.2.
#[test]
fn a_radial_dimension_is_on_an_edge_of_an_arc() {
    let mut m = Model::new();
    let (arc, points) = half();
    let e = arc_edges(&mut m, &points);
    let straight = m
        .add_edge(Entities::Root, [0.0, 0.0, 5.0], [1.0, 0.0, 5.0])
        .unwrap();
    m.add_curve(Entities::Root, &e, Some(arc)).unwrap();
    let refused = m.add_radial_dimension(Entities::Root, straight, RadialDimensionData::default());
    assert_eq!(refused.unwrap_err().kind(), ErrorKind::InvalidInput);
    let id = m
        .add_radial_dimension(Entities::Root, e[1], RadialDimensionData::default())
        .unwrap();
    coherent(&m);
    assert_eq!(m.radial_dimension(id).unwrap().edge(), Some(e[1]));
    for release in [Release::R2017, Release::LATEST] {
        let read = write(&m, release);
        assert_eq!(read.radial_dimensions.len(), 1, "{release:?}");
        assert!(read.radial_dimensions[0].edge.is_some());
    }
}

#[test]
fn anchors_on_edges_and_vertices_keep_their_entity() {
    let mut m = Model::new();
    let edge = m
        .add_edge(Entities::Root, [0.0; 3], [10.0, 0.0, 0.0])
        .unwrap();
    let vertex = m.vertices(Entities::Root).next().unwrap();
    let text = m
        .add_text(
            Entities::Root,
            "t",
            Anchor::OnEdge {
                entity: EntityId::Edge(edge),
                path: vec![],
                parameter: 0.25,
            },
            TextData::default(),
        )
        .unwrap();
    coherent(&m);
    let id = m
        .add_dimension(
            Entities::Root,
            Anchor::Vertex {
                entity: EntityId::Vertex(vertex),
                path: vec![],
            },
            Anchor::EdgeMidpoint {
                entity: EntityId::Edge(edge),
                path: vec![],
            },
            DimensionData::default(),
        )
        .unwrap();
    coherent(&m);
    let _ = (text, id);
    let raw = m.as_raw();
    assert_eq!(raw.texts[0].anchor.kind, 5);
    assert_eq!(raw.texts[0].anchor.point_m[0], 0.25);
    assert_eq!(raw.dimensions[0].start.kind, 2);
    assert_eq!(raw.dimensions[0].end.kind, 4);
    for release in [Release::R2017, Release::LATEST] {
        let read = write(&m, release);
        assert_eq!(read.check_coherent(), Ok(()), "{release:?}");
        assert!(read.texts[0].anchor.entity.is_some());
        assert!(read.dimensions[0].start.entity.is_some());
    }
}

/// Each condition of a circular arc, missed by 1e-8 and by 1e-11, is
/// accepted, and the arc is read back as given.
#[test]
fn an_arc_that_is_not_circular_is_accepted() {
    let mut m = Model::new();
    let (arc, points) = half();
    let e = arc_edges(&mut m, &points);
    let bent = |d: f64| {
        let turned = [10.0 * d.sin(), 10.0 * d.cos(), 0.0];
        let mut out: Vec<(&str, CurveArc)> = Vec::new();
        let mut add = |what, change: &dyn Fn(&mut CurveArc)| {
            let mut a = arc.clone();
            change(&mut a);
            out.push((what, a));
        };
        add("normal not of unit length", &|a| {
            a.normal = [0.0, 0.0, 1.0 + d]
        });
        add("axes not square", &|a| a.y_axis = turned);
        add("x axis out of the plane", &|a| {
            a.x_axis = [10.0 * d.cos(), 0.0, 10.0 * d.sin()]
        });
        add("y axis out of the plane", &|a| {
            a.y_axis = [0.0, 10.0 * d.cos(), 10.0 * d.sin()]
        });
        add("y axis not the radius", &|a| {
            a.y_axis = [0.0, 10.0 * (1.0 + d), 0.0]
        });
        out
    };
    for (what, a) in bent(1e-8).into_iter().chain(bent(1e-11)) {
        let mut m = m.clone();
        let curve = m
            .add_curve(Entities::Root, &e, Some(a.clone()))
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        coherent(&m);
        assert_eq!(m.curve(curve).unwrap().arc(), Some(a.clone()), "{what}");
        for release in [Release::R2017, Release::LATEST] {
            arc_read_back(&m, release, &a);
        }
    }
}

/// E4: an edge's reference to a curve the run does not hold stays.
#[test]
fn a_reference_to_no_curve_outlives_an_addition() {
    let mut m = Model::new();
    m.add_edge(Entities::Root, [0.0; 3], [10.0, 0.0, 0.0])
        .unwrap();
    let mut raw = m.into_raw();
    let root = raw
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .unwrap();
    raw.geometry[root].mesh.edges[0].curve = Some(7);
    let before = raw.check_coherent();
    let mut m = Model::from_raw(raw);
    m.add_edge(Entities::Root, [0.0, 0.0, 5.0], [10.0, 0.0, 5.0])
        .unwrap();
    assert_eq!(m.as_raw().geometry[root].mesh.edges[0].curve, Some(7));
    assert_eq!(m.as_raw().check_coherent(), before);
}

// E2: `reverse` leaves each physical side of a face looking as it did.

/// A square face in one of three planes, with a textured material.
fn textured(corners: [[f64; 3]; 4]) -> (Model, FaceId, MaterialId) {
    let mut m = Model::new();
    let file = common::model("2017/png-texture.skp");
    let png = file
        .materials
        .iter()
        .find_map(|m| match m {
            Material::Textured { image_bytes, .. } => image_bytes.clone(),
            _ => None,
        })
        .unwrap();
    let material = m.add_textured_material("T", png, [10.0, 20.0]).unwrap();
    let face = m.add_face(Entities::Root, &corners, &[]).unwrap();
    (m, face, material)
}

const PLANES: [[[f64; 3]; 4]; 3] = [
    // Horizontal, upright and slanted.
    [
        [0.0, 0.0, 3.0],
        [40.0, 0.0, 3.0],
        [40.0, 30.0, 3.0],
        [0.0, 30.0, 3.0],
    ],
    [
        [5.0, 0.0, 0.0],
        [5.0, 40.0, 0.0],
        [5.0, 40.0, 30.0],
        [5.0, 0.0, 30.0],
    ],
    [
        [0.0, 0.0, 0.0],
        [40.0, 0.0, 10.0],
        [40.0, 30.0, 25.0],
        [0.0, 30.0, 15.0],
    ],
];

/// The UV of each corner and of the middle, on one side.
fn uvs(
    m: &Model,
    face: FaceId,
    side: Side,
    material: MaterialId,
    corners: &[[f64; 3]; 4],
) -> Vec<[f64; 2]> {
    let map = m.uv_map(face, side, material).unwrap();
    let middle = std::array::from_fn(|k| corners.iter().map(|p| p[k]).sum::<f64>() / 4.0);
    corners
        .iter()
        .chain([&middle])
        .map(|&p| map.apply(p))
        .collect()
}

#[track_caller]
fn same_uvs(a: &[[f64; 2]], b: &[[f64; 2]], what: &str) {
    for (a, b) in a.iter().zip(b) {
        for k in 0..2 {
            assert!((a[k] - b[k]).abs() < 1e-9, "{what}: {a:?} {b:?}");
        }
    }
}

/// Place the listed sides so three corners have chosen coordinates.
fn position(m: &mut Model, face: FaceId, corners: &[[f64; 3]; 4], sides: &[Side]) {
    let normal = m.face(face).unwrap().normal();
    let mut t = FaceTexture::identity();
    for &side in sides {
        let (first, at) = match side {
            Side::Front => ([0.25, 0.5], 0),
            _ => ([2.0, -1.0], 1),
        };
        let pairs = [
            (corners[0], first),
            (corners[1], [first[0] + 3.0, first[1] + 0.5]),
            (corners[3], [first[0] - 0.25, first[1] + 2.0]),
        ];
        let matrix = FaceTexture::fit(normal, &pairs, [10.0, 20.0]).unwrap();
        if at == 0 {
            t.front = matrix;
        } else {
            t.back = matrix;
        }
        t.flags[at] = 1;
    }
    m.face_mut(face).unwrap().set_texture(Some(t)).unwrap();
}

#[test]
fn reverse_keeps_what_each_physical_side_shows() {
    let cases: [(&[Side], bool); 6] = [
        (&[Side::Front], false),
        (&[Side::Back], false),
        (&[Side::Front, Side::Back], false),
        (&[Side::Front], true),
        (&[Side::Back], true),
        (&[Side::Front, Side::Back], true),
    ];
    for (plane, corners) in PLANES.iter().enumerate() {
        for (sides, positioned) in cases {
            let what = format!("plane {plane} {sides:?} positioned {positioned}");
            let (mut m, face, material) = textured(*corners);
            let mut f = m.face_mut(face).unwrap();
            for &side in sides {
                match side {
                    Side::Front => f.set_front_material(Some(material)).unwrap(),
                    _ => f.set_back_material(Some(material)).unwrap(),
                }
            }
            if positioned {
                position(&mut m, face, corners, sides);
            }
            let other = |s: Side| match s {
                Side::Front => Side::Back,
                _ => Side::Front,
            };
            let was: Vec<_> = sides
                .iter()
                .map(|&s| uvs(&m, face, s, material, corners))
                .collect();
            m.face_mut(face).unwrap().reverse().unwrap();
            coherent(&m);
            for (&side, was) in sides.iter().zip(&was) {
                same_uvs(&uvs(&m, face, other(side), material, corners), was, &what);
            }
            for release in [Release::R2017, Release::LATEST] {
                let read = Model::from_raw(write(&m, release));
                let face = read.faces(Entities::Root).next().unwrap();
                let material = read
                    .materials()
                    .find(|&x| read.material(x).unwrap().name() == "T")
                    .unwrap();
                for (&side, was) in sides.iter().zip(&was) {
                    let got = uvs(&read, face, other(side), material, corners);
                    same_uvs(&got, was, &format!("{what} {release:?}"));
                }
            }
        }
    }
}

#[test]
fn reverse_twice_restores_the_face() {
    for corners in &PLANES {
        for positioned in [false, true] {
            let (mut m, face, material) = textured(*corners);
            m.face_mut(face)
                .unwrap()
                .set_front_material(Some(material))
                .unwrap();
            if positioned {
                position(&mut m, face, corners, &[Side::Front]);
            }
            let was = m.as_raw().geometry.clone();
            m.face_mut(face).unwrap().reverse().unwrap();
            m.face_mut(face).unwrap().reverse().unwrap();
            coherent(&m);
            for (run, old) in m.as_raw().geometry.iter().zip(&was) {
                for (f, g) in run.mesh.faces.iter().zip(&old.mesh.faces) {
                    assert_eq!((&f.outer, &f.holes), (&g.outer, &g.holes));
                    assert_eq!(f.normal, g.normal);
                    assert_eq!(
                        (f.front_material, f.back_material),
                        (g.front_material, g.back_material)
                    );
                    let held = |t: &Option<Box<FaceTexture>>| {
                        t.as_deref().cloned().unwrap_or_else(FaceTexture::identity)
                    };
                    let (a, b) = (held(&f.texture), held(&g.texture));
                    for (x, y) in a
                        .front
                        .iter()
                        .chain(&a.back)
                        .zip(b.front.iter().chain(&b.back))
                    {
                        assert!((x - y).abs() <= 1e-12 * (1.0 + y.abs()), "{x} {y}");
                    }
                    assert_eq!(a.flags, b.flags);
                }
            }
        }
    }
}

/// E2.d: a face with no textured paint gets no placement.
#[test]
fn reverse_of_an_unpainted_face_adds_no_placement() {
    let (mut m, face, _) = textured(PLANES[0]);
    m.face_mut(face).unwrap().reverse().unwrap();
    assert!(m.face(face).unwrap().texture().is_none());
}

/// F5: a dangling reference at the place the new curve takes is cleared,
/// or the edge would join it.
#[test]
fn a_dangling_reference_to_the_new_curves_place_is_cleared() {
    let mut m = Model::new();
    let ends = [
        [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
        [[0.0, 5.0, 0.0], [10.0, 5.0, 0.0]],
        [[10.0, 5.0, 0.0], [20.0, 5.0, 0.0]],
        [[0.0, 15.0, 0.0], [10.0, 15.0, 0.0]],
    ];
    for [a, b] in ends {
        m.add_edge(Entities::Root, a, b).unwrap();
    }
    let mut raw = m.into_raw();
    let root = raw
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .unwrap();
    // The run has no curves, so a new one takes place 0.
    raw.geometry[root].mesh.edges[0].curve = Some(0);
    raw.geometry[root].mesh.edges[3].curve = Some(7);
    let mut m = Model::from_raw(raw);
    let edges: Vec<_> = m.edges(Entities::Root).collect();
    let curve = m
        .add_curve(Entities::Root, &[edges[1], edges[2]], None)
        .unwrap();
    assert_eq!(m.curve(curve).unwrap().edges().len(), 2);
    let mesh = &m.as_raw().geometry[root].mesh;
    assert_eq!(mesh.edges[0].curve, None);
    assert_eq!(mesh.edges[3].curve, Some(7));
}
