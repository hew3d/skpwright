//! Values a stream file holds at the document level, read and written back
//! (`real-files` W4, decisions D8 to D10): the option sets as read, the root
//! list's relationships, watermarks that differ only in their time, an
//! anchor that names no entity and keeps its path, and the edits that drop
//! the option sets as read. Every file here is a corpus file or one made
//! from one through the public calls or by splicing bytes into an empty set.
//! The witnesses of the same rows are in `real_files.rs`.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::unstable::raw::{Anchor as RawAnchor, RawModel};
use skpwright::unstable::StreamDocument;
use skpwright::{
    Anchor, Animation, CarriedFamily, DefinitionKind, Dictionary, Entities, EntityId, Model, Note,
    NoteKind, OwnerId, Release, TextData, Transform, Units, Watermark, WriteEnv, WriteOptions,
};

const BOX_2018: &str = "2018/box.skp";
const HOUSE: &str = "2017/house.skp";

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

/// The count of the note of `family`, 0 where there is none; one note per
/// family at most.
fn replaced(notes: &[Note], family: CarriedFamily) -> usize {
    let kind = NoteKind::CarriedValueReplaced(family);
    let found: Vec<_> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(found.len() <= 1, "one note per family: {found:?}");
    found.first().map_or(0, |n| n.count().unwrap_or(1))
}

/// A UTF-16 counted string of a stream file, under 255 characters.
fn wide(s: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE, 0xFF, u8::try_from(s.len()).unwrap()];
    out.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

/// `source` with one integer pair added to the option set `set`, which is
/// empty in the file. The set's name is found by its first UTF-16 occurrence,
/// which must be followed by the set's end.
fn with_pair(source: &[u8], set: &str, key: &str, value: i32) -> Vec<u8> {
    let mut bytes = source.to_vec();
    let name: Vec<u8> = set.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let at = bytes
        .windows(name.len())
        .position(|w| w == name)
        .unwrap_or_else(|| panic!("no {set}"))
        + name.len();
    assert_eq!(bytes[at..at + 4], wide(""), "{set} is not empty");
    let mut pair = wide(key);
    pair.push(0x04);
    pair.extend(value.to_le_bytes());
    bytes.splice(at..at, pair);
    bytes
}

/// `source` with a sixth option set after `UnitsOptions`, the last of the
/// five the file holds, named `NamedOptions` and holding one integer pair.
/// The stream file's units are read from the sets in file order, so a later
/// set with the same key is the one that counts.
fn with_set_after_units(source: &[u8], key: &str, value: i32) -> Vec<u8> {
    let mut bytes = source.to_vec();
    let at = bytes
        .windows(wide("VolumePrecision").len())
        .position(|w| w == wide("VolumePrecision"))
        .expect("VolumePrecision")
        + wide("VolumePrecision").len();
    let end = at + 5;
    assert_eq!(bytes[end..end + 4], wide(""), "UnitsOptions ends here");
    let mut set = wide("NamedOptions");
    set.extend(wide(key));
    set.push(0x04);
    set.extend(value.to_le_bytes());
    set.extend(wide(""));
    bytes.splice(end + 4..end + 4, set);
    let named = bytes
        .windows(wide("NamedOptions").len())
        .position(|w| w == wide("NamedOptions"))
        .expect("NamedOptions");
    let count = named - 4;
    assert_eq!(bytes[count..count + 4], 5u32.to_le_bytes(), "five sets");
    bytes[count..count + 4].copy_from_slice(&6u32.to_le_bytes());
    bytes
}

/// The leaves of the option set `set` of a stream file: each entry's path
/// and value.
fn entries(bytes: &[u8], set: &str) -> Vec<(String, LeafValue)> {
    let prefix = format!("File17.option_sets[{set}].entries[");
    leaves(bytes)
        .expect("leaves")
        .into_iter()
        .filter(|l: &Leaf| l.path.starts_with(&prefix))
        .map(|l| (l.path, l.value))
        .collect()
}

/// `BOX_2018` with one pair in `NamedOptions`, the set the file holds
/// empty. No committed file of 2018 to 2020 holds one.
fn named_pair() -> Vec<u8> {
    with_pair(
        &corpus_bytes(BOX_2018),
        "NamedOptions",
        "Print.FitToPage",
        1,
    )
}

fn png(seed: u8) -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
    v.extend_from_slice(&[
        0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0,
    ]);
    v.extend_from_slice(&[seed, seed, seed, seed]);
    v
}

// ------------------------------------------- option sets, carried whole (D8)

/// The pairs of `NamedOptions` a stream file holds are written back as read,
/// at the release read.
#[test]
fn named_options_pairs_are_written_back_as_read() {
    let source = named_pair();
    let held = entries(&source, "NamedOptions");
    assert_eq!(held.len(), 1, "{held:?}");
    let m = Model::parse(&source).unwrap();
    let (out, _) = write(&m, Release::R2018);
    assert_eq!(entries(&out, "NamedOptions"), held);
}

/// `UnitsOptions` is the set the units are read from. A later set that holds
/// a unit key with another value does not change them.
#[test]
fn units_are_read_from_the_units_options_set_alone() {
    let source = corpus_bytes(BOX_2018);
    let units = Model::parse(&source).unwrap().units().length_unit;
    let other = (units + 1) % 5;
    let source = with_set_after_units(&source, "LengthUnit", other as i32);
    let m = Model::parse(&source).unwrap();
    assert_eq!(m.units().length_unit, units);
}

