//! Nesting (design A1). A stack overflow aborts the whole test binary, so
//! these are in a file of their own. `to_json` and the load run on a thread
//! of 512 KiB; models are built and dropped on a large one.
#![cfg(feature = "unstable")]

mod json_support;

use json_support::corpus_bytes;
use skpwright::unstable::raw::{Attributes, RawModel};
use skpwright::{
    Dictionary, ErrorKind, Model, Owner, OwnerId, Release, Value, WriteEnv, WriteOptions,
};

fn on_stack<T: Send>(size: usize, f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(size)
            .spawn_scoped(s, f)
            .unwrap()
            .join()
            .unwrap()
    })
}

const BIG: usize = 256 << 20;
const SMALL: usize = 512 << 10;

/// `levels` lists, one inside the other, around an integer.
fn array(levels: usize) -> Value {
    (0..levels).fold(Value::Int(1), |v, _| Value::Array(vec![v]))
}

/// A dictionary with 16 levels of dictionaries below it, the innermost
/// holding `value`.
fn tree(value: Value) -> Dictionary {
    let mut d = Dictionary::new("leaf");
    d.entries = vec![("k".to_string(), value)];
    for _ in 0..16 {
        let mut up = Dictionary::new("up");
        up.children.push(d);
        d = up;
    }
    d
}

/// The model the deepest file gives: what a read keeps of the deepest tree
/// and list a write takes.
fn deepest(release: Release) -> Model {
    let mut m = Model::parse(&corpus_bytes("2017/box.skp")).unwrap();
    // A stream file holds lists eight deep; a deeper one it leaves out.
    let lists = match release {
        Release::R2017 => 8,
        _ => 64,
    };
    m.set_attributes(OwnerId::Model, vec![tree(array(lists))])
        .unwrap();
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    Model::parse(&m.to_bytes(&options).unwrap().bytes).unwrap()
}

#[test]
fn the_deepest_model_a_file_holds_loads() {
    for release in [Release::R2017, Release::LATEST] {
        on_stack(BIG, || {
            let m = deepest(release);
            let (json, back) = on_stack(SMALL, || {
                let json = m.to_json();
                let back = Model::from_json(&json).map(|l| l.model);
                (json, back)
            });
            let back = back.unwrap_or_else(|e| panic!("{release:?}: {e}"));
            assert_eq!(back.to_json(), json);
            let held = |m: &Model| format!("{:?}", m.attributes(OwnerId::Model));
            assert_eq!(held(&back), held(&m));
            assert!(held(&m).contains("Array"), "{release:?}: no list is held");
        });
    }
}

/// The deepest the writers take: 16 levels of dictionaries below the top
/// one, and in the innermost 65 lists, one inside the other (64 arrays
/// around the innermost). One list more is refused, and one dictionary more
/// is left out with a note.
#[test]
fn the_deepest_model_the_writers_take_comes_back_from_its_json() {
    const LISTS: usize = 65;
    // The innermost value holds an array of its own, so that the leaf is as
    // deep as a leaf can be.
    let lists =
        |n: usize| (0..n).fold(Value::Vector([1.0, 2.0, 3.0]), |v, _| Value::Array(vec![v]));
    let built = |d: Dictionary| {
        let mut m = Model::new();
        m.set_attributes(OwnerId::Model, vec![d]).unwrap();
        m
    };
    let options = |release| {
        WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(0, 0))
    };
    let releases = [Release::R2017, Release::LATEST];
    on_stack(BIG, || {
        let m = built(tree(lists(LISTS)));
        let past_lists = built(tree(lists(LISTS + 1)));
        let mut deeper = Dictionary::new("top");
        deeper.children.push(tree(lists(1)));
        let past_dictionaries = built(deeper);
        for release in releases {
            let e = past_lists
                .to_bytes(&options(release).unchecked())
                .expect_err("one list more");
            assert_eq!(e.kind(), ErrorKind::InvalidModel, "{e}");
            let notes = past_dictionaries
                .to_bytes(&options(release).unchecked())
                .unwrap()
                .notes;
            assert!(
                notes
                    .iter()
                    .any(|n| n.message().contains("more than 16 levels deep")),
                "{notes:?}"
            );
        }

        let (json, back) = on_stack(SMALL, || {
            let json = m.to_json();
            let back = Model::from_json(&json).map(|l| l.model);
            (json, back)
        });
        let back = back.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back.to_json(), json);
        let held = |m: &Model| format!("{:?}", m.attributes(OwnerId::Model));
        assert_eq!(held(&back), held(&m));
        for release in releases {
            let written = |m: &Model| {
                let w = m.to_bytes(&options(release)).unwrap();
                (w.bytes, w.notes)
            };
            assert_eq!(written(&back), written(&m), "{release:?}");
        }
    });
}

/// The parser takes 127 nested arrays and objects. A list inside a list is a
/// bare array, so 117 of them below the outer list of an entry, with the
/// value inside them, take 127.
#[test]
fn text_nested_to_the_parsers_limit_loads_on_a_small_stack() {
    let inner = format!(
        "{}{{\"type\":\"int\",\"value\":1}}{}",
        "[".repeat(117),
        "]".repeat(117)
    );
    let value = format!(r#"{{"type":"array","value":[{inner}]}}"#);
    let text = format!(
        r#"{{"skpwright":{{"schema":1}},"attributes":[{{"owner":"model","dictionaries":
            [{{"name":"d","entries":[{{"key":"k","value":{value}}}]}}]}}]}}"#
    );
    on_stack(BIG, || {
        let loaded = on_stack(SMALL, || Model::from_json(&text));
        loaded.unwrap_or_else(|e| panic!("{e}"));
    });
}

#[test]
fn text_nested_deeper_is_refused_and_the_depth_named() {
    for n in [129, 100_000] {
        let text = format!("{}{}", "[".repeat(n), "]".repeat(n));
        let e = on_stack(SMALL, || Model::from_json(&text).map(drop)).expect_err("loaded");
        assert_eq!(e.kind(), ErrorKind::InvalidInput, "{e}");
        let message = e.to_string();
        assert!(
            ["128", "depth", "nest", "recursion"]
                .iter()
                .any(|w| message.contains(w)),
            "{message}"
        );
    }
}

#[test]
fn to_json_of_a_value_chain_of_100000_levels_returns() {
    const DEPTH: usize = 100_000;
    on_stack(BIG, || {
        let mut raw = RawModel::parse(&corpus_bytes("2017/box.skp")).unwrap();
        let mut d = Dictionary::new("chain");
        d.entries = vec![("k".to_string(), array(DEPTH))];
        raw.dictionaries.push(Attributes {
            owner: Owner::Model,
            dictionaries: vec![d],
        });
        let m = Model::from_raw(raw);
        let json = on_stack(SMALL, || m.to_json());
        // A list inside a list is a bare array.
        assert!(json.matches('[').count() >= DEPTH, "every level");
        assert!(json.contains("\"skpwright\""), "schema 1");
    });
}
