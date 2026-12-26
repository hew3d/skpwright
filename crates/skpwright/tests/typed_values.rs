//! §16.8: the value records `0x38ac` (time), `0x38af` (eight bytes),
//! `0x38b4` (vector) and `0x38b5` (direction) read as their `Value`
//! variants, alone or in an array, and are written from the model in both
//! containers.
//! `corpus/2025/attribute_bool_time_2025.skp` holds twenty such entries;
//! no committed file holds one inside an array, so those are added to
//! `2026/box.skp` through `Document`.

mod common;
mod written;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::{Attributes, RawModel as Model};
use skpwright::unstable::{ArchiveTarget, Build, Record, StreamDocument};
use skpwright::{Dictionary, Owner, Release, Value};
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
    assert_eq!(value_of(&mut m, "stage3", "length"), value_in(&length));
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

/// The values are the model's, so the name of the dictionary does not
/// matter to them.
#[test]
fn a_renamed_dictionary_keeps_its_values() {
    let data = corpus_bytes(WITNESS);
    let mut m = parse(&data);
    named(&mut m, "stage3")
        .next()
        .expect("stage3")
        .name
        .push('x');
    let out = to(&m, own_row(&m));
    assert_eq!(carried(&out), carried(&data));
    assert_eq!(carried_in(&out, "stage3x"), 4);
}

fn carried_in(bytes: &[u8], name: &str) -> usize {
    let all = carried(bytes);
    pairs(bytes, name)
        .iter()
        .filter(|p| all.contains(&p.1))
        .count()
}

/// A stream file written from the witness holds the values, so the
/// 2026-container file written from it holds the witness's records. A
/// built model without them gets none.
#[test]
fn a_stream_file_keeps_the_values_and_a_built_nil_gains_none() {
    let data = corpus_bytes(WITNESS);
    let stream = StreamDocument::from_model(&parse(&data), Release::R2017)
        .unwrap()
        .write();
    let sorted = |mut v: Vec<Vec<u8>>| {
        v.sort();
        v
    };
    assert_eq!(
        sorted(carried(&write(&parse(&stream), Release::R2027).0)),
        sorted(carried(&data))
    );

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
                children: Vec::new(),
            }],
        }],
        ..Default::default()
    };
    assert!(carried(&write(&built, Release::R2027).0).is_empty());
}

// ------------------------------------------------------ the values read

/// The value a `0x38a4` record of one of the four types holds, from the
/// record's bytes: two headers of six bytes, then the payload.
fn value_in(record: &[u8]) -> Value {
    let tag = u16::from_le_bytes([record[6], record[7]]);
    let b = &record[12..];
    let three =
        || std::array::from_fn(|i| f64::from_le_bytes(b[8 * i..8 * i + 8].try_into().unwrap()));
    match tag {
        0x38AC => Value::Time(u32::from_le_bytes(b.try_into().unwrap())),
        0x38AF => Value::Bytes8(b.try_into().unwrap()),
        0x38B4 => Value::Vector(three()),
        0x38B5 => Value::Direction(three()),
        _ => panic!("{tag:#06x} is not one of the four types"),
    }
}

/// The witness's keys of the four types, in the order of [`TYPES`].
const KEYS: [&str; 4] = ["timestamp", "length", "point", "vector"];

/// The four values of each `stage3` dictionary of `m`, by owner.
fn stage3_values(m: &Model) -> Vec<(Owner, Vec<Value>)> {
    let mut out: Vec<(Owner, Vec<Value>)> = m
        .dictionaries
        .iter()
        .flat_map(|a| a.dictionaries.iter().map(move |d| (a.owner, d)))
        .filter(|(_, d)| d.name == "stage3")
        .map(|(owner, d)| {
            let values = KEYS
                .iter()
                .map(|key| {
                    let e = d.entries.iter().find(|e| e.0 == *key);
                    e.unwrap_or_else(|| panic!("{owner:?}: {key}")).1.clone()
                })
                .collect();
            (owner, values)
        })
        .collect();
    out.sort_by_key(|x| format!("{:?}", x.0));
    out
}

