//! The census comparison on files with known changes: it must report each
//! change to content as a loss, and nothing else.

mod common;

#[path = "common/census.rs"]
mod census;

use std::collections::BTreeMap;

use census::*;
use common::corpus_bytes;
use skpwright::unstable::census::{leaves, occurrences, IdMap, Leaf, LeafValue, LOCAL};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Body, Build, Record, StreamDocument};
use skpwright::{NoteKind, Release, WriteEnv};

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

#[test]
fn a_thumbnail_is_compared_by_presence() {
    const THUMB: &str = "meta/model_thumbnail.png";
    let bytes = corpus_bytes(ARCHIVE);
    let source = read_leaves(&bytes);

    let mut doc = ArchiveDocument::open(&bytes).unwrap();
    let mut png = doc.entry(THUMB).unwrap().to_vec();
    *png.last_mut().unwrap() ^= 1;
    doc.set_entry(THUMB, png);
    let changed = read_leaves(&doc.write().unwrap());
    let diffs = compare(&source, &changed, &IdMap::new(), &[]);
    assert!(losses(&diffs).is_empty(), "{diffs:#?}");

    assert!(doc.remove_entry(THUMB));
    let removed = read_leaves(&doc.write().unwrap());
    let diffs = compare(&source, &removed, &IdMap::new(), &[]);
    let lost = losses(&diffs);
    assert!(!lost.is_empty());
    assert!(lost.iter().all(|d| d.path.starts_with(THUMB)), "{lost:#?}");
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

#[test]
fn rounding_allows_eight_ulp_and_not_nine() {
    assert_eq!(ROUNDING.ulps, 8);
    let pattern = ROUNDING.paths.first().expect("ROUNDING lists a path");
    let path = pattern.replace('*', "x");
    let x = skpwright::unstable::INCH;
    for (steps, class) in [
        (8, Class::Rounding),
        (-8, Class::Rounding),
        (9, Class::Loss),
        (-9, Class::Loss),
    ] {
        let got = class_of(&path, LeafValue::Float(x), ulps_from(x, steps), &[]);
        assert_eq!(got, class, "{steps} ulp on {path}");
    }
}

#[test]
fn rounding_applies_to_its_paths_only() {
    let x = skpwright::unstable::INCH;
    let got = class_of("no/such/path", LeafValue::Float(x), ulps_from(x, 1), &[]);
    assert_eq!(got, Class::Loss);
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
    let env = WriteEnv::new(0, 0);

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
        .to_stream_with_ids(Release::R2017, WriteEnv::new(0, 0))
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
        .to_stream_with_ids(Release::R3, WriteEnv::new(0, 0))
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
