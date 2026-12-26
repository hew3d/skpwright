//! Styles as read (§10.8, §16.14). A stream file's style records, the list
//! styles and the current settings after them, hold item values the settings
//! do not hold, or hold them differently from the display settings. They are
//! written back while their owner is as read: a list style while its
//! settings, strokes and watermarks are, the current settings while the
//! display settings and the active style are, into either container's
//! current settings. After an edit the writer
//! derives them again and says so where that changes a value. A
//! 2026-container file's current-settings record has a GUID of its own.
//!
//! Everything here is read from written bytes, as typed leaves. A file is
//! written at its own release unless a test says otherwise.

#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use std::collections::BTreeMap;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveTarget, Build, Revision};
use skpwright::{
    CarriedFamily, Container, CurrentStyle, Model, Note, NoteKind, Release, RenderingOptions,
    StyleId, StyleValue, WriteEnv, WriteOptions,
};

const BOX_2013: &str = "2013/box.skp";
const ORDER_2013: &str = "2013/annotation-order.skp";
const BOX_2017: &str = "2017/box.skp";
/// Two saved styles, the active one first ("Marker Thin", sketchy edges),
/// then the current settings. Marker Thin and the current settings store
/// their colors as type 5.
const SKETCHY: &str = "2017/style-sketchy.skp";
const HIDDEN: &str = "pairs/make2017/style-hidden-geometry.skp";
const DASHES_2019: &str = "2019/edge-dashes-off.skp";
const DASHES_2020: &str = "2020/edge-dashes-off.skp";
const GUID_FILE: &str = "2022/v_slot_RPI_mount.skp";

const COLOR_ITEMS: [u32; 12] = [
    1014, 2002, 2003, 4000, 4001, 4003, 7000, 7001, 7002, 7003, 7004, 7005,
];

// ---------------------------------------------------------------- helpers

type Record = BTreeMap<String, LeafValue>;

/// The style records in the order stored: the saved styles, then the
/// current settings.
fn style_records(bytes: &[u8]) -> Vec<Record> {
    let mut owners = Vec::new();
    let mut out: Vec<Record> = Vec::new();
    for leaf in leaves(bytes).expect("leaves") {
        let Some(field) = leaf.path.strip_prefix("Style17.") else {
            continue;
        };
        let owner = leaf.owner.expect("an owner");
        let i = owners.iter().position(|&o| o == owner).unwrap_or_else(|| {
            owners.push(owner);
            out.push(Record::new());
            out.len() - 1
        });
        out[i].insert(field.to_string(), leaf.value);
    }
    out
}

/// The stored value of item `id`: its type and the value.
fn item(record: &Record, id: u32) -> Vec<(String, LeafValue)> {
    let prefix = format!("items[{id}].");
    let found: Vec<_> = record
        .iter()
        .filter(|(k, _)| k.starts_with(&prefix) && !k.ends_with("strokes?"))
        .map(|(k, v)| (k[prefix.len()..].to_string(), v.clone()))
        .collect();
    assert!(!found.is_empty(), "no item {id}");
    found
}

fn current(records: &[Record]) -> &Record {
    records.last().expect("a style")
}

fn env() -> WriteEnv {
    WriteEnv::new(0, 0)
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let written = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (written.bytes, written.notes)
}

fn read(file: &str) -> (Vec<u8>, Model, Release) {
    let source = corpus_bytes(file);
    let release = RawModel::parse(&source)
        .unwrap()
        .release()
        .expect("a release");
    let m = Model::parse(&source).unwrap();
    (source, m, release)
}

/// The count of the notes of `family`, one note at most.
fn replaced(notes: &[Note], family: CarriedFamily) -> usize {
    let kind = NoteKind::CarriedValueReplaced(family);
    let found: Vec<_> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(found.len() <= 1, "{found:?}");
    found.first().map_or(0, |n| n.count().expect("a count"))
}

