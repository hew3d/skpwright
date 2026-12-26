//! Two values of an arc that the writers work out and SketchUp does not
//! always store that way (spec §6.4, §16.4).
//!
//! - The plane offset of a 2021+ arc frame (`0x4c2d[6]`, −normal·center)
//!   differs from the computed one in its last bits: 2 arcs of
//!   `corpus/2021/Clip2040_v1.skp`, 7 of `corpus/2021/tool_holder_4.skp`,
//!   1 of `corpus/2026/house.skp`, 4 of
//!   `corpus/third-party/theater-2026.skp` (near 0). It is written as read
//!   while the arc is as read, computed after an edit, and no note counts
//!   it.
//! - A full circle is stored with the end angle equal to the start by some
//!   saves, and as start + 2π by others (`params[9]`/`[10]` of a
//!   `CArcCurve`, `0x4c2d[14]`/`[15]`). The model reports start + 2π.
//!   Equal angles are written back, in either container, while the arc's
//!   angles are as read; an edited arc writes the model's and a note
//!   counts it.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use common::{corpus_bytes, model};
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::{Arc, RawModel};
use skpwright::unstable::{ArchiveTarget, StreamDocument};
use skpwright::{CarriedFamily, Note, NoteKind, Release, WriteEnv};

const CLIP: &str = "2021/Clip2040_v1.skp";
const HOLDER: &str = "2021/tool_holder_4.skp";
const DOOR: &str = "2021/battery_door.skp";
const SU: &str = "2025/SU_File.skp";
const HOUSE: &str = "2026/house.skp";
const THEATER: &str = "third-party/theater-2017.skp";
const THEATER_2026: &str = "third-party/theater-2026.skp";
const ORDER: &str = "2013/annotation-order.skp";

/// The values at the paths that end with `suffix`, by owner.
fn values(bytes: &[u8], suffix: &str) -> BTreeMap<u32, f64> {
    leaves(bytes)
        .expect("leaves")
        .into_iter()
        .filter(|l| l.path.ends_with(suffix))
        .filter_map(|l| match l.value {
            LeafValue::Float(f) => Some((l.owner?, f)),
            _ => None,
        })
        .collect()
}

/// The arcs of a file whose start and end angles are stored equal.
fn equal_angles(bytes: &[u8], start: &str, end: &str) -> usize {
    let (start, end) = (values(bytes, start), values(bytes, end));
    assert!(!end.is_empty(), "no arcs");
    end.iter().filter(|(k, v)| start.get(k) == Some(v)).count()
}

fn stream_equal(bytes: &[u8]) -> usize {
    equal_angles(bytes, "ArcCurve17.params[9]", "ArcCurve17.params[10]")
}

fn archive_equal(bytes: &[u8]) -> usize {
    equal_angles(bytes, "/4c2d[14]", "/4c2d[15]")
}

/// The census of `file` at its own release loses nothing at the paths that
/// end with `suffix`.
fn kept(file: &str, suffix: &str) {
    let source = corpus_bytes(file);
    assert!(!values(&source, suffix).is_empty(), "{file}: no {suffix}");
    let census =
        census::census(&source, false, file).unwrap_or_else(|_| panic!("{file}: no census"));
    let lost: Vec<_> = (census.diffs.iter())
        .filter(|d| d.path.ends_with(suffix))
        .collect();
    assert!(
        lost.is_empty(),
        "{file}: {} {suffix} differ, the first {:?}",
        lost.len(),
        lost[0]
    );
}

fn write(m: &RawModel, release: Release) -> (Vec<u8>, Vec<Note>) {
    m.to_archive_with(ArchiveTarget::Release(release), WriteEnv::new(0, 0))
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
}

fn undecoded(notes: &[Note]) -> usize {
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField);
    let found: Vec<_> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(found.len() <= 1, "{found:?}");
    found.first().map_or(0, |n| n.count().expect("a count"))
}

/// `file` with `edit` applied to the arc of the curve `pid`.
fn with_arc(file: &str, pid: u32, edit: impl FnOnce(&mut Arc)) -> RawModel {
    let mut m = model(file);
    let arc = (m.geometry.iter_mut())
        .flat_map(|run| run.curves.iter_mut())
        .find(|c| c.pid == pid)
        .and_then(|c| c.arc.as_mut())
        .unwrap_or_else(|| panic!("{file}: no arc {pid}"));
    edit(arc);
    m
}

// -------------------------------------------------------- the plane offset

#[test]
fn arcs_keep_their_plane_offsets() {
    for file in [CLIP, HOLDER, HOUSE, THEATER_2026] {
        kept(file, "/4c2d[6]");
    }
}

