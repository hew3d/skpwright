//! Content of a 2021+ file that the reader does not recognize (design D8).
//!
//! A record of `model.dat` at file level (a child of the top record
//! `0x01f4`, or of a settings section directly under it), a record of
//! `meta/meta.dat` and an archive entry whose name matches no pattern are
//! carried at model level. A carried
//! record is written after every known child of its parent, a carried entry
//! last before `model.dat`, each in the order read. They are written back
//! when the target row is the source's row or one of a higher
//! model revision. At an older row or a stream release they are dropped and
//! counted under `CarriedValueReplaced(FileLevelRecord)` or
//! `CarriedValueReplaced(ArchiveEntry)` (D9), and so are all of them when the
//! write renumbers a persistent id read from the file. Anywhere else, the
//! next-id section `0x01f5` and the sections that list objects
//! included, an unknown record is one `Diagnostic::Skipped`, and a write of the model gets the
//! `ReadInPart` note and one `UnreadRecords` note with the count. A known
//! record of a length its tag never has (`0x13a0` not 48 bytes) is not
//! unrecognized content: it is read with no diagnostic, written back while
//! the geometry of its run is as read, and derived after an edit.
//!
//! The probes are made as the web probes of D8 were made, from
//! `corpus/2027/n-style-edge-colour-restored.skp`, and are recorded in
//! `probes/manifest.json`.
#![cfg(feature = "unstable")]

mod common;

use std::path::{Path, PathBuf};

use common::{corpus_bytes, sha256};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Body, Build, Record};
use skpwright::{
    CarriedFamily, Container, Diagnostic, Entities, Model, Note, NoteKind, Release, WriteEnv,
    WriteOptions,
};

const ENV: WriteEnv = WriteEnv::new(1_700_000_000, 7);

/// The source of the D8 probes: the smallest file of `corpus/2027`.
const SOURCE: &str = "2027/n-style-edge-colour-restored.skp";

const ENTRY: &str = "extra/unknown.bin";
const UNKNOWN: u16 = 0x7fff;
const PAYLOAD: [u8; 4] = [1, 2, 3, 4];
/// A second unknown tag, below every known section, and a second entry whose
/// name sorts after [`ENTRY`].
const LOW: u16 = 0x0002;
const LOW_PAYLOAD: [u8; 3] = [9, 8, 7];
const SECOND_ENTRY: &str = "zz/second.bin";

const TOP: u16 = 0x01f4;
const CAMERA: [u16; 1] = [0x01fa];
const CAMERA_RECORD: [u16; 2] = [0x01fa, 0x34bc];
const ROOT: [u16; 2] = [0x01f6, 0x1388];
const ROOT_FACES: [u16; 3] = [0x01f6, 0x1388, 0x138b];
const BOX: u16 = 0x13a0;
const META: &str = "meta/meta.dat";
/// The next persistent id, and the sections that hold lists of objects:
/// materials, layers, definitions, styles and scenes.
const NOT_SETTINGS: [(u16, &str); 6] = [
    (0x01f5, "next id"),
    (0x01f7, "materials"),
    (0x01f8, "layers"),
    (0x01f9, "definitions"),
    (0x0206, "styles"),
    (0x0207, "scenes"),
];
/// A small file of `corpus/2027` whose root container holds a box.
const BOXED: &str = "2027/n-text-leader-viewbased.skp";

fn entry_bytes() -> Vec<u8> {
    (0u8..16).collect()
}

fn source() -> Vec<u8> {
    corpus_bytes(SOURCE)
}

/// `file` with the entry `extra/unknown.bin` of 16 bytes added: the probe
/// `d8-entry`.
fn with_entry(file: &[u8]) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(file).expect("an archive file");
    doc.set_entry(ENTRY, entry_bytes());
    doc.write().expect("written")
}

/// `file` with `rec` added as the last child of the record at `path` under
/// `0x01f4` (the top record itself for an empty path).
fn with_record(file: &[u8], path: &[u16], rec: Record) -> Vec<u8> {
    with_tree(file, |top| {
        let parent = if path.is_empty() {
            top
        } else {
            top.path_mut(path).expect("the parent record")
        };
        parent
            .children_mut()
            .expect("the parent is a container")
            .push(rec);
    })
}

/// `file` with its record tree changed by `edit`.
fn with_tree(file: &[u8], edit: impl FnOnce(&mut Record)) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(file).expect("an archive file");
    let mut top = doc.tree().expect("the record tree");
    assert_eq!(top.tag, TOP);
    edit(&mut top);
    doc.set_tree(&top);
    doc.write().expect("written")
}

/// The probe `d8-record`: a leaf `0x7fff` of 4 bytes, last under `0x01f4`.
fn with_top_record(file: &[u8]) -> Vec<u8> {
    with_record(file, &[], Record::leaf(UNKNOWN, PAYLOAD.to_vec()))
}

fn tree(file: &[u8]) -> Record {
    ArchiveDocument::open(file)
        .expect("an archive file")
        .tree()
        .expect("the record tree")
}

fn doc(file: &[u8]) -> ArchiveDocument {
    ArchiveDocument::open(file).expect("an archive file")
}

/// Every record of the tree under `rec`, depth first, with its parent's tag.
fn walk<'a>(rec: &'a Record, parent: u16, out: &mut Vec<(u16, &'a Record)>) {
    out.push((parent, rec));
    if let Body::Kids(kids) = &rec.body {
        for k in kids {
            walk(k, rec.tag, out);
        }
    }
}

/// The records of tag `0x7fff` anywhere in `file`'s tree.
fn unknown_records(file: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let top = tree(file);
    let mut all = Vec::new();
    walk(&top, 0, &mut all);
    all.into_iter()
        .filter(|(_, r)| r.tag == UNKNOWN)
        .map(|(p, r)| (p, r.bytes().unwrap_or_default().to_vec()))
        .collect()
}

/// `rec` with every direct child of tag `tag` removed.
fn without(rec: &Record, tag: u16) -> Record {
    let mut r = rec.clone();
    r.remove(tag);
    r
}

fn parse(file: &[u8]) -> Model {
    Model::parse(file).expect("the file reads")
}

/// A write at the file's own release: for a 2021+ file, at its own row.
fn own_write(file: &[u8]) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().env(ENV).unchecked();
    let w = parse(file).to_bytes(&options).expect("written");
    (w.bytes, w.notes)
}

fn write_at(file: &[u8], release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(ENV).unchecked();
    let w = parse(file).to_bytes(&options).expect("written");
    (w.bytes, w.notes)
}

fn write_at_row(file: &[u8], build: Build) -> (Vec<u8>, Vec<Note>) {
    RawModel::parse(file)
        .expect("the file reads")
        .to_archive_with(ArchiveTarget::Build(build), ENV)
        .expect("written")
}

/// The label and revision a write at `build` declares.
fn row_of(build: Build) -> (String, u16) {
    let raw = Model::new().into_raw();
    let (bytes, _) = raw
        .to_archive_with(ArchiveTarget::Build(build), ENV)
        .expect("a built model writes at every row");
    let back = RawModel::parse(&bytes).expect("reads back");
    (back.version.clone(), back.revision().expect("a revision"))
}

/// The row labelled `label` at `revision`.
fn row(label: &str, revision: u16) -> Build {
    Build::rows()
        .iter()
        .copied()
        .find(|b| row_of(*b) == (label.to_string(), revision))
        .unwrap_or_else(|| panic!("no row {label} at revision {revision}"))
}

fn count_of(notes: &[Note], kind: NoteKind) -> Option<Option<usize>> {
    let all: Vec<&Note> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(
        all.len() <= 1,
        "more than one note of kind {kind:?}: {all:?}"
    );
    all.first().map(|n| n.count())
}

