//! Geometry the byte scan finds that neither the model nor a definition
//! owns is placed by the reader and reported: it is reachable, there is one
//! `Diagnostic::Skipped` of the kind "geometry with no owner, placed by the
//! reader", and `read_in_part()`. A key of a run that no definition owns
//! gets a definition, placed once in the model unless the file already
//! names the key; a run without a key joins the model's own. Every input is
//! made here.
//!
//! `SKPWRIGHT_OWNERLESS_OUT=<dir>` writes each input to that directory.

use std::path::PathBuf;

use skpwright::unstable::raw::{GeometryRun, RawModel};
use skpwright::unstable::{ArchiveDocument, Record};
use skpwright::{DefinitionKind, Diagnostic, Entities, Model, NoteKind, Release, WriteOptions};

const KIND: &str = "geometry with no owner, placed by the reader";

/// The second sentence of the `ReadInPart` note of such a read.
const PLACED: &str = "Geometry with no owner is written where the reader placed it, \
                      not where the file did.";

fn corpus(rel: &str) -> Vec<u8> {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../../corpus");
    p.push(rel);
    std::fs::read(p).unwrap()
}

fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("SKPWRIGHT_OWNERLESS_OUT") {
        std::fs::write(PathBuf::from(dir).join(name), bytes).unwrap();
    }
}

fn has_elements(r: &GeometryRun) -> bool {
    !(r.mesh.vertices.is_empty() && r.mesh.edges.is_empty() && r.mesh.faces.is_empty())
}

/// `(at, bytes)` of each diagnostic of the kind.
fn reported(m: &Model) -> Vec<(usize, usize)> {
    m.diagnostics()
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Skipped {
                class, at, bytes, ..
            } if class == KIND => Some((*at, *bytes)),
            _ => None,
        })
        .collect()
}

/// The faces and edges of the model's own entities and of every definition.
fn reachable(m: &Model) -> (usize, usize) {
    let definitions = m.definitions().map(Entities::Definition);
    std::iter::once(Entities::Root)
        .chain(definitions)
        .fold((0, 0), |(f, e), w| {
            (f + m.faces(w).count(), e + m.edges(w).count())
        })
}

/// The faces a walk of the placements comes to, each definition once.
fn walked_faces(m: &Model) -> usize {
    let mut seen = std::collections::HashSet::new();
    let visited: usize = (m.walk(u64::MAX))
        .filter_map(|v| m.instance(v.instance())?.definition())
        .filter(|&d| seen.insert(d))
        .map(|d| m.faces(Entities::Definition(d)).count())
        .sum();
    m.faces(Entities::Root).count() + visited
}

/// One diagnostic of the kind, at the first run that had no owner and as
/// long as all of them.
fn assert_reported(m: &Model, at: usize, bytes: usize) {
    assert_eq!(reported(m), [(at, bytes)], "{:?}", m.diagnostics());
    assert!(m.read_in_part());
}

// ---- the byte scan ----

/// What [`scanned`] does to the ten bytes before an entity list, which are
/// the declared index plus one, two zero bytes and the count.
#[derive(Clone, Copy)]
enum Prelude {
    Kept,
    Declares(u32),
    /// No index: the two zero bytes are not zero. `IEND` and four bytes
    /// before the list, the form of the model's own list, keeps the scan
    /// taking it for a list.
    Undeclared,
}

/// `long-name.skp` cut where the model's own entity list begins, so that
/// neither whole-file reader reads it and the byte scan does. The scan
/// finds two entity lists with geometry, of `def_index` 23 and 2641, and
/// links only the second to a definition.
fn scanned(preludes: [Prelude; 2]) -> (Vec<u8>, RawModel) {
    let whole = corpus("2017/long-name.skp");
    let healthy = RawModel::parse(&whole).unwrap();
    let cut = healthy
        .geometry
        .iter()
        .find(|r| r.def_index.is_none())
        .unwrap()
        .start;
    let mut d = whole[..cut].to_vec();
    let raw = RawModel::parse(&d).unwrap();
    for (run, prelude) in raw.geometry.iter().zip(preludes) {
        let at = run.start;
        match prelude {
            Prelude::Kept => {}
            Prelude::Declares(v) => d[at - 10..at - 6].copy_from_slice(&v.to_le_bytes()),
            Prelude::Undeclared => {
                d[at - 12..at - 8].copy_from_slice(b"IEND");
                d[at - 6] = 1;
            }
        }
    }
    let raw = RawModel::parse(&d).unwrap();
    assert!(
        raw.diagnostics
            .iter()
            .any(|x| matches!(x, Diagnostic::ContinuousFallback { .. })),
        "read by the byte scan"
    );
    assert_eq!(raw.geometry.len(), 2);
    (d, raw)
}

