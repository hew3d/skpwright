//! A face and an edge hold a list of placements (design D5 to D7): the
//! calls, both containers, the edits that move or take an edge's list, the
//! check for numbers that are not finite, the comparison of two models, the
//! rebuild through the API and the note of a release that holds none.
//!
//! Which placement SketchUp applies is not established, so every check is of
//! the list as given: its length, its order and its bits.

#![cfg(feature = "unstable")]

mod common;

#[path = "../../skpwright-api-tests/tests/support/rebuild.rs"]
mod rebuild;

use std::collections::BTreeMap;
use std::sync::atomic::Ordering::Relaxed;

use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::{
    Capability, DefinitionId, DefinitionKind, Dictionary, EdgeId, EdgeRef, Entities, FaceId,
    FaceRef, FaceTexture, FindingKind, Model, Note, NoteKind, OwnerId, Release, Subject, Transform,
    WriteEnv, WriteOptions,
};

const ROOT: Entities = Entities::Root;
const RELEASES: [Release; 3] = [Release::R2017, Release::R2021, Release::LATEST];

type P = [f64; 3];
/// An edge by its two points.
type Ends = [P; 2];

const fn p(x: f64, y: f64) -> P {
    [x, y, 0.0]
}

const SQUARE: [P; 4] = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
const OTHER_SQUARE: [P; 4] = [p(20.0, 0.0), p(30.0, 0.0), p(30.0, 10.0), p(20.0, 10.0)];
/// Three edges away from the squares, the first of them the one added first.
const C: Ends = [p(0.0, 40.0), p(10.0, 40.0)];
const A: Ends = [p(0.0, 50.0), p(10.0, 50.0)];
const B: Ends = [p(0.0, 60.0), p(10.0, 60.0)];

// ------------------------------------------------------------ placements

/// A placement told apart from any other of another `n`, on both sides and
/// in every field.
fn placement(n: u32) -> FaceTexture {
    let x = f64::from(n);
    let mut t = FaceTexture::identity();
    t.front[6] = x;
    t.front[7] = 0.25;
    t.back[6] = x + 0.5;
    t.front_extra = [x, 0.0, 0.0];
    t.back_extra = [0.0, x, 0.0];
    if n % 2 == 1 {
        t.front_pins = vec![[0.0, 0.0, x, 1.0], [1.0, 0.0, x + 1.0, 1.0]];
        t.back_pins = vec![[0.0, 1.0, x, 2.0]];
    }
    t.flags = [1, 0];
    t
}

fn list(ns: &[u32]) -> Vec<FaceTexture> {
    ns.iter().map(|&n| placement(n)).collect()
}

/// Every bit of a list of placements.
fn bits(list: &[FaceTexture]) -> Vec<Vec<u64>> {
    list.iter()
        .map(|t| {
            let sides = t.front.iter().chain(&t.back);
            let extra = t.front_extra.iter().chain(&t.back_extra);
            let pins = t.front_pins.iter().chain(&t.back_pins).flatten();
            let mut out: Vec<u64> = sides
                .chain(extra)
                .chain(pins)
                .map(|x| x.to_bits())
                .collect();
            out.extend([t.front_pins.len() as u64, t.back_pins.len() as u64]);
            out.extend(t.flags.map(u64::from));
            out
        })
        .collect()
}

#[track_caller]
fn assert_list(got: &[FaceTexture], want: &[FaceTexture], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}: how many");
    assert_eq!(bits(got), bits(want), "{what}");
}

// ----------------------------------------------------------------- models

fn close(a: P, b: P) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

fn edge_at(m: &Model, within: Entities, ends: Ends) -> EdgeId {
    m.edges(within)
        .find(|&e| {
            let [a, b] = m.edge(e).unwrap().ends().map(|v| m.point(v).unwrap());
            (close(a, ends[0]) && close(b, ends[1])) || (close(a, ends[1]) && close(b, ends[0]))
        })
        .unwrap_or_else(|| panic!("no edge {ends:?}"))
}

fn edge_list(m: &Model, within: Entities, ends: Ends) -> &[FaceTexture] {
    m.edge(edge_at(m, within, ends)).unwrap().textures()
}

fn set_edge(m: &mut Model, within: Entities, ends: Ends, ns: &[u32]) {
    let id = edge_at(m, within, ends);
    m.edge_mut(id).unwrap().set_textures(list(ns)).unwrap();
}

/// The face whose outer loop has a point at `corner`.
fn face_at(m: &Model, within: Entities, corner: P) -> FaceId {
    m.faces(within)
        .find(|&f| {
            let points: Vec<P> = m.face(f).unwrap().outer().points().collect();
            points.iter().any(|&q| close(q, corner))
        })
        .unwrap_or_else(|| panic!("no face at {corner:?}"))
}