fn styles_noted(notes: &[Note]) -> (usize, usize) {
    (
        replaced(notes, CarriedFamily::UndecodedField),
        replaced(notes, CarriedFamily::WorkingStyle),
    )
}

fn recolored(mut r: RenderingOptions) -> RenderingOptions {
    r.edge_color = [10, 20, 30, 255];
    r
}

fn display(m: &Model) -> RenderingOptions {
    m.rendering().expect("display settings").clone()
}

fn edit_display(m: &mut Model) {
    let r = recolored(display(m));
    m.set_rendering(Some(r)).unwrap();
}

fn nth_style(m: &Model, i: usize) -> StyleId {
    m.styles().nth(i).expect("a style")
}

fn edit_style(m: &mut Model, i: usize) {
    let id = nth_style(m, i);
    let settings = recolored(m.style(id).unwrap().settings().clone());
    m.style_mut(id).unwrap().set_settings(settings).unwrap();
}

// ------------------------------------------------------- kept while as read

/// The census rows: `path` comes back at the file's own release.
fn kept(file: &str, path: &str) {
    let source = corpus_bytes(file);
    let census =
        census::census(&source, false, file).unwrap_or_else(|_| panic!("{file}: no census"));
    let lost: Vec<_> = census.diffs.iter().filter(|d| d.path == path).collect();
    assert!(
        lost.is_empty(),
        "{file}: {} {path} differ, the first {:?}",
        lost.len(),
        lost[0]
    );
    let (_, m, release) = read(file);
    let written = write(&m, release).0;
    let field = path.strip_prefix("Style17.").expect("a style path");
    let values = |bytes: &[u8]| -> Vec<Option<LeafValue>> {
        let records = style_records(bytes);
        records.iter().map(|r| r.get(field).cloned()).collect()
    };
    let held = values(&source);
    assert!(held.iter().any(Option::is_some), "{file}: no {path}");
    assert_eq!(values(&written), held, "{file}: {path}");
}

macro_rules! rows {
    ($($test:ident: $path:literal in $($file:expr),+;)*) => {$(
        #[test]
        fn $test() {
            for file in [$($file),+] {
                kept(file, $path);
            }
        }
    )*};
}

rows! {
    edge_color_keeps_its_type_5: "Style17.items[1014].rgba" in SKETCHY;
    edge_color_gains_no_type_4: "Style17.items[1014].u32" in SKETCHY;
    front_face_keeps_its_type_5: "Style17.items[2002].rgba" in SKETCHY;
    front_face_gains_no_type_4: "Style17.items[2002].u32" in SKETCHY;
    back_face_keeps_its_type_5: "Style17.items[2003].rgba" in SKETCHY;
    back_face_gains_no_type_4: "Style17.items[2003].u32" in SKETCHY;
    background_keeps_its_type_5: "Style17.items[4000].rgba" in SKETCHY;
    background_gains_no_type_4: "Style17.items[4000].u32" in SKETCHY;
    sky_keeps_its_type_5: "Style17.items[4001].rgba" in SKETCHY;
    sky_gains_no_type_4: "Style17.items[4001].u32" in SKETCHY;
    ground_keeps_its_type_5: "Style17.items[4003].rgba" in SKETCHY;
    ground_gains_no_type_4: "Style17.items[4003].u32" in SKETCHY;
    selected_keeps_its_type_5: "Style17.items[7000].rgba" in SKETCHY;
    selected_gains_no_type_4: "Style17.items[7000].u32" in SKETCHY;
    locked_keeps_its_type_5: "Style17.items[7001].rgba" in SKETCHY;
    locked_gains_no_type_4: "Style17.items[7001].u32" in SKETCHY;
    guides_keeps_its_type_5: "Style17.items[7002].rgba" in SKETCHY;
    guides_gains_no_type_4: "Style17.items[7002].u32" in SKETCHY;
    color_7003_keeps_its_type_5: "Style17.items[7003].rgba" in SKETCHY;
    color_7003_gains_no_type_4: "Style17.items[7003].u32" in SKETCHY;
    color_7004_keeps_its_type_5: "Style17.items[7004].rgba" in SKETCHY;
    color_7004_gains_no_type_4: "Style17.items[7004].u32" in SKETCHY;
    section_cut_keeps_its_type_5: "Style17.items[7005].rgba" in SKETCHY;
    section_cut_gains_no_type_4: "Style17.items[7005].u32" in SKETCHY;
    xray_opacity_keeps_the_current_value:
        "Style17.items[2008].f64" in BOX_2013, ORDER_2013;
    dashes_keep_the_current_value:
        "Style17.items[1016].u8" in DASHES_2019, DASHES_2020;
    hidden_objects_keep_the_current_value: "Style17.items[7010].u8" in HIDDEN;
}

