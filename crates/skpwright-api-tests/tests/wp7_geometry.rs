//! Geometry input: welding, edges, faces with holes, curves and arcs,
//! moving points, face and edge setters, texture positions, and what
//! refers to geometry (anchors and radial dimensions).

#![allow(clippy::field_reassign_with_default, clippy::needless_range_loop)]

use std::collections::HashSet;
use std::path::PathBuf;

use skpwright::{
    Anchor, Color, CurveArc, DefinitionKind, Dictionary, DimensionData, EdgeId, Entities, EntityId,
    ErrorKind, FaceId, FaceTexture, GeoLocation, Model, OwnerId, RadialDimensionData, Release,
    Side, TextData, Transform, Value, VertexId, WriteEnv, WriteOptions,
};

/// A 1x1 PNG.
const PNG: [u8; 69] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0x21, 0x27, 0x07,
    0x00, 0x02, 0xb6, 0x01, 0x05, 0x0a, 0x5b, 0xa6, 0x06, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

/// One metre in inches.
const S: f64 = 39.37007874015748;

const BOTH: [Release; 2] = [Release::R2017, Release::LATEST];

fn corpus_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

fn read(rel: &str) -> Model {
    Model::read(corpus_path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn options(release: Release) -> WriteOptions {
    WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
}

fn reread(m: &Model, release: Release) -> Model {
    let written = m
        .to_bytes(&options(release))
        .unwrap_or_else(|e| panic!("{release}: {e}"));
    Model::parse(&written.bytes).unwrap_or_else(|e| panic!("{release}: {e}"))
}

fn containers(m: &Model) -> Vec<Entities> {
    std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .collect()
}

fn counts(m: &Model, c: Entities) -> (usize, usize, usize) {
    (
        m.vertices(c).count(),
        m.edges(c).count(),
        m.faces(c).count(),
    )
}

/// The six rings of a box of side `s`, wound counter-clockwise seen from
/// outside: bottom, top, front, right, back, left.
fn cube_rings(s: f64) -> [[[f64; 3]; 4]; 6] {
    let v = [
        [0.0, 0.0, 0.0],
        [s, 0.0, 0.0],
        [s, s, 0.0],
        [0.0, s, 0.0],
        [0.0, 0.0, s],
        [s, 0.0, s],
        [s, s, s],
        [0.0, s, s],
    ];
    [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ]
    .map(|ring| ring.map(|i| v[i]))
}

fn add_cube(m: &mut Model, within: Entities, s: f64) -> Vec<FaceId> {
    cube_rings(s)
        .iter()
        .map(|ring| m.add_face(within, ring, &[]).unwrap())
        .collect()
}

const NORMALS: [[f64; 3]; 6] = [
    [0.0, 0.0, -1.0],
    [0.0, 0.0, 1.0],
    [0.0, -1.0, 0.0],
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [-1.0, 0.0, 0.0],
];

fn outer_points(m: &Model, f: FaceId) -> Vec<[f64; 3]> {
    m.face(f).unwrap().outer().points().collect()
}

/// `a` is `b` started somewhere else.
fn cyclic_eq<T: PartialEq + Clone>(a: &[T], b: &[T]) -> bool {
    a.len() == b.len()
        && (0..a.len().max(1)).any(|k| {
            let mut c = b.to_vec();
            c.rotate_left(k.min(b.len()));
            c == a
        })
}

// edges

#[test]
fn an_edge_and_its_two_vertices() {
    let mut m = Model::new();
    let e = m
        .add_edge(Entities::Root, [0.0; 3], [10.0, 0.0, 0.0])
        .unwrap();
    assert_eq!(counts(&m, Entities::Root), (2, 1, 0));
    let r = m.edge(e).unwrap();
    let [a, b] = r.ends();
    assert_eq!(m.point(a), Some([0.0; 3]));
    assert_eq!(m.point(b), Some([10.0, 0.0, 0.0]));
    assert!(!r.soft() && !r.smooth() && !r.hidden());
    assert_eq!(
        (r.layer(), r.material(), r.curve()),
        (m.default_layer(), None, None)
    );
    // the edge that joins the two points is returned, in either order
    for (p, q) in [
        ([0.0; 3], [10.0, 0.0, 0.0]),
        ([10.0, 0.0, 0.0], [-0.0, 0.0, 0.0]),
    ] {
        assert_eq!(m.add_edge(Entities::Root, p, q).unwrap(), e);
    }
    assert_eq!(counts(&m, Entities::Root), (2, 1, 0));
    let err = m.add_edge(Entities::Root, [1.0; 3], [1.0; 3]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    let err = m.add_edge(Entities::Root, [0.0; 3], [-0.0; 3]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(counts(&m, Entities::Root), (2, 1, 0));
}

#[test]
fn edge_setters() {
    let mut m = Model::new();
    let e = m
        .add_edge(Entities::Root, [0.0; 3], [1.0, 0.0, 0.0])
        .unwrap();
    let layer = m.add_layer("L").unwrap();
    let red = m.add_material("Red", Color::new(255, 0, 0, 255)).unwrap();
    m.edge_mut(e).unwrap().set_soft(true).unwrap();
    m.edge_mut(e).unwrap().set_smooth(true).unwrap();
    m.edge_mut(e).unwrap().set_hidden(true).unwrap();
    m.edge_mut(e).unwrap().set_casts_shadows(false).unwrap();
    m.edge_mut(e).unwrap().set_receives_shadows(false).unwrap();
    m.edge_mut(e).unwrap().set_layer(layer).unwrap();
    m.edge_mut(e).unwrap().set_material(Some(red)).unwrap();
    for release in BOTH {
        let back = reread(&m, release);
        let e = back.edges(Entities::Root).next().unwrap();
        let r = back.edge(e).unwrap();
        assert!(r.soft() && r.smooth() && r.hidden(), "{release}");
        assert!(!r.casts_shadows() && !r.receives_shadows(), "{release}");
        assert_eq!(back.layer(r.layer()).unwrap().name(), "L", "{release}");
        assert_eq!(back.material(r.material().unwrap()).unwrap().name(), "Red");
    }
}

// faces

#[test]
fn six_faces_make_a_cube_of_8_vertices_12_edges_and_6_faces() {
    let mut m = Model::new();
    let faces = add_cube(&mut m, Entities::Root, S);
    assert_eq!(counts(&m, Entities::Root), (8, 12, 6));
    assert_eq!(m.faces(Entities::Root).collect::<Vec<_>>(), faces);
    for ((&f, ring), normal) in faces.iter().zip(cube_rings(S)).zip(NORMALS) {
        let r = m.face(f).unwrap();
        // the outer loop is stored as given
        assert!(cyclic_eq(&outer_points(&m, f), &ring));
        for k in 0..3 {
            assert!((r.normal()[k] - normal[k]).abs() < 1e-12);
        }
        assert_eq!(r.front_material(), None);
        assert_eq!(r.back_material(), None);
        assert_eq!(r.layer(), m.default_layer());
        assert!(r.texture().is_none() && !r.hidden());
        assert_eq!(r.holes().count(), 0);
    }
    for release in BOTH {
        let back = reread(&m, release);
        assert_eq!(counts(&back, Entities::Root), (8, 12, 6), "{release}");
    }
}

#[test]
fn faces_weld_with_the_vertices_and_edges_already_there() {
    let mut m = Model::new();
    let a = m
        .add_edge(Entities::Root, [0.0; 3], [1.0, 0.0, 0.0])
        .unwrap();
    m.add_face(
        Entities::Root,
        &[
            [0.0; 3],
            [1.0, -0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, -0.0],
        ],
        &[],
    )
    .unwrap();
    assert_eq!(counts(&m, Entities::Root), (4, 4, 1));
    assert!(m.edges(Entities::Root).any(|e| e == a));
    // a definition's points are its own
    let d = m.add_definition("d", DefinitionKind::Component).unwrap();
    m.add_edge(Entities::Definition(d), [0.0; 3], [1.0, 0.0, 0.0])
        .unwrap();
    assert_eq!(counts(&m, Entities::Definition(d)), (2, 1, 0));
    // exact equality: a neighboring f64 is another point
    let near = f64::from_bits(1.0f64.to_bits() + 1);
    m.add_edge(Entities::Root, [near, 0.0, 0.0], [5.0, 0.0, 0.0])
        .unwrap();
    assert_eq!(counts(&m, Entities::Root), (6, 5, 1));
}

#[test]
fn repeated_and_closing_points_are_dropped() {
    let mut m = Model::new();
    let f = m
        .add_face(
            Entities::Root,
            &[
                [0.0; 3],
                [0.0; 3],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0; 3],
            ],
            &[],
        )
        .unwrap();
    assert_eq!(m.face(f).unwrap().outer().len(), 3);
    assert_eq!(counts(&m, Entities::Root), (3, 3, 1));
}

#[test]
fn a_loop_that_bounds_nothing_is_refused_and_adds_nothing() {
    let mut m = Model::new();
    let o = [0.0; 3];
    let x = [1.0, 0.0, 0.0];
    let y = [1.0, 1.0, 0.0];
    let line = [o, x, [2.0, 0.0, 0.0]];
    let good = [o, x, y];
    let bad: [&[[f64; 3]]; 4] = [&[], &[o, x], &[o, x, x, o], &line];
    for outer in bad {
        let err = m.add_face(Entities::Root, outer, &[]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{outer:?}");
    }
    let err = m.add_face(Entities::Root, &good, &[&[o, x]]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(counts(&m, Entities::Root), (0, 0, 0));
}

#[test]
fn a_hole_given_in_either_direction_is_stored_counter_clockwise() {
    let outer = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let ccw = [
        [2.0, 2.0, 0.0],
        [4.0, 2.0, 0.0],
        [4.0, 4.0, 0.0],
        [2.0, 4.0, 0.0],
    ];
    let mut cw = ccw;
    cw.reverse();
    let mut stored = Vec::new();
    for hole in [ccw, cw] {
        let mut m = Model::new();
        let f = m.add_face(Entities::Root, &outer, &[&hole]).unwrap();
        assert_eq!(counts(&m, Entities::Root), (8, 8, 1));
        let r = m.face(f).unwrap();
        assert_eq!(r.normal(), [0.0, 0.0, 1.0]);
        let holes: Vec<Vec<[f64; 3]>> = r.holes().map(|h| h.points().collect()).collect();
        assert_eq!(holes.len(), 1);
        assert!(cyclic_eq(&holes[0], &ccw), "{holes:?}");
        stored.push(holes[0].clone());
        for release in BOTH {
            let back = reread(&m, release);
            let f = back.faces(Entities::Root).next().unwrap();
            let got: Vec<[f64; 3]> = back
                .face(f)
                .unwrap()
                .holes()
                .next()
                .unwrap()
                .points()
                .collect();
            assert!(cyclic_eq(&got, &ccw), "{release}: {got:?}");
        }
    }
    assert!(cyclic_eq(&stored[0], &stored[1]));
}

#[test]
fn face_setters_and_reverse() {
    let mut m = Model::new();
    let f = m
        .add_face(
            Entities::Root,
            &[[0.0; 3], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]],
            &[&[[6.0, 2.0, 0.0], [8.0, 2.0, 0.0], [8.0, 4.0, 0.0]]],
        )
        .unwrap();
    let red = m.add_material("Red", Color::new(255, 0, 0, 255)).unwrap();
    let blue = m.add_material("Blue", Color::new(0, 0, 255, 255)).unwrap();
    let layer = m.add_layer("L").unwrap();
    let mut tex = FaceTexture::identity();
    tex.front = [2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0];
    tex.flags = [1, 0];
    m.face_mut(f)
        .unwrap()
        .set_front_material(Some(red))
        .unwrap();
    m.face_mut(f)
        .unwrap()
        .set_back_material(Some(blue))
        .unwrap();
    m.face_mut(f).unwrap().set_layer(layer).unwrap();
    m.face_mut(f).unwrap().set_hidden(true).unwrap();
    m.face_mut(f).unwrap().set_casts_shadows(false).unwrap();
    m.face_mut(f).unwrap().set_receives_shadows(false).unwrap();
    m.face_mut(f)
        .unwrap()
        .set_texture(Some(tex.clone()))
        .unwrap();
    let r = m.face(f).unwrap();
    assert_eq!(
        (r.front_material(), r.back_material(), r.layer()),
        (Some(red), Some(blue), layer)
    );
    assert!(r.hidden() && !r.casts_shadows() && !r.receives_shadows());
    assert_eq!(r.texture().unwrap().front, tex.front);
    let outer: Vec<VertexId> = r.outer().vertices().collect();
    let hole: Vec<VertexId> = r.holes().next().unwrap().vertices().collect();

    m.face_mut(f).unwrap().reverse().unwrap();
    let r = m.face(f).unwrap();
    assert_eq!(r.normal(), [0.0, 0.0, -1.0]);
    assert_eq!(
        (r.front_material(), r.back_material()),
        (Some(blue), Some(red))
    );
    let rev = |mut v: Vec<VertexId>| {
        v.reverse();
        v
    };
    assert!(cyclic_eq(
        &r.outer().vertices().collect::<Vec<_>>(),
        &rev(outer)
    ));
    assert!(cyclic_eq(
        &r.holes().next().unwrap().vertices().collect::<Vec<_>>(),
        &rev(hole)
    ));
    assert_eq!(r.texture().unwrap().flags, [0, 1]);
    m.face_mut(f).unwrap().reverse().unwrap();
    let t = m.face(f).unwrap().texture().unwrap().clone();
    assert!(close(&t.front, &tex.front) && close(&t.back, &tex.back));
    assert_eq!(t.flags, tex.flags);
    m.face_mut(f).unwrap().set_texture(None).unwrap();
    assert!(m.face(f).unwrap().texture().is_none());
}

fn close(a: &[f64; 9], b: &[f64; 9]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-12)
}

/// A position whose two halves differ and are not their own mirror images.
fn skewed() -> FaceTexture {
    let mut tex = FaceTexture::identity();
    tex.front = [2.0, 0.0, 0.0, 0.0, 3.0, 0.0, 1.0, 1.0, 1.0];
    tex.back = [1.0, 0.5, 0.0, 0.0, 2.0, 0.0, 3.0, 0.0, 1.0];
    tex
}

fn uvs(
    m: &Model,
    f: FaceId,
    side: Side,
    material: skpwright::MaterialId,
    at: &[[f64; 3]],
) -> Vec<[f64; 2]> {
    let map = m.uv_map(f, side, material).unwrap();
    at.iter().map(|&p| map.apply(p)).collect()
}

fn same_uvs(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9)
}

fn opposite(side: Side) -> Side {
    match side {
        Side::Front => Side::Back,
        Side::Back => Side::Front,
    }
}

#[test]
fn a_position_with_no_paint_stays_on_its_physical_side_when_reversed() {
    let mut m = Model::new();
    let at = [
        [0.0; 3],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let f = m.add_face(Entities::Root, &at, &[]).unwrap();
    let brick = m
        .add_textured_material("Brick", PNG.to_vec(), [10.0, 5.0])
        .unwrap();
    m.face_mut(f).unwrap().set_texture(Some(skewed())).unwrap();

    let mut painted = m.clone();
    painted
        .face_mut(f)
        .unwrap()
        .set_front_material(Some(brick))
        .unwrap();
    let want = uvs(&painted, f, Side::Front, brick, &at);

    m.face_mut(f).unwrap().reverse().unwrap();
    m.face_mut(f)
        .unwrap()
        .set_back_material(Some(brick))
        .unwrap();
    let got = uvs(&m, f, Side::Back, brick, &at);
    assert!(same_uvs(&got, &want), "{got:?} {want:?}");
}

/// Each side looks the same from where it is seen after `reverse`.
#[test]
fn a_reversed_face_keeps_the_look_of_each_physical_side() {
    let shapes = [
        [
            [0.0; 3],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ],
        [
            [0.0; 3],
            [10.0, 0.0, 0.0],
            [10.0, 6.0, 8.0],
            [0.0, 6.0, 8.0],
        ],
    ];
    let paints: [&[Side]; 3] = [&[Side::Front], &[Side::Back], &[Side::Front, Side::Back]];
    for at in shapes {
        for sides in paints {
            for positioned in [false, true] {
                let what = format!("{at:?} {sides:?} positioned: {positioned}");
                let mut m = Model::new();
                let f = m.add_face(Entities::Root, &at, &[]).unwrap();
                if positioned {
                    m.face_mut(f).unwrap().set_texture(Some(skewed())).unwrap();
                }
                let mut painted = Vec::new();
                for &side in sides {
                    let name = match side {
                        Side::Front => "A",
                        Side::Back => "B",
                    };
                    let x = m
                        .add_textured_material(name, PNG.to_vec(), [10.0, 5.0])
                        .unwrap();
                    let mut face = m.face_mut(f).unwrap();
                    match side {
                        Side::Front => face.set_front_material(Some(x)).unwrap(),
                        Side::Back => face.set_back_material(Some(x)).unwrap(),
                    }
                    painted.push((side, name, x));
                }
                let want: Vec<_> = painted
                    .iter()
                    .map(|&(side, _, x)| uvs(&m, f, side, x, &at))
                    .collect();
                let normal = m.face(f).unwrap().normal();
                let outer: Vec<VertexId> = m.face(f).unwrap().outer().vertices().collect();

                m.face_mut(f).unwrap().reverse().unwrap();
                for (&(side, _, x), want) in painted.iter().zip(&want) {
                    let got = uvs(&m, f, opposite(side), x, &at);
                    assert!(same_uvs(&got, want), "{what}: {got:?} {want:?}");
                }
                for release in BOTH {
                    let back = reread(&m, release);
                    let g = back.faces(Entities::Root).next().unwrap();
                    for (&(side, name, _), want) in painted.iter().zip(&want) {
                        let r = back.face(g).unwrap();
                        let x = match opposite(side) {
                            Side::Front => r.front_material(),
                            Side::Back => r.back_material(),
                        }
                        .unwrap();
                        assert_eq!(back.material(x).unwrap().name(), name, "{what}");
                        let got = uvs(&back, g, opposite(side), x, &at);
                        assert!(same_uvs(&got, want), "{what} {release}: {got:?}");
                    }
                }

                // twice restores the face
                m.face_mut(f).unwrap().reverse().unwrap();
                let r = m.face(f).unwrap();
                assert_eq!(r.normal(), normal, "{what}");
                assert!(cyclic_eq(&r.outer().vertices().collect::<Vec<_>>(), &outer));
                for (&(side, _, x), want) in painted.iter().zip(&want) {
                    let on = match side {
                        Side::Front => r.front_material(),
                        Side::Back => r.back_material(),
                    };
                    assert_eq!(on, Some(x), "{what}");
                    let got = uvs(&m, f, side, x, &at);
                    assert!(same_uvs(&got, want), "{what} twice: {got:?}");
                }
                if positioned {
                    let t = r.texture().unwrap();
                    let was = skewed();
                    assert!(close(&t.front, &was.front), "{what}: {:?}", t.front);
                    assert!(close(&t.back, &was.back), "{what}: {:?}", t.back);
                    assert_eq!(t.flags, was.flags);
                }
            }
        }
    }
}

// points

#[test]
fn set_point_moves_a_vertex_and_keeps_the_normals() {
    let mut m = Model::new();
    let f = m
        .add_face(
            Entities::Root,
            &[[0.0; 3], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]],
            &[],
        )
        .unwrap();
    let v: Vec<VertexId> = m.face(f).unwrap().outer().vertices().collect();
    for taken in [[0.0; 3], [-0.0; 3]] {
        let err = m.set_point(v[2], taken).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
    }
    m.set_point(v[2], [10.0, 10.0, 0.0]).unwrap();
    m.set_point(v[2], [10.0, 0.0, 10.0]).unwrap();
    assert_eq!(m.point(v[2]), Some([10.0, 0.0, 10.0]));
    assert_eq!(m.face(f).unwrap().normal(), [0.0, 0.0, 1.0]);
    m.recompute_normal(f).unwrap();
    assert_eq!(m.face(f).unwrap().normal(), [0.0, -1.0, 0.0]);
}

/// Seeded values across magnitudes, then the ones named by the design.
fn lengths(count: usize) -> Vec<f64> {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut out: Vec<f64> = (0..count)
        .map(|i| {
            let unit = (next() >> 11) as f64 / (1u64 << 53) as f64;
            (unit - 0.5) * [2.0, 200.0, 20_000.0][i % 3]
        })
        .collect();
    out.extend([0.1, 1.0 / 3.0, 1e-7, 123456.789]);
    out
}

#[test]
fn vertices_are_written_with_the_bits_given_in_both_containers() {
    let values = lengths(10_000);
    let half = values.len() / 2;
    let points: Vec<[f64; 3]> = values
        .chunks(3)
        .enumerate()
        .map(|(i, c)| {
            [
                c[0],
                *c.get(1).unwrap_or(&values[half]),
                *c.get(2).unwrap_or(&(i as f64)),
            ]
        })
        .collect();
    let mut m = Model::new();
    for pair in points.windows(2) {
        m.add_edge(Entities::Root, pair[0], pair[1]).unwrap();
    }
    let bits = |m: &Model| -> Vec<[u64; 3]> {
        let mut out: Vec<[u64; 3]> = m
            .vertices(Entities::Root)
            .map(|v| m.point(v).unwrap().map(f64::to_bits))
            .collect();
        out.sort_unstable();
        out
    };
    let mut want: Vec<[u64; 3]> = points.iter().map(|p| p.map(f64::to_bits)).collect();
    want.sort_unstable();
    want.dedup();
    assert_eq!(bits(&m), want);
    for release in BOTH {
        assert_eq!(bits(&reread(&m, release)), want, "{release}");
    }
}

#[test]
fn the_edge_of_acceptance_step_9_keeps_its_bits() {
    let mut m = Model::new();
    let (a, b) = ([0.0; 3], [0.1, 1.0 / 3.0, 1e-7]);
    m.add_edge(Entities::Root, a, b).unwrap();
    for release in BOTH {
        let back = reread(&m, release);
        let e = back.edges(Entities::Root).next().unwrap();
        let ends = back
            .edge(e)
            .unwrap()
            .ends()
            .map(|v| back.point(v).unwrap().map(f64::to_bits));
        for want in [a, b] {
            assert!(ends.contains(&want.map(f64::to_bits)), "{release}");
        }
    }
}

// curves

fn quarter() -> (Vec<[f64; 3]>, CurveArc) {
    let points = (0..=6)
        .map(|i| {
            let a = std::f64::consts::FRAC_PI_2 * f64::from(i) / 6.0;
            [10.0 * a.cos(), 10.0 * a.sin(), 0.0]
        })
        .collect();
    let mut arc = CurveArc::default();
    arc.center = [0.0; 3];
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [10.0, 0.0, 0.0];
    arc.y_axis = [0.0, 10.0, 0.0];
    arc.radius = 10.0;
    arc.start_rad = 0.0;
    arc.end_rad = std::f64::consts::FRAC_PI_2;
    (points, arc)
}

/// The edges of a chain, added from last to first, every other one
/// turned around.
fn chain(m: &mut Model, points: &[[f64; 3]]) -> Vec<EdgeId> {
    let mut edges = Vec::new();
    for (i, pair) in points.windows(2).enumerate().rev() {
        let (a, b) = if i % 2 == 0 {
            (pair[0], pair[1])
        } else {
            (pair[1], pair[0])
        };
        edges.push(m.add_edge(Entities::Root, a, b).unwrap());
    }
    edges.swap(0, 3);
    edges
}

#[test]
fn a_curve_takes_its_edges_in_any_order_and_direction() {
    for with_arc in [false, true] {
        let (points, arc) = quarter();
        let mut m = Model::new();
        let edges = chain(&mut m, &points);
        let arc = with_arc.then_some(arc);
        let c = m.add_curve(Entities::Root, &edges, arc.clone()).unwrap();
        assert_eq!(m.curves(Entities::Root).collect::<Vec<_>>(), [c]);
        assert_eq!(m.curve(c).unwrap().arc(), arc);
        let mut members = m.curve(c).unwrap().edges();
        let mut want = edges.clone();
        members.sort();
        want.sort();
        assert_eq!(members, want);
        for &e in &edges {
            assert_eq!(m.edge(e).unwrap().curve(), Some(c));
        }
        assert_eq!(counts(&m, Entities::Root), (7, 6, 0));
        for release in BOTH {
            let back = reread(&m, release);
            let c = back.curves(Entities::Root).next().unwrap();
            assert_eq!(back.curve(c).unwrap().edges().len(), 6, "{release}");
            assert_eq!(back.curve(c).unwrap().arc().is_some(), with_arc);
        }
    }
}

#[test]
fn add_curve_refuses_what_is_not_one_chain() {
    let mut m = Model::new();
    let at = |x: f64, y: f64| [x, y, 0.0];
    let edge = |m: &mut Model, a, b| m.add_edge(Entities::Root, a, b).unwrap();
    let a = edge(&mut m, at(0.0, 0.0), at(1.0, 0.0));
    let b = edge(&mut m, at(1.0, 0.0), at(2.0, 0.0));
    let far = edge(&mut m, at(5.0, 0.0), at(6.0, 0.0));
    let spur = edge(&mut m, at(1.0, 0.0), at(1.0, 1.0));
    for bad in [vec![], vec![a, far], vec![a, b, spur], vec![a, a]] {
        let err = m.add_curve(Entities::Root, &bad, None).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{bad:?}");
    }
    assert_eq!(m.curves(Entities::Root).count(), 0);
    m.add_curve(Entities::Root, &[a, b], None).unwrap();
    let err = m.add_curve(Entities::Root, &[b, spur], None).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput, "an edge in a curve");
}

#[test]
fn an_arc_that_starts_at_neither_end_of_its_chain_is_refused() {
    let (points, mut arc) = quarter();
    let mut m = Model::new();
    let edges = chain(&mut m, &points);
    arc.start_rad = 0.3;
    let err = m.add_curve(Entities::Root, &edges, Some(arc)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(m.curves(Entities::Root).count(), 0);
}

/// The stream writer takes an arc's radius from `x_axis` and the archive
/// writer from `radius`, so the two have to agree.
#[test]
fn an_arc_whose_radius_is_not_the_length_of_its_x_axis_is_refused() {
    let (points, arc) = quarter();
    let mut m = Model::new();
    let edges = chain(&mut m, &points);
    for radius in [10.001, 9.999, 10.0 * (1.0 + 1e-8)] {
        let mut bad = arc.clone();
        bad.radius = radius;
        let err = m.add_curve(Entities::Root, &edges, Some(bad)).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{radius}");
    }
    assert_eq!(m.curves(Entities::Root).count(), 0);
    assert!(edges.iter().all(|&e| m.edge(e).unwrap().curve().is_none()));
    let mut close = arc;
    close.radius = 10.0 * (1.0 + 1e-11);
    m.add_curve(Entities::Root, &edges, Some(close)).unwrap();
}

#[test]
fn an_arc_that_is_not_circular_is_refused() {
    let (points, arc) = quarter();
    let mut m = Model::new();
    let edges = chain(&mut m, &points);
    let (sin, cos) = 1e-4f64.sin_cos();
    let mut long_normal = arc.clone();
    long_normal.normal = [0.0, 0.0, 1.001];
    let mut x_off_normal = arc.clone();
    x_off_normal.normal = [sin, 0.0, cos];
    let mut y_off_normal = arc.clone();
    y_off_normal.normal = [0.0, sin, cos];
    let mut sheared = arc.clone();
    sheared.y_axis = [10.0 * sin, 10.0 * cos, 0.0];
    let mut elliptical = arc.clone();
    elliptical.y_axis = [0.0, 10.001, 0.0];
    for (what, bad) in [
        ("normal not of unit length", long_normal),
        ("x axis not square to the normal", x_off_normal),
        ("y axis not square to the normal", y_off_normal),
        ("axes not square to each other", sheared),
        ("y axis not the radius long", elliptical),
    ] {
        let err = m.add_curve(Entities::Root, &edges, Some(bad)).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{what}");
    }
    assert_eq!(m.curves(Entities::Root).count(), 0);
    let mut close = arc;
    close.normal = [0.0, 0.0, 1.0 + 1e-11];
    close.y_axis = [0.0, 10.0 * (1.0 + 1e-11), 0.0];
    m.add_curve(Entities::Root, &edges, Some(close)).unwrap();
}

/// A curve as its arc and its edges' point pairs, each pair and the list
/// in one fixed order.
type Shape = (Option<CurveArc>, Vec<[[u64; 3]; 2]>);

fn pairs_of(m: &Model, edges: &[EdgeId]) -> Vec<[[u64; 3]; 2]> {
    let mut out: Vec<_> = edges
        .iter()
        .map(|&e| {
            let mut ends = m
                .edge(e)
                .unwrap()
                .ends()
                .map(|v| m.point(v).unwrap().map(f64::to_bits));
            ends.sort_unstable();
            ends
        })
        .collect();
    out.sort_unstable();
    out
}

fn shapes(m: &Model) -> Vec<Shape> {
    let mut out: Vec<Shape> = containers(m)
        .into_iter()
        .flat_map(|c| m.curves(c))
        .map(|c| {
            let r = m.curve(c).unwrap();
            (r.arc(), pairs_of(m, &r.edges()))
        })
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// The order of the raw records is checked by the raw specs; here, that
/// each curve of a file, rebuilt from shuffled and reversed edges, reads
/// back as the file's own does.
#[test]
fn the_curves_of_committed_files_rebuild_through_add_curve() {
    let mut arcs = 0;
    let mut plain = 0;
    for rel in [
        "2017/arc.skp",
        "2017/circle.skp",
        "2017/curve.skp",
        "2017/cylinder.skp",
    ] {
        let source = read(rel);
        for c in containers(&source) {
            for curve in source.curves(c) {
                let r = source.curve(curve).unwrap();
                let arc = r.arc();
                arcs += usize::from(arc.is_some());
                plain += usize::from(arc.is_none());
                let mut segments: Vec<[[f64; 3]; 2]> = r
                    .edges()
                    .into_iter()
                    .map(|e| {
                        source
                            .edge(e)
                            .unwrap()
                            .ends()
                            .map(|v| source.point(v).unwrap())
                    })
                    .collect();
                // a seeded order and seeded directions
                let mut state = 0x1234_5678u64 + segments.len() as u64;
                for i in (1..segments.len()).rev() {
                    state = state
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1);
                    segments.swap(i, (state >> 33) as usize % (i + 1));
                    if state >> 63 == 1 {
                        segments[i].swap(0, 1);
                    }
                }
                let mut m = Model::new();
                let edges: Vec<EdgeId> = segments
                    .iter()
                    .map(|s| m.add_edge(Entities::Root, s[0], s[1]).unwrap())
                    .collect();
                m.add_curve(Entities::Root, &edges, arc)
                    .unwrap_or_else(|e| panic!("{rel}: {e}"));
                let want = shapes(&m);
                for release in BOTH {
                    let got = shapes(&reread(&m, release));
                    assert_eq!(got.len(), 1, "{rel} {release}");
                    assert_eq!(got[0].1, want[0].1, "{rel} {release}");
                    assert_eq!(got[0].0.is_some(), want[0].0.is_some(), "{rel} {release}");
                }
            }
        }
    }
    assert!(arcs > 0 && plain > 0, "{arcs} {plain}");
}

// radial dimensions

#[test]
fn a_radial_dimension_needs_an_edge_of_an_arc_in_its_container() {
    let (points, arc) = quarter();
    let mut m = Model::new();
    let edges = chain(&mut m, &points);
    m.add_curve(Entities::Root, &edges, Some(arc)).unwrap();
    let loose = m
        .add_edge(Entities::Root, [0.0; 3], [0.0, 0.0, 1.0])
        .unwrap();
    let a = m
        .add_edge(Entities::Root, [20.0, 0.0, 0.0], [21.0, 0.0, 0.0])
        .unwrap();
    m.add_curve(Entities::Root, &[a], None).unwrap();
    let d = m.add_definition("d", DefinitionKind::Component).unwrap();

    let data = RadialDimensionData::default();
    assert_eq!(data.arrow, 3);
    for (within, edge) in [
        (Entities::Root, loose),
        (Entities::Root, a),
        (Entities::Definition(d), edges[0]),
    ] {
        let err = m
            .add_radial_dimension(within, edge, data.clone())
            .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
    }
    let r = m
        .add_radial_dimension(Entities::Root, edges[0], data)
        .unwrap();
    assert_eq!(m.radial_dimension(r).unwrap().edge(), Some(edges[0]));
    let err = m
        .radial_dimension_mut(r)
        .unwrap()
        .set_edge(loose)
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    m.radial_dimension_mut(r)
        .unwrap()
        .set_edge(edges[1])
        .unwrap();
    m.radial_dimension_mut(r)
        .unwrap()
        .set_diameter(true)
        .unwrap();
    m.radial_dimension_mut(r)
        .unwrap()
        .set_leader([0.5, 3.0])
        .unwrap();
    m.radial_dimension_mut(r)
        .unwrap()
        .set_text_override("r")
        .unwrap();
    m.radial_dimension_mut(r)
        .unwrap()
        .set_aligned(true)
        .unwrap();
    m.radial_dimension_mut(r).unwrap().set_arrow(2).unwrap();
    m.radial_dimension_mut(r).unwrap().set_font(None).unwrap();
    let got = m.radial_dimension(r).unwrap();
    assert_eq!(got.edge(), Some(edges[1]));
    assert_eq!((got.diameter(), got.leader()), (true, [0.5, 3.0]));
    assert_eq!(
        (got.text_override(), got.aligned(), got.arrow()),
        ("r", true, 2)
    );
    for release in BOTH {
        let back = reread(&m, release);
        let r = back.radial_dimensions(Entities::Root).next().unwrap();
        let got = back.radial_dimension(r).unwrap();
        assert!(got.edge().is_some() && got.diameter(), "{release}");
        assert_eq!(got.text_override(), "r", "{release}");
    }
}

// anchors on entities

#[test]
fn anchors_name_an_entity_through_a_path_of_placements() {
    let mut m = Model::new();
    add_cube(&mut m, Entities::Root, 10.0);
    let (group, instance) = m
        .add_group(
            Entities::Root,
            "g",
            Transform::translation([50.0, 0.0, 0.0]),
        )
        .unwrap();
    add_cube(&mut m, Entities::Definition(group), 10.0);
    let own = m.vertices(Entities::Root).next().unwrap();
    let inner = m.vertices(Entities::Definition(group)).next().unwrap();
    let edge = m.edges(Entities::Definition(group)).next().unwrap();
    let face = m.faces(Entities::Definition(group)).next().unwrap();
    let path = vec![instance];
    let vertex = |v, path: &[skpwright::InstanceId]| Anchor::Vertex {
        entity: EntityId::Vertex(v),
        path: path.to_vec(),
    };
    for bad in [
        vertex(inner, &[]),
        vertex(own, &path),
        vertex(inner, &[instance, instance]),
    ] {
        let err = m
            .add_text(Entities::Root, "x", bad, TextData::default())
            .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NoSuchEntity);
    }
    let midpoint = Anchor::EdgeMidpoint {
        entity: EntityId::Edge(edge),
        path: path.clone(),
    };
    let d = m
        .add_dimension(
            Entities::Root,
            vertex(own, &[]),
            midpoint.clone(),
            DimensionData::default(),
        )
        .unwrap();
    assert_eq!(m.dimension(d).unwrap().start(), vertex(own, &[]));
    assert_eq!(m.dimension(d).unwrap().end(), midpoint);
    let x = m
        .add_text(
            Entities::Root,
            "x",
            vertex(inner, &path),
            TextData::default(),
        )
        .unwrap();
    assert_eq!(m.text(x).unwrap().anchor(), vertex(inner, &path));
    for release in BOTH {
        let back = reread(&m, release);
        let x = back.texts(Entities::Root).next().unwrap();
        let Anchor::Vertex { entity, path } = back.text(x).unwrap().anchor() else {
            panic!("{release}: {:?}", back.text(x).unwrap().anchor());
        };
        assert!(matches!(entity, EntityId::Vertex(_)));
        assert_eq!(path.len(), 1, "{release}");
        let d = back.dimensions(Entities::Root).next().unwrap();
        assert!(matches!(
            back.dimension(d).unwrap().end(),
            Anchor::EdgeMidpoint { .. }
        ));
    }
    let others = [
        Anchor::OnEdge {
            entity: EntityId::Edge(edge),
            path: path.clone(),
            parameter: 0.25,
        },
        Anchor::OnFace {
            entity: EntityId::Face(face),
            path: path.clone(),
            point: [1.0, 2.0, 3.0],
        },
        Anchor::EdgesMeet {
            first: EntityId::Edge(edge),
            first_path: path.clone(),
            second: EntityId::Edge(edge),
            second_path: path.clone(),
            point: [1.0, 2.0, 3.0],
        },
        Anchor::ArcCenter {
            entity: EntityId::Edge(edge),
            path: path.clone(),
        },
    ];
    for anchor in others {
        m.text_mut(x).unwrap().set_anchor(anchor.clone()).unwrap();
        assert_eq!(m.text(x).unwrap().anchor(), anchor);
    }
}

#[test]
fn an_other_anchor_of_a_file_is_stored_back_as_it_was() {
    // vacuous where every anchor of the committed files resolves
    for rel in [
        "2017/house-plus.skp",
        "2017/feature-pack.skp",
        "2027/h-dim-attached.skp",
        "2027/h-text-attached.skp",
    ] {
        let original = read(rel);
        let mut m = original.clone();
        for c in containers(&original) {
            for x in original.texts(c) {
                let anchor = original.text(x).unwrap().anchor();
                if let Anchor::Other(other) = &anchor {
                    let _: &skpwright::OtherAnchor = other;
                    m.text_mut(x).unwrap().set_anchor(anchor).unwrap();
                }
            }
        }
        let release = original.release().unwrap();
        assert!(
            original.to_bytes(&options(release)).unwrap().bytes
                == m.to_bytes(&options(release)).unwrap().bytes,
            "{rel}"
        );
    }
}

// texture positions

#[test]
fn fit_puts_the_points_at_their_coordinates() {
    let ring = [
        [0.0, 0.0, 0.0],
        [40.0, 0.0, 0.0],
        [40.0, 30.0, 0.0],
        [0.0, 30.0, 0.0],
    ];
    let size = [10.0, 5.0];
    let normal = [0.0, 0.0, 1.0];
    // a move, a scale, a rotation and a shear: an affine map
    let uv = |p: [f64; 3]| {
        [
            0.02 * p[0] + 0.01 * p[1] + 0.5,
            -0.03 * p[0] + 0.04 * p[1] - 0.25,
        ]
    };
    for n in [3, 4] {
        let pairs: Vec<_> = ring[..n].iter().map(|&p| (p, uv(p))).collect();
        let matrix = FaceTexture::fit(normal, &pairs, size).unwrap();
        let mut m = Model::new();
        let f = m.add_face(Entities::Root, &ring, &[]).unwrap();
        let brick = m
            .add_textured_material("Brick", PNG.to_vec(), size)
            .unwrap();
        m.face_mut(f)
            .unwrap()
            .set_front_material(Some(brick))
            .unwrap();
        let mut tex = FaceTexture::identity();
        tex.front = matrix;
        tex.flags = [1, 0];
        m.face_mut(f).unwrap().set_texture(Some(tex)).unwrap();
        let map = m.uv_map(f, Side::Front, brick).unwrap();
        for p in ring {
            let (got, want) = (map.apply(p), uv(p));
            assert!(
                (got[0] - want[0]).abs() < 1e-9 && (got[1] - want[1]).abs() < 1e-9,
                "{n} pairs: {got:?} {want:?}"
            );
        }
    }
    let pair = |p: [f64; 3]| (p, uv(p));
    assert!(FaceTexture::fit(normal, &[], size).is_none());
    assert!(FaceTexture::fit(normal, &[pair(ring[0]), pair(ring[1])], size).is_none());
    let line = [pair([0.0; 3]), pair([1.0, 0.0, 0.0]), pair([2.0, 0.0, 0.0])];
    assert!(FaceTexture::fit(normal, &line, size).is_none());
}

#[test]
fn the_cube_of_the_acceptance_steps_reads_the_same_in_both_containers() {
    let mut m = Model::new();
    let (group, instance) = m
        .add_group(Entities::Root, "Box", Transform::IDENTITY)
        .unwrap();
    let faces = add_cube(&mut m, Entities::Definition(group), S);
    let walls = m.add_layer("Walls").unwrap();
    m.instance_mut(instance).unwrap().set_layer(walls).unwrap();
    let brick = m
        .add_textured_material("Brick", PNG.to_vec(), [10.0, 10.0])
        .unwrap();
    m.face_mut(faces[1])
        .unwrap()
        .set_front_material(Some(brick))
        .unwrap();
    let mut seen = Vec::new();
    for release in BOTH {
        let back = reread(&m, release);
        let i = back.instances(Entities::Root).next().unwrap();
        let r = back.instance(i).unwrap();
        assert_eq!(r.name(), "Box");
        assert_eq!(back.layer(r.layer()).unwrap().name(), "Walls");
        let inside = Entities::Definition(r.definition().unwrap());
        assert_eq!(counts(&back, inside), (8, 12, 6), "{release}");
        let (top, mat) = back
            .faces(inside)
            .find_map(|f| back.face(f).unwrap().front_material().map(|x| (f, x)))
            .unwrap();
        assert_eq!(back.material(mat).unwrap().name(), "Brick");
        let map = back.uv_map(top, Side::Front, mat).unwrap();
        let mut uv: Vec<[u64; 2]> = outer_points(&back, top)
            .into_iter()
            .map(|p| map.apply(p).map(|x| (x * 1e9).round() as i64 as u64))
            .collect();
        uv.sort_unstable();
        seen.push(uv);
        assert_eq!(back.effective_material(top, &[i]).unwrap(), None);
    }
    assert_eq!(seen[0], seen[1]);
}

// setters given what the getters return

#[test]
fn setting_every_mesh_value_read_changes_no_byte() {
    for rel in [
        "2017/feature-pack.skp",
        "2017/soft-smooth-edges.skp",
        "2017/pin-four.skp",
        "2017/cylinder.skp",
        "2027/n-base.skp",
        "third-party/theater-2026.skp",
    ] {
        let original = read(rel);
        let mut m = original.clone();
        for c in containers(&original) {
            for v in original.vertices(c) {
                m.set_point(v, original.point(v).unwrap()).unwrap();
            }
            for e in original.edges(c) {
                let r = original.edge(e).unwrap();
                m.edge_mut(e).unwrap().set_soft(r.soft()).unwrap();
                m.edge_mut(e).unwrap().set_smooth(r.smooth()).unwrap();
                m.edge_mut(e).unwrap().set_hidden(r.hidden()).unwrap();
                m.edge_mut(e)
                    .unwrap()
                    .set_casts_shadows(r.casts_shadows())
                    .unwrap();
                m.edge_mut(e)
                    .unwrap()
                    .set_receives_shadows(r.receives_shadows())
                    .unwrap();
                m.edge_mut(e).unwrap().set_layer(r.layer()).unwrap();
                m.edge_mut(e).unwrap().set_material(r.material()).unwrap();
            }
            for f in original.faces(c) {
                let r = original.face(f).unwrap();
                m.face_mut(f)
                    .unwrap()
                    .set_front_material(r.front_material())
                    .unwrap();
                m.face_mut(f)
                    .unwrap()
                    .set_back_material(r.back_material())
                    .unwrap();
                m.face_mut(f).unwrap().set_hidden(r.hidden()).unwrap();
                m.face_mut(f)
                    .unwrap()
                    .set_casts_shadows(r.casts_shadows())
                    .unwrap();
                m.face_mut(f)
                    .unwrap()
                    .set_receives_shadows(r.receives_shadows())
                    .unwrap();
                m.face_mut(f).unwrap().set_layer(r.layer()).unwrap();
                m.face_mut(f)
                    .unwrap()
                    .set_texture(r.texture().cloned())
                    .unwrap();
            }
        }
        let release = original.release().unwrap();
        assert!(
            original.to_bytes(&options(release)).unwrap().bytes
                == m.to_bytes(&options(release)).unwrap().bytes,
            "{rel}"
        );
    }
}

// ids, and dictionaries of a face

#[test]
fn every_new_mesh_entity_has_an_id_of_its_own() {
    let (points, arc) = quarter();
    let mut m = Model::new();
    add_cube(&mut m, Entities::Root, 100.0);
    let edges = chain(
        &mut m,
        &points
            .iter()
            .map(|p| [p[0], p[1], 500.0])
            .collect::<Vec<_>>(),
    );
    let mut arc = arc;
    arc.center = [0.0, 0.0, 500.0];
    m.add_curve(Entities::Root, &edges, Some(arc)).unwrap();
    let mut ids = Vec::new();
    for c in containers(&m) {
        ids.extend(m.vertices(c).map(|x| m.vertex(x).unwrap().persistent_id()));
        ids.extend(m.edges(c).map(|x| m.edge(x).unwrap().persistent_id()));
        ids.extend(m.faces(c).map(|x| m.face(x).unwrap().persistent_id()));
        ids.extend(m.curves(c).map(|x| m.curve(x).unwrap().persistent_id()));
    }
    assert!(ids.iter().all(|&i| i != 0));
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
}

#[test]
fn a_geo_location_stays_when_a_face_takes_dictionaries() {
    let mut m = Model::new();
    let faces = add_cube(&mut m, Entities::Root, 10.0);
    let mut geo = GeoLocation::default();
    geo.latitude = 41.5;
    geo.longitude = -100.25;
    geo.uses_georeferencing = true;
    m.set_geo_location(Some(geo.clone())).unwrap();
    let mut d = Dictionary::new("mine");
    d.entries.push(("k".into(), Value::Int(1)));
    m.set_attributes(OwnerId::Face(faces[0]), vec![d]).unwrap();
    assert_eq!(m.geo_location(), Some(geo.clone()));
    for release in BOTH {
        let back = reread(&m, release);
        assert_eq!(back.geo_location(), Some(geo.clone()), "{release}");
        assert!(back.faces(Entities::Root).any(|f| back
            .attributes(OwnerId::Face(f))
            .iter()
            .any(|d| d.name == "mine")));
    }
}
