//! Values held once per file, list or owner that a read followed by a write
//! loses (the last rows of the census), and three writes of values no file
//! of the corpus holds. Every write here is the public one.
//!
//! - An empty attribute container of releases 4 to 6, per owner.
//! - The option sets of releases 2018 to 2020: version 3 and an empty
//!   `PrintOptions`, the writer's own at those releases for every model
//!   (§10.5). Only a `PrintOptions` with entries is carried.
//! - The option sets a 2021+ file holds, and their order (§16.12).
//! - The build a file is of: a web save of `{27.0.0}` has a row, and a
//!   build without one keeps its carried values at its own release.
//! - Meta `0x77` (§16.1), the dimension default `0x5fc5` (§16.13, not
//!   decoded), a procedure without `0x7ec6` (§16.22), a style without
//!   `0x6b70` (§16.14) and the entry name of a definition thumbnail
//!   (§16.3).
//! - A watermark without `0x2eee` and `0x2eef` (§16.14).
//! - `0x2cee`, which is 1 where the current view has a background watermark
//!   and 0 elsewhere, in the 426 archive files of the corpus (candidate:
//!   no file holds two background watermarks). It follows from the list and
//!   is not carried.
//!
//! A carried value is written while its owner is as read; an edited owner,
//! or a row that writes something else, gets the writer's own value, and
//! where the family is counted a note says so. A note counts values: a set
//! with no entries and a container with no dictionaries hold none, and
//! leaving one out or adding one is layout, which follows the target row.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use std::collections::BTreeMap;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, IdMap, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, Body, Build, Record};
use skpwright::{
    Animation, CarriedFamily, Color, Dictionary, Entities, Model, Note, NoteKind, OwnerId, Release,
    StyleId, WriteOptions,
};
use written::{all_below, env, kids, leaf, meta_field, only, root};

// ---------------------------------------------------------------- helpers

