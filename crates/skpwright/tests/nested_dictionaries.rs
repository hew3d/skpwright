//! Dictionaries that hold dictionaries: nested `CAttributeNamed` in a stream
//! file (§10.5), and in a 2021+ file record `0x36b3` with its `0x36b0`,
//! `0x05dc > 0x05dd > 0x36b1 > 0x36b2 > 0x36b3 > 0x36b0 > …` (§16.8), or
//! nested XML in a material's document. They are `Dictionary::children`, read
//! and written at every level, up to 16 below the owner's own.
//!
//! `2017/attr-nested.skp` and `2027/attr-nested.skp` (its web-app
//! conversion) hold them on the model, a face and a material. Deeper and
//! more varied trees are added to `2026/box.skp` through `Document`.
//!
//! With `SKPWRIGHT_SAVES21_DIR` naming the collection of third-party files,
//! the confirmed saves that hold some are checked too; they are found by
//! size and hash. With `SKPWRIGHT_EXTERNAL_MODELS`, the stream files there
//! are converted and back. Unset, those tests pass without running.
//! `SKPWRIGHT_NESTED_OUT` names a file that
//! [`an_edited_top_level_entry_keeps_every_child`] writes its output to.

mod common;
mod written;

use std::path::{Path, PathBuf};

use std::collections::BTreeMap;

use common::{corpus_bytes, model, sha256};
use skpwright::unstable::raw::{Attributes, RawModel as Model};
use skpwright::unstable::{ArchiveTarget, Build, Record, StreamDocument};
use skpwright::Note;
use skpwright::{Diagnostic, Dictionary, Owner, Release, Value};
use written::*;

const BOX: &str = "2026/box.skp";

const RELEASES: [Release; 7] = [
    Release::R2021,
    Release::R2022,
    Release::R2023,
    Release::R2024,
    Release::R2025,
    Release::R2026,
    Release::R2027,
];

/// The dictionaries of the fixture that hold others: (owner, name).
const HOLDERS: [(Owner, &str); 5] = [
    (Owner::Model, "nest_model"),
    (Owner::Model, "nest_model_2"),
    (Owner::Definition(0), "nest_definition"),
    (Owner::Layer(0), "nest_layer"),
    (Owner::Face(0, 0), "nest_face"),
];

// ---------------------------------------------------------------- records

fn typed(value: Record) -> Record {
    Record::kids(0x38A4, vec![value])
}

/// A dictionary record holding `nested` in its `0x36b0`.
fn record(name: &str, pairs: Vec<(&str, Record)>, nested: Record) -> Record {
    let mut kv = Vec::new();
    for (key, value) in pairs {
        kv.push(Record::string(0x36B6, key));
        kv.push(value);
    }
    Record::kids(
        0x36B3,
        vec![
            nested,
            Record::string(0x36B4, name),
            Record::kids(0x36B5, kv),
            Record::u32(0x36B7, 0),
        ],
    )
}

/// A `0x36b0` holding `dictionaries`: an entity base without an id.
fn block(dictionaries: Vec<Record>) -> Record {
    let set = Record::kids(0x36B2, dictionaries);
    let attrs = Record::kids(0x05DD, vec![Record::kids(0x36B1, vec![set])]);
    Record::kids(0x36B0, vec![Record::kids(0x05DC, vec![attrs])])
}

/// Three levels below the holder, with each value kind seen there. `mark`
/// keeps the blocks of the holders apart.
fn nested(mark: &str) -> Record {
    let numbers = [3i32, 8]
        .iter()
        .map(|i| typed(Record::leaf(0x38A7, i.to_le_bytes().to_vec())))
        .collect();
    let point: Vec<u8> = [1.0f64, 2.0, 3.0]
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .collect();
    let grandchild = record(
        "grandchild",
        vec![("Position", typed(Record::leaf(0x38B4, point)))],
        Record::empty(0x36B0),
    );
    let child = record(
        "child",
        vec![
            ("mark", typed(Record::string(0x38AD, mark))),
            ("is_hidden", typed(Record::u8(0x38AA, 1))),
            ("Sharpness", typed(Record::f64(0x38A9, 0.25))),
            ("Vertices", typed(Record::kids(0x38AE, numbers))),
        ],
        block(vec![grandchild]),
    );
    let sibling = record("sibling", vec![], Record::empty(0x36B0));
    block(vec![child, sibling])
}

/// Give each holder's record its nested block.
fn fill(r: &mut Record, seen: &mut Vec<String>) {
    let name = (r.tag == 0x36B3)
        .then(|| r.get(0x36B4).map(Record::text))
        .flatten();
    let Some(kids) = r.children_mut() else {
        return;
    };
    match name.filter(|n| HOLDERS.iter().any(|h| h.1 == n)) {
        Some(n) => {
            let at = kids.iter().position(|k| k.tag == 0x36B0).expect("0x36b0");
            kids[at] = nested(&n);
            seen.push(n);
        }
        None => kids.iter_mut().for_each(|k| fill(k, seen)),
    }
}

/// `box.skp` with the holders' dictionaries, and nothing nested in them.
fn flat_fixture() -> Vec<u8> {
    let mut m = model(BOX);
    for (owner, name) in HOLDERS {
        let mut dictionary = Dictionary::new(name);
        dictionary.entries = vec![("k".to_string(), Value::Text(name.to_string()))];
        match m.dictionaries.iter_mut().find(|a| a.owner == owner) {
            Some(a) => a.dictionaries.push(dictionary),
            None => m.dictionaries.push(Attributes {
                owner,
                dictionaries: vec![dictionary],
            }),
        }
    }
    write(&m, Release::R2027).0
}

fn fixture() -> Vec<u8> {
    let mut d = doc(&flat_fixture());
    let mut tree = d.tree().expect("model.dat");
    let mut seen = Vec::new();
    fill(&mut tree, &mut seen);
    assert_eq!(seen.len(), HOLDERS.len(), "{seen:?}");
    d.set_tree(&tree);
    d.write().unwrap()
}

/// (name, `0x36b0` bytes) of every dictionary record, those inside a block
/// left out.
fn holders(r: &Record, out: &mut Vec<(String, Vec<u8>)>) {
    for k in kids(r) {
        if k.tag == 0x36B3 {
            let name = k.get(0x36B4).map(Record::text).unwrap_or_default();
            let held = k.get(0x36B0).map(Record::to_bytes).unwrap_or_default();
            out.push((name, held));
        } else {
            holders(k, out);
        }
    }
}

/// The bytes of an empty `0x36b0`.
const EMPTY: usize = 6;

/// The blocks that hold something, by dictionary name, sorted.
fn blocks(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut all = Vec::new();
    holders(&root(bytes), &mut all);
    all.retain(|b| b.1.len() > EMPTY);
    all.sort();
    all
}

fn names(blocks: &[(String, Vec<u8>)]) -> Vec<&str> {
    blocks.iter().map(|b| b.0.as_str()).collect()
}

/// The row the model's file was written at; 2027's public row where the
/// table has none for its build.
fn own_row(m: &Model) -> ArchiveTarget {
    Build::of_model(m).map_or(ArchiveTarget::Release(Release::R2027), ArchiveTarget::Build)
}

fn to(m: &Model, target: ArchiveTarget) -> Vec<u8> {
    m.to_archive_with(target, env())
        .unwrap_or_else(|e| panic!("{target:?}: {e}"))
        .0
}

fn dictionary<'a>(m: &'a mut Model, owner: Owner, name: &str) -> &'a mut Dictionary {
    m.dictionaries
        .iter_mut()
        .filter(|a| a.owner == owner)
        .flat_map(|a| &mut a.dictionaries)
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no dictionary {name}"))
}

// ---------------------------------------------------------------- tests

#[test]
fn the_fixture_holds_a_block_on_every_holder() {
    let got = blocks(&fixture());
    let mut want: Vec<(String, Vec<u8>)> = HOLDERS
        .iter()
        .map(|h| (h.1.to_string(), nested(h.1).to_bytes()))
        .collect();
    want.sort();
    assert_eq!(got, want);
}

// ---------------------------------------------------------------- trees

fn dict(name: &str, entries: Vec<(&str, Value)>, children: Vec<Dictionary>) -> Dictionary {
    let mut d = Dictionary::new(name);
    d.entries = entries
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    d.children = children;
    d
}

/// The children [`nested`] gives a holder.
fn fixture_children(mark: &str) -> Vec<Dictionary> {
    let grandchild = dict(
        "grandchild",
        vec![("Position", Value::Vector([1.0, 2.0, 3.0]))],
        vec![],
    );
    let child = dict(
        "child",
        vec![
            ("mark", Value::Text(mark.to_string())),
            ("is_hidden", Value::Bool(true)),
            ("Sharpness", Value::Double(0.25)),
            ("Vertices", Value::Array(vec![Value::Int(3), Value::Int(8)])),
        ],
        vec![grandchild],
    );
    vec![child, dict("sibling", vec![], vec![])]
}

/// `outer` of the model in the corpus pair.
fn model_outer() -> Dictionary {
    let leaf = dict("leaf", vec![("c", Value::Text("x".to_string()))], vec![]);
    let inner = dict("inner", vec![("b", Value::Double(2.5))], vec![leaf]);
    dict("outer", vec![("a", Value::Int(1))], vec![inner])
}

