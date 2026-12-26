//! The row a public write follows (§16.27). A write whose target release is
//! the release of the 2021+ file the model was read from is written at that
//! file's own build row. Any other model is written at the release's public
//! row, and so is one that holds content its own row has no place for and
//! the public row has.
//!
//! The public row replaces the own row only where nothing held from the file
//! is lost by it. Where each row would lose something, the own row is used
//! and what the caller added is noted.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use common::model;
use skpwright::unstable::census::leaves;
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Build};
use skpwright::{
    CarriedFamily, Container, Model, Note, NoteKind, Owner, Release, StyleItem, StyleValue, Value,
    WriteEnv, WriteOptions,
};

const ENV: WriteEnv = WriteEnv::new(1_700_000_000, 7);

const FORMULAS: &str = "2024/formulas.skp";
const SEED: &str = "2024/startup_seed.skp";
/// A save of the build `{21.0.391}`, whose row holds no `IsLive`; the
/// public row of 2021, `{21.1.332}`, does.
const OLD_2021: &str = "2021/fanfoot.skp";

/// What the public API writes, without the check of `Model::validate`, which
/// adds notes and refusals and changes no byte.
fn public(raw: &RawModel, release: Release) -> Result<(Vec<u8>, Vec<Note>), String> {
    let options = WriteOptions::new().release(release).env(ENV).unchecked();
    let written = Model::from_raw(raw.clone()).to_bytes(&options);
    written
        .map(|w| (w.bytes, w.notes))
        .map_err(|e| e.to_string())
}

fn at_row(raw: &RawModel, build: Build) -> Result<(Vec<u8>, Vec<Note>), String> {
    raw.to_archive_with(ArchiveTarget::Build(build), ENV)
        .map_err(|e| e.to_string())
}

fn public_row(release: Release) -> Build {
    Build::of_release(release).expect("an archive release")
}

fn label(bytes: &[u8]) -> String {
    RawModel::parse(bytes).expect("reads back").version
}

/// The public write of `raw` at `release` is the write at `build`.
fn written_at(raw: &RawModel, release: Release, build: Build, what: &str) -> (Vec<u8>, Vec<Note>) {
    let got = public(raw, release).unwrap_or_else(|e| panic!("{what}: {e}"));
    let want = at_row(raw, build).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(label(&got.0), label(&want.0), "{what}: the row's label");
    assert!(got.0 == want.0, "{what}: not the bytes of the row");
    assert_eq!(got.1, want.1, "{what}: notes");
    got
}

/// Every save of the 2021+ container under `corpus/`, written at its own
/// release. One whose label, revision and line name no row (the revision
/// probes) is written at the public row.
#[test]
fn a_write_at_the_files_own_release_is_the_write_at_its_build() {
    let root = census::corpus_root();
    let (mut own_rows, mut public_rows) = (0, 0);
    let mut wrong = Vec::new();
    for f in census::skp_files(&root) {
        let name = f.strip_prefix(&root).unwrap_or(&f).display().to_string();
        let bytes = std::fs::read(&f).expect("read a corpus file");
        let Ok(raw) = RawModel::parse(&bytes) else {
            continue;
        };
        if raw.container != Container::Archive {
            continue;
        }
        let Some(release) = raw.release() else {
            continue;
        };
        let build = match Build::of_model(&raw) {
            Some(b) => {
                own_rows += 1;
                b
            }
            None => {
                public_rows += 1;
                public_row(release)
            }
        };
        match (public(&raw, release), at_row(&raw, build)) {
            (Ok(got), Ok(want)) => {
                if got.0 != want.0 {
                    let (got, want) = (label(&got.0), label(&want.0));
                    wrong.push(format!("{name}: bytes differ, {got} for {want}"));
                } else if got.1 != want.1 {
                    wrong.push(format!("{name}: notes {:?}, want {:?}", got.1, want.1));
                }
            }
            (Err(got), Err(want)) if got == want => {}
            (got, want) => wrong.push(format!(
                "{name}: {:?}, want {:?}",
                got.map(|w| w.0.len()),
                want.map(|w| w.0.len())
            )),
        }
    }
    // The 25 committed saves of 2021 to 2025 and the 2026 twins at least.
    assert!(own_rows >= 100, "{own_rows} files with a row of their own");
    assert!(public_rows > 0, "no file without a row");
    assert!(wrong.is_empty(), "{} differ:\n{wrong:#?}", wrong.len());
}

