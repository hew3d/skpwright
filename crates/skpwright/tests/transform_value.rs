//! `Value::Transform`: the attribute value of stream type `0x14` (13
//! doubles; candidate, one file). Built in code, since the one file that
//! holds it cannot be committed (its license): a model with a `Transform`
//! entry in a dictionary `Paste` is written as releases 8 and 2017,
//! verified by the grammar and read back equal; below release 8 and in the
//! 2026 container the entry is left out and counted in the notes.

mod common;
mod written;

use common::model;
use skpwright::unstable::raw::{Attributes, RawModel as Model};
use skpwright::unstable::StreamDocument;
use skpwright::{Dictionary, Note, Owner, Release, Value};
use written::{env, write};

/// Nine matrix values, three of translation and a scalar, each told apart
/// and none an identity, so that an order that is not the stored one shows.
const T: [f64; 13] = [
    0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.5, -2.25, 3.125, 0.5,
];

/// The entries of the dictionary `Paste` of the tests: a lone transform,
/// one that is not, a transform among other values of an array, and a
/// child dictionary that holds a transform and an integer.
fn paste() -> Dictionary {
    Dictionary {
        name: "Paste".into(),
        entries: vec![
            ("Transform".into(), Value::Transform(T)),
            ("Keep".into(), Value::Int(5)),
            (
                "Mix".into(),
                Value::Array(vec![
                    Value::Double(1.0),
                    Value::Transform(T),
                    Value::Double(2.0),
                ]),
            ),
        ],
        flag: 0,
        children: vec![Dictionary {
            name: "Inner".into(),
            entries: vec![
                ("Transform".into(), Value::Transform(T)),
                ("Keep".into(), Value::Int(6)),
            ],
            flag: 0,
            children: Vec::new(),
        }],
    }
}

fn with_transform(rel: &str) -> Model {
    let mut m = model(rel);
    match m.dictionaries.iter_mut().find(|a| a.owner == Owner::Model) {
        Some(a) => a.dictionaries.push(paste()),
        None => m.dictionaries.push(Attributes {
            owner: Owner::Model,
            dictionaries: vec![paste()],
        }),
    }
    m
}

/// The dictionary `Paste` of the model.
fn pasted(m: &Model) -> &Dictionary {
    m.dictionaries
        .iter()
        .flat_map(|a| &a.dictionaries)
        .find(|d| d.name == "Paste")
        .expect("the dictionary Paste")
}

fn entry<'a>(d: &'a Dictionary, key: &str) -> Option<&'a Value> {
    d.entries.iter().find(|e| e.0 == key).map(|e| &e.1)
}

/// What a write leaves of `paste()` where it cannot hold a transform:
/// the other entries as they were, the transform out of every place it
/// stood, and the rest of the array.
fn assert_left_out(back: &Model, what: &str) {
    let p = pasted(back);
    assert_eq!(entry(p, "Transform"), None, "{what}");
    assert_eq!(entry(p, "Keep"), Some(&Value::Int(5)), "{what}");
    assert_eq!(
        entry(p, "Mix"),
        Some(&Value::Array(vec![Value::Double(1.0), Value::Double(2.0)])),
        "{what}: the array loses the transform only"
    );
    assert_eq!(p.children.len(), 1, "{what}");
    assert_eq!(entry(&p.children[0], "Transform"), None, "{what}");
    assert_eq!(
        entry(&p.children[0], "Keep"),
        Some(&Value::Int(6)),
        "{what}"
    );
}

/// The number the notes of a write count under `what`, summed.
fn counted(notes: &[Note], what: &str) -> usize {
    notes
        .iter()
        .filter(|n| n.message().contains(what))
        .map(|n| {
            n.message()
                .split(' ')
                .next()
                .unwrap()
                .parse::<usize>()
                .unwrap()
        })
        .sum()
}

/// What the stream writer's notes count what it cannot hold under.
const STREAM_LOST: &str = "values or array elements the release cannot hold";
/// The same for the 2026 container.
const ARCHIVE_LOST: &str = "dictionary values are of types the 2026 container";

#[test]
fn a_transform_value_is_written_at_releases_8_and_2017_and_read_back_equal() {
    for (rel, release) in [("8/box.skp", Release::R8), ("2017/box.skp", Release::R2017)] {
        let m = with_transform(rel);
        let plain = StreamDocument::from_model_with(&model(rel), release, env()).unwrap();
        let doc = StreamDocument::from_model_with(&m, release, env())
            .unwrap_or_else(|e| panic!("{release:?}: {e}"));
        doc.verify()
            .unwrap_or_else(|e| panic!("{release:?}: verify: {e}"));
        let back = Model::parse(&doc.write()).unwrap();
        let (p, want) = (pasted(&back), paste());
        assert_eq!(p.entries, want.entries, "{release:?}");
        assert_eq!(p.children[0].entries, want.children[0].entries);
        assert_eq!(doc.notes(), plain.notes(), "{release:?}: nothing is lost");
    }
}

#[test]
fn a_transform_value_is_left_out_below_release_8_and_counted() {
    let base = model("7/box.skp");
    let m = with_transform("7/box.skp");
    let plain = StreamDocument::from_model_with(&base, Release::R7, env()).unwrap();
    let doc = StreamDocument::from_model_with(&m, Release::R7, env()).unwrap();
    doc.verify().unwrap();
    assert_left_out(&Model::parse(&doc.write()).unwrap(), "release 7");
    // Three transforms: the entry, the array element and the child's entry.
    assert_eq!(
        counted(doc.notes(), STREAM_LOST) - counted(plain.notes(), STREAM_LOST),
        3,
        "{:?} against {:?}",
        doc.notes(),
        plain.notes()
    );
}

#[test]
fn a_transform_value_is_left_out_of_the_2026_container_and_counted() {
    let base = model("2026/box.skp");
    let m = with_transform("2026/box.skp");
    let (_, plain) = write(&base, Release::R2027);
    let (bytes, notes) = write(&m, Release::R2027);
    assert_left_out(&Model::parse(&bytes).unwrap(), "2026 container");
    assert_eq!(
        counted(&notes, ARCHIVE_LOST) - counted(&plain, ARCHIVE_LOST),
        3,
        "{notes:?} against {plain:?}"
    );
}

#[test]
fn the_json_of_a_transform_value_is_the_tag_and_13_numbers() {
    let m = with_transform("2017/box.skp");
    let found = common::json_transforms(&m.to_json());
    // The entry, the array element and the child's entry.
    assert_eq!(found.len(), 3, "{found:?}");
    for numbers in found {
        assert_eq!(numbers, T);
    }
}
