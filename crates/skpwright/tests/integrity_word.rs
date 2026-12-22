//! The header's integrity word (spec §16.15) is one expression over the
//! entries of the archive, wherever `meta/meta.dat` is and whether there is
//! one. Read from written bytes; the expression here is the test's own.
//! Committed files hold two thumbnails, so the other layouts are made from
//! them; no confirmed save holds no thumbnail or no `meta.dat` (candidates).
//!
//! A `VFF` block holds the word in every layout of the bytes before it.
//!
//! With `SKPWRIGHT_SAVES21_DIR` naming the collection of third-party files,
//! the confirmed saves with one thumbnail and two files with other block
//! layouts are checked too. They are found by size and hash. Unset, those
//! tests pass without running.
mod common;

use std::path::{Path, PathBuf};

use common::{corpus_bytes, sha256};
use skpwright::unstable::ArchiveDocument as Document;

/// (size, sha256) of the confirmed saves with one thumbnail, each with
/// `meta/meta.dat` as the second entry.
const ONE_THUMBNAIL: [(u64, &str); 14] = [
    (
        152985,
        "ed3cea93153f0c3ad7808e7a3097a82308873def2f9393ef28cd914226bf4679",
    ),
    (
        160591,
        "e097559490daf8906b5339c59cd4e9113a2ed1208c3ff93f11a97ee8dd70defd",
    ),
    (
        168479,
        "361d660169e9703840cfc4e3cb7b9b81d34aca96010b0fd18546ddd808a92d99",
    ),
    (
        160442,
        "83daf7eb5084fd3c024334013bf820dcd87e05e335883384d70c9c509d688a14",
    ),
    (
        146487,
        "82a5290a0859610160ffbfb8dcab4028656489d7235fbf80a169d8282593e93a",
    ),
    (
        152788,
        "f6d7db2ae82cb784d306506a9076a6c5b454f55fdf1f2de857da11fcf121fbd3",
    ),
    (
        144540,
        "dcb63bebafc2dac32f2e017f8093a0eb49fd2e7edcfa84a092eba8c1bd42466d",
    ),
    (
        138762,
        "a0a6d4ac500e5efbae473c68434877f2188f0cf5642fe9c0eff105508b66d1ce",
    ),
    (
        42112,
        "a3237a8d9887719df8d3bb4830ee4ba18c48b33fc8ecfd327a6577bea7955d4e",
    ),
    (
        872867,
        "8e3af22b04c3f0ac6503fa1367ac7911611d7eaa5990d8ceffd5777e70f480fd",
    ),
    (
        1459889,
        "6c67bbbfc9229f18657bfdade63af896af365625e16da8fdfd0a43b5c6812316",
    ),
    (
        22759,
        "a1df89629111c20f110fba81dfecd0a44b191adb97d73d3e3c00f7c0276fbd97",
    ),
    (
        23367,
        "4911b619fd8e484e16a293b981071f76a6236dd092b66e050999fc7000956424",
    ),
    (
        138110,
        "fca5513469622b805113f690f1339aca877e875982adc951e294727b581e1410",
    ),
];

/// (size, sha256) of two files whose `VFF` block has another layout.
const OTHER_BLOCKS: [(u64, &str); 2] = [
    (
        77731,
        "83c3f1dfdba0f0501311c059b82a873fff1e6ea95bdc49f0eab43dc58d7601f6",
    ),
    (
        79078,
        "640f57790551b48f35bc2a7931240aa64606e4ac8e1ff64c663c880891fca097",
    ),
];

const THUMBNAIL: &str = "meta/model_thumbnail.png";
const PREVIEW: &str = "meta/preview_thumbnail.png";
const META: &str = "meta/meta.dat";

/// The zip CRC-32.
fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |mut c, &b| {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1));
        }
        c
    })
}

/// The u32 before the first ZIP local header.
fn stored(file: &[u8]) -> u32 {
    let at = file.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
    u32::from_le_bytes(file[at - 4..at].try_into().unwrap())
}