#[test]
fn a_built_model_is_written_at_the_public_row() {
    let raw = Model::new().into_raw();
    let (bytes, _) = written_at(&raw, Release::R2024, public_row(Release::R2024), "built");
    assert_eq!(label(&bytes), "{24.0.594}");
}

#[test]
fn a_write_at_another_release_takes_the_public_row() {
    for (file, release) in [
        (SEED, Release::R2025),
        (SEED, Release::LATEST),
        (OLD_2021, Release::R2022),
        ("2023/Mesa.skp", Release::R2024),
        ("2017/house.skp", Release::R2021),
    ] {
        let what = format!("{file} at {release}");
        written_at(&model(file), release, public_row(release), &what);
    }
}

/// `0x55ff`, which the four texts of this save of `{24.0.553}` do not hold.
#[test]
fn texts_without_the_last_record_get_none_at_their_own_release() {
    const TEXT_TAIL: &str = "model.dat/01f4/01f6/1388/1398/55f0/55ff";
    let raw = model(FORMULAS);
    assert_eq!(raw.texts.len(), 4);
    let (bytes, notes) = public(&raw, Release::R2024).expect("written");
    assert_eq!(label(&bytes), "{24.0.553}");
    let all = leaves(&bytes).expect("leaves");
    let tails = all.iter().filter(|l| l.path == TEXT_TAIL).count();
    assert_eq!(tails, 0, "texts with 0x55ff");
    let replaced = NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField);
    assert!(notes.iter().all(|n| n.kind() != replaced), "{notes:?}");
}

/// `fanfoot.skp` with the model property `IsLive` as given.
fn with_is_live(live: bool) -> RawModel {
    let mut m = model(OLD_2021);
    set_is_live(&mut m, live);
    m
}

fn set_is_live(m: &mut RawModel, live: bool) {
    let properties = (m.dictionaries.iter_mut())
        .filter(|a| a.owner == Owner::Model)
        .flat_map(|a| &mut a.dictionaries)
        .find(|d| d.name == "ModelProperties")
        .expect("the model properties");
    properties.entries.retain(|(k, _)| k != "IsLive");
    properties
        .entries
        .push(("IsLive".into(), Value::Bool(live)));
}

fn is_live(m: &RawModel) -> Option<Value> {
    (m.dictionaries.iter())
        .filter(|a| a.owner == Owner::Model)
        .flat_map(|a| &a.dictionaries)
        .filter(|d| d.name == "ModelProperties")
        .flat_map(|d| &d.entries)
        .find(|(k, _)| k == "IsLive")
        .map(|(_, v)| v.clone())
}

/// The one exception. The pair of rows is committed: the save's own row,
/// `{21.0.391}`, has no place for a model that says it is live, and the
/// public row of 2021 has.
#[test]
fn content_only_the_public_row_holds_is_written_at_the_public_row() {
    let raw = with_is_live(true);
    let own = Build::of_model(&raw).expect("a row");
    assert_ne!(own, public_row(Release::R2021));
    let (_, notes) = at_row(&raw, own).expect("written");
    assert!(
        notes.iter().any(|n| n.kind() == NoteKind::LiveSetting),
        "the own row holds IsLive: {notes:?}"
    );

    let what = "a live model";
    let (bytes, notes) = written_at(&raw, Release::R2021, public_row(Release::R2021), what);
    assert_eq!(label(&bytes), "{21.1.332}");
    assert!(
        notes.iter().all(|n| n.kind() != NoteKind::LiveSetting),
        "{notes:?}"
    );
    let back = RawModel::parse(&bytes).expect("reads back");
    assert_eq!(is_live(&back), Some(Value::Bool(true)));
}

