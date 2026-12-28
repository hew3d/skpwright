//! What a file keeps of its own when it is written at its own build row
//! (§16.27): meta `0x70`, the items of a style as read, the option sets and
//! their order, and the undecoded bit `0x40` of a face. The desktop rows of
//! 26 are taken by a model read from a file of that build and by no other.
#![cfg(feature = "unstable")]

mod common;
mod written;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Body, Build, Record};
use skpwright::{CarriedFamily, Model, Note, NoteKind, Release, StyleValue, Units, WriteOptions};
use written::{all_below, current_and_named, env, item, leaf, meta_field, root, styles};

/// A save of `{25.0.575}`, whose row writes 8101 and 8104 for every style
/// and has no place for 7006 and 7007.
const SAVE_575: &str = "2025/SU_File.skp";

/// The desktop builds of 26: label, meta `0x76`, `0x77` and `0x70`, whether
/// a file holds section `0x0213`, whether a face may hold the bit.
const DESKTOP_26: [(&str, u8, u8, u8, bool, bool); 7] = [
    ("{26.0.248}", 25, 3, 1, false, true),
    ("{26.0.428}", 25, 3, 1, false, true),
    ("{26.1.185}", 25, 4, 1, true, true),
    ("{26.1.188}", 25, 4, 1, true, true),
    ("{26.1.189}", 25, 4, 1, true, true),
    ("{26.2.242}", 26, 1, 1, true, true),
    ("{26.2.243}", 26, 1, 0, true, false),
];

fn parse(bytes: &[u8]) -> RawModel {
    RawModel::parse(bytes).expect("reads")
}

fn public(m: &RawModel, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let w = Model::from_raw(m.clone())
        .to_bytes(&options)
        .expect("writes");
    (w.bytes, w.notes)
}

fn carried(notes: &[Note], family: CarriedFamily) -> Vec<Option<u64>> {
    let kind = NoteKind::CarriedValueReplaced(family);
    (notes.iter().filter(|n| n.kind() == kind))
        .map(|n| n.count().map(|c| c as u64))
        .collect()
}

fn with_entry(bytes: &[u8], name: &str, f: impl Fn(Vec<u8>) -> Vec<u8>) -> Vec<u8> {
    let mut d = ArchiveDocument::open(bytes).expect("opens");
    let old = d.entry(name).expect("the entry").to_vec();
    d.set_entry(name, f(old));
    d.write().expect("writes")
}

/// `bytes` with the payload byte of the top-level meta record `0x70` set.
fn with_meta_70(bytes: &[u8], to: u8) -> Vec<u8> {
    let out = with_entry(bytes, "meta/meta.dat", |mut meta| {
        let record = [0x70, 0, 1, 0, 0, 0];
        let at: Vec<usize> = (0..meta.len() - 6)
            .filter(|&i| meta[i..].starts_with(&record))
            .collect();
        assert_eq!(at.len(), 1, "one 0x70 record");
        meta[at[0] + 6] = to;
        meta
    });
    assert_eq!(meta_field(&out, 0x70), [to]);
    out
}

/// `bytes` with every style document changed by `f`.
fn with_styles(bytes: &[u8], f: impl Fn(&str) -> String) -> Vec<u8> {
    let folders = styles(bytes);
    folders.iter().fold(bytes.to_vec(), |b, (folder, _)| {
        with_entry(&b, &format!("styles/{folder}/style.xml"), |xml| {
            f(std::str::from_utf8(&xml).expect("UTF-8")).into_bytes()
        })
    })
}

/// The ids of a style document's items, in order.
fn ids(xml: &str) -> Vec<u32> {
    (xml.split("<sty:item id=\"").skip(1))
        .map(|r| r.split('"').next().unwrap().parse().unwrap())
        .collect()
}

fn all_ids(bytes: &[u8]) -> Vec<(String, Vec<u32>)> {
    let mut out: Vec<_> = (styles(bytes).into_iter())
        .map(|(folder, xml)| (folder, ids(&xml)))
        .collect();
    out.sort();
    out
}

fn without_item(xml: &str, id: u32) -> String {
    let held = item(xml, id).unwrap_or_else(|| panic!("item {id}"));
    xml.replacen(held, "", 1)
}