/// The word of the entries `file` holds: the inverted CRCs of the even
/// entries, then the CRCs less 42 of the odd ones, and the CRC of those.
fn expected(file: &[u8]) -> u32 {
    let doc = Document::open(file).unwrap();
    let crcs: Vec<u32> = doc
        .entry_names()
        .iter()
        .map(|n| crc32(doc.entry(n).unwrap()))
        .collect();
    let even = crcs.iter().step_by(2).map(|c| !c);
    let odd = crcs.iter().skip(1).step_by(2).map(|c| c.wrapping_sub(42));
    let words: Vec<u8> = even.chain(odd).flat_map(u32::to_le_bytes).collect();
    crc32(&words)
}

/// `rel` without the entries `remove` and with `meta.dat` or, without one,
/// `model.dat` edited: the written bytes.
fn edited(rel: &str, remove: &[&str]) -> Vec<u8> {
    let mut doc = Document::open(&corpus_bytes(rel)).unwrap();
    for name in remove {
        assert!(doc.remove_entry(name), "{rel}: no {name}");
    }
    let name = if remove.contains(&META) {
        "model.dat"
    } else {
        META
    };
    let mut content = doc.entry(name).unwrap().to_vec();
    content.push(0);
    doc.set_entry(name, content.clone());
    content.pop();
    doc.set_entry(name, content);
    doc.write()
        .unwrap_or_else(|e| panic!("{rel} without {remove:?}: {e}"))
}

/// The layout made by removing `remove` gets the computed word, with an odd
/// and an even number of entries, and is then left as read.
fn check_layout(remove: &[&str]) {
    for rel in ["2026/box.skp", "2027/f-hatch-pattern.skp"] {
        let out = edited(rel, remove);
        assert_eq!(stored(&out), expected(&out), "{rel} without {remove:?}");
        assert_eq!(Document::open(&out).unwrap().write().unwrap(), out, "{rel}");
    }
}

#[test]
fn an_edited_document_with_one_thumbnail_gets_the_word() {
    check_layout(&[PREVIEW]);
}

#[test]
fn an_edited_document_without_a_thumbnail_gets_the_word() {
    check_layout(&[THUMBNAIL, PREVIEW]);
}

#[test]
fn an_edited_document_without_meta_dat_gets_the_word() {
    check_layout(&[META]);
}

/// A header without the 13-byte `VFF` block holds no word, so an edit
/// leaves every byte before the archive as it was.
#[test]
fn a_header_without_a_word_is_kept_after_an_edit() {
    let start = |file: &[u8]| file.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
    let mut file = corpus_bytes("2026/box.skp");
    let at = start(&file) - 13;
    assert_eq!(&file[at..at + 3], b"VFF");
    file.drain(at..at + 13);
    let mut doc = Document::open(&file).expect("opens without the block");
    for name in [THUMBNAIL, PREVIEW, META] {
        assert!(doc.remove_entry(name), "no {name}");
    }
    let out = doc.write().unwrap();
    assert_eq!(out[..start(&out)], file[..start(&file)], "the header");
}

/// The four bytes after `VFF 08 00` in the two other layouts seen.
const OTHER_LAYOUTS: [[u8; 4]; 2] = [[0xe8, 0x03, 0x01, 0x00], [0x01, 0x00, 0xe8, 0x03]];

/// The word is written after an edit whatever the layout of the block, and
/// the rest of the header is kept.
#[test]
fn a_block_of_another_layout_gets_the_word() {
    let base = corpus_bytes("2026/box.skp");
    let start = base.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
    assert_eq!(&base[start - 13..start - 8], b"VFF\x08\x00");
    for layout in OTHER_LAYOUTS {
        let mut file = base.clone();
        file[start - 8..start - 4].copy_from_slice(&layout);
        let mut doc = Document::open(&file).unwrap();
        assert_eq!(doc.write().unwrap(), file, "{layout:02x?}: unedited");
        assert!(doc.remove_entry(PREVIEW));
        let out = doc.write().unwrap();
        assert_eq!(out[..start - 4], file[..start - 4], "{layout:02x?}");
        assert_eq!(stored(&out), expected(&out), "{layout:02x?}: the word");
    }
}