/// What the witness's records hold under the four keys.
fn witness_values() -> Vec<Value> {
    let records = pairs(&corpus_bytes(WITNESS), "stage3");
    KEYS.iter()
        .zip(TYPES)
        .map(|(key, tag)| {
            let r = &records.iter().find(|p| p.0 == *key).expect("the key").1;
            assert_eq!(u16::from_le_bytes([r[6], r[7]]), tag, "{key}");
            value_in(r)
        })
        .collect()
}

#[test]
fn the_witness_reads_as_times_bytes_vectors_and_directions() {
    let got = stage3_values(&parse(&corpus_bytes(WITNESS)));
    assert_eq!(got.len(), 5, "twenty values, four to a dictionary");
    let want = witness_values();
    for (owner, values) in got {
        assert_eq!(values, want, "{owner:?}");
    }
}

#[test]
fn json_shows_the_four_types() {
    let json = parse(&corpus_bytes(WITNESS)).to_json();
    for (key, kind) in KEYS.iter().zip(["time", "bytes", "vector", "direction"]) {
        let shown = format!("[\"{key}\",[\"{kind}\",");
        assert!(json.contains(&shown), "{shown} is not in the JSON");
    }
}

#[test]
fn a_stream_write_keeps_the_values_without_a_note() {
    let m = parse(&corpus_bytes(WITNESS));
    let want = stage3_values(&m);
    assert_eq!(want.len(), 5);
    for release in [Release::R2013, Release::R2017, Release::R2020] {
        let doc = StreamDocument::from_model(&m, release).unwrap();
        let notes: Vec<_> = doc
            .notes()
            .iter()
            .filter(|n| n.message().contains("dictionar"))
            .collect();
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
        let got = stage3_values(&parse(&doc.write()));
        for (owner, values) in &got {
            assert_eq!(values, &witness_values(), "{release:?}, {owner:?}");
        }
        assert_eq!(got.len(), want.len(), "{release:?}");
    }
}

