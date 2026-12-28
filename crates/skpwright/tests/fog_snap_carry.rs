//! The stored inches of the fog's distances and of a snap's position, and
//! the time a watermark's image was loaded.
//!
//! - The fog's start and end (spec §10.7 offsets 93 and 101, §16.10
//!   `0x7362` and `0x7363`) and a snap's position (§16.19 `0x7531`) are
//!   stored in inches and held in meters. They are written as stored while
//!   the meters are as read, whether or not the meters come back to them
//!   (`corpus/2027/h-snap.skp` stores a snap at 3.0).
//! - A watermark's time is in the style document that lists it (`info_time`)
//!   and in the one record of its name and image (`0x2ee3`). The styles of
//!   one file hold several times, of which the record has one
//!   (`corpus/pairs/webapp/box-sty-*.skp`). Each is written as read, a 0 too. A new image has the time of writing.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;

use census::CLOCK;
use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, Body, Record, StreamDocument};
use skpwright::{Release, WriteEnv};

const ENV: WriteEnv = WriteEnv::new(CLOCK, 0);
/// Inch values that come back from meters as their neighbors: the start
/// `corpus/pairs/make2017/style-fog-on-end.skp` stores, and twice it.
const START: f64 = 349.9764710382834;
const END: f64 = 2.0 * START;

/// The floats at the paths `of` accepts, in file order.
fn floats(bytes: &[u8], of: impl Fn(&str) -> bool) -> Vec<f64> {
    leaves(bytes)
        .expect("leaves")
        .into_iter()
        .filter(|l| of(&l.path))
        .filter_map(|l| match l.value {
            LeafValue::Float(f) => Some(f),
            _ => None,
        })
        .collect()
}

fn bits(v: &[f64]) -> Vec<u64> {
    v.iter().map(|f| f.to_bits()).collect()
}

fn fog(bytes: &[u8]) -> Vec<f64> {
    floats(bytes, |p| {
        p.contains(".fog_") || p.contains("/733c/7362") || p.contains("/733c/7363")
    })
}

fn snaps(bytes: &[u8]) -> Vec<f64> {
    floats(bytes, |p| p.contains("/7530/7531"))
}

fn stream(m: &RawModel) -> Vec<u8> {
    StreamDocument::from_model_with(m, Release::R2017, ENV)
        .expect("a stream file")
        .write()
}

fn archive(m: &RawModel) -> Vec<u8> {
    ArchiveDocument::from_model_with(m, ENV)
        .and_then(|d| d.write())
        .expect("an archive file")
}

fn read(bytes: &[u8]) -> RawModel {
    RawModel::parse(bytes).expect("reads")
}

/// Set every fog distance to [`START`] and [`END`]; how many there are.
fn set_fog(r: &mut Record) -> usize {
    let mut n = 0;
    if let Body::Kids(kids) = &mut r.body {
        for k in kids {
            let x = match k.tag {
                0x7362 => START,
                0x7363 => END,
                _ => {
                    n += set_fog(k);
                    continue;
                }
            };
            k.body = Body::Leaf(x.to_le_bytes().to_vec());
            n += 1;
        }
    }
    n
}

/// A file with scenes whose every fog distance, the view's and the scenes',
/// is one that meters do not come back to.
fn foggy() -> Vec<u8> {
    let mut doc = ArchiveDocument::open(&corpus_bytes("2026/two-scenes.skp")).unwrap();
    let mut tree = doc.tree().unwrap();
    assert!(set_fog(&mut tree) >= 4, "the view and a scene");
    doc.set_tree(&tree);
    doc.write().unwrap()
}

#[test]
fn stored_fog_distances_of_a_stream_file_are_written_bit_for_bit() {
    for file in [
        "pairs/make2017/style-fog-on-end.skp",
        "pairs/make2017/style-fog-on-usebg-off-color.skp",
    ] {
        let source = corpus_bytes(file);
        let held = fog(&source);
        assert!(!held.is_empty(), "{file}");
        assert_eq!(bits(&fog(&stream(&read(&source)))), bits(&held), "{file}");
    }
}

#[test]
fn stored_fog_distances_of_an_archive_file_are_written_bit_for_bit() {
    let source = foggy();
    let held = fog(&source);
    assert!(held.contains(&START) && held.contains(&END), "{held:?}");
    let m = read(&source);
    assert!(
        m.scenes.iter().any(|s| s.rendering.is_some()),
        "premise: a scene with settings"
    );
    assert_eq!(bits(&fog(&archive(&m))), bits(&held));
}

#[test]
fn a_conversion_keeps_the_stored_fog_distances_of_the_view_and_the_scenes() {
    let source = foggy();
    let converted = stream(&read(&source));
    let of = |x: f64| {
        floats(&converted, |p| p.contains(".fog_"))
            .iter()
            .filter(|v| **v == x)
            .count()
    };
    assert!(of(START) >= 2 && of(END) >= 2, "{:?}", fog(&converted));
    let again = read(&converted);
    assert_eq!(bits(&fog(&stream(&again))), bits(&fog(&converted)));
    let back = fog(&archive(&again));
    assert!(back.contains(&START) && back.contains(&END), "{back:?}");
}

#[test]
fn an_edited_fog_distance_is_converted_and_the_other_stays_as_stored() {
    let source = foggy();
    let mut m = read(&source);
    m.rendering.as_mut().unwrap().fog_start_m = 1.0;
    let view =
        |bytes: &[u8], tag: &str| floats(bytes, |p| p.contains("/01fb/733c/") && p.contains(tag));
    let w = archive(&m);
    assert_eq!(view(&source, "7362"), [START], "premise");
    assert_eq!(view(&w, "7362"), [skpwright::unstable::INCH]);
    assert_eq!(view(&w, "7363"), [END]);
    // An unset distance stays the stored -1.
    m.rendering.as_mut().unwrap().fog_end_m = -1.0;
    assert_eq!(view(&archive(&m), "7363"), [-1.0]);
}

