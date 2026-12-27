//! The two colors of a textured material across the two containers (spec
//! §8.1, §16.6).
//!
//! - A stream file has four bytes for the second color: `2017/image.skp`
//!   holds 112,112,112,136 in both places (0x2e2f and 0x2e34), and
//!   `2017/png-texture.skp` holds an alpha of 136 in the first (0x4513) and
//!   255 in the second (0x4518).
//! - An archive file has `colorRed/Green/Blue`, without an alpha, and the
//!   packed `avgColor`, with one: the `avgColor` of `2026/image.skp` and of
//!   `2026/png-texture.skp` is 0x88707070. So the alpha of the second color
//!   of an uncolorized texture has no place there; `trans` and `useTrans`
//!   hold the opacity, which is 1 for both.
//! - A stream file holds the tint of a colorized texture in both places and
//!   has no place for the average of the image: `2017/feature-pack.skp`
//!   holds 204,165,165 twice where `2026/feature-pack.skp` holds that color
//!   and an `avgColor` of 192,192,192.
#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::raw::{Material, RawModel};
use skpwright::unstable::ArchiveDocument;
use skpwright::{
    Container, Model, Note, NoteKind, OwnerId, Release, Subject, WriteEnv, WriteOptions,
};

fn options(release: Release) -> WriteOptions {
    WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked()
}

/// The bytes of a write and its notes of one kind.
fn written(m: &Model, release: Release, kind: NoteKind) -> (Vec<u8>, Vec<Note>) {
    let w = m
        .to_bytes(&options(release))
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    let notes = w.notes.into_iter().filter(|n| n.kind() == kind);
    (w.bytes, notes.collect())
}

fn releases(container: Container) -> impl Iterator<Item = Release> {
    Release::ALL
        .into_iter()
        .filter(move |r| r.container() == container)
}

fn file(name: &str) -> Model {
    Model::parse(&corpus_bytes(name)).unwrap()
}

