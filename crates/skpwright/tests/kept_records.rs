//! What follows a watermark record, an empty attribute set and a preview
//! kept from a file when the model is edited or written in another form, and
//! when they are not kept; and what a rewrite at the file's own release
//! changes of them.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use std::collections::BTreeMap;

use census::{Class, Difference};
use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Build, Record};
use skpwright::{Dictionary, Entities, Model, Note, NoteKind, OwnerId, Release};
use written::{all_below, doc, env, root};

// ------------------------------------------------ equal watermark records

/// Two watermark records of one name and image: the first style and the
/// current settings list the one, the second style the other.
const TWO_TIMES: &str = "2017/watermark-times.skp";
const TIMES: [u32; 2] = [1_798_356_376, 1_798_356_249];

fn find(bytes: &[u8], value: u32) -> usize {
    let wanted = value.to_le_bytes();
    let mut at = (0..bytes.len() - 3).filter(|&i| bytes[i..i + 4] == wanted);
    let first = at.next().expect("the value is stored");
    assert_eq!(at.next(), None, "once");
    first
}

/// The committed file with `pids`, each two bytes or none, on its records,
/// and both of the first one's time, so that the ids alone differ.
fn records_with(pids: [Option<u16>; 2]) -> RawModel {
    let mut bytes = corpus_bytes(TWO_TIMES);
    for (time, pid) in TIMES.into_iter().zip(pids) {
        let time = find(&bytes, time);
        let path = (0..time)
            .rev()
            .find(|&i| bytes[i..].starts_with(&[0xff, 0xfe, 0xff]))
            .expect("the path before the time");
        if let Some(pid) = pid {
            let [low, high] = pid.to_le_bytes();
            bytes.splice(path - 2..path - 1, [0b11, low, high]);
        }
    }
    let at = find(&bytes, TIMES[1]);
    bytes[at..at + 4].copy_from_slice(&TIMES[0].to_le_bytes());
    RawModel::parse(&bytes).expect("reads")
}

/// The ids of the watermark records of `m` written at `release`, sorted.
fn written_ids(m: &RawModel, release: Release) -> Vec<u32> {
    let (bytes, _, _) = m.to_stream_with_ids(release, env()).expect("written");
    let mut ids: Vec<u32> = (leaves(&bytes).expect("leaves").into_iter())
        .filter(|l| l.path == "Watermark17.pre.pid")
        .map(|l| match l.value {
            LeafValue::Ids(v) => v[0],
            other => panic!("an id: {other:?}"),
        })
        .collect();
    ids.sort_unstable();
    ids
}

#[test]
fn the_id_of_each_of_two_records_is_kept_as_stored() {
    for (stored, want) in [
        ([Some(0x7a01), Some(0x7a02)], [0x7a01, 0x7a02]),
        ([None, Some(0x7a02)], [0, 0x7a02]),
        ([Some(0x7a01), None], [0, 0x7a01]),
        ([Some(0x7a01), Some(0x7a01)], [0x7a01, 0x7a01]),
        ([None, None], [0, 0]),
    ] {
        let m = records_with(stored);
        assert_eq!(written_ids(&m, Release::R2017), want, "{stored:?}");
        assert_eq!(written_ids(&m, Release::R2020), want, "{stored:?}, 2020");
    }
}

#[test]
fn a_record_edited_in_one_list_becomes_two_and_one_keeps_the_id() {
    let mut m = records_with([Some(0x7a01), Some(0x7a02)]);
    m.watermarks[0].blend = 0.25;
    assert_eq!(written_ids(&m, Release::R2017), [0, 0x7a01, 0x7a02]);
}

#[test]
fn an_edited_record_keeps_its_id() {
    let mut m = records_with([Some(0x7a01), Some(0x7a02)]);
    m.styles[1].watermarks[0].blend = 0.25;
    assert_eq!(written_ids(&m, Release::R2017), [0x7a01, 0x7a02]);
}

