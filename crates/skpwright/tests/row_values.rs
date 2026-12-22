//! Values a row of the build table gives a file whose model says nothing of
//! them: the header label of a 2026 or 2027 write, meta `0x70` at 2025, the
//! option sets and the color of the line styles.

mod common;
mod written;

use common::model;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build, Record, Revision};
use skpwright::Release;
use written::*;

const ARCHIVE: [Release; 7] = [
    Release::R2021,
    Release::R2022,
    Release::R2023,
    Release::R2024,
    Release::R2025,
    Release::R2026,
    Release::R2027,
];

#[test]
fn a_write_at_revision_17_takes_the_rows_label() {
    // A desktop save at revision 17, so that the web entry has to be
    // appended.
    let mut m = model("2025/genuine_scenes_2025.skp");
    assert_eq!(m.revision(), Some(17));
    let saved = m.save_history().len();
    assert_ne!(m.save_history().last().unwrap().app, "SketchUp Web");
    // The label of a desktop build of 26 that has no row of its own.
    m.version = "{26.2.242}".to_string();
    for target in [
        ArchiveTarget::ByContent,
        ArchiveTarget::Revision(Revision::R17),
    ] {
        let (bytes, _) = m.to_archive_with(target, env()).unwrap();
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(back.version, "{26.2.0}", "{target:?}");
        assert_eq!(meta_field(&bytes, 0x75), b"26.2.0", "{target:?}");
        assert_eq!(back.save_history().len(), saved + 1, "{target:?}");
        assert_eq!(
            back.save_history().last().unwrap().app,
            "SketchUp Web",
            "{target:?}"
        );
    }
}

#[test]
fn a_write_for_2025_holds_1_in_meta_70() {
    let (bytes, _) = write(&model("2017/box.skp"), Release::R2025);
    assert_eq!(meta_field(&bytes, 0x70), [1]);
}

/// The option sets as (name, payload of `0x61ac`), in file order.
fn option_sets(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let w = root(bytes);
    let list = only(
        only(only(&w, 0x0200, "options"), 0x61A8, "options"),
        0x61A9,
        "options",
    );
    kids(list)
        .iter()
        .filter(|s| s.tag == 0x61AA)
        .map(|s| {
            let pairs: &Record = only(s, 0x61AC, "option set");
            let mut payload = Vec::new();
            pairs.write_into(&mut payload);
            (only(s, 0x61AB, "option set").text(), payload)
        })
        .collect()
}

fn set_names(sets: &[(String, Vec<u8>)]) -> Vec<&str> {
    sets.iter().map(|s| s.0.as_str()).collect()
}

fn assert_five_sets(release: Release, order: [&str; 5]) {
    let m = model("2017/box.skp");
    let (bytes, _) = write(&m, release);
    let sets = option_sets(&bytes);
    assert_eq!(set_names(&sets), order, "{release:?}");
    let (four, _) = write(&m, Release::R2026);
    let four = option_sets(&four);
    for (name, payload) in &sets {
        match four.iter().find(|s| &s.0 == name) {
            // The keys and values of the other sets do not change.
            Some(s) => assert_eq!(payload, &s.1, "{release:?} {name}"),
            // Empty: the header of `0x61ac` and nothing else.
            None => assert_eq!(payload.len(), 6, "{release:?} {name}"),
        }
    }
    assert_eq!(Model::parse(&bytes).unwrap().diagnostics, vec![]);
}

#[test]
fn a_2025_file_of_a_model_with_no_options_holds_five_sets() {
    assert_five_sets(
        Release::R2025,
        [
            "UnitsOptions",
            "PageOptions",
            "SlideshowOptions",
            "NamedOptions",
            "PrintOptions",
        ],
    );
}

#[test]
fn a_2027_file_of_a_model_with_no_options_holds_five_sets() {
    assert_five_sets(
        Release::R2027,
        [
            "NamedOptions",
            "PageOptions",
            "PrintOptions",
            "SlideshowOptions",
            "UnitsOptions",
        ],
    );
}

