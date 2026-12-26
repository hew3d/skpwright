//! The note of a carried value that a write does not write as read, one
//! family at a time: every place a value is dropped or replaced gives one
//! note of its family with the count of what was lost, and a write whose
//! bytes equal the read ones gives none.
//!
//! Families covered elsewhere: `FileLevelRecord` and `ArchiveEntry`
//! (`unrecognized_content.rs`), `NestedBlock` (`nested_dictionaries.rs`),
//! `OptionSet` (`carried_option_sets.rs`), the fitting records of
//! `WatermarkImage` (`carried_file_values.rs`), the unread values of
//! `MaterialBlock` (`material_dictionaries.rs`), the transparency of
//! `MaterialSource` (`material_transparency.rs`), and the stream target of
//! the current style's GUID and an edited current style
//! (`stream_styles.rs`).
//!
//! Where the target has no place for a value, one equal to what the writer
//! gives an owner that carries nothing is not noted (R20.1). The name of an
//! archive entry is no value, and a definition's own layer record is not
//! counted at an archive write (R20.7).
//!
//! No spec, with the reason:
//!
//! - The stream writer reading every carried value from the matched copy
//!   (R2.9) changes no byte and no count: each accessor checks its own
//!   fingerprint.
//! - A set color of a colorized texture with two places also drops the
//!   stored transparency, which is counted for the material already.
//! - A line style's dictionary written at release 2019, which SketchUp 2027
//!   does not read: no finding kind names it.
//! - An edited line style: the twelve are stock and no call changes them.
#![cfg(feature = "unstable")]

mod common;
mod written;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Build, Record};
use skpwright::{CarriedFamily, CurrentStyle, Model, Note, NoteKind, Release, WriteOptions};
use written::{doc, env};

const CLIP: &str = "2021/Clip2040_v1.skp";
const SPACER: &str = "2021/SpacerConnector.skp";
const AXES: &str = "2023/test_axes.skp";
const EXPORT: &str = "2024/test_export.skp";
const SEED: &str = "2024/startup_seed.skp";
const FORMULAS: &str = "2024/formulas.skp";
const SLOT: &str = "2022/v_slot_RPI_mount.skp";
const BOX: &str = "2026/box.skp";
const SCENES: &str = "2026/two-scenes.skp";
const THEATER: &str = "third-party/theater-2026.skp";
const AIRBRUSH: &str = "pairs/webapp/box-sty-airbrush.skp";

// ---------------------------------------------------------------- helpers

fn parse(bytes: &[u8]) -> Model {
    Model::parse(bytes).expect("parses")
}

fn model(file: &str) -> Model {
    parse(&corpus_bytes(file))
}

