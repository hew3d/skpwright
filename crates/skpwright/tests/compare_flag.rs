//! `compare --saved` accepts an unusual value (design D19).
//!
//! # Interface `tests/common/mod.rs` provides
//!
//! `pub static UNUSUAL_VALUES_ALLOWED: AtomicBool` (beside
//! `SAME_GUID_ALLOWED`). Unset, as in every corpus test,
//! `assert_equivalent_geometry` refuses any diagnostic on a 2021+ file, as
//! now; set, as `examples/compare.rs` sets it, it refuses only a diagnostic
//! for which `is_desync()` is true. One test here, since the flag is global.
#![cfg(feature = "unstable")]

mod common;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering::Relaxed;

use common::corpus_bytes;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{patch_constant, ArchiveDocument};
use skpwright::Diagnostic;

fn accepted(a: &Model, b: &Model) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        common::assert_equivalent_geometry(a, b, "flag", false)
    }))
    .is_ok()
}

#[test]
fn an_unusual_value_is_refused_until_the_flag_allows_it() {
    common::SAME_GUID_ALLOWED.store(true, Relaxed);
    let bytes = corpus_bytes("2026/curve.skp");
    let unusual = patch_constant(&bytes, "constant 0x4a38/0x4a3a", 0, &[1]).expect("patched");
    let a = Model::parse(&bytes).unwrap();
    let b = Model::parse(&unusual).unwrap();
    assert!(
        b.diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::UnusualValue { .. })),
        "premise"
    );
    let mut doc = ArchiveDocument::open(&unusual).unwrap();
    doc.set_entry("materials/nobody/material.xml", vec![1]);
    let partial = Model::parse(&doc.write().unwrap()).unwrap();
    assert!(partial.diagnostics.iter().any(|d| d.is_desync()), "premise");

    assert!(accepted(&a, &a), "premise: a file equals itself");
    assert!(!accepted(&a, &b), "the corpus check stays strict");
    common::UNUSUAL_VALUES_ALLOWED.store(true, Relaxed);
    assert!(accepted(&a, &b), "an unusual value");
    assert!(!accepted(&a, &partial), "a desync is still refused");
}