fn face_list(m: &Model, within: Entities, corner: P) -> &[FaceTexture] {
    m.face(face_at(m, within, corner)).unwrap().textures()
}

fn set_face(m: &mut Model, within: Entities, corner: P, ns: &[u32]) {
    let id = face_at(m, within, corner);
    m.face_mut(id).unwrap().set_textures(list(ns)).unwrap();
}

/// The three edges `C`, `A`, `B` in the root, `A` and `B` with a list each.
fn two_edges() -> Model {
    let mut m = Model::new();
    for [a, b] in [C, A, B] {
        m.add_edge(ROOT, a, b).unwrap();
    }
    set_edge(&mut m, ROOT, A, &[1]);
    set_edge(&mut m, ROOT, B, &[2, 3]);
    m
}

fn assert_a_and_b(m: &Model, what: &str) {
    assert_list(edge_list(m, ROOT, A), &list(&[1]), &format!("{what}: A"));
    assert_list(edge_list(m, ROOT, B), &list(&[2, 3]), &format!("{what}: B"));
}

/// Two faces, each with two placements.
fn two_faces() -> Model {
    let mut m = Model::new();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    m.add_face(ROOT, &OTHER_SQUARE, &[]).unwrap();
    set_face(&mut m, ROOT, SQUARE[0], &[1, 2]);
    set_face(&mut m, ROOT, OTHER_SQUARE[1], &[3, 4]);
    m
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    let written = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (written.bytes, written.notes)
}

fn read(bytes: &[u8]) -> Model {
    Model::parse(bytes).expect("parse")
}

/// `m` written at each release and read, checked by `check`.
#[track_caller]
fn through_files(m: &Model, check: impl Fn(&Model, &str)) {
    for release in RELEASES {
        let back = read(&write(m, release).0);
        check(&back, &format!("{release:?}"));
    }
}

fn png() -> Vec<u8> {
    common::corpus_bytes("2017/box.skp"); // the corpus is present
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
    let data = [0x78, 0x01, 0x01, 4, 0, 0xfb, 0xff, 0, 255, 0, 0, 3, 1, 1, 0];
    chunk(&mut out, b"IDAT", &data);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Paint both sides of the face at `corner` with a textured material.
fn paint(m: &mut Model, corner: P) {
    let material = m
        .add_textured_material("Checker", png(), [10.0, 10.0])
        .unwrap();
    let id = face_at(m, ROOT, corner);
    let mut face = m.face_mut(id).unwrap();
    face.set_front_material(Some(material)).unwrap();
    face.set_back_material(Some(material)).unwrap();
}

// ------------------------------------------------------------- the calls

/// The signatures of D5: the lists borrow from the model, not the handle.
fn lists<'a>(
    f: &FaceRef<'a>,
    e: &EdgeRef<'a>,
) -> (
    &'a [FaceTexture],
    &'a [FaceTexture],
    Option<&'a FaceTexture>,
) {
    (f.textures(), e.textures(), f.texture())
}

#[test]
fn a_new_face_and_a_new_edge_have_no_placement() {
    let mut m = Model::new();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    let face = m.face(m.faces(ROOT).next().unwrap()).unwrap();
    let edge = m.edge(m.edges(ROOT).next().unwrap()).unwrap();
    let (f, e, first) = lists(&face, &edge);
    assert!(f.is_empty() && e.is_empty() && first.is_none());
}

#[test]
fn an_image_face_has_no_placement() {
    let mut m = Model::new();
    m.add_image(ROOT, png(), [10.0, 10.0], Transform::IDENTITY)
        .unwrap();
    for d in m.definitions() {
        for f in m.faces(Entities::Definition(d)) {
            assert!(m.face(f).unwrap().textures().is_empty());
        }
    }
}

#[test]
fn set_textures_stores_the_list_as_given_and_texture_is_the_first() {
    let mut m = two_edges();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    set_face(&mut m, ROOT, SQUARE[0], &[5, 4, 6]);
    let face = m.face(face_at(&m, ROOT, SQUARE[0])).unwrap();
    assert_list(face.textures(), &list(&[5, 4, 6]), "face");
    assert_list(
        std::slice::from_ref(face.texture().unwrap()),
        &list(&[5]),
        "first",
    );
    assert_a_and_b(&m, "edges");
}

#[test]
fn set_texture_replaces_the_first_and_keeps_the_rest() {
    let mut m = two_faces();
    let id = face_at(&m, ROOT, SQUARE[0]);
    m.face_mut(id)
        .unwrap()
        .set_texture(Some(placement(9)))
        .unwrap();
    assert_list(face_list(&m, ROOT, SQUARE[0]), &list(&[9, 2]), "replaced");
    assert_list(
        face_list(&m, ROOT, OTHER_SQUARE[1]),
        &list(&[3, 4]),
        "the other face",
    );
}