/// `IsLive` false loses nothing at a row without it.
#[test]
fn a_model_that_is_not_live_keeps_its_own_row() {
    let raw = with_is_live(false);
    let own = Build::of_model(&raw).expect("a row");
    let (bytes, _) = written_at(&raw, Release::R2021, own, "not live");
    assert_eq!(label(&bytes), "{21.0.391}");
}

/// Content that neither row holds is no reason to leave the own row: it is
/// left out there under its note.
#[test]
fn content_neither_row_holds_keeps_the_own_row() {
    let mut raw = model(OLD_2021);
    let view = raw.rendering.as_mut().expect("display settings");
    view.default_section_fill_style = Some(true);
    let own = Build::of_model(&raw).expect("a row");
    let (bytes, notes) = written_at(&raw, Release::R2021, own, "a section fill style");
    assert_eq!(label(&bytes), "{21.0.391}");
    let lacks = NoteKind::ReleaseLacksFeature(skpwright::Feature::DefaultSectionFillStyle);
    assert!(notes.iter().any(|n| n.kind() == lacks), "{notes:?}");
}

/// A save of `{21.0.339}`, whose row alone holds the style items
/// [`ITEMS_339`]; the public row of 2021 has no place for them.
const BATTERY: &str = "2021/battery_door.skp";
const ITEMS_339: [u32; 7] = [6000, 6001, 6002, 6003, 6004, 7006, 7007];

/// [`BATTERY`] with those items on its styles (no committed save of
/// `{21.0.339}` holds one), and saying it is live where `live`.
fn battery(items: bool, live: bool) -> RawModel {
    let mut m = model(BATTERY);
    assert_eq!(m.version, "{21.0.339}");
    if items {
        for style in &mut m.styles {
            style.items.extend(ITEMS_339.map(|id| StyleItem {
                id,
                value: StyleValue::Int(3),
            }));
        }
    }
    if live {
        let properties = (m.dictionaries.iter_mut())
            .filter(|a| a.owner == Owner::Model)
            .flat_map(|a| &mut a.dictionaries)
            .find(|d| d.name == "ModelProperties")
            .expect("the model properties");
        properties.entries.retain(|(k, _)| k != "IsLive");
        properties
            .entries
            .push(("IsLive".into(), Value::Bool(true)));
    }
    m
}

/// How many of [`ITEMS_339`] each style document holds.
fn items_of(bytes: &[u8]) -> Vec<usize> {
    written::styles(bytes)
        .iter()
        .map(|(_, xml)| {
            (ITEMS_339.iter())
                .filter(|&&id| written::item(xml, id).is_some())
                .count()
        })
        .collect()
}

#[test]
fn style_items_of_the_own_build_are_written_at_it() {
    let raw = battery(true, false);
    let own = Build::of_model(&raw).expect("a row");
    let (bytes, notes) = written_at(&raw, Release::R2021, own, "the items");
    assert_eq!(label(&bytes), "{21.0.339}");
    assert!(items_of(&bytes).contains(&ITEMS_339.len()));
    assert!(notes.is_empty(), "{notes:?}");
}

/// Each row would lose something: the own row `IsLive`, which the caller
/// added, the public row the items the file held. The own row wins.
#[test]
fn held_items_keep_the_own_row_and_the_live_setting_is_noted() {
    let raw = battery(true, true);
    let own = Build::of_model(&raw).expect("a row");
    let (bytes, notes) = written_at(&raw, Release::R2021, own, "items and live");
    assert_eq!(label(&bytes), "{21.0.339}");
    assert_eq!(
        items_of(&bytes),
        items_of(&at_row(&battery(true, false), own).unwrap().0)
    );
    let kinds: Vec<NoteKind> = notes.iter().map(Note::kind).collect();
    assert_eq!(kinds, [NoteKind::LiveSetting], "{notes:?}");
    let back = RawModel::parse(&bytes).expect("reads back");
    assert_ne!(is_live(&back), Some(Value::Bool(true)));
}

