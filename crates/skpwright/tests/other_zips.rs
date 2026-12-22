//! A 2026-container file whose archive another writer laid out is written
//! back byte for byte while nothing in it is edited, and as a valid archive
//! once something is.

mod common;
#[path = "common/other_zip.rs"]
mod other_zip;

use common::corpus_bytes;
use other_zip::{
    entries, locals_reversed, relaid, relaid_storing, with_comment, with_wrong_descriptor, Layout,
};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::ArchiveDocument as Document;

const BOX: &str = "2026/box-component.skp";

fn written_as_read(file: &[u8], label: &str) {
    Model::parse(file).expect("the fixture reads");
    let out = Document::open(file).unwrap().write().unwrap();
    let first = out.iter().zip(file).position(|(a, b)| a != b);
    assert!(
        out == file,
        "{label}: {} bytes written, {} read, first difference at {first:x?}",
        out.len(),
        file.len()
    );
}

fn rewritten_as_read(layout: Layout) {
    written_as_read(&relaid(&corpus_bytes(BOX), layout), &format!("{layout:?}"));
}

#[test]
fn an_archive_with_data_descriptors_is_written_as_read() {
    rewritten_as_read(Layout::Streaming);
}

#[test]
fn an_archive_with_its_own_central_directory_fields_is_written_as_read() {
    rewritten_as_read(Layout::Seeking);
}

#[test]
fn an_archive_with_an_end_of_central_directory_comment_is_written_as_read() {
    let file = relaid(&corpus_bytes(BOX), Layout::Seeking);
    let file = with_comment(&file, b"written by another tool");
    written_as_read(&file, "comment");
}

#[test]
fn an_archive_with_local_entries_in_another_order_is_written_as_read() {
    let file = relaid(&corpus_bytes(BOX), Layout::Seeking);
    written_as_read(&locals_reversed(&file), "reversed local entries");
}

/// The entry the stored-entry fixture holds uncompressed, and the first
/// entry of the archive, whose descriptor the disagreeing fixture changes.
const THUMBNAIL: &str = "meta/model_thumbnail.png";

fn zip64_fixture() -> Vec<u8> {
    relaid(&corpus_bytes(BOX), Layout::Zip64Streaming)
}

fn wrong_descriptor_fixture() -> Vec<u8> {
    with_wrong_descriptor(&relaid(&corpus_bytes(BOX), Layout::Streaming))
}

fn stored_fixture() -> Vec<u8> {
    let file = corpus_bytes(BOX);
    let content = Document::open(&file)
        .unwrap()
        .entry(THUMBNAIL)
        .expect("a thumbnail")
        .to_vec();
    relaid_storing(&file, Layout::Seeking, THUMBNAIL, &content)
}

#[test]
fn an_archive_with_zip64_data_descriptors_is_written_as_read() {
    written_as_read(&zip64_fixture(), "ZIP64 descriptors");
}

#[test]
fn an_archive_with_a_disagreeing_data_descriptor_is_written_as_read() {
    written_as_read(&wrong_descriptor_fixture(), "disagreeing descriptor");
}

#[test]
fn an_archive_with_a_stored_entry_is_written_as_read() {
    written_as_read(&stored_fixture(), "stored entry");
}

// ----------------------------------------------------------------- verify

/// The writer lays an archive out as SketchUp does, so a file another
/// writer laid out does not reproduce from its parts; the saved file does.
#[test]
fn verify_reports_an_archive_another_writer_laid_out() {
    let saved = corpus_bytes(BOX);
    skpwright::verify(&saved).expect("the saved file");
    let seeking = relaid(&saved, Layout::Seeking);
    for (label, file) in [
        ("data descriptors", relaid(&saved, Layout::Streaming)),
        ("central directory fields", seeking.clone()),
        (
            "comment",
            with_comment(&seeking, b"written by another tool"),
        ),
        ("reversed local entries", locals_reversed(&seeking)),
        ("ZIP64 descriptors", zip64_fixture()),
        ("disagreeing descriptor", wrong_descriptor_fixture()),
        ("stored entry", stored_fixture()),
    ] {
        for result in [
            skpwright::verify(&file),
            Document::open(&file).unwrap().verify(&file),
        ] {
            let e = result.expect_err(label).to_string();
            assert!(e.contains("does not reproduce"), "{label}: {e}");
        }
    }
}