const FILE_LEVEL: NoteKind = NoteKind::CarriedValueReplaced(CarriedFamily::FileLevelRecord);
const ARCHIVE_ENTRY: NoteKind = NoteKind::CarriedValueReplaced(CarriedFamily::ArchiveEntry);

/// The notes D8 adds, none of which a write that keeps everything gets.
fn d8_notes(notes: &[Note]) -> Vec<&Note> {
    notes
        .iter()
        .filter(|n| {
            matches!(n.kind(), NoteKind::ReadInPart | NoteKind::UnreadRecords)
                || n.kind() == FILE_LEVEL
                || n.kind() == ARCHIVE_ENTRY
        })
        .collect()
}

/// The `Skipped` diagnostics of unknown records.
fn unknown_skips(m: &Model) -> Vec<String> {
    m.diagnostics()
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Skipped { class, .. } if class.starts_with("unknown ") => {
                Some(class.clone())
            }
            _ => None,
        })
        .collect()
}

/// `written` holds the entries of `control` in their order, each with the
/// same content, plus `extra/unknown.bin` with its 16 bytes, last before
/// `model.dat`.
fn holds_the_entry_and_nothing_else(written: &[u8], control: &[u8], what: &str) {
    let (w, c) = (doc(written), doc(control));
    assert_eq!(
        w.entry(ENTRY),
        Some(entry_bytes().as_slice()),
        "{what}: the entry as read"
    );
    assert!(
        w.entry_names().ends_with(&[ENTRY, "model.dat"]),
        "{what}: not last before model.dat: {:?}",
        w.entry_names()
    );
    let names: Vec<&str> = w
        .entry_names()
        .into_iter()
        .filter(|n| *n != ENTRY)
        .collect();
    assert_eq!(names, c.entry_names(), "{what}: the other entries");
    for n in names {
        assert!(w.entry(n) == c.entry(n), "{what}: {n} differs");
    }
}

/// `written` holds no `extra/unknown.bin`.
fn holds_no_entry(written: &[u8], what: &str) {
    if let Ok(d) = ArchiveDocument::open(written) {
        assert_eq!(d.entry(ENTRY), None, "{what}: the entry is written");
    }
}

// ------------------------------------------------------------- the probes

fn manifest() -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../probes/manifest.json");
    let text = std::fs::read_to_string(path).expect("probes/manifest.json");
    serde_json::from_str(&text).expect("json")
}

fn probe<'a>(manifest: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    manifest["probes"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no probe {name} in probes/manifest.json"))
}

/// The three D8 probes are the files these tests make, the web app opened
/// each with no dialog, and its download, committed beside the manifest,
/// reads whole with neither addition: SketchUp drops both on a save, which
/// is recorded and changes nothing (D8).
#[test]
fn the_d8_probes_are_recorded_in_the_manifest() {
    let m = manifest();
    let src = source();
    for (name, bytes) in [
        ("d8-control-latest", src.clone()),
        ("d8-entry-latest", with_entry(&src)),
        ("d8-record-latest", with_top_record(&src)),
        ("d8-meta-latest", with_meta_record(&src)),
    ] {
        let p = probe(&m, name);
        assert_eq!(p["release"], "latest", "{name}");
        assert_eq!(
            p["sha256"],
            sha256(&bytes).as_str(),
            "{name}: not the probe"
        );
        assert_eq!(p["bytes"], bytes.len(), "{name}");
        let web = &p["observations"]["web"];
        assert_eq!(web["run"], true, "{name}");
        assert_eq!(web["opened"], true, "{name}");
        assert_eq!(web["dialogs"], serde_json::json!([]), "{name}: a dialog");
        let Some(save) = web["save_file"].as_str() else {
            assert_eq!(web["effect"], "Kept", "{name}");
            continue;
        };
        assert_eq!(web["effect"], "Altered", "{name}");
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../probes")
            .join(save);
        let saved = std::fs::read(&path).expect("the committed save");
        assert_eq!(web["save_sha256"], sha256(&saved).as_str(), "{save}");
        let back = parse(&saved);
        assert!(
            back.diagnostics().is_empty(),
            "{save}: {:?}",
            back.diagnostics()
        );
        holds_no_entry(&saved, save);
        assert!(unknown_records(&saved).is_empty(), "{save}: holds 0x7fff");
        assert!(
            meta_records(&saved).iter().all(|(t, _)| *t != UNKNOWN),
            "{save}: meta.dat holds 0x7fff"
        );
    }
}

// --------------------------------------------- file level: carried, kept

#[test]
fn an_unknown_entry_keeps_its_addition_through_a_read_and_a_write() {
    let src = source();
    let file = with_entry(&src);
    let m = parse(&file);
    assert!(!m.read_in_part(), "{:?}", m.diagnostics());
    assert_eq!(
        m.diagnostics(),
        parse(&src).diagnostics(),
        "a carried entry gives no diagnostic"
    );
    let (written, notes) = own_write(&file);
    let (control, _) = own_write(&src);
    holds_the_entry_and_nothing_else(&written, &control, "own row");
    assert!(d8_notes(&notes).is_empty(), "{notes:?}");
    // Read again, it is carried again.
    let (again, _) = own_write(&written);
    holds_the_entry_and_nothing_else(&again, &control, "written twice");
}

#[test]
fn an_unknown_top_level_record_keeps_its_addition_through_a_read_and_a_write() {
    let src = source();
    let file = with_top_record(&src);
    let m = parse(&file);
    assert!(
        unknown_skips(&m).is_empty(),
        "a carried record gives no Skipped"
    );
    assert!(!m.read_in_part(), "{:?}", m.diagnostics());
    let (written, notes) = own_write(&file);
    assert!(d8_notes(&notes).is_empty(), "{notes:?}");
    let top = tree(&written);
    let last = top.children().last().expect("children");
    assert_eq!(last.tag, UNKNOWN, "the record is written last under 0x01f4");
    assert_eq!(last.bytes(), Some(PAYLOAD.as_slice()));
    assert_eq!(unknown_records(&written).len(), 1);
    // Nothing else of the file changes.
    let (control, _) = own_write(&src);
    assert!(
        without(&top, UNKNOWN) == tree(&control),
        "other records differ"
    );
    let (w, c) = (doc(&written), doc(&control));
    assert_eq!(w.entry_names(), c.entry_names());
    for n in c.entry_names().into_iter().filter(|n| *n != "model.dat") {
        assert!(w.entry(n) == c.entry(n), "{n} differs");
    }
}

/// A child of a settings section directly under `0x01f4` (the camera
/// section `0x01fa`, beside its `0x34bc`) is at file level.
#[test]
fn an_unknown_child_of_a_settings_section_is_carried() {
    let src = source();
    let file = with_record(&src, &CAMERA, Record::leaf(UNKNOWN, PAYLOAD.to_vec()));
    let m = parse(&file);
    assert!(unknown_skips(&m).is_empty(), "{:?}", m.diagnostics());
    assert!(!m.read_in_part(), "{:?}", m.diagnostics());
    assert_eq!(m.camera(), parse(&src).camera(), "the camera as read");
    let (written, notes) = own_write(&file);
    assert!(d8_notes(&notes).is_empty(), "{notes:?}");
    assert_eq!(
        unknown_records(&written),
        vec![(CAMERA[0], PAYLOAD.to_vec())]
    );
    let (control, _) = own_write(&src);
    let section = |f: &[u8]| tree(f).path(&CAMERA).expect("0x01fa").clone();
    assert!(
        without(&section(&written), UNKNOWN) == section(&control),
        "the section's other records differ"
    );
}