fn raw(file: &str) -> RawModel {
    RawModel::parse(&corpus_bytes(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn public(m: RawModel) -> Model {
    Model::from_raw(m)
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let w = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (w.bytes, w.notes)
}

fn own(m: &Model) -> Release {
    m.release().expect("a release")
}

fn at_own(m: &Model) -> (Vec<u8>, Vec<Note>) {
    write(m, own(m))
}

/// The count of the one note of `family`, 0 where there is none.
fn noted(notes: &[Note], family: CarriedFamily) -> usize {
    let kind = NoteKind::CarriedValueReplaced(family);
    let found: Vec<_> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(found.len() <= 1, "one note per family: {found:?}");
    found.first().map_or(0, |n| n.count().expect("a count"))
}

/// Every replaced-value note, whatever its family.
fn replaced_notes(notes: &[Note]) -> Vec<(CarriedFamily, Option<usize>)> {
    (notes.iter())
        .filter_map(|n| match n.kind() {
            NoteKind::CarriedValueReplaced(f) => Some((f, n.count())),
            _ => None,
        })
        .collect()
}

/// `u16 tag | u32 length | payload` records.
fn split(mut d: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut out = Vec::new();
    while d.len() >= 6 {
        let tag = u16::from_le_bytes([d[0], d[1]]);
        let n = u32::from_le_bytes([d[2], d[3], d[4], d[5]]) as usize;
        out.push((tag, d[6..6 + n].to_vec()));
        d = &d[6 + n..];
    }
    out
}

fn join(records: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (tag, data) in records {
        out.extend(tag.to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    }
    out
}

/// `file` with the fields of `meta/meta.dat` changed by `f`.
fn with_meta(file: &str, f: impl FnOnce(&mut Vec<(u16, Vec<u8>)>)) -> Vec<u8> {
    let mut d = ArchiveDocument::open(&corpus_bytes(file)).expect("opens");
    let mut top = split(d.entry("meta/meta.dat").expect("meta.dat"));
    let mut fields = split(&top[0].1);
    f(&mut fields);
    top[0].1 = join(&fields);
    d.set_entry("meta/meta.dat", join(&top));
    d.write().expect("writes")
}

/// `file` with every record of tag `tag` changed by `f`.
fn with_records(file: &str, tag: u16, f: impl Fn(&mut Record)) -> Vec<u8> {
    fn visit(r: &mut Record, tag: u16, f: &dyn Fn(&mut Record)) {
        if r.tag == tag {
            f(r);
        } else if let Some(kids) = r.children_mut() {
            kids.iter_mut().for_each(|k| visit(k, tag, f));
        }
    }
    let mut d = doc(&corpus_bytes(file));
    let mut tree = d.tree().expect("a tree");
    visit(&mut tree, tag, &f);
    d.set_tree(&tree);
    d.write().expect("writes")
}

/// `file` with the first record of tag `tag` changed by `f`.
fn with_first_record(file: &str, tag: u16, f: impl Fn(&mut Vec<u8>)) -> Vec<u8> {
    let done = std::cell::Cell::new(false);
    with_records(file, tag, |r| {
        if !done.replace(true) {
            let mut payload = written::leaf(r).to_vec();
            f(&mut payload);
            *r = Record::leaf(tag, payload);
        }
    })
}

// ------------------------------------------------------------ CameraByte

/// `theater-2026.skp` holds `0x34ce` = 1 on 31 definition cameras. A stream
/// file has no place for the byte.
#[test]
fn camera_bytes_are_counted_at_a_stream_write() {
    let (_, notes) = write(&model(THEATER), Release::R2017);
    assert_eq!(noted(&notes, CarriedFamily::CameraByte), 31, "{notes:?}");
}

#[test]
fn an_edited_camera_counts_its_byte() {
    let mut m = raw(THEATER);
    for d in &mut m.definitions {
        if let Some(c) = d.thumbnail_camera.as_mut() {
            c.fov_deg += 1.0;
        }
    }
    let (_, notes) = at_own(&public(m));
    assert_eq!(noted(&notes, CarriedFamily::CameraByte), 31, "{notes:?}");
}

#[test]
fn an_unedited_camera_byte_gets_no_note() {
    let (_, notes) = at_own(&model(THEATER));
    assert_eq!(noted(&notes, CarriedFamily::CameraByte), 0, "{notes:?}");
}

// ------------------------------------------------------------- PaintFlag

#[test]
fn paint_flags_are_counted_at_a_stream_write() {
    for (file, count) in [(SPACER, 1), (SCENES, 2)] {
        let (_, notes) = write(&model(file), Release::R2017);
        assert_eq!(
            noted(&notes, CarriedFamily::PaintFlag),
            count,
            "{file}: {notes:?}"
        );
    }
}

#[test]
fn an_edited_view_counts_its_paint_flag() {
    let mut m = raw(SPACER);
    m.rendering.as_mut().unwrap().background[0] ^= 0xFF;
    let (_, notes) = at_own(&public(m));
    assert_eq!(noted(&notes, CarriedFamily::PaintFlag), 1, "{notes:?}");
}

/// `{21.0.339}` holds no `0x7382`: the value has no place at that row.
#[test]
fn a_row_without_the_paint_flag_counts_it() {
    let m = raw(SPACER);
    let row = Build::rows()
        .iter()
        .copied()
        .find(|&b| {
            let (bytes, _) = match m.to_archive_with(ArchiveTarget::Build(b), env()) {
                Ok(w) => w,
                Err(_) => return false,
            };
            RawModel::parse(&bytes).is_ok_and(|r| r.version == "{21.0.339}")
        })
        .expect("a row of {21.0.339}");
    let (_, notes) = m
        .to_archive_with(ArchiveTarget::Build(row), env())
        .expect("writes");
    assert_eq!(noted(&notes, CarriedFamily::PaintFlag), 1, "{notes:?}");
}

// ------------------------------------------------------------ MetaString

/// `startup_seed.skp` holds `0x6a` and `0x6b`; its `0x77` is that of its
/// own row and is not counted.
#[test]
fn meta_strings_are_counted_at_a_stream_write() {
    let (_, notes) = write(&model(SEED), Release::R2017);
    assert_eq!(noted(&notes, CarriedFamily::MetaString), 2, "{notes:?}");
}

/// No committed file holds `0x6c` or `0x6e`.
#[test]
fn all_four_meta_strings_are_counted_at_a_stream_write() {
    let file = with_meta(BOX, |fields| {
        for tag in [0x6A, 0x6B, 0x6C, 0x6E] {
            let field = fields.iter_mut().find(|r| r.0 == tag).expect("the field");
            field.1 = b"text".to_vec();
        }
    });
    let (_, notes) = write(&parse(&file), Release::R2017);
    assert_eq!(noted(&notes, CarriedFamily::MetaString), 4, "{notes:?}");
}

/// An empty string is no value.
#[test]
fn empty_meta_strings_get_no_note() {
    let (_, notes) = write(&model(BOX), Release::R2017);
    assert_eq!(noted(&notes, CarriedFamily::MetaString), 0, "{notes:?}");
}

// ------------------------------------------------------------- LineColor

const COLOUR: [u8; 4] = [0x11, 0x22, 0x33, 0x44];

/// `box.skp` with a line-style color no writer's default is, on all twelve.
fn colour_fixture() -> Vec<u8> {
    with_records(BOX, 0x4076, |style| {
        let kids = style.children_mut().expect("a line style");
        let colour = kids.iter_mut().find(|k| k.tag == 0x407B).expect("0x407b");
        *colour = Record::leaf(0x407B, COLOUR.to_vec());
    })
}

#[test]
fn line_colours_are_counted_at_a_stream_write() {
    let (_, notes) = write(&parse(&colour_fixture()), Release::R2017);
    assert_eq!(noted(&notes, CarriedFamily::LineColor), 12, "{notes:?}");
}

/// The line styles are the twelve stock ones of every file, so no edit
/// changes their owner: the only loss is a target with no place.
#[test]
fn line_colours_written_as_read_get_no_note() {
    let (_, notes) = write(&parse(&colour_fixture()), Release::R2027);
    assert_eq!(noted(&notes, CarriedFamily::LineColor), 0, "{notes:?}");
}

// ---------------------------------------------------------- HistoryEntry

/// `box.skp` whose first history entry holds no number `0xcd`.
fn unnumbered_fixture() -> Vec<u8> {
    with_meta(BOX, |fields| {
        let at = fields.iter().position(|r| r.0 == 0x78).expect("0x78");
        let mut wrapper = split(&fields[at].1);
        let mut list = split(&wrapper[0].1);
        let mut entries = split(&list[0].1);
        let mut first = split(&entries[0].1);
        first.retain(|r| r.0 != 0xCD);
        entries[0].1 = join(&first);
        list[0].1 = join(&entries);
        wrapper[0].1 = join(&list);
        fields[at].1 = join(&wrapper);
    })
}

#[test]
fn an_edited_unnumbered_entry_counts_its_missing_number() {
    let file = unnumbered_fixture();
    let mut m = RawModel::parse(&file).unwrap();
    m.save_history[0].time += 1;
    let (_, notes) = at_own(&public(m));
    assert_eq!(noted(&notes, CarriedFamily::HistoryEntry), 1, "{notes:?}");
}

#[test]
fn an_unnumbered_entry_as_read_gets_no_note() {
    let (_, notes) = at_own(&parse(&unnumbered_fixture()));
    assert_eq!(noted(&notes, CarriedFamily::HistoryEntry), 0, "{notes:?}");
}

/// The rows of 2021 hold no number: the written entry equals the read one.
#[test]
fn an_edited_entry_at_a_row_without_numbers_gets_no_note() {
    let mut m = raw(CLIP);
    m.save_history[0].time += 1;
    let (_, notes) = at_own(&public(m));
    assert_eq!(noted(&notes, CarriedFamily::HistoryEntry), 0, "{notes:?}");
}

// -------------------------------------------------------------- OldColor

/// `Clip2040_v1.skp` holds color items of both its documents as variant type
/// 5; a stream write stores them as type 4. The count is of documents.
#[test]
fn old_colours_are_counted_at_a_stream_write() {
    let (_, notes) = write(&model(CLIP), Release::R2017);
    assert_eq!(noted(&notes, CarriedFamily::OldColor), 2, "{notes:?}");
}

/// The colors of the current settings belong to the active style as read.
#[test]
fn another_active_style_counts_the_current_old_colours() {
    let m = raw(AIRBRUSH);
    let active = m.active_style.expect("an active style");
    let mut m = m;
    m.active_style = Some((active + 1) % m.styles.len());
    let (out, notes) = at_own(&public(m));
    let current = doc(&out);
    let current = (current.entry_names().iter())
        .find(|n| n.ends_with("_1/style.xml"))
        .map(|n| String::from_utf8_lossy(current.entry(n).unwrap()).into_owned())
        .expect("the current settings");
    let (kind, _) = written::value(&current, 2002).expect("item 2002");
    assert_eq!(kind, 4, "the color is written in the newer form");
    assert_eq!(noted(&notes, CarriedFamily::OldColor), 1, "{notes:?}");
}

#[test]
fn old_colours_as_read_get_no_note() {
    for file in [CLIP, AIRBRUSH] {
        let (_, notes) = at_own(&model(file));
        assert_eq!(
            noted(&notes, CarriedFamily::OldColor),
            0,
            "{file}: {notes:?}"
        );
    }
}

// ------------------------------------------------------------- StyleText

/// `box-sty-airbrush.skp` with a text in the `0x6b6e` of every style record,
/// the current settings' among them.
fn text_fixture() -> Vec<u8> {
    with_records(AIRBRUSH, 0x6B6E, |r| {
        *r = Record::string(0x6B6E, "kept text");
    })
}

#[test]
fn an_edited_style_counts_its_record_text() {
    let mut m = RawModel::parse(&text_fixture()).unwrap();
    let active = m.active_style.unwrap();
    let other = (0..m.styles.len()).find(|&i| i != active).unwrap();
    m.styles[other].description = "edited".into();
    let (_, notes) = at_own(&public(m));
    assert_eq!(noted(&notes, CarriedFamily::StyleText), 1, "{notes:?}");
}

/// A stream file has no place for the texts: one for each record.
#[test]
fn style_texts_are_counted_at_a_stream_write() {
    let file = text_fixture();
    let m = parse(&file);
    let records = m.styles().count() + 1;
    let (_, notes) = write(&m, Release::R2017);
    assert_eq!(
        noted(&notes, CarriedFamily::StyleText),
        records,
        "{notes:?}"
    );
}

#[test]
fn style_texts_as_read_get_no_note() {
    let (_, notes) = at_own(&parse(&text_fixture()));
    assert_eq!(noted(&notes, CarriedFamily::StyleText), 0, "{notes:?}");
}

// ------------------------------------------------------- MaterialSource

/// `feature-pack.skp` with the second place of the colorized `*1` (0x120c8)
/// made to differ from the tint.
fn second_place_fixture() -> Vec<u8> {
    let mut bytes = corpus_bytes("2017/feature-pack.skp");
    assert_eq!(bytes[0x120c8..0x120cc], [204, 165, 165, 255]);
    bytes[0x120c8..0x120cc].copy_from_slice(&[1, 2, 3, 136]);
    bytes
}

/// The second place is written whole, its alpha too, as the document's
/// `avgColor`. A byte is reported under one kind: the one alpha note, of
/// another material, is the whole report, with or without the change.
#[test]
fn a_stream_second_place_that_reaches_the_document_adds_no_note() {
    let (out, notes) = write(&parse(&second_place_fixture()), Release::R2027);
    let xml = doc(&out);
    let xml = xml.entry("materials/_1/material.xml").expect("*1");
    // 0xAABBGGRR of (1, 2, 3, 136).
    assert!(String::from_utf8_lossy(xml).contains("avgColor=\"2281898497\""));
    assert_eq!(noted(&notes, CarriedFamily::MaterialSource), 0, "{notes:?}");
    let alpha = |notes: &[Note]| {
        (notes.iter())
            .filter(|n| n.kind() == NoteKind::MaterialColorAlpha)
            .map(Note::count)
            .collect::<Vec<_>>()
    };
    let (_, unchanged) = write(&model("2017/feature-pack.skp"), Release::R2027);
    assert_eq!(alpha(&notes), [Some(1)], "{notes:?}");
    assert_eq!(alpha(&notes), alpha(&unchanged));
}

#[test]
fn a_stream_second_place_as_read_gets_no_note() {
    let (_, notes) = at_own(&parse(&second_place_fixture()));
    assert_eq!(noted(&notes, CarriedFamily::MaterialSource), 0, "{notes:?}");
}

// ----------------------------------------------------------- DisplayRecord

/// `v_slot_RPI_mount.skp` holds two display records that differ from the
/// view's settings, and a dimension word `0x5fc5`. A stream file has no
/// place for any: one note, the sum of the two producers.
#[test]
fn display_records_and_the_dimension_word_are_one_note() {
    let (_, notes) = write(&model(SLOT), Release::R2017);
    assert_eq!(noted(&notes, CarriedFamily::DisplayRecord), 3, "{notes:?}");
}

#[test]
fn edited_view_settings_at_another_row_count_both_producers() {
    let mut m = raw(SLOT);
    m.rendering.as_mut().unwrap().background[0] ^= 0xFF;
    let (_, notes) = write(&public(m), Release::R2027);
    assert_eq!(noted(&notes, CarriedFamily::DisplayRecord), 3, "{notes:?}");
}

/// The two records of `test_export.skp` hold a section fill off and a black
/// fill color; the current-settings document holds others.
#[test]
fn edited_view_settings_count_the_display_records() {
    for file in [EXPORT, AXES] {
        let mut m = raw(file);
        m.rendering.as_mut().unwrap().background[0] ^= 0xFF;
        let (_, notes) = at_own(&public(m));
        assert_eq!(
            noted(&notes, CarriedFamily::DisplayRecord),
            2,
            "{file}: {notes:?}"
        );
    }
}

/// An edit after which the writer's records equal the read ones.
#[test]
fn view_settings_set_to_the_records_values_get_no_note() {
    let mut m = raw(EXPORT);
    let r = m.rendering.as_mut().unwrap();
    r.section_fill = Some(false);
    r.section_fill_color = Some([0, 0, 0, 255]);
    let (_, notes) = at_own(&public(m));
    assert_eq!(noted(&notes, CarriedFamily::DisplayRecord), 0, "{notes:?}");
}

/// `0x7384` and `0x7387` of `startup_seed.skp` go with an edit of the view's
/// settings, at its own row and at another.
#[test]
fn an_edited_view_counts_the_own_row_records() {
    for release in [Release::R2024, Release::R2025] {
        let mut m = raw(SEED);
        let r = m.rendering.as_mut().unwrap();
        r.component_axes = !r.component_axes;
        let (_, notes) = write(&public(m), release);
        assert_eq!(
            noted(&notes, CarriedFamily::DisplayRecord),
            2,
            "{release:?}: {notes:?}"
        );
    }
}

#[test]
fn display_records_as_read_get_no_note() {
    for file in [SLOT, EXPORT, AXES, SEED] {
        let (_, notes) = at_own(&model(file));
        assert_eq!(
            noted(&notes, CarriedFamily::DisplayRecord),
            0,
            "{file}: {notes:?}"
        );
    }
}

// ------------------------------------------------------------ WorkingStyle

/// The document of `v_slot_RPI_mount.skp` differs from its display records.
#[test]
fn a_2021_working_style_written_for_2017_is_counted() {
    let (_, notes) = write(&model(SLOT), Release::R2017);
    assert_eq!(noted(&notes, CarriedFamily::WorkingStyle), 1, "{notes:?}");
}

#[test]
fn a_working_style_written_as_read_for_2017_gets_no_note() {
    for file in [BOX, EXPORT, AXES] {
        let (_, notes) = write(&model(file), Release::R2017);
        assert_eq!(
            noted(&notes, CarriedFamily::WorkingStyle),
            0,
            "{file}: {notes:?}"
        );
    }
}

/// The GUID of the current settings of `v_slot_RPI_mount.skp` is its own,
/// and belongs to the settings as read: a current style the caller set takes
/// the active style's.
#[test]
fn a_set_current_style_counts_the_current_guid() {
    let mut m = model(SLOT);
    let id = m.styles().next().expect("a style");
    let name = m.style(id).unwrap().name().to_string();
    m.set_current_style(Some(CurrentStyle {
        name: format!("{name}_1"),
        description: "of its own".into(),
        modified: true,
    }))
    .unwrap();
    let (_, notes) = at_own(&m);
    assert!(noted(&notes, CarriedFamily::WorkingStyle) >= 1, "{notes:?}");
}

// --------------------------------------------- stream list style items (D7)

const SKETCHY_17: &str = "2017/style-sketchy.skp";

/// The X-ray opacity of each list style's document.
fn xray_values(bytes: &[u8]) -> Vec<String> {
    let d = doc(bytes);
    (d.entry_names().iter())
        .filter(|n| n.ends_with("style.xml"))
        .map(|n| {
            let xml = String::from_utf8_lossy(d.entry(n).unwrap()).into_owned();
            written::value(&xml, 2008).expect("item 2008").1
        })
        .collect()
}

/// Every value of a stream list style's items has a place in the documents,
/// so nothing is counted.
#[test]
fn stream_style_items_that_reach_the_documents_get_no_note() {
    let (out, notes) = write(&model(SKETCHY_17), Release::R2027);
    let values = xray_values(&out);
    assert!(!values.is_empty());
    for v in values {
        assert_eq!(v.parse::<f64>().unwrap(), 0.65);
    }
    assert_eq!(noted(&notes, CarriedFamily::UndecodedField), 0, "{notes:?}");
}

// --------------------------------------------- face bits and texts (R17.1)

/// `j-attr-page.skp` stores three faces with bit `0x40`.
#[test]
fn face_bits_are_counted_at_a_stream_write() {
    let (_, notes) = write(&model("2027/j-attr-page.skp"), Release::R2017);
    assert_eq!(noted(&notes, CarriedFamily::UndecodedField), 3, "{notes:?}");
}

/// The four texts of `formulas.skp` lack `0x55ff`, which the writer would
/// write.
#[test]
fn text_records_are_counted_at_a_stream_write() {
    let (_, notes) = write(&model(FORMULAS), Release::R2017);
    assert_eq!(noted(&notes, CarriedFamily::UndecodedField), 4, "{notes:?}");
}

// ------------------------------------------- compared at the site (R13.2, L6)

/// The text records of the file, as written.
fn text_records(bytes: &[u8]) -> Vec<(String, String)> {
    (leaves(bytes).expect("leaves").into_iter())
        .filter(|l| l.path.ends_with("/55fe") || l.path.ends_with("/55ff"))
        .map(|l| {
            let value = match l.value {
                LeafValue::Int(i) => i.to_string(),
                other => format!("{other:?}"),
            };
            (l.path, value)
        })
        .collect()
}

/// A text stored with `0x55fe` = 1 while its leader shows is carried; with
/// the leader hidden the writer's own word is that 1.
#[test]
fn an_edited_text_with_equal_records_gets_no_note() {
    let file = with_first_record("2026/text.skp", 0x55FE, |payload| payload[0] = 1);
    let mut m = RawModel::parse(&file).unwrap();
    assert!(!m.texts[0].leader_hidden, "the first text shows its leader");
    m.texts[0].leader_hidden = true;
    let (out, notes) = at_own(&public(m));
    assert_eq!(text_records(&out), text_records(&file));
    assert_eq!(noted(&notes, CarriedFamily::UndecodedField), 0, "{notes:?}");
}

/// Moving one vertex by 1 mm changes the print of its loops but not the byte
/// written for them.
#[test]
fn a_moved_vertex_whose_loops_are_written_alike_gets_no_note() {
    let file = "2013/annotation-order.skp";
    let mut m = raw(file);
    let run = (m.geometry.iter_mut())
        .find(|g| !g.mesh.faces.is_empty())
        .expect("a run with faces");
    run.mesh.vertices[0][0] += 0.001;
    let (_, notes) = write(&public(m), Release::R2013);
    assert_eq!(noted(&notes, CarriedFamily::UndecodedField), 0, "{notes:?}");
}

// ------------------------------------- drop sites added since the design (R12.3)

/// `genuine_scenes_2025.skp` holds `trans` 0.5 and `pbrPromoState` 2 on the
/// color material of `TagA`, which a recolored layer does not keep. The 0.5
/// is the derived value, so only the promo state is lost, and that is counted
/// as physically based material attributes.
#[test]
fn a_recolored_layer_counts_its_stored_promo_state() {
    let mut m = raw("2025/genuine_scenes_2025.skp");
    let layer = (m.layers.iter_mut())
        .find(|l| l.name == "TagA")
        .expect("TagA");
    layer.rgba[0] ^= 0xFF;
    let (out, notes) = at_own(&public(m));
    assert_eq!(layer_trans(&out, "TagA"), ("0.5".into(), "0".into()));
    assert_eq!(replaced_notes(&notes), [], "{notes:?}");
    let promo: Vec<_> = (notes.iter())
        .filter(|n| n.kind() == NoteKind::PbrAttributes)
        .map(|n| n.count())
        .collect();
    assert_eq!(promo, [Some(1)], "{notes:?}");
}

/// `match-photo.skp` flags a scene without a thumbnail with 0. A renamed
/// scene takes the writer's 1.
#[test]
fn a_renamed_scene_counts_its_thumbnail_flag() {
    let mut m = raw("2026/match-photo.skp");
    m.scenes[0].name = "Renamed".into();
    let (_, notes) = at_own(&public(m));
    assert_eq!(
        replaced_notes(&notes),
        [(CarriedFamily::UndecodedField, Some(1))],
        "{notes:?}"
    );
}

/// The scene of `minecraft_torch.skp` stores an empty page display name. A
/// renamed scene stores its name.
#[test]
fn a_renamed_scene_counts_its_blank_page_name() {
    let mut m = raw("2022/minecraft_torch.skp");
    m.scenes[0].name = "Renamed".into();
    let (_, notes) = at_own(&public(m));
    assert_eq!(
        replaced_notes(&notes),
        [(CarriedFamily::UndecodedField, Some(1))],
        "{notes:?}"
    );
}

#[test]
fn scene_and_layer_values_as_read_get_no_note() {
    for file in [
        "2025/genuine_scenes_2025.skp",
        "2026/match-photo.skp",
        "2022/minecraft_torch.skp",
    ] {
        let (_, notes) = at_own(&model(file));
        assert_eq!(replaced_notes(&notes), [], "{file}: {notes:?}");
    }
}

// --------------------------------------------- uncounted: ambient occlusion

/// Ambient occlusion settings a row does not hold are one note with no
/// count, however many there are.
#[test]
fn ambient_occlusion_losses_are_one_uncounted_note() {
    let (_, notes) = write(&model("2027/g-render-ao.skp"), Release::R2024);
    let found: Vec<_> = (notes.iter())
        .filter(|n| n.kind() == NoteKind::AmbientOcclusionSettings)
        .map(Note::count)
        .collect();
    assert_eq!(found, [None], "{notes:?}");
}

// ------------------------------------------------------- WatermarkImage

/// An edited watermark whose image entries and ids are written alike.
#[test]
fn an_edited_watermark_with_its_image_name_gets_no_note() {
    let file = "pairs/make2017-web/d17-wm-two-overlay.skp";
    let mut m = model(file);
    let id = m.watermarks().next().expect("a watermark");
    let mut data = m.watermark(id).unwrap().data().clone();
    data.tiled = !data.tiled;
    m.watermark_mut(id).unwrap().set_data(data).unwrap();
    let (_, notes) = at_own(&m);
    assert_eq!(noted(&notes, CarriedFamily::WatermarkImage), 0, "{notes:?}");
}

// ------------------------------------------- equal to the default (R20.1)

/// `box.skp` holds a camera byte 0, a paint flag 0, the stock line colors,
/// the stock dimension word, empty meta strings and empty style texts, none
/// of which a stream file has a place for.
#[test]
fn default_values_get_no_note_at_a_stream_write() {
    let file = corpus_bytes(BOX);
    let read = leaves(&file).expect("leaves");
    for (tag, value) in [
        ("/34ce", LeafValue::Int(0)),
        ("/7382", LeafValue::Int(0)),
        ("/407b", LeafValue::Int(0xFF00_0000)),
        ("/5fc5", LeafValue::Int(0xFF00_0000)),
        ("/6b6e", LeafValue::Str(String::new())),
    ] {
        let held: Vec<_> = read.iter().filter(|l| l.path.ends_with(tag)).collect();
        assert!(!held.is_empty(), "{tag}");
        assert!(held.iter().all(|l| l.value == value), "{tag}: {held:?}");
    }
    let (_, notes) = write(&parse(&file), Release::R2017);
    assert_eq!(replaced_notes(&notes), [], "{notes:?}");
}

/// Texts and scenes whose values are the writer's own.
#[test]
fn default_text_and_scene_values_get_no_note_at_a_stream_write() {
    for file in ["2026/text.skp", SCENES, "2026/match-photo.skp"] {
        let (_, notes) = write(&model(file), Release::R2017);
        assert_eq!(
            noted(&notes, CarriedFamily::UndecodedField),
            0,
            "{file}: {notes:?}"
        );
    }
}

/// An edit of an owner whose values are the defaults replaces nothing.
#[test]
fn edited_owners_of_default_values_get_no_note() {
    let mut m = raw(BOX);
    for d in &mut m.definitions {
        if let Some(c) = d.thumbnail_camera.as_mut() {
            c.fov_deg += 1.0;
        }
    }
    m.rendering.as_mut().unwrap().background[0] ^= 0xFF;
    let active = m.active_style.expect("an active style");
    m.styles[active].description = "edited".into();
    let (_, notes) = at_own(&public(m));
    for family in [
        CarriedFamily::CameraByte,
        CarriedFamily::PaintFlag,
        CarriedFamily::StyleText,
        CarriedFamily::OldColor,
    ] {
        assert_eq!(noted(&notes, family), 0, "{family:?}: {notes:?}");
    }
}

#[test]
fn a_renamed_scene_of_default_values_gets_no_note() {
    let mut m = raw(SCENES);
    m.scenes[0].name = "Renamed".into();
    let (_, notes) = at_own(&public(m));
    assert_eq!(noted(&notes, CarriedFamily::UndecodedField), 0, "{notes:?}");
}

#[test]
fn a_recolored_layer_of_derived_values_gets_no_note() {
    let mut m = raw("2026/layers.skp");
    let layer = m.layers.last_mut().expect("a layer");
    layer.rgba[0] ^= 0xFF;
    let name = layer.name.clone();
    assert_ne!(name, "Layer0");
    let (out, notes) = at_own(&public(m));
    assert_eq!(noted(&notes, CarriedFamily::MaterialSource), 0, "{notes:?}");
    assert_eq!(layer_trans(&out, &name), ("0.5".into(), "0".into()));
}

/// The `trans` and `useTrans` of the color material of the layer `name`.
fn layer_trans(bytes: &[u8], name: &str) -> (String, String) {
    let doc = doc(bytes);
    let named = format!(" name=\"Layer_{name}\"");
    let xml = (doc.entry_names().into_iter())
        .filter(|n| n.starts_with("materials/") && n.ends_with("/material.xml"))
        .map(|n| String::from_utf8_lossy(doc.entry(n).expect("an entry")).into_owned())
        .find(|x| x.contains(&named))
        .unwrap_or_else(|| panic!("no layer material {name}"));
    let value = |attribute: &str| {
        let (_, rest) = xml.split_once(attribute).expect("the attribute");
        rest.split_once('"').expect("its end").0.to_string()
    };
    (value(" trans=\""), value(" useTrans=\""))
}

/// The archive writer derives a layer's color opacity as the stream writer
/// does: 0 for `Layer0` and 0.5 for any other layer.
#[test]
fn a_built_layer_is_written_with_the_derived_opacity() {
    let mut m = Model::new();
    m.add_layer("Walls").expect("a layer");
    let (out, _) = write(&m, Release::LATEST);
    assert_eq!(layer_trans(&out, "Layer0"), ("0".into(), "0".into()));
    assert_eq!(layer_trans(&out, "Walls"), ("0.5".into(), "0".into()));
}

/// `startup_seed.skp` holds `trans` 1 on `Layer0`, where the writer derives
/// 0: the stored value is state, written while the layer's name and color
/// are as read.
#[test]
fn a_stored_layer0_opacity_is_written_back() {
    let (out, notes) = at_own(&model(SEED));
    assert_eq!(layer_trans(&out, "Layer0"), ("1".into(), "0".into()));
    assert_eq!(noted(&notes, CarriedFamily::MaterialSource), 0, "{notes:?}");
}

#[test]
fn a_recolored_layer0_takes_the_derived_opacity_and_counts_once() {
    let mut m = raw(SEED);
    let layer = (m.layers.iter_mut())
        .find(|l| l.name == "Layer0")
        .expect("Layer0");
    layer.rgba[0] ^= 0xFF;
    let (out, notes) = at_own(&public(m));
    assert_eq!(layer_trans(&out, "Layer0"), ("0".into(), "0".into()));
    assert_eq!(noted(&notes, CarriedFamily::MaterialSource), 1, "{notes:?}");
}

/// Folder names, and the entry names of images, thumbnails and watermark
/// images, address a document inside the archive: a stream file has none,
/// and no layer or material value of a committed file differs from what
/// its stream record holds.
#[test]
fn archive_entry_names_are_not_counted_at_a_stream_write() {
    let mut written = 0;
    for file in committed() {
        let bytes = corpus_bytes(&file);
        if skpwright::detect_container(&bytes) != skpwright::Container::Archive {
            continue;
        }
        let (_, notes) = write(&parse(&bytes), Release::R2017);
        written += 1;
        for family in [CarriedFamily::MaterialSource, CarriedFamily::WatermarkImage] {
            assert_eq!(noted(&notes, family), 0, "{file}: {notes:?}");
        }
    }
    assert!(written > 100, "{written}");
}

// ------------------------------- the definition's own layer record (R20.7)

/// Every committed `.skp` of the corpus, by its path below `corpus/`.
fn committed() -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut dirs = vec![root.clone()];
    let mut files = Vec::new();
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).expect("a directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|x| x == "skp") {
                let below = path.strip_prefix(&root).expect("below the corpus");
                files.push(below.display().to_string());
            }
        }
    }
    files.sort();
    files
}

