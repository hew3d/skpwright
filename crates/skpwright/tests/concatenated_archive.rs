//! A `.skp` of the 2026 container followed by a second whole `.skp`
//! (header and ZIP archive), as two real files are laid out. The reader
//! takes the last copy and reports that an earlier one is ignored.

use skpwright::unstable::raw::{Layer, RawModel as Model};
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget};
use skpwright::{Diagnostic, Release};

/// A file of a model built in code whose second layer is `name`.
fn file(name: &str) -> Vec<u8> {
    let layer = |name: &str| Layer {
        name: name.into(),
        visible: true,
        rgba: [60, 120, 200, 255],
    };
    let m = Model {
        layers: vec![layer("Layer0"), layer(name)],
        ..Default::default()
    };
    m.to_archive(ArchiveTarget::ByContent).unwrap().0
}

fn ignored(m: &Model) -> Vec<usize> {
    m.diagnostics
        .iter()
        .filter_map(|d| match d {
            Diagnostic::EarlierCopy { len } => Some(*len),
            _ => None,
        })
        .collect()
}

fn says_ignored(notes: &[String]) -> bool {
    notes.iter().any(|n| n.contains("earlier copy"))
}

/// `two` reads, verifies and writes as `last`, and says why.
fn reads_as(two: &[u8], last: &[u8], first_len: usize) {
    let m = Model::parse(two).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(m.layers, Model::parse(last).unwrap().layers);
    assert_eq!(ignored(&m), [first_len]);
    assert!(m.diagnostics.iter().all(|d| !d.is_desync()));
    assert_eq!(
        skpwright::unstable::header_info(two),
        skpwright::unstable::header_info(last)
    );
    skpwright::verify(two).unwrap_or_else(|e| panic!("{e}"));
    let json = m.to_json();
    assert!(json.contains("\"earlier_copy\""), "{json}");

    let doc = Document::open(two).unwrap();
    assert!(says_ignored(doc.notes()), "{:?}", doc.notes());
    assert_eq!(ignored(&doc.model().unwrap()), [first_len]);
    assert_eq!(doc.write().unwrap(), last);
    assert_eq!(
        skpwright::repack(two).unwrap(),
        skpwright::repack(last).unwrap()
    );

    for release in [Release::R2017, Release::R2025] {
        let (written, notes) = {
            let w = m
                .to_bytes(&skpwright::WriteOptions::new().release(release))
                .unwrap();
            (
                w.bytes,
                w.notes.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
            )
        };
        assert!(says_ignored(&notes), "{release:?}: {notes:?}");
        assert!(ignored(&Model::parse(&written).unwrap()).is_empty());
    }
}

#[test]
fn the_same_file_twice_reads() {
    let one = file("Once");
    let two = [one.as_slice(), &one].concat();
    reads_as(&two, &one, one.len());
}

#[test]
fn two_saves_in_one_file_read_as_the_last() {
    let (earlier, later) = (file("Earlier"), file("Later"));
    let two = [earlier.as_slice(), &later].concat();
    assert_eq!(Model::parse(&two).unwrap().layers[1].name, "Later");
    reads_as(&two, &later, earlier.len());
}

#[test]
fn one_file_reports_no_earlier_copy() {
    let one = file("Once");
    assert!(ignored(&Model::parse(&one).unwrap()).is_empty());
    assert!(!says_ignored(Document::open(&one).unwrap().notes()));
}

/// Only two whole files are taken apart: anything else whose last
/// end-of-central-directory record does not fit is refused.
#[test]
fn other_leading_bytes_are_refused() {
    let one = file("Once");
    let broken = &one[..one.len() - 1];
    assert!(Model::parse(&[broken, &one].concat()).is_err());
    assert!(Model::parse(&[one.as_slice(), &one, &one].concat()).is_err());
    assert!(Model::parse(&[one.as_slice(), b"junk", &one].concat()).is_err());
}