#[test]
fn set_texture_adds_to_an_empty_list() {
    let mut m = Model::new();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    let id = face_at(&m, ROOT, SQUARE[0]);
    m.face_mut(id)
        .unwrap()
        .set_texture(Some(placement(9)))
        .unwrap();
    assert_list(face_list(&m, ROOT, SQUARE[0]), &list(&[9]), "added");
}

#[test]
fn set_texture_none_removes_every_placement() {
    let mut m = two_faces();
    let id = face_at(&m, ROOT, SQUARE[0]);
    m.face_mut(id).unwrap().set_texture(None).unwrap();
    assert!(face_list(&m, ROOT, SQUARE[0]).is_empty());
    assert!(m.face(id).unwrap().texture().is_none());
    through_files(&m, |back, what| {
        assert!(face_list(back, ROOT, SQUARE[0]).is_empty(), "{what}");
        assert_list(face_list(back, ROOT, OTHER_SQUARE[1]), &list(&[3, 4]), what);
    });
}

#[test]
fn set_textures_with_an_empty_list_removes_every_placement() {
    let mut m = two_faces();
    set_face(&mut m, ROOT, SQUARE[0], &[]);
    assert!(face_list(&m, ROOT, SQUARE[0]).is_empty());
    let mut m = two_edges();
    set_edge(&mut m, ROOT, A, &[]);
    assert!(edge_list(&m, ROOT, A).is_empty());
    assert_list(edge_list(&m, ROOT, B), &list(&[2, 3]), "B");
}

/// A list equal bit for bit changes nothing; one that differs in the sign
/// of a zero is another list.
#[test]
fn a_bit_equal_list_changes_nothing() {
    let mut built = two_faces();
    built.add_edge(ROOT, A[0], A[1]).unwrap();
    set_edge(&mut built, ROOT, A, &[1, 2]);
    for release in RELEASES {
        let source = write(&built, release).0;
        let untouched = write(&read(&source), release).0;
        let mut m = read(&source);
        let held = face_list(&m, ROOT, SQUARE[0]).to_vec();
        let id = face_at(&m, ROOT, SQUARE[0]);
        m.face_mut(id).unwrap().set_textures(held).unwrap();
        let held = edge_list(&m, ROOT, A).to_vec();
        let id = edge_at(&m, ROOT, A);
        m.edge_mut(id).unwrap().set_textures(held).unwrap();
        assert!(write(&m, release).0 == untouched, "{release:?}");
    }

    let mut m = two_edges();
    let mut t = placement(1);
    t.front[1] = -0.0;
    let id = edge_at(&m, ROOT, A);
    m.edge_mut(id)
        .unwrap()
        .set_textures(vec![t.clone()])
        .unwrap();
    assert_list(edge_list(&m, ROOT, A), &[t], "-0.0 is stored");
}

/// The placement `t` seen from the other side, as `reverse` turns one.
fn turned(t: &FaceTexture) -> FaceTexture {
    let mut t = t.clone();
    for matrix in [&mut t.front, &mut t.back] {
        for k in [0, 3, 6] {
            matrix[k] = -matrix[k];
        }
    }
    for pin in t.front_pins.iter_mut().chain(&mut t.back_pins) {
        pin[2] = -pin[2];
    }
    std::mem::swap(&mut t.front, &mut t.back);
    std::mem::swap(&mut t.front_extra, &mut t.back_extra);
    std::mem::swap(&mut t.front_pins, &mut t.back_pins);
    t.flags.swap(0, 1);
    t
}

#[test]
fn reverse_swaps_the_sides_of_every_placement_and_twice_gives_the_list() {
    for textured in [false, true] {
        let mut m = two_faces();
        set_face(&mut m, ROOT, SQUARE[0], &[1, 2, 3]);
        if textured {
            paint(&mut m, SQUARE[0]);
        }
        let id = face_at(&m, ROOT, SQUARE[0]);
        m.face_mut(id).unwrap().reverse().unwrap();
        let want: Vec<FaceTexture> = list(&[1, 2, 3]).iter().map(turned).collect();
        assert_list(m.face(id).unwrap().textures(), &want, "reversed once");
        m.face_mut(id).unwrap().reverse().unwrap();
        assert_list(m.face(id).unwrap().textures(), &list(&[1, 2, 3]), "twice");
    }
}

