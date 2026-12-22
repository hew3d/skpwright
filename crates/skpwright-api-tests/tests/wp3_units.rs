//! Units and the value types of the stable tier: the conversion
//! constants, `Color`, `Transform` and the structs that replace the raw
//! ones, in inches and handles. The exact-bits behavior of lengths set
//! through the API is in `wp6_add.rs` and `wp7_geometry.rs`.

#![allow(clippy::field_reassign_with_default)]

use skpwright::{
    Axes, Camera, Color, CurveArc, DimensionDefaults, TextDefaults, Transform, INCHES_PER_METER,
    METERS_PER_INCH,
};

#[test]
fn the_conversion_constants() {
    assert_eq!(METERS_PER_INCH.to_bits(), 0.0254f64.to_bits());
    assert!((INCHES_PER_METER - 39.37007874015748).abs() < 1e-12);
    assert!((METERS_PER_INCH * INCHES_PER_METER - 1.0).abs() < 1e-15);
    let _: f64 = METERS_PER_INCH;
    let _: f64 = INCHES_PER_METER;
}

#[test]
fn color_is_four_public_bytes_and_hashable() {
    let c = Color::new(1, 2, 3, 4);
    assert_eq!((c.r, c.g, c.b, c.a), (1, 2, 3, 4));
    let d = c;
    assert_eq!(c, d);
    assert_ne!(c, Color::new(1, 2, 3, 5));
    let set: std::collections::HashSet<Color> = [c, d].into_iter().collect();
    assert_eq!(set.len(), 1);
}

/// The 3x3 block in row-major order, the translation, the weight.
fn transform(block: [f64; 9], translation: [f64; 3]) -> Transform {
    let mut t = Transform::IDENTITY;
    t.0[..9].copy_from_slice(&block);
    t.0[9..12].copy_from_slice(&translation);
    t
}

#[test]
fn identity_and_translation() {
    assert_eq!(
        Transform::IDENTITY.0,
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
    );
    let t = Transform::translation([10.0, 20.0, 30.0]);
    assert_eq!(
        t.0,
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 10.0, 20.0, 30.0, 1.0]
    );
    assert_eq!(t.apply([1.0, 2.0, 3.0]), [11.0, 22.0, 33.0]);
    assert_eq!(Transform::IDENTITY.apply([1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
}

/// A quarter turn about +Z, column-vector convention: the first row of
/// the block is (0, -1, 0).
const QUARTER: [f64; 9] = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

#[test]
fn apply_multiplies_the_block_then_adds_the_translation() {
    let t = transform(QUARTER, [5.0, 0.0, 0.0]);
    assert_eq!(t.apply([1.0, 0.0, 0.0]), [5.0, 1.0, 0.0]);
    assert_eq!(t.apply([0.0, 1.0, 0.0]), [4.0, 0.0, 0.0]);
}

#[test]
fn the_matrix_form_and_back() {
    let t = transform(QUARTER, [5.0, 6.0, 7.0]);
    let m = t.to_matrix();
    assert_eq!(
        m,
        [
            [0.0, -1.0, 0.0, 5.0],
            [1.0, 0.0, 0.0, 6.0],
            [0.0, 0.0, 1.0, 7.0],
            [0.0, 0.0, 0.0, 1.0],
        ]
    );
    let back = Transform::from_matrix(m);
    assert_eq!(back.0, t.0);
    assert_eq!(back.0[12], 1.0);
}

#[test]
fn the_weight_does_not_enter_the_matrix() {
    let mut t = transform(QUARTER, [5.0, 6.0, 7.0]);
    let plain = (t.to_matrix(), t.apply([1.0, 2.0, 3.0]));
    t.0[12] = 4.0;
    assert_eq!((t.to_matrix(), t.apply([1.0, 2.0, 3.0])), plain);
}

#[test]
fn then_applies_self_first_and_outer_second() {
    let turn = transform(QUARTER, [0.0; 3]);
    let shift = Transform::translation([10.0, 0.0, 0.0]);
    let p = [1.0, 0.0, 0.0];
    assert_eq!(turn.then(&shift).apply(p), [10.0, 1.0, 0.0]);
    assert_eq!(shift.then(&turn).apply(p), [0.0, 11.0, 0.0]);
    assert_eq!(turn.then(&shift).apply(p), shift.apply(turn.apply(p)));
    assert_eq!(turn.then(&Transform::IDENTITY).apply(p), turn.apply(p));
}

#[test]
fn a_camera_holds_inches_under_names_without_a_unit_suffix() {
    let mut c = Camera::default();
    c.eye = [100.0, 100.0, 100.0];
    c.target = [0.0; 3];
    c.up = [0.0, 0.0, 1.0];
    c.perspective = true;
    c.fov_deg = 35.0;
    c.parallel_height = 12.0;
    c.two_point_perspective = false;
    c.description = String::from("front");
    c.aspect_ratio = 0.0;
    c.scale_2d = 1.0;
    c.offset_2d = [0.0; 2];
    c.image_width = 0.0;
    assert_eq!(c.clone(), c);
}

#[test]
fn a_curve_arc_holds_inches() {
    let mut a = CurveArc::default();
    a.center = [1.0, 2.0, 3.0];
    a.normal = [0.0, 0.0, 1.0];
    a.x_axis = [5.0, 0.0, 0.0];
    a.y_axis = [0.0, 5.0, 0.0];
    a.radius = 5.0;
    a.start_rad = 0.0;
    a.end_rad = std::f64::consts::PI;
    assert_eq!(a.clone(), a);
}

#[test]
fn axes_hold_an_origin_in_inches() {
    let mut a = Axes::default();
    a.origin = [1.0, 2.0, 3.0];
    a.x = [1.0, 0.0, 0.0];
    a.y = [0.0, 1.0, 0.0];
    a.z = [0.0, 0.0, 1.0];
    assert_eq!(a.clone(), a);
}

#[test]
fn the_defaults_structs_hold_font_handles_and_colors() {
    let mut t = TextDefaults::default();
    t.font = None;
    t.screen_font = None;
    t.arrow = 3;
    t.leader_text_color = Color::new(1, 2, 3, 255);
    t.screen_text_color = Color::new(4, 5, 6, 255);
    t.leader = 1;
    let mut d = DimensionDefaults::default();
    d.font = None;
    d.aligned = true;
    d.arrow = 3;
    d.text_position = 1;
    d.color = Color::new(7, 8, 9, 255);
    d.highlight_non_associated = true;
    d.radius_prefix = true;
    d.hide_foreshortened = false;
    d.hide_small = false;
    assert_eq!(t.clone(), t);
    assert_eq!(d.clone(), d);
}
