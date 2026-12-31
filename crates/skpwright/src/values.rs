//! The value types of the public model: plain data in inches and handles,
//! where the raw structs hold meters and list positions.

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

use crate::raw_types::Arc;
use crate::twin::Length;
use crate::FontId;

/// Meters in an inch: a length in inches times this is in meters.
pub const METERS_PER_INCH: f64 = 0.0254;

/// Inches in a meter: a length in meters times this is in inches.
pub const INCHES_PER_METER: f64 = crate::INCH;

/// A color: red, green, blue and alpha, 255 opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Alpha: 255 is opaque.
    pub a: u8,
}

impl Color {
    /// The color of these four components.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color { r, g, b, a }
    }
}

/// The color a new document gives its texts and dimensions.
const TEXT_GREY: Color = Color::new(0x3F, 0x3F, 0x3F, 0xFF);

/// The bytes of a GUID given as 32 hex digits, as the number SketchUp
/// prints: the first three groups byte-swapped.
fn printed_bytes(guid: &str) -> Option<u128> {
    if guid.len() != 32 || !guid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let stored = u128::from_str_radix(guid, 16).ok()?.to_be_bytes();
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = stored;
    Some(u128::from_be_bytes([
        d, c, b, a, f, e, h, g, i, j, k, l, m, n, o, p,
    ]))
}

/// The dashed form of a GUID, which SketchUp shows for a model and for a
/// definition: `8-4-4-4-12` lowercase hex digits, the first three groups
/// byte-swapped. `guid` is 32 hex digits in either case, as the `guid`
/// getters give it; `None` for any other text.
pub fn dashed_guid(guid: &str) -> Option<String> {
    let n = printed_bytes(guid)?;
    Some(format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        n >> 96,
        (n >> 80) & 0xffff,
        (n >> 64) & 0xffff,
        (n >> 48) & 0xffff,
        n & 0xffff_ffff_ffff,
    ))
}

/// The short form of a GUID, which SketchUp shows for a group and for a
/// component instance: the number of the dashed form in base 64, 22 digits
/// of `0-9 A-Z a-z _ $`. `guid` is 32 hex digits in either case, as the
/// `guid` getters give it; `None` for any other text.
pub fn short_guid(guid: &str) -> Option<String> {
    const DIGITS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
    let mut rest = printed_bytes(guid)?;
    let mut digits = [0u8; 22];
    for digit in digits.iter_mut().rev() {
        let [low, ..] = rest.to_le_bytes();
        *digit = DIGITS.get(usize::from(low & 63)).copied()?;
        rest >>= 6;
    }
    Some(digits.iter().copied().map(char::from).collect())
}

/// An affine transform of points in inches, as a file stores it: a 3x3
/// block in row-major order that multiplies a column vector, the
/// translation in inches, and a weight.
///
/// The weight, the thirteenth number, is 1 in an ordinary file. It is kept
/// as stored and takes no part in any calculation here: a transform with
/// another weight moves points as one with the weight 1 does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform(pub [f64; 13]);

