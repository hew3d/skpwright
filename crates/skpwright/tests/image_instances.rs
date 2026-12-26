//! A placed image keeps its own GUID, name, material and lock (§7.2,
//! §10.4, §16.4) through a write in either container, an edit and the
//! removal of a sibling.
//!
//! `corpus/2017/image.skp` places one image whose GUID is
//! `6e2214412e59480ca40449dd06143005`; its web-app twin
//! `corpus/2026/image.skp` holds the same sixteen bytes at
//! `0x1f40 > 0x1964 > 0x1968`. Neither names, paints or locks it.
#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::{
    Capability, Color, Entities, ImageId, Model, NoteKind, Release, WriteEnv, WriteOptions,
};

const GUID: &str = "6e2214412e59480ca40449dd06143005";
const SOURCES: [&str; 2] = ["2017/image.skp", "2026/image.skp"];

fn write(m: &Model, release: Release) -> skpwright::Written {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    m.to_bytes(&options).unwrap()
}

fn again(m: &Model, release: Release) -> Model {
    Model::parse(&write(m, release).bytes).unwrap()
}

fn first(m: &Model) -> ImageId {
    m.images(Entities::Root).next().expect("an image")
}

fn guid(m: &Model) -> String {
    m.image(first(m)).unwrap().guid().to_string()
}

#[test]
fn both_containers_read_the_guid() {
    for file in SOURCES {
        let m = Model::parse(&corpus_bytes(file)).unwrap();
        assert_eq!(guid(&m), GUID, "{file}");
        let i = m.image(first(&m)).unwrap();
        assert_eq!(i.name(), "", "{file}");
        assert_eq!(i.material(), None, "{file}");
        assert!(!i.locked(), "{file}");
    }
}

#[test]
fn a_write_keeps_the_guid() {
    for file in SOURCES {
        let m = Model::parse(&corpus_bytes(file)).unwrap();
        for release in [
            Release::R2014,
            Release::R2017,
            Release::R2020,
            Release::R2026,
            Release::R2027,
        ] {
            assert_eq!(guid(&again(&m, release)), GUID, "{file} at {release:?}");
        }
    }
}

#[test]
fn a_write_keeps_the_name_material_and_lock() {
    for file in SOURCES {
        let mut m = Model::parse(&corpus_bytes(file)).unwrap();
        let paint = m
            .add_material("Paint", Color::new(200, 30, 30, 255))
            .unwrap();
        let id = first(&m);
        let mut x = m.image_mut(id).unwrap();
        x.set_name("Photo").unwrap();
        x.set_material(Some(paint)).unwrap();
        x.set_locked(true).unwrap();
        for release in [
            Release::R2017,
            Release::R2020,
            Release::R2026,
            Release::R2027,
        ] {
            let back = again(&m, release);
            let i = back.image(first(&back)).unwrap();
            assert_eq!(i.name(), "Photo", "{file} at {release:?}");
            let name = i
                .material()
                .and_then(|p| back.material(p))
                .map(|p| p.name().to_string());
            assert_eq!(name.as_deref(), Some("Paint"), "{file} at {release:?}");
            assert!(i.locked(), "{file} at {release:?}");
            assert_eq!(i.guid(), GUID, "{file} at {release:?}");
        }
    }
}

#[test]
fn the_values_follow_the_image_past_a_removed_sibling() {
    let mut m = Model::parse(&corpus_bytes("2017/image.skp")).unwrap();
    let source = m.image(first(&m)).unwrap();
    let (bytes, size) = (source.image().to_vec(), source.size());
    let transform = source.transform();
    let (_, second) = m.add_image(Entities::Root, bytes, size, transform).unwrap();
    m.image_mut(second).unwrap().set_name("Second").unwrap();
    m.remove_image(first(&m)).unwrap();
    let left = m.image(first(&m)).unwrap();
    assert_eq!(left.name(), "Second");
    assert_eq!(left.guid(), "");
    let back = again(&m, Release::R2017);
    assert_eq!(back.image(first(&back)).unwrap().name(), "Second");
}

/// The count of the note of `kind` a write returned.
fn noted(m: &Model, release: Release, kind: NoteKind) -> Option<usize> {
    let notes = write(m, release).notes;
    notes
        .iter()
        .find(|n| n.kind() == kind)
        .and_then(|n| n.count())
}

#[test]
fn a_release_without_them_counts_the_image() {
    let mut m = Model::parse(&corpus_bytes("2017/image.skp")).unwrap();
    let guids = NoteKind::ReleaseLacks(Capability::InstanceGuids);
    assert_eq!(noted(&m, Release::R2013, guids), Some(1));
    let id = first(&m);
    let mut x = m.image_mut(id).unwrap();
    x.set_name("Photo").unwrap();
    x.set_locked(true).unwrap();
    let names = NoteKind::ReleaseLacks(Capability::InstanceNames);
    let locks = NoteKind::ReleaseLacks(Capability::Locking);
    assert_eq!(noted(&m, Release::R4, names), Some(1));
    assert_eq!(noted(&m, Release::R4, locks), Some(1));
    assert_eq!(noted(&m, Release::R5, names), None);
}