fn parse(file: &str) -> Model {
    Model::parse(&corpus_bytes(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let w = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (w.bytes, w.notes)
}

/// The count of the note of `family`, 0 where there is none.
fn replaced(notes: &[Note], family: CarriedFamily) -> usize {
    let kind = NoteKind::CarriedValueReplaced(family);
    let found: Vec<_> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(found.len() <= 1, "one note per family: {found:?}");
    found.first().map_or(0, |n| n.count().unwrap_or(1))
}

/// The census's losses, at the paths `wanted` names, of `file` written at
/// `release` by the public call.
fn losses(file: &str, release: Release, wanted: fn(&str) -> bool) -> Vec<String> {
    let source = corpus_bytes(file);
    let (out, notes) = write(&parse(file), release);
    let kinds: Vec<NoteKind> = notes.iter().map(Note::kind).collect();
    let mut diffs = census::compare(
        &leaves(&source).expect("leaves"),
        &leaves(&out).expect("leaves"),
        &IdMap::new(),
        &kinds,
    );
    census::allow(file, &mut diffs);
    diffs
        .iter()
        .filter(|d| d.class == census::Class::Loss && wanted(&d.path))
        .map(|d| {
            format!(
                "{} {}: {} -> {}",
                d.kind(),
                d.path,
                census::show(&d.source),
                census::show(&d.written)
            )
        })
        .collect()
}

fn no_loss(file: &str, release: Release, wanted: fn(&str) -> bool) {
    let lost = losses(file, release, wanted);
    assert!(
        lost.is_empty(),
        "{file}: {} losses, the first {:?}",
        lost.len(),
        &lost[..lost.len().min(5)]
    );
}

fn release_of(file: &str) -> Release {
    parse(file).release().expect("a release")
}

// ------------------------------------------- empty attribute containers, 4-6

const EMPTY: [(&str, Release); 3] = [
    ("4/annotation-order.skp", Release::R4),
    ("5/annotation-order.skp", Release::R5),
    ("6/annotation-order.skp", Release::R6),
];

/// The attribute containers of a stream file, and those of them that hold
/// no dictionary.
fn containers(bytes: &[u8]) -> (usize, usize) {
    let lists: Vec<LeafValue> = (leaves(bytes).expect("leaves").into_iter())
        .filter(|l| l.path == "AttrContainer.dictionaries")
        .map(|l| l.value)
        .collect();
    let empty = (lists.iter())
        .filter(|v| matches!(v, LeafValue::Ids(ids) if ids.is_empty()))
        .count();
    (lists.len(), empty)
}

#[test]
fn empty_attribute_containers_are_kept() {
    for (file, release) in EMPTY {
        assert_eq!(release_of(file), release, "{file}");
        let saved = containers(&corpus_bytes(file));
        assert_eq!(saved, (378, 136), "{file} as saved");
        assert_eq!(
            containers(&write(&parse(file), release).0),
            saved,
            "{file} rewritten"
        );
        no_loss(file, release, |_| true);
    }
}

/// An owner of an empty container that gains a dictionary stores it there,
/// and the other owners keep theirs empty.
#[test]
fn an_owner_given_a_dictionary_leaves_the_other_containers_empty() {
    let (file, release) = EMPTY[0];
    let mut m = parse(file);
    let ids: Vec<_> = m.instances(Entities::Root).collect();
    assert!(!ids.is_empty() && ids.len() < 136, "{}", ids.len());
    for &id in &ids {
        m.set_attributes(OwnerId::Instance(id), vec![Dictionary::new("spec")])
            .unwrap();
    }
    let (out, notes) = write(&m, release);
    let empty = containers(&out).1;
    assert!(empty >= 136 - ids.len(), "{empty}");
    let back = Model::parse(&out).unwrap();
    let held = (back.instances(Entities::Root))
        .filter(|&id| (back.attributes(OwnerId::Instance(id)).iter()).any(|d| d.name == "spec"))
        .count();
    assert_eq!(held, ids.len());
    assert!(
        (notes.iter()).all(|n| !matches!(n.kind(), NoteKind::CarriedValueReplaced(_))),
        "{notes:?}"
    );
}

/// The release of the file is not the only one that writes them: each of 4
/// to 6 does, for the same owners.
#[test]
fn empty_attribute_containers_are_written_at_releases_4_to_6() {
    let m = parse(EMPTY[0].0);
    for release in [Release::R4, Release::R5, Release::R6] {
        let (out, notes) = write(&m, release);
        assert_eq!(containers(&out).1, 136, "{release:?}");
        assert!(
            (notes.iter()).all(|n| !matches!(n.kind(), NoteKind::CarriedValueReplaced(_))),
            "{release:?}: {notes:?}"
        );
    }
}

/// An empty container holds no value: no other release writes one, and no
/// note counts it.
#[test]
fn other_releases_write_no_empty_container() {
    for (file, _) in EMPTY {
        let m = parse(file);
        for release in [
            Release::R7,
            Release::R8,
            Release::R2013,
            Release::R2017,
            Release::R2020,
        ] {
            let (out, notes) = write(&m, release);
            assert_eq!(containers(&out).1, 0, "{file}, {release:?}");
            assert!(
                (notes.iter()).all(|n| !matches!(n.kind(), NoteKind::CarriedValueReplaced(_))),
                "{file}, {release:?}: {notes:?}"
            );
        }
        let (out, _) = write(&m, Release::R2027);
        let tree = root(&out);
        let held = all_below(&tree, 0x36B1);
        assert!(!held.is_empty(), "{file}");
        assert!(held.iter().all(|c| !kids(c).is_empty()), "{file}");
    }
}

// --------------------------------------------- option sets of 2018 to 2020

const STREAM_SETS: [(&str, Release); 6] = [
    ("2018/annotation-order.skp", Release::R2018),
    ("2018/box.skp", Release::R2018),
    ("2019/annotation-order.skp", Release::R2019),
    ("2019/box.skp", Release::R2019),
    ("2020/annotation-order.skp", Release::R2020),
    ("2020/box.skp", Release::R2020),
];

const FIVE: [&str; 5] = [
    "NamedOptions",
    "PageOptions",
    "PrintOptions",
    "SlideshowOptions",
    "UnitsOptions",
];

const FOUR: [&str; 4] = [
    "NamedOptions",
    "PageOptions",
    "SlideshowOptions",
    "UnitsOptions",
];

/// The option sets of a stream file, in file order, and their version.
fn stream_sets(bytes: &[u8]) -> (i128, Vec<&'static str>) {
    let mut found: Vec<(usize, &str)> = FIVE
        .iter()
        .filter_map(|&name| {
            let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let at = bytes.windows(wide.len()).position(|w| w == wide)?;
            Some((at, name))
        })
        .collect();
    found.sort_unstable();
    let version = (leaves(bytes).expect("leaves").into_iter())
        .find(|l| l.path == "File17.options_version")
        .map(|l| match l.value {
            LeafValue::Int(v) => v,
            v => panic!("{v:?}"),
        });
    (
        version.expect("a version"),
        found.into_iter().map(|f| f.1).collect(),
    )
}

const YEARS_3: [Release; 3] = [Release::R2018, Release::R2019, Release::R2020];

/// Every SketchUp save of 2018 to 2020 holds these, so they are what those
/// releases write.
fn release_default() -> (i128, Vec<&'static str>) {
    (3, FIVE.to_vec())
}

#[test]
fn the_option_sets_of_2018_to_2020_are_kept() {
    for (file, release) in STREAM_SETS {
        let saved = release_default();
        assert_eq!(stream_sets(&corpus_bytes(file)), saved, "{file} as saved");
        let (out, notes) = write(&parse(file), release);
        assert_eq!(stream_sets(&out), saved, "{file} rewritten");
        assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{file}");
        no_loss(file, release, |_| true);
    }
}

/// A later release that holds the version takes the sets too.
#[test]
fn the_option_sets_of_2018_are_written_at_2020() {
    let (out, notes) = write(&parse("2018/box.skp"), Release::R2020);
    assert_eq!(stream_sets(&out), release_default());
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{notes:?}");
}

/// The version and the empty set are the release's, whatever the model came
/// from: one that was built, or read from a release without them.
#[test]
fn a_built_or_converted_model_takes_the_releases_option_sets() {
    let built = Model::new();
    let older = parse("2017/box.skp");
    for release in YEARS_3 {
        for (what, m) in [("built", &built), ("2017/box", &older)] {
            let (out, notes) = write(m, release);
            assert_eq!(stream_sets(&out), release_default(), "{what}, {release:?}");
            assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{what}");
        }
    }
}

/// Releases up to 2017 keep version 2 and four sets; the empty `PrintOptions`
/// and the version have no place there and are not counted.
#[test]
fn a_2018_file_written_at_2017_loses_no_counted_set() {
    let (out, notes) = write(&parse("2018/box.skp"), Release::R2017);
    assert_eq!(stream_sets(&out), (2, FOUR.to_vec()));
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{notes:?}");
}

fn with_new_animation_of(mut m: Model) -> Model {
    let animation = Animation {
        transition_s: m.animation().transition_s + 5.0,
        ..m.animation().clone()
    };
    m.set_animation(animation).unwrap();
    m
}

fn with_new_animation(file: &str) -> Model {
    with_new_animation_of(parse(file))
}

/// Nothing of these sets is carried, so an edit replaces nothing.
#[test]
fn edited_option_sets_of_2018_take_the_releases_sets_without_a_note() {
    let m = with_new_animation("2018/box.skp");
    let (out, notes) = write(&m, Release::R2018);
    assert_eq!(stream_sets(&out), release_default());
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{notes:?}");
    let back = Model::parse(&out).unwrap();
    assert_eq!(back.animation().transition_s, m.animation().transition_s);
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// A counted string of a stream file, under 255 characters.
fn wide(s: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE, 0xFF, u8::try_from(s.len()).unwrap()];
    out.extend(utf16(s));
    out
}

/// The name of `PrintOptions` with one entry, `Print.FitToPage` as the
/// integer 1, and the empty key that ends the set.
fn print_block() -> Vec<u8> {
    let mut block = utf16("PrintOptions");
    block.extend(wide("Print.FitToPage"));
    block.extend([0x04, 1, 0, 0, 0]);
    block.extend(wide(""));
    block
}

/// `2018/box.skp` with that entry added to its empty `PrintOptions`. No
/// committed file of 2018 to 2020 holds one.
fn with_print_entry() -> Vec<u8> {
    let mut bytes = corpus_bytes("2018/box.skp");
    let name = utf16("PrintOptions");
    let at = bytes.windows(name.len()).position(|w| w == name).unwrap() + name.len();
    assert_eq!(bytes[at..at + 4], wide(""), "the set is empty");
    let block = print_block();
    bytes.splice(at..at, block[name.len()..block.len() - 4].iter().copied());
    bytes
}

fn holds(bytes: &[u8], block: &[u8]) -> bool {
    bytes.windows(block.len()).any(|w| w == block)
}

#[test]
fn a_print_options_with_entries_is_carried() {
    let source = with_print_entry();
    assert!(holds(&source, &print_block()));
    let m = Model::parse(&source).unwrap();
    for release in [Release::R2018, Release::R2020] {
        let (out, notes) = write(&m, release);
        assert!(holds(&out, &print_block()), "{release:?}");
        assert_eq!(stream_sets(&out), release_default(), "{release:?}");
        assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{release:?}");
    }
}

#[test]
fn edited_print_options_take_the_releases_empty_set_with_a_note() {
    let m = with_new_animation_of(Model::parse(&with_print_entry()).unwrap());
    let (out, notes) = write(&m, Release::R2018);
    assert!(!holds(&out, &print_block()));
    assert_eq!(stream_sets(&out), release_default());
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 1, "{notes:?}");
}

#[test]
fn print_options_with_entries_written_at_2017_are_counted() {
    let m = Model::parse(&with_print_entry()).unwrap();
    let (out, notes) = write(&m, Release::R2017);
    assert_eq!(stream_sets(&out), (2, FOUR.to_vec()));
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 1, "{notes:?}");
}

