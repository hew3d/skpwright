//! A material stores a transparency and a use-transparency flag (spec §8.1,
//! §16.6: `opacity` and `use_opacity` of a stream file, `trans` and
//! `useTrans` of a 2021+ one, one value in each), and a stream solid an
//! alpha byte. The public opacity does not show what is stored while the
//! flag is clear, nor past four places. Both are written back as read, in
//! either container, while the material's name, color and opacity are as
//! read; an edited material writes the values derived from the model.
//!
//! The materials, by what they store:
//! - 0.5, flag clear (the common case): 17 of
//!   `corpus/third-party/theater-2017.skp`, 4 of
//!   `corpus/2013/annotation-order.skp`.
//! - 0.0, flag clear: 10 of the theater.
//! - 0.0, flag set: `Image1` of `corpus/2017/image.skp` and of
//!   `corpus/2026/image.skp`.
//! - 0.52000001072883606, flag set: `[Translucent Glass Tinted]` of
//!   `corpus/2017/house.skp` and of `corpus/2026/house.skp` (0x1271b).
//!   The 2026 file's write at its own release is
//!   `translucent_material_keeps_its_trans` of `material_losses.rs`.
//! - 0.5, flag set, alpha byte 255 and not the 127 of the opacity:
//!   `[Translucent_Glass_Gray]` of the theater, `*4` of
//!   `annotation-order.skp`.
#![cfg(feature = "unstable")]

mod common;

use std::collections::BTreeMap;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::{
    CarriedFamily, Color, Container, MaterialMut, Model, Note, NoteKind, PbrMaterial, Release,
    WriteEnv, WriteOptions,
};

const THEATER: &str = "third-party/theater-2017.skp";
const THEATER_2026: &str = "third-party/theater-2026.skp";
const ORDER: &str = "2013/annotation-order.skp";
const IMAGE: &str = "2017/image.skp";
const IMAGE_2026: &str = "2026/image.skp";
const HOUSE: &str = "2017/house.skp";
const HOUSE_2026: &str = "2026/house.skp";

const THEATER_HALF: &[&str] = &[
    "black",
    "<Beige>1",
    "<LightGray>",
    "[0135_DarkGray]",
    "96,96,96",
    "jean blue",
    "<Charcoal>",
    "<Black>",
    "<DarkGoldenrod>",
    "<Brown>",
    "*1",
    "*2",
    "<Gainsboro>",
    "*9",
    "<SlateGray>",
    "<Gold>",
    "<Beige>3",
];
const THEATER_ZERO: &[&str] = &[
    "Sierra",
    "[Wood_Cherry_Original]",
    "Stone White",
    "Medium Bronze",
    "Bahama Brown",
    "Pebble Gray",
    "Cashmere",
    "<Gray6>",
    "<Redwood>",
    "[Metal_Rough]",
];
const ORDER_HALF: &[&str] = &["*2", "*1", "*3", "Image1"];
const HOUSE_GLASS: &str = "[Translucent Glass Tinted]";
/// The stored value of the glass, past the four places of its opacity.
const GLASS_TRANS: f64 = 0.520_000_010_728_836_1;

/// What a written material record holds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Stored {
    transparency: f64,
    flag: i128,
    /// The alpha byte, which only a stream file holds.
    alpha: Option<i128>,
}

fn number(v: &LeafValue) -> f64 {
    match v {
        LeafValue::Float(f) => *f,
        LeafValue::Int(i) => *i as f64,
        other => panic!("not a number: {other:?}"),
    }
}

/// The stored values of every material of a file, by name.
fn stored(bytes: &[u8]) -> BTreeMap<String, Stored> {
    let mut by_owner: BTreeMap<u32, (Option<String>, Stored)> = BTreeMap::new();
    for leaf in leaves(bytes).expect("leaves") {
        let field = (leaf.path.strip_prefix("Material17.")).or_else(|| {
            leaf.path
                .split_once("materialDocument/material@")
                .map(|p| p.1)
        });
        let (Some(field), Some(owner)) = (field, leaf.owner) else {
            continue;
        };
        let (name, s) = by_owner.entry(owner).or_default();
        match (field, &leaf.value) {
            ("name", LeafValue::Str(v)) => *name = Some(v.clone()),
            ("opacity" | "trans", v) => s.transparency = number(v),
            ("use_opacity" | "useTrans", LeafValue::Int(v)) => s.flag = *v,
            ("rgba[3]", LeafValue::Int(v)) => s.alpha = Some(*v),
            _ => {}
        }
    }
    by_owner
        .into_values()
        .filter_map(|(name, s)| Some((name?, s)))
        .collect()
}

fn of<'a>(all: &'a BTreeMap<String, Stored>, name: &str) -> &'a Stored {
    all.get(name)
        .unwrap_or_else(|| panic!("no material {name}"))
}

