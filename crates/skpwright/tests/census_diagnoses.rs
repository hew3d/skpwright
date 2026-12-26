//! Values of 2021+ files that a write at the file's own row loses, read
//! from written bytes.
//!
//! A scene record holds the flag `0x7157` with or without the preview
//! `0x7158`: `2022/minecraft_torch.skp` (flag at 0x4c02f of `model.dat`)
//! and `2023/Mesa.skp` (0x493f) hold 1 and no `0x7158`, and store no
//! preview entry; `2026/match-photo.skp` holds 0 and no `0x7158`.
//!
//! A stream scene holds the same flag as the first of its two thumbnail
//! bytes (candidate): `2017/scene-no-camera.skp` and `2017/match-photo.skp`
//! hold `00 00`, as their 2026 twins hold `0x7157` 0, and
//! `2017/scene-properties.skp` holds `01 01` beside its image. The flag is
//! written in both containers; a scene without a value read for it, built,
//! renamed or read from a release that stores none, is written flagged.
//!
//! The display settings of `2024/startup_seed.skp` (`0x733c`) hold the
//! records `0x7384` (u8 1, at 0x83c of `model.dat`) and `0x7387` (`20 00`,
//! at 0x857), which no other committed file holds. Their values equal style
//! items 8101 and 8104 of the same file (candidate). They are written at the
//! file's own row, which a public write at the file's own release follows,
//! while the view's settings and those items are as read.

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;
mod written;

use common::{corpus_bytes, model};
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build, StreamDocument};
use skpwright::{CarriedFamily, Note, NoteKind, Release, SceneId, StyleValue, WriteOptions};
use written::*;

/// The flag `0x7157` of each scene record and whether it holds `0x7158`.
fn scene_flags(bytes: &[u8]) -> Vec<(u8, bool)> {
    all_below(&root(bytes), 0x7148)
        .into_iter()
        .map(|s| {
            (
                leaf(only(s, 0x7157, "scene"))[0],
                kids(s).iter().any(|k| k.tag == 0x7158),
            )
        })
        .collect()
}

fn rewritten_at_own_row(m: &Model) -> Vec<u8> {
    let target = match Build::of_model(m) {
        Some(b) => ArchiveTarget::Build(b),
        None => ArchiveTarget::Release(m.release().expect("a release")),
    };
    m.to_archive_with(target, env()).expect("written").0
}

fn assert_scene_flags_kept(file: &str, expected: &[(u8, bool)]) {
    let data = corpus_bytes(file);
    assert_eq!(scene_flags(&data), expected, "{file} as saved");
    let out = rewritten_at_own_row(&model(file));
    assert_eq!(scene_flags(&out), expected, "{file} rewritten");
}

#[test]
fn a_scene_without_the_flag_or_a_preview_is_written_so() {
    assert_scene_flags_kept("2026/match-photo.skp", &[(0, false)]);
}

#[test]
fn a_scene_flagged_without_a_preview_keeps_the_flag() {
    assert_scene_flags_kept("2022/minecraft_torch.skp", &[(1, false)]);
    assert_scene_flags_kept("2023/Mesa.skp", &[(1, false)]);
    assert_scene_flags_kept("2025/genuine_scenes_2025.skp", &[(1, false); 3]);
    assert_scene_flags_kept("2027/g-page-folders.skp", &[(1, false); 2]);
}

/// The two thumbnail bytes of each scene of a stream file.
fn stream_scene_flags(bytes: &[u8]) -> Vec<[i128; 2]> {
    let values: Vec<i128> = leaves(bytes)
        .expect("leaves")
        .into_iter()
        .filter(|l| l.path.starts_with("Scene17.thumb_flags["))
        .map(|l| match l.value {
            LeafValue::Int(v) => v,
            v => panic!("{}: {v:?}", l.path),
        })
        .collect();
    values.chunks(2).map(|c| [c[0], c[1]]).collect()
}

fn to_stream(m: &Model, release: Release) -> Vec<u8> {
    StreamDocument::from_model(m, release)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .write()
}

fn archive_flags(m: &Model) -> Vec<(u8, bool)> {
    scene_flags(&write(m, Release::R2026).0)
}

/// The written bytes of a model of the public API.
fn public_bytes(m: &skpwright::Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    m.to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .bytes
}

/// `file` with its one scene renamed.
fn renamed(file: &str) -> skpwright::Model {
    let mut m = skpwright::Model::parse(&corpus_bytes(file)).unwrap();
    let ids: Vec<SceneId> = m.scenes().collect();
    assert_eq!(ids.len(), 1, "{file}");
    m.scene_mut(ids[0]).unwrap().set_name("Renamed").unwrap();
    m
}

