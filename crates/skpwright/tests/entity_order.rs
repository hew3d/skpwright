//! Entity order and curve ends: what both containers list and the model has
//! no field for.
//!
//! A container's entity list (the stream's `entities` list, `0x138e` of the
//! 2021+ container) is written in the order read. An entity the file did not
//! list goes after the listed ones, and one that is gone is left out of the
//! list. A curve of the 2021+ container names the first and last edge as read
//! (`0x4a3b`, `0x4a3c`) while both are its members, and the writer's own two
//! otherwise. Neither gets a note.
//!
//! Everything here is read from written bytes, as typed leaves.

#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, StreamDocument};
use skpwright::{Container, Entities, Model, Note, Release, WriteEnv, WriteOptions};

const ROOT17: &str = "File17.space.entities";
const DEF17: &str = "Def17.space.entities";
const ROOT: &str = "model.dat/01f4/01f6/1388/138e";
const DEF: &str = "model.dat/01f4/01f9/1770/1771/157c/1388/138e";
const FIRST: &str = "model.dat/01f4/01f9/1770/1771/157c/1388/1396/4a38/4a3b";
const LAST: &str = "model.dat/01f4/01f9/1770/1771/157c/1388/1396/4a38/4a3c";

/// Both containers' copy of one model: the file and its root list's path.
const BOXES: [(&str, &str); 2] = [("2017/box.skp", ROOT17), ("2026/box.skp", ROOT)];

/// A plain curve of the scale figure of `2026/box.skp`, by persistent id,
/// and the two edges its record names. The writer's own two are these,
/// swapped.
const CURVE: u32 = 3372;
const STORED: [u32; 2] = [3932, 3369];

// ---------------------------------------------------------------- helpers

fn env() -> WriteEnv {
    WriteEnv::new(0, 0)
}

fn release_of(source: &[u8]) -> Release {
    RawModel::parse(source)
        .unwrap()
        .release()
        .expect("a release")
}

fn write_raw(m: &RawModel, release: Release) -> Vec<u8> {
    if release >= Release::R2021 {
        ArchiveDocument::from_model(m)
            .unwrap_or_else(|e| panic!("{release:?}: {e}"))
            .write()
            .unwrap_or_else(|e| panic!("{release:?}: {e}"))
    } else {
        StreamDocument::from_model(m, release)
            .unwrap_or_else(|e| panic!("{release:?}: {e}"))
            .write()
    }
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let written = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (written.bytes, written.notes)
}

fn ids(value: &LeafValue) -> Vec<u32> {
    match value {
        LeafValue::Ids(v) => v.clone(),
        LeafValue::Int(i) => vec![*i as u32],
        other => panic!("{other:?}"),
    }
}

/// Every list at `path`, in file order.
fn lists(bytes: &[u8], path: &str) -> Vec<Vec<u32>> {
    let all = leaves(bytes).expect("leaves");
    let found = all.iter().filter(|l| l.path == path);
    found.map(|l| ids(&l.value)).collect()
}

fn root(bytes: &[u8], path: &str) -> Vec<u32> {
    let mut all = lists(bytes, path);
    assert_eq!(all.len(), 1, "{path}");
    all.remove(0)
}

/// The first and last edge the record of the curve `pid` names.
fn ends(bytes: &[u8], pid: u32) -> [u32; 2] {
    let all = leaves(bytes).expect("leaves");
    [FIRST, LAST].map(|path| {
        let leaf = all.iter().find(|l| l.path == path && l.owner == Some(pid));
        ids(&leaf.unwrap_or_else(|| panic!("no curve {pid}")).value)[0]
    })
}

/// The census of `file` has no difference at `path`, matching entities across
/// the two files.
fn matched(file: &str, path: &str) {
    let source = corpus_bytes(file);
    assert!(!lists(&source, path).is_empty(), "{file}: no {path}");
    let census =
        census::census(&source, false, file).unwrap_or_else(|_| panic!("{file}: no census"));
    let lost = census.diffs.iter().filter(|d| d.path == path).count();
    assert_eq!(lost, 0, "{file}: {path} differs {lost} times");
}