#[test]
fn a_removed_list_leaves_the_other_record() {
    let mut m = Model::from_raw(records_with([Some(0x7a01), Some(0x7a02)]));
    let current = m.watermarks().next().expect("a watermark");
    m.remove_watermark(current).unwrap();
    assert_eq!(written_ids(m.as_raw(), Release::R2017), [0x7a01, 0x7a02]);
    let first = m.styles().next().expect("a style");
    m.style_mut(first)
        .unwrap()
        .set_watermarks(Vec::new())
        .unwrap();
    assert_eq!(written_ids(m.as_raw(), Release::R2017), [0x7a02]);
}

/// A list given the watermark of another list shares its record.
#[test]
fn a_watermark_put_in_another_list_is_one_record_with_its_equal() {
    let mut m = records_with([Some(0x7a01), Some(0x7a02)]);
    let mut third = m.styles[1].clone();
    third.name = "third".into();
    third.guid = "00112233445566778899aabbccddeeff".into();
    m.styles.push(third);
    assert_eq!(written_ids(&m, Release::R2017), [0x7a01, 0x7a02]);
}

// ------------------------------------ the losses of the watermark records

/// Every leaf of each watermark record, by the record's owner id.
fn watermark_records(bytes: &[u8]) -> BTreeMap<u32, BTreeMap<String, String>> {
    let mut out: BTreeMap<u32, BTreeMap<String, String>> = BTreeMap::new();
    for l in leaves(bytes).expect("leaves") {
        if let Some(field) = l.path.strip_prefix("Watermark17.") {
            let record = out.entry(l.owner.expect("an owner")).or_default();
            record.insert(field.to_string(), format!("{:?}", l.value));
        }
    }
    out
}

/// The losses the census finds on the watermark records and on what points
/// at them.
fn watermark_losses(bytes: &[u8], name: &str) -> Vec<Difference> {
    let census = census::census(bytes, false, name)
        .unwrap_or_else(|skip| panic!("{name}: not compared: {skip:?}"));
    (census.diffs.into_iter())
        .filter(|d| d.class == Class::Loss)
        .filter(|d| {
            d.path.starts_with("Watermark17.")
                || d.path.starts_with("Style17.items[")
                || d.path == "File17.watermarks"
        })
        .collect()
}

/// The committed file with the second record's time set to the first's: two
/// records of the same values, one in the first style and the current
/// settings, one in the second style.
fn two_equal_records() -> Vec<u8> {
    let mut bytes = corpus_bytes(TWO_TIMES);
    let at = find(&bytes, TIMES[1]);
    bytes[at..at + 4].copy_from_slice(&TIMES[0].to_le_bytes());
    bytes
}

#[test]
fn two_equal_watermark_records_stay_two() {
    let bytes = two_equal_records();
    let read = watermark_records(&bytes);
    let values: Vec<_> = read.values().collect();
    assert_eq!(values.len(), 2, "the source holds two records");
    assert_eq!(values[0], values[1], "of the same values");
    let lost = watermark_losses(&bytes, "two equal watermarks");
    assert!(lost.is_empty(), "{} lost: {:#?}", lost.len(), lost.first());
}

/// The persistent id each watermark record holds, sorted.
fn watermark_ids(bytes: &[u8]) -> Vec<u32> {
    let mut out: Vec<u32> = leaves(bytes)
        .expect("leaves")
        .into_iter()
        .filter(|l| l.path == "Watermark17.pre.pid")
        .map(|l| match l.value {
            LeafValue::Ids(v) => v[0],
            other => panic!("an id: {other:?}"),
        })
        .collect();
    out.sort_unstable();
    out
}

/// The committed file with a persistent id, a number of two bytes, on each
/// of its two records, which hold one name and one image.
fn two_ids(pids: [u16; 2]) -> Vec<u8> {
    let mut bytes = corpus_bytes(TWO_TIMES);
    for (time, pid) in TIMES.into_iter().zip(pids) {
        let time = find(&bytes, time);
        // The path before the time, its first bytes `ff fe ff` and a length;
        // before it a zero byte, and before that the mask of the id.
        let path = (0..time)
            .rev()
            .find(|&i| bytes[i..].starts_with(&[0xff, 0xfe, 0xff]))
            .expect("the path");
        let mask = path - 2;
        assert_eq!(bytes[mask - 2..path], [0; 4], "no attributes and no id");
        let [low, high] = pid.to_le_bytes();
        assert!(low != 0 && high != 0, "both bytes of the id are stored");
        bytes.splice(mask..=mask, [0b11, low, high]);
    }
    bytes
}