/// The opacity of each definition's own layer record in a stream file.
fn definition_opacities(bytes: &[u8]) -> Vec<String> {
    let text = skpwright::unstable::records(bytes).expect("records");
    let (_, definitions) = text.split_once(" definitions: [\n").expect("definitions");
    (definitions.split("Layer17 {").skip(1))
        .map(|block| {
            let value = block.split_once(" opacity: ").expect("opacity").1;
            value.split(',').next().expect("a value").to_string()
        })
        .collect()
}

fn assert_opacities(bytes: &[u8], value: &str, what: &str) {
    let found = definition_opacities(bytes);
    assert!(!found.is_empty(), "{what}");
    assert!(found.iter().all(|v| v == value), "{what}: {found:?}");
}

#[test]
fn a_definition_layer_is_not_counted_at_an_archive_write() {
    let (_, notes) = write(&model("2018/layers.skp"), Release::LATEST);
    assert_eq!(noted(&notes, CarriedFamily::UndecodedField), 0, "{notes:?}");
}

/// Its 163 values today are 143 layer records and 20 loop bytes.
#[test]
fn the_loop_bytes_are_still_counted_at_an_archive_write() {
    let (_, notes) = write(&model("2013/annotation-order.skp"), Release::LATEST);
    assert_eq!(
        noted(&notes, CarriedFamily::UndecodedField),
        20,
        "{notes:?}"
    );
}

