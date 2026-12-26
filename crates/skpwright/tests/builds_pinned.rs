//! Real files of five builds the stream reader once refused, pinned by
//! hash and not committed (`corpus/builds.sha256`: `<sha256>`, two spaces,
//! a tag for the rule the file witnesses). With `SKPWRIGHT_BUILDS_DIR`
//! naming the collection root (it holds a `MANIFEST.tsv` that maps hashes
//! to paths), each file is found by its hash and must read whole by the
//! grammar, repack to its own bytes, read with no constant lost and show the
//! rule it witnesses.
//! Unset, the tests pass without running.
//!
//! The witnesses (candidates: one file each):
//! - `no-layer-group`: a build labeled 2020 whose map has no
//!   `CLayerGroup`, and so no group block after the active layer;
//! - `stream-21`: a stream-container file labeled 21 whose map is 2020's
//!   with `CLayerGroup` 3 and `CViewPage` 14, and whose group blocks end
//!   in six zero bytes;
//! - `early-7`: an early build of release 7 whose map has
//!   `CRenderingOptions` 32, with the display settings of release 6 (179
//!   bytes) and no final anti-aliased-textures byte;
//! - `attribute-transform`: a release 8 file with an attribute value of
//!   type `0x14` (13 doubles) under the key `Transform` of the dictionary
//!   `Paste`;
//! - `ansi-3`: a release 3 file whose strings are `<len:u8> bytes`, with a
//!   space whose empty layer list has no active-layer pointer.
mod common;

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::StreamDocument;
use skpwright::Diagnostic;

const LIST: &str = "../../corpus/builds.sha256";

/// (hash, tag) of each line of the list.
fn listed() -> Vec<(String, String)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(LIST);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .map(|l| {
            let (h, t) = l
                .split_once("  ")
                .unwrap_or_else(|| panic!("malformed line {l:?}"));
            (h.to_string(), t.to_string())
        })
        .collect()
}

#[test]
fn the_list_names_each_build_once_by_hash() {
    let list = listed();
    let mut tags: Vec<&str> = list.iter().map(|e| e.1.as_str()).collect();
    tags.sort();
    assert_eq!(
        tags,
        [
            "ansi-3",
            "attribute-transform",
            "early-7",
            "no-layer-group",
            "stream-21"
        ]
    );
    for (hash, _) in &list {
        assert!(
            hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
            "{hash}"
        );
    }
}

/// The file the list pins under `tag`, found by its hash in the
/// collection's manifest; `None` when `SKPWRIGHT_BUILDS_DIR` is unset.
fn pinned(tag: &str) -> Option<Vec<u8>> {
    let root = PathBuf::from(std::env::var_os("SKPWRIGHT_BUILDS_DIR")?);
    let hash = listed()
        .into_iter()
        .find(|e| e.1 == tag)
        .unwrap_or_else(|| panic!("no {tag} in the list"))
        .0;
    Some(common::pinned_file(&root, &hash, tag))
}

/// Read whole by the grammar and reproduced byte for byte, by the model's
/// reader too, with no desync.
fn reads_whole(tag: &str, d: &[u8]) -> Model {
    let mut doc = StreamDocument::open(d).unwrap_or_else(|e| panic!("{tag}: open: {e}"));
    doc.verify()
        .unwrap_or_else(|e| panic!("{tag}: verify: {e}"));
    doc.repack()
        .unwrap_or_else(|e| panic!("{tag}: repack: {e}"));
    assert!(doc.write() == d, "{tag}: the repack differs from the file");
    let m = Model::parse(d).unwrap_or_else(|e| panic!("{tag}: {e}"));
    assert!(
        matches!(m.diagnostics.first(), Some(Diagnostic::WholeFile)),
        "{tag}: not read whole by the grammar: {:?}",
        m.diagnostics
    );
    assert!(
        m.diagnostics.iter().all(|x| !x.is_desync()),
        "{tag}: {:?}",
        m.diagnostics
    );
    let lost: Vec<&Diagnostic> = (m.diagnostics.iter())
        .filter(|d| matches!(d, Diagnostic::Skipped { class, .. } if class.starts_with("constant")))
        .collect();
    assert!(lost.is_empty(), "{tag}: {lost:?}");
    m
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
}

fn positions(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    (0..=hay.len().saturating_sub(needle.len()))
        .filter(|&i| hay[i..].starts_with(needle))
        .collect()
}

/// A class's version in the file's own table (the version map sits in the
/// first kilobytes, each entry `ff fe ff`, length, name, `u32`).
fn class_version(d: &[u8], class: &str) -> Option<u32> {
    let mut needle = vec![0xff, 0xfe, 0xff, class.len() as u8];
    needle.extend(utf16(class));
    let at = positions(&d[..d.len().min(0x1000)], &needle);
    assert!(at.len() <= 1, "{class} is named twice in the table");
    let end = at.first()? + needle.len();
    Some(u32::from_le_bytes(d[end..end + 4].try_into().unwrap()))
}

