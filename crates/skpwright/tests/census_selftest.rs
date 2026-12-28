//! The census comparison on files with known changes: it must report each
//! change to content as a loss, and nothing else.
//!
//! # Interfaces the census must keep or provide
//!
//! Everything here uses `skpwright::unstable::census::{leaves, Leaf,
//! LeafValue, IdMap}` and `census::{compare, census, Skip, Class,
//! Difference}` as they are. No signature changes. Behaviour wanted:
//!
//! - The identity and spelling rules act on the leaves `leaves` gives today:
//!   the identity of an object without a persistent id is the owner id in
//!   `leaves` (design D12); every order, spelling and identity entry of D15
//!   acts in `compare` (tests here change leaves and compare them, so a rule
//!   that acts only while leaves are read is not seen by them). The leaf
//!   paths the tests name must keep their spelling.
//! - `leaves` gives a leaf with a path starting `File17.option_sets[<name>]`
//!   for a stream option set with no entries.
//! - `census` compares a file read in part, whatever made it partial, and a
//!   value the read reported lost that differs is a loss.

mod common;

#[path = "common/census.rs"]
mod census;
#[path = "common/census_directory.rs"]
mod directory;

use std::collections::BTreeMap;

use census::*;
use common::corpus_bytes;
use skpwright::unstable::census::{leaves, occurrences, IdMap, Leaf, LeafValue, LOCAL, SYNTHETIC};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{
    patch_constant, ArchiveDocument, ArchiveTarget, Body, Build, Record, StreamDocument, INCH,
};
use skpwright::{
    Dictionary, Entities, FaceTexture, NoteKind, OwnerId, Release, Value, WriteEnv, WriteOptions,
};

const ARCHIVE: &str = "2026/box-two-materials.skp";
const STREAM: &str = "2017/box.skp";
const REMOVED: &str = "materials/_1/material.xml";
/// Its leaves' paths: the folder of a material is `*`.
const REMOVED_LEAVES: &str = "materials/*/material.xml";
const VERTEX_POINT: u16 = 0x09C5;

fn read_leaves(bytes: &[u8]) -> Vec<Leaf> {
    let l = leaves(bytes).expect("leaves");
    assert!(!l.is_empty(), "a file has leaves");
    l
}

fn losses(d: &[Difference]) -> Vec<&Difference> {
    d.iter().filter(|d| d.class == Class::Loss).collect()
}

/// An id that owns a leaf and that another owner's leaf refers to, and an id
/// no leaf holds.
fn renumbering(source: &[Leaf]) -> (u32, u32) {
    let old = source
        .iter()
        .filter_map(|l| l.owner)
        .filter(|&id| id != 0)
        .find(|&id| {
            source.iter().any(|l| {
                l.owner != Some(id) && matches!(&l.value, LeafValue::Ids(v) if v.contains(&id))
            })
        })
        .expect("an owner that another leaf refers to, as LeafValue::Ids");
    let top = source
        .iter()
        .flat_map(|l| {
            let refs = match &l.value {
                LeafValue::Ids(v) => v.clone(),
                _ => Vec::new(),
            };
            l.owner.into_iter().chain(refs)
        })
        .max()
        .unwrap_or(0);
    (old, top + 1000)
}

/// The leaves as a writer that gave `old` the id `new` would give them.
fn renumber(leaves: &[Leaf], old: u32, new: u32) -> Vec<Leaf> {
    let swap = |id: u32| if id == old { new } else { id };
    leaves
        .iter()
        .map(|l| Leaf {
            path: l.path.clone(),
            owner: l.owner.map(swap),
            value: match &l.value {
                LeafValue::Ids(v) => LeafValue::Ids(v.iter().map(|&i| swap(i)).collect()),
                other => other.clone(),
            },
        })
        .collect()
}

/// Move the x of the first vertex record one inch; the old and new value.
fn move_first_vertex(r: &mut Record) -> Option<(f64, f64)> {
    let tag = r.tag;
    match &mut r.body {
        Body::Leaf(bytes) if tag == VERTEX_POINT => {
            let old = f64::from_le_bytes(bytes.get(..8)?.try_into().ok()?);
            let new = old + 1.0;
            bytes[..8].copy_from_slice(&new.to_le_bytes());
            Some((old, new))
        }
        Body::Leaf(_) => None,
        Body::Kids(kids) => kids.iter_mut().find_map(move_first_vertex),
    }
}

#[test]
fn a_file_compared_with_itself_has_no_difference() {
    for rel in [ARCHIVE, STREAM] {
        let bytes = corpus_bytes(rel);
        let a = read_leaves(&bytes);
        let b = read_leaves(&bytes);
        assert_eq!(compare(&a, &b, &IdMap::new(), &[]), vec![], "{rel}");
    }
}

#[test]
fn an_archive_change_and_a_removed_entry_are_losses_and_a_renumbered_id_is_not() {
    let bytes = corpus_bytes(ARCHIVE);
    let mut doc = ArchiveDocument::open(&bytes).unwrap();
    let mut tree = doc.tree().unwrap();
    let (old_x, new_x) = move_first_vertex(&mut tree).expect("a vertex record");
    doc.set_tree(&tree);
    assert!(doc.remove_entry(REMOVED), "{REMOVED}");

    let source = read_leaves(&bytes);
    let (old, new) = renumbering(&source);
    let written = renumber(&read_leaves(&doc.write().unwrap()), old, new);
    let map: IdMap = BTreeMap::from([(old, new)]);

    let diffs = compare(&source, &written, &map, &[]);
    let lost = losses(&diffs);
    let (entry, other): (Vec<&Difference>, Vec<&Difference>) = lost
        .into_iter()
        .partition(|d| d.path.starts_with(REMOVED_LEAVES));
    assert!(!entry.is_empty(), "the removed entry is a loss");
    assert!(entry.iter().all(|d| d.written.is_none()), "{entry:?}");
    assert_eq!(other.len(), 1, "one changed leaf: {other:#?}");
    assert!(other[0].path.starts_with("model.dat"), "{}", other[0].path);
    assert_eq!(other[0].source, Some(LeafValue::Float(old_x)));
    assert_eq!(other[0].written, Some(LeafValue::Float(new_x)));
}

#[test]
fn a_stream_field_change_is_a_loss_and_a_renumbered_id_is_not() {
    let bytes = corpus_bytes(STREAM);
    let model = Model::parse(&bytes).unwrap();
    let pid = model
        .geometry
        .iter()
        .find_map(|g| g.mesh.edges.first())
        .expect("an edge")
        .pid;
    let mut doc = StreamDocument::open(&bytes).unwrap();
    doc.set_hidden(pid, true).unwrap();

    let source = read_leaves(&bytes);
    let (old, new) = renumbering(&source);
    let written = renumber(&read_leaves(&doc.write()), old, new);
    let map: IdMap = BTreeMap::from([(old, new)]);

    let diffs = compare(&source, &written, &map, &[]);
    let lost = losses(&diffs);
    assert_eq!(lost.len(), 1, "one changed field: {lost:#?}");
    assert_eq!(lost[0].owner, Some(pid));
    assert!(lost[0].source.is_some() && lost[0].written.is_some());
    assert_ne!(lost[0].source, lost[0].written);
}

#[test]
fn a_renumbered_id_without_a_map_is_a_loss() {
    for rel in [ARCHIVE, STREAM] {
        let source = read_leaves(&corpus_bytes(rel));
        let (old, new) = renumbering(&source);
        let written = renumber(&source, old, new);
        let diffs = compare(&source, &written, &IdMap::new(), &[]);
        assert!(!losses(&diffs).is_empty(), "{rel}");
    }
}

/// A preview the file held is content: only one added where it held none is
/// named (design "After the diagnosis").
#[test]
fn a_thumbnail_that_is_changed_or_lost_is_a_loss() {
    for thumb in ["meta/model_thumbnail.png", "meta/preview_thumbnail.png"] {
        let bytes = corpus_bytes(ARCHIVE);
        let source = read_leaves(&bytes);

        let mut doc = ArchiveDocument::open(&bytes).unwrap();
        let mut png = doc.entry(thumb).unwrap().to_vec();
        *png.last_mut().unwrap() ^= 1;
        doc.set_entry(thumb, png);
        let changed = read_leaves(&doc.write().unwrap());
        some_loss(&source, &changed, &format!("{thumb} changed"));

        assert!(doc.remove_entry(thumb));
        let removed = read_leaves(&doc.write().unwrap());
        let diffs = compare(&source, &removed, &IdMap::new(), &[]);
        let lost = losses(&diffs);
        assert!(!lost.is_empty());
        assert!(lost.iter().all(|d| d.path.starts_with(thumb)), "{lost:#?}");
        no_loss(&removed, &source, &format!("{thumb} added"));
    }
}

