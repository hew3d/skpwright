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

/// The walk of a refused file stops at its cap in whatever class nests, not
/// only in the dictionaries. Here texts, each the last step of the instance
/// path of the one before, which takes the most stack of any.
#[test]
fn nested_texts_stop_the_walk_at_its_cap() {
    const LEVELS: usize = 500;
    let file = std::thread::Builder::new()
        .stack_size(BUILD_STACK)
        .spawn(|| {
            let mut m = skpwright::Model::new();
            let anchor = skpwright::Anchor::Point([0.0; 3]);
            m.add_text(
                skpwright::Entities::Root,
                "x",
                anchor,
                skpwright::TextData::default(),
            )
            .unwrap();
            let options = skpwright::WriteOptions::new().release(Release::R2017);
            m.to_bytes(&options).unwrap().bytes
        })
        .unwrap()
        .join()
        .unwrap();
    let name = b"\x05\x00CText";
    let at = file.windows(name.len()).position(|w| w == name).unwrap() - 4;
    let mut open = file[at..at + 4 + name.len()].to_vec();
    // No attributes, no id, the drawing base, no font, the position on the
    // screen, the anchor with neither entity, and a path of one step.
    open.extend([0; 2 + 1 + 10 + 2 + 16 + 8 + 24 + 2 + 2]);
    open.extend(1u32.to_le_bytes());
    let mut nested = file[..at].to_vec();
    nested.extend(open.repeat(LEVELS));
    nested.extend(&file[at..]);
    std::thread::Builder::new()
        .stack_size(WRITE_STACK)
        .spawn(move || {
            let read = skpwright::Model::parse(&nested).unwrap();
            assert!(
                read.diagnostics().iter().any(|d| matches!(
                    d,
                    skpwright::Diagnostic::ContinuousFallback { detail, .. }
                        if detail == "<recursion limit>"
                )),
                "{:?}",
                read.diagnostics()
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

/// The census and the ledger of a file whose XML nests elements of
/// different names, which each hold the next.
#[test]
fn nested_xml_is_listed_to_a_limit() {
    let file = common::corpus_bytes("2027/g-pbr-full.skp");
    let mut doc = skpwright::unstable::ArchiveDocument::open(&file).unwrap();
    let xml: String = (0..5000).map(|k| format!("<e{k}>")).collect();
    let end: String = (0..5000).rev().map(|k| format!("</e{k}>")).collect();
    doc.set_entry("materials/PbrFull/deep.xml", (xml + &end).into_bytes());
    let file = doc.write().unwrap();
    std::thread::Builder::new()
        .stack_size(WRITE_STACK)
        .spawn(move || {
            let leaves = skpwright::unstable::census::leaves(&file).unwrap();
            let deeper = |l: &&skpwright::unstable::census::Leaf| l.path.ends_with("#deeper");
            assert_eq!(leaves.iter().filter(deeper).count(), 1);
            let mut ledger = skpwright::unstable::undecoded::Ledger::default();
            ledger.add("deep", &file).unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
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
        run_on(Model::new, dictionary, check);
    }

    fn run_on(
        model: impl FnOnce() -> Model + Send,
        dictionary: impl FnOnce() -> Dictionary + Send,
        check: impl FnOnce(&Model) + Send,
    ) {
        std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(BUILD_STACK)
                .spawn_scoped(s, || {
                    let mut m = model();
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

    fn array(levels: usize) -> Value {
        (0..levels).fold(Value::Int(7), |v, _| Value::Array(vec![v]))
    }

    fn holding(v: Value) -> Dictionary {
        let mut d = Dictionary::new("a");
        d.entries = vec![("v".to_string(), v)];
        d
    }

    /// The deepest array a write takes, on the model and in the XML of a
    /// material, and one level more.
    #[test]
    fn arrays_are_written_to_the_limit() {
        const ARRAYS: usize = 65;
        super::on_small_stack(
            || {
                let mut m = super::model("2017/box.skp");
                for owner in [super::Owner::Model, super::Owner::Material(0)] {
                    super::add(&mut m, owner, holding(array(ARRAYS)));
                }
                m
            },
            |raw| {
                let m = Model::from_raw(raw.clone());
                assert!(!unwritable(&m));
                for release in [Release::R3, Release::R7, Release::R2017, Release::R2027] {
                    m.to_bytes(&WriteOptions::new().release(release)).unwrap();
                }
            },
        );
        for at in [0, 16] {
            let make = move || {
                let mut d = holding(array(ARRAYS + 1));
                for _ in 0..at {
                    let mut up = Dictionary::new("up");
                    up.children.push(d);
                    d = up;
                }
                d
            };
            run(make, |m| {
                assert!(unwritable(m));
                let options = WriteOptions::new().unchecked();
                let e = m.to_bytes(&options).expect_err("written");
                assert_eq!(e.kind(), ErrorKind::InvalidModel, "{e}");
            });
        }
    }

    /// What lies past the nesting limit is left out, whatever it holds.
    #[test]
    fn an_array_in_a_dictionary_left_out_is_no_fault() {
        run(
            || {
                (0..LIMIT + 1).fold(holding(array(LEVELS)), |d, _| {
                    let mut up = Dictionary::new("up");
                    up.children.push(d);
                    up
                })
            },
            |m| {
                reads(m);
                assert!(!unwritable(m));
                for release in [Release::R2017, Release::R2027] {
                    let written = m.to_bytes(&WriteOptions::new().release(release)).unwrap();
                    assert!(written.notes.iter().any(|n| n.message() == deep_note(1)));
                }
            },
        );
    }

    /// The first element of a wide array is not the deepest.
    #[test]
    fn a_deep_array_after_shallow_ones_is_found() {
        run(
            || {
                holding(Value::Array(vec![
                    array(2),
                    Value::Nil,
                    array(65),
                    array(1),
                ]))
            },
            |m| assert!(unwritable(m)),
        );
        run(
            || holding(Value::Array(vec![array(64); 100])),
            |m| assert!(!unwritable(m)),
        );
    }

    /// `g-pbr-full.skp` with a texture slot at an entry of another material's
    /// folder.
    fn with_slot_path() -> Vec<u8> {
        const FOLDER: &str = "materials/PbrFull/";
        let file = super::common::corpus_bytes("2027/g-pbr-full.skp");
        let mut doc = skpwright::unstable::ArchiveDocument::open(&file).unwrap();
        let (own, name) = ("./tex.png", "materials/Default/other.png");
        let image = doc.entry(&format!("{FOLDER}tex.png")).unwrap().to_vec();
        let entry = format!("{FOLDER}material.xml");
        let xml = String::from_utf8(doc.entry(&entry).unwrap().to_vec()).unwrap();
        let other = xml.replacen(&format!("path=\"{own}\""), &format!("path=\"{name}\""), 1);
        assert_ne!(xml, other);
        doc.set_entry(&entry, other.into_bytes());
        doc.set_entry(name, image);
        doc.write().unwrap()
    }

    /// The check of a model that holds images by slot path copies it where a
    /// path follows its material: the dictionaries are cut first.
    #[test]
    fn a_deep_dictionary_is_checked_beside_slot_paths() {
        run_on(
            || {
                let mut m = Model::parse(&with_slot_path()).unwrap();
                let all: Vec<_> = m.materials().collect();
                for (k, id) in all.into_iter().enumerate() {
                    m.material_mut(id)
                        .unwrap()
                        .set_name(&format!("renamed {k}"))
                        .unwrap();
                }
                m
            },
            || super::chain(super::DEPTH),
            |m| {
                assert!(!unwritable(m));
                m.to_bytes(&WriteOptions::new().release(Release::R2027))
                    .unwrap();
            },
        );
    }

    /// Every form of a value, with arrays among them, as the JSON holds it.
    #[test]
    fn json_of_nested_arrays_keeps_its_form() {
        let v = Value::Array(vec![
            Value::Int(1),
            Value::Array(vec![]),
            Value::Array(vec![Value::Bool(true), Value::Array(vec![Value::Nil])]),
            Value::Text("x".into()),
        ]);
        let mut raw = super::model("2017/box.skp");
        super::add(&mut raw, super::Owner::Model, holding(v));
        let want = r#"["v",["array",[["int",1],["array",[]],["array",[["bool",true],["array",[["nil"]]]]],["text","x"]]]]"#;
        assert!(raw.to_json().contains(want));
    }

    fn unwritable(m: &Model) -> bool {
        m.validate()
            .iter()
            .any(|f| f.kind == FindingKind::Unwritable)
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
