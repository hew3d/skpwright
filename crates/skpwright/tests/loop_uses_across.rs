//! The edge uses of a loop, kept edge for edge and direction for direction
//! through a rewrite in either container, whichever container held them.
//!
//! A use is compared as (persistent id of the edge, direction byte). The
//! byte has one sense in both containers; use `k` of a 2021+ file is use
//! `k - 1` of a stream file.
//!
//! Every file is made here from an emptied corpus file: a stream file by
//! patching direction bytes, a 2021+ file by setting the use records.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::unstable::raw::{GeometryRun, RawModel};
use skpwright::unstable::{ArchiveDocument, Body, Record, StreamDocument};
use skpwright::{
    CarriedFamily, Diagnostic, Entities, FindingKind, Model, Note, NoteKind, Release, WriteEnv,
    WriteOptions,
};

const BASE: &str = "2017/blank-template-box.skp";
const ROOT: Entities = Entities::Root;

type P = [f64; 3];

const fn p(x: f64, y: f64) -> P {
    [x, y, 0.0]
}

const SQUARE: [P; 4] = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
const TRIANGLE: [P; 3] = [p(3.0, 3.0), p(3.0, 6.0), p(6.0, 3.0)];
/// Collinear points inside the square.
const PT: P = p(3.0, 5.0);
const QT: P = p(4.0, 5.0);
const RT: P = p(5.0, 5.0);

const LOOP: u16 = 0x1194;
const EDGE_USE: u16 = 0x0FA0;
const USE_EDGE: u16 = 0x0FA1;
const USE_FORWARD: u16 = 0x0FA2;

/// The uses of each loop of the only face, the outer loop first.
type Uses = Vec<Vec<(u64, u8)>>;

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

// ----------------------------------------------------------- the uses read

fn stream_uses(bytes: &[u8]) -> Uses {
    let all = typed(bytes);
    let face = owners(&all, "Face17.loops");
    assert_eq!(face.len(), 1, "one face");
    ids(value(&all, "Face17.loops", face[0]))
        .into_iter()
        .map(|l| {
            ids(value(&all, "Loop17.uses", l))
                .into_iter()
                .map(|u| {
                    let edge = ids(value(&all, "EdgeUse17.edge", u))[0];
                    let pid = ids(value(&all, "Edge17.pre.pid", edge))[0];
                    let way = int(value(&all, "EdgeUse17.dir", u));
                    (u64::from(pid), u8::try_from(way).unwrap())
                })
                .collect()
        })
        .collect()
}

fn records<'a>(r: &'a mut Record, tag: u16, found: &mut Vec<&'a mut Record>) {
    if r.tag == tag {
        found.push(r);
        return;
    }
    if let Some(kids) = r.children_mut() {
        for k in kids.iter_mut() {
            records(k, tag, found);
        }
    }
}

fn number(r: Option<&Record>) -> u64 {
    match r.map(|r| &r.body) {
        Some(Body::Leaf(b)) => b.iter().rev().fold(0, |n, &x| n << 8 | u64::from(x)),
        Some(Body::Kids(_)) => panic!("a leaf"),
        None => 0,
    }
}

fn archive_uses(bytes: &[u8]) -> Uses {
    let mut tree = ArchiveDocument::open(bytes).unwrap().tree().unwrap();
    let mut loops = Vec::new();
    records(&mut tree, LOOP, &mut loops);
    loops
        .into_iter()
        .map(|l| {
            let mut uses = Vec::new();
            records(l, EDGE_USE, &mut uses);
            uses.into_iter()
                .map(|u| {
                    let way = number(u.get(USE_FORWARD));
                    (number(u.get(USE_EDGE)), u8::try_from(way).unwrap())
                })
                .collect()
        })
        .collect()
}

fn uses_of(bytes: &[u8], release: Release) -> Uses {
    if release == Release::R2017 {
        stream_uses(bytes)
    } else {
        archive_uses(bytes)
    }
}

/// The uses of a stream file as a 2021+ file holds them.
fn as_archive(uses: &Uses) -> Uses {
    let mut out = uses.clone();
    out.iter_mut().for_each(|l| l.rotate_right(1));
    out
}

/// The uses of a 2021+ file as a stream file holds them.
fn as_stream(uses: &Uses) -> Uses {
    let mut out = uses.clone();
    out.iter_mut().for_each(|l| l.rotate_left(1));
    out
}