/// `outer` of the face and of the material in the corpus pair.
fn short_outer() -> Dictionary {
    let inner = dict("inner", vec![("b", Value::Double(2.5))], vec![]);
    dict("outer", vec![("a", Value::Int(1))], vec![inner])
}

const FACE: Owner = Owner::Face(1, 1);
const MATERIAL: Owner = Owner::Material(1);
const STREAM: &str = "2017/attr-nested.skp";
const TWIN: &str = "2027/attr-nested.skp";

/// Every dictionary `name` with its owner, ordered by owner.
fn trees(m: &Model, name: &str) -> Vec<(Owner, Dictionary)> {
    let mut out: Vec<(Owner, Dictionary)> = m
        .dictionaries
        .iter()
        .flat_map(|a| a.dictionaries.iter().map(move |d| (a.owner, d)))
        .filter(|(_, d)| d.name == name)
        .map(|(o, d)| (o, d.clone()))
        .collect();
    out.sort_by_key(|(o, _)| format!("{o:?}"));
    out
}

fn ordered(mut v: Vec<(Owner, Dictionary)>) -> Vec<(Owner, Dictionary)> {
    v.sort_by_key(|(o, _)| format!("{o:?}"));
    v
}

fn corpus_trees() -> Vec<(Owner, Dictionary)> {
    ordered(vec![
        (Owner::Model, model_outer()),
        (FACE, short_outer()),
        (MATERIAL, short_outer()),
    ])
}

fn parse(bytes: &[u8]) -> Model {
    Model::parse(bytes).unwrap()
}

/// The bytes and notes of `m` as a stream file of `release`.
fn stream(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let doc = StreamDocument::from_model_with(m, release, env())
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (doc.write(), doc.notes().to_vec())
}

/// The entries of every dictionary of `m` at any depth, each with its
/// owner and the names above it, and with how often it stands.
fn all_entries(m: &Model) -> BTreeMap<String, usize> {
    entries_by(m, |owner| format!("{owner:?}"))
}

/// [`all_entries`] with the kind of each owner and not its indices, for
/// files whose entities a write puts in another order.
fn entries_by_kind(m: &Model) -> BTreeMap<String, usize> {
    entries_by(m, |owner| {
        let owner = format!("{owner:?}");
        owner.split('(').next().unwrap().to_string()
    })
}

fn entries_by(m: &Model, key: impl Fn(Owner) -> String) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    let mut open: Vec<(String, &Dictionary)> = m
        .dictionaries
        .iter()
        .flat_map(|a| a.dictionaries.iter().map(|d| (key(a.owner), d)))
        .collect();
    while let Some((above, d)) = open.pop() {
        let path = format!("{above} > {}", d.name);
        // The dictionary itself, so one without entries counts too.
        *out.entry(path.clone()).or_insert(0) += 1;
        for entry in &d.entries {
            *out.entry(format!("{path} {entry:?}")).or_insert(0) += 1;
        }
        open.extend(d.children.iter().map(|c| (path.clone(), c)));
    }
    out
}

/// `out` has every dictionary and entry of `source`, as often, those of the
/// dictionaries named in `skip` left out.
fn has_the_dictionaries(source: &Model, out: &Model, what: &str, skip: &[&str]) {
    let got = all_entries(out);
    for (entry, n) in all_entries(source) {
        if skip.iter().any(|s| entry.contains(&format!("> {s}"))) {
            continue;
        }
        assert!(
            got.get(&entry).is_some_and(|&g| g >= n),
            "{what}: {n}x {entry}, found {:?}",
            got.get(&entry)
        );
    }
}

// ---------------------------------------------------------------- reading

#[test]
fn stream_read_lists_children() {
    assert_eq!(trees(&model(STREAM), "outer"), corpus_trees());
}

#[test]
fn archive_read_lists_children() {
    assert_eq!(trees(&model(TWIN), "outer"), corpus_trees());
}

#[test]
fn nested_dictionaries_are_listed() {
    let with = parse(&fixture());
    for (owner, name) in HOLDERS {
        let found = trees(&with, name);
        assert_eq!(found.len(), 1, "{name}");
        assert_eq!(found[0].0, owner, "{name}");
        assert_eq!(found[0].1.children, fixture_children(name), "{name}");
    }
}

/// A child is no dictionary of its owner's list.
#[test]
fn a_child_is_not_listed_beside_its_parent() {
    for m in [model(STREAM), model(TWIN), parse(&fixture())] {
        for name in ["inner", "leaf", "child", "grandchild", "sibling"] {
            assert!(trees(&m, name).is_empty(), "{name}");
        }
    }
}

// ---------------------------------------------------------------- rebuilds

#[test]
fn a_rebuild_of_each_corpus_file_keeps_every_level_and_entry() {
    // The stream file: in its own container, and after 2027 and back.
    let source = model(STREAM);
    let old = parse(&stream(&source, Release::R2017).0);
    assert_eq!(trees(&old, "outer"), corpus_trees(), "{STREAM}, stream");
    has_the_dictionaries(&source, &old, "stream", &[]);
    let archive = parse(&to(&source, ArchiveTarget::ByContent));
    assert_eq!(
        trees(&archive, "outer"),
        corpus_trees(),
        "{STREAM}, archive"
    );
    has_the_dictionaries(&source, &archive, "archive", &[]);
    let back = parse(&stream(&archive, Release::R2017).0);
    assert_eq!(trees(&back, "outer"), corpus_trees(), "{STREAM}, back");
    has_the_dictionaries(&source, &back, "archive and back", &[]);

    // The 2027 twin: in its own container, and after 2017 and back.
    let source = model(TWIN);
    let archive = parse(&to(&source, own_row(&source)));
    assert_eq!(trees(&archive, "outer"), corpus_trees(), "{TWIN}, archive");
    has_the_dictionaries(&source, &archive, "archive", &[]);
    let old = parse(&stream(&source, Release::R2017).0);
    assert_eq!(trees(&old, "outer"), corpus_trees(), "{TWIN}, stream");
    has_the_dictionaries(&source, &old, "stream", &[]);
    let back = parse(&write(&old, Release::R2027).0);
    assert_eq!(trees(&back, "outer"), corpus_trees(), "{TWIN}, back");
    has_the_dictionaries(&source, &back, "stream and back", &[]);
}

/// The flat list of a 2021+ file holds no dictionary entry, so it does not
/// depend on what the dictionaries hold.
#[test]
fn an_unrelated_nesting_dictionary_does_not_change_the_flat_list() {
    fn flatten(m: &mut Model) {
        for d in m.dictionaries.iter_mut().flat_map(|a| &mut a.dictionaries) {
            d.children.clear();
        }
    }
    let mut m = model(TWIN);
    flatten(&mut m);
    let flat = parse(&write(&m, Release::R2027).0);
    // Text only, so the added dictionaries bring no entry of their own.
    let text = |k| vec![(k, Value::Text("t".to_string()))];
    m.dictionaries.push(Attributes {
        owner: Owner::Layer(0),
        dictionaries: vec![dict(
            "unrelated",
            text("k"),
            vec![dict("below", text("j"), vec![])],
        )],
    });
    let nested = parse(&write(&m, Release::R2027).0);
    assert_eq!(trees(&nested, "unrelated").len(), 1);
    assert_eq!(trees(&nested, "unrelated")[0].1.children.len(), 1);
    assert_eq!(trees(&flat, "outer"), trees(&nested, "outer"));
    assert_eq!(nested.attributes, flat.attributes);
}

/// One release of each attribute layout: with the tail after the entries
/// (from 7) and without it.
#[test]
fn each_attribute_layout_keeps_every_level() {
    let source = model(STREAM);
    for release in [Release::R6, Release::R2013, Release::R2020] {
        // Release 6 holds no ModelProperties.
        let skip: &[&str] = if release == Release::R6 {
            &["ModelProperties"]
        } else {
            &[]
        };
        let back = parse(&stream(&source, release).0);
        assert_eq!(trees(&back, "outer"), corpus_trees(), "{release:?}");
        has_the_dictionaries(&source, &back, &format!("{release:?}"), skip);
    }
}

#[test]
fn stream_to_archive_and_back_keeps_every_level() {
    let source = model(STREAM);
    let archive = parse(&write(&source, Release::R2027).0);
    assert_eq!(trees(&archive, "outer"), corpus_trees(), "2027");
    let back = parse(&stream(&archive, Release::R2017).0);
    assert_eq!(trees(&back, "outer"), corpus_trees(), "2017 again");
    has_the_dictionaries(&source, &back, "2017 again", &[]);
}

#[test]
fn archive_to_stream_and_back_keeps_every_level() {
    let source = model(TWIN);
    let old = parse(&stream(&source, Release::R2017).0);
    assert_eq!(trees(&old, "outer"), corpus_trees(), "2017");
    let back = parse(&write(&old, Release::R2027).0);
    assert_eq!(trees(&back, "outer"), corpus_trees(), "2027 again");
    has_the_dictionaries(&source, &back, "2027 again", &[]);
}

#[test]
fn a_rewrite_keeps_every_block_byte_for_byte() {
    let file = fixture();
    let want = blocks(&file);
    let m = Model::parse(&file).unwrap();
    let mut targets = vec![own_row(&m), ArchiveTarget::ByContent];
    targets.extend(RELEASES.iter().map(|&r| ArchiveTarget::Release(r)));
    for target in targets {
        let out = to(&m, target);
        assert_eq!(blocks(&out), want, "{target:?}");
        let again = Model::parse(&out).unwrap();
        assert_eq!(
            blocks(&to(&again, own_row(&again))),
            want,
            "{target:?}, twice"
        );
    }
}

