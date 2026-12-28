//! The edge uses kept for a loop stay with that loop: whatever else of its
//! face changes, whichever other faces or loops go, and when ids are given
//! anew. They are given to no other loop.
//!
//! Each file is a 2021+ file of an emptied corpus file with the second and
//! third uses of some loops traded, so that those loops do not close.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::raw::{GeometryRun, MeshFace, RawModel};
use skpwright::unstable::{ArchiveDocument, Body, Record};
use skpwright::{
    CarriedFamily, Diagnostic, Dictionary, Entities, FaceId, FindingKind, Model, Note, NoteKind,
    Release, WriteEnv, WriteOptions,
};

const BASE: &str = "2017/blank-template-box.skp";
/// A material with an image in a slot.
const PBR: &str = "2027/g-pbr-full.skp";
const ROOT: Entities = Entities::Root;
const RELEASES: [Release; 3] = [Release::R2021, Release::R2027, Release::R2017];

type P = [f64; 3];

const fn square(x: f64, y: f64, side: f64) -> [P; 4] {
    [
        [x, y, 0.0],
        [x + side, y, 0.0],
        [x + side, y + side, 0.0],
        [x, y + side, 0.0],
    ]
}

const OUTER: [P; 4] = square(0.0, 0.0, 10.0);
const HOLE: [P; 4] = square(1.0, 1.0, 3.0);
const SECOND_HOLE: [P; 4] = square(6.0, 6.0, 3.0);

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0));
    let written = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (written.bytes, written.notes)
}

fn model(bytes: &[u8]) -> Model {
    let m = Model::parse(bytes).expect("parse");
    // Every stream file read whole says so with these two.
    let whole =
        |d: &&Diagnostic| matches!(d, Diagnostic::WholeFile | Diagnostic::ContinuousWalk { .. });
    let odd: Vec<_> = m.diagnostics().iter().filter(|d| !whole(d)).collect();
    assert!(odd.is_empty(), "{odd:?}");
    m
}

fn root(m: &mut RawModel) -> &mut GeometryRun {
    let own = |g: &&mut GeometryRun| g.def_index.is_none();
    m.geometry.iter_mut().rev().find(own).expect("the root run")
}

/// The model of `m` after `change` of its raw form.
fn changed(m: Model, change: impl FnOnce(&mut RawModel)) -> Model {
    let mut raw = m.into_raw();
    change(&mut raw);
    Model::from_raw(raw)
}

/// A model of faces, each an outer loop and its holes.
fn drawn(faces: &[(&[P], &[&[P]])]) -> Model {
    let mut m = model(&corpus_bytes(BASE));
    m.clear(ROOT).unwrap();
    m.remove_unplaced_groups();
    for (outer, holes) in faces {
        m.add_face(ROOT, outer, holes).unwrap();
    }
    m
}

const FACE: u16 = 0x0DAC;
const LOOP: u16 = 0x1194;
const EDGE_USE: u16 = 0x0FA0;
const USE_EDGE: u16 = 0x0FA1;
const USE_FORWARD: u16 = 0x0FA2;

fn records<'a>(r: &'a mut Record, tag: u16, found: &mut Vec<&'a mut Record>) {
    if r.tag == tag {
        found.push(r);
    } else if let Some(kids) = r.children_mut() {
        for k in kids.iter_mut() {
            records(k, tag, found);
        }
    }
}

/// The 2027 file of `m` with the second and third uses of the loops at
/// `open`, counted over the file, traded.
fn traded(m: &Model, open: &[usize]) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(&write(m, Release::R2027).0).unwrap();
    let mut tree = doc.tree().unwrap();
    let mut loops = Vec::new();
    records(&mut tree, LOOP, &mut loops);
    for (k, l) in loops.into_iter().enumerate() {
        if open.contains(&k) {
            let mut uses = Vec::new();
            records(l, EDGE_USE, &mut uses);
            let (a, b) = uses.split_at_mut(2);
            std::mem::swap(&mut *a[1], &mut *b[0]);
        }
    }
    doc.set_tree(&tree);
    doc.write().unwrap()
}