/// Several records of one parent are written after its known children in the
/// order read: not where they were, and not by tag.
#[test]
fn carried_records_follow_the_known_children_in_the_order_read() {
    let src = source();
    let file = with_tree(&src, |top| {
        let kids = top.children_mut().expect("the top record");
        kids.insert(1, Record::leaf(UNKNOWN, PAYLOAD.to_vec()));
        kids.insert(3, Record::leaf(LOW, LOW_PAYLOAD.to_vec()));
        let camera = top.path_mut(&CAMERA).expect("0x01fa");
        let kids = camera.children_mut().expect("a section");
        kids.insert(0, Record::leaf(UNKNOWN, PAYLOAD.to_vec()));
        kids.insert(1, Record::leaf(LOW, LOW_PAYLOAD.to_vec()));
    });
    let m = parse(&file);
    assert!(!m.read_in_part(), "{:?}", m.diagnostics());
    let (written, notes) = own_write(&file);
    assert!(d8_notes(&notes).is_empty(), "{notes:?}");
    let (control, _) = own_write(&src);
    let (top, control) = (tree(&written), tree(&control));
    for path in [&[] as &[u16], &CAMERA] {
        let of = |r: &Record| -> Record {
            if path.is_empty() {
                r.clone()
            } else {
                r.path(path).expect("the section").clone()
            }
        };
        let (got, want) = (of(&top), of(&control));
        let kids = got.children();
        assert_eq!(kids.len(), want.children().len() + 2, "{path:04x?}");
        let added: Vec<(u16, Option<&[u8]>)> = kids[kids.len() - 2..]
            .iter()
            .map(|r| (r.tag, r.bytes()))
            .collect();
        assert_eq!(
            added,
            vec![
                (UNKNOWN, Some(PAYLOAD.as_slice())),
                (LOW, Some(LOW_PAYLOAD.as_slice()))
            ],
            "{path:04x?}"
        );
    }
    // Read again, they are carried again, in the same order.
    let (again, _) = own_write(&written);
    assert!(tree(&again) == top, "written twice");
}

/// Carried entries are the last before `model.dat`, in the order read,
/// wherever the file had them.
#[test]
fn carried_entries_go_last_before_model_dat_in_the_order_read() {
    let src = source();
    let mut d = doc(&src);
    let held: Vec<(String, Vec<u8>)> = d
        .entry_names()
        .into_iter()
        .filter(|n| *n != "model.dat")
        .map(|n| (n.to_string(), d.entry(n).expect("an entry").to_vec()))
        .collect();
    for (name, _) in &held {
        d.remove_entry(name);
    }
    // One before every other entry, one after: neither in name order.
    d.set_entry(SECOND_ENTRY, LOW_PAYLOAD.to_vec());
    for (name, content) in held {
        d.set_entry(&name, content);
    }
    d.set_entry(ENTRY, entry_bytes());
    let file = d.write().expect("written");
    assert_eq!(doc(&file).entry_names()[0], SECOND_ENTRY, "the premise");

    let (written, notes) = own_write(&file);
    assert!(d8_notes(&notes).is_empty(), "{notes:?}");
    let w = doc(&written);
    assert!(
        w.entry_names()
            .ends_with(&[SECOND_ENTRY, ENTRY, "model.dat"]),
        "{:?}",
        w.entry_names()
    );
    assert_eq!(w.entry(SECOND_ENTRY), Some(LOW_PAYLOAD.as_slice()));
    assert_eq!(w.entry(ENTRY), Some(entry_bytes().as_slice()));
}

// ----------------------------------------- file level: stale after new ids

/// The persistent id record of the root's face `i`.
fn face_pid(top: &mut Record, i: usize) -> &mut Record {
    let faces = top.path_mut(&ROOT_FACES).expect("the root's faces");
    let face = &mut faces.children_mut().expect("a pool")[i];
    face.path_mut(&[0x07d0, 0x05dc, 0x05de]).expect("an id")
}

/// The source with two faces of one persistent id, two unknown file-level
/// records and an unknown entry.
fn with_a_duplicate_id_and_additions() -> Vec<u8> {
    let file = with_tree(&source(), |top| {
        let first = face_pid(top, 0).clone();
        *face_pid(top, 1) = first;
    });
    with_entry(&with_record(
        &with_top_record(&file),
        &CAMERA,
        Record::leaf(UNKNOWN, PAYLOAD.to_vec()),
    ))
}

/// Every carried record and entry is dropped and counted.
fn dropped_and_counted(written: &[u8], notes: &[Note], what: &str) {
    assert!(
        unknown_records(written).is_empty(),
        "{what}: a record is written"
    );
    holds_no_entry(written, what);
    assert_eq!(
        count_of(notes, FILE_LEVEL),
        Some(Some(2)),
        "{what}: {notes:?}"
    );
    assert_eq!(
        count_of(notes, ARCHIVE_ENTRY),
        Some(Some(1)),
        "{what}: {notes:?}"
    );
    assert_eq!(count_of(notes, NoteKind::UnreadRecords), None, "{what}");
    assert_eq!(count_of(notes, NoteKind::ReadInPart), None, "{what}");
    // The premise: the written file's faces have ids of their own.
    let mut top = tree(written);
    let (a, b) = (face_pid(&mut top, 0).clone(), face_pid(&mut top, 1).clone());
    assert!(a != b, "{what}: no id was renumbered");
}

/// An unknown record may hold an id, so a write that gives an entity read
/// from the file a new one writes no addition, at the file's own row too:
/// whether the writer renumbers a duplicate or the ids were made unique.
#[test]
fn a_write_that_renumbers_an_id_drops_the_additions_with_a_note() {
    let file = with_a_duplicate_id_and_additions();
    let (written, notes) = own_write(&file);
    dropped_and_counted(&written, &notes, "renumbered by the writer");

    let mut m = parse(&file);
    assert!(m.make_persistent_ids_unique() > 0, "the premise");
    let options = WriteOptions::new().env(ENV).unchecked();
    let w = m.to_bytes(&options).expect("written");
    dropped_and_counted(&w.bytes, &w.notes, "ids made unique");
}

/// A new entity's id is not one the file read: the additions stay.
#[test]
fn adding_an_entity_keeps_the_file_level_additions() {
    let file = with_entry(&with_top_record(&source()));
    let mut m = parse(&file);
    assert_eq!(m.make_persistent_ids_unique(), 0, "no id is shared");
    m.add_guide_point(Entities::Root, [10.0, 10.0, 10.0])
        .expect("an entity");
    let options = WriteOptions::new().env(ENV).unchecked();
    let w = m.to_bytes(&options).expect("written");
    assert!(d8_notes(&w.notes).is_empty(), "{:?}", w.notes);
    assert_eq!(doc(&w.bytes).entry(ENTRY), Some(entry_bytes().as_slice()));
    assert_eq!(unknown_records(&w.bytes), vec![(TOP, PAYLOAD.to_vec())]);
}

/// A file-level record or entry has no owner that an edit can change: an
/// edited model still writes them back at its own row.
#[test]
fn an_edited_model_keeps_the_file_level_additions() {
    let file = with_entry(&with_top_record(&source()));
    let mut m = parse(&file);
    let was = m.anti_aliased_textures().unwrap_or(false);
    m.set_anti_aliased_textures(Some(!was)).expect("an edit");
    let options = WriteOptions::new().env(ENV).unchecked();
    let w = m.to_bytes(&options).expect("written");
    assert!(d8_notes(&w.notes).is_empty(), "{:?}", w.notes);
    assert_eq!(doc(&w.bytes).entry(ENTRY), Some(entry_bytes().as_slice()));
    assert_eq!(unknown_records(&w.bytes), vec![(TOP, PAYLOAD.to_vec())]);
    assert_eq!(
        parse(&w.bytes).anti_aliased_textures(),
        Some(!was),
        "the edit"
    );
}