/// An edit of the model's units, animation or attributes drops the option
/// sets as read: the pairs of `NamedOptions` go, and the family is counted
/// once.
#[test]
fn an_edit_of_the_model_drops_named_pairs_with_one_note() {
    let source = named_pair();
    type Edit = fn(&mut Model);
    let edits: [(&str, Edit); 3] = [
        ("set_units", |m| {
            let units = Units {
                length_unit: (m.units().length_unit + 1) % 5,
                ..m.units().clone()
            };
            m.set_units(units).unwrap();
        }),
        ("set_animation", |m| {
            let animation = Animation {
                transition_s: m.animation().transition_s + 5.0,
                ..m.animation().clone()
            };
            m.set_animation(animation).unwrap();
        }),
        ("set_attributes", |m| {
            m.set_attributes(OwnerId::Model, vec![Dictionary::new("spec")])
                .unwrap();
        }),
    ];
    for (what, edit) in edits {
        let mut m = Model::parse(&source).unwrap();
        edit(&mut m);
        let (out, notes) = write(&m, Release::R2018);
        assert!(entries(&out, "NamedOptions").is_empty(), "{what}");
        assert_eq!(
            replaced(&notes, CarriedFamily::OptionSet),
            1,
            "{what}: {notes:?}"
        );
    }
}

/// A write to a release other than the one read does not use the sets, and
/// counts the dropped pairs once.
#[test]
fn a_named_pair_written_at_another_release_is_counted_once() {
    let m = Model::parse(&named_pair()).unwrap();
    let (out, notes) = write(&m, Release::R2017);
    assert!(entries(&out, "NamedOptions").is_empty());
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 1, "{notes:?}");
}

// ----------------------------------------------- the root's relationships (D9)

/// A face and an instance in the root, related: the stream file holds the
/// pair in its root list, and reading it back gives the pair to the root.
#[test]
fn a_root_relationship_is_read_back() {
    let mut m = Model::new();
    let d = m.add_definition("D", DefinitionKind::Component).unwrap();
    let face = m
        .add_face(
            Entities::Root,
            &[[0.0; 3], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]],
            &[],
        )
        .unwrap();
    let inst = m
        .add_instance(Entities::Root, d, Transform::IDENTITY)
        .unwrap();
    m.add_relationship(
        Entities::Root,
        EntityId::Face(face),
        EntityId::Instance(inst),
    )
    .unwrap();
    for release in [Release::R2017, Release::R2020] {
        let (bytes, _) = write(&m, release);
        let back = Model::parse(&bytes).unwrap();
        let got = back.relationships(Entities::Root);
        assert_eq!(got.len(), 1, "{release:?}");
        assert_eq!(
            got[0],
            (
                EntityId::Face(back.faces(Entities::Root).next().unwrap()),
                EntityId::Instance(back.instances(Entities::Root).next().unwrap()),
            ),
            "{release:?}"
        );
    }
}

// ------------------------------------------------- watermarks by time (D10)

/// Two watermarks that differ only in their time are two watermarks, each
/// with its own time, after a write.
#[test]
fn watermarks_differing_only_in_time_stay_two() {
    let mut m = Model::new();
    for time in [1_600_000_000, 1_700_000_000] {
        m.add_watermark(Watermark {
            name: "logo".into(),
            source_file: "logo.png".into(),
            position: 4,
            image_bytes: Some(png(7)),
            time,
            ..Watermark::default()
        })
        .unwrap();
    }
    let (bytes, _) = write(&m, Release::R2017);
    let back = RawModel::parse(&bytes).unwrap();
    let times: Vec<u32> = back.watermarks.iter().map(|w| w.time).collect();
    assert_eq!(times, [1_600_000_000, 1_700_000_000]);
}

// ---------------------------------------------- an anchor with no entity (D10)

/// An anchor of kind 12 names no entity and holds a path: the path is
/// written and read back.
#[test]
fn an_anchor_naming_no_entity_keeps_its_path() {
    // The path names the placing instance of the root, a real object, as
    // the witness's path does; the entity is null.
    let mut m = Model::new();
    let d = m.add_definition("D", DefinitionKind::Component).unwrap();
    m.add_instance(Entities::Root, d, Transform::IDENTITY)
        .unwrap();
    m.add_text(Entities::Root, "corner", Anchor::None, TextData::default())
        .unwrap();
    let (bytes, _) = write(&m, Release::R2017);
    let mut raw = RawModel::parse(&bytes).unwrap();
    let placed = raw
        .geometry
        .iter()
        .find(|r| r.def_index.is_none())
        .and_then(|r| r.placed.first())
        .expect("the root's placement")
        .pid;
    raw.texts[0].anchor = RawAnchor {
        kind: 12,
        entity: None,
        path: vec![placed],
        ..RawAnchor::default()
    };
    let written = StreamDocument::from_model(&raw, Release::R2017)
        .unwrap()
        .write();
    let back = RawModel::parse(&written).unwrap();
    let a = &back.texts[0].anchor;
    assert_eq!((a.kind, a.entity), (12, None));
    assert_eq!(a.path, [placed]);
}

// ------------------------------------------- a definition renamed (state rows)

/// Renaming a definition drops its own layer record, which is counted under
/// the undecoded fields once. An unedited write counts none. This row is as
/// today: it passes now and guards the count.
#[test]
fn renaming_a_definition_drops_its_layer_record_with_one_note() {
    let source = corpus_bytes(HOUSE);
    let m = Model::parse(&source).unwrap();
    let (_, notes) = write(&m, Release::R2017);
    assert_eq!(
        replaced(&notes, CarriedFamily::UndecodedField),
        0,
        "unedited"
    );

    let mut m = Model::parse(&source).unwrap();
    let id = m.definitions().next().unwrap();
    m.definition_mut(id).unwrap().set_name("renamed").unwrap();
    let (_, notes) = write(&m, Release::R2017);
    assert_eq!(
        replaced(&notes, CarriedFamily::UndecodedField),
        1,
        "{notes:?}"
    );
}
