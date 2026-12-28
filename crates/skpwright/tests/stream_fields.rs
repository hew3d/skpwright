//! Undecoded fields of the stream container: what a stream file holds that
//! the model has no field for is written back while its owner is as read,
//! and replaced by the writer's own value once the owner is edited. The
//! owners are a definition (its copy of `Layer0` and the middle of its
//! body), a loop of a face and a guide line.
//!
//! Everything here is read from written bytes, as typed leaves. A file is
//! written at its own release unless a test says otherwise.

#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;

use std::collections::BTreeMap;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::StreamDocument;
use skpwright::{CarriedFamily, Model, Note, NoteKind, Owner, Release, WriteEnv, WriteOptions};

const HOUSE: &str = "2017/house.skp";
const THEATER: &str = "third-party/theater-2017.skp";
const BOX: &str = "2017/box-component.skp";
const ORDER_2013: &str = "2013/annotation-order.skp";
const ORDER_2018: &str = "2018/annotation-order.skp";
const DASHES: &str = "2019/settings-dictionaries.skp";

// ------------------------------------------------------------- the fields

/// One field the writer has no model value for, and a file that holds
/// another value than the writer's own.
struct Field {
    file: &'static str,
    /// The record and the field in it.
    path: &'static str,
    /// A value the writer replaces in `file` when nothing is carried.
    value: LeafValue,
    /// How many times it does so: a lower bound on what the file holds.
    times: usize,
}

const fn field(file: &'static str, path: &'static str, value: LeafValue, times: usize) -> Field {
    Field {
        file,
        path,
        value,
        times,
    }
}

/// The values of `path` in `bytes`, each with how often it occurs.
fn values(bytes: &[u8], path: &str) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for leaf in leaves(bytes).expect("leaves") {
        if leaf.path == path {
            *out.entry(format!("{:?}", leaf.value)).or_insert(0) += 1;
        }
    }
    out
}

fn kept(f: &Field) {
    let source = corpus_bytes(f.file);
    let held = values(&source, f.path)
        .get(&format!("{:?}", f.value))
        .copied()
        .unwrap_or(0);
    assert!(held >= f.times, "{}: {} holds {held}", f.file, f.path);

    let census =
        census::census(&source, false, f.file).unwrap_or_else(|_| panic!("{}: no census", f.file));
    let lost: Vec<_> = census.diffs.iter().filter(|d| d.path == f.path).collect();
    assert!(
        lost.is_empty(),
        "{}: {} {} differ, the first {:?}",
        f.file,
        lost.len(),
        f.path,
        lost[0]
    );
    let m = RawModel::parse(&source).unwrap();
    let written = write_raw(&m, m.release().expect("a release"));
    assert_eq!(
        values(&written, f.path),
        values(&source, f.path),
        "{}: {}",
        f.file,
        f.path
    );
}

