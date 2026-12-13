//! §16.8: the value record of a dictionary entry whose type is not decoded
//! (`0x38ac`, `0x38af`, `0x38b4`, `0x38b5`) is written back as read while
//! the model's value at its key is what the reader gave; an array holding
//! such an element is written back whole.
//! `corpus/2025/attribute_bool_time_2025.skp` holds twenty such entries;
//! no committed file holds one inside an array, so those are added to
//! `2026/box.skp` through `Document`.

mod common;
mod written;

use common::{corpus_bytes, model};
use skpwright::{
    ArchiveTarget, Attributes, Build, Dictionary, Model, Owner, Record, Release, StreamDocument,
    Value,
};
use written::*;

const WITNESS: &str = "2025/attribute_bool_time_2025.skp";
const BOX: &str = "2026/box.skp";

/// Time, length, point and vector.
const TYPES: [u16; 4] = [0x38AC, 0x38AF, 0x38B4, 0x38B5];

fn parse(file: &[u8]) -> Model {
    Model::parse(file).unwrap()
}

fn own_row(m: &Model) -> ArchiveTarget {
    ArchiveTarget::Build(Build::of_model(m).expect("a row"))
}

fn to(m: &Model, target: ArchiveTarget) -> Vec<u8> {
    m.to_archive_with(target, env())
        .unwrap_or_else(|e| panic!("{target:?}: {e}"))
        .0
}

/// Every value record of one of the four types, in file order.
fn carried(bytes: &[u8]) -> Vec<Vec<u8>> {
    all_below(&root(bytes), 0x38A4)
        .into_iter()
        .filter(|v| kids(v).iter().any(|k| TYPES.contains(&k.tag)))
        .map(Record::to_bytes)
        .collect()
}

/// (key, value record) of every dictionary `name`, in file order.
fn pairs(bytes: &[u8], name: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for d in all_below(&root(bytes), 0x36B3) {
        if d.get(0x36B4).map(Record::text).as_deref() != Some(name) {
            continue;
        }
        let mut key = String::new();
        for r in kids(d.get(0x36B5).expect("0x36b5")) {
            match r.tag {
                0x36B6 => key = r.text(),
                _ => out.push((key.clone(), r.to_bytes())),
            }
        }
    }
    out
}

/// The dictionaries `name` of the model.
fn named<'a>(m: &'a mut Model, name: &'a str) -> impl Iterator<Item = &'a mut Dictionary> {
    m.dictionaries
        .iter_mut()
        .flat_map(|a| &mut a.dictionaries)
        .filter(move |d| d.name == name)
}

fn set_first(m: &mut Model, dictionary: &str, key: &str, value: Value) {
    let d = named(m, dictionary).next().expect("the dictionary");
    let e = d.entries.iter_mut().find(|e| e.0 == key).expect("the key");
    e.1 = value;
}

fn value_of(m: &mut Model, dictionary: &str, key: &str) -> Value {
    let d = named(m, dictionary).next().expect("the dictionary");
    let e = d.entries.iter().find(|e| e.0 == key).expect("the key");
    e.1.clone()
}

// ------------------------------------------------------------ the witness

#[test]
fn the_witness_holds_twenty_entries_of_the_four_types() {
    let got = carried(&corpus_bytes(WITNESS));
    assert_eq!(got.len(), 20);
    for tag in TYPES {
        // Past the `0x38a4` header, the tag of the value record.
        let n = got
            .iter()
            .filter(|r| u16::from_le_bytes([r[6], r[7]]) == tag)
            .count();
        assert_eq!(n, 5, "{tag:#06x}");
    }
}

#[test]
fn a_rebuild_keeps_every_value_record_byte_for_byte() {
    let data = corpus_bytes(WITNESS);
    let want = carried(&data);
    let m = parse(&data);
    let out = to(&m, own_row(&m));
    assert_eq!(carried(&out), want);
    let again = parse(&out);
    assert_eq!(carried(&to(&again, own_row(&again))), want, "twice");
}

