//! What geometry input leaves in the raw model: curves put in order, what
//! names their edges, meshes completed, and the cost of a large one.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use skpwright::unstable::raw::{GeometryRun, MeshEdge, RawModel};
use skpwright::{
    Anchor, CurveArc, Dictionary, EdgeId, Entities, EntityId, ErrorKind, Model, OwnerId, Release,
    TextData, Value, WriteEnv, WriteOptions,
};

const ROOT: Entities = Entities::Root;

fn coherent(m: &Model) {
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
}

fn write(m: &Model, release: Release) -> RawModel {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    RawModel::parse(&m.to_bytes(&options).unwrap().bytes).unwrap()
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

fn below(state: &mut u64, n: usize) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state % n as u64) as usize
}

type Point = [i64; 3];

/// One curve of a run: its member edges in the order of the edge list.
struct Held {
    edges: Vec<[Point; 2]>,
    arc: Option<String>,
    /// Whether the first member starts at the arc's start.
    at_start: bool,
    /// Whether the axes of its arc are not square to each other.
    skewed: bool,
}

fn curves(run: &GeometryRun) -> Vec<Held> {
    let mut edges = vec![Vec::new(); run.curves.len()];
    for e in &run.mesh.edges {
        if let Some(c) = e.curve {
            edges[c as usize].push([e.v0, e.v1]);
        }
    }
    let point = |v: u32| run.mesh.vertices[v as usize];
    let of = |(c, edges): (&skpwright::unstable::raw::Curve, Vec<[u32; 2]>)| {
        assert_eq!(c.members as usize, edges.len());
        // Off the halves that typed lengths fall on.
        let round = |v: f64| (v * 1e6 + 0.123).round() as i64;
        let arc = c.arc.as_ref().map(|a| {
            let lengths = [a.center_m, a.x_axis_m, a.y_axis_m].map(|v| v.map(round));
            let angles = [a.radius_m, a.start_rad, a.end_rad].map(round);
            format!("{lengths:?} {:?} {angles:?}", a.normal)
        });
        let at_start = c.arc.as_ref().is_some_and(|a| {
            let p = point(edges[0][0]);
            (0..3).all(|k| {
                let x = a.x_axis_m[k] * a.start_rad.cos() + a.y_axis_m[k] * a.start_rad.sin();
                (p[k] - a.center_m[k] - x).abs() < 1e-7
            })
        });
        let skewed = c.arc.as_ref().is_some_and(|a| {
            let along: f64 = (0..3).map(|k| a.x_axis_m[k] * a.y_axis_m[k]).sum();
            along.abs() > 1e-6 * a.radius_m * a.radius_m
        });
        Held {
            edges: (edges.iter())
                .map(|e| e.map(|v| point(v).map(round)))
                .collect(),
            arc,
            at_start,
            skewed,
        }
    };
    run.curves.iter().zip(edges).map(of).collect()
}

/// A curve whichever way and in whichever order its edges are.
fn shape(c: &Held) -> (Vec<[Point; 2]>, Option<String>) {
    let mut edges = c.edges.clone();
    edges.iter_mut().for_each(|e| e.sort_unstable());
    edges.sort_unstable();
    (edges, c.arc.clone())
}

