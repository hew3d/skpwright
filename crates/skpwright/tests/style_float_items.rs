//! A style item whose value is a four-byte float (value type 6), as the
//! ambient-occlusion items 8102 and 8103 are, no longer sends a release 8
//! file to the byte-scan fallback. `corpus/pairs/probe/style-f32-8.skp`
//! is `corpus/8/box.skp` with those two items added to its style.

use std::path::PathBuf;

fn bytes() -> Vec<u8> {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../../corpus/pairs/probe/style-f32-8.skp");
    std::fs::read(p).unwrap()
}

#[test]
fn a_style_with_float_items_is_read_whole() {
    let d = bytes();
    skpwright::verify(&d).expect("every record reads and reproduces");
    let m = skpwright::unstable::raw::RawModel::parse(&d).unwrap();
    assert!(
        matches!(
            m.diagnostics.first(),
            Some(skpwright::Diagnostic::WholeFile)
        ),
        "{:?}",
        m.diagnostics
    );
    assert!(m.diagnostics.iter().all(|d| !d.is_desync()));
}

#[test]
fn a_style_with_float_items_writes_back_byte_for_byte() {
    let d = bytes();
    let doc = skpwright::unstable::StreamDocument::open(&d).unwrap();
    assert_eq!(doc.write(), d);
}