#[test]
fn an_unrelated_edit_keeps_the_current_style() {
    let (_, mut m, release) = read(BOX_2013);
    m.add_layer("another").unwrap();
    let (written, notes) = write(&m, release);
    let records = style_records(&written);
    assert_eq!(
        item(current(&records), 2008),
        [("f64".into(), LeafValue::Float(0.65))]
    );
    assert_eq!(styles_noted(&notes), (0, 0));
}

#[test]
fn another_stream_release_keeps_the_current_style() {
    let (_, m, _) = read(BOX_2013);
    let records = style_records(&write(&m, Release::R2017).0);
    assert_eq!(
        item(current(&records), 2008),
        [("f64".into(), LeafValue::Float(0.65))]
    );
}

#[test]
fn display_settings_set_back_keep_the_current_style() {
    let (source, mut m, release) = read(BOX_2013);
    let as_read = display(&m);
    edit_display(&mut m);
    m.set_rendering(Some(as_read)).unwrap();
    let (written, notes) = write(&m, release);
    assert_eq!(
        item(current(&style_records(&written)), 2008),
        item(current(&style_records(&source)), 2008)
    );
    assert_eq!(styles_noted(&notes), (0, 0));
}

#[test]
fn a_renamed_style_keeps_its_items() {
    let (source, mut m, release) = read(SKETCHY);
    let id = nth_style(&m, 0);
    m.style_mut(id).unwrap().set_name("renamed").unwrap();
    let (written, notes) = write(&m, release);
    let (held, records) = (style_records(&source), style_records(&written));
    for id in COLOR_ITEMS {
        assert_eq!(item(&records[0], id), item(&held[0], id), "item {id}");
    }
    assert_eq!(replaced(&notes, CarriedFamily::UndecodedField), 0);
}

// ----------------------------------------------- after an edit of the owner

/// The display settings are the current style's owner and no list
/// style's: the current settings are derived, with the display settings'
/// X-ray opacity, and the list style is as it was.
#[test]
fn edited_display_settings_derive_the_current_style_with_a_note() {
    let (_, mut m, release) = read(BOX_2013);
    assert_eq!(display(&m).xray_opacity, 0.5);
    edit_display(&mut m);
    let (written, notes) = write(&m, release);
    let records = style_records(&written);
    assert_eq!(
        item(current(&records), 2008),
        [("f64".into(), LeafValue::Float(0.5))]
    );
    assert_eq!(
        item(&records[0], 2008),
        [("f64".into(), LeafValue::Float(0.65))]
    );
    assert_eq!(styles_noted(&notes), (0, 1));
}

/// The active style is an owner of the current style too.
#[test]
fn an_edited_active_style_derives_the_current_style_with_a_note() {
    let (_, mut m, release) = read(BOX_2013);
    edit_style(&mut m, 0);
    let (written, notes) = write(&m, release);
    assert_eq!(
        item(current(&style_records(&written)), 2008),
        [("f64".into(), LeafValue::Float(0.5))]
    );
    assert_eq!(replaced(&notes, CarriedFamily::WorkingStyle), 1);
}

