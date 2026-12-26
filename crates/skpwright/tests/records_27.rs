//! The records every save of 2027 holds, with or without the feature they
//! are for: the hatch list (`0x0211`), the procedure registry (`0x0215`),
//! the coordinate reference system (`0x0218`) and, in every rendering
//! record, the hatch settings (`0x7388`) and the default section fill style
//! (`0x738c`). `corpus/2027/n-base.skp` holds them for a model without any
//! of the features.

mod common;
mod written;

use std::path::PathBuf;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::{RawModel as Model, Scene};
use skpwright::unstable::{ArchiveTarget, Record};
use skpwright::Note;
use skpwright::{Feature, Release};
use written::*;

const TOP: [u16; 3] = [0x0211, 0x0215, 0x0218];
const RENDERING: [u16; 2] = [0x7388, 0x738C];

/// Each tag of `new` stands on the same side of every other tag both
/// records hold.
fn same_place(written: &Record, real: &Record, new: &[u16]) {
    let at = |r: &Record, t: u16| kids(r).iter().position(|k| k.tag == t);
    for &x in new {
        let (wx, rx) = (at(written, x), at(real, x));
        assert!(wx.is_some() && rx.is_some(), "{x:#06x} is missing");
        for k in kids(real) {
            if let (Some(wy), Some(ry)) = (at(written, k.tag), at(real, k.tag)) {
                assert_eq!(
                    wx.unwrap() < wy,
                    rx.unwrap() < ry,
                    "{x:#06x} against {:#06x}",
                    k.tag
                );
            }
        }
    }
}

#[test]
fn a_box_written_for_2027_holds_the_five_records_and_no_feature() {
    let box17 = model("2017/box.skp");
    let real = root(&corpus_bytes("2027/n-base.skp"));
    let (bytes, _) = write(&box17, Release::R2027);
    let w = root(&bytes);
    for tag in TOP {
        assert_eq!(
            only(&w, tag, "box").to_bytes(),
            only(&real, tag, "n-base").to_bytes(),
            "{tag:#06x}"
        );
    }
    let (view, real_view) = (view_rendering(&w), view_rendering(&real));
    for tag in RENDERING {
        assert_eq!(
            only(view, tag, "box view").to_bytes(),
            only(real_view, tag, "n-base view").to_bytes(),
            "{tag:#06x}"
        );
    }
    same_place(&w, &real, &TOP);
    same_place(view, real_view, &RENDERING);

    // Defaults are not content.
    let back = Model::parse(&bytes).expect("parses");
    assert_eq!(back.features_used(), vec![]);
    assert_eq!(back.min_revision(), box17.min_revision());
    assert_eq!(back.min_revision(), 17);
    assert_eq!(back.diagnostics, vec![]);
}

#[test]
fn every_scene_of_2027_holds_the_rendering_records() {
    let real = root(&corpus_bytes("2027/n-base.skp"));
    let real_view = view_rendering(&real);
    let (bytes, _) = write(&model("2027/g-page-folders.skp"), Release::R2027);
    let w = root(&bytes);
    let all = all_below(&w, 0x733C);
    assert!(all.len() >= 3, "a view and two scenes: {}", all.len());
    for (i, r) in all.iter().enumerate() {
        for tag in RENDERING {
            assert_eq!(
                only(r, tag, &format!("0x733c {i}")).to_bytes(),
                only(real_view, tag, "n-base view").to_bytes(),
                "0x733c {i} {tag:#06x}"
            );
        }
        same_place(r, real_view, &RENDERING);
    }
}

#[test]
fn the_plain_hatch_block_takes_the_fill_colour_of_its_record() {
    const RED: [u8; 4] = [255, 0, 0, 255];
    let real = root(&corpus_bytes("2027/n-base.skp"));
    let real_block = only(view_rendering(&real), 0x7388, "n-base").to_bytes();

    let mut m = model("2017/box.skp");
    m.rendering.as_mut().expect("rendering").section_fill_color = Some(RED);
    let (bytes, _) = write(&m, Release::R2027);
    let w = root(&bytes);
    let red_block = only(view_rendering(&w), 0x7388, "red view").to_bytes();
    assert_ne!(red_block, real_block);
    assert_eq!(red_block.len(), real_block.len());
    // Plain, with the record's colour: the reader takes it for no hatch.
    assert_eq!(Model::parse(&bytes).unwrap().features.render_hatch, None);

    // A scene's own colour goes into its own block.
    let mut m = model("2027/g-page-folders.skp");
    m.scenes[0]
        .rendering
        .as_mut()
        .expect("scene rendering")
        .section_fill_color = Some(RED);
    let (bytes, _) = write(&m, Release::R2027);
    let w = root(&bytes);
    let mut red = 0;
    for r in all_below(&w, 0x733C) {
        let block = only(r, 0x7388, "0x733c").to_bytes();
        if leaf(only(r, 0x7373, "0x733c")) == RED {
            assert_eq!(block, red_block);
            red += 1;
        } else {
            assert_eq!(block, real_block);
        }
    }
    assert_eq!(red, 1);
}

