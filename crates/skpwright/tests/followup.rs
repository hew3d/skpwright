//! Follow-up checks of the real-files effort (design `real-files.md`, "After
//! W2 and W3", items 4 and 7, and D2).
//!
//! (a) The 2021+ reader accepts a loop of two uses, as the stream reader does:
//! a two-vertex hole written to the 2021+ container comes back with its face.
//! (b) An undecoded value on a second face placement, or on any 2021+ edge
//! placement, is a `Diagnostic::Skipped` of the class `undecoded placement`,
//! and the undecoded ledger has a described row, `skipped undecoded
//! placement`, that counts it.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::raw::{GeometryRun, RawModel};
use skpwright::unstable::undecoded::Ledger;
use skpwright::unstable::{ArchiveDocument, Record, StreamDocument};
use skpwright::{Diagnostic, Entities, FaceTexture, Model, Release, WriteEnv, WriteOptions};

const ROOT: Entities = Entities::Root;
const BASE: &str = "2017/blank-template-box.skp";

/// The class of the `Skipped` an undecoded placement value raises.
const PLACEMENT: &str = "undecoded placement";

/// The records of the archive that hold a face, an edge, a texture
/// placement and the head record a placement's value sits in.
const EDGE_RECORD: u16 = 0x0BB8;
const FACE_RECORD: u16 = 0x0DAC;
const TEXTURE_RECORD: u16 = 0x2710;
const TEXTURE_HEAD: u16 = 0x36B0;

type P = [f64; 3];

const fn p(x: f64, y: f64) -> P {
    [x, y, 0.0]
}

const SQUARE: [P; 4] = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
/// Two points inside the square, the ends of the zero-area hole.
const PT: P = p(3.0, 5.0);
const QT: P = p(4.0, 5.0);
/// An edge away from the square, for the edge placement.
const LOOSE: [P; 2] = [p(0.0, 40.0), p(10.0, 40.0)];

// ------------------------------------------------------------- the models

fn write_model(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    m.to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .bytes
}

fn model(bytes: &[u8]) -> Model {
    Model::parse(bytes).expect("parse")
}

/// The model `draw` makes in an empty copy of the base file, as a raw 2017
/// stream model with nothing carried.
fn drawn(draw: impl FnOnce(&mut Model)) -> RawModel {
    let mut m = model(&corpus_bytes(BASE));
    m.clear(ROOT).unwrap();
    m.remove_unplaced_groups();
    draw(&mut m);
    let mut raw = RawModel::parse(&write_model(&m, Release::R2017)).expect("parse");
    raw.carried = Default::default();
    raw.thumbnail = None;
    raw.preview = None;
    raw
}

fn write_raw(m: &RawModel) -> Vec<u8> {
    StreamDocument::from_model(m, Release::R2017)
        .unwrap_or_else(|e| panic!("2017: {e}"))
        .write()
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

fn skipped_faces(m: &Model) -> usize {
    m.diagnostics()
        .iter()
        .filter(|d| matches!(d, Diagnostic::Skipped { class, .. } if class == "face"))
        .count()
}

fn placement_skips(m: &Model) -> usize {
    m.diagnostics()
        .iter()
        .filter(|d| matches!(d, Diagnostic::Skipped { class, .. } if class == PLACEMENT))
        .count()
}

// ---------------------------------------------------- (a) two-use loops

/// A square whose hole is two points joined by one edge, each used twice
/// (D2): written to the 2021+ container, read back, the face and the hole
/// are both there.
#[test]
fn a_two_use_hole_is_read_from_the_2021_container() {
    let mut raw = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        m.add_edge(ROOT, PT, QT).unwrap();
    });
    let run = root(&mut raw);
    let (a, b) = (vertex(run, PT), vertex(run, QT));
    run.mesh.faces[0].holes = vec![vec![a, b]];
    let stream = model(&write_raw(&raw));
    let holes: Vec<usize> = stream
        .faces(ROOT)
        .flat_map(|f| stream.face(f).unwrap().holes().map(|h| h.points().count()))
        .collect();
    assert_eq!(
        holes,
        vec![2],
        "precondition: the stream model holds the hole"
    );

    let back = model(&write_model(&stream, Release::R2021));
    assert_eq!(skipped_faces(&back), 0, "the face is read");
    let faces: Vec<_> = back.faces(ROOT).collect();
    assert_eq!(faces.len(), 1, "the face");
    let face = back.face(faces[0]).unwrap();
    let held: Vec<usize> = face.holes().map(|h| h.points().count()).collect();
    assert_eq!(held, vec![2], "its hole of two points");
}

