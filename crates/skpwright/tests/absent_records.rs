//! What a file at its own release keeps although the writer would give it
//! another value, and what ends the keeping: the records `0x139e`, `0x1585`
//! and `0x59da` a 2021+ file lacks, the mark `0x32ca` of a material, a
//! scene's flag `0x7157` beside a thumbnail, the `file_name` of a texture's
//! image, and the 8-bit strings of a stream file. Each is kept while its
//! owner is as read; an edited owner, or another row, gets the writer's.
//! A custom line style, which nothing keeps, is reported.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use census::Class;
use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::undecoded::Ledger;
use skpwright::unstable::{ArchiveDocument, Record};
use skpwright::{Diagnostic, Model, Note, NoteKind, Release, WriteOptions};
use written::{all_below, doc, env, kids, leaf, root};

// ---------------------------------------------------------------- helpers

/// `rel` with `edit` made to its record tree.
fn edited(rel: &str, edit: impl FnOnce(&mut Record)) -> Vec<u8> {
    let mut d = ArchiveDocument::open(&corpus_bytes(rel)).expect("opens");
    let mut tree = d.tree().expect("a tree");
    open_radials(&mut tree);
    edit(&mut tree);
    d.set_tree(&tree);
    d.write().expect("writes")
}

/// The records a leaf of the radial dimensions holds: the tree keeps the list
/// `0x139a` as bytes.
fn open_radials(r: &mut Record) {
    if matches!(r.tag, 0x139A | 0x5DC0 | 0x59D8) && r.children().is_empty() {
        let mut d = leaf(r).to_vec();
        let mut held = Vec::new();
        while d.len() >= 6 {
            let n = u32::from_le_bytes(d[2..6].try_into().unwrap()) as usize;
            held.push(Record::leaf(u16::from_le_bytes([d[0], d[1]]), &d[6..6 + n]));
            d.drain(..6 + n);
        }
        *r = Record::kids(r.tag, held);
    }
    r.children_mut()
        .into_iter()
        .flatten()
        .for_each(open_radials);
}

/// Calls `f` on every record of `tag` below `r`, in order.
fn each(r: &mut Record, tag: u16, f: &mut dyn FnMut(&mut Record)) {
    for k in r.children_mut().into_iter().flatten() {
        if k.tag == tag {
            f(k);
        }
        each(k, tag, f);
    }
}

/// The losses of a write of `bytes` at the file's own release, on the paths
/// that contain `path`.
#[track_caller]
fn losses(bytes: &[u8], path: &str) -> Vec<String> {
    let census = census::census(bytes, false, "edited")
        .unwrap_or_else(|skip| panic!("not compared: {skip:?}"));
    (census.diffs.iter())
        .filter(|d| d.class == Class::Loss && d.path.contains(path))
        .map(|d| {
            let (a, b) = (census::show(&d.source), census::show(&d.written));
            format!("{} {}: {a} -> {b}", d.kind(), d.path)
        })
        .collect()
}

#[track_caller]
fn keeps(bytes: &[u8], path: &str) {
    let lost = losses(bytes, path);
    assert!(lost.is_empty(), "{}: {lost:#?}", lost.len());
}

/// [`edited`], where the unedited file loses nothing on `path`.
#[track_caller]
fn tree_edited(rel: &str, path: &str, edit: impl FnOnce(&mut Record)) -> Vec<u8> {
    let bytes = corpus_bytes(rel);
    keeps(&bytes, path);
    edited(rel, |t| {
        let before = t.to_bytes();
        edit(t);
        assert_ne!(t.to_bytes(), before, "the edit");
    })
}

fn without(rel: &str, parent: u16, tag: u16) -> Vec<u8> {
    edited(rel, |t| {
        let mut n = 0;
        each(t, parent, &mut |r| n += r.remove(tag));
        assert!(n > 0, "{rel}: no {tag:#06x}");
    })
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let w = m.to_bytes(&options).expect("writes");
    (w.bytes, w.notes)
}

