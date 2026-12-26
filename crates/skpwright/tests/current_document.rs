//! §16.14: a current display setting with a style item is held in two
//! places of an archive file, the display records of `model.dat` and the
//! `<name>_1` style document, and the two may disagree. SketchUp shows the
//! document's value, so the model reads it. A file written back holds both
//! places as read while the settings are as read; after an edit both are
//! written from the model.
//!
//! Witnesses of a disagreement, record against document:
//! `2022/v_slot_RPI_mount.skp` (edge color, background),
//! `2023/test_axes.skp` and `2024/test_export.skp` (section fill and its
//! color), and five saves of 2025 (section fill color).

mod common;
mod written;

#[path = "../../skpwright-api-tests/tests/support/rebuild.rs"]
mod rebuild;

use common::corpus_bytes;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build};
use skpwright::{Release, RenderingOptions, WriteOptions};
use written::*;

/// A setting of the two places: its style item and its record's tag.
#[derive(Clone, Copy, Debug)]
struct Setting {
    item: u32,
    tag: u16,
}

const FILL: Setting = Setting {
    item: 7015,
    tag: 0x7376,
};
const FILL_COLOUR: Setting = Setting {
    item: 7016,
    tag: 0x7373,
};
const EDGE_COLOUR: Setting = Setting {
    item: 1014,
    tag: 0x7358,
};
const BACKGROUND: Setting = Setting {
    item: 4000,
    tag: 0x7357,
};
const FOUR: [Setting; 4] = [FILL, FILL_COLOUR, EDGE_COLOUR, BACKGROUND];

const BLACK: &[u8] = &[0, 0, 0, 255];
const CLEAR: &[u8] = &[0, 0, 0, 0];
const WHITE: &[u8] = &[255, 255, 255, 255];
const GREY_63: &[u8] = &[63, 63, 63, 255];
const GREY_38: &[u8] = &[38, 38, 38, 255];

/// A setting with the record's bytes and the document's.
type Differs = (Setting, &'static [u8], &'static [u8]);

/// Each witness with the settings it disagrees in.
const SAVES: [(&str, &[Differs]); 8] = [
    (
        "2022/v_slot_RPI_mount.skp",
        &[(EDGE_COLOUR, CLEAR, BLACK), (BACKGROUND, CLEAR, WHITE)],
    ),
    (
        "2023/test_axes.skp",
        &[(FILL, &[0], &[1]), (FILL_COLOUR, BLACK, GREY_63)],
    ),
    (
        "2024/test_export.skp",
        &[(FILL, &[0], &[1]), (FILL_COLOUR, BLACK, GREY_63)],
    ),
    (
        "2025/attribute_bool_time_2025.skp",
        &[(FILL_COLOUR, GREY_63, BLACK)],
    ),
    (
        "2025/genuine_annotations_2025.skp",
        &[(FILL_COLOUR, GREY_63, BLACK)],
    ),
    ("2025/genuine_count_2.skp", &[(FILL_COLOUR, GREY_63, BLACK)]),
    (
        "2025/genuine_scenes_2025.skp",
        &[(FILL_COLOUR, GREY_38, BLACK)],
    ),
    (
        "2025/material_folder_names_2025.skp",
        &[(FILL_COLOUR, GREY_63, BLACK)],
    ),
];

// ---------------------------------------------------------------- reading

fn parse(bytes: &[u8]) -> Model {
    Model::parse(bytes).expect("parses")
}

fn own_row(m: &Model) -> ArchiveTarget {
    ArchiveTarget::Build(Build::of_model(m).expect("a row"))
}

fn write_to(m: &Model, target: ArchiveTarget) -> Vec<u8> {
    m.to_archive_with(target, env())
        .unwrap_or_else(|e| panic!("{target:?}: {e}"))
        .0
}

fn record(bytes: &[u8], tag: u16) -> Vec<u8> {
    let w = root(bytes);
    leaf(only(view_rendering(&w), tag, "view")).to_vec()
}

fn current(bytes: &[u8]) -> String {
    current_and_named(bytes).0
}

/// The text of item `id` of the current-settings document.
fn text(bytes: &[u8], id: u32) -> String {
    value(&current(bytes), id)
        .unwrap_or_else(|| panic!("no item {id}"))
        .1
}

