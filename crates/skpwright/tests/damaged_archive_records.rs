//! Damaged records of the post-2017 features degrade with a diagnostic
//! instead of reading as a valid value: a coordinate reference system
//! scalar that is not an f64, and packed id lists that are cut short or
//! hold an id wider than a persistent id.

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, Body, Record};
use skpwright::Diagnostic;

fn corpus(name: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/2027")
            .join(format!("{name}.skp")),
    )
    .unwrap()
}

/// Split `b` into whole `tag | u32 length | payload` records, `None`
/// when it does not tile exactly.
fn split(b: &[u8]) -> Option<Vec<(u16, &[u8])>> {
    let mut out = Vec::new();
    let mut o = 0;
    while o < b.len() {
        let head = b.get(o..o + 6)?;
        let len = u32::from_le_bytes(head[2..6].try_into().unwrap()) as usize;
        let payload = b.get(o + 6..o + 6 + len)?;
        out.push((u16::from_le_bytes([head[0], head[1]]), payload));
        o += 6 + len;
    }
    Some(out)
}

/// `b` with the payload of the first record `tag` that holds bytes
/// replaced, searching the payloads that tile as records.
fn patch_bytes(b: &[u8], tag: u16, new: &[u8]) -> Option<Vec<u8>> {
    let parts = split(b)?;
    for (k, (t, payload)) in parts.iter().enumerate() {
        let inner = if *t == tag && !payload.is_empty() {
            Some(new.to_vec())
        } else {
            patch_bytes(payload, tag, new)
        };
        if let Some(inner) = inner {
            let mut out = Vec::new();
            for (j, (t, p)) in parts.iter().enumerate() {
                let p = if j == k { &inner[..] } else { p };
                out.extend_from_slice(&t.to_le_bytes());
                out.extend_from_slice(&(p.len() as u32).to_le_bytes());
                out.extend_from_slice(p);
            }
            return Some(out);
        }
    }
    None
}

/// Replace the first record `tag` that holds bytes, at any depth.
fn patch(r: &mut Record, tag: u16, new: &[u8]) -> bool {
    match &mut r.body {
        Body::Kids(kids) => {
            if r.tag == tag {
                return false;
            }
            kids.iter_mut().any(|k| patch(k, tag, new))
        }
        Body::Leaf(b) => {
            if r.tag == tag && !b.is_empty() {
                r.set_bytes(new.to_vec());
                return true;
            }
            match patch_bytes(b, tag, new) {
                Some(nb) => {
                    r.set_bytes(nb);
                    true
                }
                None => false,
            }
        }
    }
}

fn skipped(m: &Model, what: &str) -> bool {
    m.diagnostics
        .iter()
        .any(|d| matches!(d, Diagnostic::Skipped { class, .. } if class.contains(what)))
}

fn damaged(name: &str, tag: u16, bytes: &[u8]) -> Model {
    let mut doc = Document::open(&corpus(name)).unwrap();
    let mut tree = doc.tree().unwrap();
    assert!(patch(&mut tree, tag, bytes), "{name} has no {tag:#06x}");
    doc.set_tree(&tree);
    Model::parse(&doc.write().unwrap()).unwrap()
}

#[test]
fn a_crs_scalar_that_is_not_an_f64_is_reported() {
    let ok = Model::parse(&corpus("g-crs")).unwrap();
    assert!(ok.diagnostics.is_empty());
    for tag in [0x7E91u16, 0x7E92, 0x7E93, 0x7E94, 0x7E95, 0x7E96] {
        let m = damaged("g-crs", tag, &[1, 2, 3, 4]);
        assert!(skipped(&m, "crs record"), "{tag:#06x}: {:?}", m.diagnostics);
    }
}

#[test]
fn a_cut_id_list_is_reported() {
    // A folder's layers: one id declared two bytes wide, one byte given.
    let m = damaged("f-layer-folder", 0x3E84, &[2, 1]);
    assert!(
        skipped(&m, "layer folder member list"),
        "{:?}",
        m.diagnostics
    );
    // An id wider than a persistent id.
    let m = damaged("f-layer-folder", 0x3E84, &[5, 1, 2, 3, 4, 5]);
    assert!(
        skipped(&m, "layer folder member list"),
        "{:?}",
        m.diagnostics
    );
    // A page's hidden folders.
    let m = damaged("g-page-folders", 0x7159, &[2, 1]);
    assert!(skipped(&m, "page layer folder list"), "{:?}", m.diagnostics);
    // An intact list reports nothing.
    let m = Model::parse(&corpus("g-page-folders")).unwrap();
    assert!(m.diagnostics.is_empty(), "{:?}", m.diagnostics);
}