fn read(file: &str) -> Model {
    Model::parse(&corpus_bytes(file)).unwrap()
}

fn release_of(file: &str) -> Release {
    read(file).release().expect("a release")
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    let written = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (written.bytes, written.notes)
}

/// The transparency and flag of `names` in `file` are those given, and a
/// write at `release` holds them; `alpha` is compared too when both sides
/// have the byte.
fn keeps(file: &str, release: Release, names: &[&str], transparency: f64, flag: i128) {
    let source = stored(&corpus_bytes(file));
    let written = stored(&write(&read(file), release).0);
    let mut lost = Vec::new();
    for name in names {
        let want = of(&source, name);
        assert_eq!(
            (want.transparency, want.flag),
            (transparency, flag),
            "{file}: {name} as read"
        );
        let got = of(&written, name);
        if (got.transparency.to_bits(), got.flag) != (want.transparency.to_bits(), want.flag) {
            lost.push(format!("{name}: {want:?} -> {got:?}"));
        }
    }
    assert!(lost.is_empty(), "{file}, {release:?}: {lost:#?}");
}

fn keeps_alpha(file: &str, name: &str) {
    let source = stored(&corpus_bytes(file));
    let want = of(&source, name);
    assert_eq!(
        (want.transparency, want.flag, want.alpha),
        (0.5, 1, Some(255)),
        "{file}: {name} as read"
    );
    let written = stored(&write(&read(file), release_of(file)).0);
    assert_eq!(of(&written, name), want, "{file}: {name}");
}

fn own(file: &str, names: &[&str], transparency: f64, flag: i128) {
    keeps(file, release_of(file), names, transparency, flag);
}

// ------------------------------------------------- as read, own release

#[test]
fn theater_keeps_an_unused_half() {
    own(THEATER, THEATER_HALF, 0.5, 0);
}

#[test]
fn a_2013_file_keeps_an_unused_half() {
    own(ORDER, ORDER_HALF, 0.5, 0);
}

#[test]
fn theater_keeps_an_unused_zero() {
    own(THEATER, THEATER_ZERO, 0.0, 0);
}

#[test]
fn image_keeps_its_flag_on_zero() {
    own(IMAGE, &["Image1"], 0.0, 1);
}

#[test]
fn the_2026_image_keeps_its_flag_on_zero() {
    own(IMAGE_2026, &["Image1"], 0.0, 1);
}

#[test]
fn house_keeps_its_exact_transparency() {
    own(HOUSE, &[HOUSE_GLASS], GLASS_TRANS, 1);
}

#[test]
fn theater_keeps_the_alpha_byte_of_its_glass() {
    keeps_alpha(THEATER, "[Translucent_Glass_Gray]");
}

#[test]
fn a_2013_file_keeps_the_alpha_byte_of_its_glass() {
    keeps_alpha(ORDER, "*4");
}

// --------------------------------------------- as read, other container

#[test]
fn a_conversion_to_2026_keeps_the_unused_transparencies() {
    keeps(THEATER, Release::R2026, THEATER_HALF, 0.5, 0);
    keeps(THEATER, Release::R2026, THEATER_ZERO, 0.0, 0);
}

#[test]
fn a_conversion_to_2026_keeps_the_flag_on_zero() {
    keeps(IMAGE, Release::R2026, &["Image1"], 0.0, 1);
}

#[test]
fn a_conversion_to_2026_keeps_the_exact_transparency() {
    keeps(HOUSE, Release::R2026, &[HOUSE_GLASS], GLASS_TRANS, 1);
}

#[test]
fn a_conversion_to_2017_keeps_the_unused_transparencies() {
    keeps(THEATER_2026, Release::R2017, &["black"], 0.5, 0);
    keeps(THEATER_2026, Release::R2017, &["Sierra"], 0.0, 0);
}

#[test]
fn a_conversion_to_2017_keeps_the_flag_on_zero() {
    keeps(IMAGE_2026, Release::R2017, &["Image1"], 0.0, 1);
}

#[test]
fn a_conversion_to_2017_keeps_the_exact_transparency() {
    keeps(HOUSE_2026, Release::R2017, &[HOUSE_GLASS], GLASS_TRANS, 1);
}

// --------------------------------------------------------------- edited

/// The cases, one material each.
const CASES: [(&str, &str); 8] = [
    (THEATER, "black"),
    (THEATER, "Sierra"),
    (ORDER, "*2"),
    (IMAGE, "Image1"),
    (IMAGE_2026, "Image1"),
    (HOUSE, HOUSE_GLASS),
    (HOUSE_2026, HOUSE_GLASS),
    (THEATER, "[Translucent_Glass_Gray]"),
];