/// `annotation-order.skp` cut where the model's own entity list begins,
/// which the byte scan reads.
fn many_lists() -> (Vec<u8>, RawModel) {
    let whole = corpus("2017/annotation-order.skp");
    let healthy = RawModel::parse(&whole).unwrap();
    let root = healthy.geometry.iter().find(|r| r.def_index.is_none());
    let d = whole[..root.unwrap().start].to_vec();
    let raw = RawModel::parse(&d).unwrap();
    assert!(raw
        .diagnostics
        .iter()
        .any(|x| matches!(x, Diagnostic::ContinuousFallback { .. })));
    (d, raw)
}

// ---- the inputs ----

fn second_list_with_no_definition() -> (Vec<u8>, RawModel) {
    scanned([Prelude::Undeclared, Prelude::Undeclared])
}

fn index_of_no_definition() -> (Vec<u8>, RawModel) {
    scanned([Prelude::Kept, Prelude::Kept])
}

fn index_declared_twice() -> (Vec<u8>, RawModel) {
    scanned([Prelude::Declares(2642), Prelude::Kept])
}

fn every_list_owned() -> (Vec<u8>, RawModel) {
    scanned([Prelude::Undeclared, Prelude::Kept])
}

/// `nested-component.skp` with 64 zero bytes: two lists that no definition
/// owns, whose keys the file's rows name.
fn named_by_rows() -> (Vec<u8>, RawModel) {
    let mut d = corpus("2017/nested-component.skp");
    d[11_543..11_543 + 64].fill(0);
    let raw = RawModel::parse(&d).unwrap();
    assert!(raw
        .diagnostics
        .iter()
        .any(|x| matches!(x, Diagnostic::ContinuousFallback { .. })));
    (d, raw)
}

fn placed_inputs() -> [(Vec<u8>, RawModel); 5] {
    [
        second_list_with_no_definition(),
        index_of_no_definition(),
        index_declared_twice(),
        named_by_rows(),
        many_lists(),
    ]
}

/// Two lists with no declared index: the first is the model's, and the
/// second joins it.
#[test]
fn byte_scan_second_list_with_no_definition_joins_the_model() {
    let (d, _) = second_list_with_no_definition();
    keep("scan-second-root.skp", &d);
    let m = Model::parse(&d).unwrap();
    assert_eq!(reachable(&m), (8, 22));
    assert_eq!(m.faces(Entities::Root).count(), 8);
    assert_eq!(walked_faces(&m), 8);
    assert_eq!(m.definitions().count(), 1);
    assert_reported(&m, 79495, 1132);
}

/// A declared index that no definition links gets a definition, placed once.
#[test]
fn byte_scan_index_of_no_definition_gets_a_definition() {
    let (d, _) = index_of_no_definition();
    keep("scan-unlinked-index.skp", &d);
    let m = Model::parse(&d).unwrap();
    assert_placed_once(&m, 2);
    assert_reported(&m, 10133, 1182);
}

/// Two lists that declare the index one definition links: the second gets a
/// definition of its own, placed once.
#[test]
fn byte_scan_index_declared_twice_gets_a_definition() {
    let (d, _) = index_declared_twice();
    keep("scan-index-twice.skp", &d);
    let m = Model::parse(&d).unwrap();
    assert_placed_once(&m, 6);
    assert_reported(&m, 79495, 1132);
}