/// The edge and the direction byte of each use of each loop of a 2021+ file.
fn uses(bytes: &[u8]) -> Vec<Vec<(u64, u64)>> {
    let number = |r: Option<&Record>| match r.map(|r| &r.body) {
        Some(Body::Leaf(b)) => b.iter().rev().fold(0, |n, &x| n << 8 | u64::from(x)),
        _ => 0,
    };
    let mut tree = ArchiveDocument::open(bytes).unwrap().tree().unwrap();
    let mut loops = Vec::new();
    records(&mut tree, LOOP, &mut loops);
    (loops.into_iter())
        .map(|l| {
            let mut uses = Vec::new();
            records(l, EDGE_USE, &mut uses);
            (uses.iter())
                .map(|u| (number(u.get(USE_EDGE)), number(u.get(USE_FORWARD))))
                .collect()
        })
        .collect()
}

/// The uses of the loops of the file of `m` of `release`, as a 2021+ file
/// holds them, and how many undecoded fields its notes count.
fn written(m: &Model, release: Release) -> (Vec<Vec<(u64, u64)>>, usize) {
    let (bytes, notes) = write(m, release);
    let lost = undecoded(&notes);
    if release != Release::R2017 {
        model(&bytes);
        return (uses(&bytes), lost);
    }
    let (archive, notes) = write(&model(&bytes), Release::R2027);
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
    (uses(&archive), lost)
}

fn undecoded(notes: &[Note]) -> usize {
    let family = NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField);
    let of = notes.iter().filter(|n| n.kind() == family);
    of.map(|n| n.count().unwrap_or(0)).sum()
}

fn open_loops(m: &Model) -> usize {
    let found = m.validate();
    assert!(found.iter().all(|f| f.kind != FindingKind::Unwritable));
    let open = found.iter().filter(|f| f.kind == FindingKind::OpenLoop);
    open.count()
}

fn move_vertex(m: &mut Model, at: P, to: P) {
    let near = |q: P| (0..3).all(|i| (q[i] - at[i]).abs() < 1e-6);
    let v = m.vertices(ROOT).find(|&v| near(m.point(v).unwrap()));
    m.set_point(v.expect("the vertex"), to).unwrap();
}

fn faces(m: &Model) -> Vec<FaceId> {
    m.faces(ROOT).collect()
}

/// The loop that closes is edited; the one that does not keeps its uses.
#[test]
fn an_edit_of_the_other_loop_of_a_face_keeps_an_open_loop() {
    let source = drawn(&[(&OUTER, &[&HOLE])]);
    let outer = (OUTER[2], [12.0, 12.0, 0.0]);
    let hole = (HOLE[0], [1.5, 1.5, 0.0]);
    for (open, (at, to)) in [(0, hole), (1, outer)] {
        let file = traded(&source, &[open]);
        let held = uses(&file);
        let mut m = model(&file);
        move_vertex(&mut m, at, to);
        assert_eq!(open_loops(&m), 1);
        for release in RELEASES {
            let got = written(&m, release);
            assert_eq!(got, (held.clone(), 0), "loop {open}, {release:?}");
        }
    }
}

/// The same from a stream file.
#[test]
fn an_edit_of_the_other_loop_keeps_an_open_loop_of_a_stream_file() {
    let file = traded(&drawn(&[(&OUTER, &[&HOLE])]), &[1]);
    let held = uses(&file);
    let mut m = model(&write(&model(&file), Release::R2017).0);
    move_vertex(&mut m, OUTER[2], [12.0, 12.0, 0.0]);
    for release in RELEASES {
        assert_eq!(written(&m, release), (held.clone(), 0), "{release:?}");
    }
}

/// A face with two loops that do not close, one of them edited, is left out
/// whole and noted once.
#[test]
fn one_edited_loop_of_two_open_ones_leaves_the_face_out() {
    let file = traded(&drawn(&[(&OUTER, &[&HOLE])]), &[0, 1]);
    let mut m = model(&file);
    move_vertex(&mut m, HOLE[0], [1.5, 1.5, 0.0]);
    assert_eq!(open_loops(&m), 2);
    for release in RELEASES {
        assert_eq!(written(&m, release), (vec![], 1), "{release:?}");
    }
}

