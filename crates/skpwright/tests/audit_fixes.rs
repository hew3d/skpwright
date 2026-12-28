//! Findings of the second audit of the real-files work: previews kept while
//! the model is as read, a loop that uses one edge twice, and smaller values
//! a rewrite must keep or note. Every file here is a corpus file, one written
//! from one, or one made from either by editing records or bytes. The census
//! halves of the findings are in the `census_*` files.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::unstable::raw::{GeometryRun, RawModel};
use skpwright::unstable::{ArchiveDocument, Record, StreamDocument};
use skpwright::{
    CarriedFamily, Diagnostic, Entities, FindingKind, Model, Note, NoteKind, Release, Strokes,
    WriteEnv, WriteOptions,
};

const ARCHIVE_BOX: &str = "2026/box.skp";
/// Its one definition holds a thumbnail.
const DEFINITIONS: &str = "2027/attr-nested.skp";
const BASE: &str = "2017/blank-template-box.skp";
const SKETCHY: &str = "2017/style-sketchy.skp";
const HOUSE: &str = "2017/house.skp";
const BOX_2018: &str = "2018/box.skp";
const ROOT: Entities = Entities::Root;

// ---------------------------------------------------------------- helpers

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

fn at_own(m: &Model) -> (Vec<u8>, Vec<Note>) {
    write(m, m.release().expect("a release"))
}

fn model(bytes: &[u8]) -> Model {
    Model::parse(bytes).expect("parse")
}

/// The count of the note of `family`, 0 where there is none.
fn replaced(notes: &[Note], family: CarriedFamily) -> usize {
    let kind = NoteKind::CarriedValueReplaced(family);
    let found: Vec<_> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(found.len() <= 1, "one note per family: {found:?}");
    found.first().map_or(0, |n| n.count().unwrap_or(1))
}

fn typed(bytes: &[u8]) -> Vec<Leaf> {
    leaves(bytes).expect("leaves")
}

fn values(all: &[Leaf], path: &str) -> Vec<LeafValue> {
    all.iter()
        .filter(|l| l.path == path)
        .map(|l| l.value.clone())
        .collect()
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
        LeafValue::Int(i) => *i,
        other => panic!("{other:?}"),
    }
}

/// `source` with `old` replaced by `new` at the first place where `holds`
/// accepts the leaves of the result.
fn patched_where(
    source: &[u8],
    old: &[u8],
    new: &[u8],
    holds: impl Fn(&[Leaf]) -> bool,
) -> Vec<u8> {
    for at in 0..=source.len() - old.len() {
        if source[at..at + old.len()] != *old {
            continue;
        }
        let mut bytes = source.to_vec();
        bytes.splice(at..at + old.len(), new.iter().copied());
        if leaves(&bytes).is_ok_and(|got| holds(&got)) {
            return bytes;
        }
    }
    panic!("no place for the change");
}

/// A UTF-16 counted string of a stream file, under 255 characters.
fn wide(s: &str) -> Vec<u8> {
    let mut out = vec![
        0xFF,
        0xFE,
        0xFF,
        u8::try_from(s.encode_utf16().count()).unwrap(),
    ];
    out.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

fn find(bytes: &[u8], what: &[u8]) -> usize {
    bytes
        .windows(what.len())
        .position(|w| w == what)
        .expect("the bytes")
}

// ------------------------------------------- thumbnails and previews (D15)

fn png(seed: u8) -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
    v.extend_from_slice(&[
        0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0,
    ]);
    v.extend_from_slice(&[seed, seed, seed, seed]);
    v
}

fn jpeg(seed: u8) -> Vec<u8> {
    let mut v = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0,
    ];
    v.extend_from_slice(&[seed, seed, 0xFF, 0xD9]);
    v
}

/// `file` with the entry `name` set to `data`.
fn with_entry(file: &str, name: &str, data: &[u8]) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(&corpus_bytes(file)).expect("opens");
    assert!(doc.entry(name).is_some(), "premise: {file} holds {name}");
    doc.set_entry(name, data.to_vec());
    doc.write().unwrap()
}

