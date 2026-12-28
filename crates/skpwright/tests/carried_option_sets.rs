//! The option sets of a 2026-container file (§16.12) are written back with
//! every pair while the model's attributes, units and animation are as read.
//! The row written decides which sets exist: a set the row lacks is left
//! out, a set the source lacks is added. The source's order is kept when its
//! sets are exactly the row's, and the row's own order is written otherwise.
//! Everything here is read from written bytes.
//!
//! Witnesses: `2021/Clip2040_v1.skp` holds five sets (Units, Page,
//! Slideshow, Named, Print), `2027/n-base.skp` five in another order and
//! `2021/tool_holder_4.skp` four with no `PrintOptions`. No committed file
//! holds a pair in `NamedOptions`, or an f32 or text value in any set; they
//! are added to one through `Document`.

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;
mod written;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::{AttrValue, Attribute, RawModel as Model};
use skpwright::unstable::{
    ArchiveDocument as Document, ArchiveTarget, Build, Record, Revision, StreamDocument,
};
use skpwright::Note;
use skpwright::Release;
use written::*;

const CLIP: &str = "2021/Clip2040_v1.skp";
const BASE: &str = "2027/n-base.skp";
const FOUR: &str = "2021/tool_holder_4.skp";

const PAGE: &str = "PageOptions";
const SLIDESHOW: &str = "SlideshowOptions";
const UNITS: &str = "UnitsOptions";
const NAMED: &str = "NamedOptions";
const PRINT: &str = "PrintOptions";

/// The order of the desktop rows of 21 to 25.
const DESKTOP: [&str; 5] = [UNITS, PAGE, SLIDESHOW, NAMED, PRINT];
/// The order of the rows of 27.
const AT_27: [&str; 5] = [NAMED, PAGE, PRINT, SLIDESHOW, UNITS];
/// The order of the web rows and of 26, which have no `PrintOptions`.
const WEB: [&str; 4] = [PAGE, NAMED, SLIDESHOW, UNITS];
/// An order no row writes.
const SHUFFLED: [&str; 5] = [PRINT, SLIDESHOW, UNITS, NAMED, PAGE];

const RELEASES: [Release; 7] = [
    Release::R2021,
    Release::R2022,
    Release::R2023,
    Release::R2024,
    Release::R2025,
    Release::R2026,
    Release::R2027,
];

fn row_order(r: Release) -> &'static [&'static str] {
    match r {
        Release::R2026 => &WEB,
        Release::R2027 => &AT_27,
        _ => &DESKTOP,
    }
}

/// The order of the thin desktop rows of 21 to 24.
const THIN: [&str; 4] = [NAMED, PAGE, SLIDESHOW, UNITS];

/// What a file holding `source` is written with at a row of `row`: `source`
/// as it is when the names are exactly the row's, else the row's order, each
/// set the source's and an empty one where it has none.
fn expected(source: &[Set], row: &[&str]) -> Vec<Set> {
    let mut a = names(source);
    let mut b = row.to_vec();
    a.sort_unstable();
    b.sort_unstable();
    if a == b {
        return source.to_vec();
    }
    row.iter()
        .map(|&n| {
            source
                .iter()
                .find(|s| s.name == n)
                .cloned()
                .unwrap_or_else(|| Set {
                    name: n.to_string(),
                    pairs: Vec::new(),
                })
        })
        .collect()
}

fn at_release(sets: &[Set], r: Release) -> Vec<Set> {
    expected(sets, row_order(r))
}

// ---------------------------------------------------------------- reading

/// An option set: its name and its pairs as (key, value tag, value bytes),
/// in file order.
#[derive(Debug, Clone, PartialEq)]
struct Set {
    name: String,
    pairs: Vec<(String, u16, Vec<u8>)>,
}

fn option_sets(bytes: &[u8]) -> Vec<Set> {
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
            let mut pairs = Vec::new();
            let mut key = None;
            for k in kids(only(s, 0x61AC, "option set")) {
                if k.tag == 0x61AD {
                    key = Some(k.text());
                } else {
                    let v = &kids(k)[0];
                    pairs.push((key.take().expect("a key"), v.tag, leaf(v).to_vec()));
                }
            }
            Set {
                name: only(s, 0x61AB, "option set").text(),
                pairs,
            }
        })
        .collect()
}