/// Of the two definitions one is new, and the model's one placement is of
/// it, at identity.
fn assert_placed_once(m: &Model, faces: usize) {
    assert_eq!(reachable(m), (8, 22));
    assert_eq!(m.definitions().count(), 2);
    let placed: Vec<_> = m.instances(Entities::Root).collect();
    let [one] = placed.as_slice() else {
        panic!("one placement, not {}", placed.len());
    };
    let one = m.instance(*one).unwrap();
    assert_eq!(one.transform(), skpwright::Transform::IDENTITY);
    let definition = one.definition().unwrap();
    assert_eq!(m.faces(Entities::Definition(definition)).count(), faces);
    assert_eq!(walked_faces(m), faces);
}

/// The file's rows name both keys that no definition owns, so neither gets a
/// placement: the model holds the placement and the rows it did before.
#[test]
fn a_key_the_file_names_is_not_placed_again() {
    let (d, _) = named_by_rows();
    let m = Model::parse(&d).unwrap();
    assert_eq!(reachable(&m).0, 7);
    let definitions = m.definitions().map(Entities::Definition);
    let within = std::iter::once(Entities::Root).chain(definitions);
    let handles: usize = within.map(|w| m.instances(w).count()).sum();
    let raw = RawModel::parse(&d).unwrap();
    let placed: usize = raw.geometry.iter().map(|r| r.placed.len()).sum();
    assert_eq!((handles, placed, raw.instances.len()), (1, 1, 2));
    assert_eq!(m.instances(Entities::Root).count(), 0);
    assert_reported(&m, 10352, 2479);
}

/// Many runs are one diagnostic, and the runs that hold nothing are no part
/// of it: the file has such lists, of some length, among those left out.
#[test]
fn several_runs_with_no_owner_are_one_diagnostic() {
    let (d, raw) = many_lists();
    let empty = |r: &&GeometryRun| !has_elements(r) && r.end > r.start;
    assert!(raw.geometry.iter().filter(empty).count() > 0);
    let m = Model::parse(&d).unwrap();
    assert_eq!(reachable(&m), (510, 2017));
    assert_reported(&m, 122_174, 228_722);
}

/// The number of findings of each kind.
fn findings(m: &Model) -> std::collections::BTreeMap<String, usize> {
    let mut by_kind = std::collections::BTreeMap::new();
    for f in m.validate() {
        *by_kind.entry(format!("{:?}", f.kind)).or_insert(0) += 1;
    }
    by_kind
}

fn assert_none_added(
    found: &std::collections::BTreeMap<String, usize>,
    baseline: &std::collections::BTreeMap<String, usize>,
) {
    for (kind, n) in found {
        let before = baseline.get(kind).copied().unwrap_or(0);
        assert!(*n <= before, "{kind}: {n}, {before} without the placing");
    }
}

/// The definitions, the model and the document hold together after the
/// reader has placed geometry.
#[test]
fn a_model_with_placed_geometry_validates_and_goes_through_json() {
    for (d, _) in placed_inputs() {
        let read = Model::parse(&d).unwrap();
        assert_eq!(reported(&read).len(), 1, "{:?}", read.diagnostics());
        // The model of the same read with nothing placed.
        let unplaced = Model::from_raw(RawModel::parse(&d).unwrap());
        let baseline = findings(&unplaced);
        assert_none_added(&findings(&read), &baseline);
        let loaded = Model::from_json(&read.to_json()).unwrap().model;
        assert_none_added(&findings(&loaded), &baseline);
        assert_eq!(reachable(&loaded), reachable(&read));
        assert_eq!(walked_faces(&loaded), walked_faces(&read));
        assert_eq!(reported(&loaded), reported(&read));
    }
}

/// A JSON document holds the read's diagnostics, so the model loaded from it
/// reports what the read did. The loader adds none of its own: without the
/// entry in the document, none.
#[test]
fn a_model_loaded_from_json_reports_what_the_read_did() {
    for (d, _) in [index_of_no_definition(), index_declared_twice()] {
        let read = Model::parse(&d).unwrap();
        assert_eq!(reported(&read).len(), 1);
        let json = read.to_json();
        let loaded = Model::from_json(&json).unwrap();
        assert_eq!(reported(&loaded.model), reported(&read));

        let mut document: serde_json::Value = serde_json::from_str(&json).unwrap();
        let entries = document["source"]["diagnostics"].as_array_mut().unwrap();
        let before = entries.len();
        entries.retain(|entry| !entry.to_string().contains(KIND));
        assert_eq!(entries.len(), before - 1);
        let loaded = Model::from_json(&document.to_string()).unwrap();
        assert_eq!(reported(&loaded.model), []);
    }
}