// -------------------------------------------------- option sets of 2021+

/// Web-app saves labeled `{27.0.0}`, revision 18.
const WEB_27: [&str; 2] = ["2027/attr-nested.skp", "pairs/webapp/box-from-2013.skp"];

/// The web app's order.
const WEB_SETS: [&str; 4] = [
    "PageOptions",
    "NamedOptions",
    "SlideshowOptions",
    "UnitsOptions",
];

fn archive_sets(bytes: &[u8]) -> Vec<String> {
    let tree = root(bytes);
    all_below(&tree, 0x61AA)
        .into_iter()
        .map(|s| String::from_utf8(leaf(only(s, 0x61AB, "set")).to_vec()).unwrap())
        .collect()
}

fn is_option_set(path: &str) -> bool {
    path.starts_with("model.dat/01f4/0200/")
}

#[test]
fn the_web_saves_of_27_0_0_have_a_row_of_their_own() {
    for file in WEB_27 {
        let raw = RawModel::parse(&corpus_bytes(file)).unwrap();
        assert!(Build::of_model(&raw).is_some(), "{file}: no row");
        let (out, _) = write(&parse(file), Release::R2027);
        let back = RawModel::parse(&out).unwrap();
        assert_eq!(back.version, "{27.0.0}", "{file}");
        assert_eq!(back.revision(), Some(18), "{file}");
        let last = back.save_history().last().expect("a history");
        assert_eq!(last.app, "SketchUp Web", "{file}");
    }
}

/// The row of a web save does not become the row of the release.
#[test]
fn a_built_model_is_still_written_as_27_0_267() {
    let (out, _) = write(&Model::new(), Release::R2027);
    assert_eq!(RawModel::parse(&out).unwrap().version, "{27.0.267}");
}

