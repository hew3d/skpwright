//! `verify`, `records` and `repack` over the whole corpus, in both
//! containers.

use skpwright::unstable::{ArchiveDocument as Document, StreamDocument};
use skpwright::{detect_container, Container, Release};

/// The corpus directory of a release: `2016` for 2016, `8` for 8.
fn release_dir(r: Release) -> String {
    if r.number() >= 13 {
        format!("20{}", r.number())
    } else {
        r.number().to_string()
    }
}

/// The corpus of the 2021 to 2026 saves and that of every release the
/// grammar holds.
fn corpus() -> Vec<std::path::PathBuf> {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files = Vec::new();
    let mut dirs: Vec<String> = ["2021", "2022", "2023", "2024", "2025", "2026"]
        .map(String::from)
        .to_vec();
    dirs.extend(
        Release::STREAM
            .into_iter()
            .filter(|r| r.grammar())
            .map(release_dir),
    );
    for dir in dirs {
        for e in std::fs::read_dir(root.join(dir)).unwrap().flatten() {
            if e.path().extension().is_some_and(|x| x == "skp") {
                files.push(e.path());
            }
        }
    }
    files.sort();
    assert!(files.len() > 100, "{} corpus files", files.len());
    files
}

#[test]
fn every_corpus_file_verifies_and_repacks_to_itself() {
    for path in corpus() {
        let name = path.display();
        let d = std::fs::read(&path).unwrap();
        skpwright::verify(&d).unwrap_or_else(|e| panic!("{name}: {e}"));
        let records = skpwright::unstable::records(&d).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(records.lines().count() > 20, "{name}");
        let written = match detect_container(&d) {
            Container::Archive => {
                let mut doc = Document::open(&d).unwrap();
                assert!(doc.foreign_streams().is_empty(), "{name}");
                doc.repack();
                doc.write().unwrap()
            }
            _ => {
                let mut doc = StreamDocument::open(&d).unwrap();
                doc.verify().unwrap_or_else(|e| panic!("{name}: {e}"));
                doc.repack().unwrap_or_else(|e| panic!("{name}: {e}"));
                doc.write()
            }
        };
        assert!(written == d, "{name}: repacked to other bytes");
        assert!(skpwright::repack(&d).unwrap() == d, "{name}");
    }
}

/// A change anywhere in a file is a file that does not verify, or one
/// that verifies as what it now is: never a panic.
#[test]
fn a_damaged_file_is_refused_or_read_as_it_is() {
    for path in corpus().into_iter().filter(|p| p.ends_with("box.skp")) {
        let d = std::fs::read(&path).unwrap();
        for cut in [1, 7, 40, d.len() / 2] {
            assert!(
                skpwright::verify(&d[..d.len() - cut]).is_err(),
                "{} cut {cut}",
                path.display()
            );
        }
        for at in (0..d.len()).step_by(d.len() / 97 + 1) {
            let mut bad = d.clone();
            bad[at] ^= 0x55;
            let _ = skpwright::verify(&bad);
            let _ = skpwright::unstable::records(&bad);
        }
    }
    assert!(skpwright::verify(b"").is_err());
    assert!(skpwright::unstable::records(b"SketchUp").is_err());
}

/// A 2026 document is checked against the file it came from.
#[test]
fn a_2026_document_is_held_to_its_file() {
    let path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2026/box.skp");
    let d = std::fs::read(path).unwrap();
    let mut doc = Document::open(&d).unwrap();
    doc.verify(&d).unwrap();
    doc.set_entry("extra.txt", b"more".to_vec());
    assert!(doc.verify(&d).is_err());
}
