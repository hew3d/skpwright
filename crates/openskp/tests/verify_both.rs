//! `verify`, `records` and `repack` over the whole corpus, in both
//! containers.

use openskp::{detect_container, Container, Document, Document17};

fn corpus() -> Vec<std::path::PathBuf> {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files = Vec::new();
    for dir in ["2026", "2017"] {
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
        openskp::verify(&d).unwrap_or_else(|e| panic!("{name}: {e}"));
        let records = openskp::records(&d).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(records.lines().count() > 20, "{name}");
        let written = match detect_container(&d) {
            Container::Zip => {
                let mut doc = Document::open(&d).unwrap();
                assert!(doc.foreign_streams().is_empty(), "{name}");
                doc.repack();
                doc.write().unwrap()
            }
            _ => {
                let mut doc = Document17::open(&d).unwrap();
                doc.verify().unwrap_or_else(|e| panic!("{name}: {e}"));
                doc.repack().unwrap_or_else(|e| panic!("{name}: {e}"));
                doc.write()
            }
        };
        assert!(written == d, "{name}: repacked to other bytes");
        assert!(openskp::repack(&d).unwrap() == d, "{name}");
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
                openskp::verify(&d[..d.len() - cut]).is_err(),
                "{} cut {cut}",
                path.display()
            );
        }
        for at in (0..d.len()).step_by(d.len() / 97 + 1) {
            let mut bad = d.clone();
            bad[at] ^= 0x55;
            let _ = openskp::verify(&bad);
            let _ = openskp::records(&bad);
        }
    }
    assert!(openskp::verify(b"").is_err());
    assert!(openskp::records(b"SketchUp").is_err());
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

/// A file of releases 3 to 8 or of 2013 to 2016 is named as one, not reported as damaged.
#[test]
fn an_older_file_is_named_as_such() {
    let corpus = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut seen = 0;
    for year in ["3", "4", "5", "6", "7", "8", "2013", "2014", "2015", "2016"] {
        for e in std::fs::read_dir(corpus.join(year)).unwrap().flatten() {
            if e.path().extension().is_some_and(|x| x == "skp") {
                let d = std::fs::read(e.path()).unwrap();
                for r in [
                    openskp::verify(&d).err(),
                    openskp::records(&d).err(),
                    openskp::repack(&d).err(),
                ] {
                    let said = r.expect("a pre-2017 file was accepted, not refused").to_string();
                    assert!(said.contains("the grammar is that of release 17"), "{said}");
                }
                seen += 1;
            }
        }
    }
    assert!(seen >= 90, "{seen} older files");
}