fn edited(file: &str, name: &str, edit: impl FnOnce(&mut MaterialMut<'_>)) -> Model {
    let mut m = read(file);
    let id = m
        .materials()
        .find(|&i| m.material(i).unwrap().name() == name)
        .unwrap_or_else(|| panic!("{file}: no material {name}"));
    edit(&mut m.material_mut(id).unwrap());
    m
}

/// The count of the note of the material sources.
fn replaced(notes: &[Note]) -> usize {
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::MaterialSource);
    let found: Vec<_> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(found.len() <= 1, "{found:?}");
    found.first().map_or(0, |n| n.count().expect("a count"))
}

#[test]
fn an_edited_opacity_writes_the_derived_values() {
    for (file, name) in CASES {
        let m = edited(file, name, |mat| mat.set_opacity(0.3).unwrap());
        let got = stored(&write(&m, release_of(file)).0);
        let got = of(&got, name);
        assert_eq!(
            (got.transparency, got.flag),
            (1.0 - 0.3, 1),
            "{file}: {name}"
        );
        // A stream solid's alpha byte follows the opacity.
        if name == "[Translucent_Glass_Gray]" || name == "black" {
            assert_eq!(got.alpha, Some(76), "{file}: {name}");
        }
    }
}

#[test]
fn an_edited_opacity_is_noted() {
    for (file, name) in CASES {
        let m = edited(file, name, |mat| mat.set_opacity(0.3).unwrap());
        let notes = write(&m, release_of(file)).1;
        assert_eq!(replaced(&notes), 1, "{file}: {name}");
    }
}

/// The stored values belong to the material's name and color too.
#[test]
fn a_renamed_or_recolored_material_writes_the_derived_values() {
    let recolored = |mat: &mut MaterialMut<'_>| {
        mat.set_color(Color {
            r: 1,
            g: 2,
            b: 3,
            a: 255,
        })
        .unwrap();
    };
    let renamed = |mat: &mut MaterialMut<'_>| mat.set_name("Renamed").unwrap();
    for (name, m) in [
        ("Sierra", edited(THEATER, "Sierra", recolored)),
        ("Renamed", edited(THEATER, "Sierra", renamed)),
    ] {
        let got = stored(&write(&m, release_of(THEATER)).0);
        let got = of(&got, name);
        assert_eq!((got.transparency, got.flag), (1.0, 0), "{name}");
    }
}

/// Acceptance: a stored source value other than the default is written
/// back while its material is as read, and counted once when a rename
/// replaces it.
#[test]
fn a_renamed_material_counts_its_replaced_source_value() {
    let release = release_of(THEATER);
    // The writer derives (1.0, 0) for this material.
    let source = *of(&stored(&corpus_bytes(THEATER)), "Sierra");
    assert_eq!((source.transparency, source.flag), (0.0, 0), "as read");

    let (out, notes) = write(&read(THEATER), release);
    assert_eq!(replaced(&notes), 0, "{notes:?}");
    assert_eq!(*of(&stored(&out), "Sierra"), source);

    let m = edited(THEATER, "Sierra", |mat| mat.set_name("Renamed").unwrap());
    let (out, notes) = write(&m, release);
    assert_eq!(replaced(&notes), 1, "{notes:?}");
    let got = stored(&out);
    let got = of(&got, "Renamed");
    assert_eq!((got.transparency, got.flag), (1.0, 0));
}

#[test]
fn an_edit_leaves_the_other_materials_as_read() {
    let m = edited(THEATER, "Sierra", |mat| mat.set_opacity(0.3).unwrap());
    let got = stored(&write(&m, release_of(THEATER)).0);
    assert_eq!(of(&got, "black").transparency, 0.5);
    assert_eq!(of(&got, "Stone White").transparency, 0.0);
}

// ----------------------------- a stream solid's alpha byte is the model's

const GLASS: &str = "[Translucent_Glass_Gray]";

/// The alpha byte written for `name` and the one the written file reads as.
fn alpha(bytes: &[u8], name: &str) -> (Option<i128>, u8) {
    let m = Model::parse(bytes).unwrap();
    let id = (m.materials())
        .find(|&i| m.material(i).unwrap().name() == name)
        .unwrap_or_else(|| panic!("no material {name}"));
    let a = m.material(id).unwrap().color().a;
    (of(&stored(bytes), name).alpha, a)
}

fn stream_releases() -> impl Iterator<Item = Release> {
    (Release::ALL.into_iter()).filter(|r| r.container() == Container::Stream)
}

