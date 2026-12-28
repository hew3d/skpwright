//! Real files that witness a rule no committed file from SketchUp shows,
//! pinned by hash and not committed (`corpus/real-files.sha256`:
//! `<sha256>`, two spaces, a tag). With `SKPWRIGHT_CENSUS_DIR` naming the
//! collection root (it holds a `MANIFEST.tsv` that maps hashes to paths),
//! each file is found by its hash, read, written back at its own release
//! and checked for the value its row is about, before and after. Unset, the
//! tests pass without running.
//!
//! The rows (candidates: pinned files only):
//! - `R1a`: a face whose loop goes out and back along one edge;
//! - `R1b`: a face with holes of no area, loops of two edges or of one edge
//!   used twice, kept also through a file of the other container;
//! - `R1c`: a definition's edges that have no vertices;
//! - `R2`: faces and edges with a list of placements, in both containers;
//! - `R9c`: the undecoded bit `0x40` of a face at the desktop builds of 26;
//! - `R9e` (style name) and `R13` (layer not Layer0) also hold arcs whose
//!   lengths do not come back from meters;
//! - `R9d`: meta `0x70` and `0x77` and the items of a style, at the file's
//!   own row.

#![cfg(feature = "unstable")]

mod common;
mod written;

use std::collections::HashMap;
use std::path::PathBuf;

use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::unstable::raw::Anchor as RawAnchor;
use skpwright::unstable::raw::{MeshFace, RawModel};
use skpwright::unstable::StreamDocument;
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Body, Build, Record};
use skpwright::{CarriedFamily, NoteKind, Release, Watermark};
use skpwright::{
    Diagnostic, EdgeId, Entities, FaceId, FaceTexture, FindingKind, Model, OwnerId, Subject,
    WriteEnv, WriteOptions,
};

// The records of a 2021+ face (spec §16.4).
const VERTEX: u16 = 0x09C4;
const VERTEX_POINT: u16 = 0x09C5;
const EDGE: u16 = 0x0BB8;
const EDGE_START: u16 = 0x0BB9;
const EDGE_END: u16 = 0x0BBA;
const FACE: u16 = 0x0DAC;
const LOOP: u16 = 0x1194;
const EDGE_USE: u16 = 0x0FA0;
const USE_EDGE: u16 = 0x0FA1;
const USE_FORWARD: u16 = 0x0FA2;

const LIST: &str = "../../corpus/real-files.sha256";

fn listed() -> Vec<(String, String)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(LIST);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .map(|l| {
            let (h, t) = l
                .split_once("  ")
                .unwrap_or_else(|| panic!("malformed line {l:?}"));
            (h.to_string(), t.to_string())
        })
        .collect()
}

#[test]
fn the_list_names_each_file_once_by_hash() {
    let list = listed();
    let mut tags: Vec<&str> = list.iter().map(|e| e.1.as_str()).collect();
    let mut hashes: Vec<&str> = list.iter().map(|e| e.0.as_str()).collect();
    let n = list.len();
    tags.sort();
    tags.dedup();
    hashes.sort();
    hashes.dedup();
    assert_eq!((tags.len(), hashes.len()), (n, n));
    assert!(hashes
        .iter()
        .all(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())));
}

/// The bytes of the witness `tag`, or `None` when the collection is not
/// named.
fn witness(tag: &str) -> Option<Vec<u8>> {
    let root = PathBuf::from(std::env::var_os("SKPWRIGHT_CENSUS_DIR")?);
    let list = listed();
    let (hash, _) = list
        .iter()
        .find(|e| e.1 == tag)
        .unwrap_or_else(|| panic!("no {tag} in the list"));
    Some(common::pinned_file(&root, hash, tag))
}

/// `bytes` written back at the release they were read at.
fn rewritten(bytes: &[u8]) -> Vec<u8> {
    let m = RawModel::parse(bytes).expect("parse");
    let release = m.release().expect("a release");
    StreamDocument::from_model(&m, release)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .write()
}

fn faces(m: &RawModel) -> impl Iterator<Item = &MeshFace> {
    m.geometry.iter().flat_map(|g| g.mesh.faces.iter())
}

fn edge_count(m: &RawModel) -> usize {
    m.geometry.iter().map(|g| g.mesh.edges.len()).sum()
}