/// An edit of an owning dictionary's own entries or name generates its
/// block from the children, which are the stored ones.
#[test]
fn an_edit_to_an_owning_dictionary_keeps_its_block() {
    type Edit = fn(&mut Dictionary);
    let edits: [(&str, Edit); 3] = [
        ("a value", |d| d.entries[0].1 = Value::Int(1)),
        ("an added entry", |d| {
            d.entries.push(("more".to_string(), Value::Bool(true)))
        }),
        ("its name", |d| d.name.push('x')),
    ];
    let file = fixture();
    for (owner, name) in HOLDERS {
        for (what, edit) in edits {
            let mut m = Model::parse(&file).unwrap();
            edit(dictionary(&mut m, owner, name));
            let new_name = dictionary_names(&m, owner, name);
            let got = blocks(&to(&m, own_row(&m)));
            let mut want: Vec<(String, Vec<u8>)> = HOLDERS
                .iter()
                .map(|h| {
                    let as_written = if h.1 == name { &new_name[..] } else { h.1 };
                    (as_written.to_string(), nested(h.1).to_bytes())
                })
                .collect();
            want.sort();
            assert_eq!(got, want, "{name}: {what}");
        }
    }
}

/// The name of the dictionary of `owner` that is `name`, or `name` with
/// an `x`.
fn dictionary_names(m: &Model, owner: Owner, name: &str) -> String {
    m.dictionaries
        .iter()
        .filter(|a| a.owner == owner)
        .flat_map(|a| &a.dictionaries)
        .find(|d| d.name == name || d.name == format!("{name}x"))
        .expect("the dictionary")
        .name
        .clone()
}

#[test]
fn an_edited_top_level_entry_keeps_every_child() {
    let mut m = model(TWIN);
    for owner in [Owner::Model, FACE, MATERIAL] {
        dictionary(&mut m, owner, "outer").entries[0].1 = Value::Int(7);
    }
    let bytes = to(&m, own_row(&m));
    if let Some(path) = std::env::var_os("SKPWRIGHT_NESTED_OUT") {
        std::fs::write(&path, &bytes).unwrap();
    }
    let mut want = corpus_trees();
    for (_, d) in &mut want {
        d.entries[0].1 = Value::Int(7);
    }
    assert_eq!(trees(&parse(&bytes), "outer"), want);
}

#[test]
fn an_edited_child_is_written() {
    for archive in [true, false] {
        let mut m = model(TWIN);
        for owner in [Owner::Model, FACE, MATERIAL] {
            let outer = dictionary(&mut m, owner, "outer");
            assert_eq!(outer.children.len(), 1, "{owner:?}: inner");
            outer.children[0].entries[0].1 = Value::Double(3.5);
        }
        let bytes = if archive {
            to(&m, own_row(&m))
        } else {
            stream(&m, Release::R2017).0
        };
        let mut want = corpus_trees();
        for (_, d) in &mut want {
            d.children[0].entries[0].1 = Value::Double(3.5);
        }
        assert_eq!(trees(&parse(&bytes), "outer"), want, "archive: {archive}");
    }
}

#[test]
fn a_childs_flag_survives_a_write() {
    let mut m = model(TWIN);
    dictionary(&mut m, Owner::Model, "outer").children[0].flag = 1;
    let mut want = corpus_trees();
    for (_, d) in want.iter_mut().filter(|t| t.0 == Owner::Model) {
        d.children[0].flag = 1;
    }
    for (what, writer) in WRITERS {
        assert_eq!(trees(&parse(&writer(&m).0), "outer"), want, "{what}");
    }
}

/// Take the dictionary `name` from `from` and give it to `to`.
fn move_to(m: &mut Model, name: &str, from: Owner, to: Owner) {
    let mut moved = None;
    for a in m.dictionaries.iter_mut().filter(|a| a.owner == from) {
        if let Some(at) = a.dictionaries.iter().position(|d| d.name == name) {
            moved = Some(a.dictionaries.remove(at));
        }
    }
    let dictionary = moved.expect("the dictionary");
    match m.dictionaries.iter_mut().find(|a| a.owner == to) {
        Some(a) => a.dictionaries.push(dictionary),
        None => m.dictionaries.push(Attributes {
            owner: to,
            dictionaries: vec![dictionary],
        }),
    }
}

#[test]
fn a_moved_dictionary_keeps_its_children() {
    for file in [STREAM, TWIN] {
        let mut m = model(file);
        move_to(&mut m, "outer", Owner::Model, Owner::Layer(0));
        let want = ordered(vec![
            (Owner::Layer(0), model_outer()),
            (FACE, short_outer()),
            (MATERIAL, short_outer()),
        ]);
        let target = if file == TWIN {
            own_row(&m)
        } else {
            ArchiveTarget::ByContent
        };
        assert_eq!(trees(&parse(&to(&m, target)), "outer"), want, "{file}");
        let old = parse(&stream(&m, Release::R2017).0);
        assert_eq!(trees(&old, "outer"), want, "{file}: stream");
    }
}