/// Every curve of the committed files, made again from its edges shuffled
/// and turned about: the same edges and arc come back from both containers,
/// one after the other along the chain, an arc from its start. An arc that
/// starts at no end of its edges is refused.
#[test]
fn the_curves_of_the_files_are_made_again_in_order() {
    let mut files = Vec::new();
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    skp_files(&corpus, &mut files);
    files.sort();
    let (mut made, mut refused, mut own_order) = (0, 0, 0);
    let mut state = 0x1234_5678;
    for path in files {
        let Ok(original) = RawModel::read(&path) else {
            continue;
        };
        let name = path.display();
        for run in original.geometry.iter().filter(|r| !r.curves.is_empty()) {
            // The mesh alone, its edges shuffled, half of them turned.
            let n = run.mesh.edges.len();
            let mut order: Vec<usize> = (0..n).collect();
            for i in (1..n).rev() {
                order.swap(i, below(&mut state, i + 1));
            }
            let mut mesh = run.mesh.clone();
            mesh.faces.clear();
            let mut members = vec![Vec::new(); run.curves.len()];
            for (at, &from) in order.iter().enumerate() {
                let e = run.mesh.edges[from];
                let turned = below(&mut state, 2) == 1;
                mesh.edges[at] = MeshEdge {
                    v0: if turned { e.v1 } else { e.v0 },
                    v1: if turned { e.v0 } else { e.v1 },
                    curve: None,
                    layer: 0,
                    material: None,
                    ..e
                };
                if let Some(c) = e.curve {
                    members[c as usize].push(at);
                }
            }
            let mut raw = RawModel::default();
            raw.geometry.push(GeometryRun {
                mesh,
                ..Default::default()
            });
            let mut m = Model::from_raw(raw);
            let all: Vec<EdgeId> = m.edges(ROOT).collect();
            let mut kept = Vec::new();
            for ((c, members), held) in curves(run).into_iter().zip(members).zip(&run.curves) {
                let edges: Vec<EdgeId> = members.iter().map(|&i| all[i]).collect();
                let arc = held.arc.as_ref().map(|a| {
                    let mut out = CurveArc::default();
                    let inches = |v: [f64; 3]| v.map(|x| x / 0.0254);
                    out.center = inches(a.center_m);
                    out.normal = a.normal;
                    out.x_axis = inches(a.x_axis_m);
                    out.y_axis = inches(a.y_axis_m);
                    out.radius = a.radius_m / 0.0254;
                    out.start_rad = a.start_rad;
                    out.end_rad = a.end_rad;
                    out
                });
                match m.add_curve(ROOT, &edges, arc) {
                    Ok(id) => {
                        let mut given = edges.clone();
                        given.sort();
                        let mut held = m.curve(id).unwrap().edges();
                        held.sort();
                        assert_eq!(held, given, "{name}");
                        kept.push(c);
                    }
                    Err(e) => {
                        assert_eq!(e.kind(), ErrorKind::InvalidInput, "{name}");
                        assert!(c.arc.is_some(), "{name}: {e}");
                        refused += 1;
                    }
                }
            }
            coherent(&m);
            let mut want: Vec<_> = kept.iter().map(shape).collect();
            want.sort();
            let files = [Release::R2017, Release::LATEST].map(|r| write(&m, r));
            for m in std::iter::once(m.as_raw()).chain(&files) {
                let held = curves(&m.geometry[0]);
                for c in &held {
                    // The stream writer sorts an arc's edges by an angle that
                    // a skewed frame, of two arcs of one file, does not give.
                    let run_on = c.edges.windows(2).all(|w| w[0][1] == w[1][0]);
                    assert!(run_on || c.skewed, "{name}");
                    if !run_on {
                        continue;
                    }
                    assert!(c.arc.is_none() || c.at_start, "{name}");
                }
                let mut got: Vec<_> = held.iter().map(shape).collect();
                got.sort();
                assert!(
                    got == want,
                    "{name} {:?}",
                    got.iter().zip(&want).find(|x| x.0 != x.1)
                );
            }
            // An arc the file itself holds in order is held as in the file.
            let mut by_shape: HashMap<_, Vec<_>> = HashMap::new();
            for c in curves(&m.as_raw().geometry[0]) {
                by_shape.entry(shape(&c)).or_default().push(c.edges);
            }
            for c in kept.iter().filter(|c| c.at_start) {
                if c.edges.windows(2).all(|w| w[0][1] == w[1][0]) {
                    assert!(by_shape[&shape(c)].contains(&c.edges), "{name}");
                    own_order += 1;
                }
            }
            made += kept.len();
        }
    }
    eprintln!("{made} made, {refused} refused, {own_order} arcs in the file's own order");
    assert!(made > 80_000 && refused < 250 && own_order > 400);
}