impl Transform {
    /// The transform that leaves every point where it is.
    pub const IDENTITY: Transform = Transform([
        1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    /// The transform that moves every point by `by`, inches.
    pub fn translation(by: [f64; 3]) -> Transform {
        let mut t = Transform::IDENTITY;
        t.0[9..12].copy_from_slice(&by);
        t
    }

    /// The transform of a 4x4 matrix given as its rows, for column
    /// vectors: the translation, in inches, is the last column. The last
    /// row is not read, and the weight is 1.
    pub fn from_matrix(rows: [[f64; 4]; 4]) -> Transform {
        let [x, y, z, _] = rows;
        Transform([
            x[0], x[1], x[2], y[0], y[1], y[2], z[0], z[1], z[2], x[3], y[3], z[3], 1.0,
        ])
    }

    /// The rows of the 4x4 matrix for column vectors, the translation in
    /// inches in the last column. The last row is 0, 0, 0, 1 whatever the
    /// weight.
    pub fn to_matrix(&self) -> [[f64; 4]; 4] {
        let t = &self.0;
        [
            [t[0], t[1], t[2], t[9]],
            [t[3], t[4], t[5], t[10]],
            [t[6], t[7], t[8], t[11]],
            [0.0, 0.0, 0.0, 1.0],
        ]
    }

    /// The transform that applies this one first and `outer` second, with
    /// the weight 1: the place in a model of something placed by `self`
    /// inside what `outer` places.
    // bound: every index is below 4, the size of the matrices.
    #[allow(clippy::indexing_slicing)]
    pub fn then(&self, outer: &Transform) -> Transform {
        let (a, b) = (outer.to_matrix(), self.to_matrix());
        Transform::from_matrix(std::array::from_fn(|r| {
            std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum())
        }))
    }

    /// Where the transform puts `point`, inches.
    // bound: `r` is below 3, so every index is below the 13 values.
    #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
    pub fn apply(&self, point: [f64; 3]) -> [f64; 3] {
        let t = &self.0;
        std::array::from_fn(|r| {
            t[3 * r] * point[0] + t[3 * r + 1] * point[1] + t[3 * r + 2] * point[2] + t[9 + r]
        })
    }
}

/// A camera, in inches.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Camera {
    /// Where the camera stands.
    pub eye: [f64; 3],
    /// The point it looks at.
    pub target: [f64; 3],
    /// Unit up vector.
    pub up: [f64; 3],
    /// A perspective view (else a parallel projection).
    pub perspective: bool,
    /// Vertical field of view in degrees (perspective cameras).
    pub fov_deg: f64,
    /// View height in inches (parallel-projection cameras).
    pub parallel_height: f64,
    /// A two-point perspective view.
    pub two_point_perspective: bool,
    /// The description stored with the camera.
    pub description: String,
    /// The width-to-height ratio the view is held to, as Match Photo sets
    /// it to its image's; 0 when the view follows the window.
    pub aspect_ratio: f64,
    /// The 2D zoom of a two-point perspective view: 1 when unzoomed.
    pub scale_2d: f64,
    /// The 2D pan of a two-point perspective view, as fractions of the
    /// view: 0, 0 when unpanned.
    pub offset_2d: [f64; 2],
    /// The width of the view in inches that a camera set to an image width
    /// holds; 0 while unset.
    pub image_width: f64,
}

impl Camera {
    /// The public form of a raw camera.
    pub(crate) fn of(c: &crate::settings::Camera) -> Camera {
        Camera {
            eye: c.eye_in(),
            target: c.target_in(),
            up: c.up,
            perspective: c.perspective,
            fov_deg: c.fov_deg,
            parallel_height: c.parallel_height_in(),
            two_point_perspective: c.two_point_perspective,
            description: c.description.clone(),
            aspect_ratio: c.aspect_ratio,
            scale_2d: c.scale_2d,
            offset_2d: c.offset_2d,
            image_width: c.image_width,
        }
    }

    /// The raw form, over the camera it replaces: that one's undecoded
    /// numbers stay, and so does each length given with the bits the
    /// getter returned.
    pub(crate) fn to_raw(
        &self,
        prior: Option<&crate::settings::Camera>,
    ) -> crate::settings::Camera {
        let was = prior.map(Camera::of);
        let mut c = prior.cloned().unwrap_or_default();
        if was.as_ref().is_none_or(|w| !w.eye.same_bits(&self.eye)) {
            c.set_eye_in(self.eye);
        }
        if was
            .as_ref()
            .is_none_or(|w| !w.target.same_bits(&self.target))
        {
            c.set_target_in(self.target);
        }
        if was
            .as_ref()
            .is_none_or(|w| !w.parallel_height.same_bits(&self.parallel_height))
        {
            c.set_parallel_height_in(self.parallel_height);
        }
        c.up = self.up;
        c.perspective = self.perspective;
        c.fov_deg = self.fov_deg;
        c.two_point_perspective = self.two_point_perspective;
        c.description.clone_from(&self.description);
        c.aspect_ratio = self.aspect_ratio;
        c.scale_2d = self.scale_2d;
        c.offset_2d = self.offset_2d;
        c.image_width = self.image_width;
        c
    }
}