macro_rules! fields {
    ($($(#[$attr:meta])* $test:ident: $field:expr;)*) => {$(
        #[test]
        $(#[$attr])*
        fn $test() {
            kept(&$field);
        }
    )*};
}

fields! {
    definition_point_y_keeps_its_bytes:
        field(THEATER, "Def17.mid[9]", LeafValue::Int(0), 1);
    definition_point_z_keeps_its_bytes:
        field(HOUSE, "Def17.mid[17]", LeafValue::Int(0), 1);
    guide_line_tail_keeps_its_first_byte:
        field(ORDER_2018, "GuideLine17.tail[0]", LeafValue::Int(0), 1);
    guide_line_tail_keeps_its_second_byte:
        field(ORDER_2018, "GuideLine17.tail[1]", LeafValue::Int(0), 1);
    definition_layer_keeps_its_opacity:
        field(HOUSE, "Layer17.opacity", LeafValue::Float(0.5), 41);
    definition_layer_keeps_its_red:
        field(THEATER, "Layer17.rgba[0]", LeafValue::Int(0), 1);
    definition_layer_keeps_its_green:
        field(THEATER, "Layer17.rgba[1]", LeafValue::Int(255), 11);
    definition_layer_keeps_its_blue:
        field(THEATER, "Layer17.rgba[2]", LeafValue::Int(255), 11);
    loop_keeps_its_convex_byte:
        field(ORDER_2013, "Loop17.c[1]", LeafValue::Int(0), 20);
}

// ---------------------------------------------------------------- helpers

fn env() -> WriteEnv {
    WriteEnv::new(0, 0)
}

fn write_raw(m: &RawModel, release: Release) -> Vec<u8> {
    StreamDocument::from_model(m, release)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .write()
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let written = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (written.bytes, written.notes)
}

/// The leaves of one record, by field name.
type Record = BTreeMap<String, LeafValue>;

/// The records of the struct `name`, in the order their owners first appear.
fn records(all: &[Leaf], name: &str) -> Vec<Record> {
    let prefix = format!("{name}.");
    let mut at: BTreeMap<u32, usize> = BTreeMap::new();
    let mut out: Vec<Record> = Vec::new();
    for leaf in all {
        let Some(field) = leaf.path.strip_prefix(&prefix) else {
            continue;
        };
        let owner = leaf.owner.expect("an owner");
        let i = *at.entry(owner).or_insert_with(|| {
            out.push(Record::new());
            out.len() - 1
        });
        out[i].insert(field.to_string(), leaf.value.clone());
    }
    out
}

/// What a definition holds in its own copy of `Layer0`, without the fields
/// that name objects of the file.
fn value_of(mut layer: Record) -> Record {
    layer.retain(|k, _| !matches!(k.as_str(), "pre.attrs" | "pre.pid" | "pid2" | "style"));
    layer
}

/// Each definition's copy of `Layer0`, by the definition's name. The first
/// `listed` layer records are the model's list. A copy is stored before its
/// definition's entities and the name after them.
fn copies(bytes: &[u8], listed: usize) -> BTreeMap<String, Record> {
    let all = leaves(bytes).expect("leaves");
    let layers = records(&all, "Layer17");
    let mut next = 0;
    let mut owner = None;
    let mut open = Vec::new();
    let mut out = BTreeMap::new();
    for leaf in &all {
        if leaf.path.starts_with("Layer17.") && leaf.owner != owner {
            owner = leaf.owner;
            if next >= listed {
                open.push(value_of(layers[next].clone()));
            }
            next += 1;
        } else if leaf.path == "Def17.name" {
            let LeafValue::Str(name) = &leaf.value else {
                panic!("{:?}", leaf.value)
            };
            let copy = open.pop().expect("a layer before the name");
            assert!(out.insert(name.clone(), copy).is_none(), "{name} twice");
        }
    }
    assert!(open.is_empty());
    out
}

/// The middle of each definition's body, by name.
fn middles(bytes: &[u8]) -> BTreeMap<String, Vec<LeafValue>> {
    records(&leaves(bytes).expect("leaves"), "Def17")
        .into_iter()
        .map(|d| {
            let LeafValue::Str(name) = d["name"].clone() else {
                panic!("a name")
            };
            let mid = (0..43).map(|i| d[&format!("mid[{i}]")].clone()).collect();
            (name, mid)
        })
        .collect()
}

fn opacity(copy: &Record) -> f64 {
    match copy["opacity"] {
        LeafValue::Float(v) => v,
        ref other => panic!("{other:?}"),
    }
}

fn rename(m: &mut RawModel, from: &str, to: &str) {
    let d = m.definitions.iter_mut().find(|d| d.name == from);
    d.unwrap_or_else(|| panic!("no {from}")).name = to.to_string();
}

/// `bytes`, with the definition `from` of `source` renamed in the model
/// that is written.
fn renamed(source: &[u8], from: &str) -> Vec<u8> {
    let mut m = RawModel::parse(source).unwrap();
    rename(&mut m, from, "renamed");
    write_raw(&m, m.release().expect("a release"))
}

// -------------------------------------------------- definition layer records

/// The `Layer17.opacity` values the writer replaced are definition copies:
/// the three listed layers come back as they are.
#[test]
fn the_house_layer_records_are_three_listed_and_47_copies() {
    let source = corpus_bytes(HOUSE);
    let m = RawModel::parse(&source).unwrap();
    assert_eq!(m.layers.len(), 3);
    let all = records(&leaves(&source).unwrap(), "Layer17");
    assert_eq!(all.len(), 50);
    let held = copies(&source, 3);
    assert_eq!(held.len(), 47);
    assert_eq!(held.len(), m.definitions.len());
    assert!(held
        .values()
        .all(|c| c["name"] == LeafValue::Str("Layer0".into())));
    assert_eq!(held.values().filter(|c| opacity(c) != 0.0).count(), 41);

    let written = write_raw(&m, Release::R2017);
    let listed = |bytes: &[u8]| -> Vec<Record> {
        let all = records(&leaves(bytes).unwrap(), "Layer17");
        all.into_iter().take(3).map(value_of).collect()
    };
    assert_eq!(listed(&written), listed(&source));
}

/// Where the last byte of the `n`th `Layer_Layer0` of `bytes` ends.
fn after_internal_name(bytes: &[u8], n: usize) -> usize {
    let name: Vec<u8> = "Layer_Layer0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let at = bytes
        .windows(name.len())
        .enumerate()
        .filter(|(_, w)| *w == name.as_slice())
        .nth(n)
        .expect("the record");
    at.0 + name.len()
}

/// The record is carried whole. No committed file holds a copy with the
/// flag set, so one is patched: `box-component.skp`, the second layer
/// record (the first definition copy), from the end of its internal name:
/// color at 2, colorize word at 14, opacity at 18, flag at 26.
#[test]
fn the_whole_definition_layer_record_is_kept() {
    let mut data = corpus_bytes(BOX);
    let at = after_internal_name(&data, 1);
    data[at + 2..at + 6].copy_from_slice(&[10, 20, 30, 255]);
    data[at + 14..at + 18].copy_from_slice(&1u32.to_le_bytes());
    data[at + 18..at + 26].copy_from_slice(&0.25f64.to_le_bytes());
    data[at + 26] = 1;

    let m = RawModel::parse(&data).unwrap();
    assert_eq!(m.layers.len(), 1);
    let source = copies(&data, 1);
    let patched: Vec<_> = source.values().filter(|c| opacity(c) == 0.25).collect();
    assert_eq!(patched.len(), 1, "the patch reads back");
    assert_eq!(patched[0]["rgba[0]"], LeafValue::Int(10));
    assert_eq!(patched[0]["colorize"], LeafValue::Int(1));
    assert_eq!(patched[0]["use_opacity"], LeafValue::Int(1));

    assert_eq!(copies(&write_raw(&m, Release::R2017), 1), source);
}

#[test]
fn a_renamed_definition_alone_takes_the_default_layer_record() {
    let source = corpus_bytes(HOUSE);
    let held = copies(&source, 3);
    assert_eq!(opacity(&held["Group#4"]), 0.5);
    let written = copies(&renamed(&source, "Group#4"), 3);

    assert_eq!(opacity(&written["renamed"]), 0.0);
    assert_eq!(written["renamed"]["use_opacity"], LeafValue::Int(0));
    for (name, copy) in &held {
        if name != "Group#4" {
            assert_eq!(&written[name], copy, "{name}");
        }
    }
}

/// Removing a definition moves the places of the ones after it.
#[test]
fn removing_a_definition_keeps_the_others_layer_records() {
    let source = corpus_bytes(HOUSE);
    let held = copies(&source, 3);
    let mut m = Model::parse(&source).unwrap();
    let first = m.definitions().next().expect("a definition");
    let gone = m.definition(first).unwrap().name().to_string();
    m.remove_definition(first).unwrap();
    let written = copies(&write(&m, Release::R2017).0, 3);

    assert_eq!(written.len(), held.len() - 1);
    for (name, copy) in &held {
        if name != &gone {
            assert_eq!(&written[name], copy, "{name}");
        }
    }
}

#[test]
fn another_stream_release_keeps_the_definition_layer_records() {
    let source = corpus_bytes(HOUSE);
    let m = RawModel::parse(&source).unwrap();
    let held: Vec<f64> = copies(&source, 3).values().map(opacity).collect();
    for release in [Release::R2013, Release::R2020] {
        let written: Vec<f64> = copies(&write_raw(&m, release), 3)
            .values()
            .map(opacity)
            .collect();
        assert_eq!(written, held, "{release:?}");
    }
}

/// A copy that holds the writer's own value is not carried: it follows the
/// model's `Layer0`. A file this writer made holds only such copies.
#[test]
fn a_default_definition_layer_record_follows_the_model_layer() {
    let mut built = RawModel::parse(&corpus_bytes(BOX)).unwrap();
    built.carried = Default::default();
    let ours = write_raw(&built, Release::R2017);
    let mut m = RawModel::parse(&ours).unwrap();
    m.layers[0].rgba = [1, 2, 3, 255];
    let written = write_raw(&m, Release::R2017);
    for (name, copy) in copies(&written, 1) {
        assert_eq!(copy["rgba[0]"], LeafValue::Int(1), "{name}");
        assert_eq!(copy["rgba[2]"], LeafValue::Int(3), "{name}");
        assert_eq!(opacity(&copy), 0.0, "{name}");
    }
}

// --------------------------------------------------- the definition's middle

#[test]
fn renaming_another_definition_keeps_a_middle() {
    let source = corpus_bytes(HOUSE);
    let held = middles(&source);
    let other = held.keys().find(|n| *n != "Group#4").unwrap().clone();
    let written = middles(&renamed(&source, &other));
    assert_eq!(written["Group#4"], held["Group#4"]);
}

/// `house.skp` with 2 in the glues-to-surface byte of `Group#4`'s middle,
/// which reads as true and which the writer writes as 1.
fn house_with_an_odd_middle() -> Vec<u8> {
    let mut source = corpus_bytes(HOUSE);
    let middle: Vec<u8> = middles(&source)["Group#4"]
        .iter()
        .map(|v| match v {
            LeafValue::Int(n) => *n as u8,
            other => panic!("{other:?}"),
        })
        .collect();
    let at: Vec<usize> = (source.windows(middle.len()).enumerate())
        .filter(|(_, w)| *w == middle)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(at.len(), 1, "one place holds the middle");
    source[at[0] + 28] = 2;
    source
}

#[test]
fn a_renamed_definition_takes_the_writers_middle() {
    let source = house_with_an_odd_middle();
    assert_eq!(middles(&source)["Group#4"][28], LeafValue::Int(2));
    let held = middles(&source);
    let other = held.keys().find(|n| *n != "Group#4").unwrap();
    let kept = middles(&renamed(&source, other));
    assert_eq!(kept["Group#4"][28], LeafValue::Int(2));
    let written = middles(&renamed(&source, "Group#4"));
    assert_eq!(written["renamed"][28], LeafValue::Int(1));
}

/// A carried middle must not hide an edit to the behavior stored in it.
#[test]
fn an_edited_behavior_is_written() {
    let source = corpus_bytes(HOUSE);
    let mut m = RawModel::parse(&source).unwrap();
    let d = m
        .definitions
        .iter_mut()
        .find(|d| d.name == "Group#4")
        .unwrap();
    d.behavior.cuts_opening = !d.behavior.cuts_opening;
    let want = d.behavior.cuts_opening;
    let written = middles(&write_raw(&m, Release::R2017));
    assert_eq!(written["Group#4"][29], LeafValue::Int(want as i128));
}

// ----------------------------------------------------------------- the loops

fn not_convex(bytes: &[u8]) -> usize {
    let zero = format!("{:?}", LeafValue::Int(0));
    values(bytes, "Loop17.c[1]")
        .get(&zero)
        .copied()
        .unwrap_or(0)
}

/// Moving one vertex edits the faces around it and no other.
#[test]
fn moving_a_vertex_keeps_the_other_faces_convex_bytes() {
    let source = corpus_bytes(ORDER_2013);
    let mut m = RawModel::parse(&source).unwrap();
    let release = m.release().expect("a release");
    let run = m
        .geometry
        .iter_mut()
        .find(|g| !g.mesh.faces.is_empty())
        .unwrap();
    let touched: usize = run
        .mesh
        .faces
        .iter()
        .map(|f| std::iter::once(&f.outer).chain(&f.holes))
        .filter(|loops| loops.clone().any(|l| l.contains(&0)))
        .map(Iterator::count)
        .sum();
    assert!(touched > 0 && touched < 20, "{touched}");
    run.mesh.vertices[0][0] += 0.001;

    let held = not_convex(&source);
    let written = not_convex(&write_raw(&m, release));
    assert!(written + touched >= held, "{written} of {held}");
}

/// With every vertex moved nothing is as read: the writer's own bytes, which
/// are what a model with nothing carried gets.
#[test]
fn moved_faces_take_the_writers_convex_bytes() {
    let mut m = RawModel::parse(&corpus_bytes(ORDER_2013)).unwrap();
    let release = m.release().expect("a release");
    for run in &mut m.geometry {
        for v in &mut run.mesh.vertices {
            v[0] += 0.001;
        }
    }
    let written = not_convex(&write_raw(&m, release));
    m.carried = Default::default();
    assert_eq!(written, not_convex(&write_raw(&m, release)));
}

/// A face of `2017/face-with-hole.skp` with one hole.
const HOLED: &str = "2017/face-with-hole.skp";
const HOLED_PID: u32 = 4748;

/// The two bytes of each loop of the face `pid`, in the order stored: the
/// loops follow the face's preamble.
fn loop_bytes(all: &[Leaf], pid: u32) -> Vec<[i128; 2]> {
    let int = |value: &LeafValue| match value {
        LeafValue::Int(v) => *v,
        other => panic!("{other:?}"),
    };
    let start = all
        .iter()
        .position(|l| l.path == "Face17.pre.pid" && l.owner == Some(pid))
        .unwrap_or_else(|| panic!("no face {pid}"));
    let mut out = Vec::new();
    for leaf in all[start + 1..]
        .iter()
        .take_while(|l| l.path != "Face17.pre.attrs")
    {
        match leaf.path.as_str() {
            "Loop17.c[0]" => out.push([int(&leaf.value), 0]),
            "Loop17.c[1]" => out.last_mut().expect("c[0] first")[1] = int(&leaf.value),
            _ => {}
        }
    }
    out
}

/// `bytes` with the convex byte of the `k`th loop of the face `pid` cleared.
/// The byte is found by trying each `01 01` of the file.
fn not_convex_at(bytes: &[u8], pid: u32, k: usize) -> Vec<u8> {
    let mut want = loop_bytes(&leaves(bytes).expect("leaves"), pid);
    assert_eq!(want[k][1], 1);
    let flag = want[k][0] as u8;
    want[k][1] = 0;
    (0..bytes.len() - 1)
        .filter(|&i| bytes[i] == flag && bytes[i + 1] == 1)
        .find_map(|i| {
            let mut patched = bytes.to_vec();
            patched[i + 1] = 0;
            let all = leaves(&patched).ok()?;
            (loop_bytes(&all, pid) == want).then_some(patched)
        })
        .expect("the loop's bytes")
}

/// The loop the file flags as the outer one is the outer one, though another
/// encloses more: the file read stores the hole first, flagged so. Each loop
/// keeps its place, and its convex byte with it.
#[test]
fn a_loops_outer_byte_follows_its_place() {
    /// The points of the outer loop of the face, in order of their bits.
    fn outer_points(m: &RawModel) -> Vec<[u64; 3]> {
        let runs = m.geometry.iter();
        let mut faces = runs.flat_map(|r| r.mesh.faces.iter().map(move |f| (r, f)));
        let (run, face) = faces.find(|(_, f)| f.pid == HOLED_PID).expect("the face");
        let at = |&v: &u32| run.mesh.vertices[v as usize].map(f64::to_bits);
        let mut out: Vec<_> = face.outer.iter().map(at).collect();
        out.sort_unstable();
        out
    }
    let mut m = RawModel::parse(&corpus_bytes(HOLED)).unwrap();
    let largest = outer_points(&m);
    let face = m
        .geometry
        .iter_mut()
        .flat_map(|r| r.mesh.faces.iter_mut())
        .find(|f| f.pid == HOLED_PID)
        .expect("the face");
    assert_eq!(face.holes.len(), 1);
    std::mem::swap(&mut face.outer, &mut face.holes[0]);
    let flagged = outer_points(&m);
    assert_ne!(flagged, largest);
    let hole_first = write_raw(&m, Release::R2017);
    let held = |bytes: &[u8]| loop_bytes(&leaves(bytes).expect("leaves"), HOLED_PID);
    assert_eq!(held(&hole_first), [[1, 1], [0, 1]]);
    // The second loop stored, a hole to the file, is said not convex.
    let source = not_convex_at(&hole_first, HOLED_PID, 1);

    let read = RawModel::parse(&source).unwrap();
    assert_eq!(outer_points(&read), flagged, "the flagged loop");

    let written = write_raw(&read, Release::R2017);
    assert_eq!(held(&written), [[1, 1], [0, 0]]);
}

// ------------------------------------------------------------ the dash pattern

/// The word of a 2019 line style is an attribute pointer, and SketchUp 2027
/// refuses the file that holds one (spec §16.8): the writer writes 0, and the
/// style's dictionary stays in its preamble.
#[test]
fn a_dash_pattern_word_is_written_as_zero() {
    let source = corpus_bytes(DASHES);
    let word = "LineStyle17.zero";
    let held = values(&source, word);
    assert_eq!(held.get(&format!("{:?}", LeafValue::Int(2669))), Some(&1));
    let dictionaries = |bytes: &[u8]| -> Vec<String> {
        let m = RawModel::parse(bytes).unwrap();
        let of_styles = m
            .dictionaries
            .iter()
            .filter(|d| matches!(d.owner, Owner::LineStyle(_)));
        of_styles.map(|d| format!("{d:?}")).collect()
    };
    let kept = dictionaries(&source);
    assert_eq!(kept.len(), 1);

    let m = RawModel::parse(&source).unwrap();
    let written = write_raw(&m, Release::R2019);
    let zero = format!("{:?}", LeafValue::Int(0));
    assert_eq!(values(&written, word), BTreeMap::from([(zero, 12)]));
    assert_eq!(dictionaries(&written), kept);
}

// ------------------------------------------------------------ the guide line

fn tail(bytes: &[u8]) -> Vec<LeafValue> {
    let guides = records(&leaves(bytes).expect("leaves"), "GuideLine17");
    assert_eq!(guides.len(), 1);
    (0..4)
        .map(|i| guides[0][&format!("tail[{i}]")].clone())
        .collect()
}

fn ints(v: [u8; 4]) -> Vec<LeafValue> {
    v.iter().map(|&b| LeafValue::Int(b.into())).collect()
}

fn guide_line_edited(edit: impl FnOnce(&mut RawModel)) -> Vec<u8> {
    let mut m = RawModel::parse(&corpus_bytes(ORDER_2018)).unwrap();
    assert_eq!(m.guides.len(), 1);
    edit(&mut m);
    write_raw(&m, Release::R2018)
}

#[test]
fn editing_another_thing_keeps_the_guide_line_tail() {
    let written = guide_line_edited(|m| rename(m, &m.definitions[0].name.clone(), "renamed"));
    assert_eq!(tail(&written), ints([0; 4]));
}

#[test]
fn a_moved_guide_line_takes_the_writers_tail() {
    let written = guide_line_edited(|m| m.guides[0].point_m[0] += 0.5);
    assert_eq!(tail(&written), ints([0xFF, 0xFF, 0, 0]));
}

/// The pattern is the model's: a carried tail must not hide it.
#[test]
fn an_edited_guide_line_pattern_is_written() {
    let written = guide_line_edited(|m| m.guides[0].stipple = 0x0F0F);
    assert_eq!(tail(&written), ints([0x0F, 0x0F, 0, 0]));
}

// --------------------------------------------------------------------- notes

fn undecoded(notes: &[Note]) -> usize {
    notes
        .iter()
        .filter(|n| n.kind() == NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField))
        .count()
}

#[test]
fn an_unedited_model_gets_no_undecoded_note() {
    let m = Model::parse(&corpus_bytes(HOUSE)).unwrap();
    assert_eq!(undecoded(&write(&m, Release::R2017).1), 0);
}

#[test]
fn an_edited_owner_gets_one_undecoded_note() {
    let mut m = Model::parse(&corpus_bytes(HOUSE)).unwrap();
    let id = m
        .definitions()
        .find(|&d| m.definition(d).unwrap().name() == "Group#4")
        .unwrap();
    m.definition_mut(id).unwrap().set_name("renamed").unwrap();
    assert_eq!(undecoded(&write(&m, Release::R2017).1), 1);
}

/// The archive container has no place for these fields.
#[test]
fn an_archive_write_gets_one_undecoded_note() {
    let m = Model::parse(&house_with_an_odd_middle()).unwrap();
    assert_eq!(undecoded(&write(&m, Release::R2021).1), 1);
}
