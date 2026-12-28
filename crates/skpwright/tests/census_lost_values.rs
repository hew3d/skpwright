//! A value the reader reports lost is a loss of a rewrite at the same
//! release, and a file read in part is still compared outside what made it
//! partial.
//!
//! # Behaviour wanted of `tests/common/census.rs`
//!
//! - Own-release mode: a `Skipped` value that differs in the written file is
//!   [`Class::Loss`], not `Noted`.
//! - `census` gives the differences of a file read in part, whatever made it
//!   partial. Whether an exceptions line excuses the file is the caller's
//!   matter, and covers its stated reason only.
#![cfg(feature = "unstable")]

mod common;

#[path = "common/census.rs"]
mod census;

use census::*;
use common::corpus_bytes;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{patch_constant, ArchiveDocument};
use skpwright::Diagnostic;

/// `name` with the first site of the constant `row` set to `value`, which the
/// reader must report lost.
fn lost(name: &str, row: &str, value: &[u8]) -> Vec<u8> {
    let file = patch_constant(&corpus_bytes(name), row, 0, value).expect("patched");
    let m = Model::parse(&file).expect("the patched file reads");
    let class = format!("{row} holds another value");
    assert!(
        m.diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::Skipped { class: c, .. } if *c == class)),
        "premise: {class} reported, {:?}",
        m.diagnostics
    );
    file
}

/// The census of `file` must give a loss on the leaf `path`.
#[track_caller]
fn counted(file: &[u8], path: &str) {
    let c = census(file, false, "patched").unwrap_or_else(|e| panic!("not compared: {e:?}"));
    let found: Vec<_> = c.diffs.iter().filter(|d| matches(path, &d.path)).collect();
    assert!(
        found.iter().any(|d| d.class == Class::Loss),
        "no loss on {path}: {found:#?}"
    );
}

#[test]
fn a_lost_line_style_word_is_a_loss() {
    let file = lost(
        "2019/box.skp",
        "constant LineStyle17.zero",
        &1u16.to_le_bytes(),
    );
    counted(&file, "LineStyle17.zero");
}

/// A 2026 file read in part for an entry that is not recognized, holding a
/// lost value elsewhere.
#[test]
fn a_file_read_in_part_is_compared_outside_its_reason() {
    let file = lost(ARCHIVE, "constant image@id", b"2");
    let mut doc = ArchiveDocument::open(&file).unwrap();
    doc.set_entry("materials/nobody/material.xml", vec![1, 2, 3]);
    let file = doc.write().unwrap();
    counted(&file, "materials/*image*id");
}

const ARCHIVE: &str = "2026/house-plus.skp";
