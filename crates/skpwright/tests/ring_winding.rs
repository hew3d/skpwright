//! Both writers reverse a ring wound against its face's stored normal, so
//! that the two containers hold the same face.
#![cfg(feature = "unstable")]

use skpwright::unstable::raw::{GeometryRun, RawModel};
use skpwright::{Entities, Model, Release, WriteEnv, WriteOptions, METERS_PER_INCH};

const L: f64 = 39.37;
const RELEASES: [Release; 2] = [Release::R2017, Release::LATEST];

type P = [f64; 3];

/// A square with a square hole in the plane z = 0, its front upward.
fn holed() -> RawModel {
    let outer: [P; 4] = [[0.0, 0.0, 0.0], [L, 0.0, 0.0], [L, L, 0.0], [0.0, L, 0.0]];
    let hole: [P; 4] = [
        [10.0, 10.0, 0.0],
        [20.0, 10.0, 0.0],
        [20.0, 20.0, 0.0],
        [10.0, 20.0, 0.0],
    ];
    let mut m = Model::new();
    m.add_face(Entities::Root, &outer, &[&hole]).unwrap();
    m.into_raw()
}

fn root(raw: &RawModel) -> &GeometryRun {
    raw.geometry
        .iter()
        .find(|r| r.def_index.is_none())
        .expect("a root run")
}

fn root_mut(raw: &mut RawModel) -> &mut GeometryRun {
    raw.geometry
        .iter_mut()
        .find(|r| r.def_index.is_none())
        .expect("a root run")
}

/// The z of the Newell normal of a ring.
fn turn(run: &GeometryRun, ring: &[u32]) -> f64 {
    (0..ring.len())
        .map(|k| {
            let a = run.mesh.vertices[ring[k] as usize];
            let b = run.mesh.vertices[ring[(k + 1) % ring.len()] as usize];
            (a[0] - b[0]) * (a[1] + b[1])
        })
        .sum()
}

/// Write `raw` to each container and read it back: the normal is `z` up,
/// the outer loop runs counter-clockwise about it and the hole clockwise,
/// as a face read from a file holds them.
#[track_caller]
fn agrees(raw: RawModel, z: f64) {
    let m = Model::from_raw(raw);
    for release in RELEASES {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(0, 0))
            .unchecked();
        let bytes = m.to_bytes(&options).unwrap().bytes;
        let back = RawModel::parse(&bytes).unwrap();
        let run = root(&back);
        assert_eq!(run.mesh.faces.len(), 1, "{release:?}");
        let face = &run.mesh.faces[0];
        assert!(
            (face.normal[2] - z).abs() < 1e-9,
            "{release:?}: {:?}",
            face.normal
        );
        assert_eq!(face.holes.len(), 1, "{release:?}");
        assert!(turn(run, &face.outer) * z > 0.0, "{release:?}: outer");
        assert!(turn(run, &face.holes[0]) * z < 0.0, "{release:?}: hole");
    }
}

#[test]
fn a_face_that_agrees_with_its_normal_is_written_as_it_is() {
    agrees(holed(), 1.0);
}

/// The probe `p09-opposite`.
#[test]
fn a_normal_opposite_the_loops_turns_the_rings() {
    let mut raw = holed();
    root_mut(&mut raw).mesh.faces[0].normal = [0.0, 0.0, -1.0];
    agrees(raw, -1.0);
}

#[test]
fn an_outer_ring_wound_against_the_normal_is_reversed() {
    let mut raw = holed();
    root_mut(&mut raw).mesh.faces[0].outer.reverse();
    agrees(raw, 1.0);
}

#[test]
fn a_hole_wound_against_the_normal_is_reversed() {
    let mut raw = holed();
    root_mut(&mut raw).mesh.faces[0].holes[0].reverse();
    agrees(raw, 1.0);
}

/// Move the vertices of the holed square's outer loop or hole, then write the
/// face to each container: a ring that bounds no area, or has a point that is
/// not finite, is left in the direction it has.
#[track_caller]
fn left_as_it_is(hole: bool, points: [P; 4]) {
    fn ring(run: &GeometryRun, hole: bool) -> Vec<[u64; 2]> {
        let face = &run.mesh.faces[0];
        let ring = if hole { &face.holes[0] } else { &face.outer };
        // x and y tell the four points apart in every case here.
        ring.iter()
            .map(|&v| {
                let p = run.mesh.vertices[v as usize];
                [p[0].to_bits(), p[1].to_bits()]
            })
            .collect()
    }
    let mut raw = holed();
    let run = root_mut(&mut raw);
    // An outer ring is tried alone: beside a hole that has an area, a reader
    // cannot tell which loop is the outer one.
    if !hole {
        run.mesh.faces[0].holes.clear();
    }
    let face = &run.mesh.faces[0];
    let held = if hole { &face.holes[0] } else { &face.outer }.clone();
    for (&v, p) in held.iter().zip(points) {
        run.mesh.vertices[v as usize] = p.map(|x| x * METERS_PER_INCH);
        run.mesh.vertices_in[v as usize] = p;
    }
    let want = ring(run, hole);
    let m = Model::from_raw(raw);
    for release in RELEASES {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(0, 0))
            .unchecked();
        let bytes = m.to_bytes(&options).unwrap().bytes;
        let back = RawModel::parse(&bytes).unwrap();
        let got = ring(root(&back), hole);
        assert!(
            (0..got.len()).any(|k| {
                let mut turned = got.clone();
                turned.rotate_left(k);
                turned == want
            }),
            "{release:?}: the ring was reversed or changed: {got:?}, held {want:?}"
        );
    }
}

/// Four points on one line, in an order no rotation of which is its reverse.
fn collinear(x0: f64, y: f64) -> [P; 4] {
    [0.0, 2.0, 8.0, 6.0].map(|dx| [x0 + dx, y, 0.0])
}

#[test]
fn an_outer_ring_without_area_is_left_as_it_is() {
    left_as_it_is(false, collinear(0.0, 0.0));
}

#[test]
fn a_hole_without_area_is_left_as_it_is() {
    left_as_it_is(true, collinear(10.0, 15.0));
}

#[test]
fn an_outer_ring_with_a_nan_point_is_left_as_it_is() {
    left_as_it_is(
        false,
        [
            [0.0, 0.0, 0.0],
            [L, 0.0, 0.0],
            [L, L, f64::NAN],
            [0.0, L, 0.0],
        ],
    );
}
