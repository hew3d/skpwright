//! A face's plane `[a, b, c, d]` (§5.2, §16.4 `0x0dad`) is written bit for
//! bit as read while the face is as read, and the offset `d` of a face
//! whose vertices moved is computed from where they are. The pairs are a
//! 2017 corpus file and SketchUp's save of it in the 2026 container, which
//! keeps those planes.

mod common;
mod written;

use std::collections::{BTreeMap, HashSet};

use common::{corpus_bytes, model};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{Record, StreamDocument, INCH};
use skpwright::Release;
use written::*;

type Plane = [u64; 4];

/// The names of the twins used: `2017/<name>` and `2026/<name>`.
const TWINS: [&str; 2] = ["house.skp", "house-plus.skp"];

fn uint(r: &Record) -> u32 {
    leaf(r)
        .iter()
        .rev()
        .fold(0, |n, &b| (n << 8) | u32::from(b))
}

/// The plane of every face record of a 2026-container file, by the face's
/// persistent id.
fn planes(bytes: &[u8]) -> BTreeMap<u32, Plane> {
    let root = root(bytes);
    all_below(&root, 0x0DAC)
        .iter()
        .map(|face| {
            let id = uint(all_below(face, 0x05DE)[0]);
            let data = leaf(only(face, 0x0DAD, "face plane"));
            let plane = std::array::from_fn(|i| {
                u64::from_le_bytes(data[8 * i..8 * i + 8].try_into().unwrap())
            });
            (id, plane)
        })
        .collect()
}

fn plane_bytes(p: &Plane) -> Vec<u8> {
    p.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// How many of `planes` the bytes of a stream-container file do not hold.
fn missing_from<'a>(stream: &[u8], planes: impl Iterator<Item = &'a Plane>) -> usize {
    let held: HashSet<&[u8]> = stream.windows(32).collect();
    planes
        .filter(|p| !held.contains(plane_bytes(p).as_slice()))
        .count()
}

/// The pids in `want` whose plane `got` does not hold bit for bit.
fn changed(want: &BTreeMap<u32, Plane>, got: &BTreeMap<u32, Plane>) -> Vec<u32> {
    want.iter()
        .filter(|(pid, p)| got.get(pid) != Some(p))
        .map(|(&pid, _)| pid)
        .collect()
}

#[test]
fn a_rewrite_of_a_2026_container_file_keeps_every_face_plane() {
    let mut lost = Vec::new();
    for name in TWINS {
        let file = format!("2026/{name}");
        let want = planes(&corpus_bytes(&file));
        assert!(!want.is_empty());
        let m = model(&file);
        for release in [Release::R2026, Release::R2027] {
            let got = planes(&write(&m, release).0);
            assert_eq!(got.len(), want.len(), "{file}, {release:?}: faces");
            let n = changed(&want, &got).len();
            if n > 0 {
                lost.push(format!("{file}, {release:?}: {n} of {}", want.len()));
            }
        }
    }
    assert!(lost.is_empty(), "planes changed: {lost:#?}");
}

#[test]
fn a_conversion_to_the_stream_container_keeps_every_face_plane() {
    let mut lost = Vec::new();
    for name in TWINS {
        let file = format!("2026/{name}");
        let want = planes(&corpus_bytes(&file));
        let m = model(&file);
        for release in [Release::R2017, Release::R2020] {
            let bytes = StreamDocument::from_model(&m, release).unwrap().write();
            let n = missing_from(&bytes, want.values());
            if n > 0 {
                lost.push(format!("{file}, {release:?}: {n} of {}", want.len()));
            }
        }
    }
    assert!(lost.is_empty(), "planes changed: {lost:#?}");
}

#[test]
fn a_conversion_from_the_stream_container_keeps_every_face_plane() {
    let mut lost = Vec::new();
    for name in TWINS {
        let file = format!("2017/{name}");
        let source = corpus_bytes(&file);
        let got = planes(&write(&model(&file), Release::R2027).0);
        assert!(!got.is_empty());
        let n = missing_from(&source, got.values());
        if n > 0 {
            lost.push(format!("{file}: {n} of {}", got.len()));
        }
    }
    assert!(lost.is_empty(), "planes not in the source: {lost:#?}");
}

/// The face's offset as computed from its vertices: midway between them
/// along its normal, inches.
fn offset(vertices: &[[f64; 3]], ring: &[u32], n: [f64; 3]) -> f64 {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &i in ring {
        let p = vertices[i as usize];
        let h = (n[0] * p[0] + n[1] * p[1] + n[2] * p[2]) * INCH;
        lo = lo.min(h);
        hi = hi.max(h);
    }
    -(lo + hi) / 2.0
}

/// Moving one face along its normal moves the faces that share a vertex
/// with it: theirs are computed again, every other plane is as read.
#[test]
fn an_edit_recomputes_the_planes_of_the_edited_faces_alone() {
    let file = "2026/house.skp";
    let want = planes(&corpus_bytes(file));
    let mut m: Model = model(file);
    let run = m
        .geometry
        .iter()
        .position(|r| !r.mesh.faces.is_empty())
        .expect("a run with faces");
    let mesh = &mut m.geometry[run].mesh;
    let face = mesh.faces[0].clone();
    let moved: HashSet<u32> = face
        .outer
        .iter()
        .chain(face.holes.iter().flatten())
        .copied()
        .collect();
    for &i in &moved {
        for axis in 0..3 {
            mesh.vertices[i as usize][axis] += 0.5 * face.normal[axis];
        }
    }
    let ring = |f: &skpwright::unstable::raw::Mesh, i: usize| -> Vec<u32> {
        let f = &f.faces[i];
        f.outer
            .iter()
            .chain(f.holes.iter().flatten())
            .copied()
            .collect()
    };
    let edited: Vec<(u32, f64)> = (0..mesh.faces.len())
        .filter(|&i| ring(mesh, i).iter().any(|v| moved.contains(v)))
        .map(|i| {
            let d = offset(&mesh.vertices, &ring(mesh, i), mesh.faces[i].normal);
            (mesh.faces[i].pid, d)
        })
        .collect();

    let got = planes(&write(&m, Release::R2027).0);
    for (pid, d) in &edited {
        let written = f64::from_bits(got[pid][3]);
        assert!((written - d).abs() < 1e-6, "face {pid}: {written} for {d}");
    }
    assert!(
        (f64::from_bits(got[&face.pid][3]) - f64::from_bits(want[&face.pid][3])).abs() > 1.0,
        "the moved face has a new plane"
    );
    let mut unedited = want.clone();
    unedited.retain(|pid, _| !edited.iter().any(|e| e.0 == *pid));
    assert!(!unedited.is_empty());
    let n = changed(&unedited, &got).len();
    assert_eq!(n, 0, "{n} of {} unedited planes changed", unedited.len());
}