// ------------------------------------------------------------- the checks

fn skipped_faces(m: &Model) -> usize {
    m.diagnostics()
        .iter()
        .filter(|d| matches!(d, Diagnostic::Skipped { class, .. } if class == "face"))
        .count()
}

fn findings(m: &Model, kind: FindingKind) -> usize {
    m.validate().iter().filter(|f| f.kind == kind).count()
}

fn undecoded(notes: &[Note]) -> usize {
    notes
        .iter()
        .filter(|n| n.kind() == NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField))
        .map(|n| n.count().unwrap_or(0))
        .sum()
}

/// The kinds of every finding.
fn kinds(m: &Model) -> Vec<FindingKind> {
    m.validate().iter().map(|f| f.kind).collect()
}

/// The points of each loop of the only face, inches.
fn rings(m: &Model) -> Vec<Vec<P>> {
    let faces: Vec<_> = m.faces(ROOT).collect();
    assert_eq!(faces.len(), 1, "one face: {:?}", m.diagnostics());
    let f = m.face(faces[0]).expect("a face");
    std::iter::once(f.outer())
        .chain(f.holes())
        .map(|l| l.points().collect())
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

fn assert_rings(m: &Model, want: &[Vec<P>], what: &str) {
    let got = rings(m);
    assert_eq!(got.len(), want.len(), "{what}");
    for (g, w) in got.iter().zip(want) {
        assert!(same_ring(g, w), "{what}: {g:?} is not {w:?}");
    }
}

// --------------------------------------------------------- the 2021+ files

/// A 2021+ file of the square with the hole `ring` over the edges `edges`,
/// with the uses the writer derives, and `set` applied to the hole's uses.
/// Returns the file and the rings of the model drawn.
fn archive_file(
    edges: &[(P, P)],
    ring: &[P],
    set: impl FnOnce(&[(u64, u8)]) -> Vec<(u64, u8)>,
) -> (Vec<u8>, Vec<Vec<P>>) {
    let mut raw = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        for &(a, b) in edges {
            m.add_edge(ROOT, a, b).unwrap();
        }
    });
    let run = root(&mut raw);
    let hole = ring.iter().map(|&q| vertex(run, q)).collect();
    run.mesh.faces[0].holes = vec![hole];
    let plain = model(&write_model(&model(&write_raw(&raw)), Release::R2027).0);
    let want = rings(&plain);
    let derived = write_model(&plain, Release::R2027).0;

    let held = archive_uses(&derived)[1].clone();
    let uses = set(&held);
    assert_eq!(uses.len(), held.len());
    let mut doc = ArchiveDocument::open(&derived).unwrap();
    let mut tree = doc.tree().unwrap();
    let mut loops = Vec::new();
    records(&mut tree, LOOP, &mut loops);
    let mut records_of_hole = Vec::new();
    records(loops.swap_remove(1), EDGE_USE, &mut records_of_hole);
    for (u, (edge, way)) in records_of_hole.into_iter().zip(&uses) {
        let width = match u.get(USE_EDGE).map(|r| &r.body) {
            Some(Body::Leaf(b)) => b.len(),
            _ => panic!("an edge"),
        };
        u.set(Record::leaf(USE_EDGE, edge.to_le_bytes()[..width].to_vec()));
        u.set(Record::leaf(USE_FORWARD, vec![*way]));
    }
    doc.set_tree(&tree);
    let file = doc.write().unwrap();
    assert_eq!(archive_uses(&file)[1], uses, "premise: the uses are set");
    (file, want)
}

/// `file` reads whole, and each rewrite of it, in either container and from
/// one to the other, holds its uses with nothing said to be dropped.
fn kept_from_archive(file: &[u8], want: &[Vec<P>], without_area: usize) {
    let held = archive_uses(file);
    let m = model(file);
    assert_eq!(skipped_faces(&m), 0, "{:?}", m.diagnostics());
    assert_rings(&m, want, "as read");
    assert_eq!(findings(&m, FindingKind::FaceWithoutArea), without_area);
    assert_eq!(
        findings(&m, FindingKind::Unwritable),
        0,
        "{:?}",
        m.validate()
    );

    for release in [Release::R2021, Release::R2027, Release::R2017] {
        let checked = WriteOptions::new().release(release).env(env());
        m.to_bytes(&checked)
            .unwrap_or_else(|e| panic!("checked {release:?}: {e}"));
        let (out, notes) = write_model(&m, release);
        let expected = if release == Release::R2017 {
            as_stream(&held)
        } else {
            held.clone()
        };
        assert_eq!(uses_of(&out, release), expected, "{release:?}");
        assert_eq!(undecoded(&notes), 0, "{release:?}: {notes:?}");
        let back = model(&out);
        assert_eq!(skipped_faces(&back), 0, "{release:?}");
        assert_rings(&back, want, "read back");
        assert_eq!(findings(&back, FindingKind::FaceWithoutArea), without_area);
    }

    let stream = write_model(&m, Release::R2017).0;
    let (again, notes) = write_model(&model(&stream), Release::R2027);
    assert_eq!(archive_uses(&again), held, "2021+, stream, 2021+");
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
}

