//! A writer's stack use does not grow with the depth of hand-built nesting,
//! and neither does `to_json`.
//!
//! Each case builds a chain of dictionaries, writes the model and drops it
//! on a thread of [`BUILD_STACK`] bytes, and does the writing on a thread of
//! [`WRITE_STACK`] bytes inside it. A stack overflow aborts the whole test
//! binary, so these tests are in a file of their own.

mod common;
mod written;

use common::model;
use skpwright::unstable::raw::{Attributes, RawModel as Model};
use skpwright::unstable::StreamDocument;
use skpwright::{Dictionary, Note, Owner, Release, Value};
use written::*;

/// Cloning or dropping the model needs this much.
const BUILD_STACK: usize = 256 << 20;
const WRITE_STACK: usize = 512 << 10;
/// The dictionaries below the top one.
const DEPTH: usize = 20_000;
/// The dictionaries of `box.skp` that release 3 counts as left out.
const BOX_DICTIONARIES: usize = 9;
/// The deepest level written.
const LIMIT: usize = 16;

fn deep_note(count: usize) -> String {
    format!("{count} nested dictionaries more than {LIMIT} levels deep are left out")
}

/// `n` dictionaries named `deep`, each inside the one before, the last
/// flagged.
fn chain(n: usize) -> Dictionary {
    let mut d = Dictionary::new("deep");
    d.flag = 1;
    d.entries = vec![("k".to_string(), Value::Int(1))];
    for _ in 1..n {
        let mut up = Dictionary::new("deep");
        up.children.push(d);
        d = up;
    }
    d
}

/// `box.skp` with a top dictionary of `owner` holding [`DEPTH`] levels.
fn with_chain(owner: Owner) -> Model {
    let mut m = model("2017/box.skp");
    let mut top = Dictionary::new("top");
    top.children.push(chain(DEPTH));
    add(&mut m, owner, top);
    m
}

fn add(m: &mut Model, owner: Owner, top: Dictionary) {
    match m.dictionaries.iter_mut().find(|a| a.owner == owner) {
        Some(a) => a.dictionaries.push(top),
        None => m.dictionaries.push(Attributes {
            owner,
            dictionaries: vec![top],
        }),
    }
}

/// Run `write` on the small stack with the model `build` makes; the model is
/// built and dropped on the large one.
fn on_small_stack(build: impl FnOnce() -> Model + Send, write: impl FnOnce(&Model) + Send) {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(BUILD_STACK)
            .spawn_scoped(s, || {
                let m = build();
                std::thread::scope(|s| {
                    std::thread::Builder::new()
                        .stack_size(WRITE_STACK)
                        .spawn_scoped(s, || write(&m))
                        .unwrap()
                        .join()
                        .unwrap();
                });
                drop(m);
            })
            .unwrap()
            .join()
            .unwrap();
    });
}

fn assert_noted(what: &str, notes: &[Note], count: usize) {
    let want = deep_note(count);
    assert_eq!(
        notes.iter().filter(|n| n.message() == want).count(),
        1,
        "{what}: {notes:?}"
    );
}

/// Write `m` to both containers: the chain's levels past the limit are
/// left out with their count.
fn writes_with_the_note(m: &Model, count: usize) {
    for r in [Release::R2017, Release::R2013] {
        let doc = StreamDocument::from_model_with(m, r, env()).unwrap();
        assert_noted(&format!("stream {r:?}"), doc.notes(), count);
    }
    assert_noted("archive 2027", &write(m, Release::R2027).1, count);
    let doc = skpwright::unstable::ArchiveDocument::from_model_with(m, env()).unwrap();
    assert_noted("archive by content", doc.notes(), count);
}

/// The levels of the chain that are past the limit: the top one is level 0.
const LEFT: usize = DEPTH - LIMIT;

#[test]
fn a_deep_chain_on_the_model_is_written_with_the_note() {
    on_small_stack(
        || with_chain(Owner::Model),
        |m| {
            writes_with_the_note(m, LEFT);
        },
    );
}

#[test]
fn a_deep_chain_on_a_material_is_written_with_the_note() {
    on_small_stack(
        || with_chain(Owner::Material(0)),
        |m| writes_with_the_note(m, LEFT),
    );
}

/// The file read holds blocks the writer may replay, so the chain added to
/// one of them is weighed against the block read.
#[test]
fn a_deep_chain_under_a_read_dictionary_is_written_with_the_note() {
    on_small_stack(
        || {
            let mut m = model("2027/attr-nested.skp");
            let outer = m
                .dictionaries
                .iter_mut()
                .filter(|a| a.owner == Owner::Model)
                .flat_map(|a| &mut a.dictionaries)
                .find(|d| d.name == "outer")
                .expect("outer");
            outer.children.push(chain(DEPTH));
            m
        },
        |m| {
            // The chain's first dictionary is at level 1.
            writes_with_the_note(m, LEFT);
        },
    );
}