/// What names an edge, or a point on it, follows when a curve puts its
/// edges in order.
#[test]
fn dictionaries_handles_and_anchors_follow_a_reordered_edge() {
    let mut m = Model::new();
    let p = |x: f64| [x, 0.0, 0.0];
    let spare = m.add_edge(ROOT, [0.0, 9.0, 0.0], [1.0, 9.0, 0.0]).unwrap();
    let c = m.add_edge(ROOT, p(2.0), p(3.0)).unwrap();
    let b = m.add_edge(ROOT, p(2.0), p(1.0)).unwrap();
    let a = m.add_edge(ROOT, p(0.0), p(1.0)).unwrap();
    let ends = |m: &Model, e: EdgeId| m.edge(e).unwrap().ends().map(|v| m.point(v).unwrap()[0]);
    let mut texts = Vec::new();
    for (i, e) in [a, b, c, spare].into_iter().enumerate() {
        let mut d = Dictionary::new("mine");
        d.entries.push(("k".into(), Value::Int(i as i32)));
        m.set_attributes(OwnerId::Edge(e), vec![d]).unwrap();
        let anchor = Anchor::OnEdge {
            entity: EntityId::Edge(e),
            path: vec![],
            parameter: 0.25,
        };
        texts.push(m.add_text(ROOT, "t", anchor, TextData::default()).unwrap());
    }
    let curve = m.add_curve(ROOT, &[c, a, b], None).unwrap();
    coherent(&m);
    assert_eq!(m.curve(curve).unwrap().edges(), [a, b, c]);
    assert_eq!(m.edges(ROOT).collect::<Vec<_>>(), [spare, a, b, c]);
    assert_eq!(
        [a, b, c].map(|e| ends(&m, e)),
        [[0.0, 1.0], [1.0, 2.0], [2.0, 3.0]]
    );
    let parameters = [0.25, 0.75, 0.25, 0.25];
    for (i, e) in [a, b, c, spare].into_iter().enumerate() {
        let d = m.attributes(OwnerId::Edge(e));
        assert_eq!(d[0].entries[0].1, Value::Int(i as i32));
        let want = Anchor::OnEdge {
            entity: EntityId::Edge(e),
            path: vec![],
            parameter: parameters[i],
        };
        assert_eq!(m.text(texts[i]).unwrap().anchor(), want);
        // An edge drawn over it is still it.
        let [x, y] = m.edge(e).unwrap().ends().map(|v| m.point(v).unwrap());
        assert_eq!(m.add_edge(ROOT, y, x).unwrap(), e);
    }
    assert_eq!(
        m.add_edge(ROOT, p(3.0), p(4.0)).unwrap(),
        m.edges(ROOT).last().unwrap()
    );
    // Edges in order already stay where they are.
    let next = m.add_edge(ROOT, p(4.0), p(5.0)).unwrap();
    let last = m.add_edge(ROOT, p(5.0), p(6.0)).unwrap();
    m.add_curve(ROOT, &[last, next], None).unwrap();
    assert_eq!(ends(&m, next), [4.0, 5.0]);
    assert_eq!(m.as_raw().geometry[0].curve_members, [3, 2]);
    coherent(&m);
}

/// Two edges with one id: what named the first still names it.
#[test]
fn an_id_two_edges_share_names_the_same_edge_after_a_reorder() {
    let mut m = Model::new();
    let p = |x: f64| [x, 0.0, 0.0];
    let b = m.add_edge(ROOT, p(1.0), p(2.0)).unwrap();
    let a = m.add_edge(ROOT, p(0.0), p(1.0)).unwrap();
    let mut raw = m.into_raw();
    raw.geometry[0].mesh.edges[0].pid = 77;
    raw.geometry[0].mesh.edges[1].pid = 77;
    let mut m = Model::from_raw(raw);
    let midpoint = Anchor::EdgeMidpoint {
        entity: EntityId::Edge(b),
        path: vec![],
    };
    let mut raw = {
        let mut m = m.clone();
        m.add_text(ROOT, "t", midpoint.clone(), TextData::default())
            .unwrap();
        m.into_raw()
    };
    // As a file would hold it: the anchor names the shared id.
    raw.geometry[0].mesh.edges[0].pid = 77;
    raw.texts[0].anchor.entity = Some(77);
    m = Model::from_raw(raw);
    let t = m.texts(ROOT).next().unwrap();
    assert_eq!(m.text(t).unwrap().anchor(), midpoint);
    m.add_curve(ROOT, &[a, b], None).unwrap();
    assert_eq!(m.edges(ROOT).collect::<Vec<_>>(), [a, b]);
    assert_eq!(m.text(t).unwrap().anchor(), midpoint);
    coherent(&m);
}