/// The theater's glass after `edit`, at every stream release, holds the 255
/// it was read with and no note counts its alpha.
fn glass_keeps_255(name: &str, edit: impl FnOnce(&mut MaterialMut<'_>)) {
    let m = edited(THEATER, GLASS, edit);
    for release in stream_releases() {
        let (bytes, notes) = write(&m, release);
        assert_eq!(alpha(&bytes, name), (Some(255), 255), "{release:?}");
        assert_eq!(replaced(&notes), 0, "{release:?}: {notes:?}");
        let lost: Vec<_> = (notes.iter())
            .filter(|n| n.kind() == NoteKind::MaterialColorAlpha)
            .collect();
        assert!(lost.is_empty(), "{release:?}: {lost:?}");
    }
}

#[test]
fn a_renamed_solid_keeps_its_alpha_byte() {
    glass_keeps_255("Glass", |mat| mat.set_name("Glass").unwrap());
}

#[test]
fn a_recolored_solid_keeps_its_alpha_byte() {
    glass_keeps_255(GLASS, |mat| {
        let color = Color {
            r: 1,
            g: 2,
            b: 3,
            a: 255,
        };
        mat.set_color(color).unwrap();
    });
}

#[test]
fn an_edited_opacity_gives_the_solid_its_byte() {
    let m = edited(THEATER, GLASS, |mat| mat.set_opacity(0.3).unwrap());
    for release in stream_releases() {
        let bytes = write(&m, release).0;
        assert_eq!(alpha(&bytes, GLASS), (Some(76), 76), "{release:?}");
    }
}

// -------------------------------------- a stored opacity that is no number

/// `2013/annotation-order.skp` with the unused opacity of `*2` (flag clear,
/// 0.5 at 0xc7e2) replaced.
fn unused_opacity(value: f64) -> Model {
    let mut bytes = corpus_bytes(ORDER);
    assert_eq!(bytes[0xc7e2..0xc7ea], 0.5f64.to_le_bytes());
    bytes[0xc7e2..0xc7ea].copy_from_slice(&value.to_le_bytes());
    let got = stored(&bytes);
    let got = of(&got, "*2");
    assert_eq!(
        (got.transparency.to_bits(), got.flag),
        (value.to_bits(), 0),
        "the patched source"
    );
    Model::parse(&bytes).unwrap()
}

#[test]
fn a_non_finite_opacity_is_derived_and_counted_in_an_archive_write() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let m = unused_opacity(value);
        for release in [Release::R2021, Release::R2026, Release::R2027] {
            let (bytes, notes) = write(&m, release);
            let got = stored(&bytes);
            let got = of(&got, "*2");
            assert_eq!(
                (got.transparency, got.flag),
                (1.0, 0),
                "{value}, {release:?}"
            );
            assert_eq!(replaced(&notes), 1, "{value}, {release:?}: {notes:?}");
        }
    }
}

#[test]
fn a_non_finite_opacity_is_written_as_read_at_the_files_release() {
    for value in [f64::NAN, f64::INFINITY] {
        let (bytes, notes) = write(&unused_opacity(value), release_of(ORDER));
        let got = stored(&bytes);
        assert_eq!(of(&got, "*2").transparency.to_bits(), value.to_bits());
        assert_eq!(replaced(&notes), 0, "{value}: {notes:?}");
    }
}

// ---------------------------- against a physically based entry's own value

/// The theater with physically based properties given to `black`, which
/// stores 0.5 with the flag clear.
fn physically_based(trans_unused: Option<f64>) -> Model {
    edited(THEATER, "black", |mat| {
        let pbr = PbrMaterial {
            metallic_factor: 0.2,
            trans_unused,
            ..Default::default()
        };
        mat.set_pbr(Some(pbr)).unwrap();
    })
}

/// An archive write takes the entry's value, an absent one being 1.
#[test]
fn a_physically_based_value_wins_in_an_archive_write() {
    for (unused, want) in [(None, 1.0), (Some(0.25), 0.25)] {
        let (bytes, notes) = write(&physically_based(unused), Release::R2027);
        let got = stored(&bytes);
        let got = of(&got, "black");
        assert_eq!((got.transparency, got.flag), (want, 0), "{unused:?}");
        assert_eq!(replaced(&notes), 1, "{unused:?}: {notes:?}");
    }
}

/// A stream file has no place for the entry, so the stored value stays.
#[test]
fn a_stream_write_keeps_the_stored_value_beside_a_physically_based_entry() {
    for unused in [None, Some(0.25)] {
        let m = physically_based(unused);
        for release in stream_releases() {
            let (bytes, notes) = write(&m, release);
            let got = stored(&bytes);
            let got = of(&got, "black");
            assert_eq!(
                (got.transparency, got.flag),
                (0.5, 0),
                "{unused:?}, {release:?}"
            );
            assert_eq!(replaced(&notes), 0, "{unused:?}, {release:?}: {notes:?}");
        }
    }
}