#[test]
fn the_option_sets_of_a_27_0_0_web_save_are_kept() {
    for file in WEB_27 {
        assert_eq!(archive_sets(&corpus_bytes(file)), WEB_SETS, "{file}");
        let (out, notes) = write(&parse(file), Release::R2027);
        assert_eq!(archive_sets(&out), WEB_SETS, "{file} rewritten");
        assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{file}");
        no_loss(file, Release::R2027, is_option_set);
    }
}

/// The sets of these saves hold the pairs the writer gives them, so an edit
/// replaces no value.
#[test]
fn edited_option_sets_of_a_web_save_take_its_rows_sets_without_a_note() {
    let m = with_new_animation(WEB_27[0]);
    let (out, notes) = write(&m, Release::R2027);
    assert_eq!(archive_sets(&out), WEB_SETS);
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{notes:?}");
    let back = Model::parse(&out).unwrap();
    assert_eq!(back.animation().transition_s, m.animation().transition_s);
}

const BOOL: u16 = 0x38AA;
const PAIR: &str = "Print.FitToPage";

/// `file` with the pair [`PAIR`] added to its set `set`.
fn with_pair(file: &str, set: &str) -> Vec<u8> {
    fn child(r: &mut Record, tag: u16) -> &mut Record {
        (r.children_mut().expect("children").iter_mut())
            .find(|k| k.tag == tag)
            .unwrap_or_else(|| panic!("no {tag:#06x}"))
    }
    let mut d = ArchiveDocument::open(&corpus_bytes(file)).unwrap();
    let mut tree = d.tree().unwrap();
    let list = child(child(child(&mut tree, 0x0200), 0x61A8), 0x61A9);
    let found = (list.children_mut().expect("sets").iter_mut())
        .find(|s| leaf(only(s, 0x61AB, "set")) == set.as_bytes())
        .expect("the set");
    let pairs = child(found, 0x61AC);
    let mut new = kids(pairs).to_vec();
    new.push(Record::leaf(0x61AD, PAIR.as_bytes().to_vec()));
    new.push(Record::kids(0x38A4, vec![Record::leaf(BOOL, vec![1])]));
    *pairs = Record::kids(0x61AC, new);
    d.set_tree(&tree);
    d.write().unwrap()
}

fn holds_pair(bytes: &[u8]) -> bool {
    let tree = root(bytes);
    all_below(&tree, 0x61AD)
        .iter()
        .any(|k| leaf(k) == PAIR.as_bytes())
}

#[test]
fn an_edit_that_drops_a_pair_of_a_set_is_noted() {
    let source = with_pair(WEB_27[0], "NamedOptions");
    assert!(holds_pair(&source));
    let m = with_new_animation_of(Model::parse(&source).unwrap());
    let (out, notes) = write(&m, Release::R2027);
    assert!(!holds_pair(&out));
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 1, "{notes:?}");
}

/// The public row of 2022 is a desktop build, which writes five sets. The
/// fifth is empty and the order is the row's: no value of the file is lost.
#[test]
fn an_empty_set_another_row_adds_is_not_counted() {
    let (out, notes) = write(&parse(WEB_27[0]), Release::R2022);
    assert_eq!(archive_sets(&out).len(), 5);
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{notes:?}");
}

/// The web build of 2026 writes the same four sets in the same order.
#[test]
fn a_row_with_the_same_sets_gives_no_note() {
    let (out, notes) = write(&parse(WEB_27[0]), Release::R2026);
    assert_eq!(archive_sets(&out), WEB_SETS);
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{notes:?}");
}

/// Saves of five sets, the fifth, `PrintOptions`, empty.
const FIVE_SETS: [&str; 3] = [
    "2021/Clip2040_v1.skp",
    "2025/SU_File.skp",
    "2027/n-base.skp",
];

#[test]
fn an_empty_set_a_row_leaves_out_is_not_counted() {
    for file in FIVE_SETS {
        assert_eq!(archive_sets(&corpus_bytes(file)).len(), 5, "{file}");
        let (out, notes) = write(&parse(file), Release::R2026);
        assert_eq!(archive_sets(&out), WEB_SETS, "{file}");
        assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 0, "{file}");
    }
}

/// No committed save holds a `PrintOptions` with entries.
#[test]
fn a_set_with_entries_a_row_leaves_out_is_counted() {
    let m = Model::parse(&with_pair(FIVE_SETS[0], "PrintOptions")).unwrap();
    let (out, notes) = write(&m, Release::R2026);
    assert!(!holds_pair(&out));
    assert_eq!(replaced(&notes, CarriedFamily::OptionSet), 1, "{notes:?}");
}

// ------------------------------------------------- a build without a row

const SEED: &str = "2024/startup_seed.skp";

/// The number of records `0x7384` and `0x7387`, which [`SEED`] holds and the
/// public row of 2024 leaves out.
fn seed_records(bytes: &[u8]) -> (usize, usize) {
    let tree = root(bytes);
    (
        all_below(&tree, 0x7384).len(),
        all_below(&tree, 0x7387).len(),
    )
}