/// A release without attributes counts every dictionary left out, and one
/// without the flag tail looks for flags through every level.
#[test]
fn a_deep_chain_is_written_to_the_older_releases() {
    on_small_stack(
        || with_chain(Owner::Layer(0)),
        |m| {
            let r6 = StreamDocument::from_model_with(m, Release::R6, env()).unwrap();
            assert!(
                r6.notes()
                    .iter()
                    .any(|n| n.message().contains("dictionary flags")),
                "{:?}",
                r6.notes()
            );
            assert_noted("stream R6", r6.notes(), LEFT);
            let r3 = StreamDocument::from_model_with(m, Release::R3, env()).unwrap();
            let note = r3
                .notes()
                .iter()
                .find(|n| {
                    n.message()
                        .starts_with("attribute dictionaries are not stored")
                })
                .unwrap_or_else(|| panic!("{:?}", r3.notes()))
                .message()
                .to_string();
            let count: usize = note
                .rsplit("; ")
                .next()
                .and_then(|t| t.split(' ').next())
                .and_then(|t| t.parse().ok())
                .unwrap_or_else(|| panic!("{note}"));
            // The file's own, the top one and the chain.
            assert_eq!(count, BOX_DICTIONARIES + 1 + DEPTH, "{note}");
        },
    );
}

#[test]
fn json_holds_every_level() {
    on_small_stack(
        || with_chain(Owner::Model),
        |m| {
            let json = m.to_json();
            assert_eq!(json.matches("\"name\":\"deep\"").count(), DEPTH);
            assert_eq!(json.matches("\"name\":\"top\"").count(), 1);
        },
    );
}

/// Every writing and reading call on a model whose caller nested a value or
/// a dictionary far past what any file holds (both built, and dropped, on
/// the large stack).
mod values_nested_by_the_caller {
    use super::{deep_note, BUILD_STACK, LIMIT, WRITE_STACK};
    use skpwright::{
        Dictionary, ErrorKind, FindingKind, Model, OwnerId, Release, Value, WriteOptions,
    };

    const LEVELS: usize = 100_000;

    fn run(dictionary: impl FnOnce() -> Dictionary + Send, check: impl FnOnce(&Model) + Send) {
        std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(BUILD_STACK)
                .spawn_scoped(s, || {
                    let mut m = Model::new();
                    m.set_attributes(OwnerId::Model, vec![dictionary()])
                        .unwrap();
                    std::thread::scope(|s| {
                        std::thread::Builder::new()
                            .stack_size(WRITE_STACK)
                            .spawn_scoped(s, || check(&m))
                            .unwrap()
                            .join()
                            .unwrap();
                    });
                    drop(m);
                })
                .unwrap()
                .join()
                .unwrap();
        });
    }

    fn reads(m: &Model) {
        let _ = m.validate();
        let _ = m.to_json();
        let _ = m.mesh_json();
        assert_eq!(m.attributes(OwnerId::Model).len(), 1);
    }

    #[test]
    #[ignore = "recursion over values a caller nests"]
    fn a_deep_array_is_refused_by_the_writers() {
        run(
            || {
                let mut v = Value::Int(7);
                for _ in 0..LEVELS {
                    v = Value::Array(vec![v]);
                }
                let mut d = Dictionary::new("a");
                d.entries = vec![("v".to_string(), v)];
                d
            },
            |m| {
                reads(m);
                assert!(m
                    .validate()
                    .iter()
                    .any(|f| f.kind == FindingKind::Unwritable));
                for release in [Release::R2017, Release::R2027] {
                    let e = m
                        .to_bytes(&WriteOptions::new().release(release))
                        .expect_err("written");
                    assert_eq!(e.kind(), ErrorKind::InvalidModel, "{release}: {e}");
                }
            },
        );
    }

    #[test]
    fn a_deep_dictionary_is_written_with_the_note() {
        run(
            || {
                let mut d = Dictionary::new("deep");
                for _ in 1..LEVELS {
                    let mut up = Dictionary::new("deep");
                    up.children.push(d);
                    d = up;
                }
                d
            },
            |m| {
                reads(m);
                for release in [Release::R2017, Release::R2027] {
                    let written = m.to_bytes(&WriteOptions::new().release(release)).unwrap();
                    let want = deep_note(LEVELS - 1 - LIMIT);
                    assert!(
                        written.notes.iter().any(|n| n.message() == want),
                        "{release}: {:?}",
                        written.notes
                    );
                }
            },
        );
    }
}
