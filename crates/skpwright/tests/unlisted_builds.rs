//! Builds the table does not list (§16.27). Such a file is written at its
//! own release in the layout of a row of that release: one of the file's
//! model revision, on the file's side of every label gate that splits the
//! release, of its line where there is one, and of the nearest label. Its
//! label and history are as read. With no such row the release's public row
//! is written.
//!
//! A file whose label and revision the table lists on one line only is no
//! such build: that row is its own, whatever line its last history entry
//! suggests.
//!
//! With no row to stand in, the public row keeps a value of the file only
//! where it holds it or writes the same bytes; another is counted.
//!
//! No committed file is in any of these positions: each fixture is a
//! committed save relabelled in the header, meta or the last history entry.
#![cfg(feature = "unstable")]

mod common;
mod written;

use common::corpus_bytes;
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, Build};
use skpwright::{CarriedFamily, Model, Note, NoteKind, Release, Value, WriteOptions};
use written::{all_below, doc, env, leaf, meta_field, only, root, view_rendering};

// ---------------------------------------------------------------- fixtures

fn split(mut d: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut out = Vec::new();
    while d.len() >= 6 {
        let tag = u16::from_le_bytes([d[0], d[1]]);
        let n = u32::from_le_bytes([d[2], d[3], d[4], d[5]]) as usize;
        out.push((tag, d[6..6 + n].to_vec()));
        d = &d[6 + n..];
    }
    out
}