/// Item `id` of the current-settings document as the bytes of a record: a
/// switch as one byte, a color (a signed integer) as four.
fn item_bytes(bytes: &[u8], s: Setting) -> Vec<u8> {
    let text = text(bytes, s.item);
    let n: i64 = text
        .parse()
        .unwrap_or_else(|_| panic!("{}: {text}", s.item));
    if s.tag == FILL.tag {
        vec![n as u8]
    } else {
        (n as i32).to_le_bytes().to_vec()
    }
}

/// The model's setting as the bytes of a record.
fn model_bytes(ro: &RenderingOptions, s: Setting) -> Vec<u8> {
    match s.item {
        7015 => vec![u8::from(ro.section_fill.expect("section fill"))],
        7016 => ro.section_fill_color.expect("section fill color").to_vec(),
        1014 => ro.edge_color.to_vec(),
        4000 => ro.background.to_vec(),
        other => panic!("item {other}"),
    }
}

fn rendering(m: &Model) -> &RenderingOptions {
    m.rendering.as_ref().expect("display settings")
}

/// The stored byte of the record `0x697c`, the modified flag.
fn flag(bytes: &[u8]) -> u8 {
    let w = root(bytes);
    let styles = only(only(&w, 0x0206, "styles"), 0x6978, "styles");
    leaf(only(styles, 0x697C, "styles"))[0]
}

/// The paint-tool flag `0x7382` of the view; 0 where there is none.
fn paint(bytes: &[u8]) -> u8 {
    let w = root(bytes);
    kids(view_rendering(&w))
        .iter()
        .find(|k| k.tag == 0x7382)
        .map_or(0, |k| leaf(k)[0])
}

/// The items of a style document, each start tag to end tag, in id order.
fn items(xml: &str) -> Vec<(u32, String)> {
    let mut out: Vec<_> = xml
        .split("<sty:item id=\"")
        .skip(1)
        .map(|s| {
            let id = s[..s.find('"').unwrap()].parse().unwrap();
            // A write spells an empty element without the space.
            (id, item(xml, id).unwrap().replace(" />", "/>"))
        })
        .collect();
    out.sort();
    out
}

/// The source disagrees as the table says: the premise of every test here.
fn assert_premise(name: &str, data: &[u8], differs: &[Differs]) {
    for &(s, in_record, in_document) in differs {
        assert_eq!(record(data, s.tag), in_record, "{name}: {s:?} record");
        assert_eq!(item_bytes(data, s), in_document, "{name}: {s:?} document");
    }
}

// ------------------------------------------------------------------ tests

