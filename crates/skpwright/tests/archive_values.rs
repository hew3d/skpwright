//! Values of the 2021+ container that the model has no field for and the
//! writer works out, where a file holds another value (§16.4, §16.13).
//!
//! - A container's flags `0x139f` and box `0x13a0`: presence, flags and
//!   values as read, per container, while its geometry is as read; worked
//!   out after an edit. SketchUp remakes them, so no note counts them.
//! - The bits of a face's flags `0x07d3` that the reader does not name
//!   (`0x40`), per face, beside the bits the model holds.
//! - A text's `0x55fe`, and the absence of its `0x55ff`, per text.
//!
//! The last two are written as read while their owner is as read; an edited
//! owner gets the writer's own value and a note counts it.
//!
//! Everything here is read from written bytes, as typed leaves. A file is
//! written at its own build row (`ArchiveTarget::Build`), which a public
//! write at the file's own release follows (`own_row_write.rs`).
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;

use std::collections::BTreeMap;

use common::{corpus_bytes, model};
use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveTarget, Build};
use skpwright::{CarriedFamily, Model, Note, NoteKind, Release, WriteEnv};

/// The model's container and a definition's.
const ROOT: &str = "model.dat/01f4/01f6/1388";
const DEF: &str = "model.dat/01f4/01f9/1770/1771/157c/1388";

const FACE_FLAGS: &str = "138b/0dac/07d0/07d3";
const LEADER_WORD: &str = "1398/55f0/55fe";
const TEXT_TAIL: &str = "1398/55f0/55ff";
const FLAGS: &str = "139f";
/// The box, one path for each of its six numbers.
const BOX: [&str; 6] = [
    "13a0[0]", "13a0[1]", "13a0[2]", "13a0[3]", "13a0[4]", "13a0[5]",
];

const AXES: &str = "2027/j-attr-axes.skp";
const PAGE: &str = "2027/j-attr-page.skp";
const GROUP_HATCH: &str = "2027/g-group-hatch.skp";
const THUMBCAM: &str = "2027/g-def-thumbcam.skp";
const SUBTRACT: &str = "2027/proc-solid-subtract.skp";
const FORMULAS: &str = "2024/formulas.skp";
const ATTACHED: &str = "2027/h-text-attached.skp";
const TIMES: &str = "2025/attribute_bool_time_2025.skp";
const CLIP: &str = "2021/Clip2040_v1.skp";
const BLOC: &str = "2021/Bloc_parebaignoire_TO_STL.skp";
const HOUSE: &str = "2026/house.skp";
const ORDER: &str = "2026/annotation-order.skp";
const GENUINE: &str = "2025/genuine_annotations_2025.skp";
const AXES_MOVED: &str = "2026/component-axes-moved.skp";
const EXPORT: &str = "2024/test_export.skp";
const SNAP: &str = "2027/h-snap.skp";

// ---------------------------------------------------------------- the rows

/// What the source holds where the census finds a difference.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    /// A value the writer replaces.
    Value,
    /// Nothing, for some owner the writer gives the record to.
    Nothing,
}

/// The census rows of one field: its place below `ROOT` or `DEF`, what the
/// source holds there, and files that show it.
struct Row {
    container: &'static str,
    field: &'static [&'static str],
    held: Held,
    files: &'static [&'static str],
}

const fn row(
    container: &'static str,
    field: &'static [&'static str],
    held: Held,
    files: &'static [&'static str],
) -> Row {
    Row {
        container,
        field,
        held,
        files,
    }
}

const ROOT_FACE_FLAGS: Row = row(ROOT, &[FACE_FLAGS], Held::Value, &[AXES, PAGE]);
const DEF_FACE_FLAGS: Row = row(
    DEF,
    &[FACE_FLAGS],
    Held::Value,
    &[THUMBCAM, GROUP_HATCH, SUBTRACT],
);
const ROOT_LEADER_WORD: Row = row(
    ROOT,
    &[LEADER_WORD],
    Held::Value,
    &[FORMULAS, ATTACHED, AXES],
);
const ROOT_TEXT_TAIL: Row = row(ROOT, &[TEXT_TAIL], Held::Nothing, &[FORMULAS]);
const ROOT_FLAGS: Row = row(ROOT, &[FLAGS], Held::Value, &[TIMES, AXES]);
const DEF_FLAGS: Row = row(DEF, &[FLAGS], Held::Value, &[GROUP_HATCH, AXES]);
const ROOT_NO_BOX: Row = row(ROOT, &BOX, Held::Nothing, &[CLIP, BLOC]);
const DEF_NO_BOX: Row = row(DEF, &BOX, Held::Nothing, &[CLIP, BLOC, FORMULAS]);
const ROOT_BOX_VALUES: Row = row(
    ROOT,
    &BOX,
    Held::Value,
    &[ORDER, GENUINE, HOUSE, AXES_MOVED],
);
const DEF_BOX_VALUES: Row = row(DEF, &BOX, Held::Value, &[HOUSE, EXPORT, AXES_MOVED]);

