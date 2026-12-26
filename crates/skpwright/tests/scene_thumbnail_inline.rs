//! §16.15: a scene's preview `0x7158` holds either the path of an archive
//! entry (`0x2134`) or the PNG itself (`0x2135`). SketchUp 2027 saves the
//! second form for a scene with an empty name. The file here is made from
//! a written one by moving the entry's bytes into the record.

mod common;
mod written;

use common::model;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Record};
use skpwright::{Diagnostic, Release};
use written::env;

/// The PNG signature and a marker: a preview is carried as bytes, not
/// decoded.
const PREVIEW: &[u8] = b"\x89PNG\r\n\x1a\ninline preview";

fn write(m: &Model) -> Vec<u8> {
    m.to_archive_with(ArchiveTarget::Release(Release::R2027), env())
        .unwrap()
        .0
}

/// Put `png` inline in the preview naming `path`, keeping the path record
/// if `keep_path`; returns how many previews were changed.
fn inline(r: &mut Record, path: &str, png: &[u8], keep_path: bool) -> usize {
    if r.tag == 0x7158 && r.get(0x2134).is_some_and(|p| p.text() == path) {
        r.set(Record::leaf(0x2135, png));
        if !keep_path {
            r.remove(0x2134);
        }
        return 1;
    }
    match r.children_mut() {
        Some(kids) => kids
            .iter_mut()
            .map(|k| inline(k, path, png, keep_path))
            .sum(),
        None => 0,
    }
}

/// A 2027 file of two scenes whose second, unnamed one holds `png` inline:
/// instead of the path of its entry, or beside it if `keep_path`.
fn preview_file(png: &[u8], keep_path: bool) -> Vec<u8> {
    let mut m = model("2017/two-scenes.skp");
    m.scenes[1].name = String::new();
    m.scenes[1].in_animation = false;
    m.scenes[1].thumbnail = Some(PREVIEW.to_vec());

    let mut doc = ArchiveDocument::open(&write(&m)).unwrap();
    let path = doc
        .entry_names()
        .into_iter()
        .find(|n| n.starts_with("scene_thumbnails/") && doc.entry(n) == Some(PREVIEW))
        .expect("the written preview")
        .to_string();
    let mut tree = doc.tree().unwrap();
    assert_eq!(inline(&mut tree, &path, png, keep_path), 1);
    doc.set_tree(&tree);
    if !keep_path {
        assert!(doc.remove_entry(&path));
    }
    doc.write().unwrap()
}

#[test]
fn an_inline_scene_thumbnail_is_read_and_kept() {
    let read = Model::parse(&preview_file(PREVIEW, false)).unwrap();
    assert_eq!(read.scenes[1].thumbnail.as_deref(), Some(PREVIEW));
    assert_eq!(read.diagnostics, vec![], "nothing is skipped");

    let back = Model::parse(&write(&read)).unwrap();
    assert_eq!(back.scenes[1].thumbnail.as_deref(), Some(PREVIEW));
    assert_eq!(back.diagnostics, vec![]);
}

/// The path wins over an inline preview beside it, and the record that is
/// not read is reported.
#[test]
fn an_inline_preview_beside_a_path_is_reported() {
    let other: &[u8] = b"\x89PNG\r\n\x1a\nanother preview";
    let read = Model::parse(&preview_file(other, true)).unwrap();
    assert_eq!(read.scenes[1].thumbnail.as_deref(), Some(PREVIEW));
    let [Diagnostic::Skipped { class, bytes, .. }] = &read.diagnostics[..] else {
        panic!("one skipped record: {:?}", read.diagnostics);
    };
    assert_eq!(class, "unknown 0x7158 child record 0x2135");
    assert_eq!(*bytes, other.len() + 6);
}

#[test]
fn an_empty_inline_preview_is_no_thumbnail() {
    let read = Model::parse(&preview_file(b"", false)).unwrap();
    assert_eq!(read.scenes[1].thumbnail, None);
    assert_eq!(read.diagnostics, vec![]);
}