fn skipped(m: &RawModel) -> usize {
    m.diagnostics
        .iter()
        .filter(|d| matches!(d, Diagnostic::Skipped { .. }))
        .count()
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

/// The stored uses of each loop of the face with the persistent id `pid`:
/// the edge and the direction byte.
fn face_uses(all: &[Leaf], pid: u32) -> Vec<Vec<(u32, i128)>> {
    let face = all
        .iter()
        .find(|l| l.path == "Face17.pre.pid" && l.value == LeafValue::Ids(vec![pid]))
        .unwrap_or_else(|| panic!("no face {pid}"))
        .owner
        .expect("an owner");
    ids(value(all, "Face17.loops", face))
        .into_iter()
        .map(|l| {
            ids(value(all, "Loop17.uses", l))
                .into_iter()
                .map(|u| {
                    let dir = match value(all, "EdgeUse17.dir", u) {
                        LeafValue::Int(v) => *v,
                        other => panic!("{other:?}"),
                    };
                    (ids(value(all, "EdgeUse17.edge", u))[0], dir)
                })
                .collect()
        })
        .collect()
}

/// The vertex counts of the loops of the face `pid`, the outer one first.
fn rings(m: &RawModel, pid: u32) -> Vec<usize> {
    let f = faces(m)
        .find(|f| f.pid == pid)
        .unwrap_or_else(|| panic!("the face {pid} is left out"));
    std::iter::once(&f.outer)
        .chain(&f.holes)
        .map(Vec::len)
        .collect()
}

#[test]
fn r1a_a_spur_loop_keeps_its_face() {
    // The tag, the face's id and the uses of its loop with the spur.
    for (tag, pid, uses) in [
        ("R1a-spur-1", 148861, 26),
        ("R1a-spur-2", 14305, 26),
        ("R1a-spur-3", 37561, 102),
        ("R1a-spur-4", 370283, 27),
    ] {
        let Some(source) = witness(tag) else {
            return;
        };
        let written = rewritten(&source);
        let before = RawModel::parse(&source).unwrap();
        let after = RawModel::parse(&written).unwrap();
        assert_eq!((skipped(&before), skipped(&after)), (0, 0), "{tag}");
        let (a, b) = (rings(&before, pid), rings(&after, pid));
        println!(
            "{tag}: face {pid} loops {a:?} -> {b:?}, faces {} -> {}",
            faces(&before).count(),
            faces(&after).count()
        );
        assert!(a.contains(&uses), "{tag}: {a:?}");
        assert_eq!(a, b, "{tag}");
        assert_eq!(faces(&before).count(), faces(&after).count(), "{tag}");
        assert_eq!(
            face_uses(&leaves(&source).unwrap(), pid),
            face_uses(&leaves(&written).unwrap(), pid),
            "{tag}: the stored uses"
        );
    }
}

/// One stored use: which edge of its loop it takes (the position of the
/// first use that takes the same one), the points that edge stores, and the
/// direction byte.
type Use = (usize, [[u64; 3]; 2], i128);

/// The stored loops of every face, in file order. A release 15 file holds no
/// persistent ids, so an edge is told by what it stores.
fn stored_faces(all: &[Leaf]) -> Vec<Vec<Vec<Use>>> {
    let first = |path: &str, owner: u32| ids(value(all, path, owner))[0];
    let point = |v: u32| {
        [0, 1, 2].map(|i| match value(all, &format!("Vertex17.p[{i}]"), v) {
            LeafValue::Float(x) => x.to_bits(),
            other => panic!("{other:?}"),
        })
    };
    all.iter()
        .filter(|l| l.path == "Face17.loops")
        .map(|face| {
            ids(&face.value)
                .into_iter()
                .map(|l| {
                    let uses = ids(value(all, "Loop17.uses", l));
                    let edges: Vec<u32> =
                        uses.iter().map(|&u| first("EdgeUse17.edge", u)).collect();
                    uses.iter()
                        .zip(&edges)
                        .map(|(&u, &e)| {
                            let dir = match value(all, "EdgeUse17.dir", u) {
                                LeafValue::Int(v) => *v,
                                other => panic!("{other:?}"),
                            };
                            let ends = [point(first("Edge17.v0", e)), point(first("Edge17.v1", e))];
                            let same = edges.iter().position(|&x| x == e).unwrap();
                            (same, ends, dir)
                        })
                        .collect()
                })
                .collect()
        })
        .collect()
}

/// The faces with a loop that is one edge used twice.
fn with_one_edge_loop(faces: &[Vec<Vec<Use>>]) -> Vec<&Vec<Vec<Use>>> {
    faces
        .iter()
        .filter(|f| f.iter().any(|l| l.len() == 2 && l[1].0 == 0))
        .collect()
}

/// The vertex counts of the loops of each face with a loop of two vertices.
fn short_rings(m: &RawModel) -> Vec<Vec<usize>> {
    faces(m)
        .map(|f| {
            std::iter::once(&f.outer)
                .chain(&f.holes)
                .map(Vec::len)
                .collect::<Vec<_>>()
        })
        .filter(|r| r.contains(&2))
        .collect()
}

#[test]
fn r1b_holes_of_no_area_keep_their_face() {
    let tag = "R1b-zero-area-holes";
    let Some(source) = witness(tag) else {
        return;
    };
    let written = rewritten(&source);
    let held = stored_faces(&leaves(&source).unwrap());
    let got = stored_faces(&leaves(&written).unwrap());
    let (a, b) = (with_one_edge_loop(&held), with_one_edge_loop(&got));
    assert!(!a.is_empty());
    for f in &a {
        let dirs: Vec<Vec<i128>> = f.iter().map(|l| l.iter().map(|u| u.2).collect()).collect();
        println!("{tag}: stored direction bytes {dirs:?}");
        assert!(dirs.contains(&vec![0, 0]), "the hole of one edge");
        assert!(dirs.contains(&vec![1, 1, 0, 1]), "the hole of two edges");
    }
    assert_eq!(a, b, "the stored uses, edge for edge");
    let before = RawModel::parse(&source).unwrap();
    let after = RawModel::parse(&written).unwrap();
    assert_eq!((skipped(&before), skipped(&after)), (0, 0));
    println!(
        "{tag}: loops {:?} -> {:?}, faces {} -> {}",
        short_rings(&before),
        short_rings(&after),
        faces(&before).count(),
        faces(&after).count()
    );
    assert!(!short_rings(&before).is_empty());
    assert_eq!(short_rings(&before), short_rings(&after));
    assert_eq!(faces(&before).count(), faces(&after).count());
    let findings = Model::parse(&source).unwrap().validate();
    assert!(findings
        .iter()
        .any(|f| f.kind == FindingKind::FaceWithoutArea));
}

/// The records of `tag` under `r`, in file order, none within another.
fn records<'a>(r: &'a mut Record, tag: u16, found: &mut Vec<&'a mut Record>) {
    if r.tag == tag {
        found.push(r);
        return;
    }
    for kid in r.children_mut().into_iter().flatten() {
        records(kid, tag, found);
    }
}

