//! Carried section planes across unrelated edits, texture pins a stream
//! file cannot hold, and a loop of two uses of a zero-length edge.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::StreamDocument;
use skpwright::{
    DefinitionKind, Diagnostic, Entities, FaceTexture, FindingKind, Model, Note, Release, WriteEnv,
    WriteOptions,
};

const BASE: &str = "2017/blank-template-box.skp";
const HOUSE: &str = "2017/house.skp";
const ROOT: Entities = Entities::Root;

fn env() -> WriteEnv {
    WriteEnv::new(0, 0)
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let w = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (w.bytes, w.notes)
}

fn model(bytes: &[u8]) -> Model {
    Model::parse(bytes).expect("parse")
}

/// The base file with no entities.
fn empty() -> Model {
    let mut m = model(&corpus_bytes(BASE));
    m.clear(ROOT).unwrap();
    m.remove_unplaced_groups();
    m
}

// ------------------------------------- active section planes with the id 0

fn typed(bytes: &[u8]) -> Vec<Leaf> {
    leaves(bytes).expect("leaves")
}

fn values(all: &[Leaf], path: &str) -> Vec<LeafValue> {
    all.iter()
        .filter(|l| l.path == path)
        .map(|l| l.value.clone())
        .collect()
}

fn id(v: &LeafValue) -> u32 {
    match v {
        LeafValue::Ids(v) => v[0],
        other => panic!("{other:?}"),
    }
}

/// The plane distance each active section pointer at `path` names, in file
/// order; `None` for a null pointer.
fn active(all: &[Leaf], path: &str) -> Vec<Option<f64>> {
    values(all, path)
        .iter()
        .map(|v| {
            let plane = id(v);
            (plane != 0).then(|| {
                let distance = all
                    .iter()
                    .find(|l| l.path == "SectionPlane17.plane[3]" && l.owner == Some(plane))
                    .expect("the named plane");
                match distance.value {
                    LeafValue::Float(x) => x,
                    ref other => panic!("{other:?}"),
                }
            })
        })
        .collect()
}

/// The active planes of the definitions, then of the root.
fn actives(bytes: &[u8]) -> Vec<Option<f64>> {
    let all = typed(bytes);
    let mut out = active(&all, "Def17.space.active_section");
    out.extend(active(&all, "File17.space.active_section"));
    out
}

/// A persistent id as stored: a mask of its bytes that are not zero, then
/// those bytes.
fn stored_pid(pid: u32) -> Vec<u8> {
    let mut out = vec![0];
    for (k, b) in pid.to_le_bytes().into_iter().enumerate() {
        if b != 0 {
            out[0] |= 1 << k;
            out.push(b);
        }
    }
    out
}

fn plane_pids(all: &[Leaf]) -> Vec<u32> {
    values(all, "SectionPlane17.pre.pid")
        .iter()
        .map(id)
        .collect()
}

/// `bytes` with the persistent id of the section plane at `at`, in file
/// order, taken away.
fn without_pid(bytes: &[u8], at: usize) -> Vec<u8> {
    let count = typed(bytes).len();
    let mut want = plane_pids(&typed(bytes));
    let old = stored_pid(want[at]);
    assert_ne!(want[at], 0);
    want[at] = 0;
    for start in 0..=bytes.len() - old.len() {
        if bytes[start..start + old.len()] != old[..] {
            continue;
        }
        let mut out = bytes.to_vec();
        out.splice(start..start + old.len(), [0]);
        if leaves(&out).is_ok_and(|got| got.len() == count && plane_pids(&got) == want) {
            return out;
        }
    }
    panic!("no place for the change");
}

/// Two section planes at the two distances in `within`, the one at `chosen`
/// active.
fn planes(m: &mut Model, within: Entities, distances: [f64; 2], chosen: usize) {
    let ids = distances.map(|d| m.add_section_plane(within, [0.0, 0.0, 1.0, d]).unwrap());
    m.set_active_section_plane(within, Some(ids[chosen]))
        .unwrap();
}

fn definition(m: &mut Model, name: &str) -> Entities {
    let d = m.add_definition(name, DefinitionKind::Component).unwrap();
    let inside = Entities::Definition(d);
    m.add_edge(inside, [0.0; 3], [10.0, 0.0, 0.0]).unwrap();
    m.add_instance(ROOT, d, skpwright::Transform::IDENTITY)
        .unwrap();
    inside
}

/// `m` written as 2017, the planes that are active left without their ids.
fn with_active_ids_0(m: &Model, expected: &[Option<f64>]) -> Vec<u8> {
    let (mut bytes, _) = write(m, Release::R2017);
    assert_eq!(actives(&bytes), expected);
    let all = typed(&bytes);
    let named: Vec<u32> = ["Def17.space.active_section", "File17.space.active_section"]
        .iter()
        .flat_map(|path| values(&all, path))
        .map(|v| id(&v))
        .filter(|&plane| plane != 0)
        .collect();
    // The place of each active plane among the planes, by the identity the
    // leaves give it.
    let mut owners: Vec<u32> = all
        .iter()
        .filter(|l| l.path == "SectionPlane17.pre.pid")
        .map(|l| l.owner.unwrap())
        .collect();
    owners.dedup();
    for plane in named {
        let at = owners.iter().position(|&o| o == plane).expect("the plane");
        bytes = without_pid(&bytes, at);
    }
    assert_eq!(actives(&bytes), expected, "premise: still named");
    bytes
}