fn names(sets: &[Set]) -> Vec<&str> {
    sets.iter().map(|s| s.name.as_str()).collect()
}

fn set<'a>(sets: &'a [Set], name: &str) -> &'a Set {
    sets.iter().find(|s| s.name == name).expect(name)
}

fn to(m: &Model, target: ArchiveTarget) -> (Vec<u8>, Vec<Note>) {
    m.to_archive_with(target, env())
        .unwrap_or_else(|e| panic!("{target:?}: {e}"))
}

fn own_row(m: &Model) -> ArchiveTarget {
    ArchiveTarget::Build(Build::of_model(m).expect("a row"))
}

// --------------------------------------------------------------- fixtures

const F32: u16 = 0x38A8;
const TEXT: u16 = 0x38AD;
const INT: u16 = 0x38A7;
const BOOL: u16 = 0x38AA;

/// The pairs added to `NamedOptions`, under the keys and value types that
/// saves with such pairs hold; the text pair has no witness.
fn print_pairs() -> Vec<(String, u16, Vec<u8>)> {
    let pair = |k: &str, t: u16, v: &[u8]| (k.to_string(), t, v.to_vec());
    vec![
        pair("Print.ComputeSizeFromScale", BOOL, &[0]),
        pair("Print.FitToPage", BOOL, &[1]),
        pair("Print.Height", F32, &8.25f32.to_le_bytes()),
        pair("Print.LineWeight", F32, &0.25f32.to_le_bytes()),
        pair("Print.NumberOfPages", INT, &3i32.to_le_bytes()),
        pair("Print.Width", F32, &(-0.0f32).to_le_bytes()),
        pair("Print.Title", TEXT, "Plan é <1>".as_bytes()),
    ]
}

fn page_text() -> (String, u16, Vec<u8>) {
    ("Caption".to_string(), TEXT, b"first".to_vec())
}

fn value_record(tag: u16, bytes: &[u8]) -> Record {
    Record::kids(0x38A4, vec![Record::leaf(tag, bytes.to_vec())])
}

/// Add `pairs` to the set `r`.
fn add_pairs(r: &mut Record, pairs: &[(String, u16, Vec<u8>)]) {
    let list = r
        .children_mut()
        .expect("a set")
        .iter_mut()
        .find(|k| k.tag == 0x61AC)
        .expect("pairs");
    let mut new = kids(list).to_vec();
    for (key, tag, bytes) in pairs {
        new.push(Record::leaf(0x61AD, key.clone().into_bytes()));
        new.push(value_record(*tag, bytes));
    }
    *list = Record::kids(0x61AC, new);
}

fn child_mut(r: &mut Record, tag: u16) -> &mut Record {
    r.children_mut()
        .expect("children")
        .iter_mut()
        .find(|k| k.tag == tag)
        .unwrap_or_else(|| panic!("no {tag:#06x}"))
}

/// `file` with its list of option sets replaced by what `f` makes of it.
fn with_sets(file: &str, f: impl FnOnce(Vec<Record>) -> Vec<Record>) -> Vec<u8> {
    let mut d = Document::open(&corpus_bytes(file)).unwrap();
    let mut tree = d.tree().unwrap();
    let list = child_mut(child_mut(child_mut(&mut tree, 0x0200), 0x61A8), 0x61A9);
    let new = f(kids(list).to_vec());
    *list = Record::kids(0x61A9, new);
    d.set_tree(&tree);
    d.write().unwrap()
}

fn named(sets: &[Record], name: &str) -> Record {
    sets.iter()
        .find(|s| only(s, 0x61AB, "set").text() == name)
        .expect(name)
        .clone()
}

/// `n-base.skp` with its sets in an order no row writes, `Print.*` pairs in
/// `NamedOptions` and a text pair in `PageOptions`.
fn fixture() -> Vec<u8> {
    let file = with_sets(BASE, |old| {
        let mut new: Vec<Record> = SHUFFLED.iter().map(|n| named(&old, n)).collect();
        assert_eq!(new.len(), old.len());
        add_pairs(&mut new[3], &print_pairs());
        add_pairs(&mut new[4], &[page_text()]);
        new
    });

    let sets = option_sets(&file);
    assert_eq!(names(&sets), SHUFFLED);
    assert_eq!(set(&sets, NAMED).pairs, print_pairs());
    let m = Model::parse(&file).unwrap();
    assert_eq!(m.diagnostics, vec![]);
    let pages = m.attributes.iter().find(|a| a.key == "Print.NumberOfPages");
    assert_eq!(pages.map(|a| &a.value), Some(&AttrValue::Int(3)));
    assert!(m.attributes.iter().all(|a| a.key != "Print.Height"));
    file
}

