//! Two committed JSON documents, one of a stream file and one of a 2027
//! file (rulings C6.3). Loading each and writing it gives the bytes and notes
//! of writing the corpus file. A source change that moves a fingerprint or
//! the layout of the carried values fails here: give the section a new
//! format number and write the documents again:
//!
//! ```text
//! SKPWRIGHT_UPDATE_JSON_FIXTURES=1 cargo test --release -p skpwright \
//!     --test json_fixtures
//! ```

mod json_support;

use std::path::PathBuf;

use json_support::{corpus_bytes, Node};
use skpwright::{Model, Note, WriteEnv, WriteOptions};

fn written(m: &Model, release: skpwright::Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    let w = m.to_bytes(&options).unwrap();
    (w.bytes, w.notes)
}

fn holds(corpus: &str, fixture: &str) {
    let direct = Model::parse(&corpus_bytes(corpus)).unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/json_fixtures")
        .join(fixture);
    if std::env::var_os("SKPWRIGHT_UPDATE_JSON_FIXTURES").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, direct.to_json()).unwrap();
    }
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{fixture}: {e}"));
    assert!(Node::parse(&json).get("carried").is_some(), "{fixture}");
    let loaded = Model::from_json(&json).unwrap_or_else(|e| panic!("{fixture}: {e}"));
    assert_eq!(loaded.notes, [], "{fixture}");
    let release = direct.release().expect("a release");
    assert_eq!(
        written(&loaded.model, release),
        written(&direct, release),
        "{fixture}"
    );
}

#[test]
fn the_committed_document_of_a_stream_file() {
    holds("2017/box-two-materials.skp", "stream.json");
}

#[test]
fn the_committed_document_of_a_2027_file() {
    holds("2027/n-attr-materials.skp", "archive.json");
}