#[test]
fn stored_snap_positions_are_written_bit_for_bit() {
    for file in ["2027/h-snap.skp", "2027/j-snap-skew.skp"] {
        let source = corpus_bytes(file);
        let held = snaps(&source);
        assert!(!held.is_empty(), "{file}");
        assert_eq!(
            bits(&snaps(&archive(&read(&source)))),
            bits(&held),
            "{file}"
        );
    }
}

#[test]
fn a_moved_snap_is_written_where_it_was_moved() {
    let mut m = read(&corpus_bytes("2027/h-snap.skp"));
    m.features.snaps[0].position_m = [1.0, 0.0, 0.0];
    assert_eq!(snaps(&archive(&m)), [skpwright::unstable::INCH, 0.0, 0.0]);
}

// ----------------------------------------------- when an image was loaded

const AIRBRUSH: &str = "pairs/webapp/box-sty-airbrush.skp";

fn record_times(bytes: &[u8]) -> Vec<i128> {
    leaves(bytes)
        .expect("leaves")
        .into_iter()
        .filter(|l| l.path.ends_with("/2ee0/2ee3") || l.path == "Watermark17.time")
        .map(|l| match l.value {
            LeafValue::Int(v) => v,
            v => panic!("{v:?}"),
        })
        .collect()
}

/// The `info_time` values of the style documents.
fn document_times(bytes: &[u8]) -> Vec<String> {
    let doc = ArchiveDocument::open(bytes).unwrap();
    let mut names: Vec<String> = doc.entry_names().iter().map(|n| n.to_string()).collect();
    names.retain(|n| n.starts_with("styles/") && n.ends_with(".xml"));
    names.sort();
    let mut out = Vec::new();
    for n in names {
        let xml = String::from_utf8(doc.entry(&n).unwrap().to_vec()).unwrap();
        for part in xml.split("info_time=\"").skip(1) {
            out.push(format!("{n} {}", part.split('"').next().unwrap()));
        }
    }
    out
}

#[test]
fn a_watermark_record_keeps_its_own_time() {
    let source = corpus_bytes(AIRBRUSH);
    let held = record_times(&source);
    assert_eq!(held, [1_790_406_769]);
    let documents = document_times(&source);
    assert!(
        documents.iter().any(|t| !t.ends_with(" 1790406769")),
        "premise: a style lists it with another time: {documents:?}"
    );
    let w = archive(&read(&source));
    assert_eq!(record_times(&w), held);
    assert_eq!(document_times(&w), documents);
}

fn set_record_times(r: &mut Record, time: u32) {
    if let Body::Kids(kids) = &mut r.body {
        for k in kids {
            if (r.tag, k.tag) == (0x2EE0, 0x2EE3) {
                k.body = Body::Leaf(time.to_le_bytes().to_vec());
            } else {
                set_record_times(k, time);
            }
        }
    }
}

/// [`AIRBRUSH`] with every load time 0.
fn timeless() -> Vec<u8> {
    let mut doc = ArchiveDocument::open(&corpus_bytes(AIRBRUSH)).unwrap();
    let mut tree = doc.tree().unwrap();
    set_record_times(&mut tree, 0);
    doc.set_tree(&tree);
    let names: Vec<String> = doc.entry_names().iter().map(|n| n.to_string()).collect();
    for n in names.iter().filter(|n| n.ends_with("style.xml")) {
        let xml = String::from_utf8(doc.entry(n).unwrap().to_vec()).unwrap();
        let mut out = String::new();
        for (i, part) in xml.split("info_time=\"").enumerate() {
            match i {
                0 => out.push_str(part),
                _ => out.push_str(&format!(
                    "info_time=\"0{}",
                    &part[part.find('"').unwrap()..]
                )),
            }
        }
        doc.set_entry(n, out.into_bytes());
    }
    doc.write().unwrap()
}

#[test]
fn a_stored_time_of_zero_is_kept_in_both_containers() {
    let source = timeless();
    let documents = document_times(&source);
    assert!(documents.iter().all(|t| t.ends_with(" 0")), "{documents:?}");
    let m = read(&source);
    let w = archive(&m);
    assert_eq!(record_times(&w), [0]);
    assert_eq!(document_times(&w), documents);

    let s = stream(&m);
    let times = record_times(&s);
    assert!(
        !times.is_empty() && times.iter().all(|t| *t == 0),
        "{times:?}"
    );
    let again = read(&s);
    assert_eq!(record_times(&stream(&again)), times);
    assert_eq!(record_times(&archive(&again)), [0]);
}

#[test]
fn a_new_image_has_the_time_of_writing_and_an_edited_time_is_written() {
    let mut m = read(&timeless());
    let mut new = m.styles[0].watermarks[0].clone();
    new.name = "another".into();
    m.watermarks.push(new);
    let times = record_times(&archive(&m));
    assert_eq!(times, [0, i128::from(CLOCK)]);
    assert!(record_times(&stream(&m)).contains(&i128::from(CLOCK)));

    let mut m = read(&corpus_bytes(AIRBRUSH));
    for w in m
        .styles
        .iter_mut()
        .flat_map(|s| &mut s.watermarks)
        .chain(&mut m.watermarks)
    {
        w.time = 77;
    }
    assert_eq!(record_times(&archive(&m)), [77]);
}