fn built() -> skpwright::Model {
    let mut m = skpwright::Model::new();
    m.add_scene("Built").unwrap();
    m
}

#[test]
fn an_unflagged_stream_scene_is_unflagged_at_2026() {
    const FILE: &str = "2017/scene-no-camera.skp";
    assert_eq!(stream_scene_flags(&corpus_bytes(FILE)), [[0, 0]]);
    let twin = scene_flags(&corpus_bytes("2026/scene-no-camera.skp"));
    assert_eq!(twin, [(0, false)]);
    assert_eq!(archive_flags(&model(FILE)), twin);
}

#[test]
fn a_flagged_archive_scene_without_a_preview_is_flagged_in_a_stream_file() {
    let out = to_stream(&model("2027/g-page-folders.skp"), Release::R2017);
    assert_eq!(stream_scene_flags(&out), [[1, 0]; 2]);
}

#[test]
fn an_unflagged_scene_is_unflagged_in_a_stream_file() {
    for (file, release) in [
        ("2026/match-photo.skp", Release::R2018),
        ("2026/match-photo.skp", Release::R2017),
        ("2017/match-photo.skp", Release::R2017),
        ("2017/scene-no-camera.skp", Release::R2017),
    ] {
        let out = to_stream(&model(file), release);
        assert_eq!(stream_scene_flags(&out), [[0, 0]], "{file} {release:?}");
    }
}

#[test]
fn a_built_scene_is_flagged_in_a_stream_file() {
    let out = public_bytes(&built(), Release::R2017);
    assert_eq!(stream_scene_flags(&out), [[1, 0]]);
}

#[test]
fn a_built_scene_is_flagged_at_2026() {
    let out = public_bytes(&built(), Release::R2026);
    assert_eq!(scene_flags(&out), [(1, false)]);
}

/// The value read belongs to the scene's name.
#[test]
fn a_renamed_scene_takes_the_default() {
    for file in ["2026/match-photo.skp", "2017/scene-no-camera.skp"] {
        let m = renamed(file);
        let out = public_bytes(&m, Release::R2017);
        assert_eq!(stream_scene_flags(&out), [[1, 0]], "{file}");
        let out = public_bytes(&m, Release::R2026);
        assert_eq!(scene_flags(&out), [(1, false)], "{file}");
    }
}

/// A removed scene takes its flag with it: the scene that follows it gets
/// the default, not the flag of the scene removed.
#[test]
fn a_removed_scene_takes_its_flag_and_the_survivor_the_default() {
    let mut m = skpwright::Model::parse(&corpus_bytes("2026/match-photo.skp")).unwrap();
    m.add_scene("Built").unwrap();
    assert_eq!(
        scene_flags(&public_bytes(&m, Release::R2026)),
        [(0, false), (1, false)]
    );
    let first = m.scenes().next().unwrap();
    m.remove_scene(first).unwrap();
    let out = public_bytes(&m, Release::R2026);
    assert_eq!(scene_flags(&out), [(1, false)]);
    assert_eq!(
        stream_scene_flags(&public_bytes(&m, Release::R2017)),
        [[1, 0]]
    );
}

/// Release 3 scenes have no thumbnail bytes, so there is no value to keep.
#[test]
fn a_scene_of_a_release_without_the_flag_takes_the_default() {
    let m = model("3/annotation-order.skp");
    let out = to_stream(&m, Release::R2017);
    assert_eq!(stream_scene_flags(&out), [[1, 0]; 2]);
    assert_eq!(archive_flags(&m), [(1, false); 2]);
}

/// A thumbnail decides the flag, whatever was read.
#[test]
fn an_unflagged_scene_given_a_thumbnail_is_flagged() {
    let donor = model("2017/scene-properties.skp");
    let image = donor.scenes[0].thumbnail.clone().expect("a thumbnail");
    let mut m = model("2026/match-photo.skp");
    m.scenes[0].thumbnail = Some(image);
    assert_eq!(archive_flags(&m), [(1, true)]);
    let out = to_stream(&m, Release::R2017);
    assert_eq!(stream_scene_flags(&out), [[1, 1]]);
}

/// The tags of the display settings from `0x7383` on, with the payloads of
/// `0x7384` and `0x7387`.
type Tail = (Vec<u16>, Vec<Vec<u8>>);

