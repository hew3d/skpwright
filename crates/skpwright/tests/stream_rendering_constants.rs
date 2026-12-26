//! The bytes of the stream container's rendering block that no setting holds
//! (§10.7). The writer takes them from one table: the reader compares them,
//! reports another value as an `UnusualValue` and keeps it. A write of a
//! stream release that stores the field holds it again, and a write of the
//! 2021+ container counts it.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::raw::RawModel;
use skpwright::{CarriedFamily, Diagnostic, Model, NoteKind, Release, WriteEnv, WriteOptions};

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

/// The classes of the values kept, each with its first offset and its count.
fn unusual(m: &Model) -> Vec<(String, usize, usize)> {
    (m.diagnostics().iter())
        .filter_map(|d| match d {
            Diagnostic::UnusualValue { class, at, count } => Some((class.clone(), *at, *count)),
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

/// One `UnusualValue` naming the field's offset, at its place; the model not
/// read in part; a 2017 write, and one of the file's own release, holding the
/// value; a 2021+ write counting one constant.
fn kept(name: &str, block: usize, offset: usize, field: usize) {
    let what = format!("+{offset} of block {block} of {name}");
    let (file, at) = patched(name, block, offset);
    let m = Model::parse(&file).expect("the file reads");
    let class = format!("constant stream rendering +{field}");
    assert_eq!(unusual(&m), [(class, at - (offset - field), 1)], "{what}");
    assert_eq!(skipped(&m), Vec::<String>::new(), "{what}");
    assert!(!m.read_in_part(), "{what}");
    let own = m.release().expect("a release");
    // Before release 6 the tail is four bytes, and not the eight of 2017.
    let crosses = field != 206 || own >= Release::R6;
    for release in [own, Release::R2017, Release::R2027] {
        let written = m.to_bytes(&options(release)).expect("written");
        let count = |kind| written.notes.iter().filter(|n| n.kind() == kind).count();
        assert_eq!(count(NoteKind::UnreadRecords), 0, "{what} at {release:?}");
        assert_eq!(count(NoteKind::ReadInPart), 0, "{what} at {release:?}");
        let lost: Vec<_> = (written.notes.iter())
            .filter(|n| n.kind() == NoteKind::CarriedValueReplaced(CarriedFamily::Constant))
            .map(|n| n.count())
            .collect();
        let holds = release == own || (release == Release::R2017 && crosses);
        let expected = if holds { vec![] } else { vec![Some(1)] };
        assert_eq!(lost, expected, "{what} at {release:?}");
        let back = Model::parse(&written.bytes).expect("reread");
        assert_eq!(unusual(&back).len(), usize::from(holds), "{what}");
        // The f64 at +165 locates the blocks.
        if holds && field != 165 {
            let of = |f: &[u8]| f[position(f, block, offset)];
            assert_eq!(of(&written.bytes), of(&file), "{what} at {release:?}");
        }
    }
}

/// Every field, in the view's block of a 2017 file; a byte inside a field of
/// several names the field.
#[test]
fn another_value_in_the_view_block_is_kept() {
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
        kept(name, 0, offset, field);
    }
}

/// The f64 at +165 itself.
#[test]
fn another_f64_at_165_is_kept() {
    let name = "2017/box.skp";
    let mut file = corpus_bytes(name);
    let at = position(&file, 0, 165);
    file[at..at + 8].copy_from_slice(&0.5f64.to_le_bytes());
    let m = Model::parse(&file).expect("the file reads");
    let class = "constant stream rendering +165".to_string();
    assert_eq!(unusual(&m), [(class, at, 1)]);
    let written = m.to_bytes(&options(Release::R2017)).expect("written");
    let back = Model::parse(&written.bytes).expect("reread");
    assert_eq!(unusual(&back).len(), 1, "written back");
}

/// The tail after the view's block: 8 bytes from release 6, 4 before.
#[test]
fn another_value_in_the_view_tail_is_kept() {
    kept("2017/box.skp", 0, 206, 206);
    kept("2017/box.skp", 0, 210, 206);
    kept("5/box.skp", 0, 206, 206);
}

/// A scene's block is built from the same table.
#[test]
fn another_value_in_a_scene_block_is_kept() {
    let name = "2017/two-scenes.skp";
    assert!(blocks(&corpus_bytes(name)).len() > 1, "the premise");
    kept(name, 1, 164, 164);
}

/// The offsets are those of the 2017 block, whatever the release holds: the
/// bytes 2018 and later insert, and those earlier releases lack, move them.
#[test]
fn another_value_is_found_where_each_release_holds_it() {
    for name in ["3/box.skp", "5/box.skp", "8/box.skp"] {
        kept(name, 0, 164, 164);
    }
    for name in ["2018/box.skp", "2019/box.skp", "2020/box.skp"] {
        kept(name, 0, 57, 57);
        kept(name, 0, 164, 164);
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
            let constants: Vec<String> = (skipped(&m).into_iter())
                .chain(unusual(&m).into_iter().map(|x| x.0))
                .filter(|c| c.contains("rendering"))
                .filter(|c| c.starts_with("constant "))
                .collect();
            assert!(constants.is_empty(), "{}: {constants:?}", path.display());
            read += 1;
        }
    }
    assert!(read > 300, "{read} committed stream files");
}