fn own(m: &Model) -> Vec<u8> {
    write(m, m.release().expect("a release")).0
}

/// How many of the records `parent` hold `tag`, and how many there are.
fn holding(bytes: &[u8], parent: u16, tag: u16) -> (usize, usize) {
    let mut top = root(bytes);
    open_radials(&mut top);
    let all = all_below(&top, parent);
    let with = all.iter().filter(|r| kids(r).iter().any(|k| k.tag == tag));
    (with.count(), all.len())
}

/// The bytes of each `tag` of the records `parent`.
fn values(bytes: &[u8], parent: u16, tag: u16) -> Vec<Vec<u8>> {
    let top = root(bytes);
    let all = all_below(&top, parent).into_iter();
    let held = all.flat_map(|r| kids(r).iter().filter(|k| k.tag == tag));
    held.map(|k| leaf(k).to_vec()).collect()
}

/// The occurrences the ledger counts of `row` in `bytes`.
fn counted(bytes: &[u8], row: &str) -> usize {
    let mut ledger = Ledger::default();
    ledger.add("a file", bytes).expect("reads");
    let text = ledger.document();
    let line = (text.lines())
        .find(|l| l.starts_with(&format!("| {row} |")))
        .unwrap_or_else(|| panic!("no row {row}"));
    line.split(" | ").nth(2).unwrap().parse().unwrap()
}

// ------------------------------------------------- containers without 0x139e

const SAVE_2021: &str = "2021/Clip2040_v1.skp";

#[test]
fn a_container_without_0x139e_stays_so_while_its_definition_is_as_read() {
    let bytes = without(SAVE_2021, 0x1388, 0x139E);
    let mut m = Model::parse(&bytes).unwrap();
    let (none, all) = holding(&own(&m), 0x1388, 0x139E);
    assert_eq!(none, 0);
    assert!(all > 1, "a definition beside the model");
    assert_eq!(counted(&bytes, "container without 0x139e"), all);

    let id = m.definitions().next().unwrap();
    m.definition_mut(id).unwrap().set_name("fresh").unwrap();
    assert_eq!(holding(&own(&m), 0x1388, 0x139E), (1, all));
}

#[test]
fn a_definition_removed_leaves_the_others_without_0x139e() {
    let bytes = without(SAVE_2021, 0x1388, 0x139E);
    let mut m = Model::parse(&bytes).unwrap();
    let id = m.definitions().next().unwrap();
    m.remove_definition(id).unwrap();
    assert_eq!(holding(&own(&m), 0x1388, 0x139E).0, 0);
}

/// Another row decides by itself, and a file of a row that writes no such
/// record is as every other.
#[test]
fn another_row_writes_0x139e_by_its_rule() {
    let m = Model::parse(&without(SAVE_2021, 0x1388, 0x139E)).unwrap();
    let (with, all) = holding(&write(&m, Release::R2026).0, 0x1388, 0x139E);
    assert_eq!(with, all);
    assert_eq!(
        counted(&corpus_bytes(SAVE_2021), "container without 0x139e"),
        0
    );
}

// ------------------------------------------------ definitions without 0x1585

#[test]
fn a_definition_without_a_preview_record_keeps_its_image_and_lacks_it() {
    let bytes = without("2026/nested-3-deep.skp", 0x157C, 0x1585);
    let mut m = Model::parse(&bytes).unwrap();
    let all = m.definitions().count();
    let id = m.definitions().next().unwrap();
    let image = |m: &Model| {
        let id = m.definitions().next().unwrap();
        m.definition(id).unwrap().thumbnail().map(<[u8]>::to_vec)
    };
    assert!(image(&m).is_some());
    assert_eq!(counted(&bytes, "definition without 0x1585"), all);

    let out = own(&m);
    assert_eq!(holding(&out, 0x157C, 0x1585), (0, all));
    assert_eq!(image(&Model::parse(&out).unwrap()), image(&m));

    let other = write(&m, Release::R2027).0;
    assert_eq!(holding(&other, 0x157C, 0x1585), (all, all));

    m.definition_mut(id).unwrap().set_name("fresh").unwrap();
    let out = own(&m);
    assert_eq!(holding(&out, 0x157C, 0x1585), (1, all));
    assert_eq!(image(&Model::parse(&out).unwrap()), image(&m));
}