/// A definition and the root, each with its second plane active, id 0.
fn definition_and_root() -> Vec<u8> {
    let mut m = empty();
    let inside = definition(&mut m, "D");
    planes(&mut m, inside, [-3.0, -4.0], 1);
    planes(&mut m, ROOT, [-1.0, -2.0], 1);
    with_active_ids_0(&m, &[Some(-4.0), Some(-2.0)])
}

/// Both active planes written after `edit`, which is handed the definition.
fn after(edit: impl FnOnce(&mut Model, Entities)) -> Vec<Option<f64>> {
    let mut m = model(&definition_and_root());
    let kept = write(&m, Release::R2017).0;
    assert_eq!(actives(&kept), [Some(-4.0), Some(-2.0)], "before the edit");
    let inside = Entities::Definition(m.definitions().next().unwrap());
    edit(&mut m, inside);
    actives(&write(&m, Release::R2017).0)
}

#[test]
fn an_edge_added_to_the_root_keeps_the_active_planes() {
    let got = after(|m, _| {
        m.add_edge(ROOT, [0.0; 3], [0.0, 10.0, 0.0]).unwrap();
    });
    assert_eq!(got, [Some(-4.0), Some(-2.0)]);
}

#[test]
fn a_guide_point_added_to_the_root_keeps_the_active_planes() {
    let got = after(|m, _| {
        m.add_guide_point(ROOT, [1.0, 2.0, 3.0]).unwrap();
    });
    assert_eq!(got, [Some(-4.0), Some(-2.0)]);
}

#[test]
fn an_edge_added_to_a_placed_definition_keeps_the_active_planes() {
    let got = after(|m, inside| {
        m.add_edge(inside, [0.0; 3], [0.0, 10.0, 0.0]).unwrap();
    });
    assert_eq!(got, [Some(-4.0), Some(-2.0)]);
}

#[test]
fn a_guide_point_added_to_a_placed_definition_keeps_the_active_planes() {
    let got = after(|m, inside| {
        m.add_guide_point(inside, [1.0, 2.0, 3.0]).unwrap();
    });
    assert_eq!(got, [Some(-4.0), Some(-2.0)]);
}

#[test]
fn containers_of_equal_planes_keep_their_own_active_plane() {
    let mut m = empty();
    let a = definition(&mut m, "A");
    let b = definition(&mut m, "B");
    planes(&mut m, a, [-3.0, -4.0], 1);
    planes(&mut m, b, [-3.0, -4.0], 0);
    let expected = [Some(-4.0), Some(-3.0), None];
    // No plane keeps its id, so the two lists are equal.
    let (mut source, _) = write(&m, Release::R2017);
    for at in 0..plane_pids(&typed(&source)).len() {
        source = without_pid(&source, at);
    }
    assert_eq!(actives(&source), expected, "premise: still named");
    let out = write(&model(&source), Release::R2017).0;
    assert_eq!(actives(&out), expected);
}

// ------------------------------------------- more than four pins on a side

fn pinned(front: usize, back: usize) -> FaceTexture {
    let pins = |n: usize| {
        (0..n)
            .map(|i| [i as f64, (i * i) as f64, 2.0 * i as f64, 1.0])
            .collect()
    };
    let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    FaceTexture {
        front: identity,
        back: identity,
        front_extra: [0.0; 3],
        back_extra: [0.0; 3],
        front_pins: pins(front),
        back_pins: pins(back),
        flags: [0; 2],
    }
}

fn counts(textures: &[FaceTexture]) -> Vec<(usize, usize)> {
    textures
        .iter()
        .map(|t| (t.front_pins.len(), t.back_pins.len()))
        .collect()
}

/// The house with `texture` on its first face.
fn on_a_face(texture: FaceTexture) -> Model {
    let mut m = model(&corpus_bytes(HOUSE));
    let face = m.faces(ROOT).next().expect("a face");
    m.face_mut(face)
        .unwrap()
        .set_textures(vec![texture])
        .unwrap();
    m
}

fn face_pins(m: &Model) -> Vec<(usize, usize)> {
    let face = m.faces(ROOT).next().expect("a face");
    counts(m.face(face).unwrap().textures())
}

/// The house with `texture` on its first edge.
fn on_an_edge(texture: FaceTexture) -> Model {
    let mut m = model(&corpus_bytes(HOUSE));
    let edge = m.edges(ROOT).next().expect("an edge");
    m.edge_mut(edge)
        .unwrap()
        .set_textures(vec![texture])
        .unwrap();
    m
}

fn edge_pins(m: &Model) -> Vec<(usize, usize)> {
    let edge = m.edges(ROOT).next().expect("an edge");
    counts(m.edge(edge).unwrap().textures())
}