/// A rewrite at the release read keeps the entry `name` with `data`.
fn preview_is_kept(file: &str, name: &str, data: &[u8]) {
    let m = model(&with_entry(file, name, data));
    let (out, notes) = at_own(&m);
    let doc = ArchiveDocument::open(&out).unwrap();
    assert_eq!(doc.entry(name), Some(data), "{name}: {notes:?}");
    assert!(
        notes.iter().all(|n| n.kind() != NoteKind::JpegPreview),
        "{name}: {notes:?}"
    );
}

#[test]
fn a_model_thumbnail_of_its_own_survives_a_rewrite() {
    preview_is_kept(ARCHIVE_BOX, "meta/model_thumbnail.png", &png(3));
}

#[test]
fn a_preview_of_its_own_survives_a_rewrite() {
    preview_is_kept(ARCHIVE_BOX, "meta/preview_thumbnail.png", &png(4));
}

#[test]
fn a_jpeg_model_thumbnail_survives_a_rewrite() {
    preview_is_kept(ARCHIVE_BOX, "meta/model_thumbnail.png", &jpeg(5));
}

#[test]
fn a_jpeg_preview_survives_a_rewrite() {
    preview_is_kept(ARCHIVE_BOX, "meta/preview_thumbnail.png", &jpeg(6));
}

/// The content of the definition's thumbnail entry, whatever its name.
fn definition_thumbnail_is_kept(data: &[u8]) {
    let m = model(&with_entry(DEFINITIONS, "thumbnails/Chris.png", data));
    let (out, notes) = at_own(&m);
    let doc = ArchiveDocument::open(&out).unwrap();
    let held = doc
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with("thumbnails/"))
        .any(|n| doc.entry(n) == Some(data));
    assert!(held, "the definition's thumbnail: {notes:?}");
}

#[test]
fn a_definition_thumbnail_of_its_own_survives_a_rewrite() {
    definition_thumbnail_is_kept(&png(7));
}

#[test]
fn a_jpeg_definition_thumbnail_survives_a_rewrite() {
    definition_thumbnail_is_kept(&jpeg(8));
}

// ------------------------------- a loop using one edge twice (2021+, B1, B2)

type P = [f64; 3];

const fn p(x: f64, y: f64) -> P {
    [x, y, 0.0]
}

const SQUARE: [P; 4] = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
const PT: P = p(3.0, 3.0);
const QT: P = p(5.0, 3.0);
const RT: P = p(5.0, 5.0);
/// Records of a 2021+ loop, its edge uses, and a use's edge and direction.
const LOOP: u16 = 0x1194;
const EDGE_USE: u16 = 0x0FA0;
const USE_EDGE: u16 = 0x0FA1;
const USE_FORWARD: u16 = 0x0FA2;
/// An edge record and the id record below it.
const EDGE: u16 = 0x0BB8;
const ENTITY_ID: u16 = 0x05DE;
/// The two ends of an edge.
const EDGE_START: u16 = 0x0BB9;
const EDGE_END: u16 = 0x0BBA;

/// The model `draw` makes in an empty copy of the base file, as a raw 2017
/// model with nothing carried.
fn drawn(draw: impl FnOnce(&mut Model)) -> RawModel {
    let mut m = model(&corpus_bytes(BASE));
    m.clear(ROOT).unwrap();
    m.remove_unplaced_groups();
    draw(&mut m);
    let mut raw = RawModel::parse(&write(&m, Release::R2017).0).expect("parse");
    raw.carried = Default::default();
    raw.thumbnail = None;
    raw.preview = None;
    raw
}

fn root_run(m: &mut RawModel) -> &mut GeometryRun {
    m.geometry
        .iter_mut()
        .rev()
        .find(|g| g.def_index.is_none())
        .expect("the root run")
}

fn vertex(run: &GeometryRun, at: P) -> u32 {
    let scale = skpwright::INCHES_PER_METER;
    run.mesh
        .vertices
        .iter()
        .position(|v| (0..3).all(|i| (v[i] * scale - at[i]).abs() < 1e-6))
        .unwrap_or_else(|| panic!("no vertex at {at:?}")) as u32
}