/// Two definitions of one name: the reader looks for the second's image
/// under a numbered name, and each keeps its own.
#[test]
fn definitions_of_one_name_without_preview_records_keep_their_images() {
    let images = |m: &Model| -> Vec<Option<Vec<u8>>> {
        let all = m.definitions().collect::<Vec<_>>().into_iter();
        all.map(|id| m.definition(id).unwrap().thumbnail().map(<[u8]>::to_vec))
            .collect()
    };
    let source = Model::parse(&corpus_bytes("2026/nested-3-deep.skp")).unwrap();
    let mut m = source.clone();
    for id in source.definitions() {
        m.definition_mut(id).unwrap().set_name("One").unwrap();
    }
    let named = own(&m);
    let mut d = doc(&named);
    let mut tree = d.tree().unwrap();
    each(&mut tree, 0x157C, &mut |r| {
        assert_eq!(r.remove(0x1585), 1);
    });
    d.set_tree(&tree);
    let m = Model::parse(&d.write().unwrap()).unwrap();
    let held = images(&m);
    assert!(held.len() > 1 && held.iter().flatten().count() > 1);
    let out = own(&m);
    assert_eq!(holding(&out, 0x157C, 0x1585).0, 0);
    assert_eq!(images(&Model::parse(&out).unwrap()), held);
}

// ------------------------------------------------- dimensions without a font

#[test]
fn a_dimension_without_a_font_gets_none_until_it_is_edited() {
    for (rel, list) in [
        ("2026/dimension.skp", "linear"),
        ("2026/dimension-radial.skp", "radial"),
    ] {
        let bytes = without(rel, 0x59D8, 0x59DA);
        let mut m = Model::parse(&bytes).unwrap();
        let (with, all) = holding(&own(&m), 0x59D8, 0x59DA);
        assert_eq!(with, 0, "{rel}");
        assert_eq!(counted(&bytes, "dimension without 0x59da"), all, "{rel}");
        let other = write(&m, Release::R2027).0;
        assert_eq!(holding(&other, 0x59D8, 0x59DA), (all, all), "{rel}");

        if list == "linear" {
            let id = m.dimensions(skpwright::Entities::Root).next().unwrap();
            let mut d = m.dimension_mut(id).unwrap();
            d.set_text_override("fresh").unwrap();
        } else {
            let mut ids = m.radial_dimensions(skpwright::Entities::Root);
            let id = ids.next().unwrap();
            drop(ids);
            let mut d = m.radial_dimension_mut(id).unwrap();
            d.set_text_override("fresh").unwrap();
        }
        assert_eq!(holding(&own(&m), 0x59D8, 0x59DA).0, 1, "{rel}");
    }
}

// ------------------------------------------------- a material's image mark

#[test]
fn an_image_mark_is_kept_until_its_material_is_edited() {
    let rel = "2026/material-one-face.skp";
    let marks = |b: &[u8]| {
        let top = root(b);
        let list = top.path(&[0x01F7, 0x30D4, 0x30D5]).unwrap();
        let of = |m: &Record| leaf(m.get(0x32CA).unwrap()).to_vec();
        kids(list)
            .iter()
            .filter(|r| r.tag == 0x32C8)
            .map(of)
            .collect::<Vec<_>>()
    };
    let bytes = edited(rel, |t| {
        let list = t.path_mut(&[0x01F7, 0x30D4, 0x30D5]).unwrap();
        each(list, 0x32C8, &mut |m| {
            m.set(Record::u8(0x32CA, 1));
        });
    });
    let n = marks(&bytes).len();
    assert_eq!(counted(&bytes, "constant 0x32c8/0x32ca"), n);
    let mut m = Model::parse(&bytes).unwrap();
    assert_eq!(marks(&own(&m)), vec![vec![1]; n]);
    let id = m.materials().next().unwrap();
    m.material_mut(id).unwrap().set_name("fresh").unwrap();
    let now = marks(&own(&m));
    assert_eq!(now[0], [0]);
    assert!(now[1..].iter().all(|v| *v == [1]));
}