// ---- writing a scan read ----

/// The file labelled release 16: the byte scan reads it the same, and a
/// scan read of a release before 17 can be written.
fn labelled_16(mut d: Vec<u8>) -> Vec<u8> {
    let from: Vec<u8> = "{17.".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let at = d.windows(from.len()).position(|w| w == from).unwrap();
    d[at + 4] = b'6';
    d
}

fn written_in_part(d: &[u8]) -> (String, Model) {
    let m = Model::parse(d).unwrap();
    assert!(m.version().starts_with("{16."));
    let options = WriteOptions::new().release(Release::R2016);
    let written = m.to_bytes(&options).unwrap();
    let note = (written.notes.iter())
        .find(|n| n.kind() == NoteKind::ReadInPart)
        .unwrap();
    (
        note.message().to_string(),
        Model::parse(&written.bytes).unwrap(),
    )
}

#[test]
fn a_write_of_placed_geometry_says_the_reader_placed_it() {
    let (d, _) = index_of_no_definition();
    let (note, back) = written_in_part(&labelled_16(d));
    assert!(note.ends_with(PLACED), "{note}");
    let faces = |id| back.faces(Entities::Definition(id)).count();
    assert!(back.definitions().any(|id| faces(id) == 2));
}

#[test]
fn a_write_of_another_read_in_part_does_not() {
    let (d, _) = every_list_owned();
    let (note, _) = written_in_part(&labelled_16(d));
    assert!(!note.contains("placed"), "{note}");
}

/// A scan that leaves every run owned has nothing to place.
#[test]
fn a_scan_with_every_run_owned_is_not_reported() {
    let (d, _) = every_list_owned();
    let m = Model::parse(&d).unwrap();
    assert!(!m.diagnostics().iter().any(|x| {
        matches!(x, Diagnostic::Skipped { class, .. } if class.starts_with("geometry with no owner"))
    }));
    assert_eq!(m.definitions().count(), 1);
}

// ---- the archive read: one definition id twice ----

const DEFINITIONS: u16 = 0x01F9;
const DEFINITION: u16 = 0x157C;
const ENTITY_ID: [u16; 4] = [0x1388, 0x07D0, 0x05DC, 0x05DE];

/// A 2027 file of two definitions, `A` of one square and `B` of two, `B`
/// given the id of `A`. SketchUp writes no such file, and what it does with
/// one is not known.
fn archive_with_an_id_twice() -> Vec<u8> {
    let mut m = Model::new();
    for (name, squares) in [("A", 1), ("B", 2)] {
        let id = m.add_definition(name, DefinitionKind::Component).unwrap();
        for z in 0..squares {
            let z = f64::from(z);
            let square = [[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]];
            m.add_face(Entities::Definition(id), &square, &[]).unwrap();
        }
    }
    let written = m.to_bytes(&WriteOptions::new().unchecked()).unwrap().bytes;

    let mut doc = ArchiveDocument::open(&written).unwrap();
    let mut top = doc.tree().unwrap();
    let list = top.path_mut(&[DEFINITIONS, 0x1770, 0x1771]).unwrap();
    let mut records = list
        .children_mut()
        .unwrap()
        .iter_mut()
        .filter(|r| r.tag == DEFINITION);
    let (a, b) = (records.next().unwrap(), records.next().unwrap());
    let first = a.path(&ENTITY_ID).unwrap().bytes().unwrap().to_vec();
    b.path_mut(&ENTITY_ID).unwrap().set_bytes(first);
    doc.set_tree(&top);
    doc.write().unwrap()
}

/// The faces each definition reaches, by name.
fn faces(m: &Model) -> Vec<(String, usize)> {
    (m.definitions())
        .map(|id| {
            let name = m.definition(id).unwrap().name().to_string();
            (name, m.faces(Entities::Definition(id)).count())
        })
        .collect()
}

fn each_with_its_own() -> [(String, usize); 2] {
    [("A".to_string(), 1), ("B".to_string(), 2)]
}