/// [`SEED`] labelled with a build of 2024 that the table does not list. Its
/// release is its own all the same, so what it holds is written there.
#[test]
fn a_build_without_a_row_keeps_its_carried_values_at_its_release() {
    let saved = seed_records(&corpus_bytes(SEED));
    assert_eq!(saved, (1, 1));
    let mut raw = RawModel::parse(&corpus_bytes(SEED)).unwrap();
    raw.version = "{24.0.999}".into();
    let (out, notes) = write(&Model::from_raw(raw), Release::R2024);
    assert_eq!(seed_records(&out), saved);
    assert_eq!(
        replaced(&notes, CarriedFamily::DisplayRecord),
        0,
        "{notes:?}"
    );
}

// ------------------------------------------------------------- meta 0x77

fn meta_77(bytes: &[u8]) -> Vec<u8> {
    meta_field(bytes, 0x77)
}

/// Each file and the value it holds.
const META: [(&str, u8); 3] = [
    ("2027/attr-nested.skp", 4),
    ("pairs/webapp/box-from-2013.skp", 4),
    ("2027/rev-r77-9.skp", 9),
];

#[test]
fn meta_77_is_kept_at_the_files_own_release() {
    for (file, held) in META {
        assert_eq!(meta_77(&corpus_bytes(file)), [held, 0], "{file}");
        let (out, notes) = write(&parse(file), Release::R2027);
        assert_eq!(meta_77(&out), [held, 0], "{file} rewritten");
        assert_eq!(replaced(&notes, CarriedFamily::MetaString), 0, "{file}");
    }
}

#[test]
fn another_row_writes_its_own_meta_77_with_a_note() {
    // The web saves hold the value their own build row writes (R18.11), so
    // another row's value replaces it and no note is counted.
    for file in ["2027/attr-nested.skp", "pairs/webapp/box-from-2013.skp"] {
        let (out, notes) = write(&parse(file), Release::R2026);
        assert_eq!(meta_77(&out), [1, 0], "{file}");
        assert_eq!(replaced(&notes, CarriedFamily::MetaString), 0, "{file}");
    }
    // rev-r77-9 holds 9, which its row does not write: the carried value is
    // replaced and counted once.
    let file = "2027/rev-r77-9.skp";
    let (out, notes) = write(&parse(file), Release::R2026);
    assert_eq!(meta_77(&out), [1, 0], "{file}");
    assert_eq!(replaced(&notes, CarriedFamily::MetaString), 1, "{file}");
}

#[test]
fn a_built_model_takes_the_rows_meta_77() {
    let (out, notes) = write(&Model::new(), Release::R2027);
    assert_eq!(meta_77(&out), [3, 0]);
    assert_eq!(replaced(&notes, CarriedFamily::MetaString), 0);
}

// ------------------------------------------------- the dimension's 0x5fc5

const SLOT: &str = "2022/v_slot_RPI_mount.skp";
const BLACK: [u8; 4] = [0, 0, 0, 0xFF];

fn dimension_word(bytes: &[u8]) -> Vec<u8> {
    let tree = root(bytes);
    let defaults = all_below(&tree, 0x5FB4);
    assert_eq!(defaults.len(), 1);
    leaf(only(defaults[0], 0x5FC5, "dimension defaults")).to_vec()
}

#[test]
fn the_dimension_word_is_kept() {
    assert_eq!(dimension_word(&corpus_bytes(SLOT)), [0; 4]);
    let (out, notes) = write(&parse(SLOT), Release::R2022);
    assert_eq!(dimension_word(&out), [0; 4]);
    assert_eq!(replaced(&notes, CarriedFamily::DisplayRecord), 0);
}

#[test]
fn another_row_writes_its_own_dimension_word_with_a_note() {
    let (out, notes) = write(&parse(SLOT), Release::R2027);
    assert_eq!(dimension_word(&out), BLACK);
    assert_eq!(replaced(&notes, CarriedFamily::DisplayRecord), 1);
}

#[test]
fn edited_dimension_defaults_take_the_writers_word_with_a_note() {
    let mut m = parse(SLOT);
    let mut defaults = m.dimension_defaults().expect("defaults");
    defaults.color = Color {
        r: 9,
        g: 8,
        b: 7,
        a: 255,
    };
    m.set_dimension_defaults(Some(defaults)).unwrap();
    let (out, notes) = write(&m, Release::R2022);
    assert_eq!(dimension_word(&out), BLACK);
    assert_eq!(replaced(&notes, CarriedFamily::DisplayRecord), 1);
}

// ------------------------------------------------ a procedure's 0x7ec6

const FOLLOWME: &str = "2027/proc-followme.skp";

/// Whether each procedure record holds `0x7ec6`.
fn parameter_records(bytes: &[u8]) -> Vec<bool> {
    let tree = root(bytes);
    all_below(&tree, 0x7EC2)
        .into_iter()
        .map(|p| kids(p).iter().any(|k| k.tag == 0x7EC6))
        .collect()
}

#[test]
fn a_procedure_without_parameters_gets_no_record() {
    let saved = parameter_records(&corpus_bytes(FOLLOWME));
    assert_eq!(saved, [false]);
    let out = write(&parse(FOLLOWME), Release::R2027).0;
    assert_eq!(parameter_records(&out), saved);
    no_loss(FOLLOWME, Release::R2027, |p| p.ends_with("/7ec6"));
}

