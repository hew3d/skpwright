//! Style items 7015 and 7016 (section fill) at rows of 26 and 27, and 7019
//! and 7020 (the default section fill style) at rows of 27.

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;
mod written;

use common::{corpus_bytes, model};
use conformance::{row, violations, Mode};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build};
use skpwright::{Release, RenderingOptions};
use written::*;

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

/// The text of a color item (variant type 4).
fn colour(c: [u8; 4]) -> (u32, String) {
    (4, i32::from_le_bytes(c).to_string())
}

fn flag(on: u8) -> (u32, String) {
    (1, on.to_string())
}

/// (7015, 7016) as the records `0x7376` and `0x7373` of the view say.
fn of_view(bytes: &[u8]) -> ((u32, String), (u32, String)) {
    let w = root(bytes);
    let view = view_rendering(&w);
    let fill = leaf(only(view, 0x7376, "view"))[0];
    let c = leaf(only(view, 0x7373, "view"));
    (flag(fill), colour([c[0], c[1], c[2], c[3]]))
}

fn assert_every_document_follows_the_view(m: &Model, what: &str) {
    for release in [Release::R2026, Release::R2027] {
        let (bytes, _) = write(m, release);
        let (fill, fill_colour) = of_view(&bytes);
        for (folder, xml) in styles(&bytes) {
            let at = format!("{what} {release:?} {folder}");
            assert_eq!(value(&xml, 7015), Some(fill.clone()), "{at} 7015");
            assert_eq!(value(&xml, 7016), Some(fill_colour.clone()), "{at} 7016");
        }
    }
}

#[test]
fn documents_of_26_and_27_hold_the_section_fill_of_a_plain_box() {
    assert_every_document_follows_the_view(&model("2017/box.skp"), "box");
}

/// `m` with a second style, `Other`, which is not the active one: a
/// stream model's active style takes the view's settings.
fn other_style(m: &mut Model, settings: impl FnOnce(&mut RenderingOptions)) {
    let mut s = m.styles[0].clone();
    s.name = "Other".to_string();
    s.guid = String::new();
    s.settings.section_fill = None;
    s.settings.section_fill_color = None;
    settings(&mut s.settings);
    m.styles.push(s);
    m.active_style = Some(0);
}

fn document(bytes: &[u8], folder: &str) -> String {
    styles(bytes)
        .into_iter()
        .find(|s| s.0 == folder)
        .unwrap_or_else(|| panic!("no style {folder}"))
        .1
}

fn red_box() -> Model {
    let mut m = model("2017/box.skp");
    let ro = m.rendering.as_mut().expect("rendering");
    ro.section_fill = Some(true);
    ro.section_fill_color = Some(RED);
    m
}

#[test]
fn documents_of_26_and_27_without_their_own_fill_take_the_views() {
    let mut m = red_box();
    other_style(&mut m, |_| {});
    assert_every_document_follows_the_view(&m, "red box");
    let (bytes, _) = write(&m, Release::R2027);
    let other = document(&bytes, "Other");
    assert_eq!(value(&other, 7016), Some(colour(RED)));
    assert_eq!(value(&other, 7015), Some(flag(1)));
}

#[test]
fn a_styles_own_section_fill_wins_over_the_views() {
    let mut m = red_box();
    other_style(&mut m, |s| s.section_fill_color = Some(GREEN));
    for release in [Release::R2026, Release::R2027] {
        let (bytes, _) = write(&m, release);
        let other = document(&bytes, "Other");
        assert_eq!(value(&other, 7016), Some(colour(GREEN)), "{release:?}");
        assert_eq!(value(&other, 7015), Some(flag(1)), "{release:?}");
    }
}

/// Passes before the change: rows of 21 to 25 do not follow the view.
#[test]
fn documents_before_26_without_their_own_fill_do_not_take_the_views() {
    let mut m = red_box();
    other_style(&mut m, |_| {});
    for release in [Release::R2021, Release::R2025] {
        let (bytes, _) = write(&m, release);
        let other = document(&bytes, "Other");
        assert_eq!(value(&other, 7015), Some(flag(0)), "{release:?}");
        assert_eq!(
            value(&other, 7016),
            Some(colour([0, 0, 0, 255])),
            "{release:?}"
        );
    }
}

/// Item 7019 of `corpus/2027/n-base.skp`: the plain block in black.
fn plain_block() -> String {
    let (current, _) = current_and_named(&corpus_bytes("2027/n-base.skp"));
    item(&current, 7019).expect("n-base 7019").to_string()
}

fn assert_plain_black(xml: &str, what: &str) {
    assert_eq!(item(xml, 7019), Some(plain_block().as_str()), "{what}");
    assert_eq!(value(xml, 7020), Some(flag(0)), "{what}");
}

#[test]
fn every_2027_document_holds_7019_and_7020_between_7018_and_8000() {
    let (bytes, _) = write(&model("2017/box.skp"), Release::R2027);
    for (folder, xml) in styles(&bytes) {
        assert_plain_black(&xml, &folder);
        let at = |id: u32| {
            xml.find(&format!("<sty:item id=\"{id}\">"))
                .unwrap_or_else(|| panic!("{folder}: no item {id}"))
        };
        assert!(
            at(7018) < at(7019) && at(7019) < at(7020) && at(7020) < at(8000),
            "{folder}"
        );
    }
    assert_eq!(Model::parse(&bytes).unwrap().diagnostics, vec![]);
}