#[test]
fn watermarks_of_one_name_and_image_keep_their_own_ids() {
    let pids = [0x7a01, 0x7a02];
    let bytes = two_ids(pids);
    assert_eq!(
        watermark_ids(&bytes),
        pids.map(u32::from),
        "the source's ids"
    );
    let m = RawModel::parse(&bytes).expect("reads");
    let (again, _, _) = m
        .to_stream_with_ids(m.release().expect("a release"), env())
        .expect("written");
    assert_eq!(
        watermark_ids(&again),
        pids.map(u32::from),
        "the written ids"
    );
    let lost = watermark_losses(&bytes, "two ids");
    assert!(lost.is_empty(), "{} lost: {:#?}", lost.len(), lost.first());
}

/// The time and the persistent id of each watermark record, sorted.
fn ids_by_time(m: &RawModel) -> Vec<(i128, u32)> {
    let (bytes, _, _) = m
        .to_stream_with_ids(Release::R2017, env())
        .expect("written");
    let mut records: BTreeMap<u32, (i128, u32)> = BTreeMap::new();
    for l in leaves(&bytes).expect("leaves") {
        let record = |l: &skpwright::unstable::census::Leaf| l.owner.expect("an owner");
        match (l.path.as_str(), &l.value) {
            ("Watermark17.time", LeafValue::Int(v)) => {
                records.entry(record(&l)).or_default().0 = *v;
            }
            ("Watermark17.pre.pid", LeafValue::Ids(v)) => {
                records.entry(record(&l)).or_default().1 = v[0];
            }
            _ => {}
        }
    }
    let mut out: Vec<_> = records.into_values().collect();
    out.sort_unstable();
    out
}

const A: (i128, u32) = (TIMES[0] as i128, 0x7a01);
const B: (i128, u32) = (TIMES[1] as i128, 0x7a02);

/// The committed file with an id on each record, and its two watermarks: that
/// of the first style and the current settings, and that of the second style.
fn two_watermarks() -> (RawModel, skpwright::Watermark, skpwright::Watermark) {
    let m = RawModel::parse(&two_ids([0x7a01, 0x7a02])).expect("reads");
    let (a, b) = (m.watermarks[0].clone(), m.styles[1].watermarks[0].clone());
    assert_eq!(m.styles[0].watermarks, std::slice::from_ref(&a));
    assert_eq!([a.time, b.time], TIMES);
    (m, a, b)
}

#[test]
fn a_record_follows_its_watermark_into_another_list() {
    let (m, a, b) = two_watermarks();
    assert_eq!(ids_by_time(&m), [B, A], "unedited");
    for list in [
        vec![b.clone(), a.clone()],
        vec![a.clone(), b.clone()],
        vec![b.clone()],
    ] {
        let mut current = m.clone();
        current.watermarks = list.clone();
        assert_eq!(ids_by_time(&current), [B, A], "{} listed", list.len());

        let mut style = Model::from_raw(m.clone());
        let first = style.styles().next().expect("a style");
        let mut edit = style.style_mut(first).unwrap();
        edit.set_watermarks(list.clone()).unwrap();
        assert_eq!(ids_by_time(style.as_raw()), [B, A], "{} set", list.len());
    }
}

#[test]
fn records_of_one_list_follow_their_watermarks() {
    let (mut m, a, b) = two_watermarks();
    m.watermarks = vec![a.clone(), b.clone()];
    m.styles[0].watermarks = m.watermarks.clone();
    m.styles[1].watermarks.clear();
    let (bytes, _, _) = m
        .to_stream_with_ids(Release::R2017, env())
        .expect("written");
    let read = RawModel::parse(&bytes).expect("reads");
    let (a, b) = (read.watermarks[0].clone(), read.watermarks[1].clone());
    assert_eq!(ids_by_time(&read), [B, A], "premise");
    let mut edited = b.clone();
    edited.blend = 0.25;
    for (list, want) in [
        (vec![b.clone(), a.clone()], vec![B, A]),
        (vec![b.clone()], vec![B]),
        (vec![a.clone()], vec![A]),
        // The one edited is what is left of the two.
        (vec![edited, a], vec![B, A]),
    ] {
        let mut m = read.clone();
        m.styles[0].watermarks = list.clone();
        m.watermarks = list;
        assert_eq!(ids_by_time(&m), want);
    }
    // Taken out through the model, the other keeps its own.
    let mut m = Model::from_raw(read);
    let first = m.styles().next().expect("a style");
    m.style_mut(first).unwrap().set_watermarks(vec![b]).unwrap();
    let current = m.watermarks().next().expect("a watermark");
    m.remove_watermark(current).unwrap();
    assert_eq!(ids_by_time(m.as_raw()), [B]);
}