/// The smallest save of 2025 with a row of its own (revision 17), and the
/// row.
fn a_save_of_2025() -> (Vec<u8>, Build) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2025");
    let mut files: Vec<(u64, PathBuf)> = std::fs::read_dir(&dir)
        .expect("corpus/2025")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .map(|p| (std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0), p))
        .collect();
    files.sort();
    files
        .iter()
        .find_map(|(_, p)| {
            let bytes = std::fs::read(p).ok()?;
            let raw = RawModel::parse(&bytes).ok()?;
            Some((bytes, Build::of_model(&raw)?))
        })
        .expect("a 2025 save with a row of its own")
}

/// A save of an earlier revision, written at a row of a higher model
/// revision, keeps its file-level additions.
#[test]
fn a_write_at_a_row_of_a_higher_revision_keeps_the_additions() {
    let (src, own) = a_save_of_2025();
    let (_, revision) = row_of(own);
    let file = with_entry(&with_top_record(&src));
    for (what, (written, notes)) in [
        ("own row", write_at_row(&file, own)),
        ("2027", write_at(&file, Release::R2027)),
    ] {
        if what == "2027" {
            let back = RawModel::parse(&written).expect("reads back");
            assert!(
                back.revision() > Some(revision),
                "{what}: not a higher revision"
            );
        }
        assert!(d8_notes(&notes).is_empty(), "{what}: {notes:?}");
        assert_eq!(
            doc(&written).entry(ENTRY),
            Some(entry_bytes().as_slice()),
            "{what}"
        );
        assert_eq!(
            unknown_records(&written),
            vec![(TOP, PAYLOAD.to_vec())],
            "{what}"
        );
    }
}

// --------------------------------- file level: dropped, with a D9 note

/// At a row that is neither the source's nor of a higher model revision,
/// each addition is dropped and counted: `{26.2.0}` and `{25.0.634}` are of
/// a lower revision, and the web row `{27.0.0}` is another row of the same
/// revision.
#[test]
fn a_write_at_an_older_row_drops_the_additions_with_a_note() {
    let src = source();
    let record = with_top_record(&src);
    let entry = with_entry(&src);
    for build in [
        Build::of_release(Release::R2026).expect("a row"),
        Build::of_release(Release::R2025).expect("a row"),
        row("{27.0.0}", 18),
    ] {
        let what = format!("{:?}", row_of(build));
        let (written, notes) = write_at_row(&record, build);
        assert!(
            unknown_records(&written).is_empty(),
            "{what}: the record is written"
        );
        assert_eq!(
            count_of(&notes, FILE_LEVEL),
            Some(Some(1)),
            "{what}: {notes:?}"
        );
        assert_eq!(count_of(&notes, ARCHIVE_ENTRY), None, "{what}: {notes:?}");
        assert_eq!(count_of(&notes, NoteKind::UnreadRecords), None, "{what}");
        assert_eq!(count_of(&notes, NoteKind::ReadInPart), None, "{what}");
        let (written, notes) = write_at_row(&entry, build);
        holds_no_entry(&written, &what);
        assert_eq!(count_of(&notes, NoteKind::ReadInPart), None, "{what}");
        assert_eq!(
            count_of(&notes, ARCHIVE_ENTRY),
            Some(Some(1)),
            "{what}: {notes:?}"
        );
        assert_eq!(count_of(&notes, FILE_LEVEL), None, "{what}: {notes:?}");
    }
    // The public write at release 2026 is at the row `{26.2.0}`.
    let (_, notes) = write_at(&record, Release::R2026);
    assert_eq!(count_of(&notes, FILE_LEVEL), Some(Some(1)), "{notes:?}");
}

/// A stream release has no place for either addition.
#[test]
fn a_write_at_a_stream_release_drops_the_additions_with_a_note() {
    let src = source();
    // Two file-level records (one under 0x01f4, one under the camera
    // section) and one entry.
    let file = with_entry(&with_record(
        &with_top_record(&src),
        &CAMERA,
        Record::leaf(UNKNOWN, PAYLOAD.to_vec()),
    ));
    for release in [Release::R2017, Release::R2020, Release::R8] {
        let (written, notes) = write_at(&file, release);
        let back = parse(&written);
        assert_eq!(back.container(), Container::Stream, "{release:?}");
        assert_eq!(
            count_of(&notes, FILE_LEVEL),
            Some(Some(2)),
            "{release:?}: {notes:?}"
        );
        assert_eq!(
            count_of(&notes, ARCHIVE_ENTRY),
            Some(Some(1)),
            "{release:?}: {notes:?}"
        );
        assert_eq!(
            count_of(&notes, NoteKind::UnreadRecords),
            None,
            "{release:?}"
        );
        assert_eq!(count_of(&notes, NoteKind::ReadInPart), None, "{release:?}");
    }
    // The control gets neither note.
    let (_, notes) = write_at(&src, Release::R2017);
    assert!(d8_notes(&notes).is_empty(), "{notes:?}");
}

// ----------------------------------------- elsewhere: skipped, with notes

/// `file` read gives exactly one `Skipped` of an unknown record `0x7fff`,
/// and a write at each target gets `ReadInPart` and one `UnreadRecords`
/// note counting it, with the record in no written file.
fn skipped_once(file: &[u8], what: &str) {
    let m = parse(file);
    let skips = unknown_skips(&m);
    assert_eq!(skips.len(), 1, "{what}: {:?}", m.diagnostics());
    assert!(
        skips[0].ends_with(" record 0x7fff"),
        "{what}: class {:?}",
        skips[0]
    );
    assert!(m.read_in_part(), "{what}");
    for release in [Release::LATEST, Release::R2017] {
        let (written, notes) = write_at(file, release);
        assert_eq!(
            count_of(&notes, NoteKind::UnreadRecords),
            Some(Some(1)),
            "{what} at {release:?}: {notes:?}"
        );
        assert!(
            count_of(&notes, NoteKind::ReadInPart).is_some(),
            "{what} at {release:?}: {notes:?}"
        );
        assert_eq!(count_of(&notes, FILE_LEVEL), None, "{what} at {release:?}");
        if release == Release::LATEST {
            assert!(unknown_records(&written).is_empty(), "{what}: written back");
        }
    }
}

#[test]
fn an_unknown_record_inside_an_entity_is_skipped() {
    let file = with_tree(&source(), |top| {
        let faces = top.path_mut(&ROOT_FACES).expect("the root's faces");
        let face = faces
            .children_mut()
            .expect("a pool")
            .first_mut()
            .expect("a face");
        assert_eq!(face.tag, 0x0dac);
        face.children_mut()
            .expect("a face is a container")
            .push(Record::leaf(UNKNOWN, PAYLOAD.to_vec()));
    });
    skipped_once(&file, "inside a face");
    // Everything else of the face is read.
    let faces = |f: &[u8]| {
        let raw = RawModel::parse(f).expect("reads");
        raw.geometry
            .iter()
            .map(|g| g.mesh.faces.len())
            .sum::<usize>()
    };
    assert_eq!(faces(&file), faces(&source()), "faces");
}

