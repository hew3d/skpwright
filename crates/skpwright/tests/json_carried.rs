//! The carried section (rulings C5, C6 and the design session's
//! conditions): restored for a document whose labels are as written by the
//! same build, else ignored with a note that says why; and the state matrix
//! rows that edit a document.

mod json_support;

use json_support::{corpus_bytes, Node};
use skpwright::{Entities, GuideData, Model, Note, NoteKind, Release, WriteEnv, WriteOptions};

const FILES: [&str; 2] = ["2017/box-two-materials.skp", "2027/n-attr-materials.skp"];

/// The file as read, with one guide that nothing refers to.
fn subject(file: &str) -> (Model, String) {
    let mut m = Model::parse(&corpus_bytes(file)).unwrap();
    let guide = m
        .add_guide(
            Entities::Root,
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 1.0],
            GuideData::default(),
        )
        .unwrap();
    (m, guide.to_string())
}

fn written(m: &Model) -> (Vec<u8>, Vec<Note>) {
    let release = m.release().unwrap_or(Release::LATEST);
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    let w = m.to_bytes(&options).unwrap();
    (w.bytes, w.notes)
}

fn ignored(notes: &[Note]) -> Vec<&Note> {
    notes
        .iter()
        .filter(|n| n.kind() == NoteKind::CarriedSectionIgnored)
        .collect()
}

