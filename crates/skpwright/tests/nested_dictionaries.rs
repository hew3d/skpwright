//! An attribute dictionary (`0x36b3`) can hold dictionaries of its own, in
//! `0x36b0`, to several levels:
//! `0x05dc > 0x05dd > 0x36b1 > 0x36b2 > 0x36b3 > 0x36b0 > …`. They are not in
//! `Model::dictionaries`; a rewrite in the 2026 container puts the block of a
//! dictionary back byte for byte while that dictionary and its owner are as
//! read.
//!
//! No committed file holds any, so they are added to `2026/box.skp` through
//! `Document`. With `SKPWRIGHT_SAVES21_DIR` naming the collection of
//! third-party files, the confirmed saves that hold some are checked too.
//! They are found by size and hash. Unset, that test passes without running.

mod common;
mod written;

use std::path::{Path, PathBuf};

use common::{model, sha256};
use skpwright::{
    ArchiveTarget, Attributes, Build, Dictionary, Model, Owner, Record, Release, StreamDocument,
    Value,
};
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
        let dictionary = Dictionary {
            name: name.to_string(),
            entries: vec![("k".to_string(), Value::Text(name.to_string()))],
            flag: 0,
        };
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

fn own_row(m: &Model) -> ArchiveTarget {
    ArchiveTarget::Build(Build::of_model(m).expect("a row"))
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

/// Nested dictionaries are no part of the public model.
#[test]
fn nested_dictionaries_are_not_listed() {
    let with = Model::parse(&fixture()).unwrap();
    let without = Model::parse(&flat_fixture()).unwrap();
    assert_eq!(with.dictionaries, without.dictionaries);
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

#[test]
fn an_edit_to_the_owning_dictionary_drops_its_block() {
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
            let got = blocks(&to(&m, own_row(&m)));
            let want: Vec<&str> = {
                let mut v: Vec<&str> = HOLDERS.iter().map(|h| h.1).filter(|n| *n != name).collect();
                v.sort();
                v
            };
            assert_eq!(names(&got), want, "{name}: {what}");
            for (n, held) in got {
                assert_eq!(held, nested(&n).to_bytes(), "{name}: {what}: {n}");
            }
        }
    }
}

/// The key of a block is its dictionary's place in the owner's list: after
/// the removal of an earlier one, no other dictionary takes the block.
#[test]
fn a_block_does_not_move_to_another_dictionary() {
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
    for (name, held) in &got {
        assert_eq!(*held, nested(name).to_bytes(), "{name}");
    }
    let got = names(&got);
    assert!(!got.contains(&"nest_model"), "{got:?}");
    for kept in ["nest_definition", "nest_face", "nest_layer"] {
        assert!(got.contains(&kept), "{kept}: {got:?}");
    }
}

/// The fingerprint takes the owner's name.
#[test]
fn renaming_the_owner_drops_its_blocks() {
    let file = fixture();
    let mut m = Model::parse(&file).unwrap();
    m.layers[0].name.push('x');
    let got = blocks(&to(&m, own_row(&m)));
    assert_eq!(
        names(&got),
        ["nest_definition", "nest_face", "nest_model", "nest_model_2"]
    );
}

/// The stream container carries none: a file written from the model read
/// back from it holds empty blocks. (Passes before the change.)
#[test]
fn a_stream_file_carries_no_block() {
    let m = Model::parse(&fixture()).unwrap();
    let stream = StreamDocument::from_model(&m, Release::R2017)
        .unwrap()
        .write();
    let back = Model::parse(&stream).unwrap();
    assert!(blocks(&write(&back, Release::R2027).0).is_empty());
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
            dictionaries: vec![Dictionary {
                name: "twin".to_string(),
                entries: vec![("k".to_string(), Value::Text("same".to_string()))],
                flag: 0,
            }],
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

/// Each surviving owner holds its own block or none.
fn assert_no_block_moved(m: &Model, ids: [u32; 2], survivors: &[usize]) {
    let got = twins(&to(m, own_row(m)));
    let found: Vec<u32> = got.iter().map(|t| t.0).collect();
    let mut want: Vec<u32> = survivors.iter().map(|&i| ids[i]).collect();
    want.sort();
    assert_eq!(found, want, "the owners of `twin`");
    for (id, held) in got {
        let at = ids.iter().position(|&i| i == id).unwrap();
        assert!(
            held.len() == EMPTY || held == nested(MARKS[at]).to_bytes(),
            "the {} owner holds another block",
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

/// A stream target writes no block, and its notes say so.
#[test]
fn a_stream_file_notes_the_blocks_it_drops() {
    let notes = |file: &[u8]| {
        let m = Model::parse(file).unwrap();
        StreamDocument::from_model(&m, Release::R2017)
            .unwrap()
            .notes()
            .to_vec()
    };
    let says = |n: &&String| n.contains("nested dictionar");
    let without = notes(&flat_fixture());
    assert_eq!(without.iter().filter(says).count(), 0, "{without:?}");
    let with = notes(&fixture());
    assert_eq!(with.iter().filter(says).count(), 1, "{with:?}");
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

fn says_dropped(notes: &[String]) -> usize {
    notes
        .iter()
        .filter(|n| n.contains("nested dictionar"))
        .count()
}

/// A block on a material record's dictionary that the write leaves out is
/// noted.
#[test]
fn a_dropped_block_of_a_material_record_is_noted() {
    let held = nested("on_a_material");
    let bytes = held.to_bytes();
    let file = material_record_fixture(Some(&held));
    let m = Model::parse(&file).unwrap();
    let plain = Model::parse(&material_record_fixture(None)).unwrap();
    for release in RELEASES {
        let (_, notes) = write(&plain, release);
        assert_eq!(says_dropped(&notes), 0, "{release:?}: {notes:?}");
        let (out, notes) = write(&m, release);
        if !blocks(&out).iter().any(|b| b.1 == bytes) {
            assert_eq!(says_dropped(&notes), 1, "{release:?}: {notes:?}");
        }
    }
}

#[test]
fn a_stream_file_notes_the_dropped_block_of_a_material_record() {
    let file = material_record_fixture(Some(&nested("on_a_material")));
    let m = Model::parse(&file).unwrap();
    let stream = StreamDocument::from_model(&m, Release::R2017).unwrap();
    assert_eq!(says_dropped(stream.notes()), 1, "{:?}", stream.notes());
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

#[test]
fn saves_with_nested_dictionaries_keep_every_block() {
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return;
    };
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    let mut left: Vec<&str> = NESTED.iter().map(|f| f.1).collect();
    let mut problems = Vec::new();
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
        let want = blocks(&data);
        assert!(!want.is_empty(), "{}: a block", &hash[..12]);
        let m = Model::parse(&data).unwrap();
        let got = blocks(&to(&m, own_row(&m)));
        if got != want {
            problems.push(format!(
                "{}: {} blocks, {} of them equal to the {} of the save",
                &hash[..12],
                got.len(),
                got.iter().filter(|b| want.binary_search(b).is_ok()).count(),
                want.len()
            ));
        }
    }
    assert!(left.is_empty(), "not found in the collection: {left:?}");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