// ---------------------------------------------------------- committed files

#[test]
fn a_committed_file_with_print_options_follows_the_row_at_every_release() {
    for (file, order) in [(CLIP, DESKTOP), (BASE, AT_27)] {
        let source = option_sets(&corpus_bytes(file));
        assert_eq!(names(&source), order, "{file}");
        assert!(set(&source, PRINT).pairs.is_empty());
        let m = model(file);
        for r in RELEASES {
            let got = option_sets(&write(&m, r).0);
            assert_eq!(got, at_release(&source, r), "{file} {r:?}");
        }
        let web = option_sets(&write(&m, Release::R2026).0);
        assert_eq!(names(&web), WEB, "{file}: the web order");
    }
}

/// A row that writes five adds an empty `PrintOptions` to a file with four
/// sets and writes its own order.
#[test]
fn a_committed_file_without_print_options_gains_it_where_the_row_has_it() {
    for file in [FOUR, "2026/box.skp"] {
        let source = option_sets(&corpus_bytes(file));
        assert_eq!(names(&source), WEB, "{file}");
        let m = model(file);
        for r in RELEASES {
            let got = option_sets(&write(&m, r).0);
            assert_eq!(got, at_release(&source, r), "{file} {r:?}");
        }
        let got = option_sets(&write(&m, Release::R2027).0);
        assert_eq!(names(&got), AT_27, "{file}");
        assert!(set(&got, PRINT).pairs.is_empty(), "{file}");
    }
}

// ------------------------------------------- order and pairs of a fixture

#[test]
fn set_order_and_every_pair_are_kept_at_the_own_row() {
    let file = fixture();
    let source = option_sets(&file);
    let m = Model::parse(&file).unwrap();
    for target in [
        own_row(&m),
        ArchiveTarget::ByContent,
        ArchiveTarget::Revision(Revision::R18),
        ArchiveTarget::Release(Release::R2027),
    ] {
        assert_eq!(option_sets(&to(&m, target).0), source, "{target:?}");
    }
    let clone = m.clone();
    assert_eq!(option_sets(&to(&clone, own_row(&m)).0), source, "clone");
}

/// `NamedOptions` is in every row, so its `Print.*` pairs are too. A row
/// without `PrintOptions` holds other names than the source, so its own
/// order is written.
#[test]
fn a_row_without_print_options_keeps_the_pairs_in_its_own_order() {
    let file = fixture();
    let source = option_sets(&file);
    let m = Model::parse(&file).unwrap();
    for r in RELEASES {
        let got = option_sets(&write(&m, r).0);
        assert_eq!(got, at_release(&source, r), "{r:?}");
    }
    let want = at_release(&source, Release::R2026);
    assert_eq!(names(&want), WEB);
    assert_eq!(set(&want, NAMED).pairs, print_pairs());
    let web = written_at_24_web(&m);
    assert_eq!(option_sets(&web), want, "24.0.0 web");
}

/// The bytes of `m` written as the desktop build `label`.
fn written_at(m: &Model, label: &str) -> Vec<u8> {
    Build::rows()
        .iter()
        .find_map(|&b| {
            let (bytes, _) = m.to_archive_with(ArchiveTarget::Build(b), env()).ok()?;
            let back = Model::parse(&bytes).ok()?;
            let web = back.save_history().last()?.app == "SketchUp Web";
            (!web && back.version == label).then_some(bytes)
        })
        .unwrap_or_else(|| panic!("a desktop row {label}"))
}

/// A desktop row that writes four sets drops `PrintOptions` too.
#[test]
fn a_thin_desktop_row_writes_its_four_sets() {
    let file = fixture();
    let source = option_sets(&file);
    let m = Model::parse(&file).unwrap();
    let got = option_sets(&written_at(&m, "{22.0.315}"));
    assert_eq!(got, expected(&source, &THIN));
}