/// The later definition gets a key of its own, so both are reached and
/// nothing is left out; the read notes the id. What SketchUp does with such
/// a file is not known.
#[test]
fn a_definition_id_twice_reads_both_definitions() {
    let file = archive_with_an_id_twice();
    keep("archive-id-twice.skp", &file);
    let m = Model::parse(&file).unwrap();
    assert_eq!(faces(&m), each_with_its_own());
    let skipped = |x: &&Diagnostic| matches!(x, Diagnostic::Skipped { .. });
    assert_eq!(m.diagnostics().iter().filter(skipped).count(), 0);
    assert!(!m.read_in_part(), "{:?}", m.diagnostics());
    let noted = m.diagnostics().iter().any(
        |x| matches!(x, Diagnostic::UnusualValue { class, .. } if class.contains("definition")),
    );
    assert!(noted, "{:?}", m.diagnostics());
}

/// A rewrite keeps the second definition's own entities. What SketchUp does
/// with such a file is not known.
#[test]
fn a_definition_id_twice_is_rewritten_with_both_definitions() {
    let read = Model::parse(&archive_with_an_id_twice()).unwrap();
    let written = read.to_bytes(&WriteOptions::new().unchecked()).unwrap();
    let back = Model::parse(&written.bytes).unwrap();
    assert_eq!(faces(&back), each_with_its_own());
}

// ---- the archive read: ids that placements name, and the top of the range

const ENTITY_ID_HEADER: [u16; 3] = [0x1388, 0x07D0, 0x05DC];
/// The definition that the model's own placement names.
const ROOT_PLACEMENT_DEFINITION: [u16; 5] = [0x01F6, 0x1388, 0x138C, 0x1964, 0x1967];

/// A 2027 file of the definitions `A`, `B`, ... of one, two, ... squares,
/// with one placement in the model, of the definition at `placed`.
/// `damage` is given the records of the definitions, in list order.
fn archive_of(n: u32, placed: usize, damage: impl FnOnce(&mut [&mut Record])) -> Vec<u8> {
    let mut m = Model::new();
    let mut ids = Vec::new();
    for (k, name) in ["A", "B", "C"].into_iter().take(n as usize).enumerate() {
        let id = m.add_definition(name, DefinitionKind::Component).unwrap();
        for z in 0..=k {
            let z = z as f64;
            let square = [[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]];
            m.add_face(Entities::Definition(id), &square, &[]).unwrap();
        }
        ids.push(id);
    }
    m.add_instance(Entities::Root, ids[placed], skpwright::Transform::IDENTITY)
        .unwrap();
    let written = m.to_bytes(&WriteOptions::new().unchecked()).unwrap().bytes;

    let mut doc = ArchiveDocument::open(&written).unwrap();
    let mut top = doc.tree().unwrap();
    let list = top.path_mut(&[DEFINITIONS, 0x1770, 0x1771]).unwrap();
    let mut records: Vec<&mut Record> = (list.children_mut().unwrap().iter_mut())
        .filter(|r| r.tag == DEFINITION)
        .collect();
    damage(&mut records);
    doc.set_tree(&top);
    doc.write().unwrap()
}

fn id_of(definition: &Record) -> Vec<u8> {
    definition
        .path(&ENTITY_ID)
        .unwrap()
        .bytes()
        .unwrap()
        .to_vec()
}

fn set_id(definition: &mut Record, id: Vec<u8>) {
    definition.path_mut(&ENTITY_ID).unwrap().set_bytes(id);
}

/// The definition names of the model's own placements, `None` for one that
/// reaches no definition.
fn placed_names(m: &Model) -> Vec<Option<String>> {
    (m.instances(Entities::Root))
        .map(|i| {
            let id = m.instance(i)?.definition()?;
            Some(m.definition(id)?.name().to_string())
        })
        .collect()
}