#[test]
fn the_saves_read_with_the_documents_values() {
    let mut wrong = Vec::new();
    for (name, differs) in SAVES {
        let data = corpus_bytes(name);
        assert_premise(name, &data, differs);
        let m = parse(&data);
        for s in FOUR {
            let (got, want) = (model_bytes(rendering(&m), s), item_bytes(&data, s));
            if got != want {
                wrong.push(format!("{name}: item {} read {got:?}, {want:?}", s.item));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn each_save_written_back_holds_both_places_as_read() {
    for (name, differs) in SAVES {
        let data = corpus_bytes(name);
        let m = parse(&data);
        for &(s, _, in_document) in differs {
            assert_eq!(model_bytes(rendering(&m), s), in_document, "{name}: {s:?}");
        }
        for target in [own_row(&m), ArchiveTarget::Release(Release::R2027)] {
            let out = write_to(&m, target);
            for s in FOUR {
                let at = format!("{name} {target:?} item {}", s.item);
                assert_eq!(record(&out, s.tag), record(&data, s.tag), "{at}: record");
                assert_eq!(text(&out, s.item), text(&data, s.item), "{at}: document");
            }
            let back = parse(&out);
            for s in FOUR {
                assert_eq!(
                    model_bytes(rendering(&back), s),
                    model_bytes(rendering(&m), s),
                    "{name} {target:?} item {}: read back",
                    s.item
                );
            }
        }
    }
}

/// An unedited model counts as unedited: the current-settings document is
/// the one read (the working style, not one made from the active style),
/// the modified flag is the source's and the paint-tool flag, which is
/// kept only while the settings are as read, stays
/// (`2023/test_axes.skp` holds 1).
#[test]
fn an_unedited_save_still_counts_as_unedited() {
    assert_eq!(paint(&corpus_bytes("2023/test_axes.skp")), 1);
    for (name, differs) in SAVES {
        let data = corpus_bytes(name);
        let m = parse(&data);
        for &(s, _, in_document) in differs {
            assert_eq!(model_bytes(rendering(&m), s), in_document, "{name}: {s:?}");
        }
        let out = write_to(&m, own_row(&m));
        assert_eq!(items(&current(&out)), items(&current(&data)), "{name}");
        assert_eq!(flag(&out), flag(&data), "{name}: modified flag");
        assert_eq!(paint(&out), paint(&data), "{name}: paint flag");
    }
}

/// An edit to a setting that has no style item: both places of the four
/// now hold the model's values, which are the documents' as read.
#[test]
fn an_edit_writes_both_places_from_the_model() {
    for (name, differs) in SAVES {
        let data = corpus_bytes(name);
        let mut m = parse(&data);
        let ro = m.rendering.as_mut().expect("display settings");
        ro.component_axes = !ro.component_axes;
        for target in [own_row(&m), ArchiveTarget::Release(Release::R2027)] {
            let out = write_to(&m, target);
            for &(s, _, in_document) in differs {
                let at = format!("{name} {target:?} item {}", s.item);
                assert_eq!(record(&out, s.tag), in_document, "{at}: record");
                assert_eq!(item_bytes(&out, s), in_document, "{at}: document");
            }
            for s in FOUR {
                let at = format!("{name} {target:?} item {}", s.item);
                let want = model_bytes(rendering(&m), s);
                assert_eq!(record(&out, s.tag), want, "{at}: record");
                assert_eq!(item_bytes(&out, s), want, "{at}: document");
            }
        }
    }
}

/// The same for the settings the files disagree in, edited themselves.
#[test]
fn an_edited_setting_reaches_both_places() {
    const NEW: [u8; 4] = [10, 20, 30, 255];
    for name in ["2024/test_export.skp", "2022/v_slot_RPI_mount.skp"] {
        let mut m = parse(&corpus_bytes(name));
        let ro = m.rendering.as_mut().expect("display settings");
        ro.section_fill = Some(false);
        ro.section_fill_color = Some(NEW);
        ro.edge_color = NEW;
        ro.background = NEW;
        let out = write_to(&m, own_row(&m));
        for s in FOUR {
            let want = model_bytes(rendering(&m), s);
            assert_eq!(record(&out, s.tag), want, "{name} item {}: record", s.item);
            assert_eq!(item_bytes(&out, s), want, "{name} item {}", s.item);
        }
    }
}

/// `2027/n-base.skp` with its current-settings document changed in
/// settings no committed file disagrees in, and with an item the model
/// does not name, which only a write of the document as read can keep.
fn apart_elsewhere() -> Vec<u8> {
    let data = corpus_bytes("2027/n-base.skp");
    let mut d = doc(&data);
    let name = d
        .entry_names()
        .into_iter()
        .find(|n| n.ends_with("_1/style.xml"))
        .expect("a _1 document")
        .to_string();
    let mut xml = String::from_utf8(d.entry(&name).unwrap().to_vec()).unwrap();
    for (id, _, new) in ELSEWHERE {
        let old = item(&xml, id)
            .unwrap_or_else(|| panic!("item {id}"))
            .to_string();
        let (_, was) = value(&xml, id).unwrap();
        assert_ne!(was, new, "item {id}");
        let changed = old.replace(&format!(">{was}</"), &format!(">{new}</"));
        xml = xml.replace(&old, &changed);
    }
    let end = xml.find("</sty:style>").expect("a style");
    xml.insert_str(
        end,
        "<sty:item id=\"9999\">\n      <t:variant type=\"4\">5</t:variant>\n    </sty:item>\n  ",
    );
    d.set_entry(&name, xml.into_bytes());
    d.write().expect("writes")
}

/// (item, record tag, the document's new text): edges shown another way,
/// the profile width, the face style, the sky color, the horizon color,
/// watermarks and the default section fill style.
const ELSEWHERE: [(u32, u16, &str); 7] = [
    (1000, 0x7341, "2"),
    (1007, 0x7350, "9"),
    (2001, 0x733D, "5"),
    (4001, 0x7365, "-16711681"),
    (4007, 0x7366, "-16776961"),
    (5000, 0x735E, "0"),
    (7020, 0x738C, "1"),
];

fn assert_elsewhere(ro: &RenderingOptions) {
    assert!(ro.edges, "1000");
    assert_eq!(ro.edges_mode, Some(2), "1000");
    assert_eq!(ro.profiles_width, 9, "1007");
    assert_eq!(ro.face_style, 5, "2001");
    assert_eq!(ro.sky_color, (-16711681i32).to_le_bytes(), "4001");
    assert_eq!(ro.horizon_color, Some((-16776961i32).to_le_bytes()), "4007");
    assert!(!ro.watermarks, "5000");
    assert_eq!(ro.default_section_fill_style, Some(true), "7020");
}

/// Every display setting with a style item follows the document, not the
/// four alone.
#[test]
fn every_setting_of_the_document_follows_the_same_rule() {
    let data = apart_elsewhere();
    let m = parse(&data);
    assert_elsewhere(rendering(&m));

    let out = write_to(&m, own_row(&m));
    for (id, tag, _) in ELSEWHERE {
        assert_eq!(record(&out, tag), record(&data, tag), "{id}: record");
    }
    assert_eq!(items(&current(&out)), items(&current(&data)));
    assert_eq!(flag(&out), flag(&data), "modified flag");

    let mut m = m;
    let ro = m.rendering.as_mut().expect("display settings");
    ro.component_axes = !ro.component_axes;
    let out = write_to(&m, own_row(&m));
    for (id, tag, new) in ELSEWHERE {
        assert_eq!(text(&out, id), new, "{id}: document");
        let n = new.parse::<i64>().unwrap() as i32;
        let got = record(&out, tag);
        assert_eq!(got, n.to_le_bytes()[..got.len()], "{id}: record");
    }
}

/// A setting whose item the document does not hold stays the record's.
#[test]
fn a_setting_without_an_item_is_the_records() {
    let data = corpus_bytes("2024/test_export.skp");
    let mut d = doc(&data);
    let name = d
        .entry_names()
        .into_iter()
        .find(|n| n.ends_with("_1/style.xml"))
        .expect("a _1 document")
        .to_string();
    let xml = String::from_utf8(d.entry(&name).unwrap().to_vec()).unwrap();
    let gone = item(&xml, FILL_COLOUR.item).expect("7016").to_string();
    d.set_entry(&name, xml.replace(&gone, "").into_bytes());
    let m = parse(&d.write().expect("writes"));
    assert_eq!(rendering(&m).section_fill_color, Some([0, 0, 0, 255]));
}

/// A rebuild through the public API carries nothing: the file it writes
/// takes both places from the display settings, so it has the section fill
/// SketchUp shows for the source.
#[test]
fn a_rebuilt_save_keeps_the_current_settings_section_fill() {
    let data = corpus_bytes("2024/test_export.skp");
    let source = skpwright::Model::parse(&data).expect("parses");
    let rebuilt = rebuild::rebuild_through_api(&source).expect("rebuilds");
    let options = WriteOptions::new().release(Release::LATEST).env(env());
    let out = rebuilt.to_bytes(&options).expect("writes").bytes;
    assert_eq!(record(&out, FILL.tag), [1], "record 0x7376");
    assert_eq!(record(&out, FILL_COLOUR.tag), GREY_63, "record 0x7373");
    assert_eq!(item_bytes(&out, FILL), [1], "item 7015");
    assert_eq!(item_bytes(&out, FILL_COLOUR), GREY_63, "item 7016");
    let back = skpwright::Model::parse(&out).expect("parses");
    let ro = back.rendering().expect("display settings");
    assert_eq!(ro.section_fill, Some(true));
    assert_eq!(ro.section_fill_color, Some([63, 63, 63, 255]));
}
