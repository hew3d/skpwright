//! `header_version`, and the error of a file that has a SketchUp header over
//! a body of neither container.

use std::path::{Path, PathBuf};

use skpwright::{header_version, inspect, Document, Error, ErrorKind, Model};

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

/// The two string records a header opens with: each `FF FE FF`, a length
/// byte and that many UTF-16 units. The second is the version.
fn header_of(rel: &str) -> Vec<u8> {
    let d = bytes(rel);
    let first = 4 + 2 * d[3] as usize;
    let second = 4 + 2 * d[first + 3] as usize;
    d[..first + second].to_vec()
}

/// `header` with its version record replaced by `version`.
fn relabelled(header: &[u8], version: &str) -> Vec<u8> {
    let first = 4 + 2 * header[3] as usize;
    let mut out = header[..first].to_vec();
    out.extend([0xff, 0xfe, 0xff, version.len() as u8]);
    out.extend(version.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

fn with_zeros(mut head: Vec<u8>) -> Vec<u8> {
    head.resize(head.len() + 4096, 0);
    head
}

/// The errors of the three entry points.
fn errors(d: &[u8]) -> [(&'static str, Error); 3] {
    [
        ("inspect", inspect(d).map(drop).unwrap_err()),
        ("Model::parse", Model::parse(d).map(drop).unwrap_err()),
        ("Document::parse", Document::parse(d).map(drop).unwrap_err()),
    ]
}

/// One file of each container.
const FILES: [(&str, &str); 2] = [("2017/box.skp", "{17.3.116}"), ("2026/box.skp", "{26.2.0}")];

#[test]
fn a_known_release_over_an_unreadable_body_is_damaged() {
    for (file, _) in FILES {
        let version = inspect(&bytes(file)).unwrap().version;
        let d = with_zeros(header_of(file));
        assert_eq!(header_version(&d).as_deref(), Some(version.as_str()));
        for (entry, error) in errors(&d) {
            assert_eq!(error.kind(), ErrorKind::Damaged, "{file} {entry}: {error}");
            assert!(
                error.to_string().contains(version.trim_matches(['{', '}'])),
                "{file} {entry} does not name {version}: {error}"
            );
        }
    }
}

#[test]
fn an_unknown_release_over_an_unreadable_body_is_unsupported() {
    for (file, _) in FILES {
        let d = with_zeros(relabelled(&header_of(file), "{99.0.0}"));
        assert_eq!(header_version(&d).as_deref(), Some("{99.0.0}"));
        for (entry, error) in errors(&d) {
            assert_eq!(
                error.kind(),
                ErrorKind::UnsupportedRelease,
                "{file} {entry}: {error}"
            );
            assert!(
                error.to_string().contains("99.0.0"),
                "{file} {entry} does not name the version: {error}"
            );
        }
    }
}

#[test]
fn bytes_without_a_header_are_not_sketchup() {
    let first_record_only = bytes("2017/box.skp")[..32].to_vec();
    for d in [
        vec![0; 4096],
        Vec::new(),
        first_record_only,
        b"PK\x03\x04 not a model".to_vec(),
    ] {
        assert_eq!(header_version(&d), None);
        for (entry, error) in errors(&d) {
            assert_eq!(error.kind(), ErrorKind::NotSketchUp, "{entry}: {error}");
        }
    }
}

/// A string record of a header.
fn record(text: &str) -> Vec<u8> {
    let mut out = vec![0xff, 0xfe, 0xff, text.len() as u8];
    out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

#[test]
fn other_string_records_are_not_a_header() {
    for (first, second) in [("", ""), ("Other Model", "{17.3.116}")] {
        let d = with_zeros([record(first), record(second)].concat());
        assert_eq!(header_version(&d), None, "{first:?} {second:?}");
        for (entry, error) in errors(&d) {
            assert_eq!(error.kind(), ErrorKind::NotSketchUp, "{entry}: {error}");
        }
    }
}

#[test]
fn every_corpus_file_still_reads() {
    for (file, version) in FILES {
        assert_eq!(
            header_version(&bytes(file)).as_deref(),
            Some(version),
            "{file}"
        );
    }
    let mut files = Vec::new();
    skp_files(&corpus(), &mut files);
    assert!(!files.is_empty());
    for path in files {
        let d = std::fs::read(&path).unwrap();
        let at = path.display();
        let info = inspect(&d).unwrap_or_else(|e| panic!("{at}: {e}"));
        assert_eq!(header_version(&d), Some(info.version), "{at}");
        Model::parse(&d).unwrap_or_else(|e| panic!("{at}: {e}"));
        Document::parse(&d).unwrap_or_else(|e| panic!("{at}: {e}"));
    }
}

/// A file cut after the two string records of its header still has the
/// header, though not the bytes that follow it in a whole one.
#[test]
fn a_file_cut_right_after_its_header_is_damaged() {
    for (file, version) in FILES {
        let header = header_of(file);
        for extra in [0, 1, 15, 16] {
            let d = bytes(file)[..header.len() + extra].to_vec();
            let at = format!("{file} + {extra}");
            assert_eq!(header_version(&d).as_deref(), Some(version), "{at}");
            for (entry, error) in errors(&d) {
                assert_eq!(error.kind(), ErrorKind::Damaged, "{at} {entry}: {error}");
            }
        }
    }
}