/// The payload of the first record of `tag` under `r`; empty without one.
fn payload(r: &mut Record, tag: u16) -> Vec<u8> {
    let mut found = Vec::new();
    records(r, tag, &mut found);
    match found.first().map(|r| &r.body) {
        Some(Body::Leaf(b)) => b.clone(),
        _ => Vec::new(),
    }
}

fn number(bytes: &[u8]) -> u64 {
    bytes.iter().rev().fold(0, |n, &b| n << 8 | u64::from(b))
}

/// As [`stored_faces`], of a 2021+ file, each loop from the use a stream
/// file starts it with.
fn archive_faces(bytes: &[u8]) -> Vec<Vec<Vec<Use>>> {
    const ENTITY_ID: u16 = 0x05DE;
    let mut tree = ArchiveDocument::open(bytes).unwrap().tree().unwrap();
    // The entries of `tag`, which is that of a list's entries, by their ids.
    let mut by_id = |tag: u16, fields: [u16; 2]| -> HashMap<u64, [Vec<u8>; 2]> {
        let mut found = Vec::new();
        records(&mut tree, tag, &mut found);
        let entry = |r: &mut Record| {
            let id = number(&payload(r, ENTITY_ID));
            (id, fields.map(|f| payload(r, f)))
        };
        found.into_iter().map(entry).collect()
    };
    let vertices = by_id(VERTEX, [VERTEX_POINT; 2]);
    let edges = by_id(EDGE, [EDGE_START, EDGE_END]);
    let point = |id: &[u8]| {
        let p = &vertices[&number(id)][0];
        [0, 1, 2].map(|i| number(&p[8 * i..8 * i + 8]))
    };
    let mut faces = Vec::new();
    records(&mut tree, FACE, &mut faces);
    let uses_of = |l: &mut Record| {
        let mut found = Vec::new();
        records(l, EDGE_USE, &mut found);
        let mut uses: Vec<(u64, i128)> = (found.into_iter())
            .map(|u| {
                let edge = number(&payload(u, USE_EDGE));
                (edge, number(&payload(u, USE_FORWARD)).into())
            })
            .collect();
        uses.rotate_left(1);
        let first = |e: u64| uses.iter().position(|u| u.0 == e).unwrap();
        let ends = |e: u64| [0, 1].map(|i| point(&edges[&e][i]));
        uses.iter().map(|&(e, d)| (first(e), ends(e), d)).collect()
    };
    (faces.into_iter())
        .map(|f| {
            let mut loops = Vec::new();
            records(f, LOOP, &mut loops);
            loops.into_iter().map(uses_of).collect()
        })
        .collect()
}

/// The containers of a definition and the model are listed in another order
/// in each kind of file.
fn sorted(mut faces: Vec<Vec<Vec<Use>>>) -> Vec<Vec<Vec<Use>>> {
    faces.sort();
    faces
}

/// The file 709f7b47, written for 2027 and that written back at its own
/// release: every loop of every face keeps its uses, among them the two that
/// do not chain by their direction bytes.
#[test]
fn r1b_the_uses_of_every_loop_are_kept_across_the_containers() {
    let tag = "R1b-zero-area-holes";
    let Some(source) = witness(tag) else {
        return;
    };
    let undecoded = |notes: &[skpwright::Note]| {
        let family = CarriedFamily::UndecodedField;
        let kind = NoteKind::CarriedValueReplaced(family);
        notes.iter().filter(|n| n.kind() == kind).count()
    };
    let write = |bytes: &[u8], release: Release| {
        let m = Model::parse(bytes).expect("parse");
        assert!(!m
            .validate()
            .iter()
            .any(|f| f.kind == FindingKind::Unwritable));
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(0, 0));
        let written = m
            .to_bytes(&options)
            .unwrap_or_else(|e| panic!("{release:?}: {e}"));
        (written.bytes, undecoded(&written.notes))
    };
    let own = Model::parse(&source).unwrap().release().expect("a release");
    let held = sorted(stored_faces(&leaves(&source).unwrap()));
    assert!(!with_one_edge_loop(&held).is_empty());

    let (archive, _) = write(&source, Release::R2027);
    assert_eq!(sorted(archive_faces(&archive)), held, "stream to 2027");
    let (again, lost) = write(&archive, Release::R2027);
    assert_eq!(sorted(archive_faces(&again)), held, "2027 to 2027");
    assert_eq!(lost, 0);
    let (stream, lost) = write(&archive, own);
    let got = sorted(stored_faces(&leaves(&stream).unwrap()));
    assert_eq!(got, held, "2027 to stream");
    assert_eq!(lost, 0);
    let short = |b: &[u8]| {
        let mut rings = short_rings(&RawModel::parse(b).unwrap());
        rings.sort();
        rings
    };
    assert_eq!(short(&source), short(&archive));
    assert_eq!(short(&source), short(&stream));
}