/// The ten groups above are the thirty rows.
const ROWS: [&Row; 10] = [
    &ROOT_FACE_FLAGS,
    &DEF_FACE_FLAGS,
    &ROOT_LEADER_WORD,
    &ROOT_TEXT_TAIL,
    &ROOT_FLAGS,
    &DEF_FLAGS,
    &ROOT_NO_BOX,
    &DEF_NO_BOX,
    &ROOT_BOX_VALUES,
    &DEF_BOX_VALUES,
];

fn paths(row: &Row) -> Vec<String> {
    let field = |f: &&str| format!("{}/{f}", row.container);
    row.field.iter().map(field).collect()
}

/// Each file of `row` holds what the row says, and the census of it at its
/// own row finds no difference at the row's paths and no note of a replaced value.
fn kept(row: &Row) {
    for &file in row.files {
        let source = corpus_bytes(file);
        let census =
            census::census(&source, false, file).unwrap_or_else(|_| panic!("{file}: no census"));
        assert!(census.own_row, "{file}: not written at its own row");
        let replaced = NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField);
        assert!(
            !census.notes.contains(&replaced),
            "{file}: noted as replaced"
        );
        let all = leaves(&source).expect("leaves");
        for path in paths(row) {
            let held = all.iter().filter(|l| l.path == path).count();
            if row.held == Held::Value {
                assert!(held > 0, "{file}: no {path}");
            }
            let lost: Vec<_> = census.diffs.iter().filter(|d| d.path == path).collect();
            assert!(
                lost.is_empty(),
                "{file}: {} {path} differ, the first {:?}",
                lost.len(),
                lost[0]
            );
        }
    }
}

#[test]
fn the_rows_are_thirty() {
    let n: usize = ROWS.iter().map(|r| paths(r).len()).sum();
    assert_eq!(n, 30);
}

#[test]
fn faces_of_the_model_keep_their_unnamed_bits() {
    kept(&ROOT_FACE_FLAGS);
}

#[test]
fn faces_of_definitions_keep_their_unnamed_bits() {
    kept(&DEF_FACE_FLAGS);
}

#[test]
fn texts_keep_their_leader_word() {
    kept(&ROOT_LEADER_WORD);
}

#[test]
fn a_text_without_the_last_record_gets_none() {
    kept(&ROOT_TEXT_TAIL);
}

#[test]
fn the_model_keeps_its_container_flags() {
    kept(&ROOT_FLAGS);
}

#[test]
fn definitions_keep_their_container_flags() {
    kept(&DEF_FLAGS);
}

#[test]
fn the_model_stored_without_a_box_gets_none() {
    kept(&ROOT_NO_BOX);
}

#[test]
fn definitions_stored_without_a_box_get_none() {
    kept(&DEF_NO_BOX);
}

#[test]
fn the_model_keeps_its_box() {
    kept(&ROOT_BOX_VALUES);
}

#[test]
fn definitions_keep_their_boxes() {
    kept(&DEF_BOX_VALUES);
}

