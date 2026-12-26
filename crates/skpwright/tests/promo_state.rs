//! `pbrPromoState` of a material and of a layer color's material (spec
//! §16.6).
//!
//! A release from 2025 on has the attribute, and the value read is written.
//! Earlier archive releases and the stream container have no place for it:
//! a `PbrAttributes` note counts the materials and layer colors whose state
//! is not 0, and names the one where there is one.
//! `corpus/2027/f-material-hatch.skp` holds 2 on its material `HatchMat`.
//! Several materials hold 2 in `corpus/2025/genuine_count_2.skp` (`CountMat0`
//! and `CountMat1`) and in `corpus/2027/m-plain.skp` and
//! `corpus/2027/m-alpha.skp` (`P`); the cases of other chosen states are
//! synthetic.
//! `corpus/2025/material_folder_names_2025.skp` holds 2 on ten layers and
//! `corpus/2025/genuine_scenes_2025.skp` on `TagA` and `TagB`, and
//! `corpus/2027/f-layer-folder.skp` on three.
#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::raw::Material;
use skpwright::unstable::ArchiveDocument;
use skpwright::{
    Feature, Model, Note, NoteKind, OwnerId, PbrMaterial, Release, Subject, WriteEnv, WriteOptions,
};

const WITH_PROMO: [Release; 3] = [Release::R2025, Release::R2026, Release::R2027];
const WITHOUT_PROMO: [Release; 2] = [Release::R2023, Release::R2017];

/// The bytes of a write and its `PbrAttributes` notes.
fn written(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    let w = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    let notes = w.notes.into_iter();
    let notes = notes.filter(|n| n.kind() == NoteKind::PbrAttributes);
    (w.bytes, notes.collect())
}

#[track_caller]
fn one(notes: &[Note], count: usize, subject: Option<Subject>, release: Release) {
    assert_eq!(notes.len(), 1, "{release:?}: {notes:?}");
    assert_eq!(notes[0].count(), Some(count), "{release:?}: {notes:?}");
    assert_eq!(notes[0].subject(), subject, "{release:?}: {notes:?}");
}

/// Solid materials with these promo states.
fn promoted(states: &[u32]) -> Model {
    let mut raw = Model::new().as_raw().clone();
    raw.materials = (0..states.len())
        .map(|i| Material::Solid {
            name: format!("m{i}"),
            rgba: [10, 20, 30, 255],
            opacity: 1.0,
            colorize_type: 0,
        })
        .collect();
    raw.features.material_pbr = states
        .iter()
        .enumerate()
        .map(|(i, &promo_state)| {
            let p = PbrMaterial {
                promo_state,
                ..PbrMaterial::default()
            };
            (i, p)
        })
        .collect();
    Model::from_raw(raw)
}

fn material(m: &Model, at: usize) -> Subject {
    Subject::Owner(OwnerId::Material(m.materials().nth(at).unwrap()))
}

/// The `pbrPromoState` attribute of the material document named `name`.
fn attribute(bytes: &[u8], name: &str) -> Option<String> {
    let doc = ArchiveDocument::open(bytes).unwrap();
    let named = format!(" name=\"{name}\"");
    let xml = doc
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with("materials/") && n.ends_with("/material.xml"))
        .map(|n| String::from_utf8_lossy(doc.entry(n).unwrap()).into_owned())
        .find(|x| x.contains(&named))
        .unwrap_or_else(|| panic!("no material {name}"));
    let (_, rest) = xml.split_once(" pbrPromoState=\"")?;
    Some(rest.split_once('"').unwrap().0.to_string())
}

/// `source` with `pbrPromoState` of the material document named `name` set.
fn with_promo(source: &[u8], name: &str, from: u32, to: u32) -> Vec<u8> {
    let mut d = ArchiveDocument::open(source).unwrap();
    let named = format!(" name=\"{name}\"");
    let (entry, xml) = d
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with("materials/") && n.ends_with("/material.xml"))
        .map(|n| {
            let xml = String::from_utf8(d.entry(n).unwrap().to_vec()).unwrap();
            (n.to_string(), xml)
        })
        .find(|(_, x)| x.contains(&named))
        .unwrap_or_else(|| panic!("no material {name}"));
    let was = format!(" pbrPromoState=\"{from}\"");
    assert!(xml.contains(&was), "{xml}");
    let xml = xml.replace(&was, &format!(" pbrPromoState=\"{to}\""));
    d.set_entry(&entry, xml.into_bytes());
    d.write().unwrap()
}

// ------------------------------------------------------------- materials

#[test]
fn a_release_with_the_attribute_keeps_a_materials_promo_state() {
    let m = promoted(&[2]);
    for release in WITH_PROMO {
        let (bytes, notes) = written(&m, release);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
        assert_eq!(attribute(&bytes, "m0").as_deref(), Some("2"), "{release:?}");
        let back = Model::parse(&bytes).unwrap();
        let states: Vec<u32> = back
            .as_raw()
            .features
            .material_pbr
            .iter()
            .map(|(_, p)| p.promo_state)
            .collect();
        assert_eq!(states, [2], "{release:?}");
    }
}

#[test]
fn a_release_without_the_attribute_notes_a_materials_promo_state() {
    let m = promoted(&[0, 2]);
    for release in WITHOUT_PROMO {
        let (_, notes) = written(&m, release);
        one(&notes, 1, Some(material(&m, 1)), release);
    }
}

#[test]
fn the_promo_note_counts_the_materials_that_lose_one() {
    let m = promoted(&[2, 3, 0]);
    for release in WITHOUT_PROMO {
        let (_, notes) = written(&m, release);
        one(&notes, 2, None, release);
    }
}