/// The mark of a material that a placed image has stays derived.
#[test]
fn the_material_of_a_placed_image_is_marked() {
    let bytes = corpus_bytes("2026/image.skp");
    let m = Model::parse(&bytes).unwrap();
    let mark = |b: &[u8]| values(b, 0x32C8, 0x32CA);
    assert!(mark(&bytes).contains(&vec![1]));
    assert_eq!(mark(&own(&m)), mark(&bytes));
    let from_stream = Model::parse(&corpus_bytes("2017/image.skp")).unwrap();
    let out = write(&from_stream, Release::R2026).0;
    assert!(mark(&out).contains(&vec![1]));
}

// ------------------------------------------------- a scene's thumbnail flag

#[test]
fn a_scene_flag_beside_a_thumbnail_follows_the_name_and_the_thumbnail() {
    let bytes = edited("2026/two-scenes.skp", |t| {
        each(t, 0x7148, &mut |s| {
            s.set(Record::u8(0x7157, 0));
        });
    });
    let flags = |b: &[u8]| values(b, 0x7148, 0x7157);
    let m = Model::parse(&bytes).unwrap();
    assert_eq!(flags(&own(&m)), [[0], [0]]);
    let ids: Vec<_> = m.scenes().collect();

    let mut renamed = m.clone();
    let mut scene = renamed.scene_mut(ids[0]).unwrap();
    scene.set_name("fresh").unwrap();
    assert_eq!(flags(&own(&renamed)), [[1], [0]]);

    let mut other = m.clone();
    let image = m.scene(ids[0]).unwrap().thumbnail().unwrap().to_vec();
    let mut image = image;
    // A second end chunk: still a PNG, of other bytes.
    image.extend_from_slice(b"\0\0\0\0IEND\xaeB`\x82");
    let mut scene = other.scene_mut(ids[1]).unwrap();
    scene.set_thumbnail(Some(image)).unwrap();
    assert_eq!(flags(&own(&other)), [[0], [1]]);

    // A stream scene with a thumbnail has the flag 1, which is counted.
    let (_, notes) = write(&m, Release::R2017);
    let kind = NoteKind::CarriedValueReplaced(skpwright::CarriedFamily::UndecodedField);
    let note = notes.iter().find(|n| n.kind() == kind).expect("a note");
    assert!(note.count().unwrap() >= 2, "{note:?}");
}

// ----------------------------------------------------- a texture's file name

#[test]
fn a_file_name_is_kept_until_the_texture_is_named_or_replaced() {
    let entry = "materials/TextureWithAlpha/material.xml";
    let mut d = doc(&corpus_bytes("2026/png-texture.skp"));
    let xml = String::from_utf8(d.entry(entry).unwrap().to_vec()).unwrap();
    let edited = xml.replace(
        "file_name=\"TextureWithAlpha.png\"",
        "file_name=\"Other.png\"",
    );
    assert_ne!(edited, xml);
    d.set_entry(entry, edited.into_bytes());
    let mut m = Model::parse(&d.write().unwrap()).unwrap();
    let named = |m: &Model, name: &str| {
        let d = doc(&own(m));
        let xml = String::from_utf8(d.entry(entry).unwrap().to_vec()).unwrap();
        xml.contains(&format!("file_name=\"{name}\""))
    };
    assert!(named(&m, "Other.png"));
    let ids: Vec<_> = m.materials().collect();
    let id = ids
        .into_iter()
        .find(|&id| m.material(id).unwrap().name() == "TextureWithAlpha")
        .unwrap();
    m.material_mut(id)
        .unwrap()
        .set_file_name("Third.png")
        .unwrap();
    assert!(named(&m, "Third.png"));
}

