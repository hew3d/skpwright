//! Loops the stream reader chains by the stored direction byte (spur
//! loops), loops of two uses (holes of no area), the stored uses the ring
//! does not give, loops that close by neither method, and edges without
//! vertices.
//!
//! Every case is made here: a corpus file is emptied, geometry is drawn in
//! it, written for release 2017, and the bytes of one field are patched
//! where no model call can express the case. A patch is found by trying
//! each position and reading the file as typed leaves, so that it changes
//! the one field named and nothing else.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::unstable::raw::{GeometryRun, RawModel};
use skpwright::unstable::StreamDocument;
use skpwright::{
    CarriedFamily, DefinitionKind, Diagnostic, Entities, FaceTexture, FindingKind, Model, Note,
    NoteKind, Release, Side, Transform, WriteEnv, WriteOptions,
};

const BASE: &str = "2017/blank-template-box.skp";
const ROOT: Entities = Entities::Root;

type P = [f64; 3];

const fn p(x: f64, y: f64) -> P {
    [x, y, 0.0]
}

const SQUARE: [P; 4] = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
const HOLE: [P; 4] = [p(3.0, 3.0), p(3.0, 6.0), p(6.0, 6.0), p(6.0, 3.0)];
/// Collinear points inside the square.
const PT: P = p(3.0, 5.0);
const QT: P = p(4.0, 5.0);
const RT: P = p(5.0, 5.0);

// ------------------------------------------------------------- the models

fn env() -> WriteEnv {
    WriteEnv::new(0, 0)
}

fn write_model(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let written = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (written.bytes, written.notes)
}

fn write_raw(m: &RawModel) -> Vec<u8> {
    StreamDocument::from_model(m, Release::R2017)
        .unwrap_or_else(|e| panic!("2017: {e}"))
        .write()
}

fn model(bytes: &[u8]) -> Model {
    Model::parse(bytes).expect("parse")
}

/// The model `draw` makes in an empty copy of the base file, as a raw model
/// with nothing carried.
fn drawn(draw: impl FnOnce(&mut Model)) -> RawModel {
    let mut m = model(&corpus_bytes(BASE));
    m.clear(ROOT).unwrap();
    m.remove_unplaced_groups();
    draw(&mut m);
    let (bytes, _) = write_model(&m, Release::R2017);
    let mut raw = RawModel::parse(&bytes).expect("parse");
    raw.carried = Default::default();
    raw.thumbnail = None;
    raw.preview = None;
    raw
}

fn root(m: &mut RawModel) -> &mut GeometryRun {
    m.geometry
        .iter_mut()
        .rev()
        .find(|g| g.def_index.is_none())
        .expect("the root run")
}

/// The index of the vertex at `at`, inches.
fn vertex(run: &GeometryRun, at: P) -> u32 {
    let scale = skpwright::INCHES_PER_METER;
    run.mesh
        .vertices
        .iter()
        .position(|v| (0..3).all(|i| (v[i] * scale - at[i]).abs() < 1e-6))
        .unwrap_or_else(|| panic!("no vertex at {at:?}")) as u32
}

fn edge(run: &GeometryRun, a: u32, b: u32) -> usize {
    run.mesh
        .edges
        .iter()
        .position(|e| (e.v0, e.v1) == (a, b) || (e.v0, e.v1) == (b, a))
        .expect("the edge")
}

/// Store the edge between `a` and `b` as running from `a` to `b`.
fn orient(run: &mut GeometryRun, a: u32, b: u32) {
    let e = edge(run, a, b);
    run.mesh.edges[e].v0 = a;
    run.mesh.edges[e].v1 = b;
}

// ------------------------------------------------------------- the leaves

fn typed(bytes: &[u8]) -> Vec<Leaf> {
    leaves(bytes).expect("leaves")
}

fn value<'a>(all: &'a [Leaf], path: &str, owner: u32) -> &'a LeafValue {
    &all.iter()
        .find(|l| l.path == path && l.owner == Some(owner))
        .unwrap_or_else(|| panic!("no {path} of {owner}"))
        .value
}

