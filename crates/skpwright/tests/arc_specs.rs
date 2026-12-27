//! What a written file holds of the arcs of the committed files.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use skpwright::unstable::raw::{Arc, Curve, Mesh, RawModel};
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Body, Build, Record};
use skpwright::{Container, Release, WriteEnv, WriteOptions};

#[path = "common/arcs.rs"]
mod arcs;

const ARC_CURVES: u16 = 0x1397;
const ARC_CURVE: u16 = 0x4C2C;
const CURVE: u16 = 0x4A38;
const ENTITY_BASE: u16 = 0x05DC;
const ENTITY_ID: u16 = 0x05DE;
const FIRST_EDGE: u16 = 0x4A3B;
const LAST_EDGE: u16 = 0x4A3C;

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn skp_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            skp_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "skp") {
            out.push(path);
        }
    }
}

/// Every committed file's name under `corpus/`, with `/` separators.
fn committed() -> Vec<String> {
    let mut files = Vec::new();
    skp_files(&corpus(), &mut files);
    let mut names: Vec<_> = files
        .iter()
        .map(|p| {
            let rel = p.strip_prefix(corpus()).unwrap();
            rel.to_string_lossy().replace('\\', "/")
        })
        .collect();
    names.sort();
    names
}

// The end edges of the archive container's arcs (§16.4).

fn uint(r: Option<&Record>) -> u64 {
    match r.map(|r| &r.body) {
        Some(Body::Leaf(b)) => b
            .iter()
            .rev()
            .fold(0, |acc, &byte| acc << 8 | u64::from(byte)),
        _ => panic!("not a leaf"),
    }
}

/// (curve id, first edge id, last edge id), over every container.
fn ends(r: &Record, out: &mut Vec<(u64, u64, u64)>) {
    if r.tag == ARC_CURVES {
        for arc in r.all(ARC_CURVE) {
            let c = arc.get(CURVE).expect("an arc's curve");
            let id = c.path(&[ENTITY_BASE, ENTITY_ID]);
            out.push((uint(id), uint(c.get(FIRST_EDGE)), uint(c.get(LAST_EDGE))));
        }
        return;
    }
    for k in r.children() {
        ends(k, out);
    }
}

fn arc_ends(file: &[u8]) -> Vec<(u64, u64, u64)> {
    let mut out = Vec::new();
    ends(
        &ArchiveDocument::open(file).unwrap().tree().unwrap(),
        &mut out,
    );
    out.sort_unstable();
    out
}