/// [`matched`], and the lists of the written file hold the very ids of the
/// source's.
fn kept(file: &str, path: &str) {
    matched(file, path);
    let source = corpus_bytes(file);
    let m = RawModel::parse(&source).unwrap();
    let written = write_raw(&m, m.release().expect("a release"));
    assert_eq!(
        lists(&written, path),
        lists(&source, path),
        "{file}: {path}"
    );
}

// ------------------------------------------------------------ census rows

macro_rules! rows {
    ($($(#[$attr:meta])* $test:ident: $file:expr, $path:expr;)*) => {$(
        #[test]
        $(#[$attr])*
        fn $test() {
            kept($file, $path);
        }
    )*};
}

rows! {
    stream_root_keeps_its_order: "2017/box.skp", ROOT17;
    stream_definition_keeps_its_order: "2017/box-component.skp", DEF17;
    archive_root_keeps_its_order: "2026/box.skp", ROOT;
    archive_definition_keeps_its_order: "2026/box-component.skp", DEF;
    curve_keeps_its_first_edge: "2026/box.skp", FIRST;
    curve_keeps_its_last_edge: "2026/box.skp", LAST;
}

/// Release 4 holds no persistent ids, so the order cannot be kept by them.
#[test]
fn stream_without_ids_keeps_its_order() {
    matched("4/box.skp", ROOT17);
}

// ------------------------------------------------------- order: the owner

/// The root vertex of `m` with the greatest coordinate sum, moved outward.
fn move_a_vertex(m: &mut Model) {
    let sum = |p: [f64; 3]| p.iter().sum::<f64>();
    let v = m
        .vertices(Entities::Root)
        .max_by(|a, b| sum(m.point(*a).unwrap()).total_cmp(&sum(m.point(*b).unwrap())))
        .expect("a vertex");
    let [x, y, z] = m.point(v).unwrap();
    m.set_point(v, [x + 1.0, y + 1.0, z + 1.0]).unwrap();
}

#[test]
fn moving_a_vertex_keeps_the_order() {
    for (file, path) in BOXES {
        let source = corpus_bytes(file);
        let mut m = Model::parse(&source).unwrap();
        move_a_vertex(&mut m);
        let (written, _) = write(&m, release_of(&source));
        assert_eq!(root(&written, path), root(&source, path), "{file}");
    }
}

#[test]
fn a_removed_face_leaves_the_others_in_order() {
    for (file, path) in BOXES {
        let source = corpus_bytes(file);
        let mut m = Model::parse(&source).unwrap();
        let face = m.faces(Entities::Root).next().expect("a face");
        let gone = m.face(face).unwrap().persistent_id();
        m.remove_face(face).unwrap();
        let (written, _) = write(&m, release_of(&source));
        let mut want = root(&source, path);
        assert!(want.contains(&gone), "{file}");
        want.retain(|&id| id != gone);
        assert_eq!(root(&written, path), want, "{file}");
    }
}

#[test]
fn a_new_edge_goes_after_the_listed_entities() {
    for (file, path) in BOXES {
        let source = corpus_bytes(file);
        let mut m = Model::parse(&source).unwrap();
        let edge = m
            .add_edge(Entities::Root, [100.0, 0.0, 0.0], [110.0, 0.0, 0.0])
            .unwrap();
        let new = m.edge(edge).unwrap().persistent_id();
        let (written, _) = write(&m, release_of(&source));
        let mut want = root(&source, path);
        want.push(new);
        assert_eq!(root(&written, path), want, "{file}");
    }
}

/// Entities the file did not list are written among themselves as a model
/// built in memory lists them: edges, faces, then construction points,
/// whatever the order they were added in.
#[test]
fn several_new_entities_go_after_in_the_writers_order() {
    for (file, path) in BOXES {
        let source = corpus_bytes(file);
        let mut m = Model::parse(&source).unwrap();
        let point = m
            .add_guide_point(Entities::Root, [200.0, 0.0, 0.0])
            .unwrap();
        let face = m
            .add_face(
                Entities::Root,
                &[[100.0, 0.0, 0.0], [110.0, 0.0, 0.0], [100.0, 10.0, 0.0]],
                &[],
            )
            .unwrap();
        let mut new: Vec<u32> = m
            .edges(Entities::Root)
            .skip(12)
            .map(|e| m.edge(e).unwrap().persistent_id())
            .collect();
        assert_eq!(new.len(), 3);
        new.push(m.face(face).unwrap().persistent_id());
        new.push(m.guide_point(point).unwrap().persistent_id());
        let (written, _) = write(&m, release_of(&source));
        let mut want = root(&source, path);
        want.extend(new);
        assert_eq!(root(&written, path), want, "{file}");
    }
}

/// The order belongs to its container, not to the container's place among
/// the definitions.
#[test]
fn removing_a_definition_keeps_the_others_order() {
    for (file, path) in [
        ("2017/two-components.skp", DEF17),
        ("2026/two-components.skp", DEF),
    ] {
        let source = corpus_bytes(file);
        let held = lists(&source, path);
        let mut m = Model::parse(&source).unwrap();
        let first = m.definitions().next().expect("a definition");
        m.remove_definition(first).unwrap();
        let (written, _) = write(&m, release_of(&source));
        let after = lists(&written, path);
        assert_eq!(after.len(), held.len() - 1, "{file}");
        for list in after {
            assert!(held.contains(&list), "{file}: {list:?}");
        }
    }
}

#[test]
fn an_edit_adds_no_note_for_the_order() {
    for (file, _) in BOXES {
        let source = corpus_bytes(file);
        let mut m = Model::parse(&source).unwrap();
        let release = release_of(&source);
        let (_, before) = write(&m, release);
        let face = m.faces(Entities::Root).next().expect("a face");
        m.remove_face(face).unwrap();
        m.add_edge(Entities::Root, [100.0, 0.0, 0.0], [110.0, 0.0, 0.0])
            .unwrap();
        assert_eq!(write(&m, release).1, before, "{file}");
    }
}

#[test]
fn another_release_of_the_same_container_keeps_the_order() {
    for (file, path, releases) in [
        ("2017/box.skp", ROOT17, [Release::R2018, Release::R2020]),
        ("2026/box.skp", ROOT, [Release::R2021, Release::R2027]),
    ] {
        let source = corpus_bytes(file);
        let m = Model::parse(&source).unwrap();
        for release in releases {
            let (written, _) = write(&m, release);
            assert_eq!(
                root(&written, path),
                root(&source, path),
                "{file} at {release:?}"
            );
        }
    }
}

/// The two lists are one thing: the web app's conversions of
/// `2017/soft-smooth-edges.skp` and of `2017/annotation-order.skp`, which
/// holds every entity list kind in one root list, list every container as the
/// source does. So a model read from either container is listed the same way in the
/// other.
#[test]
fn the_other_container_takes_the_same_order() {
    let pair =
        |name: &str| [2017, 2026].map(|release| corpus_bytes(&format!("{release}/{name}.skp")));
    let [stream, archive] = pair("soft-smooth-edges");
    let all = |bytes: &[u8]| -> Vec<Vec<u32>> {
        let (root_path, def_path) = match skpwright::detect_container(bytes) {
            Container::Stream => (ROOT17, DEF17),
            _ => (ROOT, DEF),
        };
        let mut out = lists(bytes, def_path);
        out.sort();
        out.insert(0, root(bytes, root_path));
        out
    };
    assert_eq!(all(&stream), all(&archive), "the evidence");
    let [every_kind, converted] = pair("annotation-order");
    assert_eq!(all(&every_kind), all(&converted), "every kind of entity");

    for (source, release) in [(&stream, Release::R2026), (&archive, Release::R2017)] {
        let m = Model::parse(source).unwrap();
        let (written, _) = write(&m, release);
        assert_eq!(all(&written), all(source), "{release:?}");
    }
}

// ------------------------------------------------------------- curve ends

#[test]
fn the_box_curve_names_the_edges_the_specs_use() {
    let source = corpus_bytes("2026/box.skp");
    assert_eq!(ends(&source, CURVE), STORED);
}

/// The definition of `m` that holds the curve [`CURVE`], and the persistent
/// ids of its edges with the handle of one end of each.
fn curve_edges(m: &Model) -> (Entities, Vec<(u32, skpwright::EdgeId)>) {
    for d in m.definitions() {
        let within = Entities::Definition(d);
        for c in m.curves(within) {
            let curve = m.curve(c).unwrap();
            if curve.persistent_id() == CURVE {
                let edges = curve.edges();
                let ids = edges
                    .iter()
                    .map(|&e| (m.edge(e).unwrap().persistent_id(), e));
                return (within, ids.collect());
            }
        }
    }
    panic!("no curve {CURVE}");
}

#[test]
fn moving_a_curve_vertex_keeps_its_ends() {
    let source = corpus_bytes("2026/box.skp");
    let mut m = Model::parse(&source).unwrap();
    let (_, edges) = curve_edges(&m);
    let v = m.edge(edges[0].1).unwrap().ends()[0];
    let [x, y, z] = m.point(v).unwrap();
    m.set_point(v, [x + 0.01, y, z]).unwrap();
    let (written, _) = write(&m, release_of(&source));
    assert_eq!(ends(&written, CURVE), STORED);
}

#[test]
fn removing_a_definition_keeps_the_other_curves_ends() {
    let source = corpus_bytes("2026/box-component.skp");
    assert_eq!(ends(&source, CURVE), STORED);
    let mut m = Model::parse(&source).unwrap();
    // The box, stored before the figure that holds the curve.
    let first = m.definitions().next().expect("a definition");
    m.remove_definition(first).unwrap();
    curve_edges(&m);
    let (written, _) = write(&m, release_of(&source));
    assert_eq!(ends(&written, CURVE), STORED);
}

#[test]
fn another_release_keeps_the_curve_ends() {
    let source = corpus_bytes("2026/box.skp");
    let m = Model::parse(&source).unwrap();
    for release in [Release::R2021, Release::R2027] {
        let (written, _) = write(&m, release);
        assert_eq!(ends(&written, CURVE), STORED, "{release:?}");
    }
}

/// `2026/box.skp` with the edge `pid` taken out of its curve.
fn without_member(pid: u32) -> RawModel {
    let mut m = RawModel::parse(&corpus_bytes("2026/box.skp")).unwrap();
    let edge = m
        .geometry
        .iter_mut()
        .flat_map(|r| r.mesh.edges.iter_mut())
        .find(|e| e.pid == pid)
        .unwrap_or_else(|| panic!("no edge {pid}"));
    assert!(edge.curve.is_some());
    edge.curve = None;
    m
}

/// Both stored edges are still members, so both are still named.
#[test]
fn a_curve_that_loses_another_edge_keeps_its_ends() {
    let m = Model::parse(&corpus_bytes("2026/box.skp")).unwrap();
    let (_, edges) = curve_edges(&m);
    let other = edges.iter().map(|e| e.0).find(|id| !STORED.contains(id));
    let other = other.expect("a middle edge");
    let written = write_raw(&without_member(other), Release::R2026);
    assert_eq!(ends(&written, CURVE), STORED);
}

/// Once a stored edge is no member, the record holds what a model with
/// nothing carried gets, for both edges.
#[test]
fn a_curve_that_loses_a_stored_edge_takes_the_writers_ends() {
    for gone in STORED {
        let m = without_member(gone);
        let mut bare = m.clone();
        bare.carried = Default::default();
        let want = ends(&write_raw(&bare, Release::R2026), CURVE);
        assert!(!want.contains(&gone));
        assert_eq!(ends(&write_raw(&m, Release::R2026), CURVE), want, "{gone}");
    }
}

#[test]
fn removing_a_stored_edge_names_two_members_and_adds_no_note() {
    let source = corpus_bytes("2026/box.skp");
    let release = release_of(&source);
    let mut m = Model::parse(&source).unwrap();
    let (_, before) = write(&m, release);
    let (_, edges) = curve_edges(&m);
    let stored = edges.iter().find(|e| e.0 == STORED[0]).expect("a member");
    m.remove_edge(stored.1).unwrap();
    let (_, edges) = curve_edges(&m);
    let (written, notes) = write(&m, release);
    for end in ends(&written, CURVE) {
        assert!(edges.iter().any(|e| e.0 == end), "{end} is no member");
    }
    assert_eq!(notes, before);
}