// ----------------------------------------------------------------- edited

/// Each entry's name and decoded content.
fn contents(d: &Document) -> Vec<(String, Vec<u8>)> {
    d.entry_names()
        .iter()
        .map(|n| (n.to_string(), d.entry(n).unwrap().to_vec()))
        .collect()
}

/// `file` after an edit is a valid archive that holds the edited entries,
/// reads, and reproduces from itself. The edits: an entry added, which
/// leaves every read entry as it was, and the first entry replaced.
fn writes_a_valid_archive_after_an_edit(file: &[u8]) {
    for edit in ["an added entry", "a replaced entry"] {
        let mut d = Document::open(file).unwrap();
        if edit == "an added entry" {
            d.set_entry("classifications/added.skc", b"added".to_vec());
        } else {
            let mut content = d.entry(THUMBNAIL).unwrap().to_vec();
            content.push(0);
            d.set_entry(THUMBNAIL, content);
        }
        let out = d.write().unwrap();
        entries(&out);
        let back = Document::open(&out).unwrap_or_else(|e| panic!("{edit}: {e}"));
        assert_eq!(contents(&back), contents(&d), "{edit}");
        Model::parse(&out).unwrap_or_else(|e| panic!("{edit}: {e}"));
        skpwright::verify(&out).unwrap_or_else(|e| panic!("{edit}: {e}"));
    }
}

#[test]
fn an_edited_archive_with_zip64_data_descriptors_is_valid() {
    writes_a_valid_archive_after_an_edit(&zip64_fixture());
}

#[test]
fn an_edited_archive_with_a_disagreeing_data_descriptor_is_valid() {
    writes_a_valid_archive_after_an_edit(&wrong_descriptor_fixture());
}

/// Passes before the change.
#[test]
fn an_edited_archive_with_a_stored_entry_is_valid() {
    writes_a_valid_archive_after_an_edit(&stored_fixture());
}

/// Passes before the change: an edit of a file SketchUp saved rewrites the
/// edited entry's sums and nothing else around any stream.
#[test]
fn an_edited_saved_file_keeps_every_other_byte_of_its_entries() {
    let file = corpus_bytes(BOX);
    let mut d = Document::open(&file).unwrap();
    let mut content = d.entry(THUMBNAIL).unwrap().to_vec();
    content.push(0);
    d.set_entry(THUMBNAIL, content);
    let out = d.write().unwrap();

    let (before, after) = (entries(&file), entries(&out));
    assert_eq!(after.len(), before.len());
    for (a, b) in after.iter().zip(&before) {
        assert_eq!(a.name, b.name);
        assert!(a.after.is_empty(), "{}", a.name);
        if a.name != THUMBNAIL {
            assert_eq!(a, b);
            continue;
        }
        // CRC-32 and sizes: 12 bytes, at 14 and at 16.
        let without = |r: &[u8], at: usize| [&r[..at], &r[at + 12..]].concat();
        assert_ne!(a.stream, b.stream);
        assert_eq!(without(&a.local, 14), without(&b.local, 14), "local");
        assert_eq!(without(&a.central, 16), without(&b.central, 16), "central");
    }
    // The header, up to the integrity word that ends it, and the end
    // record's form.
    let start = |d: &[u8]| d.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
    let at = start(&file);
    assert_eq!(start(&out), at);
    assert_eq!(out[..at - 4], file[..at - 4]);
    assert_eq!(out[out.len() - 22..][..12], file[file.len() - 22..][..12]);
    assert_eq!(out[out.len() - 2..], [0, 0]);
}