fn join(records: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (tag, data) in records {
        out.extend(tag.to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    }
    out
}

/// `records` with `f` applied to the payload of the record at the end of
/// `path`.
fn edit(records: &[u8], path: &[u16], f: &mut dyn FnMut(&mut Vec<u8>)) -> Vec<u8> {
    let mut list = split(records);
    let at = list.iter().position(|r| r.0 == path[0]).expect("a record");
    if path.len() == 1 {
        f(&mut list[at].1);
    } else {
        list[at].1 = edit(&list[at].1, &path[1..], f);
    }
    join(&list)
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn find(d: &[u8], what: &[u8]) -> usize {
    d.windows(what.len())
        .position(|w| w == what)
        .expect("the bytes")
}

/// What a fixture changes of a committed save.
struct Unlisted {
    file: &'static str,
    /// The label saved, and the unlisted one of the same length.
    label: (&'static str, &'static str),
    /// The application of the last history entry; `None` leaves no entry.
    app: Option<String>,
    /// A model revision other than the saved one.
    revision: Option<u16>,
}

/// A desktop build for Windows, labelled `new`.
fn desktop(file: &'static str, old: &'static str, new: &'static str) -> Unlisted {
    Unlisted {
        file,
        label: (old, new),
        app: Some(format!("SketchUp Client (Windows) {new}")),
        revision: None,
    }
}

const R11: (&str, &str, &str) = ("2021/SpacerConnector.skp", "21.1.299", "21.1.100");
const R13_22: (&str, &str, &str) = ("2022/Outlet_Lock.skp", "22.0.354", "22.0.340");
const R13_23: (&str, &str, &str) = ("2023/openskptestcube_1_2023.skp", "23.1.315", "23.1.100");

/// The three builds of R18.12, and the release of each.
fn builds() -> [(Unlisted, Release); 3] {
    let of = |(f, old, new)| desktop(f, old, new);
    [
        (of(R11), Release::R2021),
        (of(R13_22), Release::R2022),
        (of(R13_23), Release::R2023),
    ]
}

/// The fixture's bytes: relabelled, the model live and its view's paint
/// tool flag (`0x7382`) set.
fn fixture(u: &Unlisted) -> Vec<u8> {
    let source = corpus_bytes(u.file);
    let (old, new) = u.label;
    let mut d = ArchiveDocument::open(&source).expect("opens");
    let meta = d.entry("meta/meta.dat").expect("meta.dat").to_vec();
    let top = split(&meta)[0].0;
    let meta = edit(&meta, &[top, 0x75], &mut |v| {
        assert_eq!(v, old.as_bytes(), "{}: the label", u.file);
        *v = new.as_bytes().to_vec();
    });
    let mut meta = edit(&meta, &[top, 0x78, 0xC8, 0xC9], &mut |list| {
        let mut entries = split(list);
        match &u.app {
            Some(app) => {
                let last = entries.last_mut().expect("an entry");
                last.1 = edit(&last.1, &[0xCB], &mut |v| *v = app.as_bytes().to_vec());
            }
            None => entries.clear(),
        }
        *list = join(&entries);
    });
    if let Some(revision) = u.revision {
        meta = edit(&meta, &[top, 0x74], &mut |v| {
            v[..2].copy_from_slice(&revision.to_le_bytes())
        });
    }
    d.set_entry("meta/meta.dat", meta);

    let mut dat = d.entry("model.dat").expect("model.dat").to_vec();
    // The entry `IsLive`: its name, then a value record holding one bool.
    let value = [0xA4, 0x38, 7, 0, 0, 0, 0xAA, 0x38, 1, 0, 0, 0];
    let mut live = b"IsLive".to_vec();
    live.extend(value);
    let at = find(&dat, &live) + live.len();
    dat[at] = 1;
    d.set_entry("model.dat", dat);
    let mut tree = d.tree().expect("a tree");
    set_view_paint(&mut tree);
    d.set_tree(&tree);

    let mut out = d.write().expect("writes");
    let at = find(&out[..0x100], &utf16(&format!("{{{old}}}")));
    let label = utf16(&format!("{{{new}}}"));
    out[at..at + label.len()].copy_from_slice(&label);
    out
}

fn set_view_paint(root: &mut skpwright::unstable::Record) {
    use skpwright::unstable::Body;
    let mut at = root;
    for tag in [0x01FB, 0x733C, 0x7382] {
        let Body::Kids(k) = &mut at.body else {
            panic!("no records in {:#06x}", at.tag)
        };
        at = k.iter_mut().find(|r| r.tag == tag).expect("the record");
    }
    at.body = Body::Leaf(vec![1]);
}

fn parse(file: &[u8]) -> Model {
    Model::parse(file).unwrap_or_else(|e| panic!("{e}"))
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let w = m.to_bytes(&options).unwrap_or_else(|e| panic!("{e}"));
    (w.bytes, w.notes)
}

/// The fixture, checked to read as what it says.
fn checked(u: &Unlisted) -> Vec<u8> {
    let file = fixture(u);
    let raw = RawModel::parse(&file).expect("reads");
    let new = u.label.1;
    assert_eq!(raw.version, format!("{{{new}}}"));
    assert!(Build::of_model(&raw).is_none(), "{new}: a listed build");
    assert_eq!(
        raw.save_history().last().map(|e| e.app.clone()),
        u.app,
        "{new}"
    );
    assert_eq!(is_live(&raw), Some(Value::Bool(true)), "{new}");
    assert_eq!(view_paint(&file), 1, "{new}");
    assert!(has_meta_79(&file), "{new}");
    file
}

// ----------------------------------------------------------------- reading

fn is_live(m: &RawModel) -> Option<Value> {
    (m.dictionaries.iter())
        .flat_map(|a| &a.dictionaries)
        .filter(|d| d.name == "ModelProperties")
        .flat_map(|d| &d.entries)
        .find(|(k, _)| k == "IsLive")
        .map(|(_, v)| v.clone())
}

fn view_paint(bytes: &[u8]) -> u8 {
    let tree = root(bytes);
    leaf(only(view_rendering(&tree), 0x7382, "view"))[0]
}

fn has_meta_79(bytes: &[u8]) -> bool {
    let d = doc(bytes);
    let top = split(d.entry("meta/meta.dat").expect("meta.dat"));
    split(&top[0].1).iter().any(|r| r.0 == 0x79)
}

fn revision(bytes: &[u8]) -> Option<u16> {
    RawModel::parse(bytes).expect("reads").revision()
}

fn label(bytes: &[u8]) -> String {
    RawModel::parse(bytes).expect("reads").version
}

/// The history entries: application and time.
fn entries(bytes: &[u8]) -> Vec<(String, u32)> {
    let m = RawModel::parse(bytes).expect("reads");
    (m.save_history().iter())
        .map(|e| (e.app.clone(), e.time))
        .collect()
}

/// How many `material.xml` members name a workflow.
fn workflows(bytes: &[u8]) -> usize {
    let d = doc(bytes);
    d.entry_names()
        .iter()
        .filter(|n| n.ends_with("/material.xml"))
        .filter(|n| String::from_utf8_lossy(d.entry(n).unwrap()).contains("workflow"))
        .count()
}

// ------------------------------------------------------------ R18.12: row

/// What every unlisted build keeps at its own release, with no note.
fn keeps_its_values(u: &Unlisted, release: Release) {
    let file = checked(u);
    let (out, notes) = write(&parse(&file), release);
    let what = u.label.1;
    assert_eq!(label(&out), format!("{{{what}}}"));
    assert_eq!(revision(&out), revision(&file), "{what}: revision");
    let back = RawModel::parse(&out).expect("reads back");
    assert_eq!(is_live(&back), Some(Value::Bool(true)), "{what}: IsLive");
    assert!(has_meta_79(&out), "{what}: meta 0x79");
    assert_eq!(view_paint(&out), 1, "{what}: the paint flag");
    assert!(notes.is_empty(), "{what}: {notes:?}");
}

/// `{21.1.100}` is revision 11; the highest label not above it of any
/// desktop row of 2021 is of revision 8.
#[test]
fn an_unlisted_build_of_2021_keeps_its_revision_and_values() {
    let [(u, release), ..] = builds();
    keeps_its_values(&u, release);
}

/// `{22.0.340}` is revision 13, and holds the boxes' flag `0x34ce`.
#[test]
fn an_unlisted_build_of_2022_keeps_its_revision_and_values() {
    let [_, (u, release), _] = builds();
    keeps_its_values(&u, release);
    let file = fixture(&u);
    let boxes = |b: &[u8]| all_below(&root(b), 0x34CE).len();
    assert!(boxes(&file) > 0, "no box flag in the fixture");
    assert_eq!(boxes(&write(&parse(&file), release).0), boxes(&file));
}

/// `{23.1.100}` is past the gate at 23.1.0 from which a material's
/// workflow is written.
#[test]
fn an_unlisted_build_of_2023_keeps_what_its_side_of_the_gate_writes() {
    let [.., (u, release)] = builds();
    keeps_its_values(&u, release);
    let file = fixture(&u);
    assert!(workflows(&file) > 0, "no workflow in the fixture");
    assert_eq!(
        workflows(&write(&parse(&file), release).0),
        workflows(&file)
    );
}

/// Release 2021 has no row of revision 12: there is no stand-in, and the
/// release's public row is written.
#[test]
fn a_revision_no_row_of_the_release_has_takes_the_public_row() {
    let mut u = desktop(R11.0, R11.1, R11.2);
    u.revision = Some(12);
    let file = checked(&u);
    assert_eq!(revision(&file), Some(12));
    let (out, _) = write(&parse(&file), Release::R2021);
    assert_eq!(label(&out), "{21.1.332}");
    assert_eq!(revision(&out), Some(11));
}

/// `file` with its model revision made `revision`, where given, and the
/// application of its last history entry `app`.
fn restated(file: &str, revision: Option<u16>, app: Option<&str>) -> Vec<u8> {
    let mut d = ArchiveDocument::open(&corpus_bytes(file)).expect("opens");
    let mut meta = d.entry("meta/meta.dat").expect("meta.dat").to_vec();
    let top = split(&meta)[0].0;
    if let Some(revision) = revision {
        meta = edit(&meta, &[top, 0x74], &mut |v| {
            v[..2].copy_from_slice(&revision.to_le_bytes())
        });
    }
    if let Some(app) = app {
        meta = edit(&meta, &[top, 0x78, 0xC8, 0xC9], &mut |list| {
            let mut entries = split(list);
            let last = entries.last_mut().expect("an entry");
            last.1 = edit(&last.1, &[0xCB], &mut |v| *v = app.as_bytes().to_vec());
            *list = join(&entries);
        });
    }
    d.set_entry("meta/meta.dat", meta);
    d.write().expect("writes")
}

// ------------------------------------------------- R18.14: with no stand-in

/// The number of records `0x7384` and `0x7387` of `bytes`.
fn display_records(bytes: &[u8]) -> usize {
    let tree = root(bytes);
    all_below(&tree, 0x7384).len() + all_below(&tree, 0x7387).len()
}

/// No row of 2024 has revision 15, so `{24.0.594}` is written. That row
/// neither holds the records `0x7384` and `0x7387` of the file nor writes
/// bytes equal to them: they are left out and counted.
#[test]
fn with_no_stand_in_a_value_the_public_row_cannot_hold_is_counted() {
    let seed = "2024/startup_seed.skp";
    assert_eq!(display_records(&corpus_bytes(seed)), 2);
    let file = restated(seed, Some(15), None);
    assert_eq!(revision(&file), Some(15));
    let (out, notes) = write(&parse(&file), Release::R2024);
    assert_eq!(label(&out), "{24.0.594}");
    assert_eq!(revision(&out), Some(14));
    assert_eq!(display_records(&out), 0, "kept unchecked: {notes:?}");
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::DisplayRecord);
    let counted: Vec<_> = (notes.iter().filter(|n| n.kind() == kind))
        .map(Note::count)
        .collect();
    assert_eq!(counted, [Some(2)], "{notes:?}");
}

/// The same file with its `0x77` made 9. `{24.0.594}` writes 1: the value
/// is replaced and counted. A value equal to that 1 loses nothing.
#[test]
fn with_no_stand_in_a_meta_77_the_public_row_replaces_is_counted() {
    let seed = restated("2024/startup_seed.skp", Some(15), None);
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::MetaString);
    for (value, want) in [(1u8, vec![]), (9, vec![Some(1)])] {
        let mut d = ArchiveDocument::open(&seed).expect("opens");
        let meta = d.entry("meta/meta.dat").expect("meta.dat").to_vec();
        let top = split(&meta)[0].0;
        let meta = edit(&meta, &[top, 0x77], &mut |v| v[0] = value);
        d.set_entry("meta/meta.dat", meta);
        let file = d.write().expect("writes");
        assert_eq!(meta_field(&file, 0x77)[0], value);
        let (out, notes) = write(&parse(&file), Release::R2024);
        assert_eq!(label(&out), "{24.0.594}");
        assert_eq!(meta_field(&out, 0x77)[0], 1, "{value}");
        let counted: Vec<_> = (notes.iter().filter(|n| n.kind() == kind))
            .map(Note::count)
            .collect();
        assert_eq!(counted, want, "{value}: {notes:?}");
    }
}