fn plus_items(xml: &str, new: &[(u32, u32, &str)]) -> String {
    let items: String = (new.iter())
        .map(|(id, ty, text)| {
            format!("<sty:item id=\"{id}\"><t:variant type=\"{ty}\">{text}</t:variant></sty:item>")
        })
        .collect();
    xml.replacen("</sty:style>", &format!("{items}</sty:style>"), 1)
}

// ---------------------------------------------------------------- meta 0x70

#[test]
fn meta_70_is_kept_at_the_files_own_row_through_an_edit() {
    let file = with_meta_70(&corpus_bytes(SAVE_575), 0);
    let mut m = parse(&file);
    m.layers[0].name = "Renamed".into();
    let (out, notes) = public(&m, Release::R2025);
    assert_eq!(parse(&out).version, "{25.0.575}");
    assert_eq!(meta_field(&out, 0x70), [0]);
    assert_eq!(carried(&notes, CarriedFamily::MetaString), []);
}

#[test]
fn meta_70_is_the_rows_elsewhere_and_counted() {
    let m = parse(&with_meta_70(&corpus_bytes(SAVE_575), 0));
    let (out, notes) = public(&m, Release::R2027);
    assert_eq!(meta_field(&out, 0x70), [1]);
    assert_eq!(carried(&notes, CarriedFamily::MetaString), [Some(1)]);
    let (_, notes) = public(&m, Release::R2017);
    assert_eq!(carried(&notes, CarriedFamily::MetaString), [Some(1)]);
}

// -------------------------------------------------------------- style items

#[test]
fn a_style_as_read_is_given_no_item_it_lacks() {
    let file = with_styles(&corpus_bytes(SAVE_575), |xml| {
        without_item(&without_item(xml, 8101), 8104)
    });
    let (out, notes) = public(&parse(&file), Release::R2025);
    assert_eq!(parse(&out).version, "{25.0.575}");
    assert_eq!(all_ids(&out), all_ids(&file));
    assert_eq!(notes, []);
}

const FITTING: [(u32, u32, &str); 2] = [(7006, 1, "1"), (7007, 4, "7")];

fn with_items_of_later_builds() -> Vec<u8> {
    with_styles(&corpus_bytes(SAVE_575), |xml| plus_items(xml, &FITTING))
}

#[test]
fn a_style_as_read_keeps_the_items_its_row_has_no_place_for() {
    let file = with_items_of_later_builds();
    let (out, notes) = public(&parse(&file), Release::R2025);
    assert_eq!(parse(&out).version, "{25.0.575}");
    let sorted = |all: Vec<(String, Vec<u32>)>| -> Vec<(String, Vec<u32>)> {
        (all.into_iter())
            .map(|(f, mut ids)| {
                ids.sort_unstable();
                (f, ids)
            })
            .collect()
    };
    assert_eq!(all_ids(&out), sorted(all_ids(&file)));
    for (_, xml) in styles(&out) {
        assert_eq!(written::value(&xml, 7007), Some((4, "7".into())));
    }
    assert_eq!(notes, []);
}

/// An edit of the current settings leaves the saved styles as read, and the
/// current document keeps their items beside those of the row.
#[test]
fn an_edit_of_the_view_drops_no_item() {
    let mut m = parse(&with_items_of_later_builds());
    let view = m.rendering.as_mut().expect("a view");
    view.edges = !view.edges;
    let (out, notes) = public(&m, Release::R2025);
    let (current, named) = current_and_named(&out);
    for xml in named.iter().chain([&current]) {
        for (id, ..) in FITTING {
            assert!(item(xml, id).is_some(), "{id}");
        }
    }
    assert_eq!(notes, []);
}

/// A style whose own items were edited follows the row, which says what it
/// leaves out.
#[test]
fn an_edited_style_follows_the_row_with_a_note() {
    let mut m = parse(&with_items_of_later_builds());
    for s in &mut m.styles {
        let held = s.items.iter_mut().find(|i| i.id == 7007).expect("7007");
        held.value = StyleValue::Int(8);
    }
    let (out, notes) = public(&m, Release::R2025);
    let (_, named) = current_and_named(&out);
    assert!(named.iter().all(|xml| item(xml, 7007).is_none()));
    let kinds: Vec<_> = notes.iter().map(Note::kind).collect();
    assert_eq!(kinds, [NoteKind::StyleSettings], "{notes:?}");
}