/// Reversing a face changes its open loop, so the face is left out and noted.
#[test]
fn reversing_a_face_with_an_open_loop_leaves_the_face_out() {
    let file = traded(&drawn(&[(&OUTER, &[])]), &[0]);
    let mut m = model(&file);
    let face = faces(&m)[0];
    m.face_mut(face).unwrap().reverse().unwrap();
    assert_eq!(faces(&m).len(), 1);
    for release in RELEASES {
        assert_eq!(written(&m, release), (vec![], 1), "{release:?}");
    }
}

/// A hole before the open one is taken out: the open one is at another place
/// in its face. The open one itself is taken out: the hole that takes its
/// place is written from its own vertices.
#[test]
fn uses_stay_with_their_hole_when_another_goes() {
    let source = drawn(&[(&OUTER, &[&HOLE, &SECOND_HOLE])]);
    for (open, gone) in [(2, 0), (1, 1), (1, 0), (2, 1)] {
        let file = traded(&source, &[open]);
        let mut held = uses(&file);
        held.remove(gone + 1);
        let kept = open != gone + 1;
        let m = changed(model(&file), |raw| {
            root(raw).mesh.faces[0].holes.remove(gone);
        });
        assert_eq!(open_loops(&m), usize::from(kept));
        for release in RELEASES {
            let got = written(&m, release);
            let want = (held.clone(), usize::from(!kept));
            assert_eq!(got, want, "loop {open} without {gone}, {release:?}");
        }
    }
}

/// The 2027 file of `source` with its second face given the id of its first,
/// and the uses of the face at `odd` changed by `change`.
fn twins(source: &Model, odd: usize, change: impl Fn(&mut Record)) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(&write(source, Release::R2027).0).unwrap();
    let mut tree = doc.tree().unwrap();
    let mut found = Vec::new();
    records(&mut tree, FACE, &mut found);
    assert_eq!(found.len(), 2);
    let path = [0x07D0, 0x05DC, 0x05DE];
    let id = found[0].path(&path).unwrap().clone();
    *found[1].path_mut(&path).unwrap() = id;
    let mut loops = Vec::new();
    records(found.swap_remove(odd), LOOP, &mut loops);
    change(loops.swap_remove(0));
    doc.set_tree(&tree);
    doc.write().unwrap()
}

/// Two faces of one id on the same edges, one with uses that are not those of
/// its vertices: when either is removed the other is written as it was, also
/// where the two are of one ring.
#[test]
fn a_face_does_not_take_the_uses_of_one_equal_to_it() {
    let source = changed(drawn(&[(&OUTER, &[])]), |raw| {
        let faces = &mut root(raw).mesh.faces;
        let twin = faces[0].clone();
        faces.push(twin);
    });
    let trade = |l: &mut Record| {
        let mut uses = Vec::new();
        records(l, EDGE_USE, &mut uses);
        let (a, b) = uses.split_at_mut(2);
        std::mem::swap(&mut *a[1], &mut *b[0]);
    };
    let turn = |l: &mut Record| {
        let mut uses = Vec::new();
        records(l, EDGE_USE, &mut uses);
        let way = uses[1].get(USE_FORWARD).and_then(Record::uint).unwrap_or(0);
        uses[1].set(Record::u8(USE_FORWARD, 1 - way as u8));
    };
    for (odd, open) in [(0, true), (1, true), (0, false), (1, false)] {
        let file = match open {
            true => twins(&source, odd, trade),
            false => twins(&source, odd, turn),
        };
        let held = uses(&file);
        assert_ne!(held[0], held[1], "premise");
        let whole = model(&file);
        let ids = faces(&whole);
        let ring = |n: usize| -> Vec<P> {
            let face = whole.face(ids[n]).unwrap();
            face.outer().points().collect()
        };
        assert_eq!(ring(0) == ring(1), !open, "premise");
        let id = |n: usize| whole.face(ids[n]).unwrap().persistent_id();
        assert_eq!(id(0), id(1), "premise");
        for release in RELEASES {
            assert_eq!(written(&whole, release).0, held, "{release:?}");
        }
        for gone in [0, 1] {
            let mut m = whole.clone();
            m.remove_face(ids[gone]).unwrap();
            assert_eq!(open_loops(&m), usize::from(open && gone != odd));
            for release in RELEASES {
                let what = format!("{odd} odd, {gone} gone, {release:?}");
                let want = (vec![held[1 - gone].clone()], usize::from(gone == odd));
                assert_eq!(written(&m, release), want, "{what}");
            }
        }
        // One gets an id of its own; each keeps its uses.
        let mut m = whole.clone();
        assert_eq!(m.make_persistent_ids_unique(), 1);
        for release in RELEASES {
            assert_eq!(written(&m, release), (held.clone(), 0), "{release:?}");
        }
    }
}