/// The 17 files with loop bytes, and `2017/house.skp` and
/// `2017/house-plus.skp`, which hold only a definition's middle bytes.
#[test]
fn few_committed_stream_files_hold_an_uncounted_field() {
    let mut noted_files = Vec::new();
    for file in committed() {
        let bytes = corpus_bytes(&file);
        if skpwright::detect_container(&bytes) != skpwright::Container::Stream {
            continue;
        }
        let (_, notes) = write(&parse(&bytes), Release::LATEST);
        if noted(&notes, CarriedFamily::UndecodedField) > 0 {
            noted_files.push(file);
        }
    }
    assert!(noted_files.len() <= 19, "{noted_files:?}");
}

/// The record is still written in the stream container: `theater-2017.skp`
/// holds records of opacity 0.5 and 0.0.
#[test]
fn a_definition_layer_is_still_written_in_the_stream_container() {
    let file = corpus_bytes("third-party/theater-2017.skp");
    let (out, _) = at_own(&parse(&file));
    let read = definition_opacities(&file);
    assert!(read.iter().any(|v| v == "0.5") && read.iter().any(|v| v == "0.0"));
    assert_eq!(definition_opacities(&out), read);
}

/// Every one of the 504 committed definition records of releases 2018 to
/// 2020 holds opacity 0.5: what those releases are written with.
#[test]
fn definition_layers_of_2018_to_2020_are_written_with_opacity_half() {
    let m = model("2026/nested-component.skp");
    for release in [Release::R2018, Release::R2019, Release::R2020] {
        let (out, _) = write(&m, release);
        assert_opacities(&out, "0.5", &format!("{release:?}"));
    }
    let mut edited = raw("2018/annotation-order.skp");
    for d in &mut edited.definitions {
        d.name.push('x');
    }
    let (out, _) = write(&public(edited), Release::R2018);
    assert_opacities(&out, "0.5", "renamed definitions");
}

/// The default belongs to the release written, not to the one the model was
/// read from: the one definition of `box.skp` of 2017 keeps the 0.0 it was
/// read with, and the one added after it holds what 2020 is written with.
#[test]
fn a_definition_added_to_a_2017_model_takes_the_default_of_2020() {
    let file = corpus_bytes("2017/box.skp");
    assert_eq!(definition_opacities(&file), ["0.0"]);
    let mut m = parse(&file);
    m.add_definition("Added", skpwright::DefinitionKind::Component)
        .expect("a definition");
    let (out, _) = write(&m, Release::R2020);
    assert_eq!(definition_opacities(&out), ["0.0", "0.5"]);
}

/// The files of 2017 are mixed, and what a model without a record of its own
/// is written with there does not change.
#[test]
fn definition_layers_of_2017_keep_their_default() {
    let (out, _) = write(&model("2026/nested-component.skp"), Release::R2017);
    assert_opacities(&out, "0.0", "2017");
}