/// Store the edge between `a` and `b` as running from `a` to `b`.
fn orient(run: &mut GeometryRun, a: u32, b: u32) {
    let e = run
        .mesh
        .edges
        .iter_mut()
        .find(|e| (e.v0, e.v1) == (a, b) || (e.v0, e.v1) == (b, a))
        .expect("the edge");
    e.v0 = a;
    e.v1 = b;
}

/// A square with a hole that is the one edge `PT`-`QT` used twice, and the
/// loose edge `QT`-`RT`, written to 2021.
fn two_use_file() -> Vec<u8> {
    let mut raw = drawn(|m| {
        m.add_face(ROOT, &SQUARE, &[]).unwrap();
        m.add_edge(ROOT, PT, QT).unwrap();
        m.add_edge(ROOT, QT, RT).unwrap();
    });
    let run = root_run(&mut raw);
    let (a, b, c) = (vertex(run, PT), vertex(run, QT), vertex(run, RT));
    orient(run, a, b);
    orient(run, b, c);
    run.mesh.faces[0].holes = vec![vec![a, b]];
    let stream = StreamDocument::from_model(&raw, Release::R2017)
        .unwrap()
        .write();
    write(&model(&stream), Release::R2021).0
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

fn leaf_bytes(r: &Record) -> Vec<u8> {
    match &r.body {
        skpwright::unstable::Body::Leaf(b) => b.clone(),
        skpwright::unstable::Body::Kids(_) => panic!("a leaf"),
    }
}

/// Each two-use loop of a 2021+ file: (edge, forward) of its uses.
fn two_use_loops(bytes: &[u8]) -> Vec<Vec<(Vec<u8>, u8)>> {
    let mut tree = ArchiveDocument::open(bytes).unwrap().tree().unwrap();
    let mut loops = Vec::new();
    records(&mut tree, LOOP, &mut loops);
    loops
        .into_iter()
        .filter_map(|l| {
            let mut uses = Vec::new();
            records(l, EDGE_USE, &mut uses);
            (uses.len() == 2).then(|| {
                uses.into_iter()
                    .map(|u| {
                        let edge = leaf_bytes(u.get(USE_EDGE).expect("an edge"));
                        let forward = u.get(USE_FORWARD).map(leaf_bytes).unwrap_or_default();
                        (edge, forward.first().copied().unwrap_or(0))
                    })
                    .collect()
            })
        })
        .collect()
}

/// `bytes` with `edit` applied to the two uses of its two-use loop.
fn edit_two_use(bytes: &[u8], edit: impl FnOnce(Vec<&mut Record>)) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(bytes).unwrap();
    let mut tree = doc.tree().unwrap();
    let mut loops = Vec::new();
    records(&mut tree, LOOP, &mut loops);
    let mut edit = Some(edit);
    for l in loops {
        let mut uses = Vec::new();
        records(l, EDGE_USE, &mut uses);
        if uses.len() == 2 {
            (edit.take().expect("one two-use loop"))(uses);
        }
    }
    assert!(edit.is_none(), "a two-use loop");
    doc.set_tree(&tree);
    doc.write().unwrap()
}

