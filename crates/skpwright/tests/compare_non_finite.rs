//! The comparison of two models takes two non-finite values with the same
//! bits as equal, and no other pair that holds one.
#![cfg(feature = "unstable")]
#![allow(clippy::field_reassign_with_default)]

mod common;

use std::sync::atomic::Ordering::Relaxed;

use skpwright::unstable::raw::{Material, RawModel};
use skpwright::{
    Anchor, Camera, DimensionData, Entities, GuideData, Model, Release, TextData, WriteEnv,
    WriteOptions,
};

const L: f64 = 39.37;
const ROOT: Entities = Entities::Root;
const RELEASES: [Release; 2] = [Release::R2017, Release::LATEST];
const NAN_POINT: [f64; 3] = [f64::NAN, 0.0, 0.0];

fn square() -> Model {
    let mut m = Model::new();
    let q = [[0.0, 0.0, 0.0], [L, 0.0, 0.0], [L, L, 0.0], [0.0, L, 0.0]];
    m.add_face(ROOT, &q, &[]).unwrap();
    m
}

fn png() -> Vec<u8> {
    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0u32, |mut c, &b| {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
            }
            c
        })
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend(data);
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    // A zlib stream of one stored block: the filter byte and one red pixel.
    let data = [0x78, 0x01, 0x01, 4, 0, 0xfb, 0xff, 0, 255, 0, 0, 3, 1, 1, 0];
    chunk(&mut out, b"IDAT", &data);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// The file of `m`, read twice.
fn twice(m: &Model, release: Release) -> (RawModel, RawModel) {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    let bytes = m.to_bytes(&options).unwrap().bytes;
    (
        RawModel::parse(&bytes).unwrap(),
        RawModel::parse(&bytes).unwrap(),
    )
}

/// As `compare --saved`: every part of the two is compared.
fn compare(x: &RawModel, y: &RawModel, what: &str) {
    common::SAME_GUID_ALLOWED.store(true, Relaxed);
    common::compare_models(x, y, what, true, [Vec::new(), Vec::new()]);
}

#[track_caller]
fn matches_itself(m: &Model, what: &str) {
    for release in RELEASES {
        let (x, y) = twice(m, release);
        compare(&x, &y, &format!("{what} at {release:?}"));
    }
}

fn dimension(start: [f64; 3]) -> Model {
    let mut m = square();
    m.add_dimension(
        ROOT,
        Anchor::Point(start),
        Anchor::Point([L, 0.0, 0.0]),
        DimensionData::default(),
    )
    .unwrap();
    m
}

#[test]
fn a_finite_model_matches_itself() {
    matches_itself(&dimension([0.0; 3]), "finite");
}

#[test]
fn a_nan_dimension_point_matches_itself() {
    matches_itself(&dimension(NAN_POINT), "dimension");
}

#[test]
fn a_nan_text_point_matches_itself() {
    let mut m = square();
    m.add_text(ROOT, "Probe", Anchor::Point(NAN_POINT), TextData::default())
        .unwrap();
    matches_itself(&m, "text");
}

#[test]
fn a_nan_guide_point_matches_itself() {
    let mut m = square();
    m.add_guide(ROOT, NAN_POINT, [1.0, 0.0, 0.0], GuideData::default())
        .unwrap();
    matches_itself(&m, "guide");
}

#[test]
fn an_infinite_camera_eye_matches_itself() {
    let mut m = square();
    let mut camera = Camera::default();
    camera.eye = [f64::INFINITY, -100.0, 100.0];
    camera.up = [0.0, 0.0, 1.0];
    m.set_camera(Some(camera)).unwrap();
    matches_itself(&m, "camera");
}

#[test]
fn a_nan_applied_size_matches_itself() {
    let mut m = square();
    let material = m
        .add_textured_material("Checker", png(), [10.0, 10.0])
        .unwrap();
    let face = m.faces(ROOT).next().unwrap();
    m.face_mut(face)
        .unwrap()
        .set_front_material(Some(material))
        .unwrap();
    let mut raw = m.into_raw();
    for material in &mut raw.materials {
        if let Material::Textured {
            applied_size_in, ..
        } = material
        {
            *applied_size_in = Some((f64::NAN, f64::NAN));
        }
    }
    matches_itself(&Model::from_raw(raw), "applied size");
}

#[test]
fn a_non_finite_value_does_not_match_another_value() {
    for release in RELEASES {
        let (x, y) = twice(&dimension(NAN_POINT), release);
        for other in [0.0, f64::INFINITY] {
            let mut y = y.clone();
            y.dimensions[0].start.point_m[0] = other;
            for (a, b) in [(&x, &y), (&y, &x)] {
                let differs = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    compare(a, b, "NaN and another")
                }));
                assert!(differs.is_err(), "{release:?}: NaN equals {other}");
            }
        }
    }
}