/// One edge used twice, both uses against it or with it.
fn two_use_archive() -> (Vec<u8>, Vec<Vec<P>>) {
    archive_file(&[(PT, QT)], &[PT, QT], |held| {
        vec![(held[0].0, 0), (held[0].0, 0)]
    })
}

/// Two edges each used twice in succession, direction bytes 1, 1, 0, 1 in a
/// stream file.
fn four_use_archive() -> (Vec<u8>, Vec<Vec<P>>) {
    archive_file(&[(PT, QT), (QT, RT)], &[QT, PT, QT, RT], |held| {
        let x = held[0].0;
        let y = held.iter().find(|u| u.0 != x).expect("a second edge").0;
        vec![(y, 1), (x, 1), (x, 1), (y, 0)]
    })
}

/// A triangular hole with one direction byte turned.
fn three_use_archive() -> (Vec<u8>, Vec<Vec<P>>) {
    let [a, b, c] = TRIANGLE;
    archive_file(&[(a, b), (b, c), (c, a)], &TRIANGLE, |held| {
        let mut uses = held.to_vec();
        uses[1].1 ^= 1;
        uses
    })
}

#[test]
fn the_containers_store_the_same_uses_one_apart() {
    let [a, b, c] = TRIANGLE;
    let (file, _) = archive_file(&[(a, b), (b, c), (c, a)], &TRIANGLE, |held| held.to_vec());
    let m = model(&file);
    let stream = stream_uses(&write_model(&m, Release::R2017).0);
    let archive = archive_uses(&write_model(&m, Release::R2027).0);
    assert_eq!(archive, as_archive(&stream));
}

#[test]
fn a_two_use_loop_of_a_2021_file_is_kept() {
    let (file, want) = two_use_archive();
    kept_from_archive(&file, &want, 1);
}

#[test]
fn a_four_use_loop_of_a_2021_file_that_does_not_chain_is_kept() {
    let (file, want) = four_use_archive();
    kept_from_archive(&file, &want, 1);
}

#[test]
fn a_three_use_loop_of_a_2021_file_that_does_not_chain_is_kept() {
    let (file, want) = three_use_archive();
    kept_from_archive(&file, &want, 0);
}

// ------------------------------------------------------- from stream files

/// The square with the hole `ring` over `edges`, each edge running as
/// given, as a 2017 file with `ways` for the hole's direction bytes.
fn stream_file(edges: &[(P, P)], ring: &[P], ways: &[u8]) -> Vec<u8> {
    let mut raw = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        for &(a, b) in edges {
            m.add_edge(ROOT, a, b).unwrap();
        }
    });
    let run = root(&mut raw);
    for &(a, b) in edges {
        let (a, b) = (vertex(run, a), vertex(run, b));
        orient(run, a, b);
    }
    let hole = ring.iter().map(|&q| vertex(run, q)).collect();
    run.mesh.faces[0].holes = vec![hole];
    let mut bytes = write_raw(&raw);
    for (k, &way) in ways.iter().enumerate() {
        let owner = use_owners(&typed(&bytes), 1)[k];
        bytes = with_dir(&bytes, owner, way);
    }
    let held: Vec<u8> = stream_uses(&bytes)[1].iter().map(|u| u.1).collect();
    assert_eq!(held, ways, "premise: the bytes are set");
    bytes
}