fn ids(v: &LeafValue) -> Vec<u32> {
    match v {
        LeafValue::Ids(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

fn int(v: &LeafValue) -> i128 {
    match v {
        LeafValue::Int(v) => *v,
        other => panic!("{other:?}"),
    }
}

/// The owners of the leaves at `path`, in file order.
fn owners(all: &[Leaf], path: &str) -> Vec<u32> {
    all.iter()
        .filter(|l| l.path == path)
        .map(|l| l.owner.expect("an owner"))
        .collect()
}

/// The stored uses of each loop of the face `face`: the edge and the
/// direction byte.
fn face_uses(all: &[Leaf], face: u32) -> Vec<Vec<(u32, i128)>> {
    ids(value(all, "Face17.loops", face))
        .into_iter()
        .map(|l| {
            ids(value(all, "Loop17.uses", l))
                .into_iter()
                .map(|u| {
                    (
                        ids(value(all, "EdgeUse17.edge", u))[0],
                        int(value(all, "EdgeUse17.dir", u)),
                    )
                })
                .collect()
        })
        .collect()
}

/// The stored uses of every face, in file order.
fn all_uses(bytes: &[u8]) -> Vec<Vec<Vec<(u32, i128)>>> {
    let all = typed(bytes);
    owners(&all, "Face17.loops")
        .into_iter()
        .map(|f| face_uses(&all, f))
        .collect()
}

/// The owners of the edge uses of loop `k` of the only face.
fn use_owners(all: &[Leaf], k: usize) -> Vec<u32> {
    let face = owners(all, "Face17.loops");
    assert_eq!(face.len(), 1);
    let l = ids(value(all, "Face17.loops", face[0]))[k];
    ids(value(all, "Loop17.uses", l))
}

// ------------------------------------------------------------ the patches

/// Where the entity objects of a file start.
fn entities_at(bytes: &[u8]) -> usize {
    bytes
        .windows(7)
        .position(|w| w == b"CVertex")
        .expect("a vertex")
}

/// The position where writing `patch` over the bytes there (which pass
/// `candidate`) changes the leaf (`path`, `owner`) to `becomes` and no
/// other leaf.
fn position_of(
    bytes: &[u8],
    path: &str,
    owner: u32,
    candidate: impl Fn(&[u8]) -> Option<Vec<u8>>,
    becomes: &LeafValue,
) -> usize {
    let before = typed(bytes);
    for i in entities_at(bytes)..bytes.len() {
        let Some(patch) = candidate(&bytes[i..]) else {
            continue;
        };
        let mut patched = bytes.to_vec();
        patched[i..i + patch.len()].copy_from_slice(&patch);
        let Ok(after) = leaves(&patched) else {
            continue;
        };
        if after.len() != before.len() {
            continue;
        }
        let mut changed = before.iter().zip(&after).filter(|(a, b)| a != b);
        let one = changed.next();
        if changed.next().is_some() {
            continue;
        }
        if let Some((a, b)) = one {
            if a.path == path && a.owner == Some(owner) && b.value == *becomes {
                return i;
            }
        }
    }
    panic!("no position of {path} of {owner}");
}

/// The position of the 2 bytes of the back-reference at (`path`, `owner`).
fn pointer_at(bytes: &[u8], path: &str, owner: u32) -> usize {
    position_of(
        bytes,
        path,
        owner,
        |at| (at.len() >= 2 && at[..2] != [0, 0]).then(|| vec![0, 0]),
        &LeafValue::Ids(vec![0]),
    )
}

/// `bytes` with the direction byte of the edge use `owner` set to `dir`.
fn with_dir(bytes: &[u8], owner: u32, dir: u8) -> Vec<u8> {
    if int(value(&typed(bytes), "EdgeUse17.dir", owner)) == dir as i128 {
        return bytes.to_vec();
    }
    let at = position_of(
        bytes,
        "EdgeUse17.dir",
        owner,
        |at| (at[0] == 1 - dir).then(|| vec![dir]),
        &LeafValue::Int(dir as i128),
    );
    let mut out = bytes.to_vec();
    out[at] = dir;
    out
}

// -------------------------------------------------------------- the checks

fn skipped_faces(m: &Model) -> usize {
    m.diagnostics()
        .iter()
        .filter(|d| matches!(d, Diagnostic::Skipped { class, .. } if class == "face"))
        .count()
}

/// The points of each loop of each face of the root, inches.
fn loops(m: &Model) -> Vec<Vec<Vec<P>>> {
    m.faces(ROOT)
        .map(|id| {
            let f = m.face(id).expect("a face");
            std::iter::once(f.outer())
                .chain(f.holes())
                .map(|l| l.points().collect())
                .collect()
        })
        .collect()
}

/// Whether `got` is `want`, up to where the ring starts.
fn same_ring(got: &[P], want: &[P]) -> bool {
    got.len() == want.len()
        && (0..want.len()).any(|s| {
            (0..want.len()).all(|i| {
                let g = got[(i + s) % want.len()];
                (0..3).all(|c| (g[c] - want[i][c]).abs() < 1e-6)
            })
        })
}

fn undecoded(notes: &[Note]) -> usize {
    notes
        .iter()
        .filter(|n| n.kind() == NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField))
        .map(|n| n.count().unwrap_or(0))
        .sum()
}

/// A rewrite of `bytes` through the public model at its own release holds
/// the same stored uses, and says nothing was dropped.
fn kept_uses(bytes: &[u8]) -> Vec<u8> {
    let (written, notes) = write_model(&model(bytes), Release::R2017);
    assert_eq!(all_uses(&written), all_uses(bytes), "the stored uses");
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
    assert_eq!(loops(&model(&written)), loops(&model(bytes)));
    written
}

// ------------------------------------------------------------ spur loops

const SPUR: P = p(8.0, 2.0);

/// A square face whose outer loop goes from its corner into the face and
/// back, stored as uses 0 and 1 with the edge running towards the corner.
fn outer_spur() -> Vec<u8> {
    let mut m = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        m.add_edge(ROOT, SQUARE[1], SPUR).unwrap();
    });
    let run = root(&mut m);
    let v: Vec<u32> = SQUARE.iter().map(|&q| vertex(run, q)).collect();
    let far = vertex(run, SPUR);
    orient(run, far, v[1]);
    run.mesh.faces[0].outer = vec![v[1], far, v[1], v[2], v[3], v[0]];
    write_raw(&m)
}

