//! Attribute dictionaries of the settings and lists SketchUp 2027 saves
//! (`corpus/2027/j-attr-*.skp` and `n-attr-*.skp`, each the box model
//! plus one dictionary "d" with the entry "k" = "v" ("x" for the scene)
//! on one owner): they read onto their owner, and a model written and
//! read back keeps them, in both containers where the release holds the
//! owner (`corpus/2019` and `corpus/2020` `settings-dictionaries.skp`).

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, StreamDocument};
use skpwright::{Owner, Release, Value, WriteEnv};

const CASES: [(&str, Owner, &str); 19] = [
    ("j-attr-style", Owner::CurrentStyle, "v"),
    ("j-attr-axes", Owner::Axes, "v"),
    ("j-attr-shadow", Owner::ShadowInfo, "v"),
    ("j-attr-linestyle", Owner::LineStyle(0), "v"),
    ("j-attr-pagerendering", Owner::SceneRendering(0), "v"),
    ("j-attr-folder", Owner::LayerFolder(0), "v"),
    ("j-attr-hatch", Owner::HatchPattern(0), "v"),
    ("j-attr-page", Owner::Scene(0), "x"),
    ("n-attr-style-entry", Owner::Style(0), "v"),
    ("n-attr-page-shadow", Owner::SceneShadowInfo(0), "v"),
    ("n-attr-page-axes", Owner::SceneAxes(0), "v"),
    ("n-attr-materials", Owner::Materials, "v"),
    ("n-attr-layers", Owner::Layers, "v"),
    ("n-attr-definitions", Owner::Definitions, "v"),
    ("n-attr-pages", Owner::Scenes, "v"),
    ("n-attr-styles", Owner::Styles, "v"),
    ("n-attr-linestyles", Owner::LineStyles, "v"),
    ("n-attr-hatchpatterns", Owner::HatchPatterns, "v"),
    ("n-attr-environments", Owner::Environments, "v"),
];

/// Whether a stream file of `release` holds the dictionaries of `owner`.
fn stream_holds(owner: Owner, release: Release) -> bool {
    match owner {
        Owner::Definitions
        | Owner::HatchPatterns
        | Owner::Environments
        | Owner::HatchPattern(_) => false,
        Owner::LineStyles | Owner::LineStyle(_) => release >= Release::R2019,
        Owner::LayerFolder(_) => release >= Release::R2020,
        _ => true,
    }
}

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
                    | Owner::Style(_)
                    | Owner::SceneShadowInfo(_)
                    | Owner::SceneAxes(_)
                    | Owner::Materials
                    | Owner::Layers
                    | Owner::Definitions
                    | Owner::Scenes
                    | Owner::Styles
                    | Owner::LineStyles
                    | Owner::HatchPatterns
                    | Owner::Environments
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
        let bytes = Document::from_model_with(&m, WriteEnv::new(1_700_000_000, 7))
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
fn a_stream_release_keeps_what_it_holds_and_notes_the_rest() {
    for (name, owner, value) in CASES {
        let m = model(name);
        for release in [Release::R2017, Release::R2019, Release::R2020] {
            let doc = StreamDocument::from_model(&m, release).unwrap();
            let noted = doc
                .notes()
                .iter()
                .any(|n| n.contains("dictionary sets of lists or settings"));
            let back = Model::parse(&doc.write()).unwrap();
            let what = format!("{name} as {}", release.number());
            if stream_holds(owner, release) {
                assert!(!noted, "{what}: {:?}", doc.notes());
                assert!(holds(&back, owner, value), "{what}: {owner:?}");
                assert_eq!(settings_owners(&back), [owner], "{what}");
            } else {
                assert!(noted, "{what}: {:?}", doc.notes());
                assert!(settings_owners(&back).is_empty(), "{what}");
            }
        }
    }
}

/// Every settings and list owner of the stream container, from SketchUp
/// 2027's 2019 and 2020 saves of one box model with a dictionary on each:
/// the stream reads the owners the 2026 save of that model holds, apart
/// from what the release has no record for.
#[test]
fn the_stream_reads_every_owner_it_holds() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let owners = |rel: &str| -> Vec<(Owner, String)> {
        let m = Model::read(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let mut v: Vec<(Owner, String)> = settings_owners(&m)
            .into_iter()
            .map(|o| {
                let a = m.dictionaries.iter().find(|a| a.owner == o).unwrap();
                let Value::Text(t) = &a.dictionaries[0].entries[0].1 else {
                    panic!("{rel}: {o:?}");
                };
                (o, t.clone())
            })
            .collect();
        v.sort_by_key(|(o, _)| format!("{o:?}"));
        v
    };
    let o20 = owners("2020/settings-dictionaries.skp");
    let o19 = owners("2019/settings-dictionaries.skp");
    let names: Vec<&str> = o20.iter().map(|(_, t)| t.as_str()).collect();
    for want in [
        "materials",
        "layers",
        "pages",
        "page",
        "page-rendering",
        "page-shadow",
        "page-axes",
        "styles",
        "style",
        "current-style",
        "axes",
        "shadow",
        "line-styles",
        "line-style",
        "folder",
    ] {
        assert!(names.contains(&want), "2020 lacks {want}: {o20:?}");
    }
    let without_folder: Vec<_> = o20
        .iter()
        .filter(|(o, _)| !matches!(o, Owner::LayerFolder(_)))
        .cloned()
        .collect();
    assert_eq!(o19, without_folder);
    // Written back from the model, each file holds the same owners.
    for (rel, release, want) in [
        ("2020/settings-dictionaries.skp", Release::R2020, &o20),
        ("2019/settings-dictionaries.skp", Release::R2019, &o19),
    ] {
        let m = Model::read(root.join(rel)).unwrap();
        let doc = StreamDocument::from_model(&m, release).unwrap();
        assert_eq!(doc.notes(), Vec::<String>::new(), "{rel}");
        let bytes = doc.write();
        let back = Model::parse(&bytes).unwrap();
        let mut got: Vec<(Owner, String)> = settings_owners(&back)
            .into_iter()
            .map(|o| {
                let a = back.dictionaries.iter().find(|a| a.owner == o).unwrap();
                let Value::Text(t) = &a.dictionaries[0].entries[0].1 else {
                    panic!("{rel}: {o:?}");
                };
                (o, t.clone())
            })
            .collect();
        got.sort_by_key(|(o, _)| format!("{o:?}"));
        assert_eq!(&got, want, "{rel} written back");
        // And as a 2026-container file.
        let doc = Document::from_model(&m).unwrap();
        let back = Model::parse(&doc.write().unwrap()).unwrap();
        assert_eq!(settings_owners(&back).len(), want.len(), "{rel} as 2026");
    }
}