// ------------------------------------------------------------ 8-bit strings

/// `rel` in the 8-bit string form: the length of a string record without the
/// UTF-16 marker, and one byte for each character.
fn eight_bit(rel: &str) -> Vec<u8> {
    let d = corpus_bytes(rel);
    let mut out = Vec::new();
    let mut at = 0;
    while at < d.len() {
        if let Some((len, units)) = string_record(&d[at..]) {
            out.extend_from_slice(len);
            out.extend(units.iter().step_by(2));
            at += 3 + len.len() + units.len();
        } else {
            out.push(d[at]);
            at += 1;
        }
    }
    out
}

/// The length bytes and the units of the string record at the start of `d`,
/// where every unit is below 0x100.
fn string_record(d: &[u8]) -> Option<(&[u8], &[u8])> {
    let rest = d.strip_prefix(&[0xFF, 0xFE, 0xFF])?;
    let (len, n) = match *rest.first()? {
        0xFF => (
            3,
            u16::from_le_bytes([*rest.get(1)?, *rest.get(2)?]) as usize,
        ),
        n => (1, n as usize),
    };
    let units = rest.get(len..len + 2 * n)?;
    let narrow = units.iter().skip(1).step_by(2).all(|&b| b == 0);
    narrow.then_some((&rest[..len], units))
}

#[test]
fn eight_bit_strings_are_kept_at_the_release_while_they_fit() {
    let bytes = eight_bit("3/layers.skp");
    let is_8bit = skpwright::unstable::is_8bit_form;
    assert!(is_8bit(&bytes));
    assert_eq!(counted(&bytes, "8-bit strings"), 1);
    let kind = NoteKind::CarriedValueReplaced(skpwright::CarriedFamily::UndecodedField);
    let noted = |notes: &[Note]| notes.iter().any(|n| n.kind() == kind);

    let mut m = Model::parse(&bytes).unwrap();
    let (out, notes) = write(&m, Release::R3);
    assert!(is_8bit(&out) && !noted(&notes), "{notes:?}");
    assert!(!is_8bit(&write(&m, Release::R4).0));
    assert!(!is_8bit(&write(&m, Release::R2017).0));

    let id = m.layers().last().unwrap();
    m.layer_mut(id).unwrap().set_name("fresh").unwrap();
    assert!(is_8bit(&write(&m, Release::R3).0));
    m.layer_mut(id).unwrap().set_name("\u{3a9}").unwrap();
    let (out, notes) = write(&m, Release::R3);
    assert!(!is_8bit(&out) && noted(&notes), "{notes:?}");
    let back = Model::parse(&out).unwrap();
    assert!(back
        .layers()
        .any(|id| back.layer(id).unwrap().name() == "\u{3a9}"));
}

// -------------------------------------------------------- custom line styles

/// A custom line style no layer names: nothing else would tell of its loss.
#[test]
fn a_custom_line_style_is_reported_on_read() {
    let bytes = edited("2026/layers.skp", |t| {
        let list = t.path_mut(&[0x0208, 0x4074, 0x4075]).unwrap();
        let mut custom = list.children().last().unwrap().clone();
        let id = Record::narrow(0x05DE, 0x7000);
        custom.path_mut(&[0x05DC]).unwrap().set(id);
        custom.set(Record::string(0x4077, "Wide"));
        list.children_mut().unwrap().push(custom);
    });
    let m = RawModel::parse(&bytes).unwrap();
    let class = "constant line style list length holds another value";
    let told = |d: &Diagnostic| matches!(d, Diagnostic::Skipped { class: c, .. } if c == class);
    assert_eq!(m.diagnostics.iter().filter(|d| told(d)).count(), 1);
    let mut ledger = Ledger::default();
    ledger.add("a file", &bytes).unwrap();
    let text = ledger.document();
    let row = "| constant line style list length |";
    let line = text.lines().find(|l| l.starts_with(row)).unwrap();
    assert!(line.contains("another value in 1 files"), "{line}");
}