/// A record goes to the watermark that is as read before one edited, and not to
/// a new one of the same name and image.
#[test]
fn an_edited_or_new_watermark_takes_no_id_of_one_as_read() {
    let (m, a, _) = two_watermarks();
    let mut other = a.clone();
    other.time = 7;
    other.blend = 0.25;
    let new = (7, 0);
    let mut edited = m.clone();
    edited.styles[0].watermarks = vec![other.clone()];
    assert_eq!(ids_by_time(&edited), [new, B, A]);
    let mut added = m.clone();
    added.styles[0].watermarks = vec![other, a];
    assert_eq!(ids_by_time(&added), [new, B, A]);
}

/// The record of a style that is gone is still that of its watermark.
#[test]
fn a_record_outlives_the_style_that_listed_it() {
    let (m, _, b) = two_watermarks();
    let mut m = Model::from_raw(m);
    let second = m.styles().nth(1).expect("a second style");
    m.remove_style(second).unwrap();
    let first = m.styles().next().expect("a style");
    m.style_mut(first).unwrap().set_watermarks(vec![b]).unwrap();
    assert_eq!(ids_by_time(m.as_raw()), [B, A]);
}

// ------------------------------------------- watermarks of a style document

const ARCHIVE: &str = "pairs/make2017-web/d17-wm-pos-9.skp";
const STYLE: &str = "styles/[Architectural Design Style]/style.xml";
const CURRENT: &str = "styles/[Architectural Design Style]_1/style.xml";
const MEMBER: &str = "watermarks/Watermark1.png";

/// The item 5001 of a style document, from its tag to the end of its list.
fn item_5001(document: &[u8]) -> String {
    let xml = String::from_utf8(document.to_vec()).expect("text");
    let at = xml.find("id=\"5001\"").expect("item 5001");
    let end = xml[at..].find("wmlist>").expect("a list that closes");
    xml[at..at + end].to_string()
}

/// A style whose image is beside its document keeps item 5001: every entry
/// of its list, in order.
#[test]
fn a_list_whose_image_is_beside_the_document_stays() {
    let mut d = doc(&corpus_bytes(ARCHIVE));
    let image = d.entry(MEMBER).expect("the image").to_vec();
    let xml = String::from_utf8(d.entry(STYLE).expect("a document").to_vec()).unwrap();
    let beside = xml.replace(&format!("path=\"{MEMBER}\""), "path=\"./wm.png\"");
    assert_ne!(xml, beside);
    d.set_entry(STYLE, beside.into_bytes());
    d.set_entry(&STYLE.replace("style.xml", "wm.png"), image);
    let m = RawModel::parse(&d.write().unwrap()).expect("reads");
    let release = m.release().expect("a release");
    let (again, notes) = written::write(&m, release);
    let names = |item: &str| -> Vec<String> {
        (item.split(":screenimage name=\"").skip(1))
            .map(|x| x[..x.find('"').unwrap()].to_string())
            .collect()
    };
    let was = names(&item_5001(xml.as_bytes()));
    assert!(was.contains(&"Watermark1".to_string()), "{was:?}");
    let now = item_5001(doc(&again).entry(STYLE).expect("a document"));
    assert_eq!(names(&now), was);
    let without = NoteKind::WatermarkWithoutImage;
    assert!(notes.iter().all(|n| n.kind() != without), "{notes:?}");
}

fn text(d: &ArchiveDocument, entry: &str) -> String {
    let content = d.entry(entry).unwrap_or_else(|| panic!("no {entry}"));
    String::from_utf8(content.to_vec()).expect("text")
}

