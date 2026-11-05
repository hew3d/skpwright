//! SketchUp 2027's saves of the `corpus/2017` models (opened in 2027 and
//! saved as a copy, in the 2026 container) read equivalent to their 2017
//! originals, like the web app's conversions (`tests/read26.rs`).
//!
//! The saves are 17 MB and stay outside the repository: with
//! `SKPWRIGHT_TWINS27_DIR` naming a directory of `<name>.skp` for the
//! models of `corpus/2017`, every one is read against its original.

mod common;

use std::path::PathBuf;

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