/// The edited style's colors are written as the writer stores them, type
/// 4, and so are the current settings', whose owner it is as well.
#[test]
fn an_edited_style_takes_the_writers_items_with_a_note() {
    let (_, mut m, release) = read(SKETCHY);
    edit_style(&mut m, 0);
    let (written, notes) = write(&m, release);
    let records = style_records(&written);
    for record in [&records[0], current(&records)] {
        for id in COLOR_ITEMS {
            assert_eq!(item(record, id)[0].0, "u32", "item {id}");
        }
    }
    assert_eq!(styles_noted(&notes), (1, 1));
}

/// Removing the strokes edits the style as a change of its settings does.
#[test]
fn removed_strokes_take_the_writers_items_with_a_note() {
    let (_, mut m, release) = read(SKETCHY);
    let id = nth_style(&m, 0);
    m.style_mut(id).unwrap().set_strokes(None).unwrap();
    let (written, notes) = write(&m, release);
    assert_eq!(item(&style_records(&written)[0], 4000)[0].0, "u32");
    assert_eq!(replaced(&notes, CarriedFamily::UndecodedField), 1);
}

/// Making another style the active one edits neither list style.
#[test]
fn another_active_style_keeps_the_list_styles_items() {
    let (source, mut m, release) = read(SKETCHY);
    let other = nth_style(&m, 1);
    m.set_active_style(Some(other)).unwrap();
    let (written, notes) = write(&m, release);
    let (held, records) = (style_records(&source), style_records(&written));
    for id in COLOR_ITEMS {
        assert_eq!(item(&records[0], id), item(&held[0], id), "item {id}");
    }
    assert_eq!(replaced(&notes, CarriedFamily::UndecodedField), 0);
}

/// Carried items do not hide an item the caller set.
#[test]
fn an_edited_item_is_written() {
    let (_, mut m, release) = read(SKETCHY);
    let id = nth_style(&m, 0);
    let mut items = m.style(id).unwrap().items().to_vec();
    items.push(skpwright::StyleItem {
        id: 8999,
        value: StyleValue::Int(7),
    });
    m.style_mut(id).unwrap().set_items(items).unwrap();
    let written = write(&m, release).0;
    assert_eq!(
        item(&style_records(&written)[0], 8999),
        [("u32".into(), LeafValue::Int(7))]
    );
}

/// An edit the writer's values agree with replaces nothing.
#[test]
fn a_derived_value_equal_to_the_one_read_gets_no_note() {
    let (_, mut m, release) = read(BOX_2017);
    edit_display(&mut m);
    assert_eq!(styles_noted(&write(&m, release).1), (0, 0));
}

#[test]
fn an_unedited_model_gets_no_style_note() {
    for file in [
        BOX_2013,
        SKETCHY,
        HIDDEN,
        DASHES_2019,
        DASHES_2020,
        GUID_FILE,
    ] {
        let (_, m, release) = read(file);
        assert_eq!(styles_noted(&write(&m, release).1), (0, 0), "{file}");
    }
}

// ---------------------------------------------------- across the containers

/// The items of the current-settings document of a 2021+ file, each the
/// whole element.
fn document_items(bytes: &[u8]) -> BTreeMap<u32, String> {
    let xml = written::current_and_named(bytes).0;
    let open = "<sty:item id=\"";
    xml.match_indices(open)
        .map(|(at, _)| {
            let rest = &xml[at + open.len()..];
            let id = rest[..rest.find('"').expect("an id")]
                .parse()
                .expect("an id");
            let element = written::item(&xml, id).expect("an element");
            (id, element.to_string())
        })
        .collect()
}

fn watermark_count(element: &str) -> usize {
    let (_, rest) = element
        .split_once("wmlist count=\"")
        .expect("a watermark list");
    rest[..rest.find('"').expect("a count")]
        .parse()
        .expect("a count")
}