/// `box.skp` with its four sets in an order no row writes and `Print.*`
/// pairs in `NamedOptions`.
fn four_set_fixture() -> Vec<u8> {
    let file = with_sets("2026/box.skp", |old| {
        let mut new: Vec<Record> = FOUR_SHUFFLED.iter().map(|n| named(&old, n)).collect();
        add_pairs(&mut new[2], &print_pairs());
        new
    });
    assert_eq!(names(&option_sets(&file)), FOUR_SHUFFLED);
    file
}

const FOUR_SHUFFLED: [&str; 4] = [UNITS, SLIDESHOW, NAMED, PAGE];

/// Four sets keep their order at a row of the same four on the source's line,
/// here the web. They take the order of a row that writes five, and of a
/// desktop row that writes the same four.
#[test]
fn four_sets_keep_their_order_only_at_a_row_of_four() {
    let file = four_set_fixture();
    let source = option_sets(&file);
    let m = Model::parse(&file).unwrap();
    for r in RELEASES {
        let got = option_sets(&write(&m, r).0);
        assert_eq!(got, at_release(&source, r), "{r:?}");
    }
    assert_eq!(option_sets(&write(&m, Release::R2026).0), source);
    assert_eq!(option_sets(&written_at_24_web(&m)), source);
    assert_eq!(
        option_sets(&written_at(&m, "{22.0.315}")),
        in_order(&source, &THIN)
    );
}

/// A set the row writes and the source lacks is added with the default
/// contents, at another row than the source's own, which keeps the sets as
/// read; the others are the source's. No observed save lacks one.
#[test]
fn a_missing_common_set_is_added() {
    let whole = option_sets(&corpus_bytes("2026/box.skp"));
    let file = with_sets("2026/box.skp", |old| {
        old.into_iter()
            .filter(|s| only(s, 0x61AB, "set").text() != SLIDESHOW)
            .collect()
    });
    let source = option_sets(&file);
    assert_eq!(source.len(), 3);
    let m = Model::parse(&file).unwrap();
    let keys = |s: &Set| s.pairs.iter().map(|p| p.0.clone()).collect::<Vec<_>>();
    for r in RELEASES {
        let got = option_sets(&write(&m, r).0);
        if r == Release::R2026 {
            assert_eq!(got, source, "its own row");
            continue;
        }
        assert_eq!(names(&got), row_order(r), "{r:?}");
        let added = set(&got, SLIDESHOW);
        assert_eq!(keys(added), keys(set(&whole, SLIDESHOW)), "{r:?}");
        for kept in &source {
            assert_eq!(set(&got, &kept.name), kept, "{r:?}");
        }
    }
}

/// Dropping a `PrintOptions` that holds pairs is noted; dropping an empty
/// one is not. No observed save holds a pair there.
#[test]
fn only_a_non_empty_print_options_is_noted_when_dropped() {
    let pair = ("Copies".to_string(), INT, 2i32.to_le_bytes().to_vec());
    let file = with_sets(BASE, |mut old| {
        let at = old
            .iter()
            .position(|s| only(s, 0x61AB, "set").text() == PRINT)
            .expect("PrintOptions");
        add_pairs(&mut old[at], std::slice::from_ref(&pair));
        old
    });
    let source = option_sets(&file);
    let m = Model::parse(&file).unwrap();
    let (bytes, notes) = write(&m, Release::R2027);
    assert_eq!(option_sets(&bytes), source, "kept at a row with the set");
    assert_eq!(notes, write(&model(BASE), Release::R2027).1);

    let (bytes, notes) = write(&m, Release::R2026);
    assert_eq!(option_sets(&bytes), at_release(&source, Release::R2026));
    let plain = write(&model(BASE), Release::R2026).1;
    assert!(notes.len() > plain.len(), "a note: {notes:?}");

    for file in [CLIP, BASE] {
        let without = with_sets(file, |old| {
            old.into_iter()
                .filter(|s| only(s, 0x61AB, "set").text() != PRINT)
                .collect()
        });
        let without = Model::parse(&without).unwrap();
        assert_eq!(
            write(&model(file), Release::R2026).1,
            write(&without, Release::R2026).1,
            "{file}: no note for an empty set"
        );
    }
}

/// The sets are dropped by no edit outside the attributes, units and
/// animation.
#[test]
fn an_unrelated_edit_keeps_the_sets() {
    let file = fixture();
    let mut m = Model::parse(&file).unwrap();
    m.layers[0].visible = !m.layers[0].visible;
    m.camera.as_mut().unwrap().fov_deg += 1.0;
    let got = option_sets(&write(&m, Release::R2027).0);
    assert_eq!(got, option_sets(&file));
}