/// Every arc of every committed archive file, written at the file's own
/// release, names the first and last edge the file names.
#[test]
fn every_arc_of_the_archive_files_keeps_its_end_edges() {
    let (mut checked, mut wrong) = (0, Vec::new());
    for name in committed() {
        let data = std::fs::read(corpus().join(&name)).unwrap();
        let Ok(m) = RawModel::parse(&data) else {
            continue;
        };
        if m.container != Container::Archive {
            continue;
        }
        let saved = arc_ends(&data);
        if saved.is_empty() {
            continue;
        }
        let target = match Build::of_model(&m) {
            Some(build) => ArchiveTarget::Build(build),
            None => ArchiveTarget::Release(m.release().expect("a release")),
        };
        let (bytes, _) = m.to_archive(target).unwrap();
        let written: BTreeSet<_> = arc_ends(&bytes).into_iter().collect();
        checked += saved.len();
        let lost: Vec<_> = saved.iter().filter(|a| !written.contains(a)).collect();
        if !lost.is_empty() {
            wrong.push(format!(
                "{name}: {} of {} arcs name other end edges (curve, first, last): {lost:?}",
                lost.len(),
                saved.len()
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(checked > 1000, "{checked} arcs");
}

// The stream container.

fn for_2017() -> WriteOptions {
    WriteOptions::new()
        .release(Release::R2017)
        .env(WriteEnv::new(0, 0))
}

/// Axes square to each other and of one length.
fn circular(a: &Arc) -> bool {
    let dot = |u: [f64; 3], v: [f64; 3]| (0..3).map(|k| u[k] * v[k]).sum::<f64>();
    let (x, y) = (
        dot(a.x_axis_m, a.x_axis_m).sqrt(),
        dot(a.y_axis_m, a.y_axis_m).sqrt(),
    );
    (x - y).abs() <= 1e-9 * x.max(y) && dot(a.x_axis_m, a.y_axis_m).abs() <= 1e-9 * x * y
}

type Point = [i64; 3];

/// The end vertices of a curve's members, in file order.
fn members(mesh: &Mesh, curve: usize) -> Vec<[u32; 2]> {
    (mesh.edges.iter())
        .filter(|e| e.curve == Some(curve as u32))
        .map(|e| [e.v0, e.v1])
        .collect()
}

/// Members as a set of edges by end points, whichever way they run.
fn edge_set(mesh: &Mesh, ends: &[[u32; 2]]) -> Vec<[Point; 2]> {
    let point = |v: u32| {
        // Off the halves that typed lengths fall on.
        mesh.vertices[v as usize].map(|c| (c / 0.0254 * 1e6 + 0.123).round() as i64)
    };
    let mut out: Vec<_> = ends
        .iter()
        .map(|e| {
            let mut p = e.map(point);
            p.sort_unstable();
            p
        })
        .collect();
    out.sort_unstable();
    out
}

/// Field by field, the lengths within 8 units in the last place and the
/// radius within 1e-12 relative.
fn same_arc(a: &Arc, b: &Arc) -> bool {
    let near = |a: [f64; 3], b: [f64; 3]| {
        a.iter()
            .zip(b)
            .all(|(&x, y)| x == y || (x.to_bits() as i64).abs_diff(y.to_bits() as i64) <= 8)
    };
    near(a.center_m, b.center_m)
        && near(a.x_axis_m, b.x_axis_m)
        && near(a.y_axis_m, b.y_axis_m)
        && (a.radius_m - b.radius_m).abs() <= 1e-12 * a.radius_m.abs()
        && a.normal == b.normal
        && (a.start_rad, a.end_rad) == (b.start_rad, b.end_rad)
}

/// Every arc that is no circle, of the three committed files that hold
/// one, written for 2017: the same edges and arc, one chain from the end
/// nearest the arc's start.
///
/// The order matters because SketchUp takes the start vertex of the first
/// member edge it reads for the arc's start: `docs/WRITING.md`, "What
/// SketchUp Make 2017 accepts", where a circle whose first member lies
/// elsewhere opened with its frame turned to that edge. The probe file of
/// that observation is not committed.
#[test]
fn arcs_that_are_no_circle_are_written_for_2017_as_one_chain() {
    let mut wrong = Vec::new();
    for (name, count) in [
        ("2024/test_export.skp", 2),
        ("third-party/theater-2026.skp", 16),
        ("2021/Bloc_parebaignoire_TO_STL.skp", 24),
    ] {
        let source = RawModel::read(corpus().join(name)).unwrap();
        let bytes = source.to_bytes(&for_2017()).unwrap().bytes;
        let read = RawModel::parse(&bytes).unwrap();
        let mut found = 0;
        for run in &source.geometry {
            for (at, curve) in run.curves.iter().enumerate() {
                let Some(arc) = curve.arc.as_ref().filter(|a| !circular(a)) else {
                    continue;
                };
                found += 1;
                let edges = edge_set(&run.mesh, &members(&run.mesh, at));
                let held = read.geometry.iter().find_map(|r| {
                    r.curves.iter().enumerate().find_map(|(c, curve)| {
                        let ends = members(&r.mesh, c);
                        let same = curve.arc.as_ref().is_some_and(|a| same_arc(a, arc))
                            && edge_set(&r.mesh, &ends) == edges;
                        same.then_some((&r.mesh, ends))
                    })
                });
                let what = format!(
                    "{name}: definition {:?}, curve {at}, {} edges",
                    run.def_index,
                    edges.len()
                );
                let Some((mesh, ends)) = held else {
                    wrong.push(format!("{what}: the arc and its edges are not held"));
                    continue;
                };
                let fault = arcs::fault(
                    &ends,
                    |v| mesh.vertices[v as usize],
                    arc.center_m,
                    arc.x_axis_m,
                    arc.y_axis_m,
                    arc.start_rad,
                );
                if let Some(fault) = fault {
                    wrong.push(format!("{what}: {fault}"));
                }
            }
        }
        assert_eq!(found, count, "{name}");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The circular arcs of the committed files are written for 2017 byte for
/// byte as `golden/arcs-2017.txt` records, so that a change to how
/// `add_curve` takes other arcs does not move them. An arc that is no
/// circle may be ordered otherwise, so its curve is written as a plain one
/// for this; every other byte of the file is held.
#[test]
fn files_with_circular_arcs_are_written_for_2017_as_before() {
    let golden = include_str!("golden/arcs-2017.txt");
    let mut got = String::new();
    for name in committed() {
        let Ok(mut m) = RawModel::read(corpus().join(&name)) else {
            continue;
        };
        let curves = || m.geometry.iter().flat_map(|r| &r.curves);
        if !curves().any(|c| c.arc.as_ref().is_some_and(circular)) {
            continue;
        }
        for run in &mut m.geometry {
            for c in &mut run.curves {
                if c.arc.as_ref().is_some_and(|a| !circular(a)) {
                    *c = Curve {
                        arc: None,
                        ..c.clone()
                    };
                }
            }
        }
        let bytes = m.to_bytes(&for_2017()).unwrap().bytes;
        got.push_str(&format!("{}  {name}\n", common::sha256(&bytes)));
    }
    let old: BTreeSet<_> = golden.lines().collect();
    let new: BTreeSet<_> = got.lines().collect();
    assert!(
        old == new,
        "expected and not written:\n{:#?}\nwritten and not expected:\n{}",
        old.difference(&new).collect::<Vec<_>>(),
        new.difference(&old).copied().collect::<Vec<_>>().join("\n")
    );
}

mod common;