/// A record inside a settings record (the camera `0x34bc`) is not at file
/// level.
#[test]
fn an_unknown_record_inside_a_settings_record_is_skipped() {
    let file = with_record(
        &source(),
        &CAMERA_RECORD,
        Record::leaf(UNKNOWN, PAYLOAD.to_vec()),
    );
    skipped_once(&file, "inside the camera record");
    assert_eq!(
        parse(&file).camera(),
        parse(&source()).camera(),
        "the camera as read"
    );
}

/// The entity container already reports an unknown child; its write now
/// counts it in `UnreadRecords`.
#[test]
fn an_unknown_entity_container_record_is_counted_on_write() {
    let file = with_record(&source(), &ROOT, Record::leaf(UNKNOWN, PAYLOAD.to_vec()));
    skipped_once(&file, "in the root entity container");
}

/// `0x01f5` holds the next id, and the other sections hold lists of objects:
/// none is a settings section, so an unknown child of one is not carried.
#[test]
fn an_unknown_child_of_a_section_that_is_not_settings_is_skipped() {
    for (tag, what) in NOT_SETTINGS {
        let file = with_record(&source(), &[tag], Record::leaf(UNKNOWN, PAYLOAD.to_vec()));
        skipped_once(&file, what);
    }
}

// ------------------------------------------- `meta.dat`: carried (R22.1)

/// The top record of `meta/meta.dat`.
const META_TOP: u16 = 0x0064;

/// The records `u16 tag | u32 length | payload` of `bytes`.
fn flat(bytes: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let (mut out, mut at) = (Vec::new(), 0);
    while at < bytes.len() {
        let tag = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let len = u32::from_le_bytes(bytes[at + 2..at + 6].try_into().expect("4 bytes")) as usize;
        out.push((tag, bytes[at + 6..at + 6 + len].to_vec()));
        at += 6 + len;
    }
    out
}

/// The children of the top record of `file`'s `meta/meta.dat`.
fn meta_records(file: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let d = doc(file);
    let top = flat(d.entry(META).expect("meta.dat"));
    assert_eq!(top.len(), 1);
    assert_eq!(top[0].0, META_TOP);
    flat(&top[0].1)
}

/// `file` with the children of the top record of `meta.dat` changed by `edit`.
fn with_meta(file: &[u8], edit: impl FnOnce(&mut Vec<(u16, Vec<u8>)>)) -> Vec<u8> {
    let mut kids = meta_records(file);
    edit(&mut kids);
    let record = |tag: u16, payload: &[u8]| {
        let mut r = tag.to_le_bytes().to_vec();
        r.extend((payload.len() as u32).to_le_bytes());
        r.extend(payload);
        r
    };
    let body: Vec<u8> = kids.iter().flat_map(|(t, b)| record(*t, b)).collect();
    let mut d = doc(file);
    d.set_entry(META, record(META_TOP, &body));
    d.write().expect("written")
}

/// The probe `d8-meta`: a record `0x7fff` of 4 bytes, last under the top
/// record of `meta/meta.dat`.
fn with_meta_record(file: &[u8]) -> Vec<u8> {
    with_meta(file, |kids| kids.push((UNKNOWN, PAYLOAD.to_vec())))
}

/// The unknown records of `file`'s `meta.dat`.
fn unknown_meta(file: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut all = meta_records(file);
    all.retain(|(t, _)| *t == UNKNOWN || *t == LOW);
    all
}

/// The web app opened the probe `d8-meta`, so an unknown record of
/// `meta.dat` is carried: no diagnostic, not read in part, and written after
/// every known record.
#[test]
fn an_unknown_meta_record_keeps_its_addition_through_a_read_and_a_write() {
    let src = source();
    let file = with_meta_record(&src);
    let m = parse(&file);
    assert_eq!(
        m.diagnostics(),
        parse(&src).diagnostics(),
        "a carried record gives no diagnostic"
    );
    assert!(!m.read_in_part(), "{:?}", m.diagnostics());
    assert_eq!(m.revision(), parse(&src).revision(), "the revision as read");
    let (written, notes) = own_write(&file);
    assert!(d8_notes(&notes).is_empty(), "{notes:?}");
    let (control, _) = own_write(&src);
    let mut kids = meta_records(&written);
    assert_eq!(kids.pop(), Some((UNKNOWN, PAYLOAD.to_vec())), "not last");
    assert_eq!(kids, meta_records(&control), "other records differ");
    let (again, _) = own_write(&written);
    assert_eq!(
        meta_records(&again),
        meta_records(&written),
        "written twice"
    );
}

/// Several unknown records of `meta.dat` follow the known ones in the order
/// read: not where they were, and not by tag.
#[test]
fn carried_meta_records_follow_the_known_ones_in_the_order_read() {
    let src = source();
    let file = with_meta(&src, |kids| {
        kids.insert(1, (UNKNOWN, PAYLOAD.to_vec()));
        kids.insert(3, (LOW, LOW_PAYLOAD.to_vec()));
    });
    let m = parse(&file);
    assert!(!m.read_in_part(), "{:?}", m.diagnostics());
    let (written, notes) = own_write(&file);
    assert!(d8_notes(&notes).is_empty(), "{notes:?}");
    let (control, _) = own_write(&src);
    let mut want = meta_records(&control);
    want.push((UNKNOWN, PAYLOAD.to_vec()));
    want.push((LOW, LOW_PAYLOAD.to_vec()));
    assert_eq!(meta_records(&written), want);
}

/// Kept at the source's row and at a row of a higher model revision.
#[test]
fn a_meta_record_is_kept_at_its_own_row_and_at_a_higher_revision() {
    let (src, own) = a_save_of_2025();
    let file = with_meta_record(&src);
    for (what, (written, notes)) in [
        ("own row", write_at_row(&file, own)),
        ("2027", write_at(&file, Release::R2027)),
    ] {
        assert!(d8_notes(&notes).is_empty(), "{what}: {notes:?}");
        assert_eq!(
            unknown_meta(&written),
            vec![(UNKNOWN, PAYLOAD.to_vec())],
            "{what}"
        );
    }
}

/// Dropped at an older row, another row of the same revision and a stream
/// release, each time counted with the file-level records.
#[test]
fn a_meta_record_is_dropped_with_a_note_at_an_older_row_and_a_stream_release() {
    let file = with_meta_record(&source());
    let gone = |written: &[u8], notes: &[Note], n: usize, what: &str| {
        assert_eq!(
            count_of(notes, FILE_LEVEL),
            Some(Some(n)),
            "{what}: {notes:?}"
        );
        assert_eq!(count_of(notes, ARCHIVE_ENTRY), None, "{what}: {notes:?}");
        assert_eq!(count_of(notes, NoteKind::UnreadRecords), None, "{what}");
        assert_eq!(count_of(notes, NoteKind::ReadInPart), None, "{what}");
        if ArchiveDocument::open(written).is_ok() {
            assert!(unknown_meta(written).is_empty(), "{what}: written");
        }
    };
    for build in [
        Build::of_release(Release::R2026).expect("a row"),
        Build::of_release(Release::R2025).expect("a row"),
        row("{27.0.0}", 18),
    ] {
        let (written, notes) = write_at_row(&file, build);
        gone(&written, &notes, 1, &format!("{:?}", row_of(build)));
    }
    for release in [Release::R2017, Release::R8] {
        let (written, notes) = write_at(&file, release);
        gone(&written, &notes, 1, &format!("{release:?}"));
    }
    // One count for the records of `model.dat` and of `meta.dat`.
    let (written, notes) = write_at(&with_top_record(&file), Release::R2017);
    gone(&written, &notes, 2, "both files");
}