/// Writes `texture` set by `on` to 2021+ and to 2017, and requires a note
/// that the write of four pins a side does not give.
fn pins_lost_are_noted(
    on: fn(FaceTexture) -> Model,
    pins: fn(&Model) -> Vec<(usize, usize)>,
    front: usize,
    back: usize,
) {
    let m = on(pinned(front, back));
    for release in [Release::R2021, Release::R2027] {
        let out = write(&m, release).0;
        assert_eq!(pins(&model(&out)), [(front, back)], "{release:?}");
    }
    let (_, control) = write(&on(pinned(4, 4)), Release::R2017);
    let (out, notes) = write(&m, Release::R2017);
    assert_eq!(pins(&model(&out)), [(front.min(4), back.min(4))]);
    assert!(
        notes.len() > control.len(),
        "({front}, {back}): pins are left out with no note: {notes:?}"
    );
}

#[test]
fn front_pins_past_four_on_a_face_are_noted_in_a_stream_file() {
    pins_lost_are_noted(on_a_face, face_pins, 5, 4);
}

#[test]
fn back_pins_past_four_on_a_face_are_noted_in_a_stream_file() {
    pins_lost_are_noted(on_a_face, face_pins, 4, 5);
}

#[test]
fn pins_past_four_on_an_edge_are_noted_in_a_stream_file() {
    pins_lost_are_noted(on_an_edge, edge_pins, 5, 5);
}

// ------------------------------- a loop of two uses of a zero-length edge

const fn p(x: f64, y: f64) -> [f64; 3] {
    [x, y, 0.0]
}

const SQUARE: [[f64; 3]; 4] = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];

/// The ids leaf of `name` of the last edge stored.
fn last_end(all: &[Leaf], name: &str) -> u32 {
    id(values(all, name).last().expect("an edge"))
}

/// A square with a hole that is one edge used twice, both ends of which are
/// one vertex, as a 2017 file.
fn zero_length_hole() -> Vec<u8> {
    let (pt, qt, rt) = (p(3.0, 3.0), p(5.0, 3.0), p(5.0, 5.0));
    let mut m = empty();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    // The last edge's ends are both stored before it.
    m.add_edge(ROOT, pt, rt).unwrap();
    m.add_edge(ROOT, qt, rt).unwrap();
    m.add_edge(ROOT, pt, qt).unwrap();
    let mut raw = RawModel::parse(&write(&m, Release::R2017).0).expect("parse");
    raw.carried = Default::default();
    raw.thumbnail = None;
    raw.preview = None;
    let run = raw
        .geometry
        .iter_mut()
        .rev()
        .find(|g| g.def_index.is_none())
        .expect("the root run");
    let edge = run.mesh.edges.last().expect("the edge");
    run.mesh.faces[0].holes = vec![vec![edge.v0, edge.v1]];
    let bytes = StreamDocument::from_model(&raw, Release::R2017)
        .unwrap()
        .write();
    zero_length(&bytes)
}

/// `bytes` with the second end of the last edge made its first: the two
/// pointers are stored together, as references of two bytes.
fn zero_length(bytes: &[u8]) -> Vec<u8> {
    let held = typed(bytes);
    for at in 0..bytes.len() - 3 {
        let mut out = bytes.to_vec();
        out.copy_within(at..at + 2, at + 2);
        let Ok(got) = leaves(&out) else { continue };
        if got.len() != held.len() {
            continue;
        }
        let changed = got.iter().zip(&held).filter(|(a, b)| a != b).count();
        if changed == 1 && last_end(&got, "Edge17.v0") == last_end(&got, "Edge17.v1") {
            return out;
        }
    }
    panic!("no place for the change");
}

fn hole_sizes(m: &Model) -> Vec<usize> {
    m.faces(ROOT)
        .flat_map(|f| {
            m.face(f)
                .unwrap()
                .holes()
                .map(|h| h.points().count())
                .collect::<Vec<_>>()
        })
        .collect()
}

fn skipped(m: &Model) -> usize {
    m.diagnostics()
        .iter()
        .filter(|d| matches!(d, Diagnostic::Skipped { .. }))
        .count()
}

#[test]
fn a_loop_of_two_uses_of_a_zero_length_edge_is_written_as_held() {
    let m = model(&zero_length_hole());
    assert_eq!(skipped(&m), 0, "{:?}", m.diagnostics());
    assert_eq!(hole_sizes(&m), [2], "premise: the face is read");
    let findings = m.validate();
    let without_area = findings
        .iter()
        .filter(|f| f.kind == FindingKind::FaceWithoutArea)
        .count();
    assert_eq!(without_area, 1, "{findings:?}");

    for release in [Release::R2017, Release::R2021, Release::R2027] {
        for unchecked in [false, true] {
            let mut options = WriteOptions::new().release(release).env(env());
            if unchecked {
                options = options.unchecked();
            }
            let out = m
                .to_bytes(&options)
                .unwrap_or_else(|e| panic!("{release:?} unchecked {unchecked}: {e}"))
                .bytes;
            let back = model(&out);
            assert_eq!(skipped(&back), 0, "{release:?}");
            assert_eq!(hole_sizes(&back), [2], "{release:?}");
        }
    }
}