/// An edge of the loop is removed that its ring does not name: the face
/// stays in the model and is left out of the file. One drawn in its place is
/// another edge.
#[test]
fn a_removed_edge_of_an_open_loop_leaves_the_face_out() {
    let far = square(20.0, 0.0, 5.0);
    let file = traded(&drawn(&[(&OUTER, &[]), (&far, &[])]), &[0]);
    let held = uses(&file);
    for again in [false, true] {
        let mut m = model(&file);
        let ends = |m: &Model, e| m.edge(e).unwrap().ends().map(|v| m.point(v).unwrap());
        // Any edge of the loop whose removal leaves the face.
        let count = m.faces(ROOT).count();
        let own: Vec<_> = (m.edges(ROOT))
            .filter(|&e| ends(&m, e).iter().all(|p| p[0] < 15.0))
            .collect();
        let (mut cut, [a, b]) = (own.into_iter())
            .find_map(|e| {
                let mut cut = m.clone();
                cut.remove_edge(e).unwrap();
                (cut.faces(ROOT).count() == count).then(|| (cut, ends(&m, e)))
            })
            .expect("an edge the ring does not name");
        if again {
            cut.add_edge(ROOT, a, b).unwrap();
        }
        std::mem::swap(&mut m, &mut cut);
        assert_eq!(open_loops(&m), 1);
        for release in RELEASES {
            let got = written(&m, release);
            assert_eq!(got, (vec![held[1].clone()], 1), "{again}, {release:?}");
        }
    }
}

/// The dictionaries and the ids of the faces after one left out stay theirs.
#[test]
fn the_faces_after_one_left_out_keep_what_is_theirs() {
    let far = square(20.0, 0.0, 5.0);
    let mut source = drawn(&[(&OUTER, &[]), (&far, &[])]);
    for (n, id) in faces(&source).into_iter().enumerate() {
        let dictionary = Dictionary::new(format!("face {n}"));
        source.set_attributes(id.into(), vec![dictionary]).unwrap();
    }
    let mut m = model(&traded(&source, &[0]));
    let pid = m.face(faces(&m)[1]).unwrap().persistent_id();
    move_vertex(&mut m, OUTER[0], [-1.0, -1.0, 0.0]);
    for release in RELEASES {
        let (bytes, notes) = write(&m, release);
        assert_eq!(undecoded(&notes), 1, "{release:?}: {notes:?}");
        let back = model(&bytes);
        let left = faces(&back);
        assert_eq!(left.len(), 1, "{release:?}");
        assert_eq!(back.face(left[0]).unwrap().persistent_id(), pid);
        let held = back.attributes(left[0].into());
        let names: Vec<_> = held.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["face 1"], "{release:?}");
    }
    // The model itself still holds the face.
    assert_eq!(m.faces(ROOT).count(), 2);
}

/// A face made of one read, with another id and another loop, was not read.
#[test]
fn a_new_face_made_of_one_read_has_no_uses() {
    let far = square(20.0, 0.0, 5.0);
    let file = traded(&drawn(&[(&OUTER, &[]), (&far, &[])]), &[0]);
    let held = uses(&file);
    let m = changed(model(&file), |raw| {
        let greatest = 1_000_000;
        let faces = &mut root(raw).mesh.faces;
        let made = MeshFace {
            pid: greatest + 1,
            outer: faces[1].outer.clone(),
            ..faces[0].clone()
        };
        faces.push(made);
    });
    assert_eq!(open_loops(&m), 1);
    for release in RELEASES {
        let (got, lost) = written(&m, release);
        assert_eq!(lost, 0, "{release:?}");
        assert_eq!(got[..2], held[..], "{release:?}");
        assert_eq!(got.len(), 3, "{release:?}");
    }
}