// ------------------------------------------- (b) undecoded placements

/// A square with two placements and a loose edge with one, in the 2021+
/// container.
fn placed() -> Model {
    let mut m = Model::new();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    m.add_edge(ROOT, LOOSE[0], LOOSE[1]).unwrap();
    let face = m.faces(ROOT).next().unwrap();
    m.face_mut(face)
        .unwrap()
        .set_textures(vec![texture(1), texture(2)])
        .unwrap();
    let edge = m.edges(ROOT).next().unwrap();
    m.edge_mut(edge)
        .unwrap()
        .set_textures(vec![texture(3)])
        .unwrap();
    m
}

fn texture(n: u32) -> FaceTexture {
    let mut t = FaceTexture::identity();
    t.front[6] = f64::from(n);
    t
}

/// The records of `tag` below `r`, in file order, not looking below one.
fn below<'a>(r: &'a mut Record, tag: u16, found: &mut Vec<&'a mut Record>) {
    if r.tag == tag {
        found.push(r);
        return;
    }
    if let Some(kids) = r.children_mut() {
        for k in kids.iter_mut() {
            below(k, tag, found);
        }
    }
}

/// The archive `bytes` with the value of the `nth` placement of the first
/// record of `holder` replaced by one the writer does not emit.
fn undecoded_placement(bytes: &[u8], holder: u16, nth: usize) -> Vec<u8> {
    let mut d = ArchiveDocument::open(bytes).expect("opens");
    let mut root = d.tree().expect("model.dat");
    let mut holders = Vec::new();
    below(&mut root, holder, &mut holders);
    let holder = holders.remove(0);
    let mut placements = Vec::new();
    below(holder, TEXTURE_RECORD, &mut placements);
    let placement = placements.remove(nth);
    let kids = placement.children_mut().expect("a placement's records");
    let odd = Record::leaf(TEXTURE_HEAD, vec![0xff; 4]);
    match kids.iter().position(|k| k.tag == TEXTURE_HEAD) {
        Some(i) => kids[i] = odd,
        None => kids.push(odd),
    }
    d.set_tree(&root);
    d.write().expect("writes")
}

/// The ledger row of a file with one undecoded placement is read, and it
/// counts the file once.
fn check_placement(holder: u16, nth: usize, what: &str) {
    let clean = write_model(&placed(), Release::R2021);
    assert_eq!(placement_skips(&model(&clean)), 0, "{what}: the clean file");

    let odd = undecoded_placement(&clean, holder, nth);
    let back = model(&odd);
    assert_eq!(
        placement_skips(&back),
        1,
        "{what}: one Skipped of its class"
    );

    let mut ledger = Ledger::default();
    ledger.add("fixture.skp", &odd).expect("read");
    let table = ledger.table();
    let name = format!("| skipped {PLACEMENT} |");
    let line = table
        .lines()
        .find(|l| l.starts_with(&name))
        .unwrap_or_else(|| panic!("{what}: no row in\n{table}"));
    let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
    assert_eq!(cells[1], "1", "{what}: files");
    assert_eq!(cells[2], "1", "{what}: occurrences");
    let remark = cells[5];
    assert!(
        !remark.is_empty()
            && remark != "-"
            && !remark.starts_with("a record or object passed over"),
        "{what}: the row is described: {remark:?}"
    );
}

/// A second face placement holding a value the writer does not emit.
#[test]
fn an_undecoded_value_on_a_second_face_placement_is_skipped() {
    check_placement(FACE_RECORD, 1, "a second face placement");
}

/// An edge placement holding a value the writer does not emit, in the 2021+
/// container.
#[test]
fn an_undecoded_value_on_an_edge_placement_is_skipped() {
    check_placement(EDGE_RECORD, 0, "an edge placement");
}

// ------------------------------------------- (c) unreadable placements

/// The record of a placement's front side, and its matrix.
const TEXTURE_FRONT: u16 = 0x2711;
const TEXTURE_SIDE: u16 = 0x2713;
const TEXTURE_MATRIX: u16 = 0x2715;