/// The fields of the edge with the persistent id `pid`, and the entity list
/// that holds it.
fn endless(all: &[Leaf], pid: u32) -> (Vec<(String, LeafValue)>, Vec<u32>) {
    let edge = all
        .iter()
        .find(|l| l.path == "Edge17.pre.pid" && l.value == LeafValue::Ids(vec![pid]))
        .unwrap_or_else(|| panic!("no edge {pid}"))
        .owner
        .expect("an owner");
    let fields = all
        .iter()
        .filter(|l| l.owner == Some(edge) && l.path.starts_with("Edge17."))
        .map(|l| (l.path.clone(), l.value.clone()))
        .collect();
    let list = all
        .iter()
        .find(|l| {
            l.path.ends_with(".entities")
                && matches!(&l.value, LeafValue::Ids(v) if v.contains(&edge))
        })
        .unwrap_or_else(|| panic!("no list holds {pid}"));
    (fields, ids(&list.value))
}

#[test]
fn r1c_edges_without_vertices_are_written_back() {
    for (tag, pids) in [
        ("R1c-endless-edges-1", [29, 33, 37]),
        ("R1c-endless-edges-2", [33, 37, 41]),
    ] {
        let Some(source) = witness(tag) else {
            return;
        };
        let written = rewritten(&source);
        let (held, got) = (leaves(&source).unwrap(), leaves(&written).unwrap());
        for pid in pids {
            let before = endless(&held, pid);
            let null = LeafValue::Ids(vec![0]);
            assert!(before.0.contains(&("Edge17.v0".into(), null.clone())));
            assert!(before.0.contains(&("Edge17.v1".into(), null)));
            let after = endless(&got, pid);
            println!("{tag}: edge {pid} in {:?} -> {:?}", before.1, after.1);
            assert_eq!(before, after, "{tag}: edge {pid}");
        }
        let before = RawModel::parse(&source).unwrap();
        let after = RawModel::parse(&written).unwrap();
        assert_eq!(edge_count(&before), edge_count(&after), "{tag}");
    }
}

// ------------------------------------------------------------ placements

/// Every bit of a list of placements.
fn placement_bits(list: &[FaceTexture]) -> Vec<Vec<u64>> {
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

/// A face or an edge of a model, and the container that holds it.
#[derive(Clone, Copy)]
enum Holder {
    Face(FaceId),
    Edge(EdgeId),
}

fn containers(m: &Model) -> Vec<(String, Entities)> {
    let mut out = vec![(String::new(), Entities::Root)];
    out.extend(m.definitions().map(|d| {
        let name = m.definition(d).unwrap().name().to_string();
        (name, Entities::Definition(d))
    }));
    out
}

fn textures_of(m: &Model, h: Holder) -> &[FaceTexture] {
    match h {
        Holder::Face(f) => m.face(f).unwrap().textures(),
        Holder::Edge(e) => m.edge(e).unwrap().textures(),
    }
}

/// Every face and edge: a name made of its container, kind and points,
/// which a rewrite keeps.
fn holders(m: &Model) -> Vec<(String, Holder)> {
    let at = |q: [f64; 3]| format!("{:?}", common::key(q));
    let mut out = Vec::new();
    for (name, within) in containers(m) {
        for f in m.faces(within) {
            let face = m.face(f).unwrap();
            let mut points: Vec<String> = face.outer().points().map(at).collect();
            points.sort();
            out.push((format!("{name} face {points:?}"), Holder::Face(f)));
        }
        for e in m.edges(within) {
            let edge = m.edge(e).unwrap();
            let mut points = edge.ends().map(|v| at(m.point(v).unwrap()));
            points.sort();
            out.push((format!("{name} edge {points:?}"), Holder::Edge(e)));
        }
    }
    out
}

/// The lists of every holder of one kind that has one, by the holder's name
/// (several holders may share a name).
fn lists(m: &Model, face: bool) -> Vec<(String, Vec<Vec<u64>>)> {
    let mut out: Vec<_> = holders(m)
        .into_iter()
        .filter(|(_, h)| matches!(h, Holder::Face(_)) == face)
        .map(|(name, h)| (name, placement_bits(textures_of(m, h))))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    out.sort();
    out
}

fn total(m: &Model, face: bool) -> usize {
    lists(m, face).iter().map(|(_, l)| l.len()).sum()
}

/// `m` written at the release it was read at.
fn written_model(m: &Model) -> Vec<u8> {
    let release = m.release().expect("a release");
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0x7357_C10C, 0))
        .unchecked();
    m.to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .bytes
}

