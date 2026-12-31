//! The inches a caller gave for a length the raw structs hold in meters.
//!
//! Meters cannot tell every pair of neighboring inch values apart, so a
//! writer that converts them back can miss the caller's value by the last
//! bits. A twin beside the meters keeps the inches. It counts only while
//! the meters still have the bits it was set with: an edit of the meters
//! alone makes it stale, and the writers then convert the meters. The
//! readers set the twins of a camera, the axes origin, a pushpin leader's
//! offset, a definition's point, a guide, a guide point, an anchor, a
//! dimension's offset, an arc's center, axes and radius, a polyline's
//! points, a font's height, the fog's distances and a snap's position to
//! the stored inches.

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

/// A length, or three of them, compared by bits.
pub trait Length: Copy {
    /// Whether the two have the same bits.
    fn same_bits(&self, other: &Self) -> bool;
    /// Every number of it through `f`.
    fn convert(self, f: impl Fn(f64) -> f64) -> Self;
}

impl Length for f64 {
    fn same_bits(&self, other: &f64) -> bool {
        self.to_bits() == other.to_bits()
    }
    fn convert(self, f: impl Fn(f64) -> f64) -> f64 {
        f(self)
    }
}

impl Length for [f64; 2] {
    fn same_bits(&self, other: &[f64; 2]) -> bool {
        self.map(f64::to_bits) == other.map(f64::to_bits)
    }
    fn convert(self, f: impl Fn(f64) -> f64) -> [f64; 2] {
        self.map(f)
    }
}

impl Length for [f64; 3] {
    fn same_bits(&self, other: &[f64; 3]) -> bool {
        self.map(f64::to_bits) == other.map(f64::to_bits)
    }
    fn convert(self, f: impl Fn(f64) -> f64) -> [f64; 3] {
        self.map(f)
    }
}

/// The inches given or read for a field in meters, with the meters stored
/// for them; empty by default. Two twins always compare equal: the meters
/// beside them are what a struct's equality is about.
#[derive(Debug, Clone, Copy)]
pub struct Twin<T> {
    /// (inches, meters).
    held: Option<(T, T)>,
}

impl<T> Default for Twin<T> {
    fn default() -> Twin<T> {
        Twin { held: None }
    }
}

impl<T> PartialEq for Twin<T> {
    fn eq(&self, _: &Twin<T>) -> bool {
        true
    }
}

impl<T: Length> Twin<T> {
    /// The twin of `inches`, stored in meters as `meters`.
    pub(crate) fn new(inches: T, meters: T) -> Twin<T> {
        Twin {
            held: Some((inches, meters)),
        }
    }

    /// The inches and the meters they were stored as.
    pub(crate) fn held(&self) -> Option<(T, T)> {
        self.held
    }

    /// The inches, when `meters` are still those they were stored with.
    pub(crate) fn current(&self, meters: &T) -> Option<T> {
        self.held
            .filter(|(_, m)| m.same_bits(meters))
            .map(|(inches, _)| inches)
    }

    /// The inches of the field that holds `meters`: the twin's while it is
    /// current, else each number through `convert`.
    pub(crate) fn inches_of(&self, meters: T, convert: impl Fn(f64) -> f64) -> T {
        self.current(&meters)
            .unwrap_or_else(|| meters.convert(convert))
    }
}

/// The twins of a list of points, current point by point. A list of
/// another length than the one they were set with has none.
#[derive(Debug, Clone, Default)]
pub struct PointTwins(Vec<Twin<[f64; 3]>>);

impl PartialEq for PointTwins {
    /// As for [`Twin`].
    fn eq(&self, _: &PointTwins) -> bool {
        true
    }
}

impl PointTwins {
    /// The twins of `inches`, stored in meters as `meters`.
    pub(crate) fn new(inches: &[[f64; 3]], meters: &[[f64; 3]]) -> PointTwins {
        PointTwins(
            inches
                .iter()
                .zip(meters)
                .map(|(i, m)| Twin::new(*i, *m))
                .collect(),
        )
    }

    /// The pairs of inches and meters.
    pub(crate) fn held(&self) -> Vec<Option<([f64; 3], [f64; 3])>> {
        self.0.iter().map(Twin::held).collect()
    }

    /// The twins of pairs that [`held`](Self::held) gave.
    pub(crate) fn from_held(held: Vec<Option<([f64; 3], [f64; 3])>>) -> PointTwins {
        PointTwins(held.into_iter().map(|held| Twin { held }).collect())
    }

    /// The inches of the list that holds `meters`.
    pub(crate) fn inches_of(
        &self,
        meters: &[[f64; 3]],
        convert: impl Fn(f64) -> f64,
    ) -> Vec<[f64; 3]> {
        let twins = (self.0.len() == meters.len()).then_some(&self.0);
        meters
            .iter()
            .enumerate()
            .map(|(i, m)| match twins.and_then(|t| t.get(i)) {
                Some(t) => t.inches_of(*m, &convert),
                None => m.map(&convert),
            })
            .collect()
    }
}

