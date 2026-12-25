//! `Model::uv_map_sized`: the map of `uv_map` at a texture size the caller
//! gives.

use skpwright::{Entities, FaceId, MaterialId, Model, Side};

fn theater() -> Model {
    Model::read(format!(
        "{}/../../corpus/third-party/theater-2017.skp",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn faces(m: &Model) -> Vec<FaceId> {
    std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .flat_map(|within| m.faces(within))
        .collect()
}

/// The vertices of every loop of a face.
fn points(m: &Model, face: FaceId) -> Vec<[f64; 3]> {
    let f = m.face(face).unwrap();
    let outer = f.outer().points().collect::<Vec<_>>();
    f.holes()
        .flat_map(|h| h.points().collect::<Vec<_>>())
        .chain(outer)
        .collect()
}

fn size_of(m: &Model, material: MaterialId) -> Option<[f64; 2]> {
    let size = m.material(material)?.texture()?.size();
    (size[0] > 0.0 && size[1] > 0.0).then_some(size)
}

/// Each face side whose own material is textured, with that material.
fn textured_sides(m: &Model) -> Vec<(FaceId, Side, MaterialId)> {
    let mut out = Vec::new();
    for face in faces(m) {
        let f = m.face(face).unwrap();
        for (side, material) in [
            (Side::Front, f.front_material()),
            (Side::Back, f.back_material()),
        ] {
            if let Some(material) = material.filter(|&x| size_of(m, x).is_some()) {
                out.push((face, side, material));
            }
        }
    }
    out
}

#[test]
fn the_size_of_the_material_gives_the_map_of_uv_map() {
    let m = theater();
    let sides = textured_sides(&m);
    assert!(!sides.is_empty());
    for (face, side, material) in sides {
        let size = size_of(&m, material).unwrap();
        let own = m.uv_map(face, side, material);
        let sized = m.uv_map_sized(face, side, size);
        assert_eq!(own.is_some(), sized.is_some(), "{face:?} {side:?}");
        let (Some(own), Some(sized)) = (own, sized) else {
            continue;
        };
        for p in points(&m, face) {
            assert_eq!(own.apply(p), sized.apply(p), "{face:?} {side:?} {p:?}");
        }
    }
}

#[test]
fn double_the_size_halves_every_uv() {
    let m = theater();
    let mut compared = 0;
    for (face, side, material) in textured_sides(&m) {
        let [w, h] = size_of(&m, material).unwrap();
        let Some(one) = m.uv_map_sized(face, side, [w, h]) else {
            continue;
        };
        let two = m.uv_map_sized(face, side, [2.0 * w, 2.0 * h]).unwrap();
        for p in points(&m, face) {
            let (a, b) = (one.apply(p), two.apply(p));
            for k in 0..2 {
                let want = a[k] / 2.0;
                assert!(
                    (b[k] - want).abs() <= 1e-9 * want.abs().max(1.0),
                    "{face:?} {side:?} {p:?}: {b:?} for {a:?}"
                );
            }
            compared += 1;
        }
    }
    assert!(compared > 0);
}

#[test]
fn a_face_without_its_own_material_takes_the_size_given() {
    let m = theater();
    let (_, _, material) = textured_sides(&m)[0];
    let size = size_of(&m, material).unwrap();
    let face = faces(&m)
        .into_iter()
        .find(|&f| {
            m.face(f).unwrap().front_material().is_none()
                && m.uv_map(f, Side::Front, material).is_some()
        })
        .expect("a face with no front material");
    let own = m.uv_map(face, Side::Front, material).unwrap();
    let sized = m.uv_map_sized(face, Side::Front, size).unwrap();
    for p in points(&m, face) {
        assert_eq!(own.apply(p), sized.apply(p));
    }
}

#[test]
fn a_size_that_is_not_finite_and_above_zero_gives_none() {
    let m = theater();
    let (face, side, _) = textured_sides(&m)[0];
    assert!(m.uv_map_sized(face, side, [1.0, 1.0]).is_some());
    for bad in [0.0, -0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for size in [[bad, 1.0], [1.0, bad], [bad, bad]] {
            assert!(m.uv_map_sized(face, side, size).is_none(), "{size:?}");
        }
    }
}

#[test]
fn a_removed_face_gives_none() {
    let mut m = theater();
    let (face, side, _) = textured_sides(&m)[0];
    m.remove_face(face).unwrap();
    assert!(m.uv_map_sized(face, side, [1.0, 1.0]).is_none());
}
