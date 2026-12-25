//! `Model::is_cut_short`: true for a stream-container file that ends before
//! its records do, false for a whole one and for the archive container.

use std::path::{Path, PathBuf};

use skpwright::{detect_container, Container, ErrorKind, Model};

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn bytes(rel: &str) -> Vec<u8> {
    let path = corpus().join(rel);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every `.skp` file under `dir`.
fn skp_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            skp_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "skp") {
            out.push(path);
        }
    }
}

#[test]
fn a_stream_file_cut_in_three_places_is_cut_short_or_refused() {
    let mut files = Vec::new();
    skp_files(&corpus().join("2017"), &mut files);
    let mut checked = 0;
    for path in files {
        let d = std::fs::read(&path).unwrap();
        if detect_container(&d) != Container::Stream {
            continue;
        }
        checked += 1;
        let mut read = 0;
        for percent in [25, 50, 75] {
            if let Ok(m) = Model::parse(&d[..d.len() * percent / 100]) {
                assert!(m.is_cut_short(), "{} at {percent}%", path.display());
                read += 1;
            }
        }
        assert!(read > 0, "{}: no cut reads", path.display());
    }
    assert!(checked > 0);
}

#[test]
fn a_stream_file_cut_anywhere_after_the_header_is_cut_short_or_refused() {
    for name in [
        "3/box.skp",
        "8/box.skp",
        "2017/box.skp",
        "2017/house-plus.skp",
        "2020/box.skp",
    ] {
        let d = bytes(name);
        // Cuts spread over the file, and each of its last 64 bytes.
        let spread = (600..d.len()).step_by(d.len() / 200 + 1);
        let tail = (1..=64).map(|back| d.len() - back);
        let mut read = 0;
        for end in spread.chain(tail) {
            if let Ok(m) = Model::parse(&d[..end]) {
                assert!(m.is_cut_short(), "{name} cut to {end} of {}", d.len());
                read += 1;
            }
        }
        assert!(read > 0, "{name}: no cut reads");
    }
}

#[test]
fn a_whole_file_is_not_cut_short() {
    let mut files = Vec::new();
    skp_files(&corpus(), &mut files);
    assert!(!files.is_empty());
    for path in files {
        let m = Model::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(!m.is_cut_short(), "{}", path.display());
    }
}

#[test]
fn a_new_model_is_not_cut_short() {
    assert!(!Model::new().is_cut_short());
}

#[test]
fn a_cut_archive_file_is_damaged() {
    let d = bytes("2026/box.skp");
    let error = Model::parse(&d[..d.len() / 2]).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Damaged, "{error}");
}
