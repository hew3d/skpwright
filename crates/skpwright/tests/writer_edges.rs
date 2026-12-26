//! Edge cases of what the writers keep and report: dictionaries on
//! owners a release or a scene does not hold, duplicate style
//! identifiers, the dashes switch of a model built in code, and the
//! layer-folder depth limit.

use std::path::PathBuf;

use skpwright::unstable::raw::{Attributes, LayerFolder, RawModel as Model};
use skpwright::unstable::{ArchiveDocument as Document, StreamDocument};
use skpwright::{Dictionary, Owner, Release, SceneProperties};

fn model(rel: &str) -> Model {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    Model::parse(&std::fs::read(path).unwrap()).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn dict(owner: Owner) -> Attributes {
    Attributes {
        owner,
        dictionaries: vec![Dictionary {
            name: "d".into(),
            entries: Vec::new(),
            flag: 0,
            children: Vec::new(),
        }],
    }
}

fn item_1016(bytes: &[u8]) -> String {
    let doc = Document::open(bytes).unwrap();
    let name = doc
        .entry_names()
        .into_iter()
        .find(|n| n.ends_with("_1/style.xml"))
        .unwrap()
        .to_string();
    let xml = String::from_utf8(doc.entry(&name).unwrap().to_vec()).unwrap();
    let at = xml.find("<sty:item id=\"1016\">").unwrap();
    xml[at..at + 80].to_string()
}

#[test]
fn dashes_agree_in_both_containers_for_a_code_built_model() {
    for (dashes, want_text) in [(Some(false), ">0<"), (None, ">1<"), (Some(true), ">1<")] {
        let mut m = model("2027/f-hatch-pattern.skp");
        m.styles.clear();
        m.rendering.as_mut().unwrap().dashes = dashes;
        let bytes = Document::from_model(&m).unwrap().write().unwrap();
        assert!(item_1016(&bytes).contains(want_text), "{dashes:?}");
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(
            back.rendering.unwrap().dashes,
            Some(dashes.unwrap_or(true)),
            "2026 {dashes:?}"
        );
        let s = StreamDocument::from_model(&m, Release::R2020).unwrap();
        let back = Model::parse(&s.write()).unwrap();
        assert_eq!(
            back.rendering.unwrap().dashes,
            Some(dashes.unwrap_or(true)),
            "stream {dashes:?}"
        );
    }
}

#[test]
fn scene_dictionaries_without_a_saved_property_are_counted() {
    let mut m = model("2027/n-attr-page-shadow.skp");
    assert!(m
        .dictionaries
        .iter()
        .any(|a| a.owner == Owner::SceneShadowInfo(0)));
    m.scenes[0].saved = SceneProperties(m.scenes[0].saved.0 & !SceneProperties::SHADOWS);
    let doc = StreamDocument::from_model(&m, Release::R2020).unwrap();
    assert!(
        doc.notes()
            .iter()
            .any(|n| n.message().contains("does not save")),
        "{:?}",
        doc.notes()
    );
    m.scenes[0].saved = SceneProperties(m.scenes[0].saved.0 | SceneProperties::SHADOWS);
    let doc = StreamDocument::from_model(&m, Release::R2020).unwrap();
    assert!(!doc
        .notes()
        .iter()
        .any(|n| n.message().contains("does not save")));
    let back = Model::parse(&doc.write()).unwrap();
    assert!(back
        .dictionaries
        .iter()
        .any(|a| a.owner == Owner::SceneShadowInfo(0)));
}

#[test]
fn list_owners_are_counted_once_even_in_a_release_without_attributes() {
    let mut m = model("2027/n-attr-definitions.skp");
    m.dictionaries.push(dict(Owner::Definitions));
    m.dictionaries.push(Attributes {
        owner: Owner::HatchPatterns,
        dictionaries: Vec::new(),
    });
    for r in [Release::R2020, Release::R3] {
        let doc = StreamDocument::from_model(&m, r).unwrap();
        let note = doc
            .notes()
            .iter()
            .find(|n| n.message().contains("dictionary sets"))
            .unwrap_or_else(|| panic!("{}: {:?}", r.number(), doc.notes()))
            .clone();
        assert!(note.message().starts_with("1 dictionary sets"), "{note}");
    }
}

#[test]
fn line_style_dictionaries_past_the_stock_twelve_are_counted() {
    let mut m = model("2027/j-attr-linestyle.skp");
    m.dictionaries.push(dict(Owner::LineStyle(12)));
    let doc = StreamDocument::from_model(&m, Release::R2020).unwrap();
    assert!(
        doc.notes()
            .iter()
            .any(|n| n.message().contains("are left out")),
        "{:?}",
        doc.notes()
    );
}

#[test]
fn styles_sharing_an_identifier_keep_their_own_dictionaries() {
    let mut m = model("2027/n-attr-style-entry.skp");
    let first = m.styles[0].clone();
    m.styles.push(first);
    m.dictionaries.push(dict(Owner::Style(1)));
    let doc = StreamDocument::from_model(&m, Release::R2020).unwrap();
    assert!(
        doc.notes()
            .iter()
            .any(|n| n.message().contains("shared an identifier")),
        "{:?}",
        doc.notes()
    );
    let back = Model::parse(&doc.write()).unwrap();
    assert_eq!(back.styles.len(), 2);
    assert!(back.dictionaries.iter().any(|a| a.owner == Owner::Style(1)));
}

fn chain(depth: usize) -> Vec<LayerFolder> {
    let mut f = LayerFolder {
        name: "leaf".into(),
        ..Default::default()
    };
    for _ in 1..depth {
        f = LayerFolder {
            name: "f".into(),
            folders: vec![f],
            ..Default::default()
        };
    }
    vec![f]
}

#[test]
fn folders_past_the_depth_limit_are_refused_by_both_writers() {
    let mut m = model("2027/j-attr-folder.skp");
    m.features.layer_folders = chain(64);
    assert!(Document::from_model(&m).unwrap().write().is_ok());
    assert!(StreamDocument::from_model(&m, Release::R2020).is_ok());
    let back = Model::parse(
        &StreamDocument::from_model(&m, Release::R2020)
            .unwrap()
            .write(),
    )
    .unwrap();
    assert_eq!(back.features.layer_folders, m.features.layer_folders);
    m.features.layer_folders = chain(65);
    assert!(Document::from_model(&m).is_err());
    assert!(StreamDocument::from_model(&m, Release::R2020).is_err());
}

#[test]
fn the_json_carries_the_annotation_defaults() {
    let json = |f: &str| model(&format!("2027/{f}.skp")).to_json();
    assert_ne!(
        json("n-text-leader-viewbased"),
        json("n-base"),
        "text leader"
    );
    let base = json("n-base");
    for key in [
        "\"leader\":",
        "\"radius_prefix\":",
        "\"hide_foreshortened\":",
        "\"hide_small\":",
        "\"highlight_non_associated\":",
    ] {
        assert!(base.contains(key), "{key}");
    }
    assert_ne!(json("n-dim-hide-small"), base, "hide small");
}