fn kept_from_stream(file: &[u8]) {
    let held = stream_uses(file);
    let m = model(file);
    assert_eq!(skipped_faces(&m), 0, "{:?}", m.diagnostics());
    let want = rings(&m);

    let (archive, notes) = write_model(&m, Release::R2027);
    assert_eq!(archive_uses(&archive), as_archive(&held), "stream to 2027");
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
    let read = model(&archive);
    assert_eq!(skipped_faces(&read), 0, "{:?}", read.diagnostics());
    assert_rings(&read, &want, "read from 2027");
    assert_eq!(findings(&read, FindingKind::Unwritable), 0);

    let (stream, notes) = write_model(&read, Release::R2017);
    assert_eq!(stream_uses(&stream), held, "stream to 2027 to stream");
    assert_eq!(undecoded(&notes), 0, "{notes:?}");
}

#[test]
fn a_two_use_loop_of_a_stream_file_is_kept_through_2027() {
    kept_from_stream(&stream_file(&[(PT, QT)], &[PT, QT], &[0, 0]));
}

#[test]
fn a_four_use_loop_of_a_stream_file_is_kept_through_2027() {
    let edges = [(PT, QT), (QT, RT)];
    kept_from_stream(&stream_file(&edges, &[QT, PT, QT, RT], &[1, 1, 0, 1]));
}

// ----------------------------------------------------------- edited loops

/// Move the hole's vertex at `PT` of the model of `file`, then write it in
/// each container: the loop's uses are the derived ones, the note says the
/// held ones were replaced, and the file reads whole.
fn edited_loop_falls_back(file: &[u8]) {
    for release in [Release::R2027, Release::R2017] {
        let mut m = model(file);
        assert_eq!(undecoded(&write_model(&m, release).1), 0, "before the edit");
        let v = m
            .vertices(ROOT)
            .find(|&v| {
                let q = m.point(v).unwrap();
                (0..3).all(|i| (q[i] - PT[i]).abs() < 1e-6)
            })
            .expect("the vertex");
        m.set_point(v, p(3.5, 5.5)).unwrap();
        let (out, notes) = write_model(&m, release);
        assert_eq!(undecoded(&notes), 1, "{release:?}: {notes:?}");
        let back = model(&out);
        assert_eq!(skipped_faces(&back), 0, "{release:?}");
        assert_rings(&back, &rings(&m), "read back");
        // Derived: what a model that carries nothing writes.
        let (again, notes) = write_model(&back, release);
        assert_eq!(uses_of(&again, release), uses_of(&out, release));
        assert_eq!(undecoded(&notes), 0, "{release:?}: {notes:?}");
    }
}

#[test]
fn an_edited_loop_of_a_2021_file_falls_back_with_the_note() {
    edited_loop_falls_back(&two_use_archive().0);
}

#[test]
fn an_edited_loop_of_a_stream_file_falls_back_with_the_note() {
    edited_loop_falls_back(&stream_file(&[(PT, QT)], &[PT, QT], &[0, 0]));
}

// ------------------------------------- a loop wound against its normal

const FACE_PLANE: u16 = 0x0DAD;

/// The square alone, with its stored plane turned to face the other way: the
/// loop runs clockwise about the normal the file holds.
fn wound_against(release: Release) -> Vec<u8> {
    let raw = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
    });
    let bytes = write_raw(&raw);
    if release == Release::R2017 {
        let all = typed(&bytes);
        let face = owners(&all, "Face17.loops")[0];
        let LeafValue::Float(z) = *value(&all, "Face17.plane[2]", face) else {
            panic!("a float");
        };
        let at = position_of(
            &bytes,
            "Face17.plane[2]",
            face,
            |at| {
                at.starts_with(&z.to_le_bytes())
                    .then(|| (-z).to_le_bytes().to_vec())
            },
            &LeafValue::Float(-z),
        );
        let mut out = bytes;
        out[at..at + 8].copy_from_slice(&(-z).to_le_bytes());
        return out;
    }
    let mut doc = ArchiveDocument::open(&write_model(&model(&bytes), release).0).unwrap();
    let mut tree = doc.tree().unwrap();
    let mut planes = Vec::new();
    records(&mut tree, FACE_PLANE, &mut planes);
    let plane = planes.swap_remove(0);
    let Body::Leaf(b) = &mut plane.body else {
        panic!("a leaf");
    };
    b[23] ^= 0x80;
    doc.set_tree(&tree);
    doc.write().unwrap()
}