/// An edited procedure takes the writer's record. No note counts it.
#[test]
fn an_edited_procedure_gets_the_record() {
    let mut m = parse(FOLLOWME);
    let ids: Vec<_> = m.procedures().collect();
    assert_eq!(ids.len(), 1);
    m.procedure_mut(ids[0])
        .unwrap()
        .set_parameters("{}")
        .unwrap();
    let out = write(&m, Release::R2027).0;
    assert_eq!(parameter_records(&out), [true]);
}

// ------------------------------------------------------ a style's 0x6b70

const NO_WATERMARK_LIST: [&str; 11] = [
    "2026/style-sketchy.skp",
    "pairs/webapp/box-sty-airbrush.skp",
    "pairs/webapp/box-sty-airbrushend.skp",
    "pairs/webapp/box-sty-cdoc.skp",
    "pairs/webapp/box-sty-hidden.skp",
    "pairs/webapp/box-sty-jitter.skp",
    "pairs/webapp/box-sty-shaded.skp",
    "pairs/webapp/box-sty-shadedtex.skp",
    "pairs/webapp/box-sty-wire.skp",
    "pairs/webapp/box-sty-xray.skp",
    "pairs/webapp/box-tag-red.skp",
];

/// Whether each listed style record holds `0x6b70`. The current style's
/// record (below `0x697b`) holds none and is not among them.
fn watermark_lists(bytes: &[u8]) -> Vec<bool> {
    let tree = root(bytes);
    let list = all_below(&tree, 0x6979);
    assert_eq!(list.len(), 1);
    kids(list[0])
        .iter()
        .filter(|k| k.tag == 0x6B6C)
        .map(|s| kids(s).iter().any(|k| k.tag == 0x6B70))
        .collect()
}

#[test]
fn a_style_without_a_watermark_list_gets_none() {
    for file in NO_WATERMARK_LIST {
        let saved = watermark_lists(&corpus_bytes(file));
        assert!(saved.contains(&false), "{file}: {saved:?}");
        let (out, notes) = write(&parse(file), release_of(file));
        assert_eq!(watermark_lists(&out), saved, "{file}");
        assert_eq!(replaced(&notes, CarriedFamily::StyleText), 0, "{file}");
        no_loss(file, release_of(file), |p| p.ends_with("/6b70"));
    }
}

const SKETCHY: &str = "2026/style-sketchy.skp";

/// The one style of [`SKETCHY`] without the list, and every record's state.
fn without_list() -> (usize, Vec<bool>) {
    let saved = watermark_lists(&corpus_bytes(SKETCHY));
    let lacking: Vec<usize> = (0..saved.len()).filter(|&i| !saved[i]).collect();
    assert_eq!(lacking.len(), 1, "{saved:?}");
    (lacking[0], saved)
}

#[test]
fn a_renamed_style_takes_the_empty_list_with_a_note() {
    let (at, saved) = without_list();
    let mut m = parse(SKETCHY);
    let ids: Vec<StyleId> = m.styles().collect();
    assert_eq!(ids.len(), saved.len());
    m.style_mut(ids[at]).unwrap().set_name("Renamed").unwrap();
    let (out, notes) = write(&m, release_of(SKETCHY));
    assert!(watermark_lists(&out).iter().all(|&held| held));
    assert_eq!(replaced(&notes, CarriedFamily::StyleText), 1, "{notes:?}");
}

#[test]
fn another_row_writes_the_empty_list_with_a_note() {
    without_list();
    let (out, notes) = write(&parse(SKETCHY), Release::R2027);
    assert!(watermark_lists(&out).iter().all(|&held| held));
    assert_eq!(replaced(&notes, CarriedFamily::StyleText), 1, "{notes:?}");
}

// --------------------------------------- definition thumbnail entry names

const THUMBNAILS: [&str; 3] = [
    "2026/long-name.skp",
    "2026/mixed-definition.skp",
    "third-party/theater-2026.skp",
];

#[test]
fn a_definition_thumbnail_keeps_its_entry_name() {
    for file in THUMBNAILS {
        no_loss(file, release_of(file), |p| {
            p.ends_with("/232a") || p.starts_with("thumbnails/")
        });
    }
}

const MIXED: &str = "2026/mixed-definition.skp";

fn thumbnail_names(bytes: &[u8]) -> Vec<String> {
    let mut names: Vec<String> = (written::doc(bytes).entry_names().iter())
        .filter(|n| n.starts_with("thumbnails/"))
        .map(|n| n.to_string())
        .collect();
    names.sort();
    names
}

/// The name read goes with the definition's name. No note counts it.
#[test]
fn a_renamed_definition_names_its_thumbnail_anew() {
    assert!(thumbnail_names(&corpus_bytes(MIXED)).contains(&"thumbnails/0.png".into()));
    let mut m = parse(MIXED);
    let id = (m.definitions())
        .find(|&i| m.definition(i).unwrap().name() == "0.5 box")
        .expect("the definition");
    m.definition_mut(id).unwrap().set_name("Renamed").unwrap();
    let names = thumbnail_names(&write(&m, release_of(MIXED)).0);
    assert!(
        names.contains(&"thumbnails/Renamed.png".into()),
        "{names:?}"
    );
    assert!(!names.contains(&"thumbnails/0.png".into()), "{names:?}");
}

// ------------------------------------------- a watermark's 0x2eee, 0x2eef

