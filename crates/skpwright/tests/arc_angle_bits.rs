//! An arc's stored start and end angle are written back bit for bit: a
//! negative zero stays one, and a NaN keeps its payload (spec §6.4, §16.4).
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;

use std::f64::consts::PI;
use std::path::PathBuf;

use census::Class;
use common::{corpus_bytes, model};
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::{Arc, RadialDimension, RawModel};
use skpwright::unstable::{ArchiveDocument, Body, Record, StreamDocument};
use skpwright::Release;

const NAN: f64 = f64::from_bits(0x7ff8_0000_dead_beef);

/// Start and end angle, each case one an `==` takes for another or cannot
/// compare.
const ANGLES: [(f64, f64); 5] = [(0.0, -0.0), (-0.0, PI), (-0.0, -0.0), (0.0, NAN), (NAN, PI)];

/// The bits of the two angles of every arc of `bytes`, by the leaf path
/// ends `start` and `end`.
fn angles(bytes: &[u8], start: &str, end: &str) -> Vec<(u64, u64)> {
    let all = leaves(bytes).expect("leaves");
    let at = |suffix: &str| {
        all.iter()
            .filter(|l| l.path.ends_with(suffix))
            .map(|l| match l.value {
                LeafValue::Float(x) => x.to_bits(),
                ref other => panic!("{suffix}: {other:?}"),
            })
            .collect::<Vec<_>>()
    };
    at(start).into_iter().zip(at(end)).collect()
}

fn pair(a: f64, b: f64) -> Vec<u8> {
    [a.to_le_bytes(), b.to_le_bytes()].concat()
}

fn check(failed: Vec<String>) {
    assert!(failed.is_empty(), "start, end as written:\n{failed:#?}");
}

fn note(failed: &mut Vec<String>, (a, b): (f64, f64), got: &[(u64, u64)]) {
    if got != [(a.to_bits(), b.to_bits())] {
        failed.push(format!(
            "{:#018x} {:#018x} -> {got:x?}",
            a.to_bits(),
            b.to_bits()
        ));
    }
}

#[test]
fn a_stream_arc_is_written_back_bit_for_bit() {
    const PATHS: (&str, &str) = ("ArcCurve17.params[9]", "ArcCurve17.params[10]");
    let file = corpus_bytes("2017/arc.skp");
    let from = pair(0.0, PI);
    let places: Vec<usize> = (0..=file.len() - 16)
        .filter(|&i| file[i..i + 16] == from[..])
        .collect();
    assert_eq!(places.len(), 1, "the arc's angles");
    let mut failed = Vec::new();
    for (a, b) in ANGLES {
        let mut source = file.clone();
        source[places[0]..places[0] + 16].copy_from_slice(&pair(a, b));
        assert_eq!(
            angles(&source, PATHS.0, PATHS.1),
            [(a.to_bits(), b.to_bits())]
        );
        let m = RawModel::parse(&source).expect("parse");
        let written = StreamDocument::from_model(&m, Release::R2017)
            .expect("written")
            .write();
        note(&mut failed, (a, b), &angles(&written, PATHS.0, PATHS.1));
    }
    check(failed);
}

/// Put `to` as the angles of the arc record that holds `from`.
fn set_angles(r: &mut Record, from: &[u8], to: &[u8]) -> usize {
    let tag = r.tag;
    match &mut r.body {
        Body::Leaf(b) if tag == 0x4C2D && b.len() == 128 && b[112..] == *from => {
            b[112..].copy_from_slice(to);
            1
        }
        Body::Leaf(_) => 0,
        Body::Kids(kids) => kids.iter_mut().map(|k| set_angles(k, from, to)).sum(),
    }
}

#[test]
fn an_archive_arc_is_written_back_bit_for_bit() {
    const PATHS: (&str, &str) = ("/4c2d[14]", "/4c2d[15]");
    let file = corpus_bytes("2026/arc.skp");
    let mut failed = Vec::new();
    for (a, b) in ANGLES {
        let mut doc = ArchiveDocument::open(&file).expect("open");
        let mut root = doc.tree().expect("tree");
        let set = set_angles(&mut root, &pair(0.0, PI), &pair(a, b));
        assert_eq!(set, 1, "the arc's angles");
        doc.set_tree(&root);
        let source = doc.write().expect("write");
        assert_eq!(
            angles(&source, PATHS.0, PATHS.1),
            [(a.to_bits(), b.to_bits())]
        );
        let m = RawModel::parse(&source).expect("parse");
        let written = census_write(&m);
        note(&mut failed, (a, b), &angles(&written, PATHS.0, PATHS.1));
    }
    check(failed);
}

/// `m` written at its own build row, as the census writes it.
fn census_write(m: &RawModel) -> Vec<u8> {
    let row = skpwright::unstable::Build::of_model(m).expect("a row");
    m.to_archive_with_ids(
        skpwright::unstable::ArchiveTarget::Build(row),
        skpwright::WriteEnv::new(census::CLOCK, 0),
    )
    .expect("written")
    .0
}

/// The arc a radial dimension holds when it names no edge; no committed
/// file has one.
#[test]
fn a_radial_dimension_arc_is_written_back_bit_for_bit() {
    const PATHS: (&str, &str) = ("RadialDimension17.arc[9]", "RadialDimension17.arc[10]");
    let stream = |m: &RawModel| {
        StreamDocument::from_model(m, Release::R2017)
            .expect("written")
            .write()
    };
    let mut failed = Vec::new();
    for (a, b) in ANGLES {
        let mut arc = Arc::default();
        arc.set_x_axis_in([1.0, 0.0, 0.0]);
        arc.set_y_axis_in([0.0, 1.0, 0.0]);
        arc.set_radius_in(1.0);
        arc.start_rad = a;
        arc.end_rad = b;
        let mut m = model("2017/box.skp");
        m.radial_dimensions = vec![RadialDimension {
            pid: 900_001,
            def_index: None,
            edge: None,
            arc: Some(arc),
            diameter: false,
            leader: [0.0; 2],
            text_override: String::new(),
            font: None,
            aligned: false,
            arrow: 3,
            layer: 0,
            material: None,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
        }];
        let first = stream(&m);
        let again = stream(&RawModel::parse(&first).expect("parse"));
        note(&mut failed, (a, b), &angles(&first, PATHS.0, PATHS.1));
        note(&mut failed, (a, b), &angles(&again, PATHS.0, PATHS.1));
    }
    check(failed);
}

// ------------------------------------------- files outside the corpus

/// Found by hash with `SKPWRIGHT_CENSUS_DIR` naming the collection root;
/// unset, the test passes without running.
#[test]
fn witnesses_of_a_negative_zero_end_angle() {
    let Some(root) = std::env::var_os("SKPWRIGHT_CENSUS_DIR").map(PathBuf::from) else {
        return;
    };
    let mut failed = Vec::new();
    for hash in [
        "61f56ec4e407662167431020775af928c91c2c5d137e0e36388f1ed19e595f4e",
        "9e4b466ecebe52bdbb2416c0ec697713e6ee4fe6cb5174cf160e08904f9e7084",
    ] {
        let bytes = common::pinned_file(&root, hash, hash);
        let census = census::census(&bytes, false, hash)
            .unwrap_or_else(|skip| panic!("{hash}: not compared: {skip:?}"));
        let lost = (census.diffs.iter())
            .filter(|d| d.class == Class::Loss && d.path == "ArcCurve17.params[10]")
            .count();
        if lost > 0 {
            failed.push(format!("{hash}: {lost}"));
        }
    }
    assert!(failed.is_empty(), "end angles lost: {failed:?}");
}