fn display_tail(bytes: &[u8]) -> Tail {
    let tree = root(bytes);
    let records = kids(view_rendering(&tree));
    let tags = records
        .iter()
        .map(|r| r.tag)
        .filter(|t| (0x7383..=0x7387).contains(t))
        .collect();
    let payloads = records
        .iter()
        .filter(|r| matches!(r.tag, 0x7384 | 0x7387))
        .map(|r| leaf(r).to_vec())
        .collect();
    (tags, payloads)
}

/// The display records and the note of a public write of `m` at `release`.
fn public_tail(m: &Model, release: Release) -> (Tail, Option<usize>) {
    let (out, notes) = written_public(&skpwright::Model::from_raw(m.clone()), release);
    (display_tail(&out), display_records_noted(&notes))
}

fn with_the_display_records() -> Tail {
    (
        vec![0x7383, 0x7384, 0x7385, 0x7386, 0x7387],
        vec![vec![1], vec![0x20, 0]],
    )
}

#[test]
fn the_display_records_of_a_2024_save_are_kept() {
    let data = corpus_bytes(SEED);
    assert_eq!(display_tail(&data), with_the_display_records(), "as saved");
    let out = public_tail(&model(SEED), Release::R2024);
    assert_eq!(out, (with_the_display_records(), None), "rewritten");
}

const SEED: &str = "2024/startup_seed.skp";

/// The number of display records a write reports as left out.
fn display_records_noted(notes: &[Note]) -> Option<usize> {
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::DisplayRecord);
    let mut found = notes.iter().filter(|n| n.kind() == kind);
    let note = found.next();
    assert!(found.next().is_none(), "one note");
    note.map(|n| n.count().expect("counted"))
}

fn without_the_display_records() -> Tail {
    (vec![0x7383, 0x7385, 0x7386], vec![])
}

#[test]
fn another_row_leaves_the_display_records_out_with_a_note() {
    let m = model(SEED);
    for release in [Release::R2025, Release::R2017] {
        let public = skpwright::Model::from_raw(m.clone());
        let (_, notes) = written_public(&public, release);
        assert_eq!(display_records_noted(&notes), Some(2), "{release}");
    }
    assert_eq!(
        public_tail(&m, Release::R2025).0,
        without_the_display_records()
    );
}

#[test]
fn the_display_records_follow_the_view_and_the_style_items() {
    let edits: [fn(&mut Model); 2] = [
        |m| {
            let ro = m.rendering.as_mut().expect("settings");
            ro.component_axes = !ro.component_axes;
        },
        |m| {
            let style = m.active_style.expect("an active style");
            let items = &mut m.styles[style].items;
            let item = items.iter_mut().find(|i| i.id == 8104).expect("item 8104");
            item.value = StyleValue::Int(16);
        },
    ];
    for edit in edits {
        let mut m = model(SEED);
        let unedited = public_tail(&m, Release::R2024).0;
        assert_eq!(unedited, with_the_display_records(), "unedited");
        edit(&mut m);
        let edited = public_tail(&m, Release::R2024).0;
        assert_eq!(edited, without_the_display_records());
    }
}

/// A JPEG, which SketchUp keeps as a scene's image in a stream file and
/// which the archive container holds only as a PNG.
const JPEG: &[u8] = &[
    0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0,
];

fn written_public(m: &skpwright::Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let w = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (w.bytes, w.notes)
}

/// A scene whose thumbnail is not a PNG: the archive writes the flag as
/// set and no preview, with one note naming the scene; the stream writer
/// keeps the bytes beside the flag and notes nothing.
#[test]
fn a_scene_thumbnail_that_is_not_a_png_is_flagged_without_its_preview() {
    let mut m = skpwright::Model::new();
    let id = m.add_scene("Shot").unwrap();
    m.scene_mut(id)
        .unwrap()
        .set_thumbnail(Some(JPEG.to_vec()))
        .unwrap();

    let (bytes, notes) = written_public(&m, Release::R2026);
    assert_eq!(scene_flags(&bytes), [(1, false)]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(matches!(notes[0].kind(), NoteKind::PreviewKind));
    assert!(
        notes[0].message().contains("Shot"),
        "{}",
        notes[0].message()
    );

    let (bytes, notes) = written_public(&m, Release::R2017);
    assert_eq!(stream_scene_flags(&bytes), [[1, 1]]);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(
        Model::parse(&bytes).unwrap().scenes[0].thumbnail.as_deref(),
        Some(JPEG)
    );
}
