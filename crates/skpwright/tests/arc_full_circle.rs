//! §16.4: a full circle names the edge at its start angle first. A stored
//! sweep of one turn rarely subtracts back to exactly one turn when the
//! start angle is not zero.

mod common;

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget, Record};
use skpwright::WriteEnv;

const ARC_CURVES: u16 = 0x1397;
const ARC_CURVE: u16 = 0x4C2C;
const CURVE: u16 = 0x4A38;
const ENTITY_BASE: u16 = 0x05DC;
const ENTITY_ID: u16 = 0x05DE;
const FIRST_EDGE: u16 = 0x4A3B;
const LAST_EDGE: u16 = 0x4A3C;

fn uint(r: Option<&Record>) -> u64 {
    match r.map(|r| &r.body) {
        Some(skpwright::unstable::Body::Leaf(b)) => b
            .iter()
            .rev()
            .fold(0, |acc, &byte| acc << 8 | u64::from(byte)),
        _ => panic!("not a leaf"),
    }
}

/// Curve id to (first edge id, last edge id), over every container.
fn ends(r: &Record, out: &mut BTreeMap<u64, (u64, u64)>) {
    if r.tag == ARC_CURVES {
        for arc in r.all(ARC_CURVE) {
            let c = arc.get(CURVE).expect("an arc's curve");
            let id = c.path(&[ENTITY_BASE, ENTITY_ID]);
            out.insert(uint(id), (uint(c.get(FIRST_EDGE)), uint(c.get(LAST_EDGE))));
        }
        return;
    }
    for k in r.children() {
        ends(k, out);
    }
}

fn arc_ends(file: &[u8]) -> BTreeMap<u64, (u64, u64)> {
    let mut out = BTreeMap::new();
    ends(&Document::open(file).unwrap().tree().unwrap(), &mut out);
    out
}

fn write(m: &Model) -> Vec<u8> {
    let env = WriteEnv::new(1_700_000_000, 7);
    m.to_archive_with(ArchiveTarget::ByContent, env).unwrap().0
}

/// The source model with every full circle restarted at `start`, its
/// sweep `sweep`; also how many circles there are.
fn restarted(source: &Model, start: f64, sweep: f64) -> (Model, usize) {
    let mut m = source.clone();
    let mut seen = 0;
    for run in &mut m.geometry {
        for c in &mut run.curves {
            let Some(a) = &mut c.arc else { continue };
            if (a.end_rad - a.start_rad - TAU).abs() < 1e-9 {
                a.start_rad = start;
                a.end_rad = start + sweep;
                seen += 1;
            }
        }
    }
    (m, seen)
}

#[test]
fn a_full_circle_one_ulp_off_a_turn_names_the_edges_at_its_start() {
    let source = common::model("2021/battery_door.skp");
    for degrees in [104.0_f64, 109.0, 117.0, 130.0, 140.0] {
        let start = degrees.to_radians();
        assert_ne!((start + TAU) - start, TAU, "{degrees}: no rounding");
        let (exact, seen) = restarted(&source, start, TAU);
        assert!(seen > 0, "no full circle");
        // Short of a turn by far more than rounding, and far less than
        // an edge: the same edges are at the ends.
        let (short, _) = restarted(&source, start, TAU - 1e-6);
        let got = arc_ends(&write(&exact));
        assert_eq!(got, arc_ends(&write(&short)), "start {degrees}");
    }
}