/// The corpus files agree with the expression, so it is the one the
/// third-place layout already had.
#[test]
fn the_expression_gives_the_stored_word_of_committed_files() {
    for rel in [
        "2026/box.skp",
        "2027/f-hatch-pattern.skp",
        "2025/SU_File.skp",
    ] {
        let data = corpus_bytes(rel);
        assert_eq!(expected(&data), stored(&data), "{rel}");
    }
}

fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            walk(&e.path(), out);
        } else if kind.is_file() {
            out.push((e.path(), e.metadata().map_or(0, |m| m.len())));
        }
    }
}

/// Unchanged content, a recomputed word: `Ok` when it is the stored one.
fn no_op_edit(data: &[u8]) -> Result<(), String> {
    let mut doc = Document::open(data).map_err(|e| e.to_string())?;
    let names = doc.entry_names();
    if names.get(1) != Some(&META) {
        return Err("meta.dat is not second".into());
    }
    if doc.write().map_err(|e| e.to_string())? != data {
        return Err("the unedited document differs".into());
    }
    let meta = doc.entry(META).ok_or("no meta.dat")?.to_vec();
    doc.set_entry(META, Vec::new());
    doc.set_entry(META, meta);
    let out = doc.write().map_err(|e| e.to_string())?;
    match (stored(&out), stored(data)) {
        (a, b) if a == b => Ok(()),
        (a, b) => Err(format!("word {a:#010x}, stored {b:#010x}")),
    }
}

#[test]
fn a_no_op_edit_of_a_one_thumbnail_save_gives_back_its_word() {
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return;
    };
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    let mut left: Vec<&str> = ONE_THUMBNAIL.iter().map(|f| f.1).collect();
    let mut problems = Vec::new();
    for (path, size) in files {
        if !ONE_THUMBNAIL.iter().any(|f| f.0 == size) {
            continue;
        }
        let data = std::fs::read(&path).unwrap();
        let hash = sha256(&data);
        let Some(at) = left.iter().position(|h| *h == hash) else {
            continue;
        };
        left.remove(at);
        if let Err(e) = no_op_edit(&data) {
            problems.push(format!("{}: {e}", &hash[..12]));
        }
    }
    assert!(left.is_empty(), "not found in the collection: {left:?}");
    assert!(
        problems.is_empty(),
        "{} of 14 fail:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The stored word is the expression's, and after an edit so is the written
/// one.
fn edit_of_another_layout(data: &[u8]) -> Result<(), String> {
    if stored(data) != expected(data) {
        return Err("the stored word is not the expression's".into());
    }
    let mut doc = Document::open(data).map_err(|e| e.to_string())?;
    let names = doc.entry_names();
    let name = if names.contains(&META) {
        META
    } else {
        "model.dat"
    };
    let mut content = doc.entry(name).ok_or("no entry to edit")?.to_vec();
    content.push(0);
    doc.set_entry(name, content);
    let out = doc.write().map_err(|e| e.to_string())?;
    match (stored(&out), expected(&out)) {
        (a, b) if a == b => Ok(()),
        (a, b) => Err(format!("word {a:#010x}, expected {b:#010x}")),
    }
}

#[test]
fn an_edit_of_a_save_with_another_block_layout_gets_the_word() {
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return;
    };
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    let mut left: Vec<&str> = OTHER_BLOCKS.iter().map(|f| f.1).collect();
    let mut problems = Vec::new();
    for (path, size) in files {
        if !OTHER_BLOCKS.iter().any(|f| f.0 == size) {
            continue;
        }
        let data = std::fs::read(&path).unwrap();
        let hash = sha256(&data);
        let Some(at) = left.iter().position(|h| *h == hash) else {
            continue;
        };
        left.remove(at);
        if let Err(e) = edit_of_another_layout(&data) {
            problems.push(format!("{}: {e}", &hash[..12]));
        }
    }
    assert!(left.is_empty(), "not found in the collection: {left:?}");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