/// The limit of the other file-level records: a renumbered id drops it.
#[test]
fn a_write_that_renumbers_an_id_drops_a_meta_record_with_a_note() {
    let file = with_meta_record(&with_tree(&source(), |top| {
        let first = face_pid(top, 0).clone();
        *face_pid(top, 1) = first;
    }));
    let mut m = parse(&file);
    assert!(!m.read_in_part(), "{:?}", m.diagnostics());
    let (by_writer, writer_notes) = own_write(&file);
    assert!(m.make_persistent_ids_unique() > 0, "the premise");
    let options = WriteOptions::new().env(ENV).unchecked();
    let w = m.to_bytes(&options).expect("written");
    for (what, written, notes) in [
        ("renumbered by the writer", &by_writer, &writer_notes),
        ("ids made unique", &w.bytes, &w.notes),
    ] {
        assert!(unknown_meta(written).is_empty(), "{what}: written");
        assert_eq!(
            count_of(notes, FILE_LEVEL),
            Some(Some(1)),
            "{what}: {notes:?}"
        );
    }
}

/// The records an entity container already reported are part of the one
/// count, not beside it.
#[test]
fn skipped_records_of_every_place_share_one_count() {
    let file = with_tree(&source(), |top| {
        let root = top.path_mut(&ROOT).expect("the root container");
        let kids = root.children_mut().expect("a container");
        kids.push(Record::leaf(UNKNOWN, PAYLOAD.to_vec()));
        let faces = top.path_mut(&ROOT_FACES).expect("the root's faces");
        let face = &mut faces.children_mut().expect("a pool")[0];
        face.children_mut()
            .expect("a face is a container")
            .push(Record::leaf(UNKNOWN, PAYLOAD.to_vec()));
    });
    assert_eq!(unknown_skips(&parse(&file)).len(), 2);
    let (_, notes) = own_write(&file);
    assert_eq!(
        count_of(&notes, NoteKind::UnreadRecords),
        Some(Some(2)),
        "{notes:?}"
    );
}

/// `NewerRevision::unknown_records` counts carried and skipped records
/// together.
#[test]
fn a_newer_revision_counts_carried_and_skipped_records() {
    let file = with_tree(&with_top_record(&source()), |top| {
        let faces = top.path_mut(&ROOT_FACES).expect("the root's faces");
        let face = &mut faces.children_mut().expect("a pool")[0];
        face.children_mut()
            .expect("a face is a container")
            .push(Record::leaf(UNKNOWN, PAYLOAD.to_vec()));
    });
    let file = with_meta_record(&with_entry(&file));
    let file = stamp_meta_revision(&file, 19);
    let m = parse(&file);
    let counted = m.diagnostics().iter().find_map(|d| match d {
        Diagnostic::NewerRevision {
            unknown_records, ..
        } => Some(*unknown_records),
        _ => None,
    });
    assert_eq!(counted, Some(4), "{:?}", m.diagnostics());
}

/// A file with `meta/meta.dat`'s `0x74` set to `rev`, the rest kept.
fn stamp_meta_revision(file: &[u8], rev: u16) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(file).unwrap();
    let mut meta = doc.entry("meta/meta.dat").unwrap().to_vec();
    let at = meta
        .windows(6)
        .position(|w| w == [0x74, 0, 2, 0, 0, 0])
        .expect("0x74")
        + 6;
    meta[at..at + 2].copy_from_slice(&rev.to_le_bytes());
    doc.set_entry("meta/meta.dat", meta);
    doc.write().unwrap()
}

// ----------------------------- a known folder: a member nothing names

/// An entry of `folder`, which the catalogue knows, that nothing in the file
/// names.
fn with_stray(file: &[u8], name: &str) -> Vec<u8> {
    let mut d = doc(file);
    d.set_entry(name, entry_bytes());
    d.write().expect("written")
}

/// `name` in the source is one `Skipped`, the model is read in part, and a
/// write gets `ReadInPart` and counts it in the one `UnreadRecords` note; it
/// is not carried.
fn stray_is_reported(name: &str) {
    let file = with_stray(&source(), name);
    assert_eq!(
        doc(&file).entry(name),
        Some(entry_bytes().as_slice()),
        "the premise"
    );
    let m = parse(&file);
    assert_eq!(
        unknown_skips(&m),
        vec![format!("unknown archive entry {name}")],
        "{:?}",
        m.diagnostics()
    );
    assert!(m.read_in_part(), "{name}");
    for release in [Release::R2027, Release::R2017] {
        let (written, notes) = write_at(&file, release);
        let what = format!("{name} at {release:?}: {notes:?}");
        assert_eq!(
            count_of(&notes, NoteKind::UnreadRecords),
            Some(Some(1)),
            "{what}"
        );
        assert!(count_of(&notes, NoteKind::ReadInPart).is_some(), "{what}");
        assert_eq!(count_of(&notes, ARCHIVE_ENTRY), None, "{what}");
        assert_eq!(count_of(&notes, FILE_LEVEL), None, "{what}");
        let note = notes.iter().find(|n| n.kind() == NoteKind::UnreadRecords);
        let message = note.expect("the note").message();
        assert!(message.contains("entr"), "not worded for an entry: {what}");
        if release == Release::R2027 {
            assert_eq!(doc(&written).entry(name), None, "{what}: carried");
        }
    }
}

#[test]
fn an_entry_of_a_known_folder_that_nothing_names_is_skipped() {
    stray_is_reported("materials/unknown.bin");
}

/// Every known folder, and the folder of a material the file does name.
#[test]
fn a_member_nothing_names_is_skipped_in_every_known_folder() {
    for name in [
        "classifications/unknown.bin",
        "environments/unknown.bin",
        "hatchpatterns/unknown.bin",
        "matched_photos/unknown.bin",
        "materials/Default/unknown.bin",
        "meta/unknown.bin",
        "scene_thumbnails/unknown.bin",
        "styles/unknown.bin",
        "thumbnails/unknown.bin",
        "watermarks/unknown.bin",
    ] {
        stray_is_reported(name);
    }
}

#[test]
fn a_newer_revision_counts_an_entry_nothing_names() {
    let file = with_stray(&source(), "materials/unknown.bin");
    let m = parse(&stamp_meta_revision(&file, 19));
    let counted = m.diagnostics().iter().find_map(|d| match d {
        Diagnostic::NewerRevision {
            unknown_records, ..
        } => Some(*unknown_records),
        _ => None,
    });
    assert_eq!(counted, Some(1), "{:?}", m.diagnostics());
}

// ------------------------------- a known record of an unexpected length

/// A container's box `0x13a0` that is not 48 bytes is a known record: read
/// with no diagnostic, kept and written back, not read as no box and replaced
/// by the derived one. After an edit of the run's geometry the box is derived,
/// as any box is, with no note.
#[test]
fn a_box_of_another_length_is_kept_through_a_read_and_a_write() {
    let src = corpus_bytes(BOXED);
    let odd: Vec<u8> = (0u8..40).collect();
    let file = with_tree(&src, |top| {
        let root = top.path_mut(&ROOT).expect("the root container");
        let b = root.get_mut(BOX).expect("the root's box");
        assert_eq!(b.bytes().map(<[u8]>::len), Some(48));
        *b = Record::leaf(BOX, odd.clone());
    });
    let m = parse(&file);
    assert!(m.diagnostics().is_empty(), "{:?}", m.diagnostics());
    let (written, _) = own_write(&file);
    assert_eq!(root_box(&written), odd, "the box as read");

    // One vertex moved, in this model and in the unmodified source's.
    let moved = |file: &[u8]| {
        let mut m = parse(file);
        let v = m.vertices(Entities::Root).next().expect("a vertex");
        let p = m.point(v).expect("its point");
        m.set_point(v, [p[0], p[1], p[2] + 5.0]).expect("an edit");
        let options = WriteOptions::new().env(ENV).unchecked();
        m.to_bytes(&options).expect("written")
    };
    let (w, control) = (moved(&file), moved(&src));
    assert_eq!(root_box(&w.bytes).len(), 48, "the derived box");
    assert_eq!(root_box(&w.bytes), root_box(&control.bytes));
    assert_eq!(w.notes, control.notes, "a note for the box");
    assert!(d8_notes(&w.notes).is_empty(), "{:?}", w.notes);
}