/// Passes before the change: the rewrite conforms to its row.
#[test]
fn rewrites_of_the_fixture_conform() {
    let file = fixture();
    let m = Model::parse(&file).unwrap();
    for r in RELEASES {
        let (bytes, _) = write(&m, r);
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(back.diagnostics, vec![], "{r:?}");
        let row = conformance::row_of(&back).expect("a row");
        let v = conformance::violations(&bytes, row, conformance::Mode::Written { input: &m });
        assert!(v.is_empty(), "{r:?}: {v:#?}");
    }
}

/// The fingerprint of the sets is the list, the units and the animation: a
/// rebuild of an unedited model finds them as read and replays every set,
/// pairs of types the list does not hold among them.
#[test]
fn an_unedited_rebuild_replays_the_carried_sets() {
    let file = fixture();
    let m = Model::parse(&file).unwrap();
    let got = option_sets(&write(&m, Release::R2027).0);
    assert_eq!(got, option_sets(&file));
    let again = Model::parse(&write(&m, Release::R2027).0).unwrap();
    assert_eq!(again.attributes, m.attributes);
    assert_eq!(option_sets(&write(&again, Release::R2027).0), got);
}

// ------------------------------------------------------------------ edits

/// After `edit` the sets are those of a model that carries none, with one
/// note: the fixture's pairs that no typed field gives are not written.
/// Before it they are the source's.
fn an_edit_drops_the_sets(edit: impl Fn(&mut Model)) {
    let file = fixture();
    let read = Model::parse(&file).unwrap();
    let kept = option_sets(&write(&read, Release::R2027).0);
    assert_eq!(kept, option_sets(&file), "unedited");

    let mut m = read.clone();
    edit(&mut m);
    // The same edit on the file the fixture was made from, which has
    // nothing in its sets but what the typed fields say.
    let mut plain = model(BASE);
    edit(&mut plain);
    for r in RELEASES {
        let (bytes, notes) = write(&m, r);
        let sets = option_sets(&bytes);
        assert_eq!(names(&sets), row_order(r), "{r:?}");
        assert!(set(&sets, NAMED).pairs.is_empty(), "{r:?}");
        assert!(set(&sets, PAGE).pairs.iter().all(|p| p.0 != "Caption"));
        let lost = skpwright::NoteKind::CarriedValueReplaced(skpwright::CarriedFamily::OptionSet);
        let (about, others): (Vec<_>, Vec<_>) = notes.into_iter().partition(|n| n.kind() == lost);
        assert_eq!(about.len(), 1, "{r:?}: {about:?}");
        assert_eq!(others, write(&plain, r).1, "{r:?}: no other note");
    }
}

#[test]
fn editing_the_units_writes_the_default_sets() {
    an_edit_drops_the_sets(|m| m.units.length_precision += 1);
    let mut m = Model::parse(&fixture()).unwrap();
    m.units.length_precision = 6;
    let sets = option_sets(&write(&m, Release::R2027).0);
    let precision = set(&sets, UNITS)
        .pairs
        .iter()
        .find(|p| p.0 == "LengthPrecision")
        .expect("the key");
    assert_eq!(precision.2, 6i32.to_le_bytes(), "the edit is written");
}

#[test]
fn editing_the_animation_writes_the_default_sets() {
    an_edit_drops_the_sets(|m| m.animation.delay_s += 1.0);
    an_edit_drops_the_sets(|m| m.animation.transitions = !m.animation.transitions);
}

#[test]
fn editing_the_attributes_writes_the_default_sets() {
    an_edit_drops_the_sets(|m| {
        m.attributes.push(Attribute {
            key: "added".to_string(),
            value: AttrValue::Int(1),
        })
    });
    an_edit_drops_the_sets(|m| {
        m.attributes.pop();
    });
}

// --------------------------------------------------------- nothing carried

/// Passes before the change.
#[test]
fn a_model_built_in_code_takes_the_default_sets() {
    for r in RELEASES {
        let sets = option_sets(&write(&Model::default(), r).0);
        assert_eq!(names(&sets), row_order(r), "{r:?}");
        assert!(set(&sets, NAMED).pairs.is_empty(), "{r:?}");
    }
}