/// Every file under `corpus/`, not only the ones the rows name.
#[test]
fn no_corpus_file_loses_one_of_these_values() {
    let paths: Vec<String> = ROWS.iter().flat_map(|r| paths(r)).collect();
    let root = census::corpus_root();
    let mut lost: BTreeMap<String, usize> = BTreeMap::new();
    for f in census::skp_files(&root) {
        let name = f.strip_prefix(&root).unwrap_or(&f).display().to_string();
        let bytes = std::fs::read(&f).expect("read a corpus file");
        let Ok(c) = census::census(&bytes, false, &name) else {
            continue;
        };
        for d in &c.diffs {
            if d.class == census::Class::Loss && paths.contains(&d.path) {
                *lost.entry(d.path.clone()).or_default() += 1;
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

// ------------------------------------------------- while the owner is as read

/// `m` written at the build row of `file`.
fn write(m: &RawModel, file: &str) -> (Vec<u8>, Vec<Note>) {
    let build = Build::of_model(&model(file)).unwrap_or_else(|| panic!("{file}: no row"));
    m.to_archive_with(ArchiveTarget::Build(build), WriteEnv::new(0, 0))
        .unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn undecoded(notes: &[Note]) -> usize {
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField);
    let found: Vec<_> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(found.len() <= 1, "{found:?}");
    found.first().map_or(0, |n| n.count().expect("a count"))
}

fn at(bytes: &[u8], path: &str) -> Vec<Leaf> {
    let all = leaves(bytes).expect("leaves").into_iter();
    all.filter(|l| l.path == path).collect()
}

fn int(l: &Leaf) -> u64 {
    match l.value {
        LeafValue::Int(i) => i as u64,
        ref other => panic!("{}: {other:?}", l.path),
    }
}

/// The integers at `path`, by owner.
fn ints(bytes: &[u8], path: &str) -> BTreeMap<u32, u64> {
    let found = at(bytes, path).into_iter();
    found
        .map(|l| (l.owner.expect("an owner"), int(&l)))
        .collect()
}

/// The boxes of the containers at `container`, by owner (0 for the model).
fn boxes(bytes: &[u8], container: &str) -> BTreeMap<u32, [u64; 6]> {
    let mut out = BTreeMap::new();
    for (k, field) in BOX.iter().enumerate() {
        for l in at(bytes, &format!("{container}/{field}")) {
            let LeafValue::Float(v) = l.value else {
                panic!("{}: not a float", l.path)
            };
            out.entry(l.owner.unwrap_or(0)).or_insert([0; 6])[k] = v.to_bits();
        }
    }
    out
}

/// The model's run moved along x, `metres`; every other run as read.
fn move_model(m: &mut RawModel, metres: f64) {
    let run = (m.geometry.iter_mut())
        .find(|r| r.def_index.is_none() && !r.mesh.vertices.is_empty())
        .expect("vertices among the model's own entities");
    for v in &mut run.mesh.vertices {
        v[0] += metres;
    }
}

#[test]
fn an_edit_that_moves_nothing_keeps_the_boxes() {
    let source = corpus_bytes(HOUSE);
    let mut m = model(HOUSE);
    m.definitions[0].name.push('x');
    let (bytes, _) = write(&m, HOUSE);
    for container in [ROOT, DEF] {
        assert_eq!(boxes(&bytes, container), boxes(&source, container));
    }
}

#[test]
fn moving_the_model_leaves_the_definitions_boxes_as_read() {
    let source = corpus_bytes(ORDER);
    let mut m = model(ORDER);
    let unedited = write(&m, ORDER);
    move_model(&mut m, 100.0);
    let (bytes, notes) = write(&m, ORDER);
    assert_eq!(boxes(&bytes, DEF), boxes(&source, DEF));
    assert_ne!(boxes(&bytes, ROOT), boxes(&source, ROOT));
    assert_eq!(undecoded(&notes), undecoded(&unedited.1));
}

/// The box that was read does not outlive the geometry it was read with.
#[test]
fn a_moved_model_gets_a_box_around_it() {
    let mut m = model(ORDER);
    move_model(&mut m, 100.0);
    let (bytes, _) = write(&m, ORDER);
    let top = f64::from_bits(boxes(&bytes, ROOT)[&0][3]);
    assert!(top > 3900.0, "{top}");
}

/// Nor does the box of a container that places what moved.
#[test]
fn moved_definitions_leave_no_stale_box_on_the_model() {
    let mut m = model(HOUSE);
    for run in m.geometry.iter_mut().filter(|r| r.def_index.is_some()) {
        for v in &mut run.mesh.vertices {
            v[0] += 1000.0;
        }
    }
    let (bytes, _) = write(&m, HOUSE);
    let far = (boxes(&bytes, ROOT)[&0].iter())
        .map(|&b| f64::from_bits(b).abs())
        .fold(0.0, f64::max);
    assert!(far > 30_000.0, "{far}");
}

/// The model of `j-attr-axes.skp` is stored with bit 0 clear and no edit
/// keeps that once its geometry differs.
#[test]
fn a_moved_model_gets_the_derived_flag() {
    let mut m = model(AXES);
    move_model(&mut m, 1.0);
    let (bytes, _) = write(&m, AXES);
    let flags = at(&bytes, &format!("{ROOT}/{FLAGS}"));
    assert_eq!(int(&flags[0]) & 1, 1);
    assert_eq!(boxes(&bytes, ROOT).len(), 1);
}

#[test]
fn a_hidden_face_keeps_its_unnamed_bits() {
    let path = format!("{DEF}/{FACE_FLAGS}");
    let source = ints(&corpus_bytes(SUBTRACT), &path);
    let (&pid, _) = (source.iter().find(|(_, &v)| v == 0x46)).expect("a face with 0x40");
    let mut m = model(SUBTRACT);
    let face = (m.geometry.iter_mut())
        .flat_map(|r| r.mesh.faces.iter_mut())
        .find(|f| f.pid == pid)
        .expect("the face");
    face.hidden = true;
    let written = ints(&write(&m, SUBTRACT).0, &path);
    let mut expected = source.clone();
    expected.insert(pid, 0x47);
    assert_eq!(written, expected);
}

#[test]
fn a_moved_face_drops_its_unnamed_bits_with_a_note() {
    let (root, def) = (
        format!("{ROOT}/{FACE_FLAGS}"),
        format!("{DEF}/{FACE_FLAGS}"),
    );
    let source = corpus_bytes(PAGE);
    let mut m = model(PAGE);
    let unedited = write(&m, PAGE);
    move_model(&mut m, 1.0);
    let (bytes, notes) = write(&m, PAGE);
    assert!(ints(&source, &root).values().any(|&v| v == 0x46));
    assert!(ints(&bytes, &root).values().all(|&v| v & 0x40 == 0));
    assert_eq!(ints(&bytes, &def), ints(&source, &def));
    assert!(undecoded(&notes) > undecoded(&unedited.1));
}

#[test]
fn an_edited_text_writes_the_writers_records_with_a_note() {
    let (word, tail) = (
        format!("{ROOT}/{LEADER_WORD}"),
        format!("{ROOT}/{TEXT_TAIL}"),
    );
    let source = ints(&corpus_bytes(FORMULAS), &word);
    let mut m = model(FORMULAS);
    let unedited = write(&m, FORMULAS);
    let text = (m.texts.iter_mut())
        .find(|t| source.get(&t.pid) == Some(&0) && t.leader_hidden)
        .expect("a hidden leader stored with 0");
    text.content.push('x');
    let pid = text.pid;
    let (bytes, notes) = write(&m, FORMULAS);
    let mut expected = source.clone();
    expected.insert(pid, 1);
    assert_eq!(ints(&bytes, &word), expected);
    let with_tail: Vec<_> = at(&bytes, &tail).iter().filter_map(|l| l.owner).collect();
    assert_eq!(with_tail, [pid], "0x55ff");
    assert!(undecoded(&notes) > undecoded(&unedited.1));
}

// ------------------------------------------- at another row than the file's

/// `m` written at the public row of `release`.
fn write_for(m: &RawModel, release: Release) -> (Vec<u8>, Vec<Note>) {
    let build = Build::of_release(release).expect("an archive release");
    m.to_archive_with(ArchiveTarget::Build(build), WriteEnv::new(0, 0))
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
}

/// The integers of the field whose path ends in `end`, in any container, by
/// the container or entity path and owner (0 for the model).
fn every(bytes: &[u8], end: &str) -> BTreeMap<(String, u32), u64> {
    let found = leaves(bytes).expect("leaves").into_iter();
    found
        .filter(|l| l.path.ends_with(end))
        .map(|l| ((l.path.clone(), l.owner.unwrap_or(0)), int(&l)))
        .collect()
}

/// A container stored without `0x139f` and written where the row stores
/// flags gets them worked out. No committed save without the flags holds a
/// box, so every live container gets a derived one and no other gets any.
fn flags_and_boxes_are_derived(file: &str) {
    let source = corpus_bytes(file);
    assert!(every(&source, "1388/139f").is_empty(), "{file}: has flags");
    for container in [ROOT, DEF] {
        assert!(boxes(&source, container).is_empty(), "{file}: has a box");
    }
    // Every run moved: nothing is as read, so flags and boxes are all
    // worked out. Which containers are live does not depend on the move.
    let mut moved = model(file);
    for run in &mut moved.geometry {
        for v in &mut run.mesh.vertices {
            v[0] += 1.0;
        }
    }
    for release in [Release::R2024, Release::R2026] {
        let (bytes, notes) = write_for(&model(file), release);
        let derived = write_for(&moved, release).0;
        let flags = every(&bytes, "1388/139f");
        assert_eq!(flags, every(&derived, "1388/139f"), "{file} {release:?}");
        for container in [ROOT, DEF] {
            let path = format!("{container}/{FLAGS}");
            let live: Vec<u32> = (flags.iter())
                .filter(|((p, _), &v)| *p == path && v & 1 == 1)
                .map(|((_, owner), _)| *owner)
                .collect();
            assert!(!live.is_empty(), "{file} {release:?}: {path}");
            let held: Vec<u32> = boxes(&bytes, container).keys().copied().collect();
            assert_eq!(held, live, "{file} {release:?}: a box where live");
        }
        assert_eq!(undecoded(&notes), 0, "{file} {release:?}: {notes:?}");
    }
}

#[test]
fn clip_gets_flags_and_a_box_where_live() {
    flags_and_boxes_are_derived(CLIP);
}

#[test]
fn bloc_gets_flags_and_a_box_where_live() {
    flags_and_boxes_are_derived(BLOC);
}

/// A box held by a container without `0x139f` is a value as read. No
/// committed save has one: the source here is `house.skp` written at the
/// 2021 row, which stores no flags and keeps the boxes as read.
#[test]
fn a_box_read_without_flags_is_written_as_read() {
    let (old, _) = write_for(&model(HOUSE), Release::R2021);
    assert!(every(&old, "1388/139f").is_empty(), "the 2021 row");
    for container in [ROOT, DEF] {
        let original = boxes(&corpus_bytes(HOUSE), container);
        assert_eq!(boxes(&old, container), original, "as read at 2021");
    }
    let read = RawModel::parse(&old).expect("read back");
    for release in [Release::R2024, Release::R2026] {
        let (bytes, notes) = write_for(&read, release);
        for container in [ROOT, DEF] {
            let path = format!("{container}/{FLAGS}");
            let flags = every(&bytes, "1388/139f");
            let written = boxes(&bytes, container);
            for (owner, b) in boxes(&old, container) {
                assert_eq!(flags[&(path.clone(), owner)] & 1, 1, "{release:?}");
                assert_eq!(written.get(&owner), Some(&b), "{release:?} {owner}");
            }
        }
        assert_eq!(undecoded(&notes), 0, "{release:?}: {notes:?}");
    }
}

/// Face bit `0x40` is in saves of 2027 only, and is written at their rows.
#[test]
fn unnamed_face_bits_are_left_out_before_2027_with_a_note() {
    let marked = |bytes: &[u8]| {
        let faces = every(bytes, FACE_FLAGS).into_values();
        faces.filter(|v| v & 0x40 != 0).count()
    };
    let m = model(PAGE);
    let (bytes, notes) = write(&m, PAGE);
    let held = marked(&corpus_bytes(PAGE));
    assert_eq!((held, marked(&bytes)), (3, 3));
    let own = undecoded(&notes);
    for release in [Release::R2021, Release::R2026] {
        let (bytes, notes) = write_for(&m, release);
        assert_eq!(marked(&bytes), 0, "{release:?}");
        assert_eq!(undecoded(&notes), own + held, "{release:?}");
    }
}

/// The absence of `0x55ff` is kept at the file's own build row only. The
/// word `0x55fe` is written as read at any row: files of 2024 and of 2027
/// hold one that differs from the derivation.
#[test]
fn a_text_without_the_last_record_gets_it_at_another_row() {
    let (word, tail) = (
        format!("{ROOT}/{LEADER_WORD}"),
        format!("{ROOT}/{TEXT_TAIL}"),
    );
    let source = ints(&corpus_bytes(FORMULAS), &word);
    assert_eq!(source.len(), 4);
    let m = model(FORMULAS);
    let (bytes, notes) = write(&m, FORMULAS);
    assert!(at(&bytes, &tail).is_empty(), "own row");
    let own = undecoded(&notes);
    // The public row of 2024 is not the build this file was saved by.
    for release in [Release::R2024, Release::R2025] {
        let (bytes, notes) = write_for(&m, release);
        assert_eq!(at(&bytes, &tail).len(), 4, "{release:?}");
        assert_eq!(ints(&bytes, &word), source, "{release:?}");
        assert_eq!(undecoded(&notes), own + 4, "{release:?}");
    }
}

/// Snaps are entities of their container. A row that holds none writes a
/// container of nothing but snaps as the empty container it is.
#[test]
fn a_container_of_snaps_only_is_written_empty_before_2027() {
    let mut m = model(SNAP);
    assert!(m.features.snaps.iter().all(|s| s.definition.is_none()));
    let run = (m.geometry.iter_mut())
        .find(|r| r.def_index.is_none())
        .expect("the model's run");
    run.mesh = Default::default();
    run.curves.clear();
    run.placed.clear();
    run.images.clear();
    run.sections.clear();
    run.active_section = None;
    run.guide_points.clear();
    run.polylines.clear();
    run.relationships.clear();
    m.instances.clear();
    m.guides.retain(|x| x.def_index.is_some());
    m.texts.retain(|x| x.def_index.is_some());
    m.dimensions.retain(|x| x.def_index.is_some());
    m.radial_dimensions.retain(|x| x.def_index.is_some());
    let flags = format!("{ROOT}/{FLAGS}");
    let listed = |bytes: &[u8]| {
        let prefix = format!("{ROOT}/138e");
        let all = leaves(bytes).expect("leaves");
        all.iter().any(|l| l.path.starts_with(&prefix))
    };
    let only_snaps = write(&m, SNAP).0;
    assert!(listed(&only_snaps), "the snap is listed");
    assert_eq!(int(&at(&only_snaps, &flags)[0]) & 1, 1);
    let read = RawModel::parse(&only_snaps).expect("read back");
    let (bytes, _) = write_for(&read, Release::R2026);
    assert!(!listed(&bytes), "nothing is left to list");
    assert_eq!(int(&at(&bytes, &flags)[0]) & 1, 0);
    assert!(boxes(&bytes, ROOT).is_empty());
}

// ------------------------------------------------- an owner that changes id

/// A model in which the first edge of the first run that has one has the id
/// `pid` too, so that [`Model::make_persistent_ids_unique`] has to give one of the
/// two holders a new one.
fn shared_with_an_edge(file: &str, pid: u32) -> Model {
    let mut raw = model(file);
    let run = (raw.geometry.iter_mut())
        .find(|r| !r.mesh.edges.is_empty())
        .expect("an edge");
    run.mesh.edges[0].pid = pid;
    Model::from_raw(raw)
}

#[test]
fn a_face_given_a_new_id_keeps_its_unnamed_bits() {
    let path = format!("{DEF}/{FACE_FLAGS}");
    let source = ints(&corpus_bytes(SUBTRACT), &path);
    let (&pid, _) = (source.iter().find(|(_, &v)| v == 0x46)).expect("a face with 0x40");
    let unedited = write(&model(SUBTRACT), SUBTRACT);
    let mut m = shared_with_an_edge(SUBTRACT, pid);
    assert_eq!(m.make_persistent_ids_unique(), 1);
    let raw = m.into_raw();
    let held = |p: u32| {
        let mut faces = raw.geometry.iter().flat_map(|r| &r.mesh.faces);
        faces.any(|f| f.pid == p)
    };
    assert!(!held(pid), "the face is the holder that changes");
    let (bytes, notes) = write(&raw, SUBTRACT);
    let written = ints(&bytes, &path);
    let new: Vec<_> = written.keys().filter(|k| !source.contains_key(k)).collect();
    assert_eq!(new.len(), 1, "{new:?}");
    assert_eq!(written[new[0]], 0x46);
    assert_eq!(undecoded(&notes), undecoded(&unedited.1));
}

/// Two texts that share an id: the later one keeps it, so the first gets a
/// new one with everything else as read. The later one is no longer as read,
/// having been given the id here, and counts.
#[test]
fn a_text_given_a_new_id_keeps_its_records() {
    let (word, tail) = (
        format!("{ROOT}/{LEADER_WORD}"),
        format!("{ROOT}/{TEXT_TAIL}"),
    );
    let source = ints(&corpus_bytes(FORMULAS), &word);
    let unedited = write(&model(FORMULAS), FORMULAS);
    let mut raw = model(FORMULAS);
    let pid = raw.texts[0].pid;
    assert_eq!(source[&pid], 0);
    raw.texts.last_mut().expect("a text").pid = pid;
    let mut m = Model::from_raw(raw);
    assert_eq!(m.make_persistent_ids_unique(), 1);
    let raw = m.into_raw();
    assert_ne!(raw.texts[0].pid, pid, "the first text changes");
    let new = raw.texts[0].pid;
    let (bytes, notes) = write(&raw, FORMULAS);
    assert_eq!(ints(&bytes, &word)[&new], 0);
    let with_tail: Vec<_> = at(&bytes, &tail).iter().filter_map(|l| l.owner).collect();
    assert_eq!(with_tail, [pid], "0x55ff");
    assert_eq!(undecoded(&notes), undecoded(&unedited.1) + 1);
}