/// The one box of the root container.
fn root_box(file: &[u8]) -> Vec<u8> {
    let top = tree(file);
    let root = top.path(&ROOT).expect("the root container");
    let boxes: Vec<&Record> = root.all(BOX).collect();
    assert_eq!(boxes.len(), 1, "one box");
    boxes[0].bytes().expect("a leaf").to_vec()
}

// --------------------------------------------------------- the catalogue

fn corpus_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn skp_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("skp")) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// What makes `file` lie outside the catalogue: an unknown record skipped
/// on read, or a file-level record or entry carried (which a stream write
/// has no place for and counts).
fn outside_catalogue(file: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(m) = Model::parse(file) else {
        return out;
    };
    out.extend(unknown_skips(&m));
    let options = WriteOptions::new()
        .release(Release::R2017)
        .env(ENV)
        .unchecked();
    if let Ok(w) = m.to_bytes(&options) {
        for n in w.notes {
            if n.kind() == FILE_LEVEL
                || n.kind() == ARCHIVE_ENTRY
                || n.kind() == NoteKind::UnreadRecords
            {
                out.push(n.message().to_string());
            }
        }
    }
    out
}

/// Every committed 2021+ file, and every file the writer makes from a
/// committed file, lies within the catalogue (D8): nothing in it is an
/// unrecognized record or entry.
#[test]
fn every_committed_and_written_file_lies_within_the_catalogue() {
    let root = corpus_root();
    let mut outside = Vec::new();
    let (mut read, mut written) = (0, 0);
    for f in skp_files(&root) {
        let name = f.strip_prefix(&root).unwrap_or(&f).display().to_string();
        let bytes = std::fs::read(&f).expect("read a corpus file");
        let Ok(raw) = RawModel::parse(&bytes) else {
            continue;
        };
        let file = if raw.container == Container::Archive {
            read += 1;
            bytes
        } else {
            // The writer's file of a stream model at the latest release.
            let options = WriteOptions::new().env(ENV).unchecked();
            let Ok(w) = Model::from_raw(raw).to_bytes(&options) else {
                continue;
            };
            written += 1;
            w.bytes
        };
        for o in outside_catalogue(&file) {
            outside.push(format!("{name}: {o}"));
        }
    }
    assert!(read > 200, "{read} committed archive files");
    assert!(written > 100, "{written} written archive files");
    assert!(
        outside.is_empty(),
        "{} outside:\n{outside:#?}",
        outside.len()
    );
}

/// The writer's own files name every entry they hold: each committed 2021+
/// file written at its own release and at the latest reads with nothing
/// unknown. (The files as committed, and the writer's files of the stream
/// ones, are the test above.)
#[test]
fn every_entry_of_a_rewritten_file_is_named() {
    let root = corpus_root();
    let mut outside = Vec::new();
    let mut written = 0;
    for f in skp_files(&root) {
        let name = f.strip_prefix(&root).unwrap_or(&f).display().to_string();
        let bytes = std::fs::read(&f).expect("read a corpus file");
        let Ok(m) = Model::parse(&bytes) else {
            continue;
        };
        if m.container() != Container::Archive {
            continue;
        }
        for release in [None, Some(Release::LATEST)] {
            let mut options = WriteOptions::new().env(ENV).unchecked();
            if let Some(release) = release {
                options = options.release(release);
            }
            let Ok(w) = m.to_bytes(&options) else {
                continue;
            };
            written += 1;
            for skip in unknown_skips(&parse(&w.bytes)) {
                outside.push(format!("{name} at {release:?}: {skip}"));
            }
        }
    }
    assert!(written > 400, "{written} files written");
    assert!(
        outside.is_empty(),
        "{} outside:\n{outside:#?}",
        outside.len()
    );
}

// ------------------- an entry the file names, its owner not read (R20.8)

/// Take the id `0x05de` from the entity base of the first record `tag` that
/// `is` accepts: the owner does not read, and every name it holds stays.
fn without_id(rec: &mut Record, tag: u16, is: &dyn Fn(&Record) -> bool) -> bool {
    if rec.tag == tag && is(rec) {
        let base = rec.get_mut(0x05dc).expect("the entity base");
        assert_eq!(base.remove(0x05de), 1, "the id");
        return true;
    }
    rec.children_mut()
        .is_some_and(|kids| kids.iter_mut().any(|k| without_id(k, tag, is)))
}

/// `file` with one owner damaged as by [`without_id`].
fn with_damaged_owner(file: &[u8], tag: u16, is: &dyn Fn(&Record) -> bool) -> Vec<u8> {
    with_tree(file, |top| assert!(without_id(top, tag, is), "{tag:#06x}"))
}

/// The records `u16 tag | u32 length | payload` of `bytes` without the
/// record `tag` at the end of the first records of `path`.
fn without_below(bytes: &[u8], path: &[u16], tag: u16) -> Vec<u8> {
    let (mut out, mut at, mut found) = (Vec::new(), 0, false);
    while at < bytes.len() {
        let here = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let len = u32::from_le_bytes(bytes[at + 2..at + 6].try_into().unwrap()) as usize;
        let payload = &bytes[at + 6..at + 6 + len];
        at += 6 + len;
        let payload = match path.split_first() {
            Some((&next, rest)) if here == next && !found => {
                found = true;
                without_below(payload, rest, tag)
            }
            None if here == tag => {
                found = true;
                continue;
            }
            _ => payload.to_vec(),
        };
        out.extend(here.to_le_bytes());
        out.extend((payload.len() as u32).to_le_bytes());
        out.extend(payload);
    }
    assert!(found, "{path:04x?} {tag:#06x}");
    out
}

/// The classes of the `Skipped` diagnostics.
fn skipped_classes(m: &Model) -> Vec<String> {
    (m.diagnostics().iter())
        .filter_map(|d| match d {
            Diagnostic::Skipped { class, .. } => Some(class.clone()),
            _ => None,
        })
        .collect()
}

/// `file` reads with the diagnostic `class` of its failure and reports no
/// entry as unknown: no `UnreadRecords` note at either container, and none
/// counted for a newer revision.
fn no_entry_is_unknown(file: &[u8], class: &str) -> Model {
    let m = parse(file);
    assert!(
        skipped_classes(&m).iter().any(|c| c == class),
        "{class}: {:?}",
        m.diagnostics()
    );
    assert_eq!(unknown_skips(&m), Vec::<String>::new(), "{class}");
    for release in [Release::R2027, Release::R2017] {
        let (_, notes) = write_at(file, release);
        let what = format!("{class} at {release:?}: {notes:?}");
        assert_eq!(count_of(&notes, NoteKind::UnreadRecords), None, "{what}");
        assert!(count_of(&notes, NoteKind::ReadInPart).is_some(), "{what}");
    }
    let newer = parse(&stamp_meta_revision(file, 19));
    let counted = newer.diagnostics().iter().find_map(|d| match d {
        Diagnostic::NewerRevision {
            unknown_records, ..
        } => Some(*unknown_records),
        _ => None,
    });
    assert_eq!(counted, Some(0), "{class}: {:?}", newer.diagnostics());
    m
}