const NO_FITTING: [&str; 5] = [
    "2021/tool_holder_4.skp",
    "2022/minecraft_torch.skp",
    "2022/paraspigoli.skp",
    "2022/v_slot_RPI_mount.skp",
    "2023/Mesa.skp",
];

/// Whether each watermark record holds `0x2eee` and `0x2eef`.
fn fitting(bytes: &[u8]) -> Vec<(bool, bool)> {
    let tree = root(bytes);
    all_below(&tree, 0x2EE0)
        .into_iter()
        .map(|w| {
            let has = |tag| kids(w).iter().any(|k| k.tag == tag);
            (has(0x2EEE), has(0x2EEF))
        })
        .collect()
}

#[test]
fn a_watermark_without_the_fitting_records_gets_none() {
    for file in NO_FITTING {
        assert_eq!(fitting(&corpus_bytes(file)), [(false, false)], "{file}");
        let (out, notes) = write(&parse(file), release_of(file));
        assert_eq!(fitting(&out), [(false, false)], "{file} rewritten");
        assert_eq!(replaced(&notes, CarriedFamily::WatermarkImage), 0, "{file}");
        no_loss(file, release_of(file), |p| {
            p.ends_with("/2eee") || p.ends_with("/2eef")
        });
    }
}

/// Another row writes the two records with derived values: a reader finds
/// what the file did not hold, once for each watermark.
#[test]
fn another_row_writes_the_fitting_records_with_a_note() {
    for file in NO_FITTING {
        let (out, notes) = write(&parse(file), Release::R2027);
        assert_eq!(fitting(&out), [(true, true)], "{file}");
        assert_eq!(
            replaced(&notes, CarriedFamily::WatermarkImage),
            1,
            "{file}: {notes:?}"
        );
    }
}

#[test]
fn an_edited_watermark_gets_the_fitting_records_with_a_note() {
    let file = NO_FITTING[1];
    let mut m = parse(file);
    let ids: Vec<_> = m.watermarks().collect();
    assert_eq!(ids.len(), 1);
    let mut data = m.watermark(ids[0]).unwrap().data().clone();
    data.tiled = true;
    m.watermark_mut(ids[0]).unwrap().set_data(data).unwrap();
    let (out, notes) = write(&m, release_of(file));
    assert_eq!(fitting(&out), [(true, true)]);
    assert_eq!(
        replaced(&notes, CarriedFamily::WatermarkImage),
        1,
        "{notes:?}"
    );
}

/// Two watermarks of one image, and the web app's own.
const SHARED: &str = "pairs/make2017-web/d17-wm-two-overlay.skp";

/// [`SHARED`] with the fitting records taken out of its `bare`th watermark
/// record, which shares its image with another under another name.
fn one_bare(bare: usize) -> Vec<u8> {
    fn strip(r: &mut Record, seen: &mut usize, bare: usize) {
        if let Body::Kids(k) = &mut r.body {
            if r.tag == 0x2EE0 {
                if *seen == bare {
                    k.retain(|c| !matches!(c.tag, 0x2EEE | 0x2EEF));
                }
                *seen += 1;
            }
            k.iter_mut().for_each(|c| strip(c, seen, bare));
        }
    }
    let mut doc = ArchiveDocument::open(&corpus_bytes(SHARED)).unwrap();
    let mut tree = doc.tree().unwrap();
    strip(&mut tree, &mut 0, bare);
    doc.set_tree(&tree);
    doc.write().unwrap()
}

#[test]
fn a_bare_watermark_beside_a_fitted_one_of_its_image_stays_bare() {
    for bare in [0, 1] {
        let file = one_bare(bare);
        let saved = fitting(&file);
        let mut expected = vec![(true, true); 3];
        expected[bare] = (false, false);
        assert_eq!(saved, expected, "record {bare}: the fixture");
        let m = Model::parse(&file).unwrap();
        let release = m.release().expect("a release");
        let (out, notes) = write(&m, release);
        assert_eq!(fitting(&out), saved, "record {bare}");
        assert_eq!(
            replaced(&notes, CarriedFamily::WatermarkImage),
            0,
            "record {bare}: {notes:?}"
        );
    }
}

// ------------------------------------------------------------------ 0x2cee

const BACKGROUNDS: [&str; 2] = [
    "pairs/make2017-web/d17-wm-background.skp",
    "pairs/make2017-web/d17-wm-overlay-background.skp",
];

fn background_word(bytes: &[u8]) -> Vec<u8> {
    let tree = root(bytes);
    let lists = all_below(&tree, 0x2CEC);
    assert_eq!(lists.len(), 1);
    leaf(only(lists[0], 0x2CEE, "watermarks")).to_vec()
}

#[test]
fn a_background_watermark_sets_the_word() {
    for file in BACKGROUNDS {
        assert_eq!(background_word(&corpus_bytes(file)), [1, 0, 0, 0], "{file}");
        let out = write(&parse(file), release_of(file)).0;
        assert_eq!(background_word(&out), [1, 0, 0, 0], "{file} rewritten");
        no_loss(file, release_of(file), |p| p.ends_with("/2cee"));
    }
}

