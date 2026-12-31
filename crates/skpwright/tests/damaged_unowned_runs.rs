//! A damaged stream file that only the byte scan reads: the faces the scan
//! recovers must be reachable from the model's root or a definition. The
//! files are damaged in memory.

use skpwright::unstable::raw::RawModel;
use skpwright::{Diagnostic, Entities, Model};

/// A 2017 corpus file with 64 zero bytes written at `at`.
fn damaged(name: &str, at: usize) -> Vec<u8> {
    let corpus = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/2017/");
    let mut d = std::fs::read(format!("{corpus}{name}")).unwrap();
    d[at..at + 64].fill(0);
    d
}

/// The byte scan must have read the file.
fn scanned(d: &[u8]) {
    let raw = RawModel::parse(d).unwrap();
    let fell = |x: &Diagnostic| matches!(x, Diagnostic::ContinuousFallback { .. });
    assert!(
        raw.diagnostics.iter().any(fell),
        "not read by the byte scan"
    );
}

fn reachable_faces(m: &Model) -> usize {
    let definitions = m.definitions().map(Entities::Definition);
    std::iter::once(Entities::Root)
        .chain(definitions)
        .map(|within| m.faces(within).count())
        .sum()
}

fn reached(d: &[u8], recovered: usize) {
    scanned(d);
    let m = Model::parse(d).unwrap();
    assert_eq!(reachable_faces(&m), recovered);
}

/// The runs name their definitions by key, but the scan links no key to a
/// definition of the file.
#[test]
fn runs_whose_key_no_definition_has() {
    reached(&damaged("attributes.skp", 36_290), 508);
}

/// A stray run without a key comes before the model's own and is taken for
/// the root; the model's own run, a box, belongs there too.
#[test]
fn a_second_run_without_a_key() {
    let d = damaged("box.skp", 25_570);
    reached(&d, 6);
    let m = Model::parse(&d).unwrap();
    assert_eq!(m.faces(Entities::Root).count(), 6);
}

#[test]
fn many_keyed_runs_with_no_definition() {
    reached(&damaged("feature-pack.skp", 125_002), 513);
}