#[test]
fn the_entries_of_a_damaged_material_are_not_unknown() {
    let source = corpus_bytes("2026/png-texture.skp");
    let textured = doc(&source)
        .entry_names()
        .into_iter()
        .find(|n| n.starts_with("materials/") && n.ends_with(".png"))
        .and_then(|n| n.split('/').nth(1).map(str::to_string))
        .expect("a texture");
    let file = with_damaged_owner(&source, 0x32c8, &|r| {
        r.get(0x32cc)
            .is_some_and(|f| matches!(&f.body, Body::Leaf(b) if *b == textured.as_bytes()))
    });
    no_entry_is_unknown(&file, "material");
}

#[test]
fn the_entries_of_a_damaged_style_section_are_not_unknown() {
    let file = with_tree(&source(), |top| {
        let list = top.path_mut(&[0x0206, 0x6978, 0x6979]).expect("the styles");
        assert!(without_id(list, 0x6b6c, &|_| true));
    });
    let m = no_entry_is_unknown(&file, "styles section");
    assert_eq!(skipped_classes(&m), ["styles section"]);
}

#[test]
fn the_entries_of_a_damaged_hatch_pattern_are_not_unknown() {
    let file = with_tree(&corpus_bytes("2027/f-hatch-pattern.skp"), |top| {
        let section = top.get_mut(0x0211).expect("the hatch list");
        let Body::Leaf(bytes) = &section.body else {
            panic!("0x0211 is a leaf of the tree");
        };
        let damaged = without_below(bytes, &[0x7d00, 0x7d01, 0x7d0a, 0x05dc], 0x05de);
        *section = Record::leaf(0x0211, damaged);
    });
    no_entry_is_unknown(&file, "hatch pattern");
}

#[test]
fn the_entries_of_a_damaged_environment_are_not_unknown() {
    let source = corpus_bytes("2027/g-env.skp");
    let file = with_damaged_owner(&source, 0x7b0c, &|_| true);
    no_entry_is_unknown(&file, "environment");
}

/// The top-level list is read up to a damaged record header, here that of
/// the materials section: every later section fails with it, and what those
/// hold entries for is no less named.
#[test]
fn the_entries_past_a_damaged_top_level_header_are_not_unknown() {
    let mut d = doc(&source());
    let mut dat = d.entry("model.dat").expect("model.dat").to_vec();
    let len = |dat: &[u8], at: usize| {
        u32::from_le_bytes(dat[at + 2..at + 6].try_into().unwrap()) as usize
    };
    // The records of the top record, from behind its own header.
    let mut at = 6;
    while u16::from_le_bytes([dat[at], dat[at + 1]]) != 0x01f7 {
        at += 6 + len(&dat, at);
    }
    dat[at + 2..at + 6].copy_from_slice(&u32::MAX.to_le_bytes());
    d.set_entry("model.dat", dat);
    let file = d.write().expect("written");
    no_entry_is_unknown(&file, "damaged top-level records");
}

/// A failure elsewhere does not hide an entry that nothing names.
#[test]
fn a_stray_entry_beside_a_damaged_style_is_still_reported() {
    let file = with_tree(&source(), |top| {
        let list = top.path_mut(&[0x0206, 0x6978, 0x6979]).expect("the styles");
        assert!(without_id(list, 0x6b6c, &|_| true));
    });
    let file = with_stray(&file, "materials/unknown.bin");
    let skips = unknown_skips(&parse(&file));
    assert!(
        skips.contains(&"unknown archive entry materials/unknown.bin".to_string()),
        "{skips:?}"
    );
}

// ------------------------- an entry only a folder search reads (R20.9)

/// Move the entry `from` to `to`.
fn moved(d: &mut ArchiveDocument, from: &str, to: &str) {
    let content = d.entry(from).unwrap_or_else(|| panic!("{from}")).to_vec();
    assert!(d.remove_entry(from));
    d.set_entry(to, content);
}

/// The XML entry `from` with the name `was` changed to `now`.
fn renamed(d: &ArchiveDocument, from: &str, was: &str, now: &str) -> Vec<u8> {
    let xml = String::from_utf8(d.entry(from).expect("the XML").to_vec()).expect("UTF-8");
    let (was, now) = (format!("name=\"{was}\""), format!("name=\"{now}\""));
    assert!(xml.contains(&was), "{was}");
    xml.replace(&was, &now).into_bytes()
}

/// The unknown skips of `file` are those of `names`, and a write at each
/// container counts them.
fn exactly_these_are_unknown(file: &[u8], names: &[&str]) {
    let m = parse(file);
    let mut skips = unknown_skips(&m);
    skips.sort();
    let mut expected: Vec<String> = (names.iter())
        .map(|n| format!("unknown archive entry {n}"))
        .collect();
    expected.sort();
    assert_eq!(skips, expected, "{:?}", m.diagnostics());
    for release in [Release::R2027, Release::R2017] {
        let (_, notes) = write_at(file, release);
        assert_eq!(
            count_of(&notes, NoteKind::UnreadRecords),
            Some(Some(names.len())),
            "{release:?}: {notes:?}"
        );
    }
}

/// `f-hatch-pattern.skp` with the definition of its pattern in a folder that
/// only the name inside it leads to, and, with `orphan`, a second definition
/// that no record names.
fn searched_hatch(orphan: bool) -> Vec<u8> {
    let mut d = doc(&corpus_bytes("2027/f-hatch-pattern.skp"));
    let xml = "hatchpatterns/Hatch One/hatchpattern.xml";
    if orphan {
        let other = renamed(&d, xml, "Hatch One", "Orphan");
        d.set_entry("hatchpatterns/B/hatchpattern.xml", other);
        d.set_entry("hatchpatterns/B/thumbnail.jpg", entry_bytes());
    }
    moved(&mut d, xml, "hatchpatterns/Zed/hatchpattern.xml");
    d.write().expect("written")
}

#[test]
fn a_hatch_pattern_found_by_search_is_read_whole() {
    let file = searched_hatch(false);
    let m = parse(&file);
    assert_eq!(skipped_classes(&m), Vec::<String>::new());
}

#[test]
fn an_orphan_hatch_pattern_is_reported_beside_a_searched_one() {
    exactly_these_are_unknown(
        &searched_hatch(true),
        &[
            "hatchpatterns/B/hatchpattern.xml",
            "hatchpatterns/B/thumbnail.jpg",
        ],
    );
}

/// `g-env.skp` with the definition of its environment moved to a folder only
/// the search leads to; the folder of its preview holds a definition of
/// another name, which is tried and passed over, and a third folder one that
/// no record names.
#[test]
fn orphan_environment_definitions_are_reported_beside_a_searched_one() {
    let mut d = doc(&corpus_bytes("2027/g-env.skp"));
    let xml = "environments/MySky/environment.xml";
    let passed = renamed(&d, xml, "MySky", "Other");
    let orphan = renamed(&d, xml, "MySky", "Orphan");
    moved(&mut d, xml, "environments/Zed/environment.xml");
    moved(
        &mut d,
        "environments/MySky/sky.hdr",
        "environments/Zed/sky.hdr",
    );
    d.set_entry(xml, passed);
    d.set_entry("environments/B/environment.xml", orphan);
    d.set_entry("environments/B/thumbnail.jpg", entry_bytes());
    exactly_these_are_unknown(
        &d.write().expect("written"),
        &[
            "environments/B/environment.xml",
            "environments/B/thumbnail.jpg",
            "environments/MySky/environment.xml",
        ],
    );
}
