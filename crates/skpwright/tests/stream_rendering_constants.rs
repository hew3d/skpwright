//! The bytes of the stream container's rendering block that no setting holds
//! (§10.7; rulings R22.3, R22.7). The writer takes them from one table, so a
//! file holding another value loses it on a write: the reader compares them
//! and reports one `Skipped`, the model is read in part and a write counts it
//! in `UnreadRecords`. The value is not carried.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::raw::RawModel;
use skpwright::{Diagnostic, Model, NoteKind, Release, WriteEnv, WriteOptions};

/// The f64 at +165 of every block of the committed files: it locates them.
const SIGN: [u8; 8] = 0x3FD6_5718_4AE7_4488u64.to_le_bytes();

/// The spans of the 2017 block that the release numbered `major` holds, in
/// the order it holds them (§14; from 206 on, the bytes 2018 and later add).
fn block_parts(major: u32) -> &'static [(usize, usize)] {
    match major {
        3 => &[(0, 45), (56, 87), (121, 125), (129, 174)],
        4 => &[(0, 45), (56, 87), (121, 174)],
        5 => &[(0, 87), (121, 178)],
        6 => &[(0, 179)],
        7 => &[(0, 187)],
        18 => &[(0, 160), (206, 211), (160, 206)],
        19 => &[(0, 7), (211, 212), (7, 160), (206, 211), (160, 206)],
        20 => &[
            (0, 7),
            (211, 212),
            (7, 57),
            (212, 213),
            (57, 160),
            (206, 211),
            (160, 206),
        ],
        _ => &[(0, 206)],
    }
}

/// Where the block holds 2017 offset `at`.
fn held_at(major: u32, at: usize) -> usize {
    let mut start = 0;
    for &(a, b) in block_parts(major) {
        if (a..b).contains(&at) {
            return start + at - a;
        }
        start += b - a;
    }
    panic!("release {major} holds no +{at}");
}

fn major_of(file: &[u8]) -> u32 {
    let model = RawModel::parse(file).expect("the file reads");
    let version = model.version.trim_start_matches('{');
    version.split('.').next().unwrap().parse().unwrap()
}

/// The starts of the rendering blocks, the view's first.
fn blocks(file: &[u8]) -> Vec<usize> {
    let at = held_at(major_of(file), 165);
    (0..file.len() - SIGN.len())
        .filter(|&i| file[i..i + SIGN.len()] == SIGN)
        .map(|i| i - at)
        .collect()
}

/// Where byte `offset` of the block numbered `block` lies in the file; 206
/// and on are the tail after the view's block.
fn position(file: &[u8], block: usize, offset: usize) -> usize {
    let major = major_of(file);
    let base = blocks(file)[block];
    if offset >= 206 {
        assert_eq!(block, 0, "only the view's block has a tail");
        let len: usize = block_parts(major).iter().map(|(a, b)| b - a).sum();
        base + len + (offset - 206)
    } else {
        base + held_at(major, offset)
    }
}

/// `name` with one byte of a block changed.
fn patched(name: &str, block: usize, offset: usize) -> (Vec<u8>, usize) {
    let mut file = corpus_bytes(name);
    let at = position(&file, block, offset);
    file[at] ^= 1;
    (file, at)
}

fn skipped(m: &Model) -> Vec<String> {
    (m.diagnostics().iter())
        .filter_map(|d| match d {
            Diagnostic::Skipped { class, .. } => Some(class.clone()),
            _ => None,
        })
        .collect()
}

fn options(release: Release) -> WriteOptions {
    WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked()
}

