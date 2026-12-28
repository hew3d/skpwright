//! The dimension word `0x5fc5` (§16.13, not decoded) of a file of a build
//! the table does not list, rewritten at its own release: the value read is
//! written while the dimension defaults are as read.
//!
//! The fixture is a committed save relabelled, its word made zero.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use common::corpus_bytes;
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, Body, Build, Record};
use skpwright::{CarriedFamily, Color, Model, Note, NoteKind, Release, WriteOptions};
use written::{all_below, env, leaf, only, root};

const BASE: &str = "2024/formulas.skp";
const OLD: &str = "24.0.553";
/// A build with no row.
const NEW: &str = "24.0.598";
const ZERO: [u8; 4] = [0; 4];
const WRITERS: [u8; 4] = [0, 0, 0, 0xFF];

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// Every `from` in `d` made `to`, of the same length.
fn replace(d: &mut [u8], from: &[u8], to: &[u8]) -> usize {
    let mut n = 0;
    for i in 0..=d.len().saturating_sub(from.len()) {
        if d[i..].starts_with(from) {
            d[i..i + to.len()].copy_from_slice(to);
            n += 1;
        }
    }
    n
}

fn set_word(r: &mut Record) -> usize {
    let tag = r.tag;
    match &mut r.body {
        Body::Leaf(v) if tag == 0x5FC5 => {
            *v = ZERO.to_vec();
            1
        }
        Body::Leaf(_) => 0,
        Body::Kids(k) => k.iter_mut().map(set_word).sum(),
    }
}

fn fixture() -> Vec<u8> {
    let mut d = ArchiveDocument::open(&corpus_bytes(BASE)).expect("opens");
    let mut meta = d.entry("meta/meta.dat").expect("meta.dat").to_vec();
    assert!(replace(&mut meta, OLD.as_bytes(), NEW.as_bytes()) > 0);
    d.set_entry("meta/meta.dat", meta);
    let mut tree = d.tree().expect("a tree");
    assert_eq!(set_word(&mut tree), 1);
    d.set_tree(&tree);
    let mut out = d.write().expect("writes");
    let label = |v: &str| utf16(&format!("{{{v}}}"));
    assert_eq!(replace(&mut out[..0x100], &label(OLD), &label(NEW)), 1);

    let raw = RawModel::parse(&out).expect("reads");
    assert_eq!(raw.version, format!("{{{NEW}}}"));
    assert!(Build::of_model(&raw).is_none(), "{NEW}: a listed build");
    assert_eq!(word(&out), ZERO);
    out
}

fn word(bytes: &[u8]) -> Vec<u8> {
    let tree = root(bytes);
    let defaults = all_below(&tree, 0x5FB4);
    assert_eq!(defaults.len(), 1);
    leaf(only(defaults[0], 0x5FC5, "dimension defaults")).to_vec()
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let w = m.to_bytes(&options).unwrap_or_else(|e| panic!("{e}"));
    (w.bytes, w.notes)
}

fn display_notes(notes: &[Note]) -> usize {
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::DisplayRecord);
    notes.iter().filter(|n| n.kind() == kind).count()
}

#[test]
fn the_census_rewrite_keeps_the_word() {
    let census =
        census::census(&fixture(), false, "value_5fc5").unwrap_or_else(|_| panic!("not compared"));
    let lost: Vec<_> = (census.diffs.iter())
        .filter(|d| d.class == census::Class::Loss && d.path.ends_with("/5fc5"))
        .map(|d| (census::show(&d.source), census::show(&d.written)))
        .collect();
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
fn the_public_rewrite_keeps_the_word() {
    let m = Model::parse(&fixture()).expect("reads");
    let (out, notes) = write(&m, Release::R2024);
    assert_eq!(word(&out), ZERO);
    assert_eq!(display_notes(&notes), 0);
}

#[test]
fn edited_defaults_take_the_writers_word() {
    let mut m = Model::parse(&fixture()).expect("reads");
    let mut defaults = m.dimension_defaults().expect("defaults");
    defaults.color = Color {
        r: 9,
        g: 8,
        b: 7,
        a: 255,
    };
    m.set_dimension_defaults(Some(defaults)).unwrap();
    let (out, notes) = write(&m, Release::R2024);
    assert_eq!(word(&out), WRITERS);
    assert_eq!(display_notes(&notes), 1);
}

#[test]
fn another_release_takes_the_writers_word() {
    let m = Model::parse(&fixture()).expect("reads");
    let (out, notes) = write(&m, Release::R2027);
    assert_eq!(word(&out), WRITERS);
    assert_eq!(display_notes(&notes), 1);
}