/// The document loads with exactly one note of an ignored section, and the
/// model still writes. Returns the note's text.
fn ignored_and_writes(text: &str) -> String {
    let loaded = Model::from_json(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(loaded.notes.len(), 1, "{:?}", loaded.notes);
    assert_eq!(ignored(&loaded.notes).len(), 1, "{:?}", loaded.notes);
    written(&loaded.model);
    loaded.notes[0].message().to_string()
}

fn restored(text: &str) -> Model {
    let loaded = Model::from_json(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(loaded.notes, []);
    loaded.model
}

#[test]
fn written_and_loaded_by_one_build_the_section_is_restored() {
    for file in FILES {
        let (m, _) = subject(file);
        let json = m.to_json();
        assert!(Node::parse(&json).get("carried").is_some(), "{file}");
        let back = restored(&json);
        assert_eq!(back.to_json(), json, "{file}");
        assert_eq!(written(&back), written(&m), "{file}");
    }
}

#[test]
fn a_value_edited_in_place_keeps_the_section() {
    for file in FILES {
        let (m, _) = subject(file);
        let material = m.materials().next().expect("a material").to_string();
        let mut doc = Node::parse(&m.to_json());
        *doc.element_mut("materials", &material)
            .get_mut("name")
            .unwrap() = Node::string("Renamed by hand");
        let back = restored(&doc.print());
        let first = back.materials().next().unwrap();
        assert_eq!(back.material(first).unwrap().name(), "Renamed by hand");

        // The write differs from the direct one only in what the renamed
        // material carried.
        let other = |notes: Vec<Note>| -> Vec<Note> {
            notes
                .into_iter()
                .filter(|n| !matches!(n.kind(), NoteKind::CarriedValueReplaced(_)))
                .collect()
        };
        assert_eq!(other(written(&back).1), other(written(&m).1), "{file}");
    }
}

/// State matrix row 2: what the renamed material carried no longer fits it,
/// and the write says so.
#[test]
fn a_renamed_material_that_carried_a_value_is_noted() {
    let replaced = |notes: &[Note]| {
        notes
            .iter()
            .filter(|n| matches!(n.kind(), NoteKind::CarriedValueReplaced(_)))
            .count()
    };
    for file in ["2023/openskptestcube_1_2023.skp", "2021/Clip2040_v1.skp"] {
        let (m, _) = subject(file);
        let material = m.materials().next().expect("a material").to_string();
        let mut doc = Node::parse(&m.to_json());
        *doc.element_mut("materials", &material)
            .get_mut("name")
            .unwrap() = Node::string("Renamed by hand");
        let back = restored(&doc.print());
        let (direct, edited) = (written(&m).1, written(&back).1);
        assert!(
            replaced(&edited) > replaced(&direct),
            "{file}: direct {direct:?}, edited {edited:?}"
        );
    }
}

fn guides(doc: &mut Node) -> &mut Vec<Node> {
    doc.get_mut("guides").expect("guides").array_mut()
}

#[test]
fn an_element_added_deleted_or_relabelled_drops_the_section_with_a_note() {
    for file in FILES {
        let (m, id) = subject(file);
        let json = m.to_json();
        let whole = Node::parse(&json);
        let count = m.guides(Entities::Root).count();

        let mut added = whole.clone();
        let mut guide = added.element_mut("guides", &id).clone();
        *guide.get_mut("id").unwrap() = Node::string("added");
        guide.remove("persistent_id");
        guides(&mut added).push(guide);

        let mut deleted = whole.clone();
        let at = Node::string(&id);
        guides(&mut deleted).retain(|g| g.get("id") != Some(&at));

        let mut relabelled = whole.clone();
        *relabelled.element_mut("guides", &id).get_mut("id").unwrap() = Node::string("relabelled");

        for (doc, guides) in [
            (added, count + 1),
            (deleted, count - 1),
            (relabelled, count),
        ] {
            let text = doc.print();
            let message = ignored_and_writes(&text);
            assert!(!message.is_empty());
            let loaded = Model::from_json(&text).unwrap().model;
            assert_eq!(loaded.guides(Entities::Root).count(), guides, "{file}");
        }
    }
}

#[test]
fn a_damaged_section_is_ignored_with_a_note() {
    let (m, _) = subject(FILES[0]);
    let mut doc = Node::parse(&m.to_json());
    *doc.get_mut("carried").expect("carried") = Node::string("AAAAAAAAAAAAAAAA");
    ignored_and_writes(&doc.print());
}

/// A section of this format with a changed byte, and one cut short, fail
/// the checksum.
#[test]
fn a_changed_or_cut_section_is_ignored_as_damaged() {
    for file in FILES {
        let (m, _) = subject(file);
        let json = m.to_json();
        let whole = Node::parse(&json);
        let Some(Node::Text(quoted)) = whole.get("carried") else {
            panic!("{file}: no section");
        };
        let section = quoted.trim_matches('"');

        let middle = section.len() / 2;
        let other = if &section[middle..=middle] == "A" {
            "B"
        } else {
            "A"
        };
        let mut changed = section.to_string();
        changed.replace_range(middle..=middle, other);
        // Whole groups of four, so that what is left is base64.
        let cut = &section[..section.len() / 8 * 4];

        for damaged in [changed.as_str(), cut] {
            let mut doc = whole.clone();
            *doc.get_mut("carried").unwrap() = Node::string(damaged);
            let message = ignored_and_writes(&doc.print());
            assert!(message.contains("is damaged"), "{file}: {message}");
        }
    }
}

#[test]
fn a_document_with_no_section_has_no_note() {
    for file in FILES {
        let (m, _) = subject(file);
        let mut doc = Node::parse(&m.to_json());
        doc.remove("carried");
        written(&restored(&doc.print()));
    }
}

/// The note says which cause applied.
#[cfg(feature = "unstable")]
#[test]
fn the_note_says_which_cause_applied() {
    use skpwright::unstable::{section_with_other_build_print, section_with_other_format};
    for file in FILES {
        let (m, id) = subject(file);
        let json = m.to_json();
        let mut doc = Node::parse(&json);
        *doc.element_mut("guides", &id).get_mut("id").unwrap() = Node::string("relabelled");

        let build = section_with_other_build_print(&json);
        let format = section_with_other_format(&json);
        assert_ne!(build, json, "{file}");
        assert_ne!(format, json, "{file}");
        let messages = [
            ignored_and_writes(&doc.print()),
            ignored_and_writes(&build),
            ignored_and_writes(&format),
        ];
        assert_ne!(messages[0], messages[1], "{file}");
        assert_ne!(messages[0], messages[2], "{file}");
        assert_ne!(messages[1], messages[2], "{file}");
    }
}

/// A model read in part: its diagnostics travel in the document, and a write
/// of the loaded model says so.
#[cfg(feature = "unstable")]
#[test]
fn a_model_read_in_part_stays_so() {
    use skpwright::unstable::ArchiveDocument;
    let mut doc = ArchiveDocument::open(&corpus_bytes("2027/n-base.skp")).unwrap();
    let mut meta = doc.entry("meta/meta.dat").unwrap().to_vec();
    // The model revision, set to one newer than any known.
    let at = meta
        .windows(6)
        .position(|w| w == [0x74, 0, 2, 0, 0, 0])
        .expect("0x74")
        + 6;
    meta[at..at + 2].copy_from_slice(&19u16.to_le_bytes());
    doc.set_entry("meta/meta.dat", meta);
    let m = Model::parse(&doc.write().unwrap()).unwrap();
    assert!(m.read_in_part(), "the fixture");
    let back = restored(&m.to_json());
    assert_eq!(back.diagnostics(), m.diagnostics());
    let (bytes, notes) = written(&back);
    assert_eq!((bytes, notes.clone()), written(&m));
    assert!(notes.iter().any(|n| n.kind() == NoteKind::ReadInPart));
}