const WEB_ORDER: [&str; 4] = [
    "PageOptions",
    "NamedOptions",
    "SlideshowOptions",
    "UnitsOptions",
];

/// The desktop rows of 21 to 24 write five sets, as their public saves hold
/// them, `PrintOptions` empty.
#[test]
fn desktop_rows_of_21_to_24_write_the_desktop_order() {
    for release in [
        Release::R2021,
        Release::R2022,
        Release::R2023,
        Release::R2024,
    ] {
        assert_five_sets(
            release,
            [
                "UnitsOptions",
                "PageOptions",
                "SlideshowOptions",
                "NamedOptions",
                "PrintOptions",
            ],
        );
    }
}

/// Passes before the change: web rows keep their order.
#[test]
fn web_rows_write_the_web_order() {
    let m = model("2017/box.skp");
    let (at_26, _) = write(&m, Release::R2026);
    for (what, bytes) in [("26.2.0", at_26), ("24.0.0", written_at_24_web(&m))] {
        assert_eq!(set_names(&option_sets(&bytes)), WEB_ORDER, "{what}");
    }
}

/// The bytes of `m` written as the desktop build `version`.
fn written_at_desktop(m: &Model, version: &str) -> Vec<u8> {
    Build::rows()
        .iter()
        .find_map(|&b| {
            let (bytes, _) = m.to_archive_with(ArchiveTarget::Build(b), env()).ok()?;
            let back = Model::parse(&bytes).ok()?;
            let web = back.save_history().last()?.app == "SketchUp Web";
            (!web && back.version == version).then_some(bytes)
        })
        .unwrap_or_else(|| panic!("no desktop row of {version}"))
}

/// A desktop row of 21 to 24 with fewer than three confirmed saves writes
/// the sets its own saves hold: four with no `PrintOptions` at 22.0.315,
/// 23.0.366, 24.0.483 and 24.0.595 (one save each), five at 22.0.316,
/// 23.0.397, 23.1.340 (one each), 24.0.0 and 24.0.553 (two each).
#[test]
fn thin_desktop_rows_write_the_sets_of_their_own_saves() {
    const FOUR: [&str; 4] = [
        "NamedOptions",
        "PageOptions",
        "SlideshowOptions",
        "UnitsOptions",
    ];
    const FIVE: [&str; 5] = [
        "UnitsOptions",
        "PageOptions",
        "SlideshowOptions",
        "NamedOptions",
        "PrintOptions",
    ];
    let rows: [(&str, &[&str]); 9] = [
        ("{22.0.315}", &FOUR),
        ("{22.0.316}", &FIVE),
        ("{23.0.366}", &FOUR),
        ("{23.0.397}", &FIVE),
        ("{23.1.340}", &FIVE),
        ("{24.0.0}", &FIVE),
        ("{24.0.483}", &FOUR),
        ("{24.0.553}", &FIVE),
        ("{24.0.595}", &FOUR),
    ];
    let m = model("2017/box.skp");
    let wrong: Vec<_> = rows
        .iter()
        .filter_map(|&(version, want)| {
            let sets = option_sets(&written_at_desktop(&m, version));
            let got: Vec<String> = sets.into_iter().map(|s| s.0).collect();
            (got != want).then_some((version, got))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn line_style_colours(release: Release) -> Vec<Vec<u8>> {
    let (bytes, _) = write(&model("2017/box.skp"), release);
    let w = root(&bytes);
    let out: Vec<_> = all_below(&w, 0x407B)
        .iter()
        .map(|r| leaf(r).to_vec())
        .collect();
    assert_eq!(out.len(), 12, "{release:?}: the stock line styles");
    out
}

#[test]
fn line_styles_before_26_have_an_empty_colour() {
    for release in &ARCHIVE[..5] {
        for c in line_style_colours(*release) {
            assert_eq!(c, [0, 0, 0, 0], "{release:?}");
        }
    }
}

/// Passes before the change.
#[test]
fn line_styles_of_26_and_27_are_black() {
    for release in &ARCHIVE[5..] {
        for c in line_style_colours(*release) {
            assert_eq!(c, [0, 0, 0, 255], "{release:?}");
        }
    }
}