#[test]
fn an_edited_entry_is_written_and_the_others_stay_carried() {
    let data = corpus_bytes(WITNESS);
    let mut want = carried(&data);
    let mut m = parse(&data);
    let length = pairs(&data, "stage3")
        .into_iter()
        .find(|p| p.0 == "length")
        .expect("a length")
        .1;
    assert_eq!(value_of(&mut m, "stage3", "length"), Value::Nil);
    set_first(&mut m, "stage3", "length", Value::Int(5));
    let out = to(&m, own_row(&m));
    assert_eq!(
        value_of(&mut parse(&out), "stage3", "length"),
        Value::Int(5)
    );
    // One of the records equal to the edited one is gone, and no other.
    let at = want
        .iter()
        .position(|r| *r == length)
        .expect("among the twenty");
    want.remove(at);
    assert_eq!(carried(&out), want);
}

/// The fingerprint takes the dictionary's name.
#[test]
fn a_renamed_dictionary_gives_up_its_values() {
    let data = corpus_bytes(WITNESS);
    let mut m = parse(&data);
    named(&mut m, "stage3")
        .next()
        .expect("stage3")
        .name
        .push('x');
    let out = to(&m, own_row(&m));
    assert_eq!(carried(&out).len(), 16);
    assert_eq!(carried_in(&out, "stage3x"), 0);
}

fn carried_in(bytes: &[u8], name: &str) -> usize {
    let all = carried(bytes);
    pairs(bytes, name)
        .iter()
        .filter(|p| all.contains(&p.1))
        .count()
}

/// The stream container and a model built in code hold the value alone.
/// (Passes before the change.)
#[test]
fn a_stream_file_and_a_built_model_carry_no_value() {
    let m = parse(&corpus_bytes(WITNESS));
    let stream = StreamDocument::from_model(&m, Release::R2017)
        .unwrap()
        .write();
    assert!(carried(&write(&parse(&stream), Release::R2027).0).is_empty());

    let built = Model {
        dictionaries: vec![Attributes {
            owner: Owner::Model,
            dictionaries: vec![Dictionary {
                name: "built".to_string(),
                entries: vec![
                    ("nothing".to_string(), Value::Nil),
                    ("list".to_string(), Value::Array(vec![Value::Nil])),
                ],
                flag: 0,
            }],
        }],
        ..Default::default()
    };
    assert!(carried(&write(&built, Release::R2027).0).is_empty());
}

// ----------------------------------------------------------------- arrays

fn typed(tag: u16, bytes: Vec<u8>) -> Record {
    Record::kids(0x38A4, vec![Record::leaf(tag, bytes)])
}

fn array(items: Vec<Record>) -> Record {
    Record::kids(0x38A4, vec![Record::kids(0x38AE, items)])
}

fn int(i: i32) -> Record {
    typed(0x38A7, i.to_le_bytes().to_vec())
}

fn nil() -> Record {
    Record::empty(0x38A4)
}