// -------------------------------------------------------------- option sets

/// The names of the option sets, in order.
fn option_sets(bytes: &[u8]) -> Vec<String> {
    (all_below(&root(bytes), 0x61AA).into_iter())
        .map(|set| {
            let name = set.path(&[0x61AB]).expect("a name");
            String::from_utf8(leaf(name).to_vec()).expect("UTF-8")
        })
        .collect()
}

fn with_tree(bytes: &[u8], f: impl FnOnce(&mut Record)) -> Vec<u8> {
    let mut d = ArchiveDocument::open(bytes).expect("opens");
    let mut top = d.clone().tree().expect("a tree");
    f(&mut top);
    d.set_entry("model.dat", top.to_bytes());
    d.write().expect("writes")
}

fn below<'a>(r: &'a mut Record, tag: u16, f: &mut dyn FnMut(&mut Record)) {
    if r.tag == tag {
        f(r);
    }
    if let Body::Kids(kids) = &mut r.body {
        for k in kids {
            below(k, tag, f);
        }
    }
}

/// `bytes` without its `PrintOptions` and with the other sets the other way
/// round.
fn with_own_sets(bytes: &[u8]) -> Vec<u8> {
    with_tree(bytes, |top| {
        below(top, 0x61A9, &mut |list| {
            let Body::Kids(sets) = &mut list.body else {
                panic!("a list");
            };
            sets.retain(|s| s.path(&[0x61AB]).map(leaf) != Some(b"PrintOptions"));
            sets.reverse();
        });
    })
}

#[test]
fn the_option_sets_as_read_keep_their_presence_and_order() {
    for file in [SAVE_575, "2026/box.skp", "2024/OVHD_PANEL_SUPPORT.skp"] {
        let bytes = with_own_sets(&corpus_bytes(file));
        let want = option_sets(&bytes);
        assert_eq!(want.len(), 4, "{file}");
        let mut m = parse(&bytes);
        let release = m.release().expect("a release");
        assert_eq!(option_sets(&public(&m, release).0), want, "{file}");
        // Another release takes its row's.
        assert_ne!(option_sets(&public(&m, Release::R2027).0), want, "{file}");
        // New units are the model's, written in the row's sets.
        m.units = Units {
            length_precision: 5,
            ..m.units.clone()
        };
        let out = public(&m, release).0;
        assert_eq!(parse(&out).units.length_precision, 5, "{file}");
    }
}

// ------------------------------------------------------ desktop rows of 26

/// `m` written at the row of the desktop build `label`.
fn at_desktop(m: &RawModel, label: &str) -> Vec<u8> {
    (Build::rows().iter())
        .map(|&b| m.to_archive_with(ArchiveTarget::Build(b), env()))
        .map(|w| w.expect("writes").0)
        .find(|bytes| {
            let read = parse(bytes);
            let web = (read.save_history().last()).is_some_and(|e| e.app == "SketchUp Web");
            read.version == label && !web
        })
        .unwrap_or_else(|| panic!("no row {label}"))
}

/// `bytes` with the bit `0x40` set on its first face.
fn with_face_bit(bytes: &[u8]) -> Vec<u8> {
    let mut first = true;
    with_tree(bytes, |top| {
        below(top, 0x0DAC, &mut |face| {
            if std::mem::take(&mut first) {
                let flags = face.path_mut(&[0x07D0, 0x07D3]).expect("flags");
                let mut held = flags.bytes().expect("a leaf").to_vec();
                held[0] |= 0x40;
                *flags = Record::leaf(0x07D3, held);
            }
        });
    })
}

fn face_bits(bytes: &[u8]) -> usize {
    (all_below(&root(bytes), 0x0DAC).into_iter())
        .filter(|f| {
            f.path(&[0x07D0, 0x07D3])
                .and_then(Record::uint)
                .is_some_and(|v| v & 0x40 != 0)
        })
        .count()
}