fn one_leaf(path: &str, value: LeafValue) -> [Leaf; 1] {
    [Leaf {
        path: path.to_string(),
        owner: Some(7),
        value,
    }]
}

fn class_of(path: &str, a: LeafValue, b: LeafValue, notes: &[NoteKind]) -> Class {
    let diffs = compare(&one_leaf(path, a), &one_leaf(path, b), &IdMap::new(), notes);
    assert_eq!(diffs.len(), 1, "{path}: {diffs:?}");
    diffs[0].class
}

/// The float `steps` units in the last place from `x`, `x` positive.
fn ulps_from(x: f64, steps: i64) -> LeafValue {
    LeafValue::Float(f64::from_bits(x.to_bits().wrapping_add_signed(steps)))
}

/// The rounding rule on a list of its own: [`ROUNDING`] lists no path.
const RULE: Rounding = Rounding {
    ulps: ROUNDING.ulps,
    paths: &["Length17.value[*]"],
};

#[test]
fn rounding_allows_eight_ulp_and_not_nine() {
    assert_eq!(ROUNDING.ulps, 8);
    let x = skpwright::unstable::INCH;
    for (steps, near) in [(8, true), (-8, true), (9, false), (-9, false)] {
        let y = f64::from_bits(x.to_bits().wrapping_add_signed(steps));
        assert_eq!(RULE.covers("Length17.value[2]", x, y), near, "{steps} ulp");
    }
}

#[test]
fn rounding_applies_to_its_paths_only() {
    let x = skpwright::unstable::INCH;
    let y = f64::from_bits(x.to_bits() + 1);
    assert!(!RULE.covers("no/such/path", x, y));
    let got = class_of("no/such/path", LeafValue::Float(x), ulps_from(x, 1), &[]);
    assert_eq!(got, Class::Loss);
}

#[test]
fn a_denormal_rounds_only_to_zero_or_a_denormal() {
    let tiny = f64::from_bits(1000);
    let largest = f64::from_bits(0x000F_FFFF_FFFF_FFFF);
    let path = "Length17.value[0]";
    for (a, b) in [(tiny, 0.0), (0.0, tiny), (-0.0, tiny), (tiny, largest)] {
        assert!(RULE.covers(path, a, b), "{a:e} {b:e}");
    }
    for (a, b) in [
        (largest, f64::MIN_POSITIVE),
        (f64::MIN_POSITIVE, largest),
        (0.0, 1e-300),
        (tiny, 1.0),
    ] {
        assert!(!RULE.covers(path, a, b), "{a:e} {b:e}");
    }
    assert!(!RULE.covers("Length17.other", tiny, 0.0));
}

#[test]
fn a_difference_is_noted_by_its_note_kind_only() {
    let &(kind, pattern) = NOTED_PATHS.first().expect("NOTED_PATHS has an entry");
    let path = pattern.replace('*', "x");
    let other = *NoteKind::ALL
        .iter()
        .find(|k| NOTED_PATHS.iter().all(|(n, _)| n != *k))
        .expect("a kind that notes no path");
    let value = |s: &str| LeafValue::Str(s.to_string());
    let class = |notes: &[NoteKind]| class_of(&path, value("a"), value("b"), notes);
    assert_eq!(class(&[kind]), Class::Noted);
    assert_ne!(class(&[]), Class::Noted);
    assert_ne!(class(&[other]), Class::Noted);
}

#[test]
fn a_write_with_ids_gives_the_bytes_and_notes_of_the_write_without() {
    let env = WriteEnv::new(CLOCK, 0);

    let m = Model::parse(&corpus_bytes(ARCHIVE)).unwrap();
    let target = ArchiveTarget::Build(Build::of_model(&m).expect("a row"));
    let (bytes, notes, _) = m.to_archive_with_ids(target, env).unwrap();
    assert_eq!((bytes, notes), m.to_archive_with(target, env).unwrap());

    let m = Model::parse(&corpus_bytes(STREAM)).unwrap();
    let release = Release::R2017;
    let (bytes, notes, _) = m.to_stream_with_ids(release, env).unwrap();
    let doc = StreamDocument::from_model_with(&m, release, env).unwrap();
    assert_eq!(bytes, doc.write());
    assert_eq!(notes, doc.notes());
}

// ---------------------------------------------------------------- artefacts
//
// Each class of difference the census once reported for itself (rulings
// X1 to X5), shown gone on a file that has it, and shown present where
// the fix is taken away.

const GEOMETRY: [&str; 5] = ["Vertex17.", "Edge17.", "EdgeUse17.", "Loop17.", "Face17."];

fn geometry_losses(diffs: &[Difference]) -> Vec<&Difference> {
    diffs
        .iter()
        .filter(|d| d.class == Class::Loss && GEOMETRY.iter().any(|p| d.path.starts_with(p)))
        .collect()
}

/// X1: `corpus/2017/house.skp` holds 357 ids on more than one entity. Each
/// such object is its own owner, matched to what the writer gave its entity.
#[test]
fn entities_that_held_one_id_are_compared_per_occurrence() {
    let rel = "2017/house.skp";
    let bytes = corpus_bytes(rel);
    let occ = occurrences(&bytes).unwrap();
    let shared = occ.iter().filter(|o| o.owner >= LOCAL).count();
    assert!(shared >= 816, "{shared} objects named by their slot");

    let c = census(&bytes, false, rel).unwrap();
    let lost = geometry_losses(&c.diffs);
    assert!(lost.is_empty(), "{:#?}", &lost[..lost.len().min(5)]);
    assert!(
        c.diffs
            .iter()
            .any(|d| d.class == Class::Identity && d.path == "Edge17.pre.pid"),
        "a replaced id is identity (I2)"
    );

    // The map by id alone cannot tell the entities apart.
    let m = Model::parse(&bytes).unwrap();
    let (written, _, ids) = m
        .to_stream_with_ids(Release::R2017, WriteEnv::new(CLOCK, 0))
        .unwrap();
    assert!(!ids.replaced.is_empty());
    let diffs = compare(&read_leaves(&bytes), &read_leaves(&written), &ids.map, &[]);
    assert!(!geometry_losses(&diffs).is_empty());
}

/// X2: the release 3 writer reads its own file back before it is done; the
/// slot map is composed over both passes, so its files compare by entity.
#[test]
fn a_release_3_write_maps_slots_through_both_passes() {
    let rel = "3/face-with-hole.skp";
    let bytes = corpus_bytes(rel);
    // Without what the read carries, the entity lists in the order read
    // among it, the writer moves the objects to other slots.
    let mut m = Model::parse(&bytes).unwrap();
    m.carried = Default::default();
    let (written, _, ids) = m
        .to_stream_with_ids(Release::R3, WriteEnv::new(CLOCK, 0))
        .unwrap();
    assert!(!ids.map.is_empty());
    assert!(ids.map.iter().all(|(&s, &w)| s >= LOCAL && w >= LOCAL));

    let c = census(&bytes, false, rel).unwrap();
    let lost = geometry_losses(&c.diffs);
    assert!(lost.is_empty(), "{:#?}", &lost[..lost.len().min(5)]);

    let diffs = compare(
        &read_leaves(&bytes),
        &read_leaves(&written),
        &IdMap::new(),
        &[],
    );
    assert!(!geometry_losses(&diffs).is_empty());
}

/// X3: the hatch pattern list (`0x0211`) is a record list the reader
/// parses, though the record tree keeps it a leaf: its id goes through the
/// map and each value inside is a leaf of its own.
#[test]
fn a_record_list_the_readers_parse_is_compared_record_by_record() {
    let bytes = corpus_bytes("2027/f-hatch-pattern.skp");
    let source = read_leaves(&bytes);
    assert!(!source.iter().any(|l| l.path.ends_with("/0211")), "no blob");
    let at = source
        .iter()
        .position(|l| l.path.ends_with("/0211/7d00/7d01/7d0a/05dc/05de"))
        .expect("the pattern's own id");
    let LeafValue::Ids(v) = &source[at].value else {
        panic!("an id")
    };
    let old = v[0];
    assert_eq!(source[at].owner, Some(old));
    let new = 0x5000_0000;
    let mut written = renumber(&source, old, new);
    let map: IdMap = BTreeMap::from([(old, new)]);
    assert_eq!(compare(&source, &written, &map, &[]), vec![]);

    let name = written
        .iter_mut()
        .find(|l| l.path.ends_with("/0211/7d00/7d01/7d0a/7d15"))
        .expect("the pattern's name");
    name.value = LeafValue::Str("Other".into());
    let diffs = compare(&source, &written, &map, &[]);
    let lost = losses(&diffs);
    assert_eq!(lost.len(), 1, "{lost:#?}");
    assert!(lost[0].path.ends_with("/7d15"));
    assert_eq!(lost[0].owner, Some(old));
}