#[test]
fn a_loop_wound_against_its_normal_is_reported_and_kept_in_both_containers() {
    for from in [Release::R2017, Release::R2027] {
        let file = wound_against(from);
        let held = match from {
            Release::R2017 => stream_uses(&file),
            _ => as_stream(&archive_uses(&file)),
        };
        let m = model(&file);
        assert_eq!(findings(&m, FindingKind::NormalDisagrees), 1, "{from:?}");
        for to in [Release::R2017, Release::R2021, Release::R2027] {
            let (out, notes) = write_model(&m, to);
            let want = match to {
                Release::R2017 => held.clone(),
                _ => as_archive(&held),
            };
            assert_eq!(uses_of(&out, to), want, "{from:?} to {to:?}");
            assert_eq!(undecoded(&notes), 0, "{from:?} to {to:?}: {notes:?}");
            let back = model(&out);
            let found = findings(&back, FindingKind::NormalDisagrees);
            assert_eq!(found, 1, "{from:?} to {to:?}");
            let (again, _) = write_model(&back, from);
            assert_eq!(uses_of(&again, from), uses_of(&file, from), "and back");
        }
    }
}

/// The ring of a face is the loop as stored, from either container and after
/// each conversion, and each file has the same finding.
#[test]
fn a_loop_wound_against_its_normal_is_given_as_stored_from_both_containers() {
    let want = [SQUARE.to_vec()];
    let read = [Release::R2017, Release::R2027].map(|from| {
        let mut m = model(&wound_against(from));
        let first = rings(&m);
        for to in [Release::R2027, Release::R2017, Release::R2027] {
            assert_rings(&m, &want, "as stored");
            assert_eq!(rings(&m), first, "{from:?}: the start is kept too");
            let normal = m.face(m.faces(ROOT).next().unwrap()).unwrap().normal();
            assert_eq!(normal, [0.0, 0.0, -1.0], "{from:?}");
            assert_eq!(findings(&m, FindingKind::NormalDisagrees), 1, "{from:?}");
            m = model(&write_model(&m, to).0);
        }
        (first, kinds(&m))
    });
    assert_eq!(read[0], read[1]);
}

/// A hole that runs counter-clockwise about the normal is given as stored
/// from both containers. No finding names it.
#[test]
fn a_hole_wound_the_wrong_way_is_kept_as_stored() {
    let [a, b, c] = TRIANGLE;
    let (file, mut want) = archive_file(&[(a, b), (b, c), (c, a)], &TRIANGLE, |held| {
        held.iter().rev().map(|&(e, way)| (e, 1 - way)).collect()
    });
    want[1].reverse();
    kept_from_archive(&file, &want, 0);
    for release in [Release::R2017, Release::R2027] {
        let m = model(&write_model(&model(&file), release).0);
        assert_eq!(kinds(&m), [], "{release:?}");
    }
}

#[test]
fn an_edited_loop_wound_against_its_normal_is_turned() {
    for from in [Release::R2017, Release::R2027] {
        let file = wound_against(from);
        let mut m = model(&file);
        let corner = |v: &P| (0..3).all(|i| (v[i] - SQUARE[2][i]).abs() < 1e-6);
        let v = m
            .vertices(ROOT)
            .find(|&v| corner(&m.point(v).unwrap()))
            .expect("the corner");
        m.set_point(v, p(12.0, 12.0)).unwrap();
        for to in [Release::R2017, Release::R2027] {
            let (out, notes) = write_model(&m, to);
            assert_eq!(undecoded(&notes), 1, "{from:?} to {to:?}: {notes:?}");
            let back = model(&out);
            assert_eq!(findings(&back, FindingKind::NormalDisagrees), 0);
        }
    }
}

// --------------------------- uses that share no vertices to chain by

