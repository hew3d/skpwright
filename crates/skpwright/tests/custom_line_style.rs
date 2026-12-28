//! A layer whose line style is not one of the twelve stock styles
//! (`layer 8 names line style 12, but the file has 12`). Such a file
//! reads with an index past the stock list; writing the model it gives
//! must not fail, and the style is either kept or reported.

#[path = "common/census.rs"]
mod census;

use skpwright::unstable::raw::{Layer, RawModel as Model};
use skpwright::unstable::{
    ArchiveDocument as Document, ArchiveTarget, Body, Record, Revision, StreamDocument,
};
use skpwright::Release;
use skpwright::{Note, NoteKind};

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
fn reported(source: &Model, notes: &[Note]) -> bool {
    notes.iter().any(|n| n.message().contains("line style"))
        || source
            .diagnostics
            .iter()
            .any(|d| format!("{d:?}").contains("line style"))
}

/// The layer the dropped style belonged to is named in a note.
fn names_layer(notes: &[Note]) -> bool {
    notes.iter().any(|n| n.message().contains("\"Wide\""))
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
    let notes = written.notes;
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

/// A write at the file's own row leaves out the style and the layer's
/// reference to it, names the layer in a note, and changes no other style
/// or layer.
#[test]
fn a_custom_line_style_and_the_layer_that_has_it() {
    let bytes = file();
    let census = census::census(&bytes, false, "a custom line style")
        .unwrap_or_else(|skip| panic!("not compared: {skip:?}"));
    let mut lost: Vec<(&str, &str)> = (census.diffs.iter())
        .filter(|d| d.class == census::Class::Loss)
        .map(|d| (d.kind(), d.path.as_str()))
        .collect();
    lost.sort_unstable();
    assert_eq!(
        lost,
        [
            ("removed", "model.dat/01f4/01f8/3a98/3a99/3c8c/3c91"),
            ("removed", "model.dat/01f4/0208/4074/4075/4076/05dc/05de"),
            ("removed", "model.dat/01f4/0208/4074/4075/4076/4077"),
            ("removed", "model.dat/01f4/0208/4074/4075/4076/4078"),
            ("removed", "model.dat/01f4/0208/4074/4075/4076/4079[0]"),
            ("removed", "model.dat/01f4/0208/4074/4075/4076/407a[0]"),
            ("removed", "model.dat/01f4/0208/4074/4075/4076/407b"),
            ("removed", "model.dat/01f4/0208/4074/4075/4076/407c"),
        ]
    );
    assert!(census.notes.contains(&NoteKind::CustomLayerLineStyle));
}