/// The style document of `corpus/2026/style-sketchy.skp` that binds a
/// prefix `n1` and its text.
fn style_with_prefix(doc: &ArchiveDocument) -> (String, String) {
    doc.entry_names()
        .into_iter()
        .filter(|n| n.ends_with("style.xml"))
        .map(|n| {
            (
                n.to_string(),
                String::from_utf8_lossy(doc.entry(n).unwrap()).into_owned(),
            )
        })
        .find(|(_, x)| x.contains("xmlns:n1="))
        .expect("a style that binds n1")
}

/// X4: an element or attribute is its namespace URI and local name; the
/// prefix and its declaration are encoding.
#[test]
fn xml_names_are_compared_by_namespace_not_prefix() {
    let bytes = corpus_bytes("2026/style-sketchy.skp");
    let source = read_leaves(&bytes);
    let mut doc = ArchiveDocument::open(&bytes).unwrap();
    let (name, xml) = style_with_prefix(&doc);

    let renamed = xml.replace("n1:", "zz:").replace("xmlns:n1=", "xmlns:zz=");
    doc.set_entry(&name, renamed.into_bytes());
    let diffs = compare(
        &source,
        &read_leaves(&doc.write().unwrap()),
        &IdMap::new(),
        &[],
    );
    assert!(!diffs.is_empty());
    assert!(losses(&diffs).is_empty(), "{diffs:#?}");
    assert!(
        diffs.iter().all(|d| d.path.contains("@xmlns:")),
        "{diffs:#?}"
    );

    let moved = xml.replace("1.0/wmlist\"", "1.0/other\"");
    assert_ne!(moved, xml);
    doc.set_entry(&name, moved.into_bytes());
    let diffs = compare(
        &source,
        &read_leaves(&doc.write().unwrap()),
        &IdMap::new(),
        &[],
    );
    assert!(
        losses(&diffs).iter().any(|d| d.path.contains("wmlist")),
        "another URI is another name"
    );
}

/// Rename the record `0x32cc` that holds `from`.
fn rename_folder(r: &mut Record, from: &str, to: &str) -> bool {
    let tag = r.tag;
    match &mut r.body {
        Body::Leaf(b) if tag == 0x32CC && b.as_slice() == from.as_bytes() => {
            *b = to.as_bytes().to_vec();
            true
        }
        Body::Leaf(_) => false,
        Body::Kids(kids) => kids.iter_mut().any(|k| rename_folder(k, from, to)),
    }
}

/// X5: a material's documents are paired by the material, so a renamed
/// folder is one difference, on the folder record.
#[test]
fn a_material_document_is_paired_by_its_material_not_its_folder() {
    let bytes = corpus_bytes(ARCHIVE);
    let source = read_leaves(&bytes);
    let mut doc = ArchiveDocument::open(&bytes).unwrap();
    let mut tree = doc.tree().unwrap();
    assert!(rename_folder(&mut tree, "_1", "renamed"));
    doc.set_tree(&tree);
    let names: Vec<String> = doc
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with("materials/_1/"))
        .map(String::from)
        .collect();
    assert!(names.iter().any(|n| n.ends_with("material.xml")));
    for n in &names {
        let data = doc.entry(n).unwrap().to_vec();
        assert!(doc.remove_entry(n));
        doc.set_entry(&n.replace("materials/_1/", "materials/renamed/"), data);
    }
    let written = read_leaves(&doc.write().unwrap());
    assert!(written
        .iter()
        .any(|l| l.path.starts_with("materials/*/material.xml") && l.owner.is_some()));
    let diffs = compare(&source, &written, &IdMap::new(), &[]);
    let lost = losses(&diffs);
    assert_eq!(lost.len(), 1, "{lost:#?}");
    assert!(lost[0].path.ends_with("/32cc"), "{}", lost[0].path);
    assert_eq!(lost[0].written, Some(LeafValue::Str("renamed".into())));
}

// ---------------------------------------------------------------- helpers

/// The leaf at the path, the first whose value `pick` takes.
fn find(l: &[Leaf], path: &str, pick: impl Fn(&LeafValue) -> bool) -> usize {
    l.iter()
        .position(|x| x.path == path && pick(&x.value))
        .unwrap_or_else(|| panic!("no leaf {path}"))
}

fn ids_of(l: &[Leaf], path: &str) -> Vec<u32> {
    let LeafValue::Ids(v) = &l[find(l, path, |_| true)].value else {
        panic!("{path}: ids")
    };
    v.clone()
}

fn lost(source: &[Leaf], written: &[Leaf]) -> Vec<Difference> {
    compare(source, written, &IdMap::new(), &[])
        .into_iter()
        .filter(|d| d.class == Class::Loss)
        .collect()
}

#[track_caller]
fn no_loss(source: &[Leaf], written: &[Leaf], what: &str) {
    let d = lost(source, written);
    assert!(d.is_empty(), "{what}: {:#?}", &d[..d.len().min(5)]);
}

#[track_caller]
fn some_loss(source: &[Leaf], written: &[Leaf], what: &str) {
    assert!(
        !lost(source, written).is_empty(),
        "{what}: must still be a loss"
    );
}

/// `l` with the leaf at `at` set to `value`.
fn with(l: &[Leaf], at: usize, value: LeafValue) -> Vec<Leaf> {
    let mut out = l.to_vec();
    out[at].value = value;
    out
}

/// `l` without the leaf at `at`.
fn without(l: &[Leaf], at: usize) -> Vec<Leaf> {
    let mut out = l.to_vec();
    out.remove(at);
    out
}

fn leaf(path: &str, owner: Option<u32>, value: LeafValue) -> Leaf {
    Leaf {
        path: path.to_string(),
        owner,
        value,
    }
}

fn ids(v: &[u32]) -> LeafValue {
    LeafValue::Ids(v.to_vec())
}

/// An owner id no corpus file holds, in the range of the stand-ins.
const FAKE: u32 = 0x7abc_0000;

// ------------------------------------------------- D12: pairing by identity

fn dictionary(name: &str, n: i32) -> Dictionary {
    let mut d = Dictionary::new(name);
    d.entries.push(("k".to_string(), Value::Int(n)));
    d
}

/// `2017/box.skp` with `edit` applied, written at 2017.
fn edited_box(edit: impl FnOnce(&mut skpwright::Model)) -> Vec<Leaf> {
    let mut m = skpwright::Model::parse(&corpus_bytes(STREAM)).unwrap();
    edit(&mut m);
    let options = WriteOptions::new()
        .release(Release::R2017)
        .env(WriteEnv::new(CLOCK, 0))
        .unchecked();
    let written = m.to_bytes(&options).unwrap();
    read_leaves(&written.bytes)
}

fn four_faces(m: &skpwright::Model) -> Vec<skpwright::FaceId> {
    let f: Vec<_> = m.faces(Entities::Root).take(4).collect();
    assert_eq!(f.len(), 4);
    f
}

/// Attribute containers have no persistent id. Without the dictionary of the
/// first of four faces, only what that face held is missing and its pointer
/// differs: the containers of the other faces are still theirs.
#[test]
fn one_dropped_container_is_one_difference_and_shifts_no_other() {
    let set = |m: &mut skpwright::Model, from: usize| {
        let faces = four_faces(m);
        for (i, f) in faces.into_iter().enumerate().skip(from) {
            m.set_attributes(OwnerId::Face(f), vec![dictionary("spec", 10 + i as i32)])
                .unwrap();
        }
    };
    let all = edited_box(|m| set(m, 0));
    let dropped = edited_box(|m| set(m, 1));
    let d = lost(&all, &dropped);
    let pointer: Vec<_> = d
        .iter()
        .filter(|d| d.written.is_some() && d.source.is_some())
        .collect();
    assert_eq!(pointer.len(), 1, "one changed leaf: {d:#?}");
    assert_eq!(pointer[0].path, "Face17.pre.attrs");
    assert!(
        d.iter().all(|d| d.source.is_some()),
        "nothing added: {d:#?}"
    );
    let gone: std::collections::BTreeSet<_> = d
        .iter()
        .filter(|d| d.written.is_none())
        .map(|d| d.owner)
        .collect();
    assert_eq!(gone.len(), 2, "the container and its dictionary: {d:#?}");
}