/// The view's section fill color is not the color of item 7019: without
/// hatch settings the item is the black default block, as
/// `corpus/2027/j-sec-fillcolor.skp` holds it under a fill of its own.
#[test]
fn the_current_document_takes_the_views_default_style_and_a_black_7019() {
    let mut m = model("2017/box.skp");
    let ro = m.rendering.as_mut().expect("rendering");
    ro.section_fill_color = Some(RED);
    ro.default_section_fill_style = Some(true);
    let (bytes, _) = write(&m, Release::R2027);
    let (current, named) = current_and_named(&bytes);
    assert_eq!(item(&current, 7019), Some(plain_block().as_str()));
    assert_eq!(value(&current, 7020), Some(flag(1)));
    for xml in &named {
        assert_plain_black(xml, "named");
    }
}

#[test]
fn a_file_with_its_own_section_fill_colour_keeps_its_7019() {
    let file = "2027/j-sec-fillcolor.skp";
    let (source, source_named) = current_and_named(&corpus_bytes(file));
    let m = model(file);
    assert_ne!(
        m.rendering.as_ref().unwrap().section_fill_color,
        Some([0, 0, 0, 255])
    );
    let own = ArchiveTarget::Build(Build::of_model(&m).expect("a row"));
    let (bytes, _) = m.to_archive_with(own, env()).unwrap();
    let (current, named) = current_and_named(&bytes);
    assert_eq!(item(&current, 7019), item(&source, 7019));
    assert_eq!(named.len(), source_named.len());
    for (written, read) in named.iter().zip(&source_named) {
        assert_eq!(item(written, 7019), item(read, 7019));
    }
}

#[test]
fn a_named_document_holds_the_default_style_off_and_black() {
    let mut m = model("2017/box.skp");
    other_style(&mut m, |s| {
        s.default_section_fill_style = Some(true);
        s.section_fill_color = Some(RED);
    });
    let (bytes, _) = write(&m, Release::R2027);
    assert_plain_black(&document(&bytes, "Other"), "Other");
}

#[test]
fn a_render_hatch_is_the_current_documents_7019() {
    let file = "2027/g-render-hatch.skp";
    let (source, _) = current_and_named(&corpus_bytes(file));
    let (bytes, _) = write(&model(file), Release::R2027);
    let (current, named) = current_and_named(&bytes);
    assert_eq!(item(&current, 7019), item(&source, 7019));
    assert!(item(&current, 7019).unwrap().contains("hasPat=\"1\""));
    for xml in &named {
        assert_plain_black(xml, "named");
    }
}

#[test]
fn an_edited_render_hatch_reaches_the_current_documents_7019() {
    let mut m = model("2027/g-render-hatch.skp");
    let hatch = m.features.render_hatch.as_mut().expect("render hatch");
    hatch.x_scale = 2.0;
    let (bytes, _) = write(&m, Release::R2027);
    let (current, _) = current_and_named(&bytes);
    let i = item(&current, 7019).expect("7019");
    assert!(i.contains("xScale=\"2\""), "{i}");
}

#[test]
fn a_default_fill_style_on_is_kept_in_the_current_document_only() {
    let (bytes, _) = write(&model("2027/j-sec-defaultfill.skp"), Release::R2027);
    let (current, named) = current_and_named(&bytes);
    assert_eq!(value(&current, 7020), Some(flag(1)));
    for xml in &named {
        assert_eq!(value(xml, 7020), Some(flag(0)));
    }
}

/// Passes before the change: the guard that rows of 26 write neither item,
/// and note a default fill style that was on.
#[test]
fn documents_of_26_hold_neither_7019_nor_7020() {
    for f in ["2027/j-sec-defaultfill.skp", "2027/g-render-hatch.skp"] {
        let (bytes, notes) = write(&model(f), Release::R2026);
        for (folder, xml) in styles(&bytes) {
            assert_eq!(item(&xml, 7019), None, "{f} {folder}");
            assert_eq!(item(&xml, 7020), None, "{f} {folder}");
        }
        assert!(!notes.is_empty(), "{f}");
    }
}

/// Items 8101 and 8104 a model carries follow the style: every row of 24
/// and later writes them, web rows included.
#[test]
fn carried_items_8101_and_8104_are_kept() {
    let m = model("2024/OVHD_PANEL_SUPPORT.skp");
    let at = |release| write(&m, release).0;
    let cases = [
        ("24.0.594", 14, false, at(Release::R2024)),
        ("24.0.0", 14, true, written_at_24_web(&m)),
        ("25.0.634", 17, false, at(Release::R2025)),
        ("26.2.0", 17, true, at(Release::R2026)),
        ("27.0.267", 18, false, at(Release::R2027)),
    ];
    let mut failed = Vec::new();
    for (label, revision, web, bytes) in cases {
        let what = format!("{label} web={web}");
        let docs = styles(&bytes);
        for id in [8101, 8104] {
            if !docs.iter().any(|(_, xml)| item(xml, id).is_some()) {
                failed.push(format!("{what}: item {id} is not written"));
            }
        }
        let r = row(label, revision, web).expect("a row of the table");
        for v in violations(&bytes, r, Mode::Written { input: &m }) {
            failed.push(format!("{what}: {v}"));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