/// The holder of `tag`'s kind the edits are made on: a face with two
/// placements, an edge with one.
fn subject(m: &Model, tag: &str, face: bool) -> Holder {
    let least = if face { 2 } else { 1 };
    holders(m)
        .into_iter()
        .find(|&(_, h)| matches!(h, Holder::Face(_)) == face && textures_of(m, h).len() >= least)
        .unwrap_or_else(|| panic!("{tag}: no holder with {least} placements"))
        .1
}

fn set_list(m: &mut Model, h: Holder, list: Vec<FaceTexture>) {
    match h {
        Holder::Face(f) => m.face_mut(f).unwrap().set_textures(list).unwrap(),
        Holder::Edge(e) => m.edge_mut(e).unwrap().set_textures(list).unwrap(),
    }
}

/// The rewrite keeps every holder's list; taking one away leaves none;
/// turning faces over twice gives the lists as read; a number that is not
/// finite in any placement is found.
fn placements_are_kept(tag: &str, face: bool) {
    let Some(source) = witness(tag) else {
        return;
    };
    let m = Model::parse(&source).expect("parse");
    let held = lists(&m, face);
    let h = subject(&m, tag, face);
    let n = textures_of(&m, h).len();
    println!(
        "{tag}: {} holders, {} placements",
        held.len(),
        total(&m, face)
    );

    let back = Model::parse(&written_model(&m)).expect("the rewrite");
    assert_eq!(lists(&back, face).len(), held.len(), "{tag}: holders");
    assert_eq!(total(&back, face), total(&m, face), "{tag}: placements");
    assert_eq!(lists(&back, face), held, "{tag}: the lists");
    assert_eq!(
        lists(&back, !face),
        lists(&m, !face),
        "{tag}: the other kind"
    );

    let mut none = m.clone();
    match h {
        Holder::Face(f) => none.face_mut(f).unwrap().set_texture(None).unwrap(),
        Holder::Edge(_) => set_list(&mut none, h, Vec::new()),
    }
    assert!(textures_of(&none, h).is_empty(), "{tag}");
    let back = Model::parse(&written_model(&none)).expect("the rewrite");
    assert_eq!(total(&back, face), total(&m, face) - n, "{tag}: taken away");

    if face {
        let mut turned = m.clone();
        for (_, h) in holders(&m) {
            if let Holder::Face(f) = h {
                if !textures_of(&m, h).is_empty() {
                    turned.face_mut(f).unwrap().reverse().unwrap();
                    turned.face_mut(f).unwrap().reverse().unwrap();
                }
            }
        }
        assert_eq!(lists(&turned, face), held, "{tag}: reversed twice");
        let back = Model::parse(&written_model(&turned)).expect("the rewrite");
        assert_eq!(lists(&back, face), held, "{tag}: reversed twice, written");
    }

    let owner = match h {
        Holder::Face(f) => OwnerId::from(f),
        Holder::Edge(e) => OwnerId::from(e),
    };
    let found = |m: &Model| {
        m.validate()
            .iter()
            .filter(|f| f.kind == FindingKind::NonFiniteValue && f.subject == Subject::Owner(owner))
            .count()
    };
    assert_eq!(found(&m), 0, "{tag}: as read");
    for i in 0..n {
        let mut spoiled = m.clone();
        let mut list = textures_of(&m, h).to_vec();
        list[i].front[0] = f64::NAN;
        set_list(&mut spoiled, h, list);
        assert_eq!(found(&spoiled), 1, "{tag}: NaN in placement {i}");
    }
}

#[test]
fn r2_a_stream_face_keeps_its_placements() {
    placements_are_kept("R2-stream-face", true);
}

#[test]
fn r2_a_stream_edge_keeps_its_placements() {
    placements_are_kept("R2-stream-edge", false);
}

#[test]
fn r2_an_archive_face_keeps_its_placements() {
    placements_are_kept("R2-archive-face", true);
}

#[test]
fn r2_an_archive_edge_keeps_its_placements() {
    placements_are_kept("R2-archive-edge", false);
}

// ------------------------------------------------- W4: document values (D8-D10)

/// The leaves of the stored option sets and their pairs, by path.
fn stored_option_sets(all: &[Leaf]) -> Vec<(String, LeafValue)> {
    all.iter()
        .filter(|l| l.path.contains("option_sets["))
        .map(|l| (l.path.clone(), l.value.clone()))
        .collect()
}

/// Whether some stored leaf has a path containing `needle`.
fn holds_path(all: &[(String, LeafValue)], needle: &str) -> bool {
    all.iter().any(|(p, _)| p.contains(needle))
}

/// The stored option sets of each witness, as read, are written back.
#[test]
fn r5_option_sets_are_written_back_as_read() {
    for (tag, needle) in [
        (
            "R5-named-options",
            "option_sets[NamedOptions].entries[Print.",
        ),
        (
            "R5-print-units",
            "option_sets[UnitsOptions].entries[SuppressUnitsDisplay]",
        ),
        ("R5-axis-options", "option_sets[AxisOptions]"),
    ] {
        let Some(source) = witness(tag) else {
            return;
        };
        let written = rewritten(&source);
        let held = stored_option_sets(&leaves(&source).unwrap());
        assert!(holds_path(&held, needle), "{tag}: no {needle}");
        assert_eq!(
            held,
            stored_option_sets(&leaves(&written).unwrap()),
            "{tag}: the option sets as read"
        );
    }
}

