//! An edge its container's entity list does not name, stored only inline in
//! the first face use that names it: a stream write at the file's own release
//! leaves it out of the list while the edge list of its container is as read.
//! The edge is in the model like any other.
//!
//! The fixtures under `unlisted/` are 2017 corpus files whose record tree was
//! edited: listed edges are moved from an entity list into the later face use
//! that names them. `root.skp` is `2017/box.skp` with one such edge in the
//! model's own list; `definition.skp` is `2017/box-component.skp` with two in
//! a definition's list.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::{
    CarriedFamily, Entities, Model, Note, NoteKind, Release, WriteOptions, INCHES_PER_METER,
};
use written::env;

struct Fixture {
    name: &'static str,
    /// The corpus file the fixture is made from.
    base: &'static str,
    /// The entity list the edges are missing from.
    path: &'static str,
    unlisted: usize,
}

const ROOT: Fixture = Fixture {
    name: "root.skp",
    base: "2017/box.skp",
    path: "File17.space.entities",
    unlisted: 1,
};

const DEFINITION: Fixture = Fixture {
    name: "definition.skp",
    base: "2017/box-component.skp",
    path: "Def17.space.entities",
    unlisted: 2,
};

fn bytes(f: &Fixture) -> Vec<u8> {
    let path = format!("{}/tests/unlisted/{}", env!("CARGO_MANIFEST_DIR"), f.name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn model(bytes: &[u8]) -> Model {
    Model::parse(bytes).expect("parse")
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let w = m.to_bytes(&options).unwrap_or_else(|e| panic!("{e}"));
    (w.bytes, w.notes)
}

fn dropped(notes: &[Note]) -> usize {
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField);
    notes.iter().filter(|n| n.kind() == kind).count()
}

/// The number of entries of each list at `path`, in file order.
fn lists(bytes: &[u8], path: &str) -> Vec<usize> {
    (leaves(bytes).expect("leaves").into_iter())
        .filter(|l| l.path == path)
        .map(|l| match l.value {
            LeafValue::Ids(ids) => ids.len(),
            other => panic!("{path}: {other:?}"),
        })
        .collect()
}

/// The containers of `m`, the model's own first.
fn containers(m: &Model) -> Vec<Entities> {
    let definitions = m.definitions().map(Entities::Definition);
    std::iter::once(Entities::Root).chain(definitions).collect()
}

/// The edges of each container.
fn edges(m: &Model) -> Vec<usize> {
    containers(m).iter().map(|&c| m.edges(c).count()).collect()
}

/// The container the edges of `f` are in: the file's lists of definitions
/// stand in the definitions' order.
fn holder(m: &Model, f: &Fixture) -> Entities {
    let before = usize::from(f.path.starts_with("Def17"));
    containers(m)[before + short(f).0]
}

/// The one list of `f.path` that is short in the fixture.
fn short(f: &Fixture) -> (usize, usize) {
    let full = lists(&corpus_bytes(f.base), f.path);
    let held = lists(&bytes(f), f.path);
    assert_eq!(full.len(), held.len());
    let differ: Vec<usize> = (0..full.len()).filter(|&i| full[i] != held[i]).collect();
    assert_eq!(differ.len(), 1, "{}: {full:?} {held:?}", f.name);
    let at = differ[0];
    assert_eq!(held[at] + f.unlisted, full[at], "{}", f.name);
    (at, held[at])
}

fn inches(x: f64, y: f64, z: f64) -> [f64; 3] {
    [x, y, z].map(|v| v * INCHES_PER_METER)
}

/// A new edge far from everything else.
fn draw(m: &mut Model, within: Entities) {
    m.add_edge(within, inches(20.0, 0.0, 0.0), inches(21.0, 0.0, 0.0))
        .unwrap();
}

// -------------------------------------------------------------- as read

fn getters_return_them(f: &Fixture) {
    short(f);
    let (m, base) = (model(&bytes(f)), model(&corpus_bytes(f.base)));
    assert_eq!(edges(&m), edges(&base));
    let ends = |m: &Model| -> Vec<String> {
        let c = holder(m, f);
        let mut out: Vec<String> = m
            .edges(c)
            .map(|id| {
                let ends = m.edge(id).expect("an edge").ends();
                format!("{:?}", ends.map(|v| m.point(v).expect("a vertex")))
            })
            .collect();
        out.sort();
        out
    };
    assert_eq!(ends(&m), ends(&base));
    assert_eq!(
        format!("{:?}", m.diagnostics()),
        format!("{:?}", base.diagnostics())
    );
    assert_eq!(
        format!("{:?}", m.validate()),
        format!("{:?}", base.validate())
    );
}

fn rewrite_keeps_them_out(f: &Fixture) {
    short(f);
    let source = bytes(f);
    let (out, notes) = write(&model(&source), Release::R2017);
    assert_eq!(lists(&out, f.path), lists(&source, f.path), "{}", f.name);
    let base = write(&model(&corpus_bytes(f.base)), Release::R2017).1;
    assert_eq!(format!("{notes:?}"), format!("{base:?}"));
    assert_eq!(edges(&model(&out)), edges(&model(&source)));

    let census = census::census(&source, false, f.name).unwrap_or_else(|_| panic!("no census"));
    let lost: Vec<_> = (census.diffs.iter())
        .filter(|d| d.class == census::Class::Loss)
        .map(|d| &d.path)
        .collect();
    assert!(lost.is_empty(), "{}: {lost:?}", f.name);
}

#[test]
fn the_getters_return_an_unlisted_edge_of_the_model() {
    getters_return_them(&ROOT);
}

#[test]
fn the_getters_return_the_unlisted_edges_of_a_definition() {
    getters_return_them(&DEFINITION);
}

#[test]
fn an_unlisted_edge_of_the_model_stays_out_of_the_list() {
    rewrite_keeps_them_out(&ROOT);
}

#[test]
fn unlisted_edges_of_a_definition_stay_out_of_its_list() {
    rewrite_keeps_them_out(&DEFINITION);
}

/// A second generation: the rewrite holds them as the source did.
#[test]
fn a_rewrite_of_the_rewrite_keeps_them_out() {
    let source = bytes(&DEFINITION);
    let first = write(&model(&source), Release::R2017).0;
    let second = write(&model(&first), Release::R2017).0;
    assert_eq!(
        lists(&second, DEFINITION.path),
        lists(&source, DEFINITION.path)
    );
}

// --------------------------------------------------------------- edits

/// A new edge in the container of the unlisted ones: all are listed, and the
/// loss of what was carried is noted.
fn an_edited_list_names_every_edge(f: &Fixture) {
    let (at, held) = short(f);
    let mut m = model(&bytes(f));
    let before = edges(&m);
    let within = holder(&m, f);
    draw(&mut m, within);
    let (out, notes) = write(&m, Release::R2017);
    assert_eq!(lists(&out, f.path)[at], held + f.unlisted + 1);
    assert_eq!(dropped(&notes), 1, "{notes:?}");
    let after = edges(&model(&out));
    assert_eq!(
        after.iter().sum::<usize>(),
        before.iter().sum::<usize>() + 1
    );
}

#[test]
fn an_edge_added_to_the_model_lists_every_edge() {
    an_edited_list_names_every_edge(&ROOT);
}

#[test]
fn an_edge_added_to_the_definition_lists_every_edge() {
    an_edited_list_names_every_edge(&DEFINITION);
}

/// An edit of an edge itself changes the fingerprint of the edge list too.
#[test]
fn a_softened_edge_lists_every_edge() {
    let (at, held) = short(&DEFINITION);
    let mut m = model(&bytes(&DEFINITION));
    let within = holder(&m, &DEFINITION);
    let id = m.edges(within).next().expect("an edge");
    let soft = m.edge(id).expect("an edge").soft();
    m.edge_mut(id).unwrap().set_soft(!soft).unwrap();
    let (out, notes) = write(&m, Release::R2017);
    assert_eq!(lists(&out, DEFINITION.path)[at], held + DEFINITION.unlisted);
    assert_eq!(dropped(&notes), 1, "{notes:?}");
}

/// The edges of another container are no part of the guard.
#[test]
fn an_edit_of_another_container_keeps_them_out() {
    let source = bytes(&DEFINITION);
    let mut m = model(&source);
    draw(&mut m, Entities::Root);
    let (out, notes) = write(&m, Release::R2017);
    assert_eq!(
        lists(&out, DEFINITION.path),
        lists(&source, DEFINITION.path)
    );
    assert_eq!(dropped(&notes), 0, "{notes:?}");
}

/// With no face left to store them in, the edges are listed and none is lost.
#[test]
fn edges_no_face_uses_are_listed() {
    let (at, held) = short(&ROOT);
    let mut m = model(&bytes(&ROOT));
    let before = edges(&m);
    let faces: Vec<_> = m.faces(Entities::Root).collect();
    let count = faces.len();
    for face in faces {
        m.remove_face(face).unwrap();
    }
    let (out, _) = write(&m, Release::R2017);
    assert_eq!(lists(&out, ROOT.path)[at], held + ROOT.unlisted - count);
    assert_eq!(edges(&model(&out)), before);
}

/// The 2021+ container has no place for the choice: the edges are written as
/// any others, and counted like every undecoded value.
#[test]
fn an_archive_write_holds_the_edges_and_counts_them() {
    let base = write(&model(&corpus_bytes(ROOT.base)), Release::R2027).1;
    assert_eq!(dropped(&base), 0, "{base:?}");
    let m = model(&bytes(&ROOT));
    let (out, notes) = write(&m, Release::R2027);
    assert_eq!(edges(&model(&out)), edges(&m));
    assert_eq!(dropped(&notes), 1, "{notes:?}");
}