/// The archive `bytes` with the front matrix taken from the `nth` placement
/// of the first record of `holder`, which then does not read.
fn unreadable_placement(bytes: &[u8], holder: u16, nth: usize) -> Vec<u8> {
    let mut d = ArchiveDocument::open(bytes).expect("opens");
    let mut root = d.tree().expect("model.dat");
    let mut holders = Vec::new();
    below(&mut root, holder, &mut holders);
    let holder = holders.remove(0);
    let mut placements = Vec::new();
    below(holder, TEXTURE_RECORD, &mut placements);
    let mut fronts = Vec::new();
    below(placements.remove(nth), TEXTURE_FRONT, &mut fronts);
    let mut sides = Vec::new();
    below(fronts.remove(0), TEXTURE_SIDE, &mut sides);
    let kids = sides.remove(0).children_mut().expect("a side's records");
    let before = kids.len();
    kids.retain(|k| k.tag != TEXTURE_MATRIX);
    assert_eq!(kids.len() + 1, before, "the matrix");
    d.set_tree(&root);
    d.write().expect("writes")
}

fn skips(m: &Model, of: &str) -> usize {
    m.diagnostics()
        .iter()
        .filter(|d| matches!(d, Diagnostic::Skipped { class, .. } if class == of))
        .count()
}

/// The numbers [`texture`] gave the face's placements, in order.
fn face_textures(m: &Model) -> Vec<u32> {
    let face = m.faces(ROOT).next().expect("the face");
    let held = m.face(face).unwrap().textures();
    held.iter().map(|t| t.front[6] as u32).collect()
}

/// The numbers of the placements of the edges, in order.
fn edge_textures(m: &Model) -> Vec<u32> {
    (m.edges(ROOT))
        .flat_map(|e| m.edge(e).unwrap().textures())
        .map(|t| t.front[6] as u32)
        .collect()
}

#[test]
fn an_unreadable_face_placement_leaves_the_others() {
    let mut m = placed();
    let face = m.faces(ROOT).next().unwrap();
    m.face_mut(face)
        .unwrap()
        .set_textures(vec![texture(1), texture(2), texture(4)])
        .unwrap();
    let clean = write_model(&m, Release::R2021);
    for (bad, kept) in [(0, [2, 4]), (1, [1, 4]), (2, [1, 2])] {
        let back = model(&unreadable_placement(&clean, FACE_RECORD, bad));
        assert_eq!(face_textures(&back), kept, "placement {bad}");
        assert_eq!(skips(&back, "face texture"), 1, "placement {bad}");
        let again = model(&write_model(&back, Release::R2021));
        assert_eq!(face_textures(&again), kept, "placement {bad}, rewritten");
        assert_eq!(skips(&again, "face texture"), 0);
    }
    // Each unreadable record is reported.
    let two = unreadable_placement(
        &unreadable_placement(&clean, FACE_RECORD, 2),
        FACE_RECORD,
        1,
    );
    let back = model(&two);
    assert_eq!(face_textures(&back), [1]);
    assert_eq!(skips(&back, "face texture"), 2);
}

#[test]
fn an_unreadable_edge_placement_leaves_the_others() {
    let mut m = placed();
    let edge = m.edges(ROOT).next().unwrap();
    m.edge_mut(edge)
        .unwrap()
        .set_textures(vec![texture(3), texture(5)])
        .unwrap();
    let clean = write_model(&m, Release::R2021);
    let back = model(&unreadable_placement(&clean, EDGE_RECORD, 1));
    assert_eq!(edge_textures(&back), [3]);
    assert_eq!(skips(&back, "edge texture"), 1);
}

#[test]
fn a_face_placement_that_does_not_tile_leaves_the_others() {
    let mut m = placed();
    let face = m.faces(ROOT).next().unwrap();
    m.face_mut(face)
        .unwrap()
        .set_textures(vec![texture(1), texture(2), texture(4)])
        .unwrap();
    let clean = write_model(&m, Release::R2021);
    let mut d = ArchiveDocument::open(&clean).expect("opens");
    let mut root = d.tree().expect("model.dat");
    let mut holders = Vec::new();
    below(&mut root, FACE_RECORD, &mut holders);
    let mut placements = Vec::new();
    below(holders.remove(0), TEXTURE_RECORD, &mut placements);
    placements.remove(1).set_bytes(vec![0; 3]);
    d.set_tree(&root);
    let back = model(&d.write().expect("writes"));
    assert_eq!(face_textures(&back), [1, 4]);
    assert_eq!(skips(&back, "face texture"), 1);
}