/// The twins of a [`Camera`](crate::settings::Camera).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CameraTwins {
    pub(crate) eye: Twin<[f64; 3]>,
    pub(crate) target: Twin<[f64; 3]>,
    pub(crate) parallel_height: Twin<f64>,
    pub(crate) direction: Direction,
}

impl CameraTwins {
    /// The twins of a camera read from a file, each as (inches, meters).
    pub(crate) fn read(
        eye: ([f64; 3], [f64; 3]),
        target: ([f64; 3], [f64; 3]),
        parallel_height: (f64, f64),
    ) -> CameraTwins {
        CameraTwins {
            eye: Twin::new(eye.0, eye.1),
            target: Twin::new(target.0, target.1),
            parallel_height: Twin::new(parallel_height.0, parallel_height.1),
            direction: Direction::default(),
        }
    }
}

/// The view direction a file of release 3 holds in place of the target,
/// with the eye and target read from it. Like a [`Twin`] it counts while
/// both keep their bits, and always compares equal.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Direction {
    /// (direction, eye, target).
    held: Option<([f64; 3], [f64; 3], [f64; 3])>,
}

impl PartialEq for Direction {
    fn eq(&self, _: &Direction) -> bool {
        true
    }
}

impl Direction {
    pub(crate) fn new(direction: [f64; 3], eye_m: [f64; 3], target_m: [f64; 3]) -> Direction {
        Direction {
            held: Some((direction, eye_m, target_m)),
        }
    }

    /// The direction, and the eye and target read with it.
    pub(crate) fn held(&self) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
        self.held
    }

    /// The direction, when `eye_m` and `target_m` are those read with it.
    pub(crate) fn current(&self, eye_m: &[f64; 3], target_m: &[f64; 3]) -> Option<[f64; 3]> {
        self.held
            .filter(|(_, e, t)| e.same_bits(eye_m) && t.same_bits(target_m))
            .map(|(direction, _, _)| direction)
    }
}

/// The twins of the fog's distances in the display settings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FogTwins {
    pub(crate) start: Twin<f64>,
    pub(crate) end: Twin<f64>,
}

/// The twins of an [`Arc`](crate::raw_types::Arc).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArcTwins {
    pub(crate) center: Twin<[f64; 3]>,
    pub(crate) x_axis: Twin<[f64; 3]>,
    pub(crate) y_axis: Twin<[f64; 3]>,
    pub(crate) radius: Twin<f64>,
    /// The start and end angle as stored, beside those the arc holds: a
    /// full circle stored with equal angles is read with its end a turn on,
    /// and equal angles can still differ in the sign of a zero.
    pub(crate) angles: Twin<[f64; 2]>,
}

impl ArcTwins {
    /// The twins of an arc read from a file, each as (inches, meters), the
    /// angles as (stored, held).
    pub(crate) fn read(
        center: ([f64; 3], [f64; 3]),
        x_axis: ([f64; 3], [f64; 3]),
        y_axis: ([f64; 3], [f64; 3]),
        radius: (f64, f64),
        angles: ([f64; 2], [f64; 2]),
    ) -> ArcTwins {
        ArcTwins {
            center: Twin::new(center.0, center.1),
            x_axis: Twin::new(x_axis.0, x_axis.1),
            y_axis: Twin::new(y_axis.0, y_axis.1),
            radius: Twin::new(radius.0, radius.1),
            angles: Twin::new(angles.0, angles.1),
        }
    }
}

/// The twins of a [`GuidePoint`](crate::raw_types::GuidePoint).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GuidePointTwins {
    pub(crate) point: Twin<[f64; 3]>,
    pub(crate) anchor: Twin<[f64; 3]>,
}

impl GuidePointTwins {
    /// The twins of a guide point read from a file, each as (inches,
    /// meters).
    pub(crate) fn read(
        point: ([f64; 3], [f64; 3]),
        anchor: ([f64; 3], [f64; 3]),
    ) -> GuidePointTwins {
        GuidePointTwins {
            point: Twin::new(point.0, point.1),
            anchor: Twin::new(anchor.0, anchor.1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_twin_counts_while_its_meters_keep_their_bits() {
        let t = Twin::new([1.0, 2.0, 3.0], [10.0, 20.0, 30.0]);
        let miss = |_| -1.0;
        assert_eq!(t.inches_of([10.0, 20.0, 30.0], miss), [1.0, 2.0, 3.0]);
        assert_eq!(t.inches_of([10.0, 20.5, 30.0], miss), [-1.0; 3]);
        assert_eq!(Twin::default().inches_of(10.0, miss), -1.0);
        // The sign of a zero is a bit.
        assert_eq!(Twin::new(5.0, 0.0).inches_of(-0.0, miss), -1.0);
    }

    #[test]
    fn a_list_is_current_point_by_point_at_its_own_length() {
        let (a, b) = ([[1.0; 3], [2.0; 3]], [[10.0; 3], [20.0; 3]]);
        let t = PointTwins::new(&a, &b);
        let miss = |_| -1.0;
        assert_eq!(t.inches_of(&b, miss), a);
        assert_eq!(t.inches_of(&[b[0], [21.0; 3]], miss), [a[0], [-1.0; 3]]);
        assert_eq!(t.inches_of(&b[..1], miss), [[-1.0; 3]]);
    }
}