#[test]
fn reverse_adds_one_identity_placement_to_a_textured_face_alone() {
    let mut m = Model::new();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    m.add_face(ROOT, &OTHER_SQUARE, &[]).unwrap();
    paint(&mut m, SQUARE[0]);
    for corner in [SQUARE[0], OTHER_SQUARE[1]] {
        let id = face_at(&m, ROOT, corner);
        m.face_mut(id).unwrap().reverse().unwrap();
    }
    assert_list(
        face_list(&m, ROOT, SQUARE[0]),
        &[turned(&FaceTexture::identity())],
        "textured",
    );
    assert!(face_list(&m, ROOT, OTHER_SQUARE[1]).is_empty());
}

// ------------------------------------------------- reading and writing

#[test]
fn face_lists_keep_length_order_and_bits_in_both_containers() {
    let mut m = two_faces();
    paint(&mut m, SQUARE[0]);
    set_face(&mut m, ROOT, SQUARE[0], &[5, 1, 4, 2]);
    through_files(&m, |back, what| {
        assert_list(face_list(back, ROOT, SQUARE[0]), &list(&[5, 1, 4, 2]), what);
        assert_list(face_list(back, ROOT, OTHER_SQUARE[1]), &list(&[3, 4]), what);
    });
}

/// An edge needs no dictionary and no material to keep its list.
#[test]
fn edge_lists_keep_length_order_and_bits_in_both_containers() {
    let m = two_edges();
    through_files(&m, |back, what| {
        assert_a_and_b(back, what);
        assert!(edge_list(back, ROOT, C).is_empty(), "{what}");
    });
}

fn dictionary(name: &str) -> Vec<Dictionary> {
    let mut d = Dictionary::new(name);
    d.entries
        .push(("key".into(), skpwright::Value::Text("value".into())));
    vec![d]
}

#[test]
fn placements_stand_beside_dictionaries() {
    let mut m = two_edges();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    set_face(&mut m, ROOT, SQUARE[0], &[7, 8]);
    let edge = edge_at(&m, ROOT, A);
    let face = face_at(&m, ROOT, SQUARE[0]);
    for owner in [OwnerId::from(edge), OwnerId::from(face)] {
        m.set_attributes(owner, dictionary("probe")).unwrap();
    }
    through_files(&m, |back, what| {
        assert_a_and_b(back, what);
        assert_list(face_list(back, ROOT, SQUARE[0]), &list(&[7, 8]), what);
        let edge = OwnerId::from(edge_at(back, ROOT, A));
        let face = OwnerId::from(face_at(back, ROOT, SQUARE[0]));
        for owner in [edge, face] {
            let held = back.attributes(owner);
            assert!(held.iter().any(|d| d.name == "probe"), "{what}: {held:?}");
        }
    });

    for owner in [OwnerId::from(edge), OwnerId::from(face)] {
        m.set_attributes(owner, Vec::new()).unwrap();
    }
    assert_a_and_b(&m, "emptied");
    through_files(&m, |back, what| {
        assert_a_and_b(back, what);
        assert_list(face_list(back, ROOT, SQUARE[0]), &list(&[7, 8]), what);
    });
}

/// A list read from one container is written to the other.
#[test]
fn placements_cross_containers() {
    let mut m = two_edges();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    set_face(&mut m, ROOT, SQUARE[0], &[5, 4]);
    for (from, to) in [
        (Release::R2017, Release::LATEST),
        (Release::LATEST, Release::R2017),
    ] {
        let back = read(&write(&read(&write(&m, from).0), to).0);
        assert_a_and_b(&back, &format!("{from:?} to {to:?}"));
        assert_list(face_list(&back, ROOT, SQUARE[0]), &list(&[5, 4]), "face");
    }
}