/// The root list's relationships are read, and written back.
#[test]
fn r6_root_relationships_are_read_and_written() {
    let tag = "R6-root-relationships";
    let Some(source) = witness(tag) else {
        return;
    };
    let written = rewritten(&source);
    let before = Model::parse(&source).unwrap();
    let after = Model::parse(&written).unwrap();
    let (a, b) = (
        before.relationships(Entities::Root),
        after.relationships(Entities::Root),
    );
    println!("{tag}: root relationships {} -> {}", a.len(), b.len());
    assert!(!a.is_empty(), "{tag}: the root's pairs are not read");
    assert_eq!(a.len(), b.len(), "{tag}");
    let rel = |bytes: &[u8]| -> Vec<(String, LeafValue)> {
        leaves(bytes)
            .unwrap()
            .into_iter()
            .filter(|l| l.path.contains("Relationship17."))
            .map(|l| (l.path, l.value))
            .collect()
    };
    assert_eq!(rel(&source), rel(&written), "{tag}");
}

/// Two watermarks that differ only in their time stay two, each with its own
/// time.
#[test]
fn r9a_watermarks_differing_in_time_stay_two() {
    let tag = "R9a-watermark-time";
    let Some(source) = witness(tag) else {
        return;
    };
    let written = rewritten(&source);
    let (before, after) = (
        RawModel::parse(&source).unwrap(),
        RawModel::parse(&written).unwrap(),
    );
    let all_of = |m: &RawModel| -> Vec<Watermark> {
        (m.watermarks.iter())
            .chain(m.styles.iter().flat_map(|st| &st.watermarks))
            .cloned()
            .collect()
    };
    let (held, got) = (all_of(&before), all_of(&after));
    let same_but_time = |w: &Watermark| {
        let mut c = w.clone();
        c.time = 0;
        format!("{c:?}")
    };
    let pair = (0..held.len()).any(|i| {
        (i + 1..held.len()).any(|j| {
            let (x, y) = (&held[i], &held[j]);
            same_but_time(x) == same_but_time(y) && x.time != y.time
        })
    });
    assert!(pair, "{tag}: no two watermarks differ only in time");
    let times = |ws: &[Watermark]| ws.iter().map(|w| w.time).collect::<Vec<_>>();
    assert_eq!(times(&held), times(&got), "{tag}");
}

/// An anchor of kind 12 names no entity and keeps its path.
#[test]
fn r9b_an_anchor_naming_no_entity_keeps_its_path() {
    let tag = "R9b-kind-12-path";
    let Some(source) = witness(tag) else {
        return;
    };
    let written = rewritten(&source);
    let kind12 = |m: &RawModel| -> Vec<(u32, Option<u32>, Vec<u32>)> {
        let all: Vec<&RawAnchor> = m
            .texts
            .iter()
            .map(|t| &t.anchor)
            .chain(m.dimensions.iter().flat_map(|d| [&d.start, &d.end]))
            .collect();
        all.into_iter()
            .filter(|a| a.kind == 12)
            .map(|a| (a.kind, a.entity, a.path.clone()))
            .collect()
    };
    let (a, b) = (
        kind12(&RawModel::parse(&source).unwrap()),
        kind12(&RawModel::parse(&written).unwrap()),
    );
    println!("{tag}: kind 12 anchors {a:?} -> {b:?}");
    assert!(a.iter().any(|x| !x.2.is_empty()), "{tag}: no path held");
    assert_eq!(a, b, "{tag}");
}

/// The definition's own layer record, as read: its values, whether its active
/// layer is null, and how many layers its list holds. Ids are the writer's
/// own numbering, so they are not compared.
fn definition_layers(all: &[Leaf]) -> Vec<(String, LeafValue)> {
    all.iter()
        .filter_map(|l| {
            if l.path.starts_with("Layer17.") {
                return Some((l.path.clone(), l.value.clone()));
            }
            if l.path != "Def17.space.layers" && l.path != "Def17.space.active_layer" {
                return None;
            }
            let v = ids(&l.value);
            let shape = format!("{}#{}", l.path, v.first() == Some(&0));
            Some((shape, LeafValue::Int(v.len() as i128)))
        })
        .collect()
}

/// A definition's layer record is written back with its ids, its null active
/// layer, its empty layer list and its name, each where the witness holds it.
#[test]
fn r13_the_definition_layer_record_is_written_back() {
    let cases: [(&str, (&str, LeafValue)); 4] = [
        (
            "R13-definition-layer-ids",
            ("Layer17.pid2", LeafValue::Ids(vec![5])),
        ),
        (
            "R13-null-active-layer",
            ("Def17.space.active_layer#true", LeafValue::Int(1)),
        ),
        (
            "R13-layer-not-layer0",
            ("Layer17.name", LeafValue::Str("Calque0".into())),
        ),
        (
            "R5-axis-options",
            ("Def17.space.layers#false", LeafValue::Int(0)),
        ),
    ];
    for (tag, (path, value)) in cases {
        let Some(source) = witness(tag) else {
            return;
        };
        let written = rewritten(&source);
        let held = definition_layers(&leaves(&source).unwrap());
        assert!(
            held.iter().any(|(p, v)| p == path && *v == value),
            "{tag}: no {path} = {value:?}"
        );
        assert_eq!(
            held,
            definition_layers(&leaves(&written).unwrap()),
            "{tag}: the layer record as read"
        );
    }
}