#[test]
fn a_promo_state_of_zero_gives_no_note() {
    let m = promoted(&[0, 0]);
    for release in Release::ALL {
        let (_, notes) = written(&m, release);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

/// The notes of a write that say physically based materials are left out.
fn left_out(m: &Model, release: Release) -> Vec<Option<usize>> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    let notes = m.to_bytes(&options).unwrap().notes.into_iter();
    notes
        .filter(|n| n.kind() == NoteKind::ReleaseLacksFeature(Feature::PbrMaterials))
        .map(|n| n.count())
        .collect()
}

#[test]
fn a_promo_only_material_is_reported_once() {
    let m = promoted(&[2]);
    for release in WITHOUT_PROMO {
        let (_, notes) = written(&m, release);
        one(&notes, 1, Some(material(&m, 0)), release);
        assert_eq!(left_out(&m, release), [], "{release:?}");
    }
}

/// A physically based material is left out whole, so its promo state is not
/// counted again.
#[test]
fn a_physically_based_material_is_not_counted_in_the_promo_note() {
    let mut raw = promoted(&[2, 2]).as_raw().clone();
    raw.features.material_pbr[0].1.metallic_factor = 0.5;
    let m = Model::from_raw(raw);
    for release in WITHOUT_PROMO {
        let (_, notes) = written(&m, release);
        one(&notes, 1, Some(material(&m, 1)), release);
        assert_eq!(left_out(&m, release), [Some(1)], "{release:?}");
    }
}

#[test]
fn the_promo_state_of_a_saved_material_is_kept_or_noted() {
    let m = Model::parse(&corpus_bytes("2027/f-material-hatch.skp")).unwrap();
    let hatched = m
        .materials()
        .find(|&id| m.material(id).unwrap().name() == "HatchMat")
        .map(|id| Subject::Owner(OwnerId::Material(id)));
    assert!(hatched.is_some());
    for release in WITHOUT_PROMO {
        let (_, notes) = written(&m, release);
        one(&notes, 1, hatched, release);
    }
    let (bytes, notes) = written(&m, Release::R2026);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(attribute(&bytes, "HatchMat").as_deref(), Some("2"));
}

// ----------------------------------------------------------- layer colors

#[test]
fn a_release_without_the_attribute_notes_the_layers_promo_state() {
    let m = Model::parse(&corpus_bytes("2025/material_folder_names_2025.skp")).unwrap();
    for release in WITHOUT_PROMO {
        let (_, notes) = written(&m, release);
        one(&notes, 10, None, release);
    }
}

#[test]
fn one_layer_that_loses_its_promo_state_is_the_subject() {
    let source = corpus_bytes("2025/genuine_scenes_2025.skp");
    let m = Model::parse(&with_promo(&source, "Layer_TagB", 2, 0)).unwrap();
    let tag = m
        .layers()
        .find(|&id| m.layer(id).unwrap().name() == "TagA")
        .unwrap();
    for release in WITHOUT_PROMO {
        let (_, notes) = written(&m, release);
        one(
            &notes,
            1,
            Some(Subject::Owner(OwnerId::Layer(tag))),
            release,
        );
    }
}

/// `2027/f-layer-folder.skp` holds 2 on three layers and 0 on its material
/// `Default`.
#[test]
fn materials_and_layers_share_one_promo_note() {
    let source = corpus_bytes("2027/f-layer-folder.skp");
    let m = Model::parse(&with_promo(&source, "Default", 0, 2)).unwrap();
    for release in WITHOUT_PROMO {
        let (_, notes) = written(&m, release);
        one(&notes, 4, None, release);
    }
}

// ------------------------------------------------- an edited layer (R9.2)

/// `genuine_scenes_2025.skp`, where `TagA` and `TagB` hold state 2, with
/// `TagB` set to `tag_b` and `TagA` recolored; and the subject of `TagA`.
fn recolored_tag_a(tag_b: u32) -> (Model, Subject) {
    let source = corpus_bytes("2025/genuine_scenes_2025.skp");
    let bytes = with_promo(&source, "Layer_TagB", 2, tag_b);
    let m = Model::parse(&bytes).expect("parses");
    let mut raw = m.as_raw().clone();
    let layer = (raw.layers.iter_mut())
        .find(|l| l.name == "TagA")
        .expect("TagA");
    layer.rgba[0] ^= 0xFF;
    let m = Model::from_raw(raw);
    let id = m.layers().find(|&l| m.layer(l).unwrap().name() == "TagA");
    let subject = Subject::Owner(OwnerId::Layer(id.expect("TagA")));
    (m, subject)
}

/// A recolored layer no longer keeps its stored state, which is lost at a
/// row without the attribute.
#[test]
fn a_recolored_layers_promo_state_is_counted_without_the_attribute() {
    let (m, tag_a) = recolored_tag_a(0);
    let (_, notes) = written(&m, Release::R2023);
    one(&notes, 1, Some(tag_a), Release::R2023);

    let (m, _) = recolored_tag_a(2);
    let (_, notes) = written(&m, Release::R2023);
    one(&notes, 2, None, Release::R2023);
}

/// At a row with the attribute the recolored layer is written with state 0.
#[test]
fn a_recolored_layers_promo_state_is_counted_where_0_is_written() {
    let (m, tag_a) = recolored_tag_a(2);
    let (out, notes) = written(&m, Release::R2027);
    assert_eq!(attribute(&out, "Layer_TagA").as_deref(), Some("0"));
    assert_eq!(attribute(&out, "Layer_TagB").as_deref(), Some("2"));
    one(&notes, 1, Some(tag_a), Release::R2027);
}