/// The 2027 file of `m` with each loop, counted over the file, changed by
/// `change`.
fn with_loops(m: &Model, change: impl Fn(usize, &mut Record)) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(&write(m, Release::R2027).0).unwrap();
    let mut tree = doc.tree().unwrap();
    let mut loops = Vec::new();
    records(&mut tree, LOOP, &mut loops);
    for (k, l) in loops.into_iter().enumerate() {
        change(k, l);
    }
    doc.set_tree(&tree);
    doc.write().unwrap()
}

/// Give the second use of a loop the other direction: the uses still close.
fn turn_second(l: &mut Record) {
    let mut uses = Vec::new();
    records(l, EDGE_USE, &mut uses);
    let way = uses[1].get(USE_FORWARD).and_then(Record::uint).unwrap_or(0);
    uses[1].set(Record::u8(USE_FORWARD, 1 - way as u8));
}

/// Four corners with their two diagonals: whichever way they are joined, an
/// edge joins them. The ring of the traded uses bounds an area.
fn with_diagonals() -> Model {
    let corners = [OUTER[0], OUTER[1], [8.0, 11.0, 0.0], [0.0, 9.0, 0.0]];
    let mut m = drawn(&[(&corners, &[])]);
    m.add_edge(ROOT, corners[0], corners[2]).unwrap();
    m.add_edge(ROOT, corners[1], corners[3]).unwrap();
    assert_eq!((m.faces(ROOT).count(), m.edges(ROOT).count()), (1, 6));
    m
}

/// A loop read open is so still where edges join the vertices of its changed
/// ring: the face is reported and left out, not written closed.
#[test]
fn a_reversed_open_loop_whose_vertices_are_joined_leaves_the_face_out() {
    let file = traded(&with_diagonals(), &[0]);
    let held = uses(&file);
    let whole = model(&file);
    let face = faces(&whole)[0];

    let mut m = whole.clone();
    m.recompute_normal(face).unwrap();
    assert_eq!(open_loops(&m), 1);
    for release in RELEASES {
        assert_eq!(written(&m, release), (held.clone(), 0), "{release:?}");
    }

    let mut m = whole.clone();
    m.face_mut(face).unwrap().reverse().unwrap();
    assert_eq!(open_loops(&m), 1);
    for release in RELEASES {
        assert_eq!(written(&m, release), (vec![], 1), "{release:?}");
    }

    // Another ring altogether, whose sides are edges too.
    let m = changed(whole, |raw| {
        root(raw).mesh.faces[0].outer.rotate_left(1);
    });
    assert_eq!(open_loops(&m), 1);
    for release in RELEASES {
        assert_eq!(written(&m, release), (vec![], 1), "{release:?}");
    }
}

/// The same of a hole, also where another hole of the face is gone.
#[test]
fn a_reversed_open_hole_leaves_the_face_out() {
    let mut source = drawn(&[(&OUTER, &[&HOLE, &SECOND_HOLE])]);
    source.add_edge(ROOT, HOLE[0], HOLE[2]).unwrap();
    source.add_edge(ROOT, HOLE[1], HOLE[3]).unwrap();
    assert_eq!(source.faces(ROOT).count(), 1);
    let file = traded(&source, &[1]);
    for gone in [false, true] {
        let mut m = model(&file);
        let face = faces(&m)[0];
        m.face_mut(face).unwrap().reverse().unwrap();
        let m = changed(m, |raw| {
            if gone {
                root(raw).mesh.faces[0].holes.remove(1);
            }
        });
        assert_eq!(open_loops(&m), 1, "{gone}");
        for release in RELEASES {
            assert_eq!(written(&m, release), (vec![], 1), "{gone}, {release:?}");
        }
    }
}