// ------------------------------- R18.16: a label listed on one line only

/// The last history entry: its application and number.
fn last_entry(bytes: &[u8]) -> (String, Option<u64>) {
    let meta = meta_field(bytes, 0x78);
    let list = edit_read(&edit_read(&meta, 0xC8), 0xC9);
    let entry = split(&list).pop().expect("an entry").1;
    let number = split(&entry)
        .into_iter()
        .find(|r| r.0 == 0xCD)
        .map(|r| u64::from_le_bytes(r.1.try_into().expect("8 bytes")));
    let app = String::from_utf8(edit_read(&entry, 0xCB)).expect("UTF-8");
    (app, number)
}

/// The payload of the record `tag` of `records`.
fn edit_read(records: &[u8], tag: u16) -> Vec<u8> {
    let found = split(records).into_iter().find(|r| r.0 == tag);
    found.expect("the record").1
}

/// Check that `out` holds the entries of `file` and then one of `app`.
fn appends(file: &[u8], out: &[u8], app: &str) {
    let mut want = entries(file);
    let got = entries(out);
    want.push((app.to_string(), got.last().expect("an entry").1));
    assert_eq!(got, want);
}

/// `{27.0.0}` at revision 18 is listed for the web app alone, so its row is
/// the file's own although the last entry, `SketchUp`, names no line: the
/// file is written as the save it was made from is, in that row's layout,
/// and the entry appended is that row's.
#[test]
fn a_web_label_whose_history_names_no_line_takes_its_own_web_row() {
    let source = "2027/attr-nested.skp";
    let file = restated(source, None, Some("SketchUp"));
    assert_eq!(last_entry(&file).0, "SketchUp");
    let (out, _) = write(&parse(&file), Release::R2027);
    let (control, _) = write(&parse(&corpus_bytes(source)), Release::R2027);
    assert_eq!(label(&out), "{27.0.0}");
    assert_eq!(revision(&out), Some(18));
    for tag in [0x76, 0x77] {
        assert_eq!(meta_field(&out, tag), meta_field(&control, tag), "{tag:#x}");
    }
    let (out_doc, control_doc) = (doc(&out), doc(&control));
    assert_eq!(out_doc.entry_names(), control_doc.entry_names());
    assert!(
        out_doc.entry("model.dat") == control_doc.entry("model.dat"),
        "model.dat is not in the web row's layout"
    );
    assert_eq!(
        last_entry(&out),
        ("SketchUp Web".to_string(), Some(0x06ac_60d8))
    );
    appends(&file, &out, "SketchUp Web");
}