#[test]
fn a_spur_on_an_outer_loop_keeps_the_face() {
    let bytes = outer_spur();
    let uses = all_uses(&bytes);
    assert_eq!(uses[0][0].len(), 6);
    assert_eq!(uses[0][0][0].0, uses[0][0][1].0, "the spur is stored first");
    assert_eq!((uses[0][0][0].1, uses[0][0][1].1), (1, 0));

    let m = model(&bytes);
    assert_eq!(skipped_faces(&m), 0);
    let held = loops(&m);
    assert_eq!(held.len(), 1, "the face");
    let want = [SQUARE[1], SPUR, SQUARE[1], SQUARE[2], SQUARE[3], SQUARE[0]];
    assert!(same_ring(&held[0][0], &want), "{:?}", held[0][0]);
    kept_uses(&bytes);
}

#[test]
fn a_spur_on_a_hole_keeps_the_face() {
    let far = p(4.0, 4.0);
    let mut m = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[&HOLE]).unwrap();
        m.add_edge(ROOT, HOLE[0], far).unwrap();
    });
    let run = root(&mut m);
    let (near, far_v) = (vertex(run, HOLE[0]), vertex(run, far));
    orient(run, far_v, near);
    // The model holds a hole clockwise, as the file does: the spur goes
    // first here to be stored as uses 0 and 1.
    let mut hole = run.mesh.faces[0].holes[0].clone();
    let at = hole.iter().position(|&v| v == near).unwrap();
    hole.rotate_left(at);
    hole.splice(1..1, [far_v, near]);
    run.mesh.faces[0].holes[0] = hole;
    let bytes = write_raw(&m);
    let stored = &all_uses(&bytes)[0][1];
    assert_eq!(stored.len(), 6);
    assert_eq!(stored[0].0, stored[1].0, "the spur is stored first");
    assert_eq!((stored[0].1, stored[1].1), (1, 0));

    let parsed = model(&bytes);
    assert_eq!(skipped_faces(&parsed), 0);
    let held = loops(&parsed);
    assert_eq!(held.len(), 1, "the face");
    assert_eq!(held[0].len(), 2);
    assert_eq!(held[0][1].len(), 6);
    kept_uses(&bytes);
}

