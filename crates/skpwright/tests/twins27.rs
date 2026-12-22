//! SketchUp 2027's saves of the `corpus/2017` models (opened in 2027 and
//! saved as a copy, in the 2026 container) read equivalent to their 2017
//! originals, like the web app's conversions (`tests/read_archive.rs`).
//!
//! The saves are 17 MB and stay outside the repository: with
//! `SKPWRIGHT_TWINS27_DIR` naming a directory of `<name>.skp` for the
//! models of `corpus/2017`, every one is read against its original.

mod common;

use std::path::PathBuf;

/// The web app's download of a 2017 corpus model, committed in
/// `corpus/2027` (decision 23 of the nested-dictionaries design). Read by
/// the test below, and left out of the opt-in loop, whose directory holds
/// saves of the models made elsewhere and does not hold this one.
const COMMITTED_2027: [&str; 1] = ["attr-nested.skp"];

#[test]
fn the_committed_2027_download_reads_equivalent_to_its_2017_original() {
    common::SAVED_BY_2027.store(true, std::sync::atomic::Ordering::Relaxed);
    for name in COMMITTED_2027 {
        let (old, new) = (format!("2017/{name}"), format!("2027/{name}"));
        common::assert_equivalent_geometry(&common::model(&old), &common::model(&new), &new, true);
    }
}

#[test]
fn every_2027_save_of_a_2017_model_reads_equivalent_to_the_original() {
    let Some(dir) = std::env::var_os("SKPWRIGHT_TWINS27_DIR").map(PathBuf::from) else {
        return;
    };
    common::SAVED_BY_2027.store(true, std::sync::atomic::Ordering::Relaxed);
    let corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017");
    let mut n = 0;
    for e in std::fs::read_dir(&corpus).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("skp") {
            continue;
        }
        if COMMITTED_2027.iter().any(|c| p.ends_with(c)) {
            continue;
        }
        let twin = dir.join(p.file_name().unwrap());
        assert!(twin.exists(), "{}: no 2027 save", twin.display());
        let (old, new) = (
            p.to_string_lossy().into_owned(),
            twin.to_string_lossy().into_owned(),
        );
        common::assert_equivalent_geometry(&common::model(&old), &common::model(&new), &new, true);
        n += 1;
    }
    assert!(n >= 90, "{n} files");
}