/// A release 7 file's display block of 179 bytes is written back at that
/// length while the rendering options are as read. After an edit of them the
/// writer's own length is written, and the edit is counted under the current
/// settings, the family the write already counts it in (W4 leaves the family
/// as it is; the design names none).
#[test]
fn r14_a_179_byte_display_block_is_written_at_its_length() {
    let tag = "R14-display-block-179";
    let Some(source) = witness(tag) else {
        return;
    };
    // The census names each of the fog's two lengths as one number of
    // eight bytes, and every other byte of the block by itself.
    let block = |bytes: &[u8]| -> usize {
        leaves(bytes)
            .unwrap()
            .iter()
            .map(|l| match l.path.strip_prefix("File17.rendering.") {
                Some("fog_start_m" | "fog_end_m") => 8,
                Some(p) if p.starts_with("fields[") => 1,
                _ => 0,
            })
            .sum()
    };
    assert_eq!(block(&source), 179, "{tag}");
    let written = rewritten(&source);
    assert_eq!(block(&written), 179, "{tag}: rewritten as read");

    let mut m = Model::parse(&source).unwrap();
    let mut r = m.rendering().cloned().expect("rendering");
    r.xray_opacity += 0.1;
    m.set_rendering(Some(r)).unwrap();
    let options = WriteOptions::new()
        .release(Release::R7)
        .env(WriteEnv::new(0x7357_C10C, 0))
        .unchecked();
    let w = m.to_bytes(&options).unwrap();
    assert_eq!(block(&w.bytes), 187, "{tag}: the writer's own length");
    let counted: Vec<_> = w
        .notes
        .iter()
        .filter(|n| n.kind() == NoteKind::CarriedValueReplaced(CarriedFamily::WorkingStyle))
        .collect();
    assert_eq!(counted.len(), 1, "{tag}: {:?}", w.notes);
    assert_eq!(counted[0].count(), Some(1), "{tag}");
}

// ------------------------------------------------- W5: writer values (D10)

/// The values of every stored leaf at a path `of` accepts, in file order.
fn stored(bytes: &[u8], of: impl Fn(&str) -> bool) -> Vec<(String, LeafValue)> {
    leaves(bytes)
        .unwrap()
        .into_iter()
        .filter(|l| of(&l.path))
        .map(|l| (l.path, l.value))
        .collect()
}

/// The witness `tag` and its rewrite give the same values at the paths `of`
/// accepts, of which there is at least one.
fn keeps(tag: &str, of: impl Fn(&str) -> bool) {
    let Some(source) = witness(tag) else {
        return;
    };
    let written = rewritten(&source);
    let held = stored(&source, &of);
    assert!(!held.is_empty(), "{tag}: nothing held");
    let got = stored(&written, &of);
    assert_eq!(held.len(), got.len(), "{tag}");
    for (a, b) in held.iter().zip(&got) {
        assert_eq!(a, b, "{tag}");
    }
}

#[test]
fn r9e_camera_up_vectors_are_written_as_held() {
    keeps("R9e-camera-up", |p| p.starts_with("Camera17.body.up["));
}

#[test]
fn r9e_scene_words_are_written_as_held() {
    keeps("R9e-scene-word", |p| p == "Scene17.flags");
}

/// The name, GUID and strokes of the current style's record.
fn current_style(bytes: &[u8]) -> Vec<(String, LeafValue)> {
    let all = leaves(bytes).unwrap();
    let current = all
        .iter()
        .find(|l| l.path == "File17.current_style")
        .map(|l| ids(&l.value)[0])
        .expect("a current style");
    all.iter()
        .filter(|l| l.owner == Some(current))
        .filter(|l| {
            l.path == "Style17.name"
                || l.path == "Style17.guid"
                || (l.path.contains("strokes.") && !matches!(l.value, LeafValue::Ids(_)))
        })
        .map(|l| (l.path.clone(), l.value.clone()))
        .collect()
}

#[test]
fn r9e_the_current_styles_record_is_written_as_held() {
    for tag in [
        "R9e-style-guid",
        "R9e-style-guid-2",
        "R9e-style-name",
        "R9e-style-strokes",
    ] {
        let Some(source) = witness(tag) else {
            return;
        };
        let written = rewritten(&source);
        assert_eq!(current_style(&source), current_style(&written), "{tag}");
    }
}

#[test]
fn r11_definition_ids_are_written_as_held() {
    keeps("R11-definition-id", |p| p == "Def17.space.pre.pid");
}

/// For each entity list, the plane of its active section plane, `None` for
/// a null pointer.
fn active_planes(bytes: &[u8]) -> Vec<(String, Option<Vec<LeafValue>>)> {
    let all = leaves(bytes).unwrap();
    all.iter()
        .filter(|l| l.path.ends_with(".space.active_section"))
        .map(|l| {
            let id = ids(&l.value)[0];
            let plane = (id != 0).then(|| {
                (0..4)
                    .map(|i| value(&all, &format!("SectionPlane17.plane[{i}]"), id).clone())
                    .collect()
            });
            (l.path.clone(), plane)
        })
        .collect()
}