// ------------------------------------------------------- holes of no area

/// The square with the hole `QT, PT, QT, RT`: two edges, each used twice in
/// succession, direction bytes 1, 1, 0, 1.
fn two_edges_twice() -> Vec<u8> {
    let mut m = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        m.add_edge(ROOT, PT, QT).unwrap();
        m.add_edge(ROOT, QT, RT).unwrap();
    });
    let run = root(&mut m);
    let (a, b, c) = (vertex(run, PT), vertex(run, QT), vertex(run, RT));
    orient(run, a, b);
    orient(run, b, c);
    run.mesh.faces[0].holes = vec![vec![b, a, b, c]];
    let bytes = write_raw(&m);
    let second = use_owners(&typed(&bytes), 1)[1];
    with_dir(&bytes, second, 1)
}

/// The square with a hole that is one edge used twice, direction bytes 0, 0.
fn one_edge_twice() -> Vec<u8> {
    let mut m = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        m.add_edge(ROOT, PT, QT).unwrap();
    });
    let run = root(&mut m);
    let (a, b) = (vertex(run, PT), vertex(run, QT));
    orient(run, a, b);
    run.mesh.faces[0].holes = vec![vec![a, b]];
    let bytes = write_raw(&m);
    let second = use_owners(&typed(&bytes), 1)[1];
    with_dir(&bytes, second, 0)
}

fn dirs(uses: &[(u32, i128)]) -> Vec<i128> {
    uses.iter().map(|u| u.1).collect()
}

fn without_area(m: &Model) -> usize {
    m.validate()
        .iter()
        .filter(|f| f.kind == FindingKind::FaceWithoutArea)
        .count()
}

#[test]
fn a_hole_of_two_edges_each_used_twice_is_kept() {
    let bytes = two_edges_twice();
    let uses = all_uses(&bytes);
    let hole = &uses[0][1];
    assert_eq!(dirs(hole), [1, 1, 0, 1]);
    assert_eq!(
        (hole[0].0 == hole[1].0, hole[2].0 == hole[3].0),
        (true, true)
    );
    assert_ne!(hole[0].0, hole[2].0);

    let m = model(&bytes);
    assert_eq!(skipped_faces(&m), 0);
    let held = loops(&m);
    assert_eq!(held.len(), 1, "the face");
    assert_eq!(held[0][1].len(), 4);
    assert_eq!(without_area(&m), 1);
    kept_uses(&bytes);
}

#[test]
fn a_hole_of_one_edge_used_twice_is_kept() {
    let bytes = one_edge_twice();
    let uses = all_uses(&bytes);
    let hole = &uses[0][1];
    assert_eq!(dirs(hole), [0, 0]);
    assert_eq!(hole[0].0, hole[1].0);

    let m = model(&bytes);
    assert_eq!(skipped_faces(&m), 0);
    let held = loops(&m);
    assert_eq!(held.len(), 1, "the face");
    assert_eq!(held[0][1].len(), 2);
    assert_eq!(without_area(&m), 1);
    kept_uses(&bytes);
}