/// The values and record payloads a SketchUp web-app save holds for a 2017
/// file with one entry of each type.
fn probe() -> [(&'static str, Value, u16, Vec<u8>); 4] {
    let length = 123.5f64.to_le_bytes();
    [
        (
            "probe_time",
            Value::Time(1_024_666_200),
            0x38AC,
            1_024_666_200u32.to_le_bytes().to_vec(),
        ),
        (
            "probe_length",
            Value::Bytes8(length),
            0x38AF,
            length.to_vec(),
        ),
        (
            "probe_vector",
            Value::Vector([1.5, 2.5, 3.5]),
            0x38B4,
            floats([1.5, 2.5, 3.5]),
        ),
        (
            "probe_direction",
            Value::Direction([0.6, 0.0, 0.8]),
            0x38B5,
            floats([0.6, 0.0, 0.8]),
        ),
    ]
}

/// Each value alone and all four in an array, through the stream container
/// into the 2026 container.
#[test]
fn stream_values_are_written_as_their_records() {
    let mut entries: Vec<(String, Value)> = probe()
        .iter()
        .map(|p| (p.0.to_string(), p.1.clone()))
        .collect();
    entries.push((
        "probe_list".to_string(),
        Value::Array(probe().iter().map(|p| p.1.clone()).collect()),
    ));
    let mut records: Vec<(String, Vec<u8>)> = probe()
        .iter()
        .map(|p| (p.0.to_string(), typed(p.2, p.3.clone()).to_bytes()))
        .collect();
    records.push((
        "probe_list".to_string(),
        array(probe().iter().map(|p| typed(p.2, p.3.clone())).collect()).to_bytes(),
    ));

    let mut m = model(BOX);
    m.dictionaries = vec![Attributes {
        owner: Owner::Model,
        dictionaries: vec![Dictionary {
            name: "probe_model".to_string(),
            entries: entries.clone(),
            flag: 0,
            children: Vec::new(),
        }],
    }];
    let stream = StreamDocument::from_model(&m, Release::R2017)
        .unwrap()
        .write();
    let mut read = parse(&stream);
    for (key, value) in &entries {
        assert_eq!(&value_of(&mut read, "probe_model", key), value, "{key}");
    }
    for release in [Release::R2021, Release::R2027] {
        let (out, notes) = write(&read, release);
        let notes: Vec<_> = notes
            .iter()
            .filter(|n| n.message().contains("dictionar"))
            .collect();
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
        let mut got = pairs(&out, "probe_model");
        got.sort();
        let mut want = records.clone();
        want.sort();
        assert_eq!(got, want, "{release:?}");
        let mut again = parse(&out);
        for (key, value) in &entries {
            assert_eq!(&value_of(&mut again, "probe_model", key), value, "{key}");
        }
    }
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
    let time_value = Value::Time(1_700_000_000);
    let length_value = Value::Bytes8(12.5f64.to_le_bytes());
    let point_value = |x| Value::Vector([x, 2.0, 3.0]);
    let vector_value = Value::Direction([0.0, 0.0, 1.0]);
    vec![
        (
            "points",
            array(vec![point(1.0), point(4.0)]),
            Value::Array(vec![point_value(1.0), point_value(4.0)]),
        ),
        (
            "mixed",
            array(vec![int(3), point(1.0)]),
            Value::Array(vec![Value::Int(3), point_value(1.0)]),
        ),
        (
            "deep",
            array(vec![int(1), array(vec![vector()])]),
            Value::Array(vec![
                Value::Int(1),
                Value::Array(vec![vector_value.clone()]),
            ]),
        ),
        (
            "each",
            array(vec![time(), length(), point(1.0), vector(), nil()]),
            Value::Array(vec![
                time_value.clone(),
                length_value,
                point_value(1.0),
                vector_value,
                Value::Nil,
            ]),
        ),
        ("when", time(), time_value),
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

/// `box.skp` with the model dictionary `typed`: written with a nil at each
/// key, then each nil replaced by the record under test.
fn fixture() -> Vec<u8> {
    let mut m = model(BOX);
    let dictionary = Dictionary {
        name: NAME.to_string(),
        entries: entries()
            .into_iter()
            .map(|(k, _, _)| (k.to_string(), Value::Nil))
            .collect(),
        flag: 0,
        children: Vec::new(),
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

/// Give the first value record of the first dictionary pairs list `r`
/// holds a type no reader knows; true when one was found.
fn make_unknown(r: &mut Record) -> bool {
    if r.tag == 0x36B5 {
        let list = r.children_mut().expect("pairs");
        let at = list.iter().position(|k| k.tag == 0x38A4).expect("a value");
        list[at] = Record::kids(0x38A4, vec![Record::leaf(0x38FE, vec![1, 2, 3])]);
        return true;
    }
    r.children_mut()
        .is_some_and(|kids| kids.iter_mut().any(make_unknown))
}

/// A value of a type the reader does not take reads as nil and is
/// reported, but it is no desync: the walk is whole.
#[test]
fn an_unread_value_is_reported_and_is_no_desync() {
    let mut d = doc(&corpus_bytes(WITNESS));
    let mut tree = d.tree().unwrap();
    assert!(make_unknown(&mut tree));
    d.set_tree(&tree);
    let m = parse(&d.write().unwrap());
    let unread: Vec<_> = m
        .diagnostics
        .iter()
        .filter(|x| matches!(x, skpwright::Diagnostic::UnreadValue { .. }))
        .collect();
    assert_eq!(unread.len(), 1, "{:?}", m.diagnostics);
    assert!(
        !m.diagnostics.iter().any(|x| x.is_desync()),
        "{:?}",
        m.diagnostics
    );
}