/// A dictionary's identity includes its name: without the first of two, the
/// second is not compared with it.
#[test]
fn one_dropped_dictionary_is_told_by_its_name() {
    let set = |m: &mut skpwright::Model, both: bool| {
        for (i, f) in four_faces(m).into_iter().enumerate() {
            let mut d = vec![dictionary("second", 2)];
            if i != 0 || both {
                d.insert(0, dictionary("first", 1));
            }
            m.set_attributes(OwnerId::Face(f), d).unwrap();
        }
    };
    let all = edited_box(|m| set(m, true));
    let dropped = edited_box(|m| set(m, false));
    let d = lost(&all, &dropped);
    let changed: Vec<_> = d
        .iter()
        .filter(|d| d.written.is_some() && d.source.is_some())
        .collect();
    assert_eq!(changed.len(), 1, "one changed list: {d:#?}");
    assert_eq!(changed[0].path, "AttrContainer.dictionaries");
    assert!(
        d.iter().all(|d| d.source.is_some()),
        "nothing added: {d:#?}"
    );
    let gone: std::collections::BTreeSet<_> = d
        .iter()
        .filter(|d| d.written.is_none())
        .map(|d| d.owner)
        .collect();
    assert_eq!(gone.len(), 1, "the one dictionary: {d:#?}");
}

/// A placement has no persistent id either: its identity is its holder's and
/// its position among the placements.
#[test]
fn one_dropped_placement_shifts_no_other() {
    let set = |m: &mut skpwright::Model, from: usize| {
        let faces = four_faces(m);
        for (i, f) in faces.into_iter().enumerate().skip(from) {
            let mut t = FaceTexture::identity();
            t.front[6] = 1.0 + i as f64;
            m.face_mut(f).unwrap().set_texture(Some(t)).unwrap();
        }
    };
    let all = edited_box(|m| set(m, 0));
    let dropped = edited_box(|m| set(m, 1));
    assert!(all.iter().any(|l| l.path.starts_with("Ftc17.")), "premise");
    let d = lost(&all, &dropped);
    assert!(
        d.iter()
            .all(|d| d.written.is_none() || d.path == "Face17.pre.attrs"),
        "{d:#?}"
    );
    assert!(
        d.iter().all(|d| d.source.is_some()),
        "nothing added: {d:#?}"
    );
    let gone: std::collections::BTreeSet<_> = d
        .iter()
        .filter(|d| d.written.is_none())
        .map(|d| d.owner)
        .collect();
    assert_eq!(gone.len(), 2, "the container and the placement: {d:#?}");
}

#[test]
fn an_option_set_with_no_entries_has_a_leaf_and_its_removal_shows() {
    let source = read_leaves(&corpus_bytes("2018/box.skp"));
    // Both are written empty (the stock box has no entry in either; the 2017 file holds no
    // PrintOptions).
    for set in ["NamedOptions", "PrintOptions"] {
        let prefix = format!("File17.option_sets[{set}]");
        let at = source
            .iter()
            .position(|l| l.path.starts_with(&prefix))
            .unwrap_or_else(|| panic!("{set} has a leaf"));
        some_loss(&source, &without(&source, at), set);
    }
}

// ------------------------------------------- D14: which files are compared

/// A `constant` Skipped does not stop the census; the constant is a loss.
#[test]
fn a_file_partial_only_by_constants_is_compared() {
    let bytes = patch_constant(
        &corpus_bytes("2019/box.skp"),
        "constant LineStyle17.zero",
        0,
        &1u16.to_le_bytes(),
    )
    .expect("patched");
    assert!(Model::parse(&bytes).unwrap().read_in_part(), "premise");
    let c = census(&bytes, false, "patched").unwrap_or_else(|e| panic!("{e:?}"));
    let d: Vec<_> = c
        .diffs
        .iter()
        .filter(|d| d.path == "LineStyle17.zero")
        .collect();
    assert_eq!(d.len(), 1, "{:#?}", c.diffs);
    assert_eq!(d[0].class, Class::Loss);
    assert_eq!(losses(&c.diffs).len(), 1, "{:#?}", losses(&c.diffs));
    assert!(c.in_part, "it fails by that too");
}

#[test]
fn a_file_partial_for_another_reason_is_compared() {
    let mut doc = ArchiveDocument::open(&corpus_bytes(ARCHIVE)).unwrap();
    doc.set_entry("materials/nobody/material.xml", vec![1, 2, 3]);
    let bytes = doc.write().unwrap();
    assert!(Model::parse(&bytes).unwrap().read_in_part(), "premise");
    let mut c = census(&bytes, false, "junk").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(c.in_part);
    let lost = losses(&c.diffs).len();
    assert!(lost > 0, "the entry is not written back");
    let unmet = excuse_listed("the hash of a file that is not listed", true, &mut c.diffs);
    assert!(unmet.is_empty(), "{unmet:?}");
    assert_eq!(losses(&c.diffs).len(), lost, "nothing is excused unlisted");
}

/// What a file's section names is excused, in the number it states, and
/// nothing else in the file; a line that no longer applies is told.
#[test]
fn the_differences_named_for_a_file_are_excused_and_no_other() {
    let hash = "ab".repeat(32);
    let text = format!(
        "# a comment\n{hash}  in-part\n  removed    2  watermarks/*\n  \
         added      1  model.dat/01f4/a name with spaces\n  \
         shortened  1  File17.space.entities\n"
    );
    let all = parse_named(&text).unwrap();
    let file = &all[&hash];
    assert!(file.in_part);
    assert_eq!(file.differences.len(), 3);
    assert_eq!(
        file.differences[1].path,
        "model.dat/01f4/a name with spaces"
    );

    let diff = |path: &str, source: Option<LeafValue>, written: Option<LeafValue>| Difference {
        path: path.to_string(),
        owner: None,
        source,
        written,
        class: Class::Loss,
    };
    let one = || Some(LeafValue::Int(1));
    let list = |written: LeafValue| {
        diff(
            "File17.space.entities",
            Some(ids(&[1, 2, 3])),
            Some(written),
        )
    };
    let named = || {
        vec![
            diff("watermarks/a.png", one(), None),
            diff("watermarks/b.png", one(), None),
            diff("model.dat/01f4/a name with spaces", None, one()),
            list(ids(&[1, 3])),
        ]
    };
    let left = |in_part: bool, mut d: Vec<Difference>| {
        let stale = excuse_named(file, in_part, &mut d).len();
        (losses(&d).len(), stale)
    };
    assert_eq!(left(true, named()), (0, 0));
    assert_eq!(left(false, named()), (0, 1), "no longer read in part");

    let and = |d: Difference| named().into_iter().chain([d]).collect::<Vec<_>>();
    let third = diff("watermarks/c.png", one(), None);
    assert_eq!(left(true, and(third)), (3, 1), "more than its number");
    let changed = diff("watermarks/a.png", one(), Some(LeafValue::Int(2)));
    assert_eq!(left(true, and(changed)), (1, 0), "another kind");
    let other = diff("model.dat/01f4/0063", None, one());
    assert_eq!(left(true, and(other)), (1, 0), "another path");

    // Each path in turn no longer differs.
    for i in 0..named().len() {
        let mut d = named();
        d.remove(i);
        assert_eq!(left(true, d), (0, 1), "without {i}");
    }
    // The list of ids loses more than the number states.
    let mut d = named();
    d[3] = list(ids(&[1]));
    assert_eq!(left(true, d), (1, 1), "two ids are gone");
    let two = "shortened  2  File17.space.entities";
    let two = parse_named(&text.replace("shortened  1  File17.space.entities", two)).unwrap();
    for (written, want) in [
        (ids(&[1]), (0, 0)),
        (ids(&[1, 3]), (0, 1)),
        (ids(&[]), (1, 1)),
    ] {
        let mut d = named();
        d[3] = list(written.clone());
        let stale = excuse_named(&two[&hash], true, &mut d).len();
        assert_eq!((losses(&d).len(), stale), want, "{written:?}");
    }
    for written in [ids(&[3, 1]), ids(&[1, 4])] {
        let mut d = named();
        d[3] = list(written.clone());
        assert_eq!(left(true, d), (1, 1), "{written:?}");
    }

    for bad in [
        "  removed 1 x\n".to_string(),
        format!("{hash}  whole\n"),
        format!("{hash}  partly\n  removed 1 x\n"),
        "abc  whole\n  removed 1 x\n".to_string(),
        format!("{hash}  whole\n  lost 1 x\n"),
        format!("{hash}  whole\n  removed 0 x\n"),
        format!("{hash}  whole\n  removed x\n"),
        format!("{hash}  whole\n  removed 1 x\n{hash}  whole\n  removed 1 x\n"),
    ] {
        assert!(parse_named(&bad).is_err(), "{bad}");
    }
}