/// Two different edges on one vertex pair in one loop: the ring names the
/// pair, and only the stored uses say which edge each is.
#[test]
fn a_loop_with_two_edges_on_one_vertex_pair_keeps_each_edge() {
    let (t, s0, s1) = (p(3.0, 8.0), p(7.0, 8.0), p(8.0, 8.0));
    let mut m = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        m.add_edge(ROOT, PT, QT).unwrap();
        // Holds `PT` as a back-reference, for its bytes.
        m.add_edge(ROOT, PT, t).unwrap();
        // Writes `s0` before the edge that is moved off it.
        m.add_edge(ROOT, s0, s1).unwrap();
        m.add_edge(ROOT, QT, s0).unwrap();
    });
    let run = root(&mut m);
    let (a, b, c, d) = (
        vertex(run, PT),
        vertex(run, QT),
        vertex(run, s0),
        vertex(run, t),
    );
    orient(run, a, b);
    orient(run, a, d);
    orient(run, b, c);
    let (donor, moved) = (edge(run, a, d), edge(run, b, c));
    let (donor, moved) = (run.mesh.edges[donor].pid, run.mesh.edges[moved].pid);
    run.mesh.faces[0].holes = vec![vec![b, a, b, c]];
    let mut bytes = write_raw(&m);
    let from = pointer_at(&bytes, "Edge17.v0", donor);
    let to = pointer_at(&bytes, "Edge17.v1", moved);
    let pointer = [bytes[from], bytes[from + 1]];
    bytes[to..to + 2].copy_from_slice(&pointer);

    let all = typed(&bytes);
    let uses = all_uses(&bytes);
    let hole = &uses[0][1];
    assert_eq!(hole.len(), 4);
    assert_ne!(hole[0].0, hole[2].0, "two edges");
    let ends = |e: u32| {
        let mut v = [
            ids(value(&all, "Edge17.v0", e))[0],
            ids(value(&all, "Edge17.v1", e))[0],
        ];
        v.sort_unstable();
        v
    };
    assert_eq!(ends(hole[0].0), ends(hole[2].0), "one vertex pair");

    let parsed = model(&bytes);
    assert_eq!(skipped_faces(&parsed), 0);
    assert_eq!(loops(&parsed)[0][1].len(), 4);
    kept_uses(&bytes);
}

/// Every consumer of a ring takes a loop of two vertices, outer or hole.
#[test]
fn a_ring_of_two_vertices_is_taken_by_every_consumer() {
    let mut m = drawn(|m| {
        m.add_edge(ROOT, PT, QT).unwrap();
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
    });
    let run = root(&mut m);
    let (a, b) = (vertex(run, PT), vertex(run, QT));
    run.mesh.faces[0].outer = vec![a, b];
    let bytes = write_raw(&m);

    let mut parsed = model(&bytes);
    assert_eq!(skipped_faces(&parsed), 0);
    let outer = loops(&parsed)[0][0].clone();
    assert!(same_ring(&outer, &[PT, QT]), "{outer:?}");
    assert_eq!(without_area(&parsed), 1);
    assert!(!parsed.mesh_json().expect("mesh").is_empty());
    let face = parsed.faces(ROOT).next().unwrap();
    let material = parsed.materials().next();
    if let Some(material) = material {
        let _ = parsed.uv_map(face, Side::Front, material);
    }
    let pairs = [([0.0; 3], [0.0; 2]), ([1.0, 0.0, 0.0], [1.0, 0.0])];
    let _ = FaceTexture::fit([0.0, 0.0, 1.0], &pairs, [1.0, 1.0]);
    let (archive, _) = write_model(&parsed, Release::R2021);
    assert!(!archive.is_empty());
    parsed.face_mut(face).unwrap().set_hidden(true).unwrap();
    let (again, _) = write_model(&parsed, Release::R2017);
    assert_eq!(loops(&model(&again))[0][0].len(), 2);
}

// ------------------------------------------------- what drops the uses

fn assert_dropped(m: &Model, source: &[u8]) {
    let (written, notes) = write_model(m, Release::R2017);
    assert_eq!(undecoded(&notes), 1, "{notes:?}");
    assert_ne!(all_uses(&written), all_uses(source));
}

