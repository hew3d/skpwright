//! §16.4: an arc curve record names its first and last member edge
//! (`0x4a3b` / `0x4a3c`). SketchUp's own saves name the edge at the
//! arc's start angle first, including on a full circle, whose member
//! edges are not stored from that edge on. A file written anew from the
//! model must name the same edges.

use std::collections::BTreeMap;
use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget, Build, Record};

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

fn corpus(name: &str) -> Vec<u8> {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("../../corpus");
    path.push(name);
    std::fs::read(path).unwrap()
}

/// Every arc of the file SketchUp saved, written anew, names the edges
/// SketchUp named.
fn check(name: &str) {
    let data = corpus(name);
    let saved = arc_ends(&data);
    assert!(!saved.is_empty(), "{name}: no arc curves");

    let m = Model::parse(&data).unwrap();
    let own = Build::of_model(&m).expect("a row of the build table");
    for target in [ArchiveTarget::Build(own), ArchiveTarget::ByContent] {
        let (bytes, _) = m.to_archive(target).unwrap();
        let written = arc_ends(&bytes);
        let wrong: Vec<_> = saved
            .iter()
            .filter(|(id, e)| written.get(id) != Some(e))
            .map(|(id, e)| (*id, *e, written.get(id).copied()))
            .collect();
        assert!(
            wrong.is_empty(),
            "{name} ({target:?}): {} of {} arcs name other end edges \
             (curve, saved, written): {wrong:?}",
            wrong.len(),
            saved.len()
        );
    }
}

#[test]
fn battery_door_arcs_keep_their_end_edges() {
    check("2021/battery_door.skp");
}

#[test]
fn clip2040_arcs_keep_their_end_edges() {
    check("2021/Clip2040_v1.skp");
}

#[test]
fn tool_holder_arcs_keep_their_end_edges() {
    check("2021/tool_holder_4.skp");
}

#[test]
fn camera_holder_arcs_keep_their_end_edges() {
    check("2022/Camera_holder_Magician.skp");
}

#[test]
fn outlet_lock_arcs_keep_their_end_edges() {
    check("2022/Outlet_Lock.skp");
}