/// `from` in the document `entry` replaced by `to`; it is there once.
fn replace(d: &mut ArchiveDocument, entry: &str, from: &str, to: &str) {
    let was = text(d, entry);
    assert_eq!(was.matches(from).count(), 1, "{entry}: {from}");
    d.set_entry(entry, was.replace(from, to).into_bytes());
}

/// The committed file as `edit` changes it.
fn edited(edit: impl FnOnce(&mut ArchiveDocument)) -> Vec<u8> {
    let mut d = doc(&corpus_bytes(ARCHIVE));
    edit(&mut d);
    d.write().expect("packs")
}

/// A write at the build the file was saved by.
fn rewritten(bytes: &[u8]) -> (ArchiveDocument, Vec<Note>) {
    let m = RawModel::parse(bytes).expect("reads");
    let build = Build::of_model(&m).expect("a row");
    let (bytes, notes) = m
        .to_archive_with(ArchiveTarget::Build(build), env())
        .expect("written");
    (doc(&bytes), notes)
}

/// The start tag of the watermark `name` in a style document.
fn screen_image<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let at = xml.find(&format!(":screenimage name=\"{name}\""))?;
    xml[at..].split_inclusive('>').next()
}

const IMAGE: &str = "path=\"watermarks/Watermark1.png\"";

#[test]
fn an_image_beside_the_style_document_is_read() {
    let bytes = edited(|d| {
        let image = d.entry(MEMBER).expect("the image").to_vec();
        let folder = STYLE.strip_suffix("style.xml").expect("a document");
        d.set_entry(&format!("{folder}wm.png"), image);
        replace(d, STYLE, IMAGE, "path=\"./wm.png\"");
    });
    let m = RawModel::parse(&bytes).expect("reads");
    let of_style = &m.styles[0].watermarks[0];
    assert_eq!(of_style.name, "Watermark1");
    assert_eq!(
        of_style.image_bytes, m.watermarks[0].image_bytes,
        "the image beside the document is the one of the current settings"
    );
    let xml = text(&rewritten(&bytes).0, STYLE);
    assert!(
        screen_image(&xml, "Watermark1").is_some(),
        "the entry is kept"
    );
}

#[test]
fn a_watermark_left_out_for_want_of_an_image_is_noted() {
    let bytes = edited(|d| {
        replace(d, STYLE, IMAGE, "path=\"watermarks/absent.png\"");
    });
    let m = RawModel::parse(&bytes).expect("reads");
    assert_eq!(m.styles[0].watermarks[0].image_bytes, None);
    let (again, notes) = rewritten(&bytes);
    let kept = screen_image(&text(&again, STYLE), "Watermark1").is_some();
    let noted = notes
        .iter()
        .any(|n| n.kind() == NoteKind::WatermarkWithoutImage);
    assert!(kept || noted, "left out without a note: {notes:?}");
}

/// The attribute `background` of a watermark is written by its place among
/// them, whatever the file holds.
#[test]
fn a_stored_background_attribute_is_written_by_the_watermarks_place() {
    let bytes = edited(|d| {
        for entry in [STYLE, CURRENT] {
            let xml = text(d, entry);
            let tag = screen_image(&xml, "Watermark1").expect("the entry");
            let to = tag.replace(" background=\"0\"", " background=\"1\"");
            assert_ne!(tag, to, "{entry}");
            replace(d, entry, tag, &to);
        }
    });
    let (again, _) = rewritten(&bytes);
    for entry in [STYLE, CURRENT] {
        let xml = text(&again, entry);
        let tag = screen_image(&xml, "Watermark1").expect("the entry");
        assert!(tag.contains(" background=\"0\""), "{entry}: {tag}");
    }
}