/// A rewrite of the case before any edit keeps the uses; `edit` then drops
/// them with one note.
fn dropped_by(edit: impl FnOnce(&mut Model)) {
    let bytes = two_edges_twice();
    kept_uses(&bytes);
    let mut m = model(&bytes);
    edit(&mut m);
    assert_dropped(&m, &bytes);
}

#[test]
fn moving_a_vertex_of_the_loop_drops_the_uses() {
    dropped_by(|m| {
        let face = m.faces(ROOT).next().unwrap();
        let v = m
            .face(face)
            .unwrap()
            .holes()
            .next()
            .unwrap()
            .vertices()
            .next()
            .unwrap();
        let mut to = m.point(v).unwrap();
        to[1] -= 1.0;
        m.set_point(v, to).unwrap();
    });
}

#[test]
fn a_change_to_another_edge_keeps_the_uses() {
    let bytes = two_edges_twice();
    let mut m = model(&bytes);
    m.add_edge(ROOT, p(20.0, 0.0), p(30.0, 0.0)).unwrap();
    let (written, notes) = write_model(&m, Release::R2017);
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
    assert_eq!(all_uses(&written), all_uses(&bytes));
}

#[test]
fn hiding_the_face_keeps_the_uses() {
    let bytes = two_edges_twice();
    let mut m = model(&bytes);
    let face = m.faces(ROOT).next().expect("the face");
    m.face_mut(face).unwrap().set_hidden(true).unwrap();
    let (written, notes) = write_model(&m, Release::R2017);
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
    assert_eq!(all_uses(&written), all_uses(&bytes));
}

#[test]
fn an_archive_write_keeps_the_uses() {
    let bytes = two_edges_twice();
    let m = model(&bytes);
    assert_eq!(m.faces(ROOT).count(), 1);
    let (archive, notes) = write_model(&m, Release::R2021);
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
    let (stream, notes) = write_model(&model(&archive), Release::R2017);
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
    assert_eq!(all_uses(&stream), all_uses(&bytes));
}

// ------------------------------------------- a loop that does not close

/// `bytes` with the use `to` of the first face naming the edge that the use
/// `from` names, each given as (loop, use).
fn with_edge_of(bytes: &[u8], from: (usize, usize), to: (usize, usize)) -> Vec<u8> {
    let all = typed(bytes);
    let face = owners(&all, "Face17.loops")[0];
    let edge_at = |(k, u): (usize, usize)| {
        let l = ids(value(&all, "Face17.loops", face))[k];
        let u = ids(value(&all, "Loop17.uses", l))[u];
        pointer_at(bytes, "EdgeUse17.edge", u)
    };
    let (from, to) = (edge_at(from), edge_at(to));
    let mut out = bytes.to_vec();
    out[to..to + 2].copy_from_slice(&bytes[from..from + 2]);
    out
}

/// Three or more uses that close by neither method are kept as stored, as
/// from a 2021+ file, with the vertices they arrive at for a ring.
#[test]
fn a_loop_that_closes_by_neither_method_is_kept_as_stored() {
    let other: Vec<P> = SQUARE.iter().map(|q| p(q[0] + 20.0, q[1])).collect();
    let m = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        m.add_face(ROOT, &other, &[]).unwrap();
    });
    // The fourth use takes the second's edge.
    let bytes = with_edge_of(&write_raw(&m), (0, 1), (0, 3));
    let uses = &all_uses(&bytes)[0][0];
    assert_eq!((uses.len(), uses[1].0), (4, uses[3].0), "premise");

    let m = model(&bytes);
    assert_eq!(m.faces(ROOT).count(), 2);
    assert_eq!(skipped_faces(&m), 0, "{:?}", m.diagnostics());
    let kinds = |m: &Model| -> Vec<_> { m.validate().iter().map(|f| f.kind).collect() };
    assert!(!kinds(&m).contains(&FindingKind::Unwritable));
    let written = kept_uses(&bytes);
    assert_eq!(kept_uses(&written), written, "the rewrite is stable");

    // The loop's second byte is still that of the square, which the ring is
    // not: that one value has no place in a 2021+ file.
    let (archive, notes) = write_model(&m, Release::R2027);
    assert_eq!(undecoded(&notes), 1, "{notes:?}");
    let read = model(&archive);
    assert_eq!(skipped_faces(&read), 0, "{:?}", read.diagnostics());
    assert_eq!(loops(&read), loops(&m), "one ring from both containers");
    assert_eq!(kinds(&read), kinds(&m), "and the same findings");
    let (stream, notes) = write_model(&read, Release::R2017);
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
    assert_eq!(all_uses(&stream), all_uses(&bytes));
}