fn xray(value: &str) -> Option<(u32, String)> {
    Some((7, value.to_string()))
}

fn document_xray(bytes: &[u8]) -> Option<(u32, String)> {
    written::value(&written::current_and_named(bytes).0, 2008)
}

/// The web app's conversions, `2026/box.skp` and `2026/style-sketchy.skp`,
/// hold item 2008 = 0.65 in their `_1` document, the value of the stored
/// current style, and 0.65 in the display record `0x7378` (+179 of the
/// stream's display settings, which holds 0.65 in both 2017 files too). The
/// conversion moved 0.65 to both places.
#[test]
fn the_other_container_takes_the_current_xray_opacity() {
    for name in ["box", "style-sketchy"] {
        let twin = corpus_bytes(&format!("2026/{name}.skp"));
        let w = written::root(&twin);
        let record = written::only(written::view_rendering(&w), 0x7378, "view");
        assert_eq!(written::leaf(record), 0.65_f64.to_le_bytes(), "{name}");
        assert_eq!(document_xray(&twin), xray("0.65000000000000002"), "{name}");
        let (_, m, _) = read(&format!("2017/{name}.skp"));
        let written = write(&m, Release::R2026).0;
        assert_eq!(
            document_xray(&written),
            document_xray(&twin),
            "{name}: item 2008"
        );
    }
}

/// Every item both documents hold, element for element, apart from 5001.
///
/// Item 5001 is the watermark list, a count and pointers, written live from
/// the model. The twin's two watermarks (`MODEL SPACE` and a screen image)
/// are not in the 2017 source: the web app's conversion added them, so a
/// write of the source cannot hold them. What the written file does hold
/// there is asserted instead.
fn matches_the_twin(name: &str) {
    const WATERMARKS: u32 = 5001;
    let twin = document_items(&corpus_bytes(&format!("2026/{name}.skp")));
    let (_, m, _) = read(&format!("2017/{name}.skp"));
    let bytes = write(&m, Release::R2026).0;
    let written = document_items(&bytes);
    assert!(written.contains_key(&2008) && twin.contains_key(&2008));
    let differing: Vec<u32> = written
        .iter()
        .filter(|&(&id, v)| id != WATERMARKS && twin.get(&id).is_some_and(|t| t != v))
        .map(|(&id, _)| id)
        .collect();
    assert_eq!(differing, [0u32; 0], "{name}: items that differ");
    assert_eq!(m.watermarks().count(), 0, "{name}: the source's watermarks");
    assert_eq!(watermark_count(&written[&WATERMARKS]), 0, "{name}");
}

#[test]
fn the_box_current_document_equals_the_twins() {
    matches_the_twin("box");
}

#[test]
fn the_sketchy_current_document_equals_the_twins() {
    matches_the_twin("style-sketchy");
}

/// `2013/box.skp` holds 0.65 in its current style and 0.5 in its display
/// settings.
#[test]
fn the_other_container_keeps_the_current_style() {
    let (_, m, _) = read(BOX_2013);
    assert_eq!(display(&m).xray_opacity, 0.5);
    let (written, notes) = write(&m, Release::R2026);
    assert_eq!(document_xray(&written), xray("0.65000000000000002"));
    assert_eq!(replaced(&notes, CarriedFamily::WorkingStyle), 0);
}

/// The file whose two places differ: in `2017/box.skp` they agree, so
/// nothing is replaced there after an edit of another setting.
#[test]
fn edited_display_settings_derive_the_current_document_with_a_note() {
    let (_, mut m, _) = read(BOX_2013);
    edit_display(&mut m);
    let (written, notes) = write(&m, Release::R2026);
    assert_eq!(document_xray(&written), xray("0.5"));
    assert_eq!(replaced(&notes, CarriedFamily::WorkingStyle), 1);
}