/// The member of a watermark's image is named by the watermark, whatever
/// name the file gives it; the image is the one read.
#[test]
fn a_watermarks_image_is_named_by_the_watermark() {
    const OTHER: &str = "watermarks/Elsewhere.png";
    let bytes = edited(|d| {
        let image = d.entry(MEMBER).expect("the image").to_vec();
        d.set_entry(OTHER, image);
        assert!(d.remove_entry(MEMBER));
        for entry in [STYLE, CURRENT] {
            replace(d, entry, IMAGE, &format!("path=\"{OTHER}\""));
        }
        let mut tree = d.tree().expect("model.dat");
        let named = tree
            .path_mut(&[0x0203, 0x2CEC, 0x2CED])
            .and_then(Record::children_mut)
            .expect("the watermark records")
            .iter_mut()
            .filter_map(|w| w.path_mut(&[0x2EE6, 0x2328]))
            .find(|i| i.get(0x232A).is_some_and(|p| p.text() == MEMBER))
            .expect("the record that names the image");
        assert!(named.set(Record::string(0x232A, OTHER)));
        d.set_tree(&tree);
    });
    let m = RawModel::parse(&bytes).expect("reads");
    assert!(m.watermarks[0].image_bytes.is_some(), "the image is read");
    let (again, _) = rewritten(&bytes);
    let members: Vec<&str> = (again.entry_names().into_iter())
        .filter(|n| n.starts_with("watermarks/"))
        .collect();
    assert!(members.contains(&MEMBER), "{members:?}");
    assert!(!members.contains(&OTHER), "{members:?}");
    assert_eq!(again.entry(MEMBER), m.watermarks[0].image_bytes.as_deref());
}

/// A file whose watermark lacks four attributes and the record that every
/// save of SketchUp holds gets them, in both style documents.
#[test]
fn what_a_watermark_lacks_is_added() {
    const LACKED: [&str; 4] = ["info_found", "info_filename", "info_time", "intensForAlpha"];
    let bytes = edited(|d| {
        for entry in [STYLE, CURRENT] {
            let xml = text(d, entry);
            let tag = screen_image(&xml, "Watermark1").expect("the entry");
            let mut to = tag.to_string();
            for name in LACKED {
                let at = to.find(&format!(" {name}=\"")).expect("the attribute");
                let value = at + name.len() + 3;
                let end = value + to[value..].find('"').expect("its end") + 1;
                to.replace_range(at..end, "");
            }
            replace(d, entry, tag, &to);
        }
        let mut tree = d.tree().expect("model.dat");
        let list = tree
            .path_mut(&[0x0203, 0x2CEC, 0x2CED])
            .and_then(Record::children_mut)
            .expect("the watermark records");
        let before = list.len();
        list.retain(|w| w.get(0x2EE4).is_none_or(|n| n.text() != "Watermark1"));
        assert_eq!(list.len() + 1, before, "one record taken out");
        d.set_tree(&tree);
    });
    let (mut again, _) = rewritten(&bytes);
    let mut added: Vec<&str> = Vec::new();
    for entry in [STYLE, CURRENT] {
        let xml = text(&again, entry);
        let tag = screen_image(&xml, "Watermark1").expect("the entry");
        added.extend(
            LACKED
                .into_iter()
                .filter(|a| tag.contains(&format!(" {a}="))),
        );
    }
    let tree = again.tree().expect("model.dat");
    let list = tree.path(&[0x0203, 0x2CEC, 0x2CED]).expect("the records");
    let record =
        (list.children().iter()).any(|w| w.get(0x2EE4).is_some_and(|n| n.text() == "Watermark1"));
    assert_eq!(added, [LACKED, LACKED].concat());
    assert!(record, "a record");
}

// --------------------------------------------------- empty attribute sets

/// Calls `f` on every record of `tag` below `r`.
fn each(r: &mut Record, tag: u16, f: &mut dyn FnMut(&mut Record)) {
    for k in r.children_mut().into_iter().flatten() {
        if k.tag == tag {
            f(k);
        }
        each(k, tag, f);
    }
}

/// A component whose faces and definition hold an empty attribute set, and
/// how many.
fn empty_sets() -> (RawModel, usize) {
    let mut d = doc(&corpus_bytes("2026/box-component.skp"));
    let mut tree = d.tree().expect("a tree");
    let mut n = 0;
    let mut give = |base: &mut Record| {
        base.remove(0x05DD);
        let set = Record::kids(0x05DD, vec![Record::empty(0x36B1)]);
        base.children_mut().unwrap().push(set);
        n += 1;
    };
    each(&mut tree, 0x0DAC, &mut |face| {
        give(face.path_mut(&[0x07D0, 0x05DC]).unwrap());
    });
    each(&mut tree, 0x157C, &mut |d| {
        give(d.path_mut(&[0x1388, 0x07D0, 0x05DC]).unwrap());
    });
    d.set_tree(&tree);
    let m = RawModel::parse(&d.write().unwrap()).expect("reads");
    assert!(n > 6, "{n}");
    (m, n)
}