/// Two uses that join no loop leave the face out with the diagnostic.
#[test]
fn two_uses_that_join_no_loop_are_reported() {
    let mut m = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        m.add_edge(ROOT, PT, QT).unwrap();
    });
    let run = root(&mut m);
    let (a, b) = (vertex(run, PT), vertex(run, QT));
    run.mesh.faces[0].holes = vec![vec![a, b]];
    // The second use of the hole takes an edge of the outer loop.
    let parsed = model(&with_edge_of(&write_raw(&m), (0, 1), (1, 1)));
    assert_eq!(parsed.faces(ROOT).count(), 0);
    assert_eq!(skipped_faces(&parsed), 1, "{:?}", parsed.diagnostics());
}

// ------------------------------------------------- edges without vertices

/// The square, a wire triangle whose last edge has its two vertices nulled,
/// and an edge stored after it. Returns the file and that edge's id.
fn endless() -> (Vec<u8>, u32) {
    endless_with(|_| {})
}

/// [`endless`] with more in the model.
fn endless_with(more: impl FnOnce(&mut Model)) -> (Vec<u8>, u32) {
    let (a, b, c) = (p(20.0, 0.0), p(30.0, 0.0), p(30.0, 10.0));
    let mut m = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        for (from, to) in [(a, b), (b, c), (c, a), (p(40.0, 0.0), p(50.0, 0.0))] {
            m.add_edge(ROOT, from, to).unwrap();
        }
        more(m);
    });
    let run = root(&mut m);
    let e = edge(run, vertex(run, c), vertex(run, a));
    let pid = run.mesh.edges[e].pid;
    assert_ne!(pid, 0);
    let mut bytes = write_raw(&m);
    for path in ["Edge17.v0", "Edge17.v1"] {
        let at = pointer_at(&bytes, path, pid);
        bytes[at..at + 2].copy_from_slice(&[0, 0]);
    }
    (bytes, pid)
}

/// The root's stored entity list, and the fields of the edge `pid` if the
/// file holds it.
fn stored(bytes: &[u8], pid: u32) -> (Vec<u32>, Vec<(String, LeafValue)>) {
    let all = typed(bytes);
    let list = all
        .iter()
        .find(|l| l.path == "File17.space.entities")
        .expect("the entity list");
    let fields = all
        .iter()
        .filter(|l| l.owner == Some(pid) && l.path.starts_with("Edge17."))
        .map(|l| (l.path.clone(), l.value.clone()))
        .collect();
    (ids(&list.value), fields)
}

#[test]
fn an_edge_without_vertices_is_kept_at_its_position() {
    let (bytes, pid) = endless();
    let (list, fields) = stored(&bytes, pid);
    assert_eq!(list.iter().position(|&i| i == pid), Some(6));
    assert!(fields.contains(&("Edge17.v0".into(), LeafValue::Ids(vec![0]))));

    let m = model(&bytes);
    assert_eq!(m.edges(ROOT).count(), 7, "it is not in the public list");
    let (written, notes) = write_model(&m, Release::R2017);
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
    assert_eq!(stored(&written, pid), (list.clone(), fields.clone()));
    let (again, _) = write_model(&model(&written), Release::R2017);
    assert_eq!(stored(&again, pid), (list, fields));
}

