//! A layer whose line style is not one of the twelve stock styles
//! (`layer 8 names line style 12, but the file has 12`). Such a file
//! reads with an index past the stock list; writing the model it gives
//! must not fail, and the style is either kept or reported.

use skpwright::unstable::raw::{Layer, RawModel as Model};
use skpwright::unstable::{
    ArchiveDocument as Document, ArchiveTarget, Body, Record, Revision, StreamDocument,
};
use skpwright::Release;

const NAME: &str = "Custom Wide Dash";

/// A model built in code, two layers, the second with a stock line style.
fn built() -> Model {
    let layer = |name: &str| Layer {
        name: name.into(),
        visible: true,
        rgba: [60, 120, 200, 255],
    };
    let mut m = Model {
        layers: vec![layer("Layer0"), layer("Wide")],
        layer_links: vec![(0, 0), (1, 1)],
        ..Default::default()
    };
    m.features.layer_line_styles = vec![(1, 2)];
    m
}

fn kids(r: &mut Record) -> &mut Vec<Record> {
    r.children_mut().expect("a container record")
}

/// A 2026-container file of `built` with a thirteenth line style in the
/// style list and the second layer pointing at it.
fn file() -> Vec<u8> {
    let (bytes, _) = built()
        .to_archive(ArchiveTarget::Revision(Revision::WRITTEN[1]))
        .unwrap();
    let mut doc = Document::open(&bytes).unwrap();
    let mut top = doc.tree().unwrap();

    let id = 0xFFFF_u64;
    let list = top.path_mut(&[0x0208, 0x4074, 0x4075]).unwrap();
    let mut custom = list.children()[2].clone();
    custom.set(Record::string(0x4077, NAME));
    custom.set(Record::string(0x4078, "24.0, -3.0"));
    let entity = custom.get_mut(0x05DC).unwrap();
    assert!(entity.set(Record::narrow(0x05DE, id)));
    kids(list).push(custom);

    let layers = top.path_mut(&[0x01F8, 0x3A98, 0x3A99]).unwrap();
    let layer = kids(layers)
        .iter_mut()
        .filter(|r| r.tag == 0x3C8C)
        .nth(1)
        .unwrap();
    assert!(matches!(layer.body, Body::Kids(_)));
    assert!(layer.set(Record::narrow(0x3C91, id)));

    doc.set_tree(&top);
    doc.write().unwrap()
}

fn read() -> Model {
    let m = Model::parse(&file()).unwrap();
    assert_eq!(m.layers.len(), 2);
    m
}

/// The write reported the style it left out, on the write or on reading.
fn reported(source: &Model, notes: &[String]) -> bool {
    notes.iter().any(|n| n.contains("line style"))
        || source
            .diagnostics
            .iter()
            .any(|d| format!("{d:?}").contains("line style"))
}

/// The layer the dropped style belonged to is named in a note.
fn names_layer(notes: &[String]) -> bool {
    notes.iter().any(|n| n.contains("\"Wide\""))
}

fn check_archive(target: ArchiveTarget) {
    let m = read();
    let (out, notes) = m.to_archive(target).unwrap_or_else(|e| panic!("{e}"));
    let kept = Document::open(&out)
        .unwrap()
        .entry("model.dat")
        .unwrap()
        .windows(NAME.len())
        .any(|w| w == NAME.as_bytes());
    Model::parse(&out).unwrap();
    assert!(
        kept || reported(&m, &notes),
        "the custom line style went without a note: {notes:?}"
    );
    assert!(
        kept || names_layer(&notes),
        "the dropped style's layer is not named: {notes:?}"
    );
}

#[test]
fn writes_to_the_archive_container() {
    check_archive(ArchiveTarget::ByContent);
}

#[test]
fn writes_to_a_release_with_line_styles() {
    let m = read();
    let written = m
        .to_bytes(&skpwright::WriteOptions::new().release(Release::R2020))
        .unwrap_or_else(|e| panic!("{e}"));
    let out = written.bytes;
    let notes: Vec<String> = written.notes.iter().map(|n| n.to_string()).collect();
    StreamDocument::open(&out).unwrap();
    let back = Model::parse(&out).unwrap();
    let kept = back
        .features
        .layer_line_styles
        .iter()
        .any(|&(l, s)| l == 1 && s >= 12);
    assert!(
        kept || reported(&m, &notes),
        "the custom line style went without a note: {notes:?}"
    );
    assert!(
        kept || names_layer(&notes),
        "the dropped style's layer is not named: {notes:?}"
    );
}

#[test]
fn writes_to_a_release_without_line_styles() {
    let m = read();
    m.to_bytes(&skpwright::WriteOptions::new().release(Release::R2017))
        .unwrap_or_else(|e| panic!("{e}"));
}