#[test]
fn a_hatch_and_a_default_fill_style_are_the_views_alone() {
    let real = root(&corpus_bytes("2027/n-base.skp"));
    let plain = only(view_rendering(&real), 0x7388, "n-base").to_bytes();
    let hatched = model("2027/g-render-hatch.skp").features.render_hatch;
    assert!(hatched.is_some());

    let mut m = model("2027/g-page-folders.skp");
    m.features.render_hatch = hatched.clone();
    let ro = m.rendering.as_mut().expect("rendering");
    ro.default_section_fill_style = Some(true);
    // The hatch is written in the view's fill colour.
    ro.section_fill_color = hatched.as_ref().map(|h| h.color);
    let (bytes, _) = write(&m, Release::R2027);
    let w = root(&bytes);
    let view = view_rendering(&w);
    assert_eq!(leaf(only(view, 0x738C, "view")), [1]);
    assert_ne!(only(view, 0x7388, "view").to_bytes(), plain);
    let others: Vec<_> = all_below(&w, 0x733C)
        .into_iter()
        .filter(|r| !std::ptr::eq(*r, view))
        .collect();
    assert!(others.len() >= 2);
    for r in others {
        assert_eq!(leaf(only(r, 0x738C, "scene")), [0]);
        assert_eq!(only(r, 0x7388, "scene").to_bytes(), plain);
    }
    assert_eq!(Model::parse(&bytes).unwrap().features.render_hatch, hatched);
}

