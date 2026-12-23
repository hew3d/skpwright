//! Where an arc's members start: the parameter of a point on an arc, and
//! the checks that read it. Written from the definition, apart from the
//! library's own.

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

/// The parameter of `point` on the arc of `center` and axes `x` and `y`,
/// all in one unit. Axes square and equal in length within 1e-9 relative
/// give the angle of the point's projections; others are solved for the
/// `a` and `b` of `point - center = a x + b y`.
pub fn parameter(center: [f64; 3], x: [f64; 3], y: [f64; 3], point: [f64; 3]) -> f64 {
    let d: [f64; 3] = std::array::from_fn(|k| point[k] - center[k]);
    let (xx, xy, yy) = (dot(x, x), dot(x, y), dot(y, y));
    let (lx, ly) = (xx.sqrt(), yy.sqrt());
    let (p, q) = (dot(d, x), dot(d, y));
    let circular = (lx - ly).abs() <= 1e-9 * lx.max(ly) && xy.abs() <= 1e-9 * lx * ly;
    let det = xx * yy - xy * xy;
    if circular || det == 0.0 {
        return q.atan2(p);
    }
    ((xx * q - xy * p) / det).atan2((yy * p - xy * q) / det)
}

/// The angle between two parameters, the shorter way round.
fn apart(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(TAU);
    d.min(TAU - d)
}

/// What is wrong with the members of an arc, their end vertices in file
/// order: they are to run as one chain from the free end whose parameter
/// is nearest `start_rad`, or, closed, from the vertex nearest it toward
/// increasing parameter. `None` when nothing is.
pub fn fault(
    ends: &[[u32; 2]],
    point: impl Fn(u32) -> [f64; 3],
    center: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    start_rad: f64,
) -> Option<String> {
    let Some(first) = ends.first() else {
        return Some("no member".into());
    };
    if !ends.windows(2).all(|w| w[0][1] == w[1][0]) {
        return Some(format!("not one chain in file order: {ends:?}"));
    }
    let mut uses = BTreeMap::new();
    for &v in ends.iter().flatten() {
        *uses.entry(v).or_insert(0) += 1;
    }
    let closed = uses.values().all(|&n| n == 2);
    let at = |v: u32| parameter(center, x, y, point(v));
    let off = |v: u32| apart(at(v), start_rad);
    let nearest = uses
        .iter()
        .filter(|x| closed || *x.1 == 1)
        .map(|x| off(*x.0))
        .fold(f64::MAX, f64::min);
    let from = first[0];
    if !(closed || uses[&from] == 1) || off(from) > nearest + 1e-9 {
        return Some(format!(
            "starts {} rad from the arc's start, a chain end is {nearest} rad from it",
            off(from)
        ));
    }
    if closed && ends.len() > 2 && (at(first[1]) - at(from)).rem_euclid(TAU) >= PI {
        return Some("runs against the parameter".into());
    }
    None
}
