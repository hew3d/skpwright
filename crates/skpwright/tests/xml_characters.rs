//! XML 1.0 cannot carry every character a string of the model can hold.
//! The XML documents of a 2021+ file (§16.6, §16.14, §16.23, §16.24) are
//! written without such a character, and the write says so in one note.

mod common;
mod written;

use common::model;
use skpwright::unstable::raw::{Material, RawModel as Model};
use skpwright::Release;
use written::*;

/// U+0001 and U+FFFE stand between the letters; [`CLEAN`] is what XML can
/// carry of it.
const DIRTY: &str = "a\u{1}b\u{fffe}c";
const CLEAN: &str = "abc";

/// Writes `file` as 2027 with the string `set` puts in the model, once as
/// XML can carry it and once with characters it cannot: the second write
/// reads back as the first and adds one note.
fn dropped_with_a_note(file: &str, set: impl Fn(&mut Model, &str), get: impl Fn(&Model) -> String) {
    let with = |s: &str| {
        let mut m = model(file);
        set(&mut m, s);
        let (bytes, notes) = write(&m, Release::R2027);
        (Model::parse(&bytes).unwrap(), notes)
    };
    let (plain_back, plain) = with(CLEAN);
    assert_eq!(get(&plain_back), CLEAN, "the string is written and read");
    let (back, notes) = with(DIRTY);
    assert_eq!(get(&back), CLEAN);
    assert_eq!(notes.len(), plain.len() + 1, "one note: {notes:?}");
    assert!(
        notes
            .iter()
            .any(|n| !plain.contains(n) && n.message().contains("character")),
        "the note names the characters: {notes:?}"
    );
}

#[test]
fn characters_dropped_from_a_style_description_are_noted() {
    dropped_with_a_note(
        "2027/n-base.skp",
        |m, s| m.styles[0].description = s.to_string(),
        |m| m.styles[0].description.clone(),
    );
}

#[test]
fn characters_dropped_from_an_environment_description_are_noted() {
    dropped_with_a_note(
        "2027/g-env.skp",
        |m, s| m.features.environments[0].description = s.to_string(),
        |m| m.features.environments[0].description.clone(),
    );
}

#[test]
fn characters_dropped_from_an_environment_ibl_filename_are_noted() {
    dropped_with_a_note(
        "2027/g-env.skp",
        |m, s| m.features.environments[0].ibl_filename = s.to_string(),
        |m| m.features.environments[0].ibl_filename.clone(),
    );
}

#[test]
fn characters_dropped_from_an_environment_image_file_name_are_noted() {
    dropped_with_a_note(
        "2027/g-env.skp",
        |m, s| m.features.environments[0].image.file_name = s.to_string(),
        |m| m.features.environments[0].image.file_name.clone(),
    );
}

#[test]
fn characters_dropped_from_a_slot_image_file_name_are_noted() {
    dropped_with_a_note(
        "2027/g-pbr-full.skp",
        |m, s| {
            let p = &mut m.features.material_pbr[0].1;
            p.metallic.as_mut().unwrap().file_name = s.to_string();
        },
        |m| {
            let p = &m.features.material_pbr[0].1;
            p.metallic.as_ref().unwrap().file_name.clone()
        },
    );
}

#[test]
fn characters_dropped_from_a_material_name_are_noted() {
    // The first material of the file.
    dropped_with_a_note(
        "2026/box-one-material.skp",
        |m, s| match &mut m.materials[0] {
            Material::Solid { name, .. } | Material::Textured { name, .. } => *name = s.to_string(),
        },
        |m| match &m.materials[0] {
            Material::Solid { name, .. } | Material::Textured { name, .. } => name.clone(),
        },
    );
}

/// The one watermark a person added to the file, in the view and in the
/// styles that list it.
fn set_watermarks(m: &mut Model, change: impl Fn(&mut skpwright::Watermark)) {
    let name = common::own_watermarks(&m.watermarks)[0].name.clone();
    for w in m
        .styles
        .iter_mut()
        .flat_map(|s| s.watermarks.iter_mut())
        .chain(m.watermarks.iter_mut())
    {
        if w.name == name {
            change(w);
        }
    }
}

#[test]
fn characters_dropped_from_a_watermark_source_file_are_noted() {
    dropped_with_a_note(
        "pairs/make2017-web/d17-wm-pos-9.skp",
        |m, s| set_watermarks(m, |w| w.source_file = s.to_string()),
        |m| common::own_watermarks(&m.watermarks)[0].source_file.clone(),
    );
}

/// A pattern's name is in `model.dat` too; its image's file name is in the
/// pattern's XML alone.
#[test]
fn characters_dropped_from_a_hatch_image_file_name_are_noted() {
    let textured = |m: &Model| {
        m.features
            .hatch_patterns
            .iter()
            .position(|h| h.texture.is_some())
            .expect("a pattern with an image")
    };
    dropped_with_a_note(
        "2027/i-hatch-texture.skp",
        |m, s| {
            let i = textured(m);
            let t = m.features.hatch_patterns[i].texture.as_mut().unwrap();
            t.file_name = s.to_string();
        },
        |m| {
            let h = &m.features.hatch_patterns[textured(m)];
            h.texture.as_ref().unwrap().file_name.clone()
        },
    );
}

/// Writes `m`, one style description of which holds one character XML
/// cannot carry, and checks that the note counts it once for each written
/// document that holds the description.
fn count_is_that_of_the_written_documents(mut m: Model) {
    m.styles[0].description = "q7z\u{1}w9k".to_string();
    let (bytes, notes) = write(&m, Release::R2027);
    let d = doc(&bytes);
    let written: usize = d
        .entry_names()
        .iter()
        .filter(|n| n.ends_with(".xml"))
        .map(|n| {
            let xml = String::from_utf8_lossy(d.entry(n).unwrap()).into_owned();
            xml.matches("q7zw9k").count()
        })
        .sum();
    assert!(written > 0, "the description is written");
    let note = notes
        .iter()
        .find(|n| n.message().contains("XML 1.0 cannot carry"))
        .unwrap_or_else(|| panic!("no note: {notes:?}"));
    let count: usize = note.message().split(' ').next().unwrap().parse().unwrap();
    assert_eq!(count, written, "{note}");
}

#[test]
fn the_note_counts_the_characters_of_written_documents_alone() {
    count_is_that_of_the_written_documents(model("2027/n-base.skp"));
}

/// The same after an edit of the current settings.
#[test]
fn the_note_counts_written_documents_alone_after_a_settings_edit() {
    let mut m = model("2027/n-base.skp");
    let view = m.rendering.as_mut().expect("rendering options");
    view.dashes = Some(!view.dashes.unwrap_or(true));
    view.section_fill = Some(view.section_fill != Some(true));
    count_is_that_of_the_written_documents(m);
}