/// A `*` of a named difference stands for one name of an entry path, never
/// for a tree of them. In a record path of `model.dat` it may cross records.
#[test]
fn a_named_differences_star_does_not_cross_a_slash() {
    let covered = |pattern: &str, path: &str| {
        let text = format!("{}  whole\n  removed 1 {pattern}\n", "ab".repeat(32));
        let file = parse_named(&text).unwrap().into_values().next().unwrap();
        let mut diffs = vec![Difference {
            path: path.to_string(),
            owner: None,
            source: Some(LeafValue::Int(1)),
            written: None,
            class: Class::Loss,
        }];
        excuse_named(&file, false, &mut diffs).is_empty()
    };
    assert!(covered("materials/*/*", "materials/a/b.png"));
    assert!(covered("watermarks/*", "watermarks/a b.png"));
    assert!(covered("styles/*/style.xml/a@b", "styles/s/style.xml/a@b"));
    assert!(!covered("watermarks/*", "watermarks/a/b.png"));
    assert!(!covered("materials/*/*", "materials/a/b.xml/c@d"));
    assert!(!covered("materials/*/*", "materials/a/b/c.png"));
    assert!(!covered("styles/*/style.xml", "styles/a/b/style.xml"));
    assert!(covered("model.dat/*/38a4", "model.dat/01f4/36b5/38a4"));
}

/// The two committed lists agree: a file whose differences are named has a
/// line that lets it be compared, and a `named` line has differences.
#[test]
fn the_named_differences_and_the_exceptions_list_the_same_files() {
    use directory::Outcome;
    let exceptions = directory::parse_exceptions(include_str!("census_exceptions.txt")).unwrap();
    for (hash, file) in named_files() {
        let outcome = exceptions.get(hash).map(|e| e.outcome);
        assert!(
            outcome == Some(Outcome::Named) || (outcome == Some(Outcome::InPart) && file.in_part),
            "{hash}: {outcome:?}"
        );
    }
    for (hash, _) in (exceptions.iter()).filter(|(_, e)| e.outcome == Outcome::Named) {
        assert!(named_files().contains_key(hash), "{hash}");
    }
}

// ------------------------------------------------------ D15: order entries

#[test]
fn a_dictionary_list_in_another_order_is_no_loss_but_another_member_is() {
    let source = edited_box(|m| {
        let f = four_faces(m)[0];
        m.set_attributes(
            OwnerId::Face(f),
            vec![dictionary("a", 1), dictionary("b", 2)],
        )
        .unwrap();
    });
    let at = find(
        &source,
        "AttrContainer.dictionaries",
        |v| matches!(v, LeafValue::Ids(v) if v.len() == 2),
    );
    let LeafValue::Ids(v) = source[at].value.clone() else {
        unreachable!()
    };
    let (a, b) = (v[0], v[1]);
    let list = |l: &[u32]| with(&source, at, ids(l));
    no_loss(&source, &list(&[b, a]), "reordered");
    no_loss(
        &list(&[a, b, a]),
        &list(&[a, a, b]),
        "reordered with a repeat",
    );
    some_loss(&list(&[a, a, b]), &list(&[a, b, b]), "another multiset");
    some_loss(&source, &list(&[b]), "a member left out");
    some_loss(&source, &list(&[a, FAKE]), "another member");
}

#[test]
fn the_order_of_fonts_styles_and_definitions_carries_no_content() {
    let l = read_leaves(&corpus_bytes("2017/house.skp"));
    for path in ["File17.fonts", "File17.styles", "File17.space.definitions"] {
        let at = find(&l, path, |_| true);
        let mut v = ids_of(&l, path);
        if v.len() < 2 {
            v.push(FAKE);
        }
        let source = with(&l, at, ids(&v));
        let mut reversed = v.clone();
        reversed.reverse();
        no_loss(&source, &with(&l, at, ids(&reversed)), path);
        some_loss(&source, &with(&l, at, ids(&v[1..])), path);
    }
}

#[test]
fn the_order_of_another_list_still_carries_content() {
    let l = read_leaves(&corpus_bytes("2017/house.skp"));
    for path in [
        "File17.space.layers",
        "File17.space.entities",
        "File17.space.materials",
    ] {
        let at = find(&l, path, |_| true);
        let mut v = ids_of(&l, path);
        v.reverse();
        some_loss(&l, &with(&l, at, ids(&v)), path);
    }
}

/// Edit the record list that holds the option sets (`0x61a8 > 0x61a9`) of
/// `2026/box.skp`, and give its leaves.
fn option_sets(edit: impl FnOnce(&mut Vec<Record>)) -> Vec<Leaf> {
    fn holder(r: &mut Record) -> Option<&mut Vec<Record>> {
        let tag = r.tag;
        match &mut r.body {
            Body::Leaf(_) => None,
            Body::Kids(k) => {
                if tag == 0x61A9 {
                    Some(k)
                } else {
                    k.iter_mut().find_map(holder)
                }
            }
        }
    }
    let mut doc = ArchiveDocument::open(&corpus_bytes("2026/box.skp")).unwrap();
    let mut tree = doc.tree().unwrap();
    edit(holder(&mut tree).expect("the option sets"));
    doc.set_tree(&tree);
    read_leaves(&doc.write().unwrap())
}

fn set_name(set: &Record) -> String {
    match set.get(0x61AB).map(|r| &r.body) {
        Some(Body::Leaf(b)) => String::from_utf8_lossy(b).into_owned(),
        _ => panic!("a set has a name"),
    }
}

fn position(sets: &[Record], name: &str) -> usize {
    sets.iter()
        .position(|s| set_name(s) == name)
        .unwrap_or_else(|| panic!("no set {name}"))
}

/// A copy of the empty `NamedOptions` named `name`.
fn empty_set(sets: &[Record], name: &str) -> Record {
    let mut set = sets[position(sets, "NamedOptions")].clone();
    let Body::Kids(k) = &mut set.body else {
        panic!("a set has records")
    };
    for r in k {
        if r.tag == 0x61AB {
            r.body = Body::Leaf(name.as_bytes().to_vec());
        }
    }
    set
}

#[test]
fn archive_option_sets_in_another_order_are_no_loss() {
    let source = option_sets(|_| {});
    no_loss(&source, &option_sets(|s| s.reverse()), "reversed");
    let removed = option_sets(|s| {
        let at = position(s, "SlideshowOptions");
        s.remove(at);
    });
    some_loss(&source, &removed, "a set left out");
}

#[test]
fn an_empty_print_options_set_added_or_removed_is_no_loss() {
    let without_it = option_sets(|_| {});
    let with_it = option_sets(|s| {
        let set = empty_set(s, "PrintOptions");
        s.insert(1, set);
    });
    no_loss(&without_it, &with_it, "added");
    no_loss(&with_it, &without_it, "removed");
    let other = option_sets(|s| {
        let set = empty_set(s, "OtherOptions");
        s.insert(1, set);
    });
    some_loss(&other, &without_it, "an empty set of another name");
    let named = option_sets(|s| {
        let at = position(s, "NamedOptions");
        s.remove(at);
    });
    some_loss(&without_it, &named, "the empty NamedOptions");
    let full = option_sets(|s| {
        let mut set = s[position(s, "SlideshowOptions")].clone();
        let Body::Kids(k) = &mut set.body else {
            panic!("records")
        };
        for r in k {
            if r.tag == 0x61AB {
                r.body = Body::Leaf(b"PrintOptions".to_vec());
            }
        }
        s.insert(1, set);
    });
    some_loss(&full, &without_it, "a PrintOptions with entries");
}

// --------------------------------------------------- D15: spelling entries