/// A square hole whose second and third uses are traded: the first two edges
/// share no vertex. Both readers keep such a face and give the same ring.
#[test]
fn a_loop_of_a_2021_file_that_cannot_be_chained_is_written_as_stored() {
    let [a, b, c, d] = [p(3.0, 3.0), p(3.0, 6.0), p(6.0, 6.0), p(6.0, 3.0)];
    let edges = [(a, b), (b, c), (c, d), (d, a)];
    let (file, _) = archive_file(&edges, &[a, b, c, d], |held| {
        vec![held[0], held[2], held[1], held[3]]
    });
    let held = archive_uses(&file);
    let m = model(&file);
    assert_eq!(skipped_faces(&m), 0);
    let all = m.validate();
    assert_eq!(findings(&m, FindingKind::Unwritable), 0, "{all:?}");
    for to in [Release::R2021, Release::R2027, Release::R2017] {
        let checked = WriteOptions::new().release(to).env(env());
        let out = m
            .to_bytes(&checked)
            .unwrap_or_else(|e| panic!("{to:?}: {e}"));
        let want = match to {
            Release::R2017 => as_stream(&held),
            _ => held.clone(),
        };
        assert_eq!(uses_of(&out.bytes, to), want, "{to:?}");
        assert_eq!(undecoded(&out.notes), 0, "{to:?}");
        let back = model(&out.bytes);
        assert_eq!(skipped_faces(&back), 0, "{to:?}: {:?}", back.diagnostics());
        assert_eq!(rings(&back), rings(&m), "{to:?}");
        assert_eq!(kinds(&back), kinds(&m), "{to:?}");
        let (again, _) = write_model(&back, Release::R2027);
        assert_eq!(uses_of(&again, Release::R2027), held, "{to:?} and back");
    }
    // Once an edge of the loop is not as read, the uses are not either: the
    // face can be left out, so the model still writes.
    let mut m = m;
    move_vertex(&mut m, a, p(3.5, 3.5));
    assert_eq!(
        findings(&m, FindingKind::Unwritable),
        0,
        "{:?}",
        m.validate()
    );
    for to in [Release::R2021, Release::R2027, Release::R2017] {
        left_out(&m, to, &format!("{to:?}"));
    }
}

// ------------------------------------ a loop that does not close, and edits

/// The finding of a loop that does not close. Name the kind here.
const OPEN_LOOP: Option<FindingKind> = Some(FindingKind::OpenLoop);

fn open_loops(m: &Model) -> usize {
    let kind = OPEN_LOOP.expect("no kind is named for a loop that does not close");
    findings(m, kind)
}

/// The ends of a wire edge that no face uses, drawn before the face so that
/// removing it moves every later place in the edge and vertex lists.
const U0: P = p(20.0, 0.0);
const U1: P = p(30.0, 0.0);

/// The corners of the square hole.
const HOLE: [P; 4] = [p(3.0, 3.0), p(3.0, 6.0), p(6.0, 6.0), p(6.0, 3.0)];

/// Which loops of the face are stored with their second and third uses
/// traded, so that they do not close.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Broken {
    Outer,
    Hole,
    Both,
}

impl Broken {
    fn loops(self) -> &'static [usize] {
        match self {
            Broken::Outer => &[0],
            Broken::Hole => &[1],
            Broken::Both => &[0, 1],
        }
    }

    /// A corner of a loop that does not close, and where it is moved to.
    fn moves(self) -> &'static [(P, P)] {
        const OUTER: (P, P) = (SQUARE[2], p(12.0, 12.0));
        const INNER: (P, P) = (HOLE[0], p(3.5, 3.5));
        match self {
            Broken::Outer => &[OUTER],
            Broken::Hole => &[INNER],
            Broken::Both => &[OUTER, INNER],
        }
    }
}

/// The wire edge and the square, with a square hole unless only the outer
/// loop is broken.
fn wired(broken: Broken) -> RawModel {
    let mut raw = drawn(|m| {
        m.add_edge(ROOT, U0, U1).unwrap();
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        if broken != Broken::Outer {
            for k in 0..4 {
                m.add_edge(ROOT, HOLE[k], HOLE[(k + 1) % 4]).unwrap();
            }
        }
    });
    if broken != Broken::Outer {
        let run = root(&mut raw);
        let hole = HOLE.iter().map(|&q| vertex(run, q)).collect();
        run.mesh.faces[0].holes = vec![hole];
    }
    raw
}

/// A 2021+ file and a stream file of [`wired`] with the loops of `broken` not
/// closing.
fn traded_files(broken: Broken) -> [(Release, Vec<u8>); 2] {
    let plain = model(&write_model(&model(&write_raw(&wired(broken))), Release::R2027).0);
    let derived = write_model(&plain, Release::R2027).0;
    let mut doc = ArchiveDocument::open(&derived).unwrap();
    let mut tree = doc.tree().unwrap();
    let mut loops = Vec::new();
    records(&mut tree, LOOP, &mut loops);
    for (k, l) in loops.into_iter().enumerate() {
        if !broken.loops().contains(&k) {
            continue;
        }
        let mut uses = Vec::new();
        records(l, EDGE_USE, &mut uses);
        assert_eq!(uses.len(), 4, "premise");
        let (a, b) = uses.split_at_mut(2);
        std::mem::swap(&mut *a[1], &mut *b[0]);
    }
    doc.set_tree(&tree);
    let archive = doc.write().unwrap();
    let swapped: Vec<_> = (archive_uses(&derived).into_iter().enumerate())
        .map(|(k, mut l)| {
            if broken.loops().contains(&k) {
                l.swap(1, 2);
            }
            l
        })
        .collect();
    assert_eq!(
        archive_uses(&archive),
        swapped,
        "premise: the uses are traded"
    );
    let stream = write_model(&model(&archive), Release::R2017).0;
    assert_eq!(stream_uses(&stream), as_stream(&swapped), "premise");
    [(Release::R2027, archive), (Release::R2017, stream)]
}