/// One `Skipped` naming the block and the field's offset, the model read in
/// part, one count in each write, and the value not carried: a 2017 write
/// holds the constant again.
fn reported(name: &str, block: usize, offset: usize, field: usize) {
    let what = format!("+{offset} of block {block} of {name}");
    let (file, _) = patched(name, block, offset);
    let m = Model::parse(&file).expect("the file reads");
    let found = skipped(&m);
    assert_eq!(found.len(), 1, "{what}: {found:?}");
    assert!(
        found[0].starts_with("constant ")
            && found[0].contains("holds another value")
            && found[0].contains("rendering")
            && found[0].contains(&format!("+{field}")),
        "{what}: {}",
        found[0]
    );
    assert!(m.read_in_part(), "{what}");
    for release in [Release::R2027, Release::R2017] {
        let written = m.to_bytes(&options(release)).expect("written");
        let of = |kind| {
            (written.notes.iter())
                .filter(|n| n.kind() == kind)
                .collect::<Vec<_>>()
        };
        let unread = of(NoteKind::UnreadRecords);
        assert_eq!(
            unread.len(),
            1,
            "{what} at {release:?}: {:?}",
            written.notes
        );
        assert_eq!(unread[0].count(), Some(1), "{what} at {release:?}");
        assert_eq!(of(NoteKind::ReadInPart).len(), 1, "{what} at {release:?}");
        let back = Model::parse(&written.bytes).expect("reread");
        assert!(skipped(&back).is_empty(), "{what} at {release:?}: carried");
    }
}

/// Every field, in the view's block of a 2017 file; a byte inside a field of
/// several names the field.
#[test]
fn another_value_in_the_view_block_is_reported() {
    let name = "2017/box.skp";
    for (offset, field) in [
        (55, 55),
        (57, 57),
        (60, 57),
        (109, 109),
        (112, 109),
        (164, 164),
        (165 + 7, 165),
        (173, 173),
    ] {
        reported(name, 0, offset, field);
    }
}

/// The f64 at +165 itself.
#[test]
fn another_f64_at_165_is_reported() {
    let name = "2017/box.skp";
    let mut file = corpus_bytes(name);
    let at = position(&file, 0, 165);
    file[at..at + 8].copy_from_slice(&0.5f64.to_le_bytes());
    let m = Model::parse(&file).expect("the file reads");
    let found = skipped(&m);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("+165"), "{}", found[0]);
}

/// The tail after the view's block: 8 bytes from release 6, 4 before.
#[test]
fn another_value_in_the_view_tail_is_reported() {
    reported("2017/box.skp", 0, 206, 206);
    reported("2017/box.skp", 0, 210, 206);
    reported("5/box.skp", 0, 206, 206);
}

/// A scene's block is built from the same table.
#[test]
fn another_value_in_a_scene_block_is_reported() {
    let name = "2017/two-scenes.skp";
    assert!(blocks(&corpus_bytes(name)).len() > 1, "the premise");
    reported(name, 1, 164, 164);
}

/// The offsets are those of the 2017 block, whatever the release holds: the
/// bytes 2018 and later insert, and those earlier releases lack, move them.
#[test]
fn another_value_is_found_where_each_release_holds_it() {
    for name in ["3/box.skp", "5/box.skp", "8/box.skp"] {
        reported(name, 0, 164, 164);
    }
    for name in ["2018/box.skp", "2019/box.skp", "2020/box.skp"] {
        reported(name, 0, 57, 57);
        reported(name, 0, 164, 164);
    }
}

/// `+113` to `+116` are read as `edge_type` and written from it in both
/// containers: another value there is kept, not reported.
#[test]
fn the_edge_type_bytes_are_kept_and_not_reported() {
    let (file, _) = patched("2017/box.skp", 0, 113);
    let m = Model::parse(&file).expect("the file reads");
    assert!(skipped(&m).is_empty(), "{:?}", skipped(&m));
    let edge_type = |m: &Model| m.rendering().expect("display settings").edge_type;
    assert_eq!(edge_type(&m), Some(1));
    let written = m.to_bytes(&options(Release::R2017)).expect("written");
    assert_eq!(edge_type(&Model::parse(&written.bytes).unwrap()), Some(1));
}

/// No committed stream file holds another value.
#[test]
fn no_committed_stream_file_is_reported() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut stack = vec![root];
    let mut read = 0;
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("a directory").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|x| x != "skp") {
                continue;
            }
            let bytes = std::fs::read(&path).expect("read a corpus file");
            if skpwright::detect_container(&bytes) != skpwright::Container::Stream {
                continue;
            }
            let m = Model::parse(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let constants: Vec<String> = skipped(&m)
                .into_iter()
                .filter(|c| c.starts_with("constant "))
                .collect();
            assert!(constants.is_empty(), "{}: {constants:?}", path.display());
            read += 1;
        }
    }
    assert!(read > 300, "{read} committed stream files");
}