#[test]
fn a_desktop_build_of_26_is_written_as_itself() {
    let web = corpus_bytes("2026/box.skp");
    for (label, m76, m77, m70, section, bit) in DESKTOP_26 {
        let file = with_face_bit(&at_desktop(&parse(&web), label));
        let mut m = parse(&file);
        assert_eq!(m.version, label);
        m.layers[0].name = "Renamed".into();
        let (out, notes) = public(&m, Release::R2026);
        assert_eq!(parse(&out).version, label);
        assert_eq!(meta_field(&out, 0x76), [m76, 0], "{label}");
        assert_eq!(meta_field(&out, 0x77), [m77, 0], "{label}");
        assert_eq!(meta_field(&out, 0x70), [m70], "{label}");
        let top = root(&out);
        assert_eq!(top.path(&[0x0213]).is_some(), section, "{label}");
        assert_eq!(face_bits(&out), usize::from(bit), "{label}");
        let lost: &[Option<u64>] = if bit { &[] } else { &[Some(1)] };
        assert_eq!(
            carried(&notes, CarriedFamily::UndecodedField),
            lost,
            "{label}"
        );
        // Neither the web's row nor a new face takes the bit.
        let as_web = m.to_archive_with(ArchiveTarget::Release(Release::R2026), env());
        let as_web = as_web.expect("writes").0;
        assert_eq!(parse(&as_web).version, "{26.2.0}");
        assert_eq!(face_bits(&as_web), 0, "{label}");
    }
}

#[test]
fn no_new_model_is_written_as_a_desktop_build_of_26() {
    for file in ["2017/box.skp", "2025/SU_File.skp", "2026/box.skp"] {
        let (out, _) = public(&model(file), Release::R2026);
        assert_eq!(parse(&out).version, "{26.2.0}", "{file}");
        assert_eq!(face_bits(&out), 0);
    }
}

/// The number of each entry of a history, `Pre SU 2021` among them, which
/// the two platforms give different values.
#[test]
fn a_desktop_build_of_26_keeps_the_numbers_of_its_history() {
    let file = at_desktop(&model("2017/box.skp"), "{26.1.188}");
    let first = parse(&file).save_history()[0].clone();
    assert_eq!(first.app, "Pre SU 2021");
    let number: u64 = 0x235ec0de44058c27;
    assert_ne!(first.build, number);
    let file = with_entry(&file, "meta/meta.dat", |mut meta| {
        let old = first.build.to_le_bytes();
        let at = meta.windows(8).position(|w| w == old).expect("its number");
        meta[at..at + 8].copy_from_slice(&number.to_le_bytes());
        meta
    });
    let m = parse(&file);
    let (out, _) = public(&m, Release::R2026);
    let numbers = |m: &RawModel| -> Vec<u64> { m.save_history().iter().map(|e| e.build).collect() };
    assert_eq!(numbers(&m)[0], number);
    assert_eq!(numbers(&parse(&out)), numbers(&m));
}

/// Builds of 26 with no row keep the web row as their stand-in.
#[test]
fn an_unlisted_build_of_26_stands_on_the_web_row() {
    let web = corpus_bytes("2026/box.skp");
    let base = at_desktop(&parse(&web), "{26.1.185}");
    for new in ["26.0.433", "26.1.900", "26.2.250"] {
        let mut file = base.clone();
        let utf16 = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let (old, to) = (utf16("26.1.185"), utf16(new));
        let at = file.windows(old.len()).position(|w| w == old).unwrap();
        file[at..at + to.len()].copy_from_slice(&to);
        let file = with_entry(&file, "meta/meta.dat", |meta| {
            let (old, to) = (b"26.1.185", new.as_bytes());
            let mut meta = meta;
            for i in 0..meta.len() - old.len() {
                if meta[i..].starts_with(old) {
                    meta[i..i + old.len()].copy_from_slice(to);
                }
            }
            meta
        });
        let m = parse(&file);
        assert_eq!(m.version, format!("{{{new}}}"));
        assert!(Build::of_model(&m).is_none());
        let (out, _) = public(&m, Release::R2026);
        assert_eq!(parse(&out).version, m.version, "its own label");
        assert_eq!(meta_field(&out, 0x76), [26, 0], "{new}: the web row's");
    }
}
