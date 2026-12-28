//! Which container a carried active section plane belongs to, a camera's up
//! vector that a write squares, and edges without vertices in removed
//! definitions.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::StreamDocument;
use skpwright::{
    Camera, CarriedFamily, DefinitionId, DefinitionKind, Entities, Model, Note, NoteKind, Release,
    SectionPlaneId, Transform, WriteEnv, WriteOptions,
};

const BASE: &str = "2017/blank-template-box.skp";
const ROOT: Entities = Entities::Root;

fn env() -> WriteEnv {
    WriteEnv::new(0, 0)
}

fn options(release: Release) -> WriteOptions {
    WriteOptions::new().release(release).env(env()).unchecked()
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let w = m
        .to_bytes(&options(release))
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

// ------------------------------------------------------------- the leaves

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

// --------------------------------------------------------- section planes

/// Section planes at `distances` in `within`, the one at `chosen` active.
fn planes(m: &mut Model, within: Entities, distances: &[f64], chosen: Option<usize>) {
    let ids: Vec<SectionPlaneId> = distances
        .iter()
        .map(|&d| m.add_section_plane(within, [0.0, 0.0, 1.0, d]).unwrap())
        .collect();
    m.set_active_section_plane(within, chosen.map(|i| ids[i]))
        .unwrap();
}

fn definition(m: &mut Model, name: &str) -> Entities {
    let d = m.add_definition(name, DefinitionKind::Component).unwrap();
    let inside = Entities::Definition(d);
    m.add_edge(inside, [0.0; 3], [10.0, 0.0, 0.0]).unwrap();
    m.add_instance(ROOT, d, Transform::IDENTITY).unwrap();
    inside
}

/// `m` read back from a 2017 file in which no section plane has an id.
fn no_plane_ids(m: &Model, expected: &[Option<f64>]) -> Model {
    let (mut bytes, _) = write(m, Release::R2017);
    assert_eq!(actives(&bytes), expected, "premise: as built");
    for at in 0..plane_pids(&typed(&bytes)).len() {
        bytes = without_pid(&bytes, at);
    }
    assert_eq!(actives(&bytes), expected, "premise: still named");
    let m = model(&bytes);
    let out = write(&m, Release::R2017).0;
    assert_eq!(actives(&out), expected, "premise: kept unedited");
    m
}

fn definitions(m: &Model) -> Vec<DefinitionId> {
    m.definitions().collect()
}

fn plane_ids(m: &Model, within: Entities) -> Vec<SectionPlaneId> {
    m.section_planes(within).collect()
}

/// Definitions A and B, each with planes at -3 and -4; `a` and `b` are the
/// active ones. `edit` is handed A; the result is B's active plane, B being
/// the last definition written.
fn second_after(
    a: Option<usize>,
    b: Option<usize>,
    edit: impl FnOnce(&mut Model, DefinitionId),
) -> Option<f64> {
    let distances = [-3.0, -4.0];
    let mut m = empty();
    let in_a = definition(&mut m, "A");
    let in_b = definition(&mut m, "B");
    planes(&mut m, in_a, &distances, a);
    planes(&mut m, in_b, &distances, b);
    let named = |c: Option<usize>| c.map(|i| distances[i]);
    let mut m = no_plane_ids(&m, &[named(a), named(b), None]);
    let first = definitions(&m)[0];
    edit(&mut m, first);
    let got = actives(&write(&m, Release::R2017).0);
    got[got.len() - 2]
}

fn add_a_plane(m: &mut Model, d: DefinitionId) {
    m.add_section_plane(Entities::Definition(d), [0.0, 0.0, 1.0, -9.0])
        .unwrap();
}

fn change_a_plane(m: &mut Model, d: DefinitionId) {
    // The second plane of A, so that neither choice of A's matters.
    let plane = plane_ids(m, Entities::Definition(d))[1];
    m.section_plane_mut(plane)
        .unwrap()
        .set_plane([0.0, 0.0, 1.0, -9.0])
        .unwrap();
}

fn remove_it(m: &mut Model, d: DefinitionId) {
    m.remove_definition(d).unwrap();
}

#[test]
fn a_plane_added_to_one_definition_leaves_the_others_active_plane() {
    assert_eq!(second_after(Some(0), Some(1), add_a_plane), Some(-4.0));
}

#[test]
fn a_plane_added_beside_an_inactive_list_leaves_the_others_active_plane() {
    assert_eq!(second_after(None, Some(1), add_a_plane), Some(-4.0));
}

#[test]
fn a_plane_added_to_one_definition_leaves_the_other_inactive() {
    assert_eq!(second_after(Some(0), None, add_a_plane), None);
}

#[test]
fn a_plane_changed_in_one_definition_leaves_the_others_active_plane() {
    assert_eq!(second_after(Some(0), Some(1), change_a_plane), Some(-4.0));
}

#[test]
fn removing_one_definition_leaves_the_others_active_plane() {
    assert_eq!(second_after(Some(0), Some(1), remove_it), Some(-4.0));
}

#[test]
fn removing_an_inactive_definition_leaves_the_others_active_plane() {
    assert_eq!(second_after(None, Some(1), remove_it), Some(-4.0));
}

#[test]
fn removing_an_active_definition_leaves_the_other_inactive() {
    assert_eq!(second_after(Some(0), None, remove_it), None);
}

#[test]
fn removing_the_active_plane_activates_nothing_when_the_lists_become_equal() {
    let mut m = empty();
    let a = definition(&mut m, "A");
    let b = definition(&mut m, "B");
    planes(&mut m, a, &[-3.0], Some(0));
    planes(&mut m, b, &[-3.0, -4.0], Some(1));
    let mut m = no_plane_ids(&m, &[Some(-3.0), Some(-4.0), None]);
    let b = Entities::Definition(definitions(&m)[1]);
    let active = plane_ids(&m, b)[1];
    m.remove_section_plane(active).unwrap();
    let got = actives(&write(&m, Release::R2017).0);
    assert_eq!(got, [Some(-3.0), None, None]);
}

/// The root's planes at -1 and -2, the second active with no id, and a scene.
/// `save` gives the scene the plane at the given position.
fn after_a_scene_saves(save: impl Fn(&mut Model, SectionPlaneId)) {
    for at in 0..2 {
        let mut m = empty();
        planes(&mut m, ROOT, &[-1.0, -2.0], Some(1));
        m.add_scene("S").unwrap();
        let mut m = no_plane_ids(&m, &[Some(-2.0)]);
        let plane = plane_ids(&m, ROOT)[at];
        save(&mut m, plane);
        let got = actives(&write(&m, Release::R2017).0);
        assert_eq!(got, [Some(-2.0)], "plane {at} saved");
    }
}

#[test]
fn a_scene_saving_an_active_section_plane_keeps_the_active_plane() {
    after_a_scene_saves(|m, plane| {
        let scene = m.scenes().next().unwrap();
        m.scene_mut(scene)
            .unwrap()
            .set_active_section_planes(Some(&[plane]))
            .unwrap();
    });
}

#[test]
fn a_scene_hiding_a_section_plane_keeps_the_active_plane() {
    after_a_scene_saves(|m, plane| {
        let scene = m.scenes().next().unwrap();
        m.scene_mut(scene)
            .unwrap()
            .set_hidden_entities(Some(&[plane.into()]))
            .unwrap();
    });
}

// ----------------------------------------------------------- camera up

/// A leaning up vector is squared by the write, which says nothing of it.
#[test]
fn a_leaning_camera_up_is_squared_on_an_archive_write_without_a_note() {
    let (sin, cos) = 0.1_f64.sin_cos();
    let mut c = Camera::default();
    c.eye = [0.0; 3];
    c.target = [100.0, 0.0, 0.0];
    c.up = [sin, 0.0, cos];
    let mut m = empty();
    m.set_camera(Some(c.clone())).unwrap();
    let (out, notes) = write(&m, Release::R2027);
    let back = model(&out).camera().expect("a view camera").clone();
    assert_eq!(back.eye, c.eye);
    let direction = |c: &Camera| {
        let d: [f64; 3] = std::array::from_fn(|i| c.target[i] - c.eye[i]);
        let length = d.iter().map(|x| x * x).sum::<f64>().sqrt();
        d.map(|x| x / length)
    };
    assert_eq!(direction(&back), direction(&c));
    assert_eq!(back.up, [0.0, 0.0, 1.0]);
    assert!(
        notes
            .iter()
            .all(|n| !n.to_string().to_lowercase().contains("camera")),
        "{notes:?}"
    );
}

// ------------------------------------------------- edges without vertices

/// The position of the edge pointer at `path` of the edge `pid`, found by
/// nulling two bytes and reading the leaves.
fn null_pointer(bytes: &[u8], path: &str, pid: u32) -> Vec<u8> {
    let held = typed(bytes);
    for at in 0..bytes.len() - 1 {
        if bytes[at..at + 2] == [0, 0] {
            continue;
        }
        let mut out = bytes.to_vec();
        out[at..at + 2].copy_from_slice(&[0, 0]);
        let Ok(got) = leaves(&out) else { continue };
        if got.len() != held.len() {
            continue;
        }
        let changed: Vec<&Leaf> = got
            .iter()
            .zip(&held)
            .filter(|(a, b)| a != b)
            .map(|(a, _)| a)
            .collect();
        if let [leaf] = changed[..] {
            if leaf.path == path && leaf.owner == Some(pid) && leaf.value == LeafValue::Ids(vec![0])
            {
                return out;
            }
        }
    }
    panic!("no place for the change");
}

fn endless_edges(bytes: &[u8]) -> usize {
    values(&typed(bytes), "Edge17.v0")
        .iter()
        .filter(|v| **v == LeafValue::Ids(vec![0]))
        .count()
}

/// A file whose one definition, of `kind`, holds a wire triangle with an
/// edge that has no vertices. `placed` puts an instance of it in the root.
fn endless_in_a_definition(kind: DefinitionKind, placed: bool) -> Vec<u8> {
    let (a, b, c) = ([20.0, 0.0, 0.0], [30.0, 0.0, 0.0], [30.0, 10.0, 0.0]);
    let mut m = empty();
    let d = m.add_definition("D", kind).unwrap();
    for (from, to) in [(a, b), (b, c), (c, a)] {
        m.add_edge(Entities::Definition(d), from, to).unwrap();
    }
    if placed {
        m.add_instance(ROOT, d, Transform::IDENTITY).unwrap();
    }
    let mut raw = RawModel::parse(&write(&m, Release::R2017).0).expect("parse");
    raw.carried = Default::default();
    raw.thumbnail = None;
    raw.preview = None;
    let pid = raw
        .geometry
        .iter()
        .find(|g| g.def_index.is_some() && g.mesh.edges.len() == 3)
        .expect("the definition's run")
        .mesh
        .edges[2]
        .pid;
    assert_ne!(pid, 0);
    let mut bytes = StreamDocument::from_model(&raw, Release::R2017)
        .unwrap()
        .write();
    for path in ["Edge17.v0", "Edge17.v1"] {
        bytes = null_pointer(&bytes, path, pid);
    }
    assert_eq!(endless_edges(&bytes), 1);
    assert_eq!(
        endless_edges(&write(&model(&bytes), Release::R2017).0),
        1,
        "premise: kept unedited"
    );
    bytes
}

fn lost(notes: &[Note]) -> usize {
    notes
        .iter()
        .filter(|n| n.kind() == NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField))
        .map(|n| n.count().unwrap_or(0))
        .sum()
}

fn dropped_with_a_note(m: &Model) {
    let (out, notes) = write(m, Release::R2017);
    assert_eq!(endless_edges(&out), 0);
    assert_eq!(lost(&notes), 1, "{notes:?}");
}

#[test]
fn remove_definition_drops_its_edge_without_vertices() {
    let mut m = model(&endless_in_a_definition(DefinitionKind::Component, true));
    let d = definitions(&m)[0];
    m.remove_definition(d).unwrap();
    dropped_with_a_note(&m);
}

#[test]
fn remove_unplaced_groups_drops_its_edge_without_vertices() {
    // A definition reads as a group only while a group places it.
    let mut m = model(&endless_in_a_definition(DefinitionKind::Group, true));
    let placed = m.instances(ROOT).next().expect("the group");
    m.remove_instance(placed).unwrap();
    assert_eq!(m.remove_unplaced_groups().len(), 1);
    dropped_with_a_note(&m);
}
