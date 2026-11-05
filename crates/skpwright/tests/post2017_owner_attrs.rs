//! Attribute dictionaries of the settings and lists SketchUp 2027 saves
//! (`corpus/2027/j-attr-*.skp`, each the box model plus one dictionary
//! "d" with the entry "k" = "v" ("x" for the scene) on one owner): they
//! read onto their owner, and a model written and read back keeps them.

use std::path::PathBuf;

use skpwright::{Document, Model, Owner, Release, StreamDocument, Value, WriteEnv};

const CASES: [(&str, Owner, &str); 8] = [
    ("j-attr-style", Owner::CurrentStyle, "v"),
    ("j-attr-axes", Owner::Axes, "v"),
    ("j-attr-shadow", Owner::ShadowInfo, "v"),
    ("j-attr-linestyle", Owner::LineStyle(0), "v"),
    ("j-attr-pagerendering", Owner::SceneRendering(0), "v"),
    ("j-attr-folder", Owner::LayerFolder(0), "v"),
    ("j-attr-hatch", Owner::HatchPattern(0), "v"),
    ("j-attr-page", Owner::Scene(0), "x"),
];

fn model(name: &str) -> Model {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/2027")
        .join(format!("{name}.skp"));
    Model::parse(&std::fs::read(path).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The settings-and-lists owners among the model's dictionaries.
fn settings_owners(m: &Model) -> Vec<Owner> {
    m.dictionaries
        .iter()
        .map(|a| a.owner)
        .filter(|o| {
            matches!(
                o,
                Owner::CurrentStyle
                    | Owner::Axes
                    | Owner::ShadowInfo
                    | Owner::LineStyle(_)
                    | Owner::Scene(_)
                    | Owner::SceneRendering(_)
                    | Owner::LayerFolder(_)
                    | Owner::HatchPattern(_)
            )
        })
        .collect()
}

fn holds(m: &Model, owner: Owner, value: &str) -> bool {
    m.dictionaries.iter().any(|a| {
        a.owner == owner
            && a.dictionaries.iter().any(|d| {
                d.name == "d" && d.entries == [("k".to_string(), Value::Text(value.into()))]
            })
    })
}

#[test]
fn each_owner_holds_its_dictionary() {
    for (name, owner, value) in CASES {
        let m = model(name);
        assert!(holds(&m, owner, value), "{name}: {owner:?}");
        assert_eq!(settings_owners(&m), [owner], "{name}");
    }
}

#[test]
fn written_and_read_back_they_stay() {
    for (name, owner, value) in CASES {
        let m = model(name);
        let bytes = Document::from_model_with(
            &m,
            WriteEnv {
                unix_time: 1_700_000_000,
                seed: 7,
            },
        )
        .unwrap()
        .write()
        .unwrap();
        let back = Model::parse(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            holds(&back, owner, value),
            "{name} after a write: {owner:?}"
        );
        assert_eq!(settings_owners(&back), [owner], "{name} after a write");
    }
}

#[test]
fn the_stream_container_notes_what_it_cannot_hold() {
    for (name, _, _) in CASES {
        let doc = StreamDocument::from_model(&model(name), Release::R2017).unwrap();
        assert!(
            doc.notes().iter().any(|n| n.contains("dictionary sets of")),
            "{name}: {:?}",
            doc.notes()
        );
    }
}