/// A loop read closed whose vertices code joins by no edge is refused, as one
/// that was not read is; it is not left out as an open one.
#[test]
fn a_closed_loop_broken_by_code_is_refused() {
    let file = with_loops(&drawn(&[(&OUTER, &[&HOLE])]), |_, l| turn_second(l));
    let whole = model(&file);
    assert_eq!(open_loops(&whole), 0, "premise");
    for release in RELEASES {
        assert_eq!(written(&whole, release), (uses(&file), 0), "premise");
    }
    for broken in [0, 1] {
        let m = changed(whole.clone(), |raw| {
            let face = &mut root(raw).mesh.faces[0];
            match broken {
                0 => face.outer.swap(1, 2),
                _ => face.holes[0].swap(1, 2),
            }
        });
        let kinds: Vec<_> = m.validate().iter().map(|f| f.kind).collect();
        assert_eq!(kinds, [FindingKind::Unwritable], "loop {broken}");
        for release in RELEASES {
            let options = WriteOptions::new().release(release);
            let refused = m.to_bytes(&options).expect_err("a broken loop");
            assert!(refused.to_string().contains("has no edge between"));
        }
    }
}

/// A closed loop broken by code is refused also where the open hole of its
/// face is gone.
#[test]
fn a_closed_loop_is_not_taken_for_an_open_one_that_is_gone() {
    let file = traded(&drawn(&[(&OUTER, &[&HOLE, &SECOND_HOLE])]), &[1]);
    let m = changed(model(&file), |raw| {
        let face = &mut root(raw).mesh.faces[0];
        face.holes.remove(0);
        face.holes[0].swap(1, 2);
    });
    let kinds: Vec<_> = m.validate().iter().map(|f| f.kind).collect();
    assert_eq!(kinds, [FindingKind::Unwritable]);
}

/// Of the copies of a face read, each that is left out or written otherwise
/// is noted, though another is whole.
#[test]
fn each_copy_of_a_face_that_loses_its_uses_is_noted() {
    for (open, left) in [(true, 1), (false, 3)] {
        let source = drawn(&[(&OUTER, &[])]);
        let file = with_loops(&source, |_, l| {
            if !open {
                return turn_second(l);
            }
            let mut uses = Vec::new();
            records(l, EDGE_USE, &mut uses);
            let (a, b) = uses.split_at_mut(2);
            std::mem::swap(&mut *a[1], &mut *b[0]);
        });
        let m = changed(model(&file), |raw| {
            let faces = &mut root(raw).mesh.faces;
            for _ in 0..2 {
                let mut copy = faces[0].clone();
                copy.outer.reverse();
                faces.push(copy);
            }
        });
        assert_eq!(open_loops(&m), if open { 3 } else { 0 });
        for release in RELEASES {
            let (loops, lost) = written(&m, release);
            assert_eq!((loops.len(), lost), (left, 2), "{open}, {release:?}");
            assert_eq!(loops[0], uses(&file)[0], "{open}, {release:?}");
        }
    }
}

/// A material is given another name, so that the paths of its slots follow
/// it: a face left out of the same model is no reason to refuse it.
#[test]
fn a_face_is_left_out_of_a_model_whose_slot_paths_follow_a_material() {
    let mut source = model(&corpus_bytes(PBR));
    let ids: Vec<_> = source.definitions().collect();
    source.clear(ROOT).unwrap();
    for id in ids {
        source.remove_definition(id).unwrap();
    }
    source.add_face(ROOT, &OUTER, &[]).unwrap();
    let source = changed(source, |raw| {
        let slots = &mut raw.features.material_pbr[0].1;
        slots.metallic.as_mut().unwrap().path = "materials/PbrFull/tex.png".into();
    });
    let mut m = model(&traded(&source, &[0]));
    let ids: Vec<_> = m.materials().collect();
    for (n, id) in ids.into_iter().enumerate() {
        let name = format!("another {n}");
        m.material_mut(id).unwrap().set_name(&name).unwrap();
    }
    assert_eq!(open_loops(&m), 1);
    let before = write(&m, Release::R2027).1;
    assert_eq!(undecoded(&before), 0, "premise: written with the face");
    let face = faces(&m)[0];
    m.face_mut(face).unwrap().reverse().unwrap();
    assert_eq!(open_loops(&m), 1);
    let (bytes, notes) = write(&m, Release::R2027);
    assert_eq!(undecoded(&notes), 1, "{notes:?}");
    assert_eq!(model(&bytes).faces(ROOT).count(), 0);
}