/// `C` loses its id, so it is skipped and the placement of it names an id of
/// no definition kept: the one after `B`'s. `A` is given the id of `B`. The
/// key made for `B` must not be the one the placement names.
#[test]
fn a_fresh_key_is_not_one_a_placement_names() {
    let file = archive_of(3, 2, |d| {
        let number = |r: &Record| {
            let mut four = [0; 4];
            let held = id_of(r);
            four[..held.len()].copy_from_slice(&held);
            u32::from_le_bytes(four)
        };
        assert_eq!(number(d[2]), number(d[1]) + 1, "ids are consecutive");
        let second = id_of(d[1]);
        set_id(d[0], second);
        let header = d[2].path_mut(&ENTITY_ID_HEADER).unwrap();
        header.children_mut().unwrap().retain(|r| r.tag != 0x05DE);
    });
    keep("archive-id-twice-dangling.skp", &file);
    let m = Model::parse(&file).unwrap();
    assert_eq!(faces(&m), each_with_its_own());
    let placed = placed_names(&m);
    assert!(
        placed.iter().all(Option::is_none),
        "the placement of the lost definition reaches {placed:?}"
    );
}

/// No key lies above `u32::MAX`; an unused one lies below it.
#[test]
fn a_definition_id_twice_at_the_top_of_the_range_reads_both() {
    let file = archive_of(2, 0, |d| {
        for r in d {
            set_id(r, u32::MAX.to_le_bytes().to_vec());
        }
    });
    // The placement follows `A`, the first definition of the id it names.
    let mut doc = ArchiveDocument::open(&file).unwrap();
    let mut top = doc.tree().unwrap();
    let named = top.path_mut(&ROOT_PLACEMENT_DEFINITION).unwrap();
    named.set_bytes(u32::MAX.to_le_bytes().to_vec());
    doc.set_tree(&top);
    let file = doc.write().unwrap();
    keep("archive-id-twice-top.skp", &file);
    let m = Model::parse(&file).unwrap();
    assert_eq!(faces(&m), each_with_its_own());
    let written = m.to_bytes(&WriteOptions::new().unchecked()).unwrap();
    assert_eq!(
        faces(&Model::parse(&written.bytes).unwrap()),
        each_with_its_own()
    );
}

/// An id at the top of the range that one definition holds stays recorded
/// when another id is repeated, so a write gives it another and says so.
#[test]
fn a_single_id_at_the_top_of_the_range_is_kept_beside_a_repeated_one() {
    let top = |repeated: bool| {
        archive_of(3, 1, |d| {
            set_id(d[0], u32::MAX.to_le_bytes().to_vec());
            if repeated {
                let second = id_of(d[1]);
                set_id(d[2], second);
            }
        })
    };
    for repeated in [false, true] {
        let m = Model::parse(&top(repeated)).unwrap();
        let written = m.to_bytes(&WriteOptions::new().unchecked()).unwrap();
        assert!(
            (written.notes.iter()).any(|n| n.kind() == NoteKind::RenumberedPersistentId),
            "repeated {repeated}: {:?}",
            written.notes
        );
        let back = Model::parse(&written.bytes).unwrap();
        assert_eq!(faces(&back), faces(&m), "repeated {repeated}");
        let raw = RawModel::parse(&written.bytes).unwrap();
        assert!(
            !raw.to_json().contains(&u32::MAX.to_string()),
            "repeated {repeated}: the id is still stored"
        );
    }
}

/// What names a repeated id means the first definition of the list.
#[test]
fn a_placement_of_a_repeated_id_means_the_first_definition() {
    let file = archive_of(2, 1, |d| {
        let second = id_of(d[1]);
        set_id(d[0], second);
    });
    let m = Model::parse(&file).unwrap();
    assert_eq!(faces(&m), each_with_its_own());
    assert_eq!(placed_names(&m), [Some("A".to_string())]);
    let raw = RawModel::parse(&file).unwrap();
    let rows: Vec<_> = raw
        .instances
        .iter()
        .map(|i| i.definition.as_deref())
        .collect();
    assert_eq!(rows, [Some("A")]);
}

// ---- no read, no diagnostic ----

#[test]
fn a_model_built_in_code_is_not_reported() {
    let mut m = Model::new();
    let id = m.add_definition("A", DefinitionKind::Component).unwrap();
    let triangle = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    for within in [Entities::Root, Entities::Definition(id)] {
        m.add_face(within, &triangle, &[]).unwrap();
    }
    assert_eq!(reported(&m), []);
    assert!(!m.read_in_part());
}