/// After the removal of an earlier dictionary every other one keeps its
/// own block, at its new place.
#[test]
fn removing_an_earlier_dictionary_keeps_every_other_block() {
    let mut m = Model::parse(&fixture()).unwrap();
    let list = m
        .dictionaries
        .iter_mut()
        .find(|a| a.owner == Owner::Model)
        .expect("the model's");
    let at = list
        .dictionaries
        .iter()
        .position(|d| d.name == "nest_model")
        .unwrap();
    list.dictionaries.remove(at);
    let got = blocks(&to(&m, own_row(&m)));
    let mut want: Vec<(String, Vec<u8>)> = HOLDERS
        .iter()
        .filter(|h| h.1 != "nest_model")
        .map(|h| (h.1.to_string(), nested(h.1).to_bytes()))
        .collect();
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn renaming_the_owner_keeps_its_blocks() {
    let file = fixture();
    let mut m = Model::parse(&file).unwrap();
    m.layers[0].name.push('x');
    assert_eq!(blocks(&to(&m, own_row(&m))), blocks(&file));
}

#[test]
fn renaming_a_material_keeps_its_children() {
    let mut m = model(TWIN);
    match &mut m.materials[1] {
        skpwright::unstable::raw::Material::Solid { name, .. }
        | skpwright::unstable::raw::Material::Textured { name, .. } => name.push('x'),
    }
    assert_eq!(trees(&parse(&to(&m, own_row(&m))), "outer"), corpus_trees());
}

// ------------------------------------------- generated blocks, stored form

/// Add an entry to every dictionary whose name is one of `names`: the
/// carried block is no longer of the dictionary as read, and the write
/// generates it from the children. Returns how many were touched.
fn touch(m: &mut Model, names: &[&str]) -> usize {
    let mut n = 0;
    for d in m.dictionaries.iter_mut().flat_map(|a| &mut a.dictionaries) {
        if names.contains(&d.name.as_str()) {
            d.entries
                .push(("skpwright_probe".to_string(), Value::Int(1)));
            n += 1;
        }
    }
    n
}

/// `file` written at its own row with the block of every dictionary that
/// has one generated.
fn regenerated(file: &[u8]) -> Vec<u8> {
    let want = blocks(file);
    let mut m = parse(file);
    let held: Vec<&str> = names(&want);
    assert!(touch(&mut m, &held) >= want.len(), "every holder is listed");
    to(&m, own_row(&m))
}

/// The `0x36b0` payloads that hold something, sorted: equal before and
/// after a write that generates each of them.
fn generated_equals_stored(file: &[u8]) -> Result<(), String> {
    let want = blocks(file);
    let got = blocks(&regenerated(file));
    if got == want {
        return Ok(());
    }
    Err(format!(
        "{} blocks, {} of them equal to the {} stored",
        got.len(),
        got.iter().filter(|b| want.binary_search(b).is_ok()).count(),
        want.len()
    ))
}

#[test]
fn generated_blocks_equal_the_fixtures() {
    generated_equals_stored(&fixture()).unwrap();
}

#[test]
fn generated_blocks_equal_the_web_twin() {
    let file = corpus_bytes(TWIN);
    assert_eq!(names(&blocks(&file)), ["outer", "outer"]);
    generated_equals_stored(&file).unwrap();
}

/// A stream file carries no bytes: every block written from it is
/// generated, and is the one the web app wrote for the same tree.
#[test]
fn blocks_generated_from_a_stream_file_equal_the_web_twin() {
    let out = write(&model(STREAM), Release::R2027).0;
    assert_eq!(blocks(&out), blocks(&corpus_bytes(TWIN)));
}

// ------------------------------------------------------- unknown records

/// A record the model does not read survives in a block while the block
/// is written as read; a generated block loses it, with a note.
#[test]
fn a_generated_block_notes_the_unknown_records_it_loses() {
    // Added before the tree is serialized: once parsed, a block is a leaf
    // whose records `add_unknown` cannot reach.
    let plain = fixture();
    let odd = odd_fixture();
    assert_ne!(
        blocks(&odd),
        blocks(&plain),
        "the unknown record is in a block"
    );

    let m = parse(&odd);
    let (same, _) = write(&m, Release::R2027);
    assert_eq!(blocks(&same), blocks(&odd), "unedited");

    let notes = |file: &[u8]| {
        let mut m = parse(file);
        assert_eq!(touch(&mut m, &["nest_model"]), 1);
        write(&m, Release::R2027).1
    };
    let (with, without) = (notes(&odd), notes(&plain));
    assert_eq!(with.len(), without.len() + 1, "{with:?}");
    assert_eq!(unknown_lost(&with), Some(1), "{with:?}");
    assert_eq!(unknown_lost(&without), None, "{without:?}");
}

/// [`fixture`] with a record the model does not read in the `child` of every
/// holder's block.
fn odd_fixture() -> Vec<u8> {
    fn add_unknown(r: &mut Record) {
        let is_child =
            r.tag == 0x36B3 && r.get(0x36B4).map(Record::text).as_deref() == Some("child");
        if let Some(kids) = r.children_mut() {
            kids.iter_mut().for_each(add_unknown);
            if is_child {
                kids.push(Record::leaf(0x7ABC, vec![1]));
            }
        }
    }
    let mut d = doc(&flat_fixture());
    let mut tree = d.tree().expect("model.dat");
    let mut seen = Vec::new();
    fill(&mut tree, &mut seen);
    assert_eq!(seen.len(), HOLDERS.len(), "{seen:?}");
    add_unknown(&mut tree);
    d.set_tree(&tree);
    d.write().unwrap()
}

/// The flag is stored beside a dictionary's block, not in it: a change to
/// the flag alone writes the block as read, with the new flag.
#[test]
fn a_changed_flag_keeps_the_block_as_read() {
    let file = odd_fixture();
    let stored = blocks(&file);
    for (owner, name) in HOLDERS {
        let mut m = parse(&file);
        let flag = &mut dictionary(&mut m, owner, name).flag;
        assert_eq!(*flag, 0, "{name}");
        *flag = 1;
        let (out, notes) = write(&m, Release::R2027);
        assert_eq!(unknown_lost(&notes), None, "{name}: {notes:?}");
        assert_eq!(blocks(&out), stored, "{name}");
        assert_eq!(dictionary(&mut parse(&out), owner, name).flag, 1, "{name}");
    }
}

/// The count of the note about unknown records left out of nested blocks,
/// where there is one.
fn unknown_lost(notes: &[Note]) -> Option<usize> {
    const BEFORE: &str = "records the model does not read in the nested blocks of ";
    let mut found = notes
        .iter()
        .filter_map(|n| n.message().strip_prefix(BEFORE));
    let note = found.next()?;
    assert!(found.next().is_none(), "one note: {notes:?}");
    let count = note.split(' ').next().and_then(|t| t.parse().ok());
    Some(count.unwrap_or_else(|| panic!("{note}")))
}

/// `box.skp` with `with` as the `0x36b0` of `nest_model`.
fn with_model_block(with: &Record) -> Vec<u8> {
    fn replace(r: &mut Record, with: &Record) {
        let holder =
            r.tag == 0x36B3 && r.get(0x36B4).map(Record::text).as_deref() == Some("nest_model");
        if let Some(kids) = r.children_mut() {
            if holder {
                let at = kids.iter().position(|k| k.tag == 0x36B0).expect("0x36b0");
                kids[at] = with.clone();
            } else {
                kids.iter_mut().for_each(|k| replace(k, with));
            }
        }
    }
    let mut d = doc(&flat_fixture());
    let mut tree = d.tree().expect("model.dat");
    replace(&mut tree, with);
    d.set_tree(&tree);
    d.write().unwrap()
}

/// A block, or a wrapper inside it, whose payload is not records holds
/// something the model does not read: written as read while the dictionary
/// is unedited, and noted when a generated block takes its place.
#[test]
fn a_block_that_is_not_records_is_noted_when_it_is_lost() {
    // A record header whose length runs past the payload.
    let garbage = vec![0xDC, 0x05, 0xFF, 0xFF, 0x00, 0x00, 0x01, 0x02];
    let bad = |tag| Record::leaf(tag, garbage.clone());
    let cases = [
        ("0x36b0", bad(0x36B0)),
        ("0x05dc", Record::kids(0x36B0, vec![bad(0x05DC)])),
        (
            "0x05dd",
            Record::kids(0x36B0, vec![Record::kids(0x05DC, vec![bad(0x05DD)])]),
        ),
        (
            "0x36b1",
            Record::kids(
                0x36B0,
                vec![Record::kids(
                    0x05DC,
                    vec![Record::kids(0x05DD, vec![bad(0x36B1)])],
                )],
            ),
        ),
    ];
    let mut problems = Vec::new();
    for (what, held) in cases {
        let file = with_model_block(&held);
        let stored = vec![("nest_model".to_string(), held.to_bytes())];
        assert_eq!(blocks(&file), stored, "{what}: the fixture");

        let mut m = parse(&file);
        let (same, notes) = write(&m, Release::R2027);
        assert_eq!(blocks(&same), stored, "{what}: unedited");
        assert_eq!(unknown_lost(&notes), None, "{what}: {notes:?}");

        assert_eq!(touch(&mut m, &["nest_model"]), 1);
        let (_, notes) = write(&m, Release::R2027);
        if unknown_lost(&notes) != Some(1) {
            problems.push(format!("{what}: {notes:?}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A stream target writes no block as read, so every dictionary whose block
/// holds unknown records loses them, edited or not: the same note and count
/// as an archive write that generates each of those blocks.
#[test]
fn a_stream_write_notes_the_unknown_records_it_loses() {
    let held: Vec<&str> = HOLDERS.iter().map(|h| h.1).collect();
    let odd = parse(&odd_fixture());
    let mut edited = odd.clone();
    assert_eq!(touch(&mut edited, &held), HOLDERS.len());
    // A removed dictionary counts, for either target.
    let mut removed = edited.clone();
    for a in &mut removed.dictionaries {
        a.dictionaries.retain(|d| d.name != "nest_model");
    }

    let archive = unknown_lost(&write(&edited, Release::R2027).1);
    assert_eq!(archive, Some(HOLDERS.len()), "archive");
    for (what, m) in [
        ("unedited", &odd),
        ("edited", &edited),
        ("removed", &removed),
    ] {
        let notes = stream(m, Release::R2017).1;
        assert_eq!(unknown_lost(&notes), archive, "{what}: {notes:?}");
    }

    let plain = parse(&fixture());
    let mut plain_edited = plain.clone();
    assert_eq!(touch(&mut plain_edited, &held), HOLDERS.len());
    for (what, m) in [("unedited", &plain), ("edited", &plain_edited)] {
        let notes = stream(m, Release::R2017).1;
        assert_eq!(unknown_lost(&notes), None, "{what}: {notes:?}");
    }
}

/// A stream file holds the children as dictionaries of its own, and the
/// blocks written from it are the stored ones.
#[test]
fn a_stream_file_carries_every_level() {
    let file = fixture();
    let m = Model::parse(&file).unwrap();
    let back = parse(&stream(&m, Release::R2017).0);
    for (owner, name) in HOLDERS {
        let found = trees(&back, name);
        assert_eq!(found.len(), 1, "{name}");
        assert_eq!(found[0].0, owner, "{name}");
        assert_eq!(found[0].1.children, fixture_children(name), "{name}");
    }
    assert_eq!(blocks(&write(&back, Release::R2027).0), blocks(&file));
}

/// The check for unknown records in a block takes time linear in their
/// number: unknown records and then repeats of a known one, a million
/// each, took tens of seconds when every record was compared with all
/// those before it.
#[test]
fn a_block_of_very_many_records_reads_in_linear_time() {
    const HALF: usize = 1_000_000;
    let mut kids = vec![Record::empty(0x36B0)];
    kids.extend((0..HALF).map(|_| Record::empty(0x7ABC)));
    kids.extend((0..HALF).map(|_| Record::string(0x36B4, "wide")));
    let file = with_model_block(&block(vec![Record::kids(0x36B3, kids)]));
    let start = std::time::Instant::now();
    let m = Model::parse(&file).unwrap();
    let took = start.elapsed();
    assert_eq!(trees(&m, "nest_model")[0].1.children.len(), 1);
    assert!(took.as_secs() < 10, "read in {took:?}");
}

// ------------------------------------------- equal dictionaries, two owners

const HOUSE: &str = "2026/house.skp";

/// The run of `house.skp` that places one definition twice and has no
/// dictionaries on its instances.
const PAIR_RUN: usize = 14;

/// The marks of the two blocks.
const MARKS: [&str; 2] = ["first", "second"];

/// The persistent id in an entity base (`0x05dc`), from its `0x05de`.
fn entity_id(base: &Record) -> Option<u32> {
    let bytes = base.get(0x05DE)?.to_bytes();
    Some(
        bytes[EMPTY..]
            .iter()
            .rev()
            .fold(0, |id, &b| (id << 8) | u32::from(b)),
    )
}

/// Call `f` with the id of the owning entity and the `0x36b0` of every
/// dictionary `twin`.
fn each_twin(r: &mut Record, owner: Option<u32>, f: &mut impl FnMut(u32, &mut Record)) {
    let owner = if r.tag == 0x05DC {
        entity_id(r).or(owner)
    } else {
        owner
    };
    let twin = r.tag == 0x36B3 && r.get(0x36B4).map(Record::text).as_deref() == Some("twin");
    let Some(kids) = r.children_mut() else {
        return;
    };
    for k in kids {
        if twin && k.tag == 0x36B0 {
            f(owner.expect("an owner with an id"), k);
        } else {
            each_twin(k, owner, f);
        }
    }
}

/// The `0x36b0` of each `twin` dictionary, by the id of its owner.
fn twins(bytes: &[u8]) -> Vec<(u32, Vec<u8>)> {
    let mut out = Vec::new();
    each_twin(&mut root(bytes), None, &mut |id, block| {
        out.push((id, block.to_bytes()));
    });
    out.sort();
    out
}

/// `file` with equal dictionaries `twin` on the two owners, whose ids are
/// `ids`, and a different block in each.
fn twin_fixture(file: &str, owners: [Owner; 2], ids: [u32; 2]) -> Vec<u8> {
    let mut m = model(file);
    for owner in owners {
        assert!(
            m.dictionaries.iter().all(|a| a.owner != owner),
            "{owner:?} is free"
        );
        m.dictionaries.push(Attributes {
            owner,
            dictionaries: vec![dict(
                "twin",
                vec![("k", Value::Text("same".to_string()))],
                vec![],
            )],
        });
    }
    let mut d = doc(&write(&m, Release::R2027).0);
    let mut tree = d.tree().expect("model.dat");
    let mut filled = 0;
    each_twin(&mut tree, None, &mut |id, block| {
        let at = ids.iter().position(|&i| i == id).expect("one of the two");
        *block = nested(MARKS[at]);
        filled += 1;
    });
    assert_eq!(filled, 2);
    d.set_tree(&tree);
    d.write().unwrap()
}

fn face_twins() -> (Vec<u8>, [u32; 2]) {
    let faces = &model(BOX).geometry[0].mesh.faces;
    let ids = [faces[0].pid, faces[1].pid];
    let owners = [Owner::Face(0, 0), Owner::Face(0, 1)];
    (twin_fixture(BOX, owners, ids), ids)
}

fn edge_twins() -> (Vec<u8>, [u32; 2]) {
    let edges = &model(BOX).geometry[0].mesh.edges;
    let ids = [edges[0].pid, edges[1].pid];
    let owners = [Owner::Edge(0, 0), Owner::Edge(0, 1)];
    (twin_fixture(BOX, owners, ids), ids)
}

fn instance_twins() -> (Vec<u8>, [u32; 2]) {
    let placed = &model(HOUSE).geometry[PAIR_RUN].placed;
    assert_eq!(placed.len(), 2);
    let ids = [placed[0].pid, placed[1].pid];
    let owners = [Owner::Instance(PAIR_RUN, 0), Owner::Instance(PAIR_RUN, 1)];
    (twin_fixture(HOUSE, owners, ids), ids)
}

/// Each surviving owner holds its own block, generated where the carried
/// bytes no longer fit.
fn assert_no_block_moved(m: &Model, ids: [u32; 2], survivors: &[usize]) {
    let got = twins(&to(m, own_row(m)));
    let found: Vec<u32> = got.iter().map(|t| t.0).collect();
    let mut want: Vec<u32> = survivors.iter().map(|&i| ids[i]).collect();
    want.sort();
    assert_eq!(found, want, "the owners of `twin`");
    for (id, held) in got {
        let at = ids.iter().position(|&i| i == id).unwrap();
        assert_eq!(
            held,
            nested(MARKS[at]).to_bytes(),
            "the {} owner",
            MARKS[at]
        );
    }
}

/// Exchange the dictionaries' owners `a` and `b`, or drop those of `a` and
/// give those of `b` to it.
fn reown(m: &mut Model, a: Owner, b: Owner, removed: bool) {
    if removed {
        m.dictionaries.retain(|x| x.owner != a);
    }
    for x in &mut m.dictionaries {
        if x.owner == a {
            x.owner = b;
        } else if x.owner == b {
            x.owner = a;
        }
    }
}

#[test]
fn two_owners_of_equal_dictionaries_keep_their_own_blocks() {
    for (file, ids) in [face_twins(), edge_twins(), instance_twins()] {
        let m = Model::parse(&file).unwrap();
        let mut want = vec![
            (ids[0], nested(MARKS[0]).to_bytes()),
            (ids[1], nested(MARKS[1]).to_bytes()),
        ];
        want.sort();
        assert_eq!(twins(&file), want);
        assert_eq!(twins(&to(&m, own_row(&m))), want);
    }
}

#[test]
fn a_block_does_not_move_to_the_face_that_takes_a_deleted_ones_place() {
    let (file, ids) = face_twins();
    let mut m = Model::parse(&file).unwrap();
    // No other face of the run has dictionaries whose index would move.
    assert!(m
        .dictionaries
        .iter()
        .all(|a| !matches!(a.owner, Owner::Face(0, i) if i > 1)));
    m.geometry[0].mesh.faces.remove(0);
    reown(&mut m, Owner::Face(0, 0), Owner::Face(0, 1), true);
    assert_no_block_moved(&m, ids, &[1]);
}

#[test]
fn a_block_does_not_move_between_faces_that_change_places() {
    let (file, ids) = face_twins();
    let mut m = Model::parse(&file).unwrap();
    m.geometry[0].mesh.faces.swap(0, 1);
    reown(&mut m, Owner::Face(0, 0), Owner::Face(0, 1), false);
    assert_no_block_moved(&m, ids, &[0, 1]);
}

#[test]
fn a_block_does_not_move_between_edges_that_change_places() {
    let (file, ids) = edge_twins();
    let mut m = Model::parse(&file).unwrap();
    m.geometry[0].mesh.edges.swap(0, 1);
    reown(&mut m, Owner::Edge(0, 0), Owner::Edge(0, 1), false);
    assert_no_block_moved(&m, ids, &[0, 1]);
}

#[test]
fn a_block_does_not_move_to_the_instance_that_takes_a_deleted_ones_place() {
    let (file, ids) = instance_twins();
    let mut m = Model::parse(&file).unwrap();
    m.geometry[PAIR_RUN].placed.remove(0);
    reown(
        &mut m,
        Owner::Instance(PAIR_RUN, 0),
        Owner::Instance(PAIR_RUN, 1),
        true,
    );
    assert_no_block_moved(&m, ids, &[1]);
}

// --------------------------------------------------------- the stream notes

fn says_nested(notes: &[Note]) -> usize {
    notes
        .iter()
        .filter(|n| n.message().contains("nested dictionar"))
        .count()
}

/// A stream target writes every level, with nothing to note.
#[test]
fn a_stream_file_notes_no_nested_dictionaries() {
    let m = Model::parse(&fixture()).unwrap();
    let notes = stream(&m, Release::R2017).1;
    assert_eq!(says_nested(&notes), 0, "{notes:?}");
}

/// The first number of the note about a release without attributes.
fn left_out(m: &Model) -> usize {
    let notes = stream(m, Release::R3).1;
    let note = notes
        .iter()
        .find(|n| {
            n.message()
                .starts_with("attribute dictionaries are not stored")
        })
        .unwrap_or_else(|| panic!("{notes:?}"));
    note.message()
        .rsplit("; ")
        .next()
        .and_then(|t| t.split(' ').next())
        .and_then(|t| t.parse().ok())
        .unwrap_or_else(|| panic!("{note}"))
}

#[test]
fn a_release_without_attributes_counts_the_children() {
    let flat = model(BOX);
    let mut deep = model(BOX);
    let add = |m: &mut Model, children| {
        m.dictionaries.push(Attributes {
            owner: Owner::Layer(0),
            dictionaries: vec![dict("counted", vec![], children)],
        })
    };
    let mut flat_one = flat;
    add(&mut flat_one, vec![]);
    let inner = dict("inner", vec![], vec![dict("leaf", vec![], vec![])]);
    add(&mut deep, vec![inner]);
    assert_eq!(left_out(&deep), left_out(&flat_one) + 2);
}

/// What the writer applies to a dictionary it applies to a child.
#[test]
fn an_entry_a_child_cannot_hold_is_noted() {
    let noted = |key: &str| {
        let mut m = model(BOX);
        let child = dict("child", vec![(key, Value::Int(1))], vec![]);
        m.dictionaries.push(Attributes {
            owner: Owner::Layer(0),
            dictionaries: vec![dict("holder", vec![], vec![child])],
        });
        stream(&m, Release::R2017)
            .1
            .iter()
            .filter(|n| n.message().contains("empty key"))
            .count()
    };
    assert_eq!((noted("k"), noted("")), (0, 1));
}

/// A release without the tail notes the flag of a child as of any other.
#[test]
fn the_flag_of_a_child_is_noted_by_a_release_without_it() {
    let notes = |flag| {
        let mut m = model(BOX);
        m.dictionaries.clear();
        let mut child = Dictionary::new("child");
        child.flag = flag;
        m.dictionaries.push(Attributes {
            owner: Owner::Layer(0),
            dictionaries: vec![dict("holder", vec![], vec![child])],
        });
        stream(&m, Release::R6)
            .1
            .iter()
            .filter(|n| n.message().contains("dictionary flags"))
            .count()
    };
    assert_eq!((notes(0), notes(1)), (0, 1));
}

/// The settings and lists are owners like any other.
#[test]
fn the_dictionaries_of_settings_keep_their_children() {
    let owners = [Owner::RenderingOptions, Owner::Materials, Owner::ShadowInfo];
    let mut m = model(BOX);
    for owner in owners {
        m.dictionaries.retain(|a| a.owner != owner);
        m.dictionaries.push(Attributes {
            owner,
            dictionaries: vec![dict("settings", vec![], vec![short_outer()])],
        });
    }
    let want = trees(&m, "settings");
    for (what, writer) in WRITERS {
        let back = parse(&writer(&m).0);
        assert_eq!(trees(&back, "settings"), want, "{what}");
    }
}

// ----------------------------------------------------------------- limits

/// The deepest level kept, counted below the owner's own dictionaries.
const LIMIT: usize = 16;

/// A dictionary `deep` with `levels` dictionaries below it, each inside
/// the one before.
fn chain(levels: usize) -> Dictionary {
    let mut d = dict("level", vec![("n", Value::Int(levels as i32))], vec![]);
    for n in (1..levels).rev() {
        d = dict("level", vec![("n", Value::Int(n as i32))], vec![d]);
    }
    let children = if levels == 0 { vec![] } else { vec![d] };
    dict("deep", vec![("n", Value::Int(0))], children)
}

fn depth_of(d: &Dictionary) -> usize {
    d.children.first().map_or(0, |c| 1 + depth_of(c))
}

/// The twin with a chain on the model and one on the material, which is
/// written as XML.
fn with_chains(levels: usize) -> Model {
    let mut m = model(TWIN);
    for owner in [Owner::Model, MATERIAL] {
        m.dictionaries.push(Attributes {
            owner,
            dictionaries: vec![chain(levels)],
        });
    }
    m
}

fn assert_chains(m: &Model, levels: usize, what: &str) {
    let found = trees(m, "deep");
    let want = ordered(vec![
        (Owner::Model, chain(levels)),
        (MATERIAL, chain(levels)),
    ]);
    assert_eq!(found.len(), 2, "{what}");
    for (f, w) in found.iter().zip(&want) {
        assert_eq!((f.0, depth_of(&f.1)), (w.0, levels), "{what}");
        assert_eq!(f, w, "{what}");
    }
}

fn nesting_diagnostics(m: &Model) -> Vec<(Owner, usize)> {
    m.diagnostics
        .iter()
        .filter_map(|d| match d {
            Diagnostic::DictionaryNesting { owner, level } => Some((*owner, *level)),
            _ => None,
        })
        .collect()
}

type Writer = (&'static str, fn(&Model) -> (Vec<u8>, Vec<Note>));

const WRITERS: [Writer; 2] = [
    ("stream", |m| stream(m, Release::R2017)),
    ("archive", |m| write(m, Release::R2027)),
];

#[test]
fn sixteen_levels_are_written_and_read_without_a_note() {
    for (what, writer) in WRITERS {
        let (bytes, notes) = writer(&with_chains(LIMIT));
        let (_, plain) = writer(&with_chains(0));
        assert_eq!(notes, plain, "{what}");
        let back = parse(&bytes);
        assert_chains(&back, LIMIT, what);
        assert_eq!(nesting_diagnostics(&back), [], "{what}");
    }
}

/// Four levels too many on each of two owners: the writers leave out
/// eight dictionaries and say how many.
#[test]
fn the_writers_cut_past_sixteen_levels() {
    for (what, writer) in WRITERS {
        let (bytes, notes) = writer(&with_chains(LIMIT + 4));
        let (_, kept) = writer(&with_chains(LIMIT));
        let added: Vec<&Note> = notes.iter().filter(|n| !kept.contains(n)).collect();
        assert!(
            !added.is_empty()
                && added.iter().all(|n| n.message().contains("dictionar"))
                && added
                    .iter()
                    .any(|n| n.message().split_whitespace().any(|w| w == "8")),
            "{what}: {notes:?}"
        );
        let back = parse(&bytes);
        assert_chains(&back, LIMIT, what);
        assert_eq!(nesting_diagnostics(&back), [], "{what}");
    }
}

/// `box.skp` with a chain of `levels` records below a model dictionary.
fn deep_records(levels: usize) -> Vec<u8> {
    fn level(n: usize, levels: usize) -> Record {
        let below = if n == levels {
            Record::empty(0x36B0)
        } else {
            block(vec![level(n + 1, levels)])
        };
        record(
            "level",
            vec![(
                "n",
                typed(Record::leaf(0x38A7, (n as i32).to_le_bytes().to_vec())),
            )],
            below,
        )
    }
    fn fill_deep(r: &mut Record, with: &Record) {
        let holder =
            r.tag == 0x36B3 && r.get(0x36B4).map(Record::text).as_deref() == Some("nest_model");
        if let Some(kids) = r.children_mut() {
            if holder {
                let at = kids.iter().position(|k| k.tag == 0x36B0).expect("0x36b0");
                kids[at] = with.clone();
            } else {
                kids.iter_mut().for_each(|k| fill_deep(k, with));
            }
        }
    }
    let mut d = doc(&flat_fixture());
    let mut tree = d.tree().expect("model.dat");
    fill_deep(&mut tree, &block(vec![level(1, levels)]));
    d.set_tree(&tree);
    d.write().unwrap()
}

#[test]
fn the_archive_reader_cuts_past_sixteen_levels() {
    let whole = parse(&deep_records(LIMIT));
    assert_eq!(depth_of(&trees(&whole, "nest_model")[0].1), LIMIT);
    assert_eq!(nesting_diagnostics(&whole), []);

    let cut = parse(&deep_records(LIMIT + 4));
    assert_eq!(depth_of(&trees(&cut, "nest_model")[0].1), LIMIT);
    let found = nesting_diagnostics(&cut);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0], (Owner::Model, LIMIT + 1));
    let json: serde_json::Value = serde_json::from_str(&cut.to_json()).unwrap();
    assert!(
        json["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["kind"] == "dictionary_nesting" && d["owner"][0] == "model"),
        "{}",
        json["diagnostics"]
    );
}

// --------------------------------------------------------------- material

const MATERIAL_XML: &str = "materials/attr-mat/material.xml";

fn material_xml(bytes: &[u8]) -> String {
    let d = doc(bytes);
    String::from_utf8(d.entry(MATERIAL_XML).expect("material.xml").to_vec()).unwrap()
}

/// The dictionary block of a material document, first tag to last.
fn xml_block(xml: &str) -> &str {
    const OPEN: &str = "<n0:AttributeDictionaries";
    const CLOSE: &str = "</n0:AttributeDictionaries>";
    let at = xml.find(OPEN).expect("a block");
    let end = xml.rfind(CLOSE).expect("closes") + CLOSE.len();
    &xml[at..end]
}

/// The web twin with its material's block replaced.
fn twin_with_block(block: &str) -> Vec<u8> {
    let file = corpus_bytes(TWIN);
    let xml = material_xml(&file);
    let xml = xml.replace(xml_block(&xml), block);
    let mut d = doc(&file);
    d.set_entry(MATERIAL_XML, xml.into_bytes());
    d.write().unwrap()
}

/// The block generated for the tree of the stream file is the web app's:
/// children before the entries, each dictionary counting its own.
#[test]
fn a_material_dictionary_with_children_is_written_as_nested_xml() {
    let out = write(&model(STREAM), Release::R2027).0;
    let want = material_xml(&corpus_bytes(TWIN));
    assert_eq!(xml_block(&material_xml(&out)), xml_block(&want));
}

#[test]
fn an_unedited_material_block_is_written_as_read() {
    let m = model(TWIN);
    let out = to(&m, own_row(&m));
    let want = material_xml(&corpus_bytes(TWIN));
    assert_eq!(xml_block(&material_xml(&out)), xml_block(&want));
}

/// A dictionary read flat from a document and given a child.
#[test]
fn a_child_added_to_a_material_dictionary_is_written() {
    let mut m = model("2022/minecraft_torch.skp");
    let owner = m
        .dictionaries
        .iter()
        .map(|a| a.owner)
        .find(|o| matches!(o, Owner::Material(_)))
        .expect("a material with dictionaries");
    let list = &mut m
        .dictionaries
        .iter_mut()
        .find(|a| a.owner == owner)
        .unwrap()
        .dictionaries;
    list[0].children = vec![short_outer()];
    let want = list.clone();
    let (bytes, notes) = write(&m, Release::R2027);
    assert_eq!(says_nested(&notes), 0, "{notes:?}");
    let got: Vec<Dictionary> = parse(&bytes)
        .dictionaries
        .into_iter()
        .filter(|a| a.owner == owner)
        .flat_map(|a| a.dictionaries)
        .collect();
    assert_eq!(got, want);
}

/// `levels` dictionaries below `deep`, as XML, the deepest holding an
/// array nested eight deep.
fn xml_chain(levels: usize) -> String {
    let mut array = "<value type=\"4\">1</value>".to_string();
    for _ in 0..7 {
        array = format!("<value type=\"11\" count=\"1\">{array}</value>");
    }
    let mut d = format!(
        "<n0:AttributeDictionary name=\"level\" count=\"1\">\
         <n0:Attribute key=\"a\" type=\"11\" count=\"1\">{array}</n0:Attribute>\
         </n0:AttributeDictionary>"
    );
    for n in (0..levels).rev() {
        let name = if n == 0 { "deep" } else { "level" };
        d = format!(
            "<n0:AttributeDictionary name=\"{name}\" count=\"0\">\
             <n0:AttributeDictionaries count=\"1\">{d}</n0:AttributeDictionaries>\
             </n0:AttributeDictionary>"
        );
    }
    format!("<n0:AttributeDictionaries count=\"1\">{d}</n0:AttributeDictionaries>")
}

#[test]
fn the_xml_reader_cuts_past_sixteen_levels() {
    let whole = parse(&twin_with_block(&xml_chain(LIMIT)));
    assert_eq!(nesting_diagnostics(&whole), []);
    let found = trees(&whole, "deep");
    assert_eq!((found[0].0, depth_of(&found[0].1)), (MATERIAL, LIMIT));
    let mut deepest = &found[0].1;
    while let Some(c) = deepest.children.first() {
        deepest = c;
    }
    let mut array = Value::Int(1);
    for _ in 0..8 {
        array = Value::Array(vec![array]);
    }
    assert_eq!(deepest.entries, [("a".to_string(), array)]);

    let cut = parse(&twin_with_block(&xml_chain(LIMIT + 4)));
    let found = trees(&cut, "deep");
    assert_eq!((found[0].0, depth_of(&found[0].1)), (MATERIAL, LIMIT));
    let notes = nesting_diagnostics(&cut);
    assert_eq!(notes.len(), 1, "{:?}", cut.diagnostics);
    assert_eq!(notes[0], (MATERIAL, LIMIT + 1));
}

#[test]
fn an_element_the_xml_reader_ignores_is_reported() {
    let file = corpus_bytes(TWIN);
    let block = material_xml(&file);
    let block = xml_block(&block);
    let odd = block.replacen(
        "<n0:Attribute key=\"a\"",
        "<n0:Unknown/><n0:Attribute key=\"a\"",
        1,
    );
    assert_ne!(odd, block);
    let skipped = |b: &str| {
        parse(&twin_with_block(b))
            .diagnostics
            .iter()
            .filter(|d| matches!(d, Diagnostic::Skipped { .. }))
            .count()
    };
    assert_eq!(skipped(&odd), skipped(block) + 1);
}

/// An element that is no dictionary in the outermost list, and one that is
/// no `value` in an array, are reported like any other ignored element.
#[test]
fn every_element_the_xml_reader_drops_is_reported() {
    let skipped = |b: &str| {
        parse(&twin_with_block(b))
            .diagnostics
            .iter()
            .filter(|d| matches!(d, Diagnostic::Skipped { .. }))
            .count()
    };
    let block = xml_chain(0);
    let in_root = block.replacen(
        "<n0:AttributeDictionary ",
        "<n0:Unknown/><n0:AttributeDictionary ",
        1,
    );
    let in_array = block.replacen("<value type=\"4\">", "<other/><value type=\"4\">", 1);
    let mut problems = Vec::new();
    for (what, odd) in [("root list", in_root), ("array", in_array)] {
        assert_ne!(odd, block, "{what}");
        let (got, want) = (skipped(&odd), skipped(&block) + 1);
        if got != want {
            problems.push(format!("{what}: {got} skipped, expected {want}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A scalar `Attribute` or `value` (types 4, 6, 7 and 10) has no children to
/// read, so each child element it holds is reported like any other dropped
/// element.
#[test]
fn every_child_of_a_scalar_value_is_reported() {
    let skipped = |b: &str| {
        parse(&twin_with_block(b))
            .diagnostics
            .iter()
            .filter(|d| matches!(d, Diagnostic::Skipped { .. }))
            .count()
    };
    let attribute = |code: &str, text: &str, extra: &str| {
        format!(
            "<n0:AttributeDictionaries count=\"1\">\
             <n0:AttributeDictionary name=\"level\" count=\"1\">\
             <n0:Attribute key=\"k\" type=\"{code}\">{text}{extra}</n0:Attribute>\
             </n0:AttributeDictionary>\
             </n0:AttributeDictionaries>"
        )
    };
    let mut problems = Vec::new();
    let mut check = |what: String, block: String, odd: String| {
        assert_ne!(odd, block, "{what}");
        let (got, want) = (skipped(&odd), skipped(&block) + 1);
        if got != want {
            problems.push(format!("{what}: {got} skipped, expected {want}"));
        }
    };
    for (code, text) in [("4", "5"), ("6", "1.5"), ("7", "1"), ("10", "text")] {
        check(
            format!("attribute of type {code}"),
            attribute(code, text, ""),
            attribute(code, text, "<n0:Extra/>"),
        );
    }
    let block = xml_chain(0);
    let scalar = "<value type=\"4\">1</value>";
    assert!(block.contains(scalar), "the array's scalar");
    check(
        "value of type 4 in an array".to_string(),
        block.clone(),
        block.replacen(scalar, "<value type=\"4\">1<other/></value>", 1),
    );
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A material document holds no flag: the writer counts the dictionaries,
/// children included, whose flag it leaves out.
#[test]
fn the_flags_a_material_document_cannot_hold_are_noted() {
    let written = |flag: u32| {
        let mut m = model(STREAM);
        let outer = dictionary(&mut m, MATERIAL, "outer");
        outer.flag = flag;
        outer.children[0].flag = flag;
        let mut leaf = Dictionary::new("leaf");
        leaf.flag = flag;
        outer.children[0].children = vec![leaf];
        outer.children.push(Dictionary::new("plain"));
        write(&m, Release::R2027).1
    };
    let (without, with) = (written(0), written(1));
    let added: Vec<&Note> = with.iter().filter(|n| !without.contains(n)).collect();
    assert_eq!(added.len(), 1, "one note more: {with:?}");
    assert!(
        added[0].message().contains("flag")
            && added[0].message().split_whitespace().any(|w| w == "3"),
        "{added:?}"
    );
    assert!(
        !without.iter().any(|n| n.message().contains("flag")),
        "no flag, no note: {without:?}"
    );
}

/// A textured material's dictionaries are read from the pointer they are
/// written to.
#[test]
fn a_textured_material_keeps_its_dictionaries_through_a_stream_write() {
    for children in [vec![], vec![short_outer()]] {
        let mut m = model("2026/house.skp");
        let at = m
            .materials
            .iter()
            .position(|x| matches!(x, skpwright::unstable::raw::Material::Textured { .. }))
            .expect("a textured material");
        let owner = Owner::Material(at);
        m.dictionaries.retain(|a| a.owner != owner);
        let added = vec![dict("textured", vec![("k", Value::Int(5))], children)];
        m.dictionaries.push(Attributes {
            owner,
            dictionaries: added.clone(),
        });
        let back = parse(&stream(&m, Release::R2017).0);
        assert!(matches!(
            back.materials[at],
            skpwright::unstable::raw::Material::Textured { .. }
        ));
        assert_eq!(trees(&back, "textured"), [(owner, added[0].clone())]);
    }
}

// ------------------------------------------------------------------- JSON

#[test]
fn json_lists_children_only_where_there_are_some() {
    fn check(d: &serde_json::Value, want: &Dictionary) {
        let object = d.as_object().unwrap();
        assert_eq!(d["name"], want.name.as_str());
        assert_eq!(d["flag"], want.flag);
        assert_eq!(d["entries"].as_array().unwrap().len(), want.entries.len());
        assert_eq!(
            object.contains_key("children"),
            !want.children.is_empty(),
            "{d}"
        );
        assert_eq!(object.len(), if want.children.is_empty() { 3 } else { 4 });
        if !want.children.is_empty() {
            let children = d["children"].as_array().unwrap();
            assert_eq!(children.len(), want.children.len());
            for (d, want) in children.iter().zip(&want.children) {
                check(d, want);
            }
        }
    }
    let mut m = model(BOX);
    m.dictionaries = vec![Attributes {
        owner: Owner::Model,
        dictionaries: vec![model_outer(), Dictionary::new("plain")],
    }];
    let json: serde_json::Value = serde_json::from_str(&m.to_json()).unwrap();
    let listed = &json["dictionaries"][0]["dictionaries"];
    check(&listed[0], &model_outer());
    check(&listed[1], &Dictionary::new("plain"));
}

// ----------------------------------------------- a material record's block

/// `2022/minecraft_torch.skp` with a definition's attribute record copied to
/// its first material record, the copy's dictionaries holding `held`.
fn material_record_fixture(held: Option<&Record>) -> Vec<u8> {
    fn find_mut(r: &mut Record, tag: u16) -> Option<&mut Record> {
        if r.tag == tag {
            return Some(r);
        }
        r.children_mut()?.iter_mut().find_map(|k| find_mut(k, tag))
    }
    let mut d = doc(&common::corpus_bytes("2022/minecraft_torch.skp"));
    let mut tree = d.tree().expect("model.dat");
    let mut attrs = all_below(&tree, 0x05DD)
        .into_iter()
        .find(|r| !all_below(r, 0x36B5).is_empty())
        .expect("an attribute record with a dictionary")
        .clone();
    if let Some(held) = held {
        let dictionary = find_mut(&mut attrs, 0x36B3).expect("a dictionary");
        let kids = dictionary.children_mut().unwrap();
        let at = kids.iter().position(|k| k.tag == 0x36B0).expect("0x36b0");
        kids[at] = held.clone();
    }
    let material = find_mut(&mut tree, 0x32C8).expect("a material record");
    let base = find_mut(material, 0x05DC).expect("its entity base");
    let kids = base.children_mut().unwrap();
    kids.retain(|k| k.tag != 0x05DD);
    kids.insert(0, attrs);
    d.set_tree(&tree);
    d.write().unwrap()
}

/// The dictionaries of the materials that hold the children of
/// `on_a_material`.
fn on_materials(m: &Model) -> usize {
    let want = fixture_children("on_a_material");
    m.dictionaries
        .iter()
        .filter(|a| matches!(a.owner, Owner::Material(_)))
        .flat_map(|a| &a.dictionaries)
        .filter(|d| d.children == want)
        .count()
}

/// A material record's dictionary keeps its children in every release,
/// whether it stays in the record or goes to the document.
#[test]
fn a_record_dictionary_of_a_material_keeps_its_children() {
    let file = material_record_fixture(Some(&nested("on_a_material")));
    let m = Model::parse(&file).unwrap();
    assert_eq!(on_materials(&m), 1, "read");
    for release in RELEASES {
        let (out, notes) = write(&m, release);
        assert_eq!(says_nested(&notes), 0, "{release:?}: {notes:?}");
        assert_eq!(on_materials(&parse(&out)), 1, "{release:?}");
    }
}

#[test]
fn a_stream_file_keeps_the_children_of_a_material_record() {
    let file = material_record_fixture(Some(&nested("on_a_material")));
    let m = Model::parse(&file).unwrap();
    let (out, notes) = stream(&m, Release::R2017);
    assert_eq!(says_nested(&notes), 0, "{notes:?}");
    assert_eq!(on_materials(&parse(&out)), 1);
}

// ---------------------------------------------------------------- saves

/// (size, sha256) of the confirmed saves with nested dictionaries.
const NESTED: [(u64, &str); 4] = [
    (
        236277,
        "c696a152f48063c76f2350602ed421001c6700973112b947bf01cf4d89fc3a95",
    ),
    (
        206851,
        "401c55dc7e0c187d9b672ef177d4c100820cf69c94dcd33d03886172a245c6a8",
    ),
    (
        205584,
        "278cb0065ee73e11076fff03be718e7595d37f458501f56e2fccfa3df8e23e65",
    ),
    (
        54341711,
        "9c71535051f91237f02f13d84d2dc7681753b505bb63563f2457cc3536600a12",
    ),
];

fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        match entry.metadata() {
            Ok(m) if m.is_dir() => walk(&path, out),
            Ok(m) => out.push((path, m.len())),
            Err(_) => {}
        }
    }
}

/// Call `f` with the bytes and the short hash of each of the saves, when
/// the collection is named.
fn each_save(mut f: impl FnMut(&str, &[u8])) {
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return;
    };
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    let mut left: Vec<&str> = NESTED.iter().map(|f| f.1).collect();
    for (path, size) in files {
        if !NESTED.iter().any(|f| f.0 == size) {
            continue;
        }
        let data = std::fs::read(&path).unwrap();
        let hash = sha256(&data);
        let Some(at) = left.iter().position(|h| *h == hash) else {
            continue;
        };
        left.remove(at);
        f(&hash[..12], &data);
    }
    assert!(left.is_empty(), "not found in the collection: {left:?}");
}

#[test]
fn saves_with_nested_dictionaries_keep_every_block() {
    let mut problems = Vec::new();
    each_save(|hash, data| {
        let want = blocks(data);
        assert!(!want.is_empty(), "{hash}: a block");
        let m = Model::parse(data).unwrap();
        let got = blocks(&to(&m, own_row(&m)));
        if got != want {
            problems.push(format!(
                "{hash}: {} blocks, {} of them equal to the {} of the save",
                got.len(),
                got.iter().filter(|b| want.binary_search(b).is_ok()).count(),
                want.len()
            ));
        }
    });
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The second stored spelling of "no children", `0x36b0 > 0x05dc > 0x05dd >
/// empty 0x36b1`. The model does not tell it from the empty `0x36b0`, which
/// is what a generated block of a dictionary without children is.
fn empty_wrapper_form() -> Vec<u8> {
    let form = Record::kids(
        0x36B0,
        vec![Record::kids(
            0x05DC,
            vec![Record::kids(0x05DD, vec![Record::empty(0x36B1)])],
        )],
    )
    .to_bytes();
    assert_eq!(form.len(), 24);
    form
}

/// [`generated_equals_stored`], with one difference allowed: a stored block
/// of the [`empty_wrapper_form`] generated as the empty `0x36b0`.
fn generated_equals_stored_but_for_the_empty_wrapper(file: &[u8]) -> Result<(), String> {
    let empty = |bytes: &[u8], name: &str| {
        let mut all = Vec::new();
        holders(&root(bytes), &mut all);
        let none = Record::empty(0x36B0).to_bytes();
        all.iter().filter(|b| b.0 == name && b.1 == none).count()
    };
    let out = regenerated(file);
    let mut extra = blocks(&out);
    let mut missing = Vec::new();
    for block in blocks(file) {
        match extra.iter().position(|b| *b == block) {
            Some(at) => {
                extra.remove(at);
            }
            None => missing.push(block),
        }
    }
    let form = empty_wrapper_form();
    let other = missing.iter().filter(|b| b.1 != form).count();
    // Each allowed difference is an empty `0x36b0` the output has and the
    // file had not.
    let mut wanted: BTreeMap<&str, usize> = BTreeMap::new();
    for b in missing.iter().filter(|b| b.1 == form) {
        *wanted.entry(&b.0).or_insert(0) += 1;
    }
    let unmatched: usize = wanted
        .iter()
        .map(|(name, n)| n.saturating_sub(empty(&out, name).saturating_sub(empty(file, name))))
        .sum();
    if extra.is_empty() && other == 0 && unmatched == 0 {
        return Ok(());
    }
    Err(format!(
        "{} stored blocks not generated beyond the empty wrapper form, {} generated not stored, \
         {unmatched} of the empty wrapper form not generated as an empty block",
        other,
        extra.len()
    ))
}

#[test]
fn saves_with_nested_dictionaries_generate_the_stored_blocks() {
    let mut problems = Vec::new();
    each_save(|hash, data| {
        if let Err(e) = generated_equals_stored_but_for_the_empty_wrapper(data) {
            problems.push(format!("{hash}: {e}"));
        }
    });
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// --------------------------------------------------------- external streams

/// The dictionaries below those of the owners.
fn children_count(m: &Model) -> usize {
    fn below(d: &Dictionary) -> usize {
        d.children.iter().map(|c| 1 + below(c)).sum()
    }
    m.dictionaries
        .iter()
        .flat_map(|a| &a.dictionaries)
        .map(below)
        .sum()
}

/// Each stream file of the named directory keeps its count of nested
/// dictionaries through a conversion to 2027 and back, and every dictionary
/// entry on an owner of the same kind (the conversion adds a few of its own,
/// and the writers number the entities anew).
#[test]
fn external_stream_files_keep_their_counts_to_2027_and_back() {
    let Some(root) = std::env::var_os("SKPWRIGHT_EXTERNAL_MODELS").map(PathBuf::from) else {
        return;
    };
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    let mut problems = Vec::new();
    let mut nested_sources = 0;
    for (path, _) in files {
        if !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("skp"))
        {
            continue;
        }
        let data = std::fs::read(&path).unwrap();
        if skpwright::detect_container(&data) != skpwright::Container::Stream {
            continue;
        }
        let source = parse(&data);
        nested_sources += usize::from(children_count(&source) > 0);
        let counts = |m: &Model| (children_count(m), entries_by_kind(m).len());
        let archive = parse(&write(&source, Release::R2027).0);
        let back = parse(&stream(&archive, Release::R2017).0);
        let got = (counts(&source), counts(&archive), counts(&back));
        eprintln!("(nested, entries): source, 2027, 2017 {got:?}");
        let have = entries_by_kind(&back);
        let lost: usize = entries_by_kind(&source)
            .iter()
            .map(|(entry, n)| n.saturating_sub(have.get(entry).copied().unwrap_or(0)))
            .sum();
        if got.1 .0 != got.0 .0 || got.2 .0 != got.0 .0 || lost > 0 {
            problems.push(format!("{}: {got:?}, {lost} entries lost", path.display()));
        }
    }
    assert!(nested_sources > 0, "no stream file there holds nesting");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The kind and count of the note about the unknown records a generated
/// block loses, from either writer.
#[test]
fn note_kind_of_a_lost_nested_block() {
    let mut edited = parse(&odd_fixture());
    let held: Vec<&str> = HOLDERS.iter().map(|h| h.1).collect();
    assert_eq!(touch(&mut edited, &held), HOLDERS.len());
    for release in [Release::R2017, Release::R2027] {
        let options = skpwright::WriteOptions::new().release(release).env(env());
        let notes = edited.to_bytes(&options).unwrap().notes;
        let found: Vec<_> = notes
            .iter()
            .filter(|n| n.message().starts_with("records the model does not read"))
            .map(|n| (n.kind(), n.count(), n.subject()))
            .collect();
        let kind = skpwright::NoteKind::CarriedValueReplaced(skpwright::CarriedFamily::NestedBlock);
        assert_eq!(found, [(kind, Some(HOLDERS.len()), None)], "{release:?}");
    }
}