#[test]
fn a_null_layer_and_the_first_layer_of_the_list_are_one() {
    let l = read_leaves(&corpus_bytes("2017/house.skp"));
    let layers = ids_of(&l, "File17.space.layers");
    assert!(layers.len() >= 2, "premise");
    let own = ids_of(&l, "Def17.space.layers");
    assert!(
        !layers.contains(&own[0]),
        "premise: a definition's own copy"
    );
    for path in [
        "Edge17.drawbase.layer",
        "Face17.drawbase.layer",
        "Instance17.drawbase.layer",
    ] {
        let at = find(&l, path, |v| *v == ids(&[0]));
        let first = with(&l, at, ids(&[layers[0]]));
        no_loss(&first, &l, path);
        no_loss(&l, &first, path);
        some_loss(&with(&l, at, ids(&[layers[1]])), &l, "the second layer");
        some_loss(&with(&l, at, ids(&[own[0]])), &l, "a definition's copy");
    }
    let materials = ids_of(&l, "File17.space.materials");
    let at = find(&l, "Face17.drawbase.material", |v| *v == ids(&[0]));
    some_loss(
        &with(&l, at, ids(&[materials[0]])),
        &l,
        "a material is not a layer",
    );
}

/// An attribute container with `dictionaries`, held by the first face.
fn container(l: &[Leaf], dictionaries: &[u32]) -> Vec<Leaf> {
    let at = find(l, "Face17.pre.attrs", |v| *v == ids(&[0]));
    let mut out = with(l, at, ids(&[FAKE]));
    let own = Some(FAKE);
    out.push(leaf("AttrContainer.pre.attrs", own, ids(&[0])));
    out.push(leaf("AttrContainer.pre.pid", own, ids(&[0])));
    out.push(leaf("AttrContainer.dictionaries", own, ids(dictionaries)));
    out
}

#[test]
fn an_empty_attribute_container_and_no_container_are_one() {
    let l = read_leaves(&corpus_bytes(STREAM));
    let empty = container(&l, &[]);
    no_loss(&empty, &l, "container removed");
    no_loss(&l, &empty, "container added");
    let d = FAKE + 1;
    let mut full = container(&l, &[d]);
    full.push(leaf("AttrNamed.name", Some(d), LeafValue::Str("x".into())));
    some_loss(&full, &l, "a container with a dictionary");
}

#[test]
fn a_full_circle_may_end_at_zero_or_two_pi() {
    let l = read_leaves(&corpus_bytes("2017/circle.skp"));
    let start = find(&l, "ArcCurve17.params[9]", |v| *v == LeafValue::Float(0.0));
    let end = find(&l, "ArcCurve17.params[10]", |v| *v == LeafValue::Float(0.0));
    let tau = std::f64::consts::TAU;
    let float = LeafValue::Float;
    let turned = with(&l, end, float(tau));
    no_loss(&l, &turned, "0 to 2 pi");
    no_loss(&turned, &l, "2 pi to 0");
    some_loss(
        &l,
        &with(&l, end, float(std::f64::consts::PI)),
        "a half turn",
    );
    let shifted = with(&l, start, float(0.5));
    some_loss(
        &with(&shifted, end, float(0.5)),
        &with(&shifted, end, float(0.5 + tau)),
        "a start other than 0",
    );
    some_loss(&l, &with(&l, start, float(tau)), "the start itself");

    let radial = |end: f64| {
        let mut r = read_leaves(&corpus_bytes("2017/annotation-order.skp"));
        let owner = r[find(&r, "RadialDimension17.arc?", |_| true)].owner;
        r.push(leaf("RadialDimension17.arc[9]", owner, float(0.0)));
        r.push(leaf("RadialDimension17.arc[10]", owner, float(end)));
        r
    };
    no_loss(&radial(0.0), &radial(tau), "a radial dimension's arc");
}

#[test]
fn a_watermark_list_of_the_model_marker_alone_is_an_empty_list() {
    const PTR: &str = "Style17.items[5001].ptr";
    let l = read_leaves(&corpus_bytes(STREAM));
    let owner = l[find(&l, "Style17.items[5001].strokes?", |_| true)].owner;
    let mut marker = l.clone();
    marker.push(leaf(PTR, owner, ids(&[0])));
    no_loss(&marker, &l, "marker written empty");
    no_loss(&l, &marker, "empty written with the marker");

    let l = read_leaves(&corpus_bytes(
        "pairs/make2017-older/style-wm-pos-9-2013.skp",
    ));
    let null = find(&l, PTR, |v| *v == ids(&[0]));
    let mark = find(&l, PTR, |v| *v != ids(&[0]));
    let neither: Vec<_> = l
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != null && *i != mark)
        .map(|(_, x)| x.clone())
        .collect();
    some_loss(&l, &neither, "a list with a watermark, written empty");
    some_loss(&l, &without(&l, null), "the marker beside a watermark");
}

// --------------------------------------------------- D15: identity entries

#[test]
fn the_header_values_of_the_writing_build_are_identity() {
    // A file that declares classes; `2017/box.skp` declares none.
    let l = read_leaves(&corpus_bytes("2018/box.skp"));
    let changed = |path: &str| {
        let at = find(&l, path, |_| true);
        let value = match &l[at].value {
            LeafValue::Int(i) => LeafValue::Int(i + 1),
            LeafValue::Str(s) => LeafValue::Str(format!("{s}x")),
            other => panic!("{path}: {other:?}"),
        };
        with(&l, at, value)
    };
    for path in ["File17.version", "File17.root[2]", "File17.options_version"] {
        no_loss(&l, &changed(path), path);
    }
    for prefix in ["File17.declared[", "CVersionMap.entries["] {
        let at = l
            .iter()
            .position(|x| x.path.starts_with(prefix))
            .unwrap_or_else(|| panic!("no {prefix}"));
        no_loss(&l, &changed(&l[at].path), prefix);
        no_loss(&l, &without(&l, at), "removed");
        no_loss(&without(&l, at), &l, "added");
    }
    for path in [
        "File17.root[0]",
        "File17.root[1]",
        "File17.eight_bit",
        "Style17.guid",
    ] {
        some_loss(&l, &changed(path), path);
    }
}

/// A line style with id 0 is given a fresh one; `pid2` follows it.
#[test]
fn a_line_style_id_of_zero_replaced_is_identity() {
    let written = read_leaves(&corpus_bytes("2019/annotation-defaults.skp"));
    let at = find(&written, "LineStyle17.pre.pid", |_| true);
    let real = written[at].owner.expect("an owner");
    // The source held no id: the owner is a stand-in, named by the list too.
    let mut source = renumber(&written, real, FAKE);
    for x in &mut source {
        if x.owner == Some(FAKE)
            && matches!(x.path.as_str(), "LineStyle17.pre.pid" | "LineStyle17.pid2")
        {
            x.value = ids(&[0]);
        }
    }
    no_loss(&source, &written, "id 0 replaced");

    let pid2 = find(&written, "LineStyle17.pid2", |v| *v == ids(&[real]));
    some_loss(
        &written,
        &with(&written, pid2, ids(&[FAKE])),
        "a second id that was not 0",
    );
    let name = find(&written, "LineStyle17.name", |_| true);
    some_loss(
        &source,
        &with(&written, name, LeafValue::Str("Other".into())),
        "the name beside the id",
    );
}

#[test]
fn a_definition_thumbnail_entry_that_is_changed_or_lost_is_a_loss() {
    const THUMB: &str = "thumbnails/Chris.png";
    let bytes = corpus_bytes("2027/attr-nested.skp");
    let source = read_leaves(&bytes);
    let mut doc = ArchiveDocument::open(&bytes).unwrap();
    let mut png = doc.entry(THUMB).expect("premise").to_vec();
    *png.last_mut().unwrap() ^= 1;
    doc.set_entry(THUMB, png);
    some_loss(&source, &read_leaves(&doc.write().unwrap()), "changed");
    assert!(doc.remove_entry(THUMB));
    let removed = read_leaves(&doc.write().unwrap());
    some_loss(&source, &removed, "removed");
    no_loss(&removed, &source, "added");
}

/// Meta values are identity only for a build with no row and no confirmed
/// save: a file with its own row keeps its values.
#[test]
fn the_meta_values_of_a_build_with_a_row_are_content() {
    let bytes = corpus_bytes("2026/box.skp");
    let m = Model::parse(&bytes).unwrap();
    assert!(Build::of_model(&m).is_some(), "premise");
    let l = read_leaves(&bytes);
    for tag in ["0070", "0074", "0077", "0079"] {
        let path = format!("meta/meta.dat/0064/{tag}");
        let at = find(&l, &path, |_| true);
        let LeafValue::Int(v) = l[at].value else {
            panic!("{path}: an integer")
        };
        some_loss(&l, &with(&l, at, LeafValue::Int(v + 1)), &path);
    }
}

// --------------------------------------------------- D15: rounding entries