/// The reverse: `{25.0.575}` is listed for the desktop alone, so a last
/// entry of the web app does not take the file from its row.
#[test]
fn a_desktop_label_whose_history_names_the_web_takes_its_own_desktop_row() {
    let file = restated("2025/SU_File.skp", None, Some("SketchUp Web"));
    let (out, _) = write(&parse(&file), Release::R2025);
    assert_eq!(label(&out), "{25.0.575}");
    appends(&file, &out, "SketchUp Client (Windows) 25.0.575");
}

// -------------------------------------------------------- R18.13: history

/// Each unlisted build the history is checked of: those of R18.12, a save
/// of the web app at a release with no web row, and one for macOS whose
/// stand-in's entries hold a build number.
fn history_cases() -> Vec<(Unlisted, Release)> {
    let mut out = Vec::from(builds());
    let mut web = desktop("2025/SU_File.skp", "25.0.575", "25.0.700");
    web.app = Some("SketchUp Web".to_string());
    out.push((web, Release::R2025));
    let mut mac = desktop("2025/SU_File.skp", "25.0.575", "25.0.700");
    mac.app = Some("SketchUp Client (Mac) 25.0.700".to_string());
    out.push((mac, Release::R2025));
    out
}

#[test]
fn the_history_of_an_unlisted_build_is_as_read_at_its_release() {
    let mut wrong = Vec::new();
    for (u, release) in history_cases() {
        let file = checked(&u);
        let (out, _) = write(&parse(&file), release);
        if meta_field(&out, 0x78) != meta_field(&file, 0x78) {
            wrong.push(format!(
                "{} ({:?}): {:?}, read {:?}",
                u.label.1,
                u.app,
                entries(&out),
                entries(&file)
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn an_unlisted_build_with_no_history_is_written_with_none() {
    let mut u = desktop(R11.0, R11.1, R11.2);
    u.app = None;
    let file = checked(&u);
    let (out, _) = write(&parse(&file), Release::R2021);
    assert_eq!(label(&out), "{21.1.100}");
    assert_eq!(entries(&out), []);
}

/// At another release the write is a conversion: the target row's entry,
/// under its own label, after those read.
#[test]
fn another_release_appends_the_target_rows_entry() {
    for (u, release, app) in [
        (
            desktop(R11.0, R11.1, R11.2),
            Release::R2022,
            "SketchUp Client (Windows) 22.0.354",
        ),
        (
            desktop(R13_23.0, R13_23.1, R13_23.2),
            Release::R2022,
            "SketchUp Client (Windows) 22.0.354",
        ),
    ] {
        let file = checked(&u);
        let (out, _) = write(&parse(&file), release);
        let mut want = entries(&file);
        let got = entries(&out);
        want.push((app.to_string(), got.last().expect("an entry").1));
        assert_eq!(got, want, "{}", u.label.1);
    }
}