fn vertex_at(m: &Model, at: P) -> skpwright::VertexId {
    m.vertices(ROOT)
        .find(|&v| {
            let q = m.point(v).unwrap();
            (0..3).all(|i| (q[i] - at[i]).abs() < 1e-6)
        })
        .unwrap_or_else(|| panic!("no vertex at {at:?}"))
}

fn move_vertex(m: &mut Model, at: P, to: P) {
    let v = vertex_at(m, at);
    m.set_point(v, to).unwrap();
}

/// An edit of the root run that touches no edge of the face.
#[derive(Debug, Clone, Copy)]
enum Unrelated {
    Added,
    Removed,
    Changed,
}

fn edit(m: &mut Model, how: Unrelated) {
    match how {
        Unrelated::Added => {
            m.add_edge(ROOT, p(20.0, 5.0), p(30.0, 5.0)).unwrap();
        }
        Unrelated::Removed => {
            let ends = [vertex_at(m, U0), vertex_at(m, U1)];
            let wire = m
                .edges(ROOT)
                .find(|&e| {
                    let [a, b] = m.edge(e).unwrap().ends();
                    ends.contains(&a) && ends.contains(&b)
                })
                .expect("the wire edge");
            let before = m.edges(ROOT).count();
            m.remove_edge(wire).unwrap();
            assert_eq!(m.edges(ROOT).count(), before - 1, "premise");
            assert_eq!(m.faces(ROOT).count(), 1, "premise");
        }
        Unrelated::Changed => move_vertex(m, U1, p(31.0, 1.0)),
    }
}

fn checked(m: &Model, release: Release, what: &str) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env());
    let written = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{what}: {e}"));
    (written.bytes, written.notes)
}

/// Whether the read of `m` has no diagnostic but the two that say a stream
/// file was read whole.
fn nothing_amiss(m: &Model) -> bool {
    m.diagnostics()
        .iter()
        .all(|d| matches!(d, Diagnostic::WholeFile | Diagnostic::ContinuousWalk { .. }))
}

/// The write of `m` leaves its only face out, notes it once, and the file
/// reads with no diagnostic and every edge.
fn left_out(m: &Model, release: Release, what: &str) {
    let (out, notes) = checked(m, release, what);
    assert_eq!(undecoded(&notes), 1, "{what}: {notes:?}");
    let raised = notes
        .iter()
        .filter(|n| n.kind() == NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField))
        .count();
    assert_eq!(raised, 1, "{what}: {notes:?}");
    let back = model(&out);
    assert!(nothing_amiss(&back), "{what}: {:?}", back.diagnostics());
    assert_eq!(back.faces(ROOT).count(), 0, "{what}");
    assert_eq!(back.edges(ROOT).count(), m.edges(ROOT).count(), "{what}");
}

/// An edge added to, removed from or changed in the run leaves the face with
/// the uses of its loop.
fn unrelated_edits_keep_the_face(broken: Broken) {
    for (from, file) in traded_files(broken) {
        let held = match from {
            Release::R2017 => as_archive(&stream_uses(&file)),
            _ => archive_uses(&file),
        };
        for how in [Unrelated::Added, Unrelated::Removed, Unrelated::Changed] {
            let mut m = model(&file);
            let want = rings(&m);
            edit(&mut m, how);
            for to in [Release::R2021, Release::R2027, Release::R2017] {
                let what = format!("{broken:?} from {from:?}, {how:?}, to {to:?}");
                let (out, notes) = checked(&m, to, &what);
                let expected = match to {
                    Release::R2017 => as_stream(&held),
                    _ => held.clone(),
                };
                assert_eq!(uses_of(&out, to), expected, "{what}");
                assert_eq!(undecoded(&notes), 0, "{what}: {notes:?}");
                let back = model(&out);
                assert!(nothing_amiss(&back), "{what}: {:?}", back.diagnostics());
                assert_eq!(rings(&back), want, "{what}");
            }
        }
    }
}

