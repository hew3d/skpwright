//! A camera whose unit up vector is slightly off a right angle to its
//! line of sight. Real saves hold such cameras (up · direction of 4e-4
//! and 7e-4), and a model written back must hold the same up vector: the
//! writers turn it square to the line of sight.

use skpwright::unstable::raw::{Camera, RawModel as Model};
use skpwright::unstable::ArchiveTarget;
use skpwright::Release;

/// Looking along (0.8, 0, -0.6) with the up vector leaning 7.2e-4 rad
/// into the view direction.
fn up() -> [f64; 3] {
    let (s, c) = 7.2e-4_f64.sin_cos();
    [0.6 * c + 0.8 * s, 0.0, 0.8 * c - 0.6 * s]
}

fn built() -> Model {
    Model {
        camera: Some(Camera {
            eye_m: [0.0, 0.0, 0.0],
            target_m: [0.8, 0.0, -0.6],
            up: up(),
            perspective: true,
            fov_deg: 35.0,
            parallel_height_m: 1.0,
            two_point_perspective: false,
            description: String::new(),
            undecoded: [1.0, 1000.0],
            aspect_ratio: 0.0,
            scale_2d: 1.0,
            offset_2d: [0.0; 2],
            image_width: 0.0,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn check(out: &[u8]) {
    let got = Model::parse(out).unwrap().camera.unwrap().up;
    let want = up();
    assert!(
        (0..3).all(|i| (got[i] - want[i]).abs() < 1e-9),
        "up {got:?}, wrote {want:?}"
    );
}

#[test]
fn the_archive_writer_keeps_the_up_vector() {
    check(&built().to_archive(ArchiveTarget::ByContent).unwrap().0);
}

#[test]
fn the_stream_writer_keeps_the_up_vector() {
    check(
        &built()
            .to_bytes(&skpwright::WriteOptions::new().release(Release::R2017))
            .unwrap()
            .bytes,
    );
}