/// The other way: `2026/box.skp` written as a stream file holds the
/// document's value in the stored current style.
#[test]
fn a_2026_model_written_for_2017_holds_the_current_xray_opacity() {
    let (_, m, _) = read("2026/box.skp");
    let records = style_records(&write(&m, Release::R2017).0);
    assert_eq!(
        item(current(&records), 2008),
        [("f64".into(), LeafValue::Float(0.65))]
    );
}

// --------------------------------------------- the current style's own GUID

/// The GUID of the current-settings record in `model.dat`.
const CURRENT_GUID: &str = "model.dat/01f4/0206/6978/697b/6b6c/6b6d";

fn guid(bytes: &[u8]) -> Vec<LeafValue> {
    let found: Vec<_> = leaves(bytes)
        .expect("leaves")
        .into_iter()
        .filter(|l| l.path == CURRENT_GUID)
        .map(|l| l.value)
        .collect();
    assert_eq!(found.len(), 1);
    found
}

fn to_archive(m: &RawModel, target: ArchiveTarget) -> Vec<u8> {
    m.to_archive_with(target, env())
        .unwrap_or_else(|e| panic!("{target:?}: {e}"))
        .0
}

fn own_row(m: &RawModel) -> ArchiveTarget {
    ArchiveTarget::Build(Build::of_model(m).expect("a row"))
}

#[test]
fn the_current_style_keeps_its_guid() {
    let source = corpus_bytes(GUID_FILE);
    let m = RawModel::parse(&source).unwrap();
    for target in [
        own_row(&m),
        ArchiveTarget::ByContent,
        ArchiveTarget::Revision(Revision::R18),
    ] {
        assert_eq!(guid(&to_archive(&m, target)), guid(&source), "{target:?}");
    }
}

/// The GUID is state of the record, not a value of the settings.
#[test]
fn edited_display_settings_keep_the_current_styles_guid() {
    let source = corpus_bytes(GUID_FILE);
    let mut m = RawModel::parse(&source).unwrap();
    let r = m.rendering.take().expect("display settings");
    m.rendering = Some(recolored(r));
    assert_eq!(guid(&to_archive(&m, own_row(&m))), guid(&source));
}

/// The GUIDs of the style list, in the order stored.
fn list_guids(bytes: &[u8]) -> Vec<LeafValue> {
    const LIST_GUID: &str = "model.dat/01f4/0206/6978/6979/6b6c/6b6d";
    let all = leaves(bytes).expect("leaves");
    let found = all.into_iter().filter(|l| l.path == LIST_GUID);
    found.map(|l| l.value).collect()
}

/// The carried GUID belongs to the current settings of the active style as
/// read. After a change of active style the writer derives it from the new
/// one.
#[test]
fn a_change_of_active_style_derives_the_current_styles_guid() {
    let (source, mut m, release) = read("2026/style-sketchy.skp");
    let other = nth_style(&m, 1);
    m.set_active_style(Some(other)).unwrap();
    let written = write(&m, release).0;
    assert_ne!(guid(&written), guid(&source));
    assert_eq!(guid(&written)[0], list_guids(&written)[1]);
}

/// A current-settings record the caller set is not the one the GUID was
/// read with.
#[test]
fn a_set_current_style_derives_the_current_styles_guid() {
    let (source, mut m, release) = read(GUID_FILE);
    assert_ne!(guid(&source)[0], list_guids(&source)[0], "the evidence");
    let name = m.style(nth_style(&m, 0)).unwrap().name().to_string();
    m.set_current_style(Some(CurrentStyle {
        name: format!("{name}_1"),
        description: "of its own".into(),
        modified: true,
    }))
    .unwrap();
    let written = write(&m, release).0;
    assert_ne!(guid(&written), guid(&source));
    assert_eq!(guid(&written)[0], list_guids(&written)[0]);
}