impl Default for Camera {
    /// The view a model that sets none is written with: a perspective view
    /// of the origin.
    fn default() -> Camera {
        Camera::of(&Default::default())
    }
}

/// An arc's geometry, in inches and radians.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CurveArc {
    /// The center.
    pub center: [f64; 3],
    /// The unit normal of the arc's plane.
    pub normal: [f64; 3],
    /// The x axis of the arc's plane, as long as the radius.
    pub x_axis: [f64; 3],
    /// The y axis of the arc's plane, as long as the radius: the normal
    /// crossed with the x axis.
    pub y_axis: [f64; 3],
    /// The radius.
    pub radius: f64,
    /// The angle of the start from the x axis, in radians.
    pub start_rad: f64,
    /// The angle of the end from the x axis, in radians.
    pub end_rad: f64,
}

impl CurveArc {
    /// The public form of a raw arc.
    pub(crate) fn of(a: &Arc) -> CurveArc {
        CurveArc {
            center: a.center_in(),
            normal: a.normal,
            x_axis: a.x_axis_in(),
            y_axis: a.y_axis_in(),
            radius: a.radius_in(),
            start_rad: a.start_rad,
            end_rad: a.end_rad,
        }
    }
}

impl Default for CurveArc {
    /// Every length and angle zero, about +Z.
    fn default() -> CurveArc {
        CurveArc::of(&Default::default())
    }
}

/// Drawing axes: an origin in inches and three unit directions.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Axes {
    /// The origin.
    pub origin: [f64; 3],
    /// The red axis.
    pub x: [f64; 3],
    /// The green axis.
    pub y: [f64; 3],
    /// The blue axis.
    pub z: [f64; 3],
}

impl Axes {
    /// The public form of raw axes.
    pub(crate) fn of(a: &crate::settings::Axes) -> Axes {
        Axes {
            origin: a.origin_in(),
            x: a.x,
            y: a.y,
            z: a.z,
        }
    }
}

impl Default for Axes {
    /// The axes of a new document.
    fn default() -> Axes {
        Axes::of(&Default::default())
    }
}

/// Defaults for new texts.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TextDefaults {
    /// The font of leader text; `None` for the document's first font.
    pub font: Option<FontId>,
    /// The font of screen text; `None` for the document's first font.
    pub screen_font: Option<FontId>,
    /// 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    pub arrow: u32,
    /// The color of leader text.
    pub leader_text_color: Color,
    /// The color of screen text.
    pub screen_text_color: Color,
    /// The leader of new texts: 1 view based, 2 pushpin.
    pub leader: u32,
}

impl Default for TextDefaults {
    /// Those of a new document.
    fn default() -> TextDefaults {
        TextDefaults {
            font: None,
            screen_font: None,
            arrow: 3,
            leader_text_color: TEXT_GREY,
            screen_text_color: TEXT_GREY,
            leader: 2,
        }
    }
}

/// Defaults for new dimensions.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DimensionDefaults {
    /// The font; `None` for the document's first font.
    pub font: Option<FontId>,
    /// Text aligned to the dimension line (else to the screen).
    pub aligned: bool,
    /// 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    pub arrow: u32,
    /// 0 above, 1 centered, 3 outside the dimension line.
    pub text_position: u32,
    /// The color of the text.
    pub color: Color,
    /// Mark the text of a dimension that is not anchored to vertices.
    pub highlight_non_associated: bool,
    /// Show the prefix of a radius or a diameter.
    pub radius_prefix: bool,
    /// Hide a dimension seen foreshortened.
    pub hide_foreshortened: bool,
    /// Hide a dimension too small to read.
    pub hide_small: bool,
}