/// In a stream file each placement is one record, in list order.
#[test]
fn a_stream_file_holds_one_record_per_placement_in_list_order() {
    let mut m = Model::new();
    m.add_edge(ROOT, A[0], A[1]).unwrap();
    set_edge(&mut m, ROOT, A, &[6, 2, 4]);
    let all = leaves(&write(&m, Release::R2017).0).unwrap();
    let order: Vec<f64> = all
        .iter()
        .filter(|l| l.path == "Ftc17.k[6]")
        .map(|l| match l.value {
            LeafValue::Float(x) => x,
            ref other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(order, [6.0, 2.0, 4.0]);
}

#[test]
fn a_release_without_attributes_counts_placements_on_faces_and_edges() {
    let mut m = two_edges();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    set_face(&mut m, ROOT, SQUARE[0], &[7, 8, 9]);
    let (bytes, notes) = write(&m, Release::R3);
    let kind = NoteKind::ReleaseLacks(Capability::TexturePosition);
    let found: Vec<&Note> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert_eq!(found.len(), 1, "{notes:?}");
    // One on A, two on B, three on the face.
    assert_eq!(found[0].count(), Some(6), "{}", found[0]);
    let text = found[0].to_string();
    assert!(text.contains("texture placements are not stored"), "{text}");
    assert!(!text.contains("faces are written without theirs"), "{text}");
    let back = read(&bytes);
    assert!(edge_list(&back, ROOT, B).is_empty());
    assert!(face_list(&back, ROOT, SQUARE[0]).is_empty());
}

// --------------------------------------------- the rows: edges rearranged

#[test]
fn editing_one_edge_keeps_the_list_of_another() {
    let mut m = two_edges();
    set_edge(&mut m, ROOT, A, &[9, 8]);
    assert_list(edge_list(&m, ROOT, A), &list(&[9, 8]), "A");
    assert_list(edge_list(&m, ROOT, B), &list(&[2, 3]), "B");
    through_files(&m, |back, what| {
        assert_list(edge_list(back, ROOT, B), &list(&[2, 3]), what)
    });
}

#[test]
fn properties_of_an_edge_leave_its_list() {
    let mut m = two_edges();
    let layer = m.add_layer("L").unwrap();
    let material = m
        .add_material("Paint", skpwright::Color::new(1, 2, 3, 255))
        .unwrap();
    let id = edge_at(&m, ROOT, A);
    let mut edge = m.edge_mut(id).unwrap();
    edge.set_soft(true).unwrap();
    edge.set_smooth(true).unwrap();
    edge.set_hidden(true).unwrap();
    edge.set_layer(layer).unwrap();
    edge.set_material(Some(material)).unwrap();
    assert_a_and_b(&m, "edited");
    m.remove_material(material).unwrap();
    assert_a_and_b(&m, "the material removed");
    through_files(&m, assert_a_and_b);
}

#[test]
fn moving_a_vertex_leaves_the_lists() {
    let mut m = two_edges();
    let id = edge_at(&m, ROOT, A);
    let v = m.edge(id).unwrap().ends()[0];
    let was = m.point(v).unwrap();
    m.set_point(v, [was[0] - 1.0, was[1], was[2]]).unwrap();
    assert_list(m.edge(id).unwrap().textures(), &list(&[1]), "A");
    assert_list(edge_list(&m, ROOT, B), &list(&[2, 3]), "B");
}

#[test]
fn adding_an_edge_leaves_the_lists() {
    let mut m = two_edges();
    m.add_edge(ROOT, p(0.0, 70.0), p(10.0, 70.0)).unwrap();
    assert_a_and_b(&m, "added");
    through_files(&m, assert_a_and_b);
}

#[test]
fn removing_an_edge_moves_the_lists_with_their_edges() {
    for gone in [C, A] {
        let mut m = two_edges();
        let id = edge_at(&m, ROOT, gone);
        m.remove_edge(id).unwrap();
        if gone == C {
            assert_a_and_b(&m, "the first edge removed");
            through_files(&m, assert_a_and_b);
        } else {
            assert_list(edge_list(&m, ROOT, B), &list(&[2, 3]), "B");
            assert!(edge_list(&m, ROOT, C).is_empty(), "C has none");
            through_files(&m, |back, what| {
                assert_list(edge_list(back, ROOT, B), &list(&[2, 3]), what);
                assert!(edge_list(back, ROOT, C).is_empty(), "{what}");
            });
        }
    }
}

#[test]
fn retaining_edges_moves_the_lists_with_their_edges() {
    let mut m = two_edges();
    let gone = [edge_at(&m, ROOT, C), edge_at(&m, ROOT, A)];
    m.retain_edges(ROOT, |e| !gone.contains(&e)).unwrap();
    assert_list(edge_list(&m, ROOT, B), &list(&[2, 3]), "B");
    m.add_edge(ROOT, A[0], A[1]).unwrap();
    assert!(edge_list(&m, ROOT, A).is_empty(), "a new edge has none");
    through_files(&m, |back, what| {
        assert_list(edge_list(back, ROOT, B), &list(&[2, 3]), what)
    });
}

#[test]
fn removing_faces_keeps_the_edge_lists_and_the_other_faces_list() {
    let mut m = two_edges();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    m.add_face(ROOT, &OTHER_SQUARE, &[]).unwrap();
    set_face(&mut m, ROOT, SQUARE[0], &[1, 2]);
    set_face(&mut m, ROOT, OTHER_SQUARE[1], &[3, 4]);
    let side = [SQUARE[0], SQUARE[1]];
    set_edge(&mut m, ROOT, side, &[5]);
    let gone = face_at(&m, ROOT, SQUARE[0]);
    let mut retained = m.clone();
    m.remove_face(gone).unwrap();
    retained.retain_faces(ROOT, |f| f != gone).unwrap();
    for m in [m, retained] {
        assert_a_and_b(&m, "edges");
        assert_list(edge_list(&m, ROOT, side), &list(&[5]), "a side");
        assert_list(
            face_list(&m, ROOT, OTHER_SQUARE[1]),
            &list(&[3, 4]),
            "the other face",
        );
    }
}

/// The edges are given out of the order of their chain, so the curve puts
/// them into it.
#[test]
fn a_curve_reorders_edges_with_their_lists() {
    let q = [p(0.0, 0.0), p(1.0, 0.0), p(2.0, 1.0), p(3.0, 3.0)];
    let chain = [[q[2], q[3]], [q[0], q[1]], [q[1], q[2]]];
    let mut m = Model::new();
    for [a, b] in chain {
        m.add_edge(ROOT, a, b).unwrap();
    }
    m.add_edge(ROOT, A[0], A[1]).unwrap();
    set_edge(&mut m, ROOT, chain[0], &[1]);
    set_edge(&mut m, ROOT, chain[1], &[2, 3]);
    set_edge(&mut m, ROOT, A, &[4]);
    let ids: Vec<EdgeId> = chain.iter().map(|&e| edge_at(&m, ROOT, e)).collect();
    let before: Vec<EdgeId> = m.edges(ROOT).collect();
    m.add_curve(ROOT, &ids, None).unwrap();
    let check = |m: &Model, what: &str| {
        assert_list(edge_list(m, ROOT, chain[0]), &list(&[1]), what);
        assert_list(edge_list(m, ROOT, chain[1]), &list(&[2, 3]), what);
        assert!(edge_list(m, ROOT, chain[2]).is_empty(), "{what}");
        assert_list(edge_list(m, ROOT, A), &list(&[4]), what);
    };
    // The premise: the edges did change places.
    let points: Vec<P> = m
        .edges(ROOT)
        .map(|e| m.point(m.edge(e).unwrap().ends()[0]).unwrap())
        .collect();
    assert_eq!(before.len(), 4);
    assert!(!close(points[0], q[2]), "no edge moved: {points:?}");
    check(&m, "curved");
    through_files(&m, check);
}

/// Lists on two edges of the root and of two definitions.
fn placed() -> (Model, DefinitionId, DefinitionId) {
    let mut m = two_edges();
    let empty = m
        .add_definition("Empty", DefinitionKind::Component)
        .unwrap();
    let kept = m.add_definition("Kept", DefinitionKind::Component).unwrap();
    for [a, b] in [A, B] {
        m.add_edge(Entities::Definition(kept), a, b).unwrap();
    }
    set_edge(&mut m, Entities::Definition(kept), A, &[4]);
    set_edge(&mut m, Entities::Definition(kept), B, &[5, 6]);
    (m, empty, kept)
}

fn definition(m: &Model, name: &str) -> Entities {
    let id = m
        .definitions()
        .find(|&d| m.definition(d).unwrap().name() == name)
        .unwrap_or_else(|| panic!("no definition {name}"));
    Entities::Definition(id)
}

fn assert_placed(m: &Model, what: &str) {
    assert_a_and_b(m, what);
    let kept = definition(m, "Kept");
    assert_list(edge_list(m, kept, A), &list(&[4]), what);
    assert_list(edge_list(m, kept, B), &list(&[5, 6]), what);
}

#[test]
fn each_container_keeps_its_own_edge_lists() {
    let (m, ..) = placed();
    assert_placed(&m, "built");
    through_files(&m, assert_placed);
}

/// Filling a definition that held nothing may move the others' place.
#[test]
fn filling_an_earlier_empty_definition_leaves_the_lists() {
    let (mut m, empty, _) = placed();
    m.add_edge(Entities::Definition(empty), C[0], C[1]).unwrap();
    assert_placed(&m, "filled");
    assert!(edge_list(&m, Entities::Definition(empty), C).is_empty());
    through_files(&m, assert_placed);
}

#[test]
fn removing_a_definition_leaves_the_others_lists() {
    let mut m = two_edges();
    let gone = m.add_definition("Gone", DefinitionKind::Component).unwrap();
    m.add_edge(Entities::Definition(gone), A[0], A[1]).unwrap();
    set_edge(&mut m, Entities::Definition(gone), A, &[7]);
    let kept = m.add_definition("Kept", DefinitionKind::Component).unwrap();
    for [a, b] in [A, B] {
        m.add_edge(Entities::Definition(kept), a, b).unwrap();
    }
    set_edge(&mut m, Entities::Definition(kept), A, &[4]);
    set_edge(&mut m, Entities::Definition(kept), B, &[5, 6]);
    m.remove_definition(gone).unwrap();
    assert_placed(&m, "removed");
    through_files(&m, assert_placed);
}

#[test]
fn removing_unplaced_groups_leaves_the_lists() {
    let mut m = two_edges();
    let group = m.add_definition("Group", DefinitionKind::Group).unwrap();
    m.add_edge(Entities::Definition(group), A[0], A[1]).unwrap();
    set_edge(&mut m, Entities::Definition(group), A, &[7]);
    let kept = m.add_definition("Kept", DefinitionKind::Component).unwrap();
    for [a, b] in [A, B] {
        m.add_edge(Entities::Definition(kept), a, b).unwrap();
    }
    set_edge(&mut m, Entities::Definition(kept), A, &[4]);
    set_edge(&mut m, Entities::Definition(kept), B, &[5, 6]);
    m.remove_unplaced_groups();
    assert_placed(&m, "groups removed");
}

#[test]
fn moving_an_instance_leaves_the_lists() {
    let (mut m, empty, kept) = placed();
    let other = m
        .add_definition("Other", DefinitionKind::Component)
        .unwrap();
    m.add_edge(Entities::Definition(other), C[0], C[1]).unwrap();
    m.add_instance(ROOT, other, Transform::IDENTITY).unwrap();
    for target in [Entities::Definition(empty), Entities::Definition(kept)] {
        let moved = m
            .instances(ROOT)
            .next()
            .expect("an instance left in the root");
        m.move_instance(moved, target).unwrap();
        assert_placed(&m, "moved");
        m.add_instance(ROOT, other, Transform::IDENTITY).unwrap();
    }
    through_files(&m, assert_placed);
}

#[test]
fn clearing_a_container_takes_its_lists_and_no_others() {
    let (mut m, _, kept) = placed();
    m.clear(ROOT).unwrap();
    let kept = Entities::Definition(kept);
    assert_list(edge_list(&m, kept, A), &list(&[4]), "Kept A");
    assert_list(edge_list(&m, kept, B), &list(&[5, 6]), "Kept B");
    for [a, b] in [C, A, B] {
        m.add_edge(ROOT, a, b).unwrap();
    }
    for ends in [C, A, B] {
        assert!(edge_list(&m, ROOT, ends).is_empty(), "a new edge has none");
    }
    through_files(&m, |back, what| {
        assert!(edge_list(back, ROOT, A).is_empty(), "{what}");
        let kept = definition(back, "Kept");
        assert_list(edge_list(back, kept, B), &list(&[5, 6]), what);
    });
}

/// Nothing splits a face: an edge along the diagonal of a textured face
/// leaves one face with its placements, and the face drawn over one half
/// has none.
#[test]
fn an_edge_along_a_diagonal_leaves_one_face_with_its_placements() {
    let mut m = Model::new();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    paint(&mut m, SQUARE[0]);
    set_face(&mut m, ROOT, SQUARE[0], &[1, 2]);
    m.add_edge(ROOT, SQUARE[0], SQUARE[2]).unwrap();
    assert_eq!(m.faces(ROOT).count(), 1);
    assert_list(face_list(&m, ROOT, SQUARE[0]), &list(&[1, 2]), "diagonal");
    let half = m
        .add_face(ROOT, &[SQUARE[0], SQUARE[1], SQUARE[2]], &[])
        .unwrap();
    assert!(m.face(half).unwrap().textures().is_empty());
    assert_eq!(m.faces(ROOT).count(), 2);
    let first = m.faces(ROOT).next().unwrap();
    assert_list(m.face(first).unwrap().textures(), &list(&[1, 2]), "old");
}

// ------------------------------------------------------------- validate

fn spoils() -> [fn(&mut FaceTexture); 5] {
    [
        |t| t.front[0] = f64::NAN,
        |t| t.back[4] = f64::INFINITY,
        |t| t.front_extra[1] = f64::NAN,
        |t| t.back_extra[2] = f64::NEG_INFINITY,
        |t| t.back_pins.push([0.0, f64::NAN, 0.0, 0.0]),
    ]
}

fn non_finite(m: &Model) -> Vec<Subject> {
    m.validate()
        .into_iter()
        .filter(|f| f.kind == FindingKind::NonFiniteValue)
        .map(|f| f.subject)
        .collect()
}

#[test]
fn a_value_that_is_not_finite_in_any_face_placement_is_found() {
    for (i, spoil) in spoils().into_iter().enumerate() {
        for at in 0..3 {
            let mut m = two_faces();
            let id = face_at(&m, ROOT, SQUARE[0]);
            let mut t = list(&[2, 4, 6]);
            spoil(&mut t[at]);
            m.face_mut(id).unwrap().set_textures(t).unwrap();
            assert_eq!(
                non_finite(&m),
                [Subject::Owner(OwnerId::from(id))],
                "break {i} in placement {at}"
            );
        }
    }
}

#[test]
fn a_value_that_is_not_finite_in_any_edge_placement_is_found() {
    for (i, spoil) in spoils().into_iter().enumerate() {
        for at in 0..3 {
            let mut m = two_edges();
            let id = edge_at(&m, ROOT, B);
            let mut t = list(&[2, 4, 6]);
            spoil(&mut t[at]);
            m.edge_mut(id).unwrap().set_textures(t).unwrap();
            assert_eq!(
                non_finite(&m),
                [Subject::Owner(OwnerId::from(id))],
                "break {i} in placement {at}"
            );
        }
    }
}

#[test]
fn finite_lists_give_no_finding() {
    let mut m = two_edges();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    set_face(&mut m, ROOT, SQUARE[0], &[1, 2]);
    assert!(non_finite(&m).is_empty());
}

// ------------------------------------------------- the comparison of two

fn differs(a: &[u8], b: &[u8]) -> bool {
    let (x, y) = (RawModel::parse(a).unwrap(), RawModel::parse(b).unwrap());
    common::SAME_GUID_ALLOWED.store(true, Relaxed);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        common::compare_models(&x, &y, "placements", false, [Vec::new(), Vec::new()])
    }))
    .is_err()
}