/// With nothing held that the public row would drop, the exception stands.
#[test]
fn without_the_items_the_public_row_takes_the_live_model() {
    let raw = battery(false, true);
    let what = "live, no items";
    let (bytes, notes) = written_at(&raw, Release::R2021, public_row(Release::R2021), what);
    assert_eq!(label(&bytes), "{21.1.332}");
    assert!(notes.is_empty(), "{notes:?}");
    let back = RawModel::parse(&bytes).expect("reads back");
    assert_eq!(is_live(&back), Some(Value::Bool(true)));
}

/// `file` with `meta.dat`'s `0x77` set to `value`.
fn with_meta_77(file: &str, value: u16) -> RawModel {
    let bytes = common::corpus_bytes(file);
    let mut doc = ArchiveDocument::open(&bytes).expect("opens");
    let mut meta = doc.entry("meta/meta.dat").expect("meta.dat").to_vec();
    // The record: tag 0x77, length 2, the value.
    let held = written::meta_field(&bytes, 0x77);
    let mut record = [0x77, 0, 2, 0, 0, 0].to_vec();
    record.extend(&held);
    let found: Vec<usize> = (0..meta.len().saturating_sub(record.len() - 1))
        .filter(|&i| meta[i..].starts_with(&record))
        .collect();
    assert_eq!(found.len(), 1, "{file}: one 0x77 record");
    meta[found[0] + 6..found[0] + 8].copy_from_slice(&value.to_le_bytes());
    doc.set_entry("meta/meta.dat", meta);
    let out = doc.write().expect("writes");
    assert_eq!(written::meta_field(&out, 0x77), value.to_le_bytes());
    RawModel::parse(&out).expect("reads")
}

/// The one value `fanfoot.skp` holds from its own row, meta `0x77` = 1
/// where `{21.0.391}` writes 0, is what the public row of 2021 writes: it
/// has a place there, so content only that row holds goes to it.
#[test]
fn a_held_value_the_public_row_writes_does_not_keep_the_own_row() {
    let mut raw = with_meta_77(OLD_2021, 1);
    set_is_live(&mut raw, true);
    let (bytes, notes) = public(&raw, Release::R2021).expect("written");
    assert_eq!(label(&bytes), "{21.1.332}");
    assert_eq!(written::meta_field(&bytes, 0x77), [1, 0]);
    assert!(notes.is_empty(), "{notes:?}");
    let back = RawModel::parse(&bytes).expect("reads back");
    assert_eq!(is_live(&back), Some(Value::Bool(true)));
}

/// A `0x77` neither row writes keeps the write on the own row.
#[test]
fn a_held_value_the_public_row_does_not_write_keeps_the_own_row() {
    let mut raw = with_meta_77(OLD_2021, 9);
    set_is_live(&mut raw, true);
    let (bytes, notes) = public(&raw, Release::R2021).expect("written");
    assert_eq!(label(&bytes), "{21.0.391}");
    assert_eq!(written::meta_field(&bytes, 0x77), [9, 0]);
    let kinds: Vec<NoteKind> = notes.iter().map(Note::kind).collect();
    assert_eq!(kinds, [NoteKind::LiveSetting], "{notes:?}");
}

/// The test is per value: style items the public row drops still hold the
/// write on the own row beside a `0x77` it would write.
#[test]
fn held_items_keep_the_own_row_beside_an_equal_meta_value() {
    let mut raw = with_meta_77(BATTERY, 1);
    raw.styles = battery(true, false).styles;
    set_is_live(&mut raw, true);
    let (bytes, notes) = public(&raw, Release::R2021).expect("written");
    assert_eq!(label(&bytes), "{21.0.339}");
    assert_eq!(written::meta_field(&bytes, 0x77), [1, 0]);
    assert!(items_of(&bytes).contains(&ITEMS_339.len()));
    let kinds: Vec<NoteKind> = notes.iter().map(Note::kind).collect();
    assert_eq!(kinds, [NoteKind::LiveSetting], "{notes:?}");
}