#[test]
fn a_stream_files_background_watermark_sets_the_word() {
    let m = parse("pairs/make2017/style-wm-background.skp");
    let backgrounds = (m.watermarks())
        .filter(|&i| m.watermark(i).unwrap().data().background)
        .count();
    assert_eq!(backgrounds, 1);
    let out = write(&m, Release::R2027).0;
    assert_eq!(background_word(&out), [1, 0, 0, 0]);
}

/// The word follows the list: it is not a value held from the read.
#[test]
fn a_view_without_a_background_watermark_has_the_word_zero() {
    let file = BACKGROUNDS[0];
    let mut m = parse(file);
    let ids: Vec<_> = m.watermarks().collect();
    for id in ids {
        let mut data = m.watermark(id).unwrap().data().clone();
        data.background = false;
        m.watermark_mut(id).unwrap().set_data(data).unwrap();
    }
    let out = write(&m, release_of(file)).0;
    assert_eq!(background_word(&out), [0; 4]);
}

// ------------------------------------- a layer's opacity that is no number

const ORDER: &str = "2013/annotation-order.skp";

/// [`ORDER`] with the stored opacity of the listed layer `Layer0` (0.0 at
/// 0x1dc01) replaced.
fn layer_opacity(value: f64) -> Vec<u8> {
    let mut bytes = corpus_bytes(ORDER);
    assert_eq!(bytes[0x1dbf1..0x1dbf5], [0xFF, 0x54, 0x54, 0xFF], "rgba");
    assert_eq!(bytes[0x1dc01..0x1dc09], [0; 8]);
    bytes[0x1dc01..0x1dc09].copy_from_slice(&value.to_le_bytes());
    bytes
}

/// The `trans` and `useTrans` of the material document of layer `Layer0`.
fn layer_trans(bytes: &[u8]) -> (String, String) {
    let doc = written::doc(bytes);
    let xml = doc
        .entry("materials/Layer_Layer0/material.xml")
        .expect("the layer's document");
    let xml = std::str::from_utf8(xml).expect("UTF-8");
    let attribute = |name: &str| {
        let open = format!(" {name}=\"");
        let at = xml.find(&open).unwrap_or_else(|| panic!("no {name}")) + open.len();
        xml[at..at + xml[at..].find('"').unwrap()].to_string()
    };
    (attribute("trans"), attribute("useTrans"))
}

#[test]
fn a_layers_non_finite_opacity_is_derived_and_counted() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let m = Model::parse(&layer_opacity(value)).unwrap();
        for release in [Release::R2021, Release::R2026, Release::R2027] {
            let (out, notes) = write(&m, release);
            assert_eq!(
                layer_trans(&out),
                ("0".into(), "0".into()),
                "{value}, {release:?}"
            );
            assert_eq!(
                replaced(&notes, CarriedFamily::MaterialSource),
                1,
                "{value}, {release:?}: {notes:?}"
            );
        }
    }
}

// ---------------------- a non-finite transparency with its flag on

/// [`ORDER`] with the material `*2` flagged as transparent and its stored
/// transparency (0.5 at 0xc7e2) replaced.
fn flagged_transparency(value: f64) -> Model {
    let mut bytes = corpus_bytes(ORDER);
    assert_eq!(bytes[0xc7e2..0xc7ea], 0.5f64.to_le_bytes());
    assert_eq!(bytes[0xc7ea], 0);
    bytes[0xc7e2..0xc7ea].copy_from_slice(&value.to_le_bytes());
    bytes[0xc7ea] = 1;
    Model::parse(&bytes).unwrap()
}

#[test]
fn a_non_finite_transparency_does_not_hide_the_material() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let m = flagged_transparency(value);
        for release in [Release::R2021, Release::R2026, Release::R2027] {
            let (out, notes) = write(&m, release);
            let back = Model::parse(&out).unwrap();
            let id = (back.materials())
                .find(|&i| back.material(i).unwrap().name() == "*2")
                .expect("the material");
            assert_eq!(
                back.material(id).unwrap().opacity(),
                1.0,
                "{value}, {release:?}"
            );
            assert_eq!(
                replaced(&notes, CarriedFamily::MaterialSource),
                1,
                "{value}, {release:?}: {notes:?}"
            );
        }
    }
}

// ------------------------------------------- snaps below the row of 2027

const SNAP: &str = "2027/h-snap.skp";

/// Every container's flags and box, by path and owner.
fn boxes(bytes: &[u8]) -> BTreeMap<(String, u32), u64> {
    (leaves(bytes).expect("leaves").into_iter())
        .filter(|l| l.path.ends_with("/139f") || l.path.contains("/13a0["))
        .map(|l| {
            let value = match l.value {
                LeafValue::Int(v) => v as u64,
                LeafValue::Float(v) => v.to_bits(),
                v => panic!("{}: {v:?}", l.path),
            };
            ((l.path, l.owner.unwrap_or(0)), value)
        })
        .collect()
}

/// A release without snaps leaves them out; the containers' other entities
/// are as read, so their boxes and flags are too.
#[test]
fn leaving_snaps_out_keeps_the_boxes_and_flags() {
    let saved = boxes(&corpus_bytes(SNAP));
    assert!(!saved.is_empty());
    for release in [Release::R2025, Release::R2026] {
        let out = write(&parse(SNAP), release).0;
        assert_eq!(boxes(&out), saved, "{release:?}");
    }
}