/// The two colors of the textured material `name`, as stored.
fn colors(bytes: &[u8], name: &str) -> (Option<[u8; 4]>, Option<[u8; 4]>) {
    RawModel::parse(bytes)
        .unwrap()
        .materials
        .iter()
        .find_map(|m| match m {
            Material::Textured {
                name: n,
                avg_rgba,
                texture_avg_rgba,
                ..
            } if n == name => Some((*avg_rgba, *texture_avg_rgba)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no textured material {name}"))
}

/// The textured material of a committed file, with these two colors.
fn textured(name: &str, colorized: bool, first: [u8; 4], second: Option<[u8; 4]>) -> Material {
    let mut material = common::model("2017/png-texture.skp")
        .materials
        .into_iter()
        .find(|m| matches!(m, Material::Textured { .. }))
        .unwrap();
    let Material::Textured {
        name: n,
        avg_rgba,
        texture_avg_rgba,
        colorized: c,
        ..
    } = &mut material
    else {
        unreachable!()
    };
    *n = name.into();
    *avg_rgba = Some(first);
    *texture_avg_rgba = second;
    *c = colorized;
    material
}

fn with_materials(materials: Vec<Material>) -> Model {
    let mut raw = Model::new().as_raw().clone();
    raw.materials = materials;
    Model::from_raw(raw)
}

fn subject(m: &Model, name: &str) -> Subject {
    let id = m
        .materials()
        .find(|&id| m.material(id).unwrap().name() == name)
        .unwrap_or_else(|| panic!("no material {name}"));
    Subject::Owner(OwnerId::Material(id))
}

#[track_caller]
fn one(notes: &[Note], count: usize, release: Release) {
    assert_eq!(notes.len(), 1, "{release:?}: {notes:?}");
    assert_eq!(notes[0].count(), Some(count), "{release:?}: {notes:?}");
}

// -------------------------------------------- the alpha of the second color

#[test]
fn an_image_material_keeps_its_alpha_in_a_stream_file() {
    let m = file("2017/image.skp");
    let held = Some([112, 112, 112, 136]);
    assert_eq!(
        colors(&corpus_bytes("2017/image.skp"), "Image1"),
        (held, held)
    );
    for release in releases(Container::Stream) {
        let (bytes, notes) = written(&m, release, NoteKind::MaterialColorAlpha);
        assert_eq!(colors(&bytes, "Image1"), (held, held), "{release:?}");
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

/// The alpha of a colorized tint in the second place is a candidate: no
/// file witnesses a colorized texture whose tint has an alpha other than
/// 255.
#[test]
fn a_stream_write_holds_the_alpha_of_the_second_color() {
    let first = [10, 20, 30, 255];
    let second = [40, 50, 60, 136];
    // A colorized texture holds its tint, alpha and all, in both places.
    let tint = [70, 80, 90, 128];
    let m = with_materials(vec![
        textured("plain", false, first, Some(second)),
        textured("tinted", true, tint, Some(tint)),
    ]);
    for release in releases(Container::Stream) {
        let (bytes, notes) = written(&m, release, NoteKind::MaterialColorAlpha);
        assert_eq!(
            colors(&bytes, "plain"),
            (Some(first), Some(second)),
            "{release:?}"
        );
        assert_eq!(
            colors(&bytes, "tinted"),
            (Some(tint), Some(tint)),
            "{release:?}"
        );
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

#[test]
fn an_archive_write_notes_the_alpha_of_the_second_color() {
    let first = [10, 20, 30, 255];
    let m = with_materials(vec![textured(
        "plain",
        false,
        first,
        Some([40, 50, 60, 136]),
    )]);
    for release in releases(Container::Archive) {
        let (bytes, notes) = written(&m, release, NoteKind::MaterialColorAlpha);
        one(&notes, 1, release);
        assert_eq!(
            notes[0].subject(),
            Some(subject(&m, "plain")),
            "{release:?}"
        );
        assert_eq!(
            colors(&bytes, "plain"),
            (Some(first), Some([40, 50, 60, 255])),
            "{release:?}"
        );
    }
}

#[test]
fn the_alpha_note_counts_the_materials_that_lose_one() {
    let first = [10, 20, 30, 255];
    let m = with_materials(vec![
        textured("a", false, first, Some([40, 50, 60, 136])),
        textured("b", false, first, Some([40, 50, 60, 0])),
        textured("opaque", false, first, Some([40, 50, 60, 255])),
    ]);
    for release in releases(Container::Archive) {
        let (_, notes) = written(&m, release, NoteKind::MaterialColorAlpha);
        one(&notes, 2, release);
        assert_eq!(notes[0].subject(), None, "{release:?}");
    }
}

#[test]
fn one_material_that_loses_an_alpha_is_the_subject_colorized_or_not() {
    let opaque = [10, 20, 30, 255];
    let clear = [10, 20, 30, 128];
    let plain = with_materials(vec![textured("same", false, opaque, Some(clear))]);
    let tinted = with_materials(vec![textured("same", true, clear, Some(clear))]);
    for release in releases(Container::Archive) {
        let [a, b] = [&plain, &tinted].map(|m| {
            let (_, notes) = written(m, release, NoteKind::MaterialColorAlpha);
            one(&notes, 1, release);
            assert_eq!(
                notes[0].subject(),
                Some(subject(m, "same")),
                "{release:?}: {notes:?}"
            );
            notes[0].message().to_string()
        });
        assert_eq!(a, b, "{release:?}");
    }
}

#[test]
fn two_materials_of_either_kind_that_lose_an_alpha_give_no_subject() {
    let clear = [10, 20, 30, 128];
    let m = with_materials(vec![
        textured("plain", false, [10, 20, 30, 255], Some(clear)),
        textured("tinted", true, clear, Some(clear)),
    ]);
    for release in releases(Container::Archive) {
        let (_, notes) = written(&m, release, NoteKind::MaterialColorAlpha);
        one(&notes, 2, release);
        assert_eq!(notes[0].subject(), None, "{release:?}");
    }
}

// ------------------------------------- a textured material without an image

/// It is written to a stream file as a solid, whose alpha byte is the
/// opacity's (§8.1), truncated.
#[test]
fn a_material_without_an_image_takes_its_alpha_byte_from_the_opacity() {
    for (colorized, second) in [
        (false, Some([40, 50, 60, 136])),
        (false, None),
        (true, Some([40, 50, 60, 136])),
    ] {
        for (opaque, byte) in [(1.0, 255), (0.5, 127)] {
            let mut material = textured("bare", colorized, [40, 50, 60, 136], second);
            let Material::Textured {
                image_bytes,
                opacity,
                ..
            } = &mut material
            else {
                unreachable!()
            };
            *image_bytes = None;
            *opacity = opaque;
            let m = with_materials(vec![material]);
            for release in releases(Container::Stream) {
                let (bytes, _) = written(&m, release, NoteKind::MaterialWithoutImage);
                let what = format!("{release:?} {colorized} {second:?} {opaque}");
                let rgba = RawModel::parse(&bytes)
                    .unwrap()
                    .materials
                    .iter()
                    .find_map(|m| match m {
                        Material::Solid { name, rgba, .. } if name == "bare" => Some(*rgba),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{what}: no solid"));
                assert_eq!(rgba, [40, 50, 60, byte], "{what}");
            }
        }
    }
}

/// `2017/png-texture.skp` holds an alpha only in the first color, which
/// `avgColor` has a place for.
#[test]
fn an_opaque_second_color_gives_no_alpha_note() {
    let m = file("2017/png-texture.skp");
    for release in releases(Container::Archive) {
        let (_, notes) = written(&m, release, NoteKind::MaterialColorAlpha);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

#[test]
fn an_image_material_written_to_the_archive_container_notes_its_alpha() {
    let m = file("2017/image.skp");
    let (bytes, notes) = written(&m, Release::R2026, NoteKind::MaterialColorAlpha);
    one(&notes, 1, Release::R2026);
    assert_eq!(notes[0].subject(), Some(subject(&m, "Image1")));
    assert_eq!(
        colors(&bytes, "Image1"),
        (Some([112, 112, 112, 136]), Some([112, 112, 112, 255]))
    );
}

// ------------------------------------- a colorized texture's image average

#[test]
fn a_colorized_material_written_to_the_stream_container_notes_its_average() {
    let m = file("2026/feature-pack.skp");
    let tint = [204, 165, 165];
    let rgb = |c: Option<[u8; 4]>| c.map(|c| [c[0], c[1], c[2]]);
    for release in releases(Container::Stream) {
        let (bytes, notes) = written(&m, release, NoteKind::TextureAverageColor);
        let (first, second) = colors(&bytes, "*1");
        assert_eq!(
            (rgb(first), rgb(second)),
            (Some(tint), Some(tint)),
            "{release:?}"
        );
        one(&notes, 1, release);
    }
}

/// Nothing is lost where the model holds no average apart from the tint:
/// the stream twin of the file above, and a material built that way.
#[test]
fn a_colorized_material_without_an_average_of_its_own_gives_no_note() {
    let tint = [70, 80, 90, 255];
    let built = with_materials(vec![
        textured("equal", true, tint, Some(tint)),
        textured("absent", true, tint, None),
        // Not colorized: the two colors both have a place.
        textured("plain", false, tint, Some([1, 2, 3, 255])),
    ]);
    for m in [file("2017/feature-pack.skp"), built] {
        for release in releases(Container::Stream) {
            let (_, notes) = written(&m, release, NoteKind::TextureAverageColor);
            assert!(notes.is_empty(), "{release:?}: {notes:?}");
        }
    }
}

/// A stream file whose two places of a colorized texture differ has its own
/// second place written back. No file holds such a pair: the second place of
/// `*1` in `2017/feature-pack.skp` (0x120c8) is changed here.
#[test]
fn a_stream_second_place_of_a_colorized_texture_is_written_as_held() {
    let mut bytes = corpus_bytes("2017/feature-pack.skp");
    let tint = [204, 165, 165, 255];
    let second = [1, 2, 3, 136];
    assert_eq!(bytes[0x120c3..0x120c7], tint);
    assert_eq!(bytes[0x120c8..0x120cc], tint);
    bytes[0x120c8..0x120cc].copy_from_slice(&second);
    let held = (Some(tint), Some(second));
    assert_eq!(colors(&bytes, "*1"), held, "the patched source");
    let m = Model::parse(&bytes).unwrap();
    for kind in [NoteKind::TextureAverageColor, NoteKind::MaterialColorAlpha] {
        let (out, notes) = written(&m, Release::R2017, kind);
        assert_eq!(colors(&out, "*1"), held);
        assert!(notes.is_empty(), "{notes:?}");
    }
}

// --------------------------------- a material without the color attributes

/// `2026/house.skp` with the color attributes taken off the document of
/// `[Wood Floor Light]`, a textured material whose `avgColor` is
/// 203,176,126.
fn without_color_attributes() -> Vec<u8> {
    let mut d = ArchiveDocument::open(&corpus_bytes("2026/house.skp")).unwrap();
    let (name, mut xml) = d
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with("materials/") && n.ends_with("/material.xml"))
        .map(|n| {
            let xml = String::from_utf8(d.entry(n).unwrap().to_vec()).unwrap();
            (n.to_string(), xml)
        })
        .find(|(_, xml)| xml.contains("name=\"[Wood Floor Light]\""))
        .expect("the material");
    for attribute in [
        " colorRed=\"204\"",
        " colorGreen=\"176\"",
        " colorBlue=\"127\"",
    ] {
        assert!(xml.contains(attribute), "{xml}");
        xml = xml.replace(attribute, "");
    }
    d.set_entry(&name, xml.into_bytes());
    d.write().unwrap()
}

#[test]
fn a_material_without_color_attributes_reads_no_second_color() {
    let bytes = without_color_attributes();
    let average = Some([203, 176, 126, 255]);
    assert_eq!(colors(&bytes, "[Wood Floor Light]"), (average, None));
    let m = Model::parse(&bytes).unwrap();
    for release in releases(Container::Archive) {
        let (bytes, _) = written(&m, release, NoteKind::MaterialColorAlpha);
        assert_eq!(
            colors(&bytes, "[Wood Floor Light]"),
            (average, average),
            "{release:?}"
        );
    }
}

/// `2026/feature-pack.skp` with the color attributes taken off the document
/// of `*1`, a colorized texture (`type="2"`) of color 204,165,165; with
/// `averaged` false, its `avgColor` too.
fn colorized_without_color_attributes(averaged: bool) -> Vec<u8> {
    let mut d = ArchiveDocument::open(&corpus_bytes("2026/feature-pack.skp")).unwrap();
    let (name, mut xml) = d
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with("materials/") && n.ends_with("/material.xml"))
        .map(|n| {
            let xml = String::from_utf8(d.entry(n).unwrap().to_vec()).unwrap();
            (n.to_string(), xml)
        })
        .find(|(_, xml)| xml.contains("name=\"*1\""))
        .expect("the material");
    assert!(xml.contains("type=\"2\""), "{xml}");
    for attribute in [
        " colorRed=\"204\"",
        " colorGreen=\"165\"",
        " colorBlue=\"165\"",
    ] {
        assert!(xml.contains(attribute), "{xml}");
        xml = xml.replace(attribute, "");
    }
    if !averaged {
        let (head, rest) = xml.split_once(" avgColor=\"").expect("avgColor");
        xml = format!("{head}{}", rest.split_once('"').unwrap().1);
    }
    d.set_entry(&name, xml.into_bytes());
    d.write().unwrap()
}

#[test]
fn a_colorized_material_without_color_attributes_reads_no_color() {
    let average = Some([192, 192, 192, 255]);
    let bytes = colorized_without_color_attributes(true);
    assert_eq!(colors(&bytes, "*1"), (None, average));
    let bytes = colorized_without_color_attributes(false);
    assert_eq!(colors(&bytes, "*1"), (None, None));
}

/// With `avgColor` and no color attributes, the average of the image is
/// still one a stream file drops.
#[test]
fn a_colorized_material_with_only_an_average_notes_it_on_a_stream_write() {
    let m = Model::parse(&colorized_without_color_attributes(true)).unwrap();
    for release in releases(Container::Stream) {
        let (_, notes) = written(&m, release, NoteKind::TextureAverageColor);
        one(&notes, 1, release);
    }
}

#[test]
fn a_colorized_material_with_no_color_or_average_gives_no_average_note() {
    let m = Model::parse(&colorized_without_color_attributes(false)).unwrap();
    for release in releases(Container::Stream) {
        let (_, notes) = written(&m, release, NoteKind::TextureAverageColor);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

// ------------------------------------------------- the alpha of a solid

/// A solid's material document has no alpha: `third-party/theater-2026.skp`
/// holds `trans="0.5" useTrans="1"` for the glass whose stream record holds
/// an alpha byte of 255. A byte the opacity does not give is noted.
fn notes_one_solid(source: &str, name: &str, releases: impl Iterator<Item = Release>) {
    let m = file(source);
    for release in releases {
        let (_, notes) = written(&m, release, NoteKind::MaterialColorAlpha);
        one(&notes, 1, release);
        assert_eq!(notes[0].subject(), Some(subject(&m, name)), "{release:?}");
    }
}

#[test]
fn a_solid_alpha_is_noted_in_an_archive_write() {
    notes_one_solid(
        "third-party/theater-2017.skp",
        "[Translucent_Glass_Gray]",
        releases(Container::Archive),
    );
}

#[test]
fn a_solid_alpha_of_a_2013_file_is_noted_in_an_archive_write() {
    notes_one_solid(
        "2013/annotation-order.skp",
        "*4",
        std::iter::once(Release::R2026),
    );
}

/// A solid with this alpha byte at this opacity.
fn solid(name: &str, opacity: f64, alpha: u8) -> Material {
    Material::Solid {
        name: name.into(),
        rgba: [10, 20, 30, alpha],
        opacity,
        colorize_type: 0,
    }
}

#[test]
fn solids_that_hold_the_byte_of_their_opacity_give_no_alpha_note() {
    let built = with_materials(vec![solid("whole", 1.0, 255), solid("half", 0.5, 127)]);
    for m in [
        file("2017/box.skp"),
        file("third-party/theater-2026.skp"),
        built,
    ] {
        for release in releases(Container::Archive) {
            let (_, notes) = written(&m, release, NoteKind::MaterialColorAlpha);
            assert!(notes.is_empty(), "{release:?}: {notes:?}");
        }
    }
}

#[test]
fn an_edited_opacity_gives_no_solid_alpha_note() {
    let mut m = file("third-party/theater-2017.skp");
    let id = (m.materials())
        .find(|&i| m.material(i).unwrap().name() == "[Translucent_Glass_Gray]")
        .unwrap();
    m.material_mut(id).unwrap().set_opacity(0.3).unwrap();
    for release in releases(Container::Archive) {
        let (_, notes) = written(&m, release, NoteKind::MaterialColorAlpha);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

/// One note counts the solids and the textured materials together.
#[test]
fn solid_and_textured_alphas_are_counted_in_one_note() {
    let clear = [10, 20, 30, 128];
    let solids = with_materials(vec![solid("a", 1.0, 100), solid("b", 0.5, 255)]);
    let mixed = with_materials(vec![
        textured("plain", false, [10, 20, 30, 255], Some(clear)),
        solid("a", 1.0, 100),
    ]);
    for m in [solids, mixed] {
        for release in releases(Container::Archive) {
            let (_, notes) = written(&m, release, NoteKind::MaterialColorAlpha);
            one(&notes, 2, release);
            assert_eq!(notes[0].subject(), None, "{release:?}");
        }
    }
}

/// The stream writer writes the byte the model holds, whatever the opacity.
#[test]
fn a_solid_writes_the_alpha_byte_it_holds_to_a_stream_file() {
    let m = with_materials(vec![solid("a", 1.0, 100), solid("b", 0.5, 255)]);
    for release in releases(Container::Stream) {
        let (bytes, _) = written(&m, release, NoteKind::MaterialColorAlpha);
        let held: Vec<u8> = (RawModel::parse(&bytes).unwrap().materials.iter())
            .filter_map(|m| match m {
                Material::Solid { rgba, .. } => Some(rgba[3]),
                _ => None,
            })
            .collect();
        assert_eq!(held, [100, 255], "{release:?}");
    }
}

/// The note on a texture without its image says where the color's alpha
/// is not kept.
#[test]
fn the_note_on_a_texture_without_its_image_names_the_lost_alpha() {
    for (alpha, lost) in [(128, true), (255, false)] {
        let color = [40, 50, 60, alpha];
        let mut material = textured("bare", false, color, Some(color));
        let Material::Textured { image_bytes, .. } = &mut material else {
            unreachable!()
        };
        *image_bytes = None;
        let m = with_materials(vec![material]);
        for release in releases(Container::Stream) {
            let (_, notes) = written(&m, release, NoteKind::MaterialWithoutImage);
            let said = notes[0].message().contains("alpha");
            assert_eq!(said, lost, "{release:?}: {}", notes[0].message());
        }
    }
}