/// A stream file has one GUID for the current style, the header's, which
/// comes from the active style. A carried GUID that differs from it is
/// counted. In `2026/box.skp` the two are one.
#[test]
fn a_stream_target_notes_a_current_guid_of_its_own() {
    for (file, count) in [(GUID_FILE, 1), ("2026/box.skp", 0)] {
        let (_, m, _) = read(file);
        let notes = write(&m, Release::R2017).1;
        assert_eq!(
            replaced(&notes, CarriedFamily::WorkingStyle),
            count,
            "{file}"
        );
    }
}

// ------------------------------------- items 1016 and 7010 follow settings

const BOX_2019: &str = "2019/box.skp";

/// Item `id` of the current settings and of the first list style.
fn current_and_listed(bytes: &[u8], id: u32) -> (LeafValue, LeafValue) {
    let records = style_records(bytes);
    let value = |r: &Record| item(r, id).remove(0).1;
    (value(current(&records)), value(&records[0]))
}

/// Writes `file` at its own release after `edit` of its display settings.
fn after_display(file: &str, edit: impl FnOnce(&mut RenderingOptions)) -> Vec<u8> {
    let (_, mut m, release) = read(file);
    let mut r = display(&m);
    edit(&mut r);
    m.set_rendering(Some(r)).unwrap();
    write(&m, release).0
}

fn recolor(r: &mut RenderingOptions) {
    r.edge_color = [10, 20, 30, 255];
}

fn flags(current: i128, listed: i128) -> (LeafValue, LeafValue) {
    (LeafValue::Int(current), LeafValue::Int(listed))
}

/// `2019/box.skp` has dashes on. The list style is not the settings' and
/// keeps its own item. SketchUp stores the same pair in
/// `2019/edge-dashes-off.skp`: 0 in the current settings, 1 in the style.
#[test]
fn dashes_turned_off_are_written_to_item_1016() {
    let written = after_display(BOX_2019, |r| r.dashes = Some(false));
    assert_eq!(current_and_listed(&written, 1016), flags(0, 1));
}

#[test]
fn dashes_turned_on_are_written_to_item_1016() {
    let written = after_display(DASHES_2019, |r| r.dashes = Some(true));
    assert_eq!(current_and_listed(&written, 1016), flags(1, 1));
}

#[test]
fn dashes_left_off_stay_off_after_another_edit() {
    let written = after_display(DASHES_2019, recolor);
    assert_eq!(current_and_listed(&written, 1016), flags(0, 1));
}

/// Both hidden switches are set together here: a release before 2020
/// stores one, and which of the two item 7010 follows when they differ is
/// not settled by these files.
#[test]
fn hidden_switches_turned_on_are_written_to_item_7010() {
    let written = after_display(DASHES_2019, |r| {
        r.hidden_geometry = true;
        r.hidden_objects = true;
    });
    assert_eq!(current_and_listed(&written, 7010), flags(1, 0));
}

#[test]
fn hidden_switches_turned_off_are_written_to_item_7010() {
    let written = after_display(HIDDEN, |r| {
        r.hidden_geometry = false;
        r.hidden_objects = false;
    });
    assert_eq!(current_and_listed(&written, 7010), flags(0, 0));
}

/// SketchUp Make 2017 stores 1 in the current settings and 0 in the list
/// style of this file.
#[test]
fn hidden_switches_left_on_stay_on_after_another_edit() {
    let written = after_display(HIDDEN, recolor);
    assert_eq!(current_and_listed(&written, 7010), flags(1, 0));
}

/// FNV-1a, to pin a whole written file.
fn fingerprint(bytes: &[u8]) -> (usize, u64) {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    (bytes.len(), hash)
}

/// A pin of the unedited writes: a fix of the two items after an edit
/// leaves them as they are. A deliberate change of the writer elsewhere
/// renews it.
#[test]
fn unedited_writes_of_the_item_files_are_unchanged() {
    for (file, pinned) in [
        (BOX_2019, (138_784, 0x12d2_b2ab_9187_6495)),
        (DASHES_2019, (138_784, 0x66ac_8fb6_da50_865b)),
        (HIDDEN, (136_715, 0x7daf_756d_8846_02ab)),
    ] {
        let (_, m, release) = read(file);
        assert_eq!(fingerprint(&write(&m, release).0), pinned, "{file}");
    }
}