#[test]
fn a_removed_scene_leaves_the_others_their_flags() {
    let bytes = edited("2026/two-scenes.skp", |t| {
        let mut n = 0;
        each(t, 0x7148, &mut |s| {
            s.set(Record::u8(0x7157, u8::from(n == 0)));
            n += 1;
        });
    });
    let mut m = Model::parse(&bytes).unwrap();
    let id = m.scenes().next().unwrap();
    m.remove_scene(id).unwrap();
    assert_eq!(values(&own(&m), 0x7148, 0x7157), [[0]]);
}

// ------------------------------------------- the census of such a file

/// `0x139e` is a rule of the build row; a save of the row can lack it.
#[test]
fn containers_without_0x139e() {
    let path = "1388/139e";
    let bytes = tree_edited("2021/Clip2040_v1.skp", path, |t| {
        each(t, 0x1388, &mut |c| {
            c.remove(0x139E);
        });
    });
    keeps(&bytes, path);
}

#[test]
fn a_definition_without_a_thumbnail_record() {
    let path = "157c/1585";
    let bytes = tree_edited("2026/box-component.skp", path, |t| {
        each(t, 0x157C, &mut |d| {
            assert_eq!(d.remove(0x1585), 1);
        });
    });
    keeps(&bytes, path);
}

#[test]
fn a_dimension_without_a_font() {
    let path = "59d8/59da";
    let bytes = tree_edited("2026/dimension.skp", path, |t| {
        each(t, 0x59D8, &mut |d| {
            assert_eq!(d.remove(0x59DA), 1);
        });
    });
    keeps(&bytes, path);
}

/// The mark of an image's own material, on a material no image has (an
/// image taken apart leaves its material on a face).
#[test]
fn the_image_mark_of_a_material_on_a_face() {
    let path = "30d5/32c8/32ca";
    let bytes = tree_edited("2026/material-one-face.skp", path, |t| {
        let list = t
            .path_mut(&[0x01F7, 0x30D4, 0x30D5])
            .expect("the materials");
        each(list, 0x32C8, &mut |m| {
            m.set(Record::u8(0x32CA, 1));
        });
    });
    keeps(&bytes, path);
}

#[test]
fn the_thumbnail_flag_of_a_scene_with_a_thumbnail() {
    let path = "6d61/7148/7157";
    let bytes = tree_edited("2026/two-scenes.skp", path, |t| {
        each(t, 0x7148, &mut |s| {
            assert!(s.get(0x7158).is_some());
            s.set(Record::u8(0x7157, 0));
        });
    });
    keeps(&bytes, path);
}

/// The image's own file name, another than that of the texture.
#[test]
fn the_file_name_of_a_texture_image() {
    let bytes = corpus_bytes("2026/png-texture.skp");
    keeps(&bytes, "@file_name");
    let mut doc = ArchiveDocument::open(&bytes).unwrap();
    let name = "materials/TextureWithAlpha/material.xml";
    let xml = String::from_utf8(doc.entry(name).unwrap().to_vec()).unwrap();
    let edited = xml.replace(
        "file_name=\"TextureWithAlpha.png\"",
        "file_name=\"Other.png\"",
    );
    assert_ne!(edited, xml);
    doc.set_entry(name, edited.into_bytes());
    keeps(&doc.write().unwrap(), "@file_name");
}

#[test]
fn the_8_bit_string_form() {
    let bytes = eight_bit("3/layers.skp");
    assert!(skpwright::unstable::is_8bit_form(&bytes));
    let held = leaves(&bytes).expect("reads whole");
    assert!(held
        .iter()
        .any(|l| l.path == "File17.eight_bit" && l.value == LeafValue::Int(1)));
    keeps(&bytes, "File17.eight_bit");
}