fn count_empty(bytes: &[u8]) -> usize {
    let tree = root(bytes);
    let sets = all_below(&tree, 0x05DD);
    (sets.iter())
        .filter(
            |s| matches!(s.children(), [only] if only.tag == 0x36B1 && only.children().is_empty()),
        )
        .count()
}

#[test]
fn an_empty_set_is_no_dictionary_and_stays() {
    let (m, n) = empty_sets();
    assert!(m.dictionaries.iter().all(|a| !a.dictionaries.is_empty()));
    for release in [Release::R2021, Release::R2027] {
        assert_eq!(
            count_empty(&written::write(&m, release).0),
            n,
            "{release:?}"
        );
    }
}

#[test]
fn an_owner_given_a_dictionary_or_removed_has_no_empty_set() {
    let (m, n) = empty_sets();
    let mut m = Model::from_raw(m);
    let definition = m.definitions().next().expect("a definition");
    let mut faces = m.faces(Entities::Definition(definition));
    let (first, second) = (faces.next().unwrap(), faces.next().unwrap());
    drop(faces);
    m.set_attributes(OwnerId::Face(first), vec![Dictionary::new("spec")])
        .unwrap();
    m.remove_face(second).unwrap();
    let (bytes, _) = written::write(m.as_raw(), Release::R2027);
    assert_eq!(count_empty(&bytes), n - 2);
}

/// The set is a record of its container: a stream file gets none, at the
/// releases that hold empty containers too, and no note counts it.
#[test]
fn an_empty_set_does_not_cross_to_a_stream_file() {
    let (m, _) = empty_sets();
    for release in [Release::R5, Release::R2017] {
        let (bytes, notes, _) = m.to_stream_with_ids(release, env()).expect("written");
        let empty = (leaves(&bytes).expect("leaves").into_iter())
            .filter(|l| l.path == "AttrContainer.dictionaries")
            .filter(|l| matches!(&l.value, LeafValue::Ids(ids) if ids.is_empty()))
            .count();
        assert_eq!(empty, 0, "{release:?}");
        let carried = |k| matches!(k, NoteKind::CarriedValueReplaced(_));
        assert!(notes.iter().all(|n| !carried(n.kind())), "{notes:?}");
    }
}

// ------------------------------------------------- previews of definitions

/// The names and previews of the definitions of `nested-3-deep.skp` with
/// `edit` made to the record of each, by its index.
fn previews(edit: impl Fn(usize, &mut Record)) -> Vec<(String, Option<Vec<u8>>)> {
    let mut d = doc(&corpus_bytes("2026/nested-3-deep.skp"));
    let mut tree = d.tree().expect("a tree");
    let mut n = 0;
    each(&mut tree, 0x157C, &mut |r| {
        edit(n, r);
        n += 1;
    });
    d.set_tree(&tree);
    let m = RawModel::parse(&d.write().unwrap()).expect("reads");
    assert_eq!(m.definitions.len(), n);
    (m.definitions.into_iter())
        .map(|d| (d.name, d.thumbnail))
        .collect()
}

fn unnamed(r: &mut Record) {
    let preview = r.path_mut(&[0x1585, 0x251C]).expect("a preview record");
    assert_eq!(preview.remove(0x251E), 1);
}

/// A record that names no image says the definition has none, whatever
/// entry has its name.
#[test]
fn a_preview_record_without_an_image_gives_none() {
    let was = previews(|_, _| ());
    assert!(was.iter().all(|d| d.1.is_some()));
    let now = previews(|i, r| {
        if i == 0 {
            unnamed(r);
        }
    });
    assert_eq!(now[0].1, None);
    assert_eq!(now[1..], was[1..]);
}