/// An edit and its name.
type Case<'a> = (&'a str, &'a dyn Fn(&mut Model));

/// `compare_models` sees every placement, of a face and of an edge.
#[test]
fn a_difference_in_any_placement_is_a_difference() {
    let mut built = two_edges();
    built.add_face(ROOT, &SQUARE, &[]).unwrap();
    set_face(&mut built, ROOT, SQUARE[0], &[1, 2]);
    for release in [Release::R2017, Release::LATEST] {
        let source = write(&built, release).0;
        let edited = |edit: &dyn Fn(&mut Model)| {
            let mut m = read(&source);
            edit(&mut m);
            write(&m, release).0
        };
        let same = edited(&|_| {});
        assert!(!differs(&source, &same), "{release:?}: the control");
        let cases: [Case; 5] = [
            ("the second of a face", &|m| {
                set_face(m, ROOT, SQUARE[0], &[1, 9])
            }),
            ("one fewer on a face", &|m| {
                set_face(m, ROOT, SQUARE[0], &[1])
            }),
            ("the second of an edge", &|m| set_edge(m, ROOT, B, &[2, 9])),
            ("the list of an edge gone", &|m| set_edge(m, ROOT, A, &[])),
            ("an edge's list reordered", &|m| {
                set_edge(m, ROOT, B, &[3, 2])
            }),
        ];
        for (what, edit) in cases {
            assert!(differs(&source, &edited(edit)), "{release:?}: {what}");
        }
    }
}