fn endless_dropped_by(edit: impl FnOnce(&mut Model)) {
    let (bytes, pid) = endless();
    let (kept, _) = write_model(&model(&bytes), Release::R2017);
    assert!(!stored(&kept, pid).1.is_empty(), "kept before the edit");
    let mut m = model(&bytes);
    edit(&mut m);
    let (written, notes) = write_model(&m, Release::R2017);
    assert_eq!(undecoded(&notes), 1, "{notes:?}");
    // A fresh id may reuse the number: what must be gone is an edge with no
    // vertices.
    let null = typed(&written)
        .iter()
        .any(|l| l.path == "Edge17.v0" && l.value == LeafValue::Ids(vec![0]));
    assert!(!null);
}

#[test]
fn adding_an_edge_drops_an_edge_without_vertices() {
    endless_dropped_by(|m| {
        m.add_edge(ROOT, p(60.0, 0.0), p(70.0, 0.0)).unwrap();
    });
}

#[test]
fn removing_an_edge_drops_an_edge_without_vertices() {
    endless_dropped_by(|m| {
        let edge = m.edges(ROOT).last().unwrap();
        m.remove_edge(edge).unwrap();
    });
}

#[test]
fn clearing_the_list_drops_an_edge_without_vertices() {
    endless_dropped_by(|m| m.clear(ROOT).unwrap());
}

/// Moving a placement out of the list changes what the list holds.
#[test]
fn moving_an_instance_drops_an_edge_without_vertices() {
    let (bytes, pid) = endless_with(|m| {
        let a = m.add_definition("A", DefinitionKind::Component).unwrap();
        let b = m.add_definition("B", DefinitionKind::Component).unwrap();
        m.add_edge(Entities::Definition(a), p(0.0, 0.0), p(1.0, 0.0))
            .unwrap();
        m.add_edge(Entities::Definition(b), p(0.0, 0.0), p(1.0, 0.0))
            .unwrap();
        m.add_instance(ROOT, a, Transform::IDENTITY).unwrap();
        m.add_instance(ROOT, b, Transform::IDENTITY).unwrap();
    });
    let mut m = model(&bytes);
    let (kept, _) = write_model(&m, Release::R2017);
    assert!(!stored(&kept, pid).1.is_empty(), "kept before the edit");
    let moved = m.instances(ROOT).next().expect("an instance");
    let target = m
        .definitions()
        .find(|&d| m.definition(d).unwrap().name() == "B")
        .unwrap();
    m.move_instance(moved, Entities::Definition(target))
        .unwrap();
    let (written, notes) = write_model(&m, Release::R2017);
    assert_eq!(undecoded(&notes), 1, "{notes:?}");
    assert!(!typed(&written)
        .iter()
        .any(|l| l.path == "Edge17.v0" && l.value == LeafValue::Ids(vec![0])));
}

/// Placements are not carried for such an edge: it is left out and reported,
/// as one with dictionaries is.
#[test]
fn an_edge_without_vertices_with_a_placement_is_reported() {
    let (bytes, pid) = endless_with(|m| {
        let edge = m.edges(ROOT).nth(6).expect("the edge to lose its ends");
        m.edge_mut(edge)
            .unwrap()
            .set_textures(vec![FaceTexture::identity()])
            .unwrap();
    });
    assert!(!stored(&bytes, pid).1.is_empty(), "the patched edge");
    let m = model(&bytes);
    let skipped = m
        .diagnostics()
        .iter()
        .filter(|d| matches!(d, Diagnostic::Skipped { class, .. } if class == "edge"))
        .count();
    assert_eq!(skipped, 1, "{:?}", m.diagnostics());
    let (written, _) = write_model(&m, Release::R2017);
    assert!(!typed(&written)
        .iter()
        .any(|l| l.path == "Edge17.v0" && l.value == LeafValue::Ids(vec![0])));
}

#[test]
fn an_archive_write_counts_an_edge_without_vertices() {
    let (bytes, _) = endless();
    assert_eq!(undecoded(&write_model(&model(&bytes), Release::R2021).1), 1);
}