fn skipped_faces(m: &Model) -> usize {
    m.diagnostics()
        .iter()
        .filter(|d| matches!(d, Diagnostic::Skipped { class, .. } if class == "face"))
        .count()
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

/// The two-use file with the end of the hole's edge made its start.
fn zero_length_file() -> Vec<u8> {
    let bytes = two_use_file();
    let edge = two_use_loops(&bytes)[0][0].0.clone();
    let mut doc = ArchiveDocument::open(&bytes).unwrap();
    let mut tree = doc.tree().unwrap();
    let mut edges = Vec::new();
    records(&mut tree, EDGE, &mut edges);
    let mut changed = 0;
    for e in edges {
        let mut ids = Vec::new();
        records(e, ENTITY_ID, &mut ids);
        if leaf_bytes(ids[0]) == edge {
            let start = leaf_bytes(e.get(EDGE_START).expect("a start"));
            e.set(Record::leaf(EDGE_END, start));
            changed += 1;
        }
    }
    assert_eq!(changed, 1, "the hole's edge");
    doc.set_tree(&tree);
    doc.write().unwrap()
}

#[test]
fn a_loop_using_a_zero_length_edge_twice_keeps_its_directions() {
    for ways in [[0u8, 0], [0, 1], [1, 0], [1, 1]] {
        let file = edit_two_use(&zero_length_file(), |uses| {
            for (u, way) in uses.into_iter().zip(ways) {
                u.set(Record::leaf(USE_FORWARD, vec![way]));
            }
        });
        let m = model(&file);
        assert_eq!(skipped_faces(&m), 0, "{ways:?}: the face is read");
        assert_eq!(hole_sizes(&m), [2], "{ways:?}");
        for release in [Release::R2021, Release::R2027, Release::R2017] {
            let out = write(&m, release).0;
            let back = model(&out);
            assert_eq!(skipped_faces(&back), 0, "{ways:?} {release:?}");
            assert_eq!(hole_sizes(&back), [2], "{ways:?} {release:?}");
            if release != Release::R2017 {
                assert_eq!(two_use_loops(&out), two_use_loops(&file), "{release:?}");
            }
        }
    }
}

#[test]
fn a_loop_using_one_edge_twice_the_same_way_is_written_as_held() {
    for forward in [0u8, 1] {
        let file = edit_two_use(&two_use_file(), |uses| {
            for u in uses {
                u.set(Record::leaf(USE_FORWARD, vec![forward]));
            }
        });
        let held = two_use_loops(&file);
        assert_eq!(held.len(), 1);
        assert_eq!(held[0][0], held[0][1], "premise: one edge, one direction");

        let m = model(&file);
        assert_eq!(skipped_faces(&m), 0, "{forward}: the face is read");
        assert_eq!(hole_sizes(&m), [2], "{forward}");
        let without_area = m
            .validate()
            .iter()
            .filter(|f| f.kind == FindingKind::FaceWithoutArea)
            .count();
        assert_eq!(without_area, 1, "{forward}");

        // The checked write goes through at the release read and at 2017.
        for release in [Release::R2021, Release::R2027, Release::R2017] {
            let options = WriteOptions::new().release(release).env(env());
            let out = m
                .to_bytes(&options)
                .unwrap_or_else(|e| panic!("{forward} {release:?}: {e}"))
                .bytes;
            let back = model(&out);
            assert_eq!(skipped_faces(&back), 0, "{forward} {release:?}");
            assert_eq!(hole_sizes(&back), [2], "{forward} {release:?}");
            if release != Release::R2017 {
                let got = two_use_loops(&out);
                assert_eq!(got.len(), 1, "{forward} {release:?}");
                assert_eq!(got[0][0], got[0][1], "{forward} {release:?}");
                assert_eq!(got[0][0].1, forward, "{release:?}: the direction held");
            }
        }
    }
}

/// Uses `a-b` then `b-c` are no closed loop: the face is left out and said
/// so, not read as a loop of `a-b` twice, which would drop `b-c`.
#[test]
fn a_two_use_loop_of_two_edges_that_does_not_close_is_skipped() {
    let source = two_use_file();
    let mut tree = ArchiveDocument::open(&source).unwrap().tree().unwrap();
    let mut uses_tree = ArchiveDocument::open(&source).unwrap().tree().unwrap();
    let mut all = Vec::new();
    records(&mut uses_tree, EDGE_USE, &mut all);
    let used: Vec<Vec<u8>> = all
        .iter()
        .map(|u| leaf_bytes(u.get(USE_EDGE).unwrap()))
        .collect();
    // `QT`-`RT` is the one edge no loop uses.
    let mut edges = Vec::new();
    records(&mut tree, EDGE, &mut edges);
    let unused: Vec<Vec<u8>> = edges
        .into_iter()
        .map(|e| {
            let mut held = Vec::new();
            records(e, ENTITY_ID, &mut held);
            leaf_bytes(held[0])
        })
        .filter(|id| !used.contains(id))
        .collect();
    assert_eq!(unused.len(), 1, "premise: one loose edge");
    let other = unused[0].clone();
    let file = edit_two_use(&source, |mut uses| {
        for u in &mut uses {
            u.set(Record::leaf(USE_FORWARD, vec![1]));
        }
        uses[1].set(Record::leaf(USE_EDGE, other.clone()));
    });
    let m = model(&file);
    assert_eq!(skipped_faces(&m), 1, "{:?}", m.diagnostics());
}

// ------------------------------------------------------- the next id (A1)

/// The id a definition's copy of `Layer0` holds counts towards the header's
/// next id, so that no later entity is given it.
#[test]
fn the_next_id_is_above_a_kept_definition_layer_id() {
    const BIG: u32 = 1_000_000;
    let layer_ids = |all: &[Leaf]| -> Vec<u32> {
        values(all, "Layer17.pre.pid")
            .iter()
            .flat_map(ids)
            .collect()
    };
    let name = wide("Layer0");
    // The attribute pointer (null) and the persistent id (none) before the
    // name of a definition's copy, and the same with an id.
    let old = [&[0u8, 0, 0][..], &name].concat();
    let new = [&[0u8, 0, 0x07, 0x40, 0x42, 0x0F][..], &name].concat();
    // The id goes to a definition's copy, not to a layer of the model's list.
    let source = patched_where(&corpus_bytes(HOUSE), &old, &new, |all| {
        let listed = values(all, "File17.space.layers");
        layer_ids(all).contains(&BIG) && !listed.iter().any(|v| ids(v).contains(&BIG))
    });
    let (out, _) = at_own(&model(&source));
    let all = typed(&out);
    assert!(layer_ids(&all).contains(&BIG), "premise: the id is kept");
    let next = int(&values(&all, "File17.root[3]")[0]);
    assert!(next > i128::from(BIG), "next id {next}");
}

// -------------------------------------------- an empty option-set list (A2)

#[test]
fn an_empty_option_set_list_stays_empty() {
    let mut bytes = corpus_bytes(BOX_2018);
    // The count before the first set, and the end of the last one: its last
    // entry's value and the empty name that closes it.
    let start = find(&bytes, &wide("NamedOptions")) - 4;
    let end = find(&bytes, &wide("VolumePrecision")) + wide("VolumePrecision").len() + 5 + 4;
    bytes.splice(start..end, 0u32.to_le_bytes());
    let sets = |b: &[u8]| -> Vec<String> {
        typed(b)
            .into_iter()
            .filter(|l| l.path.starts_with("File17.option_sets"))
            .map(|l| l.path)
            .collect()
    };
    assert_eq!(sets(&bytes), Vec::<String>::new(), "premise");
    let (out, _) = at_own(&model(&bytes));
    assert_eq!(sets(&out), Vec::<String>::new());
}

// ----------------------------------------- a definition's layer list (A3)

/// A definition with two layers in its own list is not written back; the
/// write says so.
#[test]
fn a_dropped_definition_layer_list_is_noted() {
    let source = corpus_bytes("2017/box.skp");
    let name = wide("Layer0");
    // The second `Layer0` is the definition's copy, stored after its count.
    let first = find(&source, &name);
    let copy = first + 1 + find(&source[first + 1..], &name);
    let count = copy - 9;
    assert_eq!(source[count..count + 4], 1u32.to_le_bytes(), "premise");
    // The active layer follows the copy: hidden, a word, the second id, the
    // internal name, two bytes, the colour, an empty name, two words, the
    // opacity, its switch and a word.
    let internal = wide("Layer_Layer0").len();
    let active = copy + name.len() + 1 + 2 + 1 + internal + 2 + 4 + 4 + 4 + 4 + 8 + 1 + 4;
    let pointer = [source[active], source[active + 1]];
    let mut bytes = source.clone();
    bytes.splice(active..active, pointer);
    bytes[count..count + 4].copy_from_slice(&2u32.to_le_bytes());
    let lists = |b: &[u8]| -> Vec<usize> {
        values(&typed(b), "Def17.space.layers")
            .iter()
            .map(|v| ids(v).len())
            .collect()
    };
    assert_eq!(lists(&bytes), [2], "premise: two layers");

    let (_, plain) = at_own(&model(&source));
    assert_eq!(replaced(&plain, CarriedFamily::UndecodedField), 0);
    let (out, notes) = at_own(&model(&bytes));
    assert_eq!(lists(&out), [1], "the writer's own list");
    assert_eq!(
        replaced(&notes, CarriedFamily::UndecodedField),
        1,
        "{notes:?}"
    );
}

// --------------------------------------------- the current style (D1, D2)

/// The name, GUID and stroke numbers of the style `owner`.
fn style_of(all: &[Leaf], owner: u32) -> Vec<(String, LeafValue)> {
    all.iter()
        .filter(|l| l.owner == Some(owner))
        .filter(|l| {
            l.path == "Style17.name"
                || l.path == "Style17.guid"
                || (l.path.contains("strokes.") && !matches!(l.value, LeafValue::Ids(_)))
        })
        .map(|l| (l.path.clone(), l.value.clone()))
        .collect()
}

fn current_id(all: &[Leaf]) -> u32 {
    ids(&values(all, "File17.current_style")[0])[0]
}

fn current(bytes: &[u8]) -> Vec<(String, LeafValue)> {
    let all = typed(bytes);
    style_of(&all, current_id(&all))
}

fn saved_styles(bytes: &[u8]) -> Vec<Vec<(String, LeafValue)>> {
    let all = typed(bytes);
    ids(&values(&all, "File17.styles")[0])
        .into_iter()
        .map(|s| style_of(&all, s))
        .collect()
}

fn field(style: &[(String, LeafValue)], path: &str) -> LeafValue {
    style
        .iter()
        .find(|(p, _)| p == path)
        .unwrap_or_else(|| panic!("no {path}"))
        .1
        .clone()
}

fn strokes(style: &[(String, LeafValue)]) -> Vec<(String, LeafValue)> {
    style
        .iter()
        .filter(|(p, _)| p.contains("strokes."))
        .cloned()
        .collect()
}

/// `bytes` with the last character of the current style's name changed.
fn renamed(bytes: &[u8]) -> Vec<u8> {
    let LeafValue::Str(name) = field(&current(bytes), "Style17.name") else {
        panic!("a name")
    };
    let mut new: String = name.chars().take(name.chars().count() - 1).collect();
    new.push('~');
    let utf16 = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    let saved = saved_styles(bytes);
    patched_where(bytes, &utf16(&name), &utf16(&new), |got| {
        let id = current_id(got);
        value(got, "Style17.name", id) == &LeafValue::Str(new.clone())
            && ids(&values(got, "File17.styles")[0])
                .into_iter()
                .map(|s| style_of(got, s))
                .eq(saved.iter().cloned())
    })
}

/// A file whose current style has a name and GUID of its own and whose
/// active style resolves to nothing.
fn no_active_style() -> Vec<u8> {
    let mut bytes = renamed(&corpus_bytes(BASE));
    let held = field(&current(&bytes), "Style17.guid");
    let LeafValue::Str(guid) = held else {
        panic!("a GUID")
    };
    let old: Vec<u8> = (0..16)
        .map(|i| u8::from_str_radix(&guid[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let mut new = old.clone();
    new[15] ^= 0xFF;
    let id = current_id(&typed(&bytes));
    let changed: String = new.iter().map(|b| format!("{b:02x}")).collect();
    bytes = patched_where(&bytes, &old, &new, |got| {
        current_id(got) == id
            && matches!(value(got, "Style17.guid", id), LeafValue::Str(s) if s.eq_ignore_ascii_case(&changed))
    });
    // The active style's pointer, the two bytes before the current one's,
    // made null.
    let active = ids(&values(&typed(&bytes), "File17.active_style")[0])[0];
    assert_ne!(active, 0, "premise");
    for at in 0..bytes.len() - 1 {
        if bytes[at..at + 2] == [0, 0] {
            continue;
        }
        let mut got = bytes.clone();
        got[at..at + 2].copy_from_slice(&[0, 0]);
        let Ok(all) = leaves(&got) else { continue };
        if values(&all, "File17.active_style") == [LeafValue::Ids(vec![0])]
            && values(&all, "File17.current_style")
                == values(&typed(&bytes), "File17.current_style")
        {
            return got;
        }
    }
    panic!("no active style pointer");
}

#[test]
fn the_current_styles_values_are_not_lost_silently_without_an_active_style() {
    let source = no_active_style();
    let raw = RawModel::parse(&source).expect("parse");
    assert_eq!(raw.active_style, None, "premise: no active style resolves");
    let m = model(&source);
    let (out, notes) = at_own(&m);
    let kept = current(&out) == current(&source);
    assert!(
        kept || replaced(&notes, CarriedFamily::WorkingStyle) >= 1,
        "written {:?}, held {:?}, {notes:?}",
        current(&out),
        current(&source)
    );
}

/// A file whose current style's record has a name of its own.
fn own_name(file: &str) -> Vec<u8> {
    let source = renamed(&corpus_bytes(file));
    let (out, _) = at_own(&model(&source));
    assert_eq!(current(&out), current(&source), "premise: kept as read");
    source
}

#[test]
fn renaming_the_active_style_reaches_a_current_style_of_its_own_name() {
    let source = own_name(BASE);
    let mut m = model(&source);
    let active = m.active_style().expect("an active style");
    m.style_mut(active).unwrap().set_name("another").unwrap();
    let (out, notes) = at_own(&m);
    let at = m.styles().position(|s| s == active).unwrap();
    assert_eq!(
        field(&current(&out), "Style17.name"),
        field(&saved_styles(&out)[at], "Style17.name")
    );
    assert!(
        replaced(&notes, CarriedFamily::WorkingStyle) >= 1,
        "{notes:?}"
    );
}

#[test]
fn set_strokes_on_the_active_style_reaches_a_current_style_of_its_own_strokes() {
    // The current record's strokes made to differ from the active style's.
    let source = corpus_bytes(SKETCHY);
    let all = typed(&source);
    let id = current_id(&all);
    let path = "Style17.items[1013].strokes.numbers[0]";
    let LeafValue::Float(held) = value(&all, path, id) else {
        panic!("a number")
    };
    let source = patched_where(
        &source,
        &held.to_le_bytes(),
        &(held * 2.0).to_le_bytes(),
        |got| {
            current_id(got) == id
                && value(got, path, id) == &LeafValue::Float(held * 2.0)
                && got.iter().zip(&all).filter(|(a, b)| a != b).count() == 1
        },
    );

    let mut m = model(&source);
    let active = m.active_style().expect("an active style");
    let mut new: Strokes = m.style(active).unwrap().strokes().expect("strokes").clone();
    new.halo_length += 1;
    m.style_mut(active).unwrap().set_strokes(Some(new)).unwrap();
    let (out, notes) = at_own(&m);
    let at = m.styles().position(|s| s == active).unwrap();
    assert_eq!(strokes(&current(&out)), strokes(&saved_styles(&out)[at]));
    assert!(
        replaced(&notes, CarriedFamily::WorkingStyle) >= 1,
        "{notes:?}"
    );
}

// --------------------------------------------------------- the ledger rows

/// The remark of the row `name` of `docs/UNDECODED.md`, which
/// `tests/undecoded_ledger.rs` holds to the generated ledger.
fn remark(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/UNDECODED.md");
    let text = std::fs::read_to_string(path).expect("docs/UNDECODED.md");
    let start = format!("| {name} |");
    let line = text
        .lines()
        .find(|l| l.starts_with(&start))
        .unwrap_or_else(|| panic!("no row `{name}`"));
    let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
    cells.last().unwrap().to_string()
}

#[test]
fn the_ledger_lists_meta_0x70_as_undecoded() {
    let r = remark("meta 0x70");
    assert!(r.contains("undecoded"), "{r}");
}

#[test]
fn the_ledger_lists_the_kept_style_item_set() {
    let r = remark("style item set");
    assert!(r.contains("described") || r.contains("undecoded"), "{r}");
}

#[test]
fn the_ledger_lists_the_order_and_presence_of_the_option_sets() {
    let r = remark("option set order");
    assert!(r.contains("described") || r.contains("undecoded"), "{r}");
}