// ------------------------------------------------ the rebuild harness

/// Every list of a model, by the points of its holder.
fn all_lists(m: &Model) -> BTreeMap<String, Vec<Vec<u64>>> {
    let mut out = BTreeMap::new();
    for f in m.faces(ROOT) {
        let face = m.face(f).unwrap();
        let mut points: Vec<String> = face.outer().points().map(|q| format!("{q:?}")).collect();
        points.sort();
        out.insert(format!("face {points:?}"), bits(face.textures()));
    }
    for e in m.edges(ROOT) {
        let edge = m.edge(e).unwrap();
        let mut points = edge.ends().map(|v| format!("{:?}", m.point(v).unwrap()));
        points.sort();
        out.insert(format!("edge {points:?}"), bits(edge.textures()));
    }
    out
}

#[test]
fn the_rebuild_through_the_api_carries_every_placement() {
    let mut m = two_edges();
    m.add_face(ROOT, &SQUARE, &[]).unwrap();
    m.add_face(ROOT, &OTHER_SQUARE, &[]).unwrap();
    set_face(&mut m, ROOT, SQUARE[0], &[1, 2]);
    set_face(&mut m, ROOT, OTHER_SQUARE[1], &[3]);
    set_edge(&mut m, ROOT, [SQUARE[0], SQUARE[1]], &[4, 5]);
    for release in [Release::R2017, Release::LATEST] {
        let source = read(&write(&m, release).0);
        let (rebuilt, trips) = rebuild::rebuild_reporting(&source);
        assert!(trips.is_empty(), "{release:?}: a call was refused");
        assert_eq!(all_lists(&rebuilt), all_lists(&source), "{release:?}");
    }
}