#[test]
fn r11_an_active_section_plane_with_id_0_stays_active() {
    let tag = "R11-active-section";
    let Some(source) = witness(tag) else {
        return;
    };
    let written = rewritten(&source);
    let held = active_planes(&source);
    assert!(held.iter().any(|(_, p)| p.is_some()), "{tag}: none active");
    assert_eq!(held, active_planes(&written), "{tag}");
}

/// Faces of one plane fingerprint keep their own planes and loop values.
#[test]
fn r12_faces_of_equal_print_keep_their_own_values() {
    keeps("R12-equal-planes", |p| {
        p.starts_with("Face17.plane[") || p.starts_with("Loop17.c[")
    });
}

// ------------------------------------------------ W6: build values (D11)

/// A 2021+ file written at the row of the build it was read from.
fn at_own_row(bytes: &[u8]) -> Vec<u8> {
    let m = RawModel::parse(bytes).expect("parse");
    let build = Build::of_model(&m).unwrap_or_else(|| panic!("no row for {}", m.version));
    m.to_archive_with(ArchiveTarget::Build(build), written::env())
        .unwrap_or_else(|e| panic!("{}: {e}", m.version))
        .0
}

/// The flags word (`0x0dac/0x07d0/0x07d3`) of every face, in file order.
fn face_flags(bytes: &[u8]) -> Vec<u64> {
    written::all_below(&written::root(bytes), 0x0DAC)
        .into_iter()
        .filter_map(|f| f.path(&[0x07D0, 0x07D3]).and_then(Record::uint))
        .collect()
}

#[test]
fn r9c_the_face_bit_is_written_at_the_desktop_builds_of_26() {
    for build in ["248", "428", "185", "188", "189", "242"] {
        let minor = match build {
            "248" | "428" => "0",
            "242" => "2",
            _ => "1",
        };
        let tag = format!("R9c-face-bit-26-{minor}-{build}");
        let Some(source) = witness(&tag) else {
            return;
        };
        let written = at_own_row(&source);
        let (held, got) = (face_flags(&source), face_flags(&written));
        let set = |f: &[u64]| f.iter().filter(|v| *v & 0x40 != 0).count();
        println!(
            "{tag}: faces with bit 0x40 {} of {} -> {} of {}",
            set(&held),
            held.len(),
            set(&got),
            got.len()
        );
        assert!(set(&held) > 0, "{tag}: no face holds the bit");
        assert_eq!(held, got, "{tag}: the face flags");
    }
}

#[test]
fn r9d_meta_0x70_and_0x77_are_written_as_held() {
    for version in [
        "21-1-0", "21-1-298", "22-0-0", "22-1-0", "25-0-634", "26-2-243",
    ] {
        let tag = format!("R9d-meta-{version}");
        let Some(source) = witness(&tag) else {
            return;
        };
        let written = at_own_row(&source);
        let meta = |b: &[u8]| (written::meta_field(b, 0x70), written::meta_field(b, 0x77));
        let (held, got) = (meta(&source), meta(&written));
        println!("{tag}: meta (0x70, 0x77) {held:?} -> {got:?}");
        assert_eq!(held.0, [0], "{tag}: the value the row would replace");
        assert_eq!(held, got, "{tag}");
    }
}

/// The ids of the items of each style document, by folder.
fn style_item_ids(bytes: &[u8]) -> Vec<(String, Vec<u32>)> {
    let mut out: Vec<(String, Vec<u32>)> = written::styles(bytes)
        .into_iter()
        .map(|(folder, xml)| {
            let mut ids: Vec<u32> = xml
                .split("<sty:item id=\"")
                .skip(1)
                .map(|rest| {
                    rest[..rest.find('"').expect("an id")]
                        .parse()
                        .expect("a number")
                })
                .collect();
            ids.sort_unstable();
            (folder, ids)
        })
        .collect();
    out.sort();
    out
}

#[test]
fn r9d_a_style_keeps_its_own_items() {
    for version in ["25-0-575", "25-0-634"] {
        let tag = format!("R9d-style-items-{version}");
        let Some(source) = witness(&tag) else {
            return;
        };
        let written = at_own_row(&source);
        let (held, got) = (style_item_ids(&source), style_item_ids(&written));
        let holding =
            |s: &[(String, Vec<u32>)], id| s.iter().filter(|(_, ids)| ids.contains(&id)).count();
        for id in [8101, 8104] {
            println!(
                "{tag}: item {id} in {} of {} styles -> {} of {}",
                holding(&held, id),
                held.len(),
                holding(&got, id),
                got.len()
            );
        }
        assert!(
            holding(&held, 8101) < held.len() || holding(&held, 8104) < held.len(),
            "{tag}: every style holds both items"
        );
        assert_eq!(held, got, "{tag}: the items of each style");
    }
}

/// Lengths of an arc that do not survive a conversion to meters and back
/// are written as stored.
#[test]
fn stored_arcs_are_written_bit_for_bit() {
    for tag in ["R13-layer-not-layer0", "R9e-style-name"] {
        keeps(tag, |p| p.starts_with("ArcCurve17.params["));
    }
}