impl Default for DimensionDefaults {
    /// Those of a new document.
    fn default() -> DimensionDefaults {
        DimensionDefaults {
            font: None,
            aligned: false,
            arrow: 1,
            text_position: 3,
            color: TEXT_GREY,
            highlight_non_associated: false,
            radius_prefix: true,
            hide_foreshortened: false,
            hide_small: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 14% of inch values are lost by a trip through meters.
    fn values() -> impl Iterator<Item = f64> {
        (1..2000).map(|k| f64::from(k) * 0.1)
    }

    #[test]
    fn the_inch_structs_hold_the_bits_the_raw_ones_were_given() {
        let mut lost = 0;
        for v in values() {
            let p = [v, -v, v + 0.7];
            let mut c = crate::settings::Camera::default();
            c.set_eye_in(p);
            c.set_target_in(p.map(|x| x + 1.0));
            c.set_parallel_height_in(v);
            let got = Camera::of(&c);
            assert_eq!(got.eye, p);
            assert_eq!(got.target, p.map(|x| x + 1.0));
            assert_eq!(got.parallel_height, v);

            let mut a = Arc::default();
            a.set_center_in(p);
            a.set_x_axis_in([v, 0.0, 0.0]);
            a.set_y_axis_in([0.0, v, 0.0]);
            a.set_radius_in(v);
            let got = CurveArc::of(&a);
            assert_eq!((got.center, got.radius), (p, v));
            assert_eq!((got.x_axis[0], got.y_axis[1]), (v, v));

            let mut x = crate::settings::Axes::default();
            x.set_origin_in(p);
            assert_eq!(Axes::of(&x).origin, p);
            x.twin = Default::default();
            lost += usize::from(Axes::of(&x).origin != p);
        }
        assert!(lost > 0, "the values do not exercise the twin");
    }

    #[test]
    fn the_last_row_of_a_matrix_is_not_read() {
        let mut m = Transform::translation([1.0, 2.0, 3.0]).to_matrix();
        m[3] = [9.0; 4];
        assert_eq!(
            Transform::from_matrix(m),
            Transform::translation([1.0, 2.0, 3.0])
        );
    }

    #[test]
    fn an_anchor_never_takes_an_edge_parameter_for_a_length() {
        use crate::{settings::Anchor, INCH};
        let mut a = Anchor {
            kind: 5,
            ..Default::default()
        };
        a.set_point_in([0.25, 0.1, 0.7]);
        assert_eq!(a.point_in(), [0.25, 0.1, 0.7]);
        a.kind = 1;
        assert!((a.point_in()[0] - 0.25 * INCH).abs() < 1e-12);
        a.set_point_in([0.3, 0.1, 0.7]);
        assert_eq!(a.point_in(), [0.3, 0.1, 0.7]);
        a.kind = 5;
        assert_eq!(a.point_in(), [0.3 / INCH, 0.1, 0.7]);
    }

    #[test]
    fn a_leader_offset_is_a_length_for_a_pushpin_only() {
        use crate::{Leader, Text, INCH};
        let mut t = Text {
            leader: Leader::ViewBased,
            ..Default::default()
        };
        t.set_leader_offset_in([0.1, 0.2, 0.3]);
        assert_eq!(t.leader_offset, [0.1, 0.2, 0.3]);
        assert_eq!(t.leader_offset_in(), [0.1, 0.2, 0.3]);
        t.leader = Leader::Pushpin;
        t.set_leader_offset_in([0.1, 0.2, 0.3]);
        assert_eq!(t.leader_offset[0], 0.1 / INCH);
        assert_eq!(t.leader_offset_in(), [0.1, 0.2, 0.3]);
        t.leader = Leader::ViewBased;
        assert_eq!(t.leader_offset_in(), t.leader_offset);
    }
}