/// What follows the active layer of a space from 2020: three zero bytes, an
/// empty string, an empty list and five zero bytes.
const GROUP_BLOCK: [u8; 16] = [0, 0, 0, 0xff, 0xfe, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// An intermediate build labeled 2020: no `CLayerGroup` in its map, no
/// group block anywhere, and the one definition it holds is read.
#[test]
fn the_build_labelled_2020_without_a_layer_group_reads_whole() {
    let Some(d) = pinned("no-layer-group") else {
        return;
    };
    assert_eq!(class_version(&d, "CLayerGroup"), None);
    assert!(positions(&d, &GROUP_BLOCK).is_empty());
    let m = reads_whole("no-layer-group", &d);
    assert_eq!(m.version, "{20.0.0}");
    assert_eq!(m.definitions.len(), 1);
}

/// A stream file labeled 21: 2020's map with `CLayerGroup` 3 and
/// `CViewPage` 14; the model and each of its definitions hold a group
/// block that ends in a sixth zero byte (11 of them, measured on the file).
#[test]
fn the_stream_file_labelled_21_reads_whole() {
    let Some(d) = pinned("stream-21") else {
        return;
    };
    assert_eq!(class_version(&d, "CLayerGroup"), Some(3));
    assert_eq!(class_version(&d, "CViewPage"), Some(14));
    let blocks = positions(&d, &GROUP_BLOCK);
    assert_eq!(blocks.len(), 11);
    assert!(blocks.iter().all(|&at| d[at + 16] == 0));
    let m = reads_whole("stream-21", &d);
    assert_eq!(m.version, "{21.0.0}");
    assert_eq!(m.release(), None);
    assert_eq!(m.definitions.len(), 10);
}

/// The early build of release 7: `CRenderingOptions` 32 (release 6's), a
/// file that ends 12 zero bytes after the last non-zero one, with no final
/// byte (a regular release 7 file ends in `01`).
#[test]
fn the_early_release_7_build_reads_whole() {
    let Some(d) = pinned("early-7") else {
        return;
    };
    assert_eq!(class_version(&d, "CRenderingOptions"), Some(32));
    assert_eq!(class_version(&d, "CBackgroundImage"), Some(6));
    assert_eq!(class_version(&d, "CSketchUpModel"), Some(21));
    assert!(d[d.len() - 12..].iter().all(|&b| b == 0));
    let m = reads_whole("early-7", &d);
    assert_eq!(m.version, "{7.0.4591}");
}

/// Every `Transform` entry in the model's dictionaries named `Paste`,
/// with the dictionary tree walked to its depth.
fn transforms(m: &Model) -> Vec<[f64; 13]> {
    fn walk(d: &skpwright::Dictionary, out: &mut Vec<[f64; 13]>) {
        if d.name == "Paste" {
            out.extend(
                d.entries
                    .iter()
                    .filter(|e| e.0 == "Transform")
                    .map(|e| match e.1 {
                        skpwright::Value::Transform(t) => t,
                        ref other => panic!("not a transform: {other:?}"),
                    }),
            );
        }
        d.children.iter().for_each(|c| walk(c, out));
    }
    let mut out = Vec::new();
    for a in &m.dictionaries {
        a.dictionaries.iter().for_each(|d| walk(d, &mut out));
    }
    out
}

/// A release 8 file with an attribute of type `0x14`: 13 doubles, the
/// last one 1.0, read as one value `Transform` of the dictionary `Paste`.
/// The value is compared with the 104 bytes the file holds after the key.
#[test]
fn the_attribute_of_type_0x14_reads_whole_as_a_transform() {
    let Some(d) = pinned("attribute-transform") else {
        return;
    };
    let mut key = utf16("Transform");
    key.push(0x14);
    let at = positions(&d, &key);
    assert_eq!(at.len(), 1, "one Transform entry of type 0x14");
    let from = at[0] + key.len();
    let want: Vec<f64> = (0..13)
        .map(|i| f64::from_le_bytes(d[from + 8 * i..from + 8 * i + 8].try_into().unwrap()))
        .collect();
    assert_eq!(want[12], 1.0);
    let m = reads_whole("attribute-transform", &d);
    let got = transforms(&m);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].to_vec(), want);
    // The JSON holds it as `["transform", [13 numbers]]`.
    let found = common::json_transforms(&m.to_json());
    assert_eq!(found.len(), 1, "{found:?}");
    let json_numbers = &found[0];
    assert_eq!(json_numbers.len(), 13);
    for (a, b) in json_numbers.iter().zip(&want) {
        assert!((a - b).abs() < 1e-6, "{json_numbers:?} against {want:?}");
    }
}

/// A release 3 file with 8-bit strings: it starts with a length, not
/// `ff fe ff`, and reads whole, with its empty-list space (no
/// active-layer pointer) and its 8-bit flag kept, since it repacks.
#[test]
fn the_release_3_file_with_8_bit_strings_reads_whole() {
    let Some(d) = pinned("ansi-3") else {
        return;
    };
    assert_eq!(d[0], 0x0e, "the first string is `<len:u8> bytes`");
    assert_eq!(&d[1..15], b"SketchUp Model");
    assert_eq!(&d[16..24], b"{3.1.33}");
    let m = reads_whole("ansi-3", &d);
    assert_eq!(m.version, "{3.1.33}");
    assert_eq!(m.release(), Some(skpwright::Release::R3));
}