/// Passes before the change: the stream container holds no option sets, so
/// none comes back from it.
#[test]
fn a_stream_write_carries_nothing() {
    let m = Model::parse(&fixture()).unwrap();
    let stream = StreamDocument::from_model(&m, Release::R2017)
        .unwrap()
        .write();
    let back = Model::parse(&stream).unwrap();
    for r in RELEASES {
        let sets = option_sets(&write(&back, r).0);
        assert_eq!(names(&sets), row_order(r), "{r:?}");
        assert!(set(&sets, NAMED).pairs.is_empty(), "{r:?}");
        assert!(set(&sets, PAGE).pairs.iter().all(|p| p.0 != "Caption"));
    }
}

// ----------------------------------------------- the line of the source

/// Whether the file's last history entry is by the web app.
fn is_web(bytes: &[u8]) -> bool {
    let m = Model::parse(bytes).unwrap();
    m.save_history().last().expect("a history").app == "SketchUp Web"
}

/// `bytes` with its option sets in the order `order`.
fn reordered(bytes: &[u8], order: &[&str]) -> Vec<u8> {
    let mut d = Document::open(bytes).unwrap();
    let mut tree = d.tree().unwrap();
    let list = child_mut(child_mut(child_mut(&mut tree, 0x0200), 0x61A8), 0x61A9);
    let old = kids(list).to_vec();
    assert_eq!(old.len(), order.len());
    *list = Record::kids(0x61A9, order.iter().map(|n| named(&old, n)).collect());
    d.set_tree(&tree);
    d.write().unwrap()
}

/// A desktop file of four sets in an order no row writes.
fn desktop_four_set_fixture() -> Vec<u8> {
    let web = Model::parse(&four_set_fixture()).unwrap();
    let file = reordered(&written_at(&web, "{22.0.315}"), &FOUR_SHUFFLED);
    assert!(!is_web(&file));
    assert_eq!(names(&option_sets(&file)), FOUR_SHUFFLED);
    file
}

/// `source` with each set in the place `order` gives it.
fn in_order(source: &[Set], order: &[&str]) -> Vec<Set> {
    order.iter().map(|n| set(source, n).clone()).collect()
}

#[test]
fn a_web_order_is_not_written_at_a_desktop_row_of_the_same_sets() {
    let file = four_set_fixture();
    assert!(is_web(&file));
    let source = option_sets(&file);
    let m = Model::parse(&file).unwrap();
    for label in ["{22.0.315}", "{23.0.366}", "{24.0.595}"] {
        let got = option_sets(&written_at(&m, label));
        assert_eq!(got, in_order(&source, &THIN), "{label}");
    }
}

#[test]
fn a_desktop_order_is_not_written_at_a_web_row_of_the_same_sets() {
    let file = desktop_four_set_fixture();
    let source = option_sets(&file);
    let m = Model::parse(&file).unwrap();
    let want = in_order(&source, &WEB);
    assert_eq!(
        option_sets(&write(&m, Release::R2026).0),
        want,
        "26.2.0 web"
    );
    assert_eq!(option_sets(&written_at_24_web(&m)), want, "24.0.0 web");
}

/// The sets of a file in an order few saves of its build use stay in it
/// when it is written again at its own row, or at another of its line.
#[test]
fn a_minority_order_stays_at_rows_of_its_own_line() {
    let file = desktop_four_set_fixture();
    let source = option_sets(&file);
    let m = Model::parse(&file).unwrap();
    assert_eq!(option_sets(&to(&m, own_row(&m)).0), source, "own row");
    assert_eq!(option_sets(&written_at(&m, "{23.0.366}")), source);

    let web = four_set_fixture();
    let source = option_sets(&web);
    let m = Model::parse(&web).unwrap();
    assert_eq!(option_sets(&to(&m, own_row(&m)).0), source, "own web row");
}

/// `file` read, with `app` as the application of its last history entry.
fn saved_by(file: &[u8], app: &str) -> Model {
    let mut m = Model::parse(file).unwrap();
    m.save_history.last_mut().expect("a history").app = app.to_string();
    m
}