/// The offset of the frame written for the arc `pid`, and −normal·center of
/// that frame.
fn offset_and_computed(bytes: &[u8], pid: u32) -> (f64, f64) {
    let at = |i: usize| values(bytes, &format!("/4c2d[{i}]"))[&pid];
    let dot = (0..3).map(|k| at(k) * at(3 + k)).sum::<f64>();
    (at(6), -dot)
}

/// Clip2040's arc 1911 stores an offset one computation does not give.
#[test]
fn a_moved_arc_gets_a_computed_offset_and_no_note() {
    let unedited = write(&model(CLIP), Release::R2021);
    let m = with_arc(CLIP, 1911, |a| {
        for k in 0..3 {
            a.center_m[k] += 0.25 * a.normal[k];
        }
    });
    let (bytes, notes) = write(&m, Release::R2021);
    let (offset, computed) = offset_and_computed(&bytes, 1911);
    assert_eq!(offset.to_bits(), computed.to_bits());
    assert_eq!(undecoded(&notes), undecoded(&unedited.1));
}

#[test]
fn a_moved_arc_leaves_the_other_offsets_as_read() {
    let source = values(&corpus_bytes(CLIP), "/4c2d[6]");
    let m = with_arc(CLIP, 1911, |a| {
        for k in 0..3 {
            a.center_m[k] += 0.25 * a.normal[k];
        }
    });
    let written = values(&write(&m, Release::R2021).0, "/4c2d[6]");
    assert_eq!(written[&1960].to_bits(), source[&1960].to_bits());
}

// ----------------------------------------- full circles with equal angles

#[test]
fn stream_circles_keep_their_equal_angles() {
    for file in [THEATER, ORDER] {
        assert!(stream_equal(&corpus_bytes(file)) > 0, "{file}");
        kept(file, "ArcCurve17.params[10]");
    }
}

#[test]
fn archive_circles_keep_their_equal_angles() {
    for file in [DOOR, SU, HOLDER] {
        assert!(archive_equal(&corpus_bytes(file)) > 0, "{file}");
        kept(file, "/4c2d[15]");
    }
}

#[test]
fn a_conversion_to_2027_keeps_equal_angles() {
    let source = corpus_bytes(THEATER);
    let written = write(&model(THEATER), Release::R2027).0;
    assert_eq!(archive_equal(&written), stream_equal(&source));
}

#[test]
fn a_conversion_to_2017_keeps_equal_angles() {
    let source = corpus_bytes(DOOR);
    let written = StreamDocument::from_model(&model(DOOR), Release::R2017)
        .unwrap()
        .write();
    assert_eq!(stream_equal(&written), archive_equal(&source));
}

/// The full circle 292361 of `battery_door.skp`, restarted.
fn restarted() -> RawModel {
    with_arc(DOOR, 292_361, |a| {
        assert_eq!(a.end_rad, a.start_rad + TAU);
        a.start_rad = 0.5;
        a.end_rad = 0.5 + TAU;
    })
}

#[test]
fn an_edited_circle_writes_the_angles_of_the_model() {
    let bytes = write(&restarted(), Release::R2021).0;
    let at = |i: usize| values(&bytes, &format!("/4c2d[{i}]"))[&292_361];
    assert_eq!((at(14), at(15)), (0.5, 0.5 + TAU));
}

#[test]
fn an_edited_circle_is_noted() {
    let unedited = undecoded(&write(&model(DOOR), Release::R2021).1);
    let edited = undecoded(&write(&restarted(), Release::R2021).1);
    assert_eq!(edited, unedited + 1);
}

/// Circle 6930 of `annotation-order.skp` stores start + 2π and circle 7666,
/// of the same center, normal and radius in another definition, is patched
/// to store equal angles (its parameters at 0x4654b). Release 13 stores no
/// ids, so only their places in the file tell the two apart.
#[test]
fn concentric_circles_of_a_file_without_ids_each_keep_their_spelling() {
    let mut bytes = corpus_bytes(ORDER);
    let at = 0x4654b + 10 * 8;
    assert_eq!(bytes[at..at + 8], TAU.to_le_bytes());
    bytes[at..at + 8].copy_from_slice(&0.0f64.to_le_bytes());
    let ends = |b: &[u8]| values(b, "ArcCurve17.params[10]");
    let source = ends(&bytes);
    let m = RawModel::parse(&bytes).unwrap();
    let written = StreamDocument::from_model(&m, Release::R2013)
        .unwrap()
        .write();
    let got = ends(&written);
    let spelled = |m: &BTreeMap<u32, f64>| {
        let mut all: Vec<u64> = m.values().map(|v| v.to_bits()).collect();
        all.sort_unstable();
        all
    };
    assert_eq!(spelled(&got), spelled(&source));
    assert_eq!(stream_equal(&written), stream_equal(&bytes));
}