// ------------------------------------- item 7010 of a 2021+ current style

/// Item 7010 of the current-settings document of a 2021+ file, its folder
/// ending in `_1`, and of the documents of the list styles.
fn try_archive_7010(bytes: &[u8]) -> (Option<LeafValue>, Vec<LeafValue>) {
    let (mut current, mut listed) = (None, Vec::new());
    for leaf in leaves(bytes).expect("leaves") {
        if !leaf.path.ends_with("item[7010]/{G:1.0/types}variant#text") {
            continue;
        }
        if leaf.path.contains("_1/style.xml/") {
            current = Some(leaf.value);
        } else {
            listed.push(leaf.value);
        }
    }
    (current, listed)
}

fn archive_7010(bytes: &[u8]) -> (LeafValue, Vec<LeafValue>) {
    let (current, listed) = try_archive_7010(bytes);
    (current.expect("a current item 7010"), listed)
}

/// Writes `file` for `release` with the two hidden switches set.
fn hidden_for(file: &str, release: Release, geometry: bool, objects: bool) -> Vec<u8> {
    let mut m = read(file).1;
    let mut r = display(&m);
    (r.hidden_geometry, r.hidden_objects) = (geometry, objects);
    m.set_rendering(Some(r)).unwrap();
    write(&m, release).0
}

/// The active style of each file holds 0 and keeps it.
#[test]
fn a_2021_on_current_style_follows_the_hidden_switches() {
    for file in [HIDDEN, "2017/box.skp", "2026/box.skp"] {
        for release in [Release::R2021, Release::R2027] {
            for (geometry, objects) in [(true, true), (true, false), (false, true)] {
                let written = hidden_for(file, release, geometry, objects);
                assert_eq!(
                    archive_7010(&written),
                    (LeafValue::Int(1), vec![LeafValue::Int(0)]),
                    "{file}, {release:?}: {geometry} {objects}"
                );
            }
        }
    }
}

/// `HIDDEN` holds 1 in its current settings.
#[test]
fn a_2021_on_current_style_follows_the_switches_turned_off() {
    for release in [Release::R2021, Release::R2027] {
        let written = hidden_for(HIDDEN, release, false, false);
        assert_eq!(
            archive_7010(&written),
            (LeafValue::Int(0), vec![LeafValue::Int(0)]),
            "{release:?}"
        );
    }
}

/// Every style document of the committed saves of 2021 to 2027 holds item
/// 7010. A style the model holds without it, with both hidden switches off,
/// is written with it off.
fn every_style_holds_7010_off(m: &Model, what: &str) {
    let releases = (Release::ALL.into_iter()).filter(|r| r.container() == Container::Archive);
    for release in releases {
        let (written, _) = write(m, release);
        // A model with no style is written with the default one.
        let listed = m.styles().count().max(1);
        assert_eq!(
            try_archive_7010(&written),
            (Some(LeafValue::Int(0)), vec![LeafValue::Int(0); listed]),
            "{what}, {release:?}"
        );
    }
}

#[test]
fn a_built_model_writes_item_7010() {
    every_style_holds_7010_off(&Model::new(), "a built model");
}

#[test]
fn a_release_3_model_writes_item_7010() {
    every_style_holds_7010_off(&read("3/box.skp").1, "3/box.skp");
}

#[test]
fn a_style_whose_items_were_replaced_writes_item_7010() {
    let mut m = read("2017/box.skp").1;
    for id in m.styles().collect::<Vec<_>>() {
        m.style_mut(id).unwrap().set_items(Vec::new()).unwrap();
    }
    every_style_holds_7010_off(&m, "2017/box.skp without items");
}