#[test]
fn a_value_that_does_not_convert_is_not_rounded() {
    for path in [
        "GuideLine17.params[3]",
        "Face17.plane[3]",
        "Vertex17.point[0]",
    ] {
        let x = INCH;
        let got = class_of(path, LeafValue::Float(x), ulps_from(x, 1), &[]);
        assert_eq!(got, Class::Loss, "{path}");
    }
}

// ------------------------------------- D7, D12: the order of placements

/// Two placements no other holds, told apart by `n`.
fn placements(n: f64) -> [FaceTexture; 2] {
    [1.0, 2.0].map(|k| {
        let mut t = FaceTexture::identity();
        t.front[6] = n + k;
        t
    })
}

/// `2017/box.skp` with two dictionaries and two placements on the first
/// face, and two placements on the first edge.
fn placed_box(swap_face: bool, swap_edge: bool) -> Vec<Leaf> {
    edited_box(|m| {
        let face = four_faces(m)[0];
        m.set_attributes(
            OwnerId::Face(face),
            vec![dictionary("a", 1), dictionary("b", 2)],
        )
        .unwrap();
        let mut t = placements(10.0).to_vec();
        if swap_face {
            t.reverse();
        }
        m.face_mut(face).unwrap().set_textures(t).unwrap();
        let edge = m.edges(Entities::Root).next().expect("an edge");
        let mut t = placements(20.0).to_vec();
        if swap_edge {
            t.reverse();
        }
        m.edge_mut(edge).unwrap().set_textures(t).unwrap();
    })
}

/// The owners of the placements [`placed_box`] sets; the box holds others.
fn placed(l: &[Leaf]) -> std::collections::BTreeSet<u32> {
    l.iter()
        .filter(|l| {
            l.path == "Ftc17.k[6]"
                && matches!(l.value, LeafValue::Float(x) if [11.0, 12.0, 21.0, 22.0].contains(&x))
        })
        .filter_map(|l| l.owner)
        .collect()
}

/// The placements of one holder keep their order (D5, D7): a writer that
/// swaps two of them has changed the file.
#[test]
fn swapped_placements_of_one_holder_are_a_loss() {
    let source = placed_box(false, false);
    assert_eq!(placed(&source).len(), 4, "premise: two placements on each");
    no_loss(&source, &placed_box(false, false), "the same order");
    some_loss(&source, &placed_box(true, false), "a face's placements");
    some_loss(&source, &placed_box(false, true), "an edge's placements");
}

/// Where a placement sits among the dictionaries is not kept (D7): only the
/// order of the placements among themselves is content.
#[test]
fn dictionaries_stay_free_to_move_about_the_placements() {
    let source = placed_box(false, false);
    let placed = placed(&source);
    let at = find(
        &source,
        "AttrContainer.dictionaries",
        |v| matches!(v, LeafValue::Ids(v) if v.len() == 4),
    );
    let LeafValue::Ids(list) = source[at].value.clone() else {
        unreachable!()
    };
    let (p, mut d): (Vec<u32>, Vec<u32>) = list.iter().partition(|i| placed.contains(i));
    assert_eq!((p.len(), d.len()), (2, 2), "premise");
    d.reverse();
    for order in [
        [p[0], p[1], d[0], d[1]],
        [d[0], p[0], d[1], p[1]],
        [d[0], d[1], p[0], p[1]],
    ] {
        no_loss(
            &source,
            &with(&source, at, ids(&order)),
            "dictionaries moved",
        );
    }
    some_loss(
        &source,
        &with(&source, at, ids(&[d[0], p[1], d[1], p[0]])),
        "the placements exchanged in the list",
    );
}

// -------------------------------------------------------- the save history

const HISTORY: &str = "meta/meta.dat/0064/0078/00c8/00c9/00ca/";

/// The leaves of one save-history entry.
fn entry(app: &str, time: i128, build: i128) -> Vec<Leaf> {
    [
        ("00cb", LeafValue::Str(app.into())),
        ("00cc", LeafValue::Int(time)),
        ("00cd", LeafValue::Int(build)),
    ]
    .map(|(tag, value)| leaf(&format!("{HISTORY}{tag}"), None, value))
    .into()
}

/// The application a write of [`ARCHIVE`] at its own row names in the
/// history. The census is given whole files, the history replaced, so the
/// label that tells the writing application is among the leaves.
const WRITER: &str = "SketchUp Web";

/// [`ARCHIVE`]'s leaves with `history` as its save history.
fn saved(history: &[Vec<Leaf>]) -> Vec<Leaf> {
    let mut l = read_leaves(&corpus_bytes(ARCHIVE));
    let apps = format!("{HISTORY}00cb");
    let last = l.iter().rfind(|l| l.path == apps).expect("a history");
    assert_eq!(last.value, LeafValue::Str(WRITER.into()), "premise");
    let at = find(&l, &apps, |_| true);
    l.retain(|l| !l.path.starts_with(HISTORY));
    l.splice(at..at, history.concat());
    l
}

/// Three entries of a source whose last names another application than the
/// writer, and the one the write then appends.
fn entries() -> [Vec<Leaf>; 4] {
    [
        entry("Pre SU 2021", 100, 7),
        entry(WRITER, 200, 8),
        entry("Another application", 300, 9),
        entry(WRITER, i128::from(census::CLOCK), 10),
    ]
}

/// Three entries of a source whose last names the writer, and that last one
/// with the time of the write.
fn own_entries() -> [Vec<Leaf>; 4] {
    [
        entry("Pre SU 2021", 100, 7),
        entry("Another application", 200, 8),
        entry(WRITER, 300, 9),
        entry(WRITER, i128::from(census::CLOCK), 9),
    ]
}

fn changed(value: &LeafValue) -> LeafValue {
    match value {
        LeafValue::Str(s) => LeafValue::Str(format!("{s} changed")),
        LeafValue::Int(v) => LeafValue::Int(v + 1),
        other => panic!("{other:?}"),
    }
}

/// Each leaf of `source`'s history, changed in turn in `written`, is a loss.
#[track_caller]
fn each_change_is_a_loss(source: &[Leaf], written: &[Leaf], but: &[usize], what: &str) {
    let places = |l: &[Leaf]| -> Vec<usize> {
        (0..l.len())
            .filter(|&i| l[i].path.starts_with(HISTORY))
            .collect()
    };
    for (n, (&s, &w)) in places(source).iter().zip(&places(written)).enumerate() {
        if !but.contains(&n) {
            let value = changed(&source[s].value);
            let what = format!("{what}: history leaf {n}, {}", source[s].path);
            some_loss(source, &with(written, w, value), &what);
        }
    }
}

#[test]
fn an_appended_history_entry_is_no_loss() {
    let [a, b, c, new] = entries();
    no_loss(
        &saved(&[a.clone(), b.clone(), c.clone()]),
        &saved(&[a, b, c, new]),
        "one entry appended",
    );
}

#[test]
fn the_new_time_of_the_writers_own_last_entry_is_no_loss() {
    let [a, b, c, updated] = own_entries();
    no_loss(
        &saved(&[a.clone(), b.clone(), c]),
        &saved(&[a, b, updated]),
        "the last entry's time",
    );
}

#[test]
fn a_changed_older_history_entry_is_a_loss() {
    let [a, b, c, new] = entries();
    let source = saved(&[a.clone(), b.clone(), c.clone()]);
    each_change_is_a_loss(&source, &saved(&[a, b, c, new]), &[], "appended");
}

/// Leaf 7 is the last entry's time.
#[test]
fn another_field_of_an_updated_last_entry_is_a_loss() {
    let [a, b, c, updated] = own_entries();
    let source = saved(&[a.clone(), b.clone(), c]);
    each_change_is_a_loss(&source, &saved(&[a, b, updated]), &[7], "updated");
}

#[test]
fn an_entry_appended_after_the_writers_own_is_a_loss() {
    let [a, b, c, updated] = own_entries();
    let source = saved(&[a.clone(), b.clone(), c.clone()]);
    some_loss(&source, &saved(&[a, b, c, updated]), "wrongly appended");
}

/// The source's last entry names another application, so the write is to
/// append and not to update it.
#[test]
fn a_history_time_changed_with_nothing_appended_is_a_loss() {
    let [a, b, c, _] = entries();
    let source = saved(&[a, b, c]);
    let at = source
        .iter()
        .rposition(|l| l.path == format!("{HISTORY}00cc"))
        .expect("a time");
    let written = with(&source, at, LeafValue::Int(i128::from(census::CLOCK)));
    some_loss(&source, &written, "wrongly updated");
}