fn floats(x: [f64; 3]) -> Vec<u8> {
    x.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn time() -> Record {
    typed(0x38AC, 1_700_000_000u32.to_le_bytes().to_vec())
}

fn length() -> Record {
    typed(0x38AF, 12.5f64.to_le_bytes().to_vec())
}

fn point(x: f64) -> Record {
    typed(0x38B4, floats([x, 2.0, 3.0]))
}

fn vector() -> Record {
    typed(0x38B5, floats([0.0, 0.0, 1.0]))
}

const NAME: &str = "typed";

/// (key, the value record of the file, the value the model reads).
fn entries() -> Vec<(&'static str, Record, Value)> {
    let nils = |n| Value::Array(vec![Value::Nil; n]);
    vec![
        ("points", array(vec![point(1.0), point(4.0)]), nils(2)),
        (
            "mixed",
            array(vec![int(3), point(1.0)]),
            Value::Array(vec![Value::Int(3), Value::Nil]),
        ),
        (
            "deep",
            array(vec![int(1), array(vec![vector()])]),
            Value::Array(vec![Value::Int(1), nils(1)]),
        ),
        (
            "each",
            array(vec![time(), length(), point(1.0), vector(), nil()]),
            nils(5),
        ),
        ("when", time(), Value::Nil),
        ("nothing", nil(), Value::Nil),
    ]
}

fn wanted() -> Vec<(String, Vec<u8>)> {
    entries()
        .into_iter()
        .map(|(k, r, _)| (k.to_string(), r.to_bytes()))
        .collect()
}

fn replace_values(r: &mut Record, filled: &mut usize) {
    let ours = r.tag == 0x36B3 && r.get(0x36B4).map(Record::text).as_deref() == Some(NAME);
    let Some(children) = r.children_mut() else {
        return;
    };
    if !ours {
        children.iter_mut().for_each(|k| replace_values(k, filled));
        return;
    }
    let list = children
        .iter_mut()
        .find(|k| k.tag == 0x36B5)
        .expect("0x36b5");
    let mut new = entries().into_iter();
    for k in list.children_mut().expect("values") {
        if k.tag == 0x38A4 {
            *k = new.next().expect("an entry").1;
            *filled += 1;
        }
    }
}

/// `box.skp` with the model dictionary `typed`.
fn fixture() -> Vec<u8> {
    let mut m = model(BOX);
    let dictionary = Dictionary {
        name: NAME.to_string(),
        entries: entries()
            .into_iter()
            .map(|(k, _, v)| (k.to_string(), v))
            .collect(),
        flag: 0,
    };
    match m.dictionaries.iter_mut().find(|a| a.owner == Owner::Model) {
        Some(a) => a.dictionaries.push(dictionary),
        None => m.dictionaries.push(Attributes {
            owner: Owner::Model,
            dictionaries: vec![dictionary],
        }),
    }
    let mut d = doc(&write(&m, Release::R2027).0);
    let mut tree = d.tree().expect("model.dat");
    let mut filled = 0;
    replace_values(&mut tree, &mut filled);
    assert_eq!(filled, entries().len());
    d.set_tree(&tree);
    d.write().unwrap()
}

#[test]
fn the_fixture_reads_the_arrays() {
    let file = fixture();
    assert_eq!(pairs(&file, NAME), wanted());
    let mut m = parse(&file);
    for (key, _, value) in entries() {
        assert_eq!(value_of(&mut m, NAME, key), value, "{key}");
    }
}

#[test]
fn an_array_of_points_round_trips() {
    let m = parse(&fixture());
    for target in [
        own_row(&m),
        ArchiveTarget::ByContent,
        ArchiveTarget::Release(Release::R2027),
    ] {
        let out = to(&m, target);
        assert_eq!(pairs(&out, NAME), wanted(), "{target:?}");
        let again = parse(&out);
        assert_eq!(
            pairs(&to(&again, own_row(&again)), NAME),
            wanted(),
            "{target:?}, twice"
        );
    }
}

#[test]
fn an_edited_array_is_written_from_the_model() {
    type Case = (&'static str, Value, Record);
    let cases: [Case; 3] = [
        (
            "mixed",
            Value::Array(vec![Value::Int(9), Value::Nil]),
            array(vec![int(9), nil()]),
        ),
        ("points", Value::Array(vec![Value::Nil]), array(vec![nil()])),
        ("when", Value::Int(2), int(2)),
    ];
    let file = fixture();
    for (key, value, record) in cases {
        let mut m = parse(&file);
        set_first(&mut m, NAME, key, value);
        let mut want = wanted();
        want.iter_mut().find(|w| w.0 == key).expect("the key").1 = record.to_bytes();
        assert_eq!(pairs(&to(&m, own_row(&m)), NAME), want, "{key}");
    }
}