/// The line of a source is what the model's save history says when it is
/// written, the test `Build::of_model` makes: the row a model names as its
/// own and the order kept there cannot disagree. A history edited from the
/// web app to a desktop one, or back, takes the order with it.
#[test]
fn an_edited_history_decides_the_line_of_the_order() {
    let file = four_set_fixture();
    let source = option_sets(&file);
    let m = saved_by(&file, "SketchUp Client (Windows) 22.0.315");
    assert_eq!(
        option_sets(&written_at(&m, "{22.0.315}")),
        source,
        "web file, desktop history, desktop row"
    );
    assert_eq!(
        option_sets(&write(&m, Release::R2026).0),
        in_order(&source, &WEB),
        "web file, desktop history, web row"
    );

    let file = desktop_four_set_fixture();
    let source = option_sets(&file);
    let m = saved_by(&file, "SketchUp Web");
    assert_eq!(
        option_sets(&write(&m, Release::R2026).0),
        source,
        "desktop file, web history, web row"
    );
    assert_eq!(
        option_sets(&written_at(&m, "{22.0.315}")),
        in_order(&source, &THIN),
        "desktop file, web history, desktop row"
    );
}

// ------------------------------------------------------ engineering units

/// Give the set `name` the int `value` under `key`, which it holds.
fn set_int(sets: &mut [Record], name: &str, key: &str, value: i32) {
    let at = sets
        .iter()
        .position(|s| only(s, 0x61AB, "set").text() == name)
        .expect(name);
    let list = child_mut(&mut sets[at], 0x61AC);
    let mut pairs = kids(list).to_vec();
    let k = pairs
        .iter()
        .position(|r| r.tag == 0x61AD && r.text() == key)
        .expect(key);
    pairs[k + 1] = value_record(INT, &value.to_le_bytes());
    *list = Record::kids(0x61AC, pairs);
}

/// No observed 2026-container file holds the engineering length format; one
/// that did is written in decimal feet, in the carried set as in
/// `meta.dat`.
#[test]
fn carried_engineering_units_are_written_as_decimal_feet() {
    let file = with_sets("2026/box.skp", |mut sets| {
        set_int(&mut sets, UNITS, "LengthFormat", 2);
        set_int(&mut sets, UNITS, "LengthUnit", 2);
        add_pairs(
            sets.iter_mut()
                .find(|s| only(s, 0x61AB, "set").text() == PAGE)
                .expect(PAGE),
            &[page_text()],
        );
        sets
    });
    let m = Model::parse(&file).unwrap();
    assert_eq!((m.units.length_format, m.units.length_unit), (2, 2));
    for r in RELEASES {
        let (bytes, _) = write(&m, r);
        let sets = option_sets(&bytes);
        let int = |key: &str| {
            let p = set(&sets, UNITS).pairs.iter().find(|p| p.0 == key);
            i32::from_le_bytes(p.expect(key).2[..].try_into().unwrap())
        };
        assert_eq!((int("LengthFormat"), int("LengthUnit")), (0, 1), "{r:?}");
        assert_eq!(meta_field(&bytes, 0x6D), b"Feet", "{r:?}");
        assert!(
            set(&sets, PAGE).pairs.contains(&page_text()),
            "{r:?}: the sets are the carried ones"
        );
        let back = Model::parse(&bytes).unwrap();
        assert_eq!((back.units.length_format, back.units.length_unit), (0, 1));
    }
}

/// The kind of the note about a `PrintOptions` set a row does not write.
#[test]
fn note_kind_of_a_dropped_option_set() {
    let pair = ("Copies".to_string(), INT, 2i32.to_le_bytes().to_vec());
    let file = with_sets(BASE, |mut old| {
        let at = old
            .iter()
            .position(|s| only(s, 0x61AB, "set").text() == PRINT)
            .expect("PrintOptions");
        add_pairs(&mut old[at], std::slice::from_ref(&pair));
        old
    });
    let options = skpwright::WriteOptions::new()
        .release(Release::R2026)
        .env(env());
    let notes = Model::parse(&file)
        .unwrap()
        .to_bytes(&options)
        .unwrap()
        .notes;
    let found: Vec<_> = notes
        .iter()
        .filter(|n| n.message().contains("this row does not write that set"))
        .map(|n| (n.kind(), n.count(), n.subject()))
        .collect();
    let kind = skpwright::NoteKind::CarriedValueReplaced(skpwright::CarriedFamily::OptionSet);
    assert_eq!(found, [(kind, None, None)], "{notes:?}");
}