#[test]
fn a_removed_history_entry_is_a_loss() {
    let [a, b, c, new] = entries();
    let source = saved(&[a.clone(), b.clone(), c.clone()]);
    for (kept, what) in [
        ([b.clone(), c.clone()], "the first"),
        ([a.clone(), c.clone()], "the middle"),
        ([a.clone(), b.clone()], "the last"),
    ] {
        some_loss(&source, &saved(&kept), what);
        let [x, y] = kept;
        some_loss(&source, &saved(&[x, y, new.clone()]), what);
    }
}

#[test]
fn a_reordered_history_is_a_loss() {
    let [a, b, c, new] = entries();
    let source = saved(&[a.clone(), b.clone(), c.clone()]);
    some_loss(&source, &saved(&[b, a, c, new]), "two entries swapped");
}

#[test]
fn two_appended_history_entries_are_a_loss() {
    let [a, b, c, new] = entries();
    let source = saved(&[a.clone(), b.clone(), c.clone()]);
    let written = saved(&[a, b, c, new.clone(), new]);
    some_loss(&source, &written, "two entries appended");
}

#[test]
fn a_field_the_write_does_not_set_in_the_appended_entry_is_a_loss() {
    let [a, b, c, mut new] = entries();
    let source = saved(&[a.clone(), b.clone(), c.clone()]);
    new.push(leaf(&format!("{HISTORY}00ce"), None, LeafValue::Int(1)));
    some_loss(&source, &saved(&[a, b, c, new]), "an unknown field");
}

/// A source whose label names no row, and its write at [`ARCHIVE`]'s row
/// with each carried number as that row gives it.
fn another_row() -> (Vec<Leaf>, Vec<Leaf>) {
    let number = |app: &str, n: u64| i128::from(census::evidence::web(app, Some(n)));
    let source = saved(&[
        entry("Pre SU 2021", 100, 0x1122_3344_5566_7788),
        entry("Another application", 200, 0x99),
    ]);
    let at = find(&source, "header/version", |_| true);
    let source = with(&source, at, LeafValue::Str("{25.0.000}".into()));
    let written = saved(&[
        entry(
            "Pre SU 2021",
            100,
            number("Pre SU 2021", 0x1122_3344_5566_7788),
        ),
        entry(
            "Another application",
            200,
            number("Another application", 0x99),
        ),
        entry(WRITER, i128::from(census::CLOCK), 10),
    ]);
    (source, written)
}

/// The label of `corpus/2027/rev-ver-25.skp` is edited and names no row, so
/// its earlier entry takes the number of the row the file is written at.
#[test]
fn a_number_rewritten_for_another_row_is_no_loss() {
    let file = "2027/rev-ver-25.skp";
    let c = census(&corpus_bytes(file), false, file).unwrap_or_else(|_| panic!("{file}"));
    let lost = losses(&c.diffs);
    assert!(
        lost.is_empty(),
        "{:?}",
        lost.iter().map(|d| &d.path).collect::<Vec<_>>()
    );
    let (source, written) = another_row();
    no_loss(&source, &written, "the row's numbers");
}

#[test]
fn a_changed_low_byte_at_another_row_is_a_loss() {
    let (source, written) = another_row();
    let at = find(&written, &format!("{HISTORY}00cd"), |_| true);
    let LeafValue::Int(v) = written[at].value else {
        panic!("a number");
    };
    some_loss(
        &source,
        &with(&written, at, LeafValue::Int(v ^ 1)),
        "low byte",
    );
}

/// At the file's own row the number the row would give is no excuse.
#[test]
fn a_number_rewritten_at_the_files_own_row_is_a_loss() {
    let history = |n: i128| saved(&[entry("Pre SU 2021", 100, n), entry(WRITER, 200, 8)]);
    let row = census::evidence::web("Pre SU 2021", Some(7));
    let written = saved(&[
        entry("Pre SU 2021", 100, i128::from(row)),
        entry(WRITER, i128::from(census::CLOCK), 8),
    ]);
    some_loss(&history(7), &written, "own row");
}

// ------------------------------------------------------------ f64 by bits

#[test]
fn floats_are_compared_by_their_bits() {
    let nan = |payload: u64| LeafValue::Float(f64::from_bits(0x7ff8_0000_0000_0000 | payload));
    for path in [
        "ArcCurve17.params[9]",
        "ArcCurve17.params[10]",
        "RadialDimension17.arc[10]",
    ] {
        let class = |a: LeafValue, b: LeafValue| {
            compare(&one_leaf(path, a), &one_leaf(path, b), &IdMap::new(), &[])
                .into_iter()
                .map(|d| d.class)
                .collect::<Vec<_>>()
        };
        let (zero, minus) = (LeafValue::Float(0.0), LeafValue::Float(-0.0));
        assert_eq!(class(minus.clone(), zero.clone()), [Class::Loss], "{path}");
        assert_eq!(class(zero, minus), [Class::Loss], "{path}");
        assert_eq!(class(nan(1), nan(2)), [Class::Loss], "{path}");
        assert_eq!(class(nan(1), nan(1)), [], "{path}");
    }
}

/// An end of 2π and one equal to the start are one full circle; 0.0 is not
/// equal to a start of -0.0 by its bits.
#[test]
fn a_full_circle_end_is_equal_to_its_start_by_bits() {
    let circle = |end: f64| {
        [
            leaf("ArcCurve17.params[9]", Some(1), LeafValue::Float(-0.0)),
            leaf("ArcCurve17.params[10]", Some(1), LeafValue::Float(end)),
        ]
    };
    some_loss(
        &circle(std::f64::consts::TAU),
        &circle(0.0),
        "an end of 0.0 at a start of -0.0",
    );
}

/// From release 2019 a byte is inserted at +7 of the display block (§14.5).
#[test]
fn a_display_block_leaf_of_2019_names_the_right_byte() {
    let width = |file| {
        let l = read_leaves(&corpus_bytes(file));
        l[find(&l, "File17.rendering.profiles_width", |_| true)]
            .value
            .clone()
    };
    assert_eq!(width("2019/box.skp"), width("2017/box.skp"));
}

/// Every definition's own layer has the name of the default one and no
/// persistent id: its stand-in is told by the definition that holds it, not
/// by the order the two are written in.
#[test]
fn the_stand_in_of_a_definitions_layer_does_not_follow_the_order_of_definitions() {
    let m = common::model("2017/box-component.skp");
    assert_eq!(m.definitions.len(), 2);
    let mut other = m.clone();
    other.definitions.swap(0, 1);
    for link in &mut other.definition_links {
        link.1 = 1 - link.1;
    }
    let layers = |m: &Model| {
        let (bytes, ..) = m
            .to_stream_with_ids(Release::R2017, WriteEnv::new(CLOCK, 0))
            .expect("written");
        let all = leaves(&bytes).expect("leaves");
        (all.iter())
            .filter(|l| l.path == "Def17.name")
            .map(|name| {
                let held = (all.iter())
                    .find(|l| l.path == "Def17.space.layers" && l.owner == name.owner)
                    .expect("its layers");
                (format!("{:?}", name.value), held.value.clone())
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    assert_eq!(layers(&m).len(), 2);
    assert_eq!(layers(&m), layers(&other));
}

/// Two dictionary containers, each with its holder and its dictionary. The
/// stand-in of an object without an id is a hash in a small range, so one in
/// the written file can equal that of another object of the source.
#[test]
fn a_stand_in_two_files_share_does_not_make_two_objects_one() {
    let (one, two) = (SYNTHETIC + 1, SYNTHETIC + 2);
    let (d_one, d_two) = (SYNTHETIC + 0x10_0001, SYNTHETIC + 0x10_0002);
    let one_id = |v: u32| ids(&[v]);
    let name = |s: &str| LeafValue::Str(s.to_string());
    let file = |of_face: u32, of_layer: u32| {
        vec![
            leaf("Layer17.pre.attrs", Some(7), one_id(of_layer)),
            leaf("AttrContainer.dictionaries", Some(of_layer), one_id(d_one)),
            leaf("AttrNamed.name", Some(d_one), name("layer")),
            leaf("Face17.pre.attrs", Some(9), one_id(of_face)),
            leaf("AttrContainer.dictionaries", Some(of_face), one_id(d_two)),
            leaf("AttrNamed.name", Some(d_two), name("face")),
        ]
    };
    let same = compare(&file(two, one), &file(two, one), &IdMap::new(), &[]);
    assert!(same.is_empty(), "{same:#?}");
    let crossed = compare(&file(two, one), &file(one, two), &IdMap::new(), &[]);
    assert!(crossed.is_empty(), "{crossed:#?}");
}
