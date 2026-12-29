//! The limits of a read through the stable API alone.

use std::path::PathBuf;

use skpwright::{
    inspect_with, repack_with, verify_with, Document, ErrorKind, Model, ReadOptions, WriteOptions,
};

fn corpus_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

fn corpus(rel: &str) -> Vec<u8> {
    std::fs::read(corpus_path(rel)).unwrap()
}

#[test]
fn the_options_hold_the_two_limits() {
    let o = ReadOptions::new();
    assert_eq!(o.work_limit(), ReadOptions::DEFAULT_WORK);
    assert_eq!(o.memory_limit(), ReadOptions::DEFAULT_MEMORY);
    assert_eq!(o, ReadOptions::default());
    let o = o.work(3).memory(u64::MAX);
    assert_eq!((o.work_limit(), o.memory_limit()), (3, u64::MAX));
}

#[test]
fn every_entry_point_has_a_form_with_limits() {
    let enough = ReadOptions::new();
    let none = ReadOptions::new().work(0);
    for rel in ["2017/box.skp", "2027/attr-nested.skp"] {
        let d = corpus(rel);
        let path = corpus_path(rel);
        Model::parse_with(&d, &enough).unwrap();
        Model::read_with(&path, &enough).unwrap();
        Document::parse_with(&d, &enough).unwrap();
        Document::read_with(&path, &enough).unwrap();
        inspect_with(&d, &enough).unwrap();
        verify_with(&d, &enough).unwrap();
        assert_eq!(repack_with(&d, &enough).unwrap(), d);
        let e = Model::parse_with(&d, &none).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Limit);
        assert_eq!(e.to_string(), "the read passed its work limit of 0 units");
    }
}

#[test]
fn a_model_and_a_document_carry_their_limits() {
    let mine = ReadOptions::new().work(1 << 30);
    let none = ReadOptions::new().memory(0);
    let mut model = Model::new();
    assert_eq!(model.limits(), &ReadOptions::new());
    model.set_limits(&mine);
    let mut doc = Document::from_model(&model, &WriteOptions::new()).unwrap();
    assert_eq!(doc.limits(), &mine);
    assert_eq!(doc.model().unwrap().limits(), &mine);
    doc.set_limits(&none);
    assert_eq!(doc.model().unwrap_err().kind(), ErrorKind::Limit);
}

#[test]
fn the_types_that_keep_limits_are_shared_between_threads() {
    fn shared<T: Send + Sync + Clone>() {}
    shared::<ReadOptions>();
    shared::<Model>();
    shared::<Document>();
}