#[test]
fn an_unrelated_edit_keeps_the_face_of_an_open_outer_loop() {
    unrelated_edits_keep_the_face(Broken::Outer);
}

#[test]
fn an_unrelated_edit_keeps_the_face_of_an_open_hole() {
    unrelated_edits_keep_the_face(Broken::Hole);
}

/// A moved corner of the loop leaves the face out of the write.
fn an_own_edit_leaves_the_face_out(broken: Broken, moves: &[(P, P)]) {
    for (from, file) in traded_files(broken) {
        for to in [Release::R2021, Release::R2027, Release::R2017] {
            let mut m = model(&file);
            for &(at, new) in moves {
                move_vertex(&mut m, at, new);
            }
            left_out(&m, to, &format!("{broken:?} from {from:?} to {to:?}"));
        }
    }
}

#[test]
fn an_edited_open_outer_loop_leaves_its_face_out() {
    an_own_edit_leaves_the_face_out(Broken::Outer, Broken::Outer.moves());
}

#[test]
fn an_edited_open_hole_leaves_its_face_out() {
    an_own_edit_leaves_the_face_out(Broken::Hole, Broken::Hole.moves());
}

#[test]
fn a_face_with_two_open_loops_edited_is_noted_once() {
    an_own_edit_leaves_the_face_out(Broken::Both, Broken::Both.moves());
    an_own_edit_leaves_the_face_out(Broken::Both, Broken::Hole.moves());
}

/// A loop that does not close and was never read has no uses to be left out
/// with: the model is refused.
#[test]
fn an_open_loop_built_in_code_is_refused() {
    for broken in [Broken::Outer, Broken::Hole] {
        // In a model with nothing carried, and as a second face of a model
        // whose own open loop has its uses.
        let mut bare = wired(broken);
        let run = root(&mut bare);
        let faces = &mut run.mesh.faces[0];
        match broken {
            Broken::Outer => faces.outer.swap(1, 2),
            _ => faces.holes[0].swap(1, 2),
        }
        let [(_, file), _] = traded_files(broken);
        let mut read = RawModel::parse(&file).expect("parse");
        let run = root(&mut read);
        let mut second = run.mesh.faces[0].clone();
        second.pid += 100_000;
        second.holes.clear();
        second.outer = [U0, U1, SQUARE[0]].map(|q| vertex(run, q)).to_vec();
        run.mesh.faces.push(second);

        for raw in [bare, read] {
            let m = Model::from_raw(raw);
            for release in [Release::R2021, Release::R2027, Release::R2017] {
                let options = WriteOptions::new().release(release).env(env());
                let error = match m.to_bytes(&options) {
                    Ok(_) => panic!("{broken:?} {release:?}: written"),
                    Err(e) => e.to_string(),
                };
                assert!(error.contains("has no edge between"), "{error}");
            }
            // The check the writers make is all that is reported of it.
            let found = m.validate();
            assert_eq!(found.len(), 1, "{found:?}");
            assert_eq!(found[0].kind, FindingKind::Unwritable);
            assert!(found[0].message.contains("has no edge between"));
        }
    }
}

/// `validate` names a loop that does not close whether its uses are still
/// current or the face will be left out, and neither is unwritable.
fn validate_reports(broken: Broken) {
    for (from, file) in traded_files(broken) {
        let as_read = model(&file);
        let mut unrelated = model(&file);
        edit(&mut unrelated, Unrelated::Added);
        let mut own = model(&file);
        for &(at, new) in broken.moves() {
            move_vertex(&mut own, at, new);
        }
        for (m, when) in [(as_read, "as read"), (unrelated, "unrelated"), (own, "own")] {
            let what = format!("{broken:?} from {from:?}, {when}");
            let all = m.validate();
            assert_eq!(findings(&m, FindingKind::Unwritable), 0, "{what}: {all:?}");
            assert_eq!(open_loops(&m), 1, "{what}: {all:?}");
        }
    }
}

#[test]
fn validate_reports_an_open_outer_loop() {
    validate_reports(Broken::Outer);
}

#[test]
fn validate_reports_an_open_hole() {
    validate_reports(Broken::Hole);
}