#[test]
fn every_2027_file_rewritten_holds_each_record_once() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2027");
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".skp") && !n.starts_with("rev-"))
        .collect();
    files.sort();
    let mut bad = Vec::new();
    for f in files {
        let m = model(&format!("2027/{f}"));
        let (bytes, _) = write(&m, Release::R2027);
        let w = root(&bytes);
        let n = |r: &Record, t: u16| kids(r).iter().filter(|k| k.tag == t).count();
        for t in TOP {
            if n(&w, t) != 1 {
                bad.push(format!("{f}: {} records {t:#06x}", n(&w, t)));
            }
        }
        for r in all_below(&w, 0x733C) {
            for t in RENDERING {
                if n(r, t) != 1 {
                    bad.push(format!("{f}: {} records {t:#06x} in a 0x733c", n(r, t)));
                }
            }
        }
        let back = Model::parse(&bytes).expect("parses");
        if back.features_used() != m.features_used() {
            bad.push(format!(
                "{f}: features {:?}, not {:?}",
                back.features_used(),
                m.features_used()
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A 2017 box with one scene that has the default section fill style on,
/// which no file holds: a scene's `0x738c` is 0 in every save.
fn scene_with_default_fill_style() -> Model {
    let mut m = model("2017/box.skp");
    let mut rendering = m.rendering.clone().expect("rendering");
    rendering.default_section_fill_style = Some(true);
    m.scenes = vec![Scene {
        name: "S".to_string(),
        rendering: Some(rendering),
        ..Scene::default()
    }];
    m
}

fn fill_style_notes(notes: &[Note]) -> Vec<&Note> {
    notes
        .iter()
        .filter(|n| n.message().contains("default section fill style"))
        .collect()
}

fn assert_one_left_out(notes: &[Note], what: &str) {
    let found = fill_style_notes(notes);
    assert_eq!(found.len(), 1, "{what}: {notes:?}");
    assert!(
        found[0].message().ends_with("; 1 left out"),
        "{what}: {notes:?}"
    );
}

#[test]
fn a_scenes_default_fill_style_does_not_count_as_a_feature() {
    let m = scene_with_default_fill_style();
    assert_eq!(m.features_used(), vec![]);
    let (bytes, notes) = m.to_archive_with(ArchiveTarget::ByContent, env()).unwrap();
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(back.version, "{26.2.0}");
    assert_eq!(back.revision(), Some(17));
    assert_one_left_out(&notes, "by content");

    // The view's own still counts.
    let mut view = model("2017/box.skp");
    view.rendering
        .as_mut()
        .expect("rendering")
        .default_section_fill_style = Some(true);
    assert_eq!(view.features_used(), vec![Feature::DefaultSectionFillStyle]);
}

#[test]
fn a_scenes_default_fill_style_is_written_off_at_27_with_a_note() {
    let mut m = scene_with_default_fill_style();
    for view in [false, true] {
        m.rendering
            .as_mut()
            .expect("rendering")
            .default_section_fill_style = view.then_some(true);
        let (bytes, notes) = write(&m, Release::R2027);
        assert_one_left_out(&notes, &format!("view {view}"));
        let w = root(&bytes);
        let current = view_rendering(&w);
        assert_eq!(leaf(only(current, 0x738C, "view")), [u8::from(view)]);
        let scenes: Vec<_> = all_below(&w, 0x733C)
            .into_iter()
            .filter(|r| !std::ptr::eq(*r, current))
            .collect();
        assert_eq!(scenes.len(), 1);
        assert_eq!(leaf(only(scenes[0], 0x738C, "scene")), [0]);
    }
}

/// Passes before the change: rows without the feature drop a scene's value
/// with the same note.
#[test]
fn a_scenes_default_fill_style_is_noted_before_27() {
    let m = scene_with_default_fill_style();
    for release in [
        Release::R2021,
        Release::R2022,
        Release::R2023,
        Release::R2024,
        Release::R2025,
        Release::R2026,
    ] {
        let (_, notes) = write(&m, release);
        assert_one_left_out(&notes, &format!("{release:?}"));
    }
}

const HATCHED: &str = "2027/g-render-hatch.skp";

/// The color (`0x7d0c`) of a `0x7388` record, whose one child is `0x7d0a`.
fn hatch_fill(block: &Record) -> [u8; 4] {
    let bytes = block.to_bytes();
    // Past the headers of `0x7388` and `0x7d0a`: tag u16, length u32.
    let mut rest = &bytes[12..];
    while rest.len() >= 6 {
        let tag = u16::from_le_bytes([rest[0], rest[1]]);
        let n = u32::from_le_bytes([rest[2], rest[3], rest[4], rest[5]]) as usize;
        if tag == 0x7D0C {
            return rest[6..6 + n].try_into().expect("a colour");
        }
        rest = &rest[6 + n..];
    }
    panic!("no 0x7d0c");
}

/// The color the three places of the view's section fill hold: `0x7373`,
/// `0x7d0c` of its `0x7388`, and item 7019 of the current document.
fn assert_fill_colour(bytes: &[u8], c: [u8; 4], what: &str) {
    let w = root(bytes);
    let view = view_rendering(&w);
    assert_eq!(leaf(only(view, 0x7373, "view")), c, "{what} 0x7373");
    assert_eq!(hatch_fill(only(view, 0x7388, "view")), c, "{what} 0x7d0c");
    let (current, _) = current_and_named(bytes);
    let i = item(&current, 7019).expect("7019");
    let text = format!(
        "colorRed=\"{}\" colorGreen=\"{}\" colorBlue=\"{}\"",
        c[0], c[1], c[2]
    );
    assert!(i.contains(&text), "{what} 7019: {i}");
    assert!(i.contains("hasPat=\"1\""), "{what} 7019: {i}");
}

/// Notes that say the hatch gave way to the section fill color.
fn hatch_colour_notes(notes: &[Note]) -> usize {
    notes
        .iter()
        .filter(|n| n.message().contains("hatch") && n.message().contains("fill color"))
        .count()
}

#[test]
fn an_edited_section_fill_colour_reaches_the_render_hatch() {
    const FILL: [u8; 4] = [11, 22, 33, 255];
    let mut m = model(HATCHED);
    m.rendering.as_mut().expect("rendering").section_fill_color = Some(FILL);
    let (bytes, notes) = write(&m, Release::R2027);
    assert_fill_colour(&bytes, FILL, "edited fill");
    // The hatch settings still name the colour read.
    assert_eq!(hatch_colour_notes(&notes), 1, "{notes:?}");
}

#[test]
fn an_edited_hatch_colour_gives_way_to_the_section_fill_colour() {
    let mut m = model(HATCHED);
    let fill = m.rendering.as_ref().and_then(|r| r.section_fill_color);
    let fill = fill.expect("fill colour");
    m.features.render_hatch.as_mut().expect("hatch").color = [1, 2, 3, 255];
    let (bytes, notes) = write(&m, Release::R2027);
    assert_fill_colour(&bytes, fill, "edited hatch");
    assert_eq!(hatch_colour_notes(&notes), 1, "{notes:?}");
}

/// Passes before the change.
#[test]
fn agreeing_hatch_and_fill_colours_give_no_note() {
    const FILL: [u8; 4] = [11, 22, 33, 255];
    let mut m = model(HATCHED);
    let (_, notes) = write(&m, Release::R2027);
    assert_eq!(hatch_colour_notes(&notes), 0, "{notes:?}");
    m.rendering.as_mut().expect("rendering").section_fill_color = Some(FILL);
    m.features.render_hatch.as_mut().expect("hatch").color = FILL;
    let (bytes, notes) = write(&m, Release::R2027);
    assert_eq!(hatch_colour_notes(&notes), 0, "{notes:?}");
    assert_fill_colour(&bytes, FILL, "both edited");
}

/// Passes before the rows of 27 write the records: the guard that no
/// earlier row does.
#[test]
fn no_row_before_27_holds_the_records() {
    let m = model("2017/box.skp");
    for release in [
        Release::R2021,
        Release::R2022,
        Release::R2023,
        Release::R2024,
        Release::R2025,
        Release::R2026,
    ] {
        let (bytes, _) = write(&m, release);
        let w = root(&bytes);
        for t in TOP.into_iter().chain(RENDERING) {
            assert!(all_below(&w, t).is_empty(), "{release:?}: {t:#06x}");
        }
    }
}