/// A hand-built mesh with no inches and no ids, and edges that name a curve
/// it does not hold.
#[test]
fn a_bare_mesh_is_completed_when_it_is_added_to() {
    let mut raw = RawModel::default();
    let mut run = GeometryRun::default();
    run.mesh.vertices = vec![[0.0; 3], [0.3, 0.0, 0.0], [0.7, 0.0, 0.1]];
    let mut e = MeshEdge::default();
    (e.v0, e.v1, e.curve) = (0, 1, Some(0));
    run.mesh.edges.push(e);
    raw.geometry.push(run);
    let mut m = Model::from_raw(raw);
    let before: Vec<_> = m.vertices(ROOT).map(|v| m.point(v).unwrap()).collect();
    let held = m.edges(ROOT).next().unwrap();
    assert_eq!(m.add_edge(ROOT, before[1], before[0]).unwrap(), held);
    let new = m.add_edge(ROOT, before[1], before[2]).unwrap();
    m.add_curve(ROOT, &[new], None).unwrap();
    assert_eq!(m.edge(held).unwrap().curve(), None);
    let after: Vec<_> = m.vertices(ROOT).map(|v| m.point(v).unwrap()).collect();
    assert_eq!(before, after);
    let mesh = &m.as_raw().geometry[0].mesh;
    assert_eq!((mesh.vertices_in.len(), mesh.vertex_pids.len()), (3, 3));
    for (i, v) in mesh.vertices_in.iter().zip(&mesh.vertices) {
        assert_eq!(i.map(|x| x * 0.0254), *v);
    }
    coherent(&m);
}

#[test]
fn refusals_leave_the_model_as_it_was() {
    let mut m = Model::new();
    let flat = [[0.0; 3], [9.0, 0.0, 0.0], [9.0, 9.0, 0.0]];
    let kind = |r: Result<skpwright::FaceId, skpwright::Error>| r.unwrap_err().kind();
    let mut nan = flat;
    nan[1][2] = f64::NAN;
    assert_eq!(kind(m.add_face(ROOT, &nan, &[])), ErrorKind::InvalidInput);
    // On one line but for rounding.
    let line = [0.1, 0.3, 0.7].map(|x| [x, x * 3.0, x / 3.0]);
    assert_eq!(kind(m.add_face(ROOT, &line, &[])), ErrorKind::InvalidInput);
    // A hole that stands on edge runs neither way about the normal.
    let upright = [[2.0, 1.0, 0.0], [4.0, 1.0, 0.0], [4.0, 1.0, 1.0]];
    let refused = m.add_face(ROOT, &flat, &[&upright]);
    assert_eq!(kind(refused), ErrorKind::InvalidInput);
    assert!(m.as_raw().geometry.is_empty());
    // Far from the origin and small, and very large and very small.
    for (at, size) in [(1e7, 0.01), (0.0, 1e200), (0.0, 1e-200)] {
        let f = flat.map(|p| [at + p[0] * size, at + p[1] * size, 5.0]);
        let f = m.add_face(ROOT, &f, &[]).unwrap();
        assert_eq!(m.face(f).unwrap().normal(), [0.0, 0.0, 1.0]);
    }
    coherent(&m);
}

/// Each face costs its own size, not that of the mesh so far.
#[test]
fn a_large_mesh_is_built_in_time_in_proportion() {
    let mut m = Model::new();
    let n = 300;
    let mut faces = BTreeMap::new();
    let start = std::time::Instant::now();
    for i in 0..n {
        for j in 0..n {
            let p = |a: i32, b: i32| [f64::from(i + a), f64::from(j + b), 0.0];
            let ring = [p(0, 0), p(1, 0), p(1, 1), p(0, 1)];
            faces.insert((i, j), m.add_face(ROOT, &ring, &[]).unwrap());
        }
    }
    let count = (n as usize + 1) * (n as usize + 1);
    assert_eq!(m.vertices(ROOT).count(), count);
    assert_eq!(m.edges(ROOT).count(), 2 * n as usize * (n as usize + 1));
    let v: Vec<_> = m.vertices(ROOT).collect();
    for v in v {
        let p = m.point(v).unwrap();
        m.set_point(v, [p[0], p[1], 0.25 * p[0]]).unwrap();
    }
    for &f in faces.values() {
        m.recompute_normal(f).unwrap();
    }
    coherent(&m);
    // A scan of the mesh per call would take minutes.
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}