/// Without a record the entry of the definition's name is its preview, but
/// for one that another definition's record names.
#[test]
fn an_entry_a_record_names_is_no_other_definitions() {
    let was = previews(|_, _| ());
    let own = previews(|i, r| {
        if i == 1 {
            assert_eq!(r.remove(0x1585), 1);
        }
    });
    assert_eq!(own, was);
    let first = was[0].0.clone();
    let taken = previews(|i, r| match i {
        0 => drop(r.set(Record::string(0x157E, "other"))),
        1 => {
            assert_eq!(r.remove(0x1585), 1);
            r.set(Record::string(0x157E, &first));
        }
        _ => {}
    });
    assert_eq!(taken[0].1, was[0].1);
    assert_eq!(taken[1], (first, None));
}

// ------------------------------------------------ the census of such a file

/// The losses of a write of `bytes` at the file's own release, on the paths
/// that contain `path`.
#[track_caller]
fn losses(bytes: &[u8], path: &str) -> Vec<String> {
    let census = census::census(bytes, false, "edited")
        .unwrap_or_else(|skip| panic!("not compared: {skip:?}"));
    (census.diffs.iter())
        .filter(|d| d.class == Class::Loss && d.path.contains(path))
        .map(|d| {
            let (a, b) = (census::show(&d.source), census::show(&d.written));
            format!("{} {}: {a} -> {b}", d.kind(), d.path)
        })
        .collect()
}

#[track_caller]
fn keeps(bytes: &[u8], path: &str) {
    let lost = losses(bytes, path);
    assert!(lost.is_empty(), "{}: {lost:#?}", lost.len());
}

/// `rel` with `edit` made to its record tree. The unedited file loses
/// nothing on `path`.
#[track_caller]
fn tree_edited(rel: &str, path: &str, edit: impl FnOnce(&mut Record)) -> Vec<u8> {
    let bytes = corpus_bytes(rel);
    keeps(&bytes, path);
    let mut d = ArchiveDocument::open(&bytes).expect("opens");
    let mut tree = d.tree().expect("a tree");
    let before = tree.to_bytes();
    edit(&mut tree);
    assert_ne!(tree.to_bytes(), before, "the edit");
    d.set_tree(&tree);
    d.write().expect("writes")
}

/// An attribute record with an empty set: `0x05dd > 0x36b1` and no more.
fn empty_set() -> Record {
    Record::kids(0x05DD, vec![Record::empty(0x36B1)])
}

/// Seen on definitions (`0x157c > 0x1388`) and on faces (`0x0dac`).
#[test]
fn an_empty_dictionary_set_of_a_definition() {
    let path = "05dc/05dd/36b1";
    let bytes = tree_edited("2026/box-component.skp", path, |t| {
        each(t, 0x157C, &mut |d| {
            let base = d.path_mut(&[0x1388, 0x07D0, 0x05DC]).expect("a base");
            base.remove(0x05DD);
            base.children_mut().unwrap().push(empty_set());
        });
    });
    keeps(&bytes, path);
}

#[test]
fn an_empty_dictionary_set_of_a_face() {
    let path = "05dc/05dd/36b1";
    let bytes = tree_edited("2026/box-component.skp", path, |t| {
        each(t, 0x0DAC, &mut |face| {
            let base = face.path_mut(&[0x07D0, 0x05DC]).expect("an entity base");
            base.remove(0x05DD);
            base.children_mut().unwrap().push(empty_set());
        });
    });
    keeps(&bytes, path);
}

/// The second definition's record names no image, and its name is that of
/// the entry the first one's record names.
#[test]
fn a_definition_whose_name_is_the_entry_of_anothers_thumbnail() {
    let path = "1585/251c/251e";
    let bytes = tree_edited("2026/nested-3-deep.skp", path, |t| {
        let mut n = 0;
        each(t, 0x157C, &mut |d| {
            match n {
                0 => {
                    d.set(Record::string(0x157E, "x/Component A"));
                }
                1 => {
                    d.set(Record::string(0x157E, "Component A"));
                    let camera = d.path_mut(&[0x1585, 0x251C]).unwrap();
                    assert_eq!(camera.remove(0x251E), 1);
                }
                _ => {}
            }
            n += 1;
        });
    });
    keeps(&bytes, path);
}
