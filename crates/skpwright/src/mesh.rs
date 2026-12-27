//! Concrete mesh materialization (Phase 3.1): turn a walked run's object
//! pool into vertices (meters), faces as ordered vertex rings (outer +
//! holes), and edges with their flags — everything a mesh importer consumes.
//!
//! Winding: each loop's ring is recovered by chaining its edge-uses through
//! shared endpoints, then oriented against the face plane's normal: the
//! outer ring's Newell normal agrees with it and a hole's opposes it (the
//! plane is decoded data; the ring order is derived, so the plane is the
//! authority).

use crate::carchive::{Child, Slot};
use crate::entity::Entity;
use crate::METERS_PER_INCH;

/// One materialized geometry run: coordinates in METERS.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub vertices: Vec<[f64; 3]>,
    /// Each vertex's persistent id (§4i), parallel to `vertices`; 0 when
    /// unknown. Texts and dimensions anchor to vertices by this id.
    pub vertex_pids: Vec<u32>,
    pub faces: Vec<MeshFace>,
    pub edges: Vec<MeshEdge>,
    /// Each vertex's coordinates as the file stores them, inches,
    /// parallel to `vertices`; empty for a mesh built in memory. Meters
    /// cannot tell every pair of neighboring inch values apart (about a
    /// fifth of real coordinates share a meter value with a neighbor),
    /// so a writer stores these while they still give the vertex's
    /// meters exactly: an unedited vertex keeps its bits (§4c).
    pub vertices_in: Vec<[f64; 3]>,
}

impl Mesh {
    /// The inches to store for vertex `i`: the file's own while they
    /// still give its meters, else `convert` of the meters.
    pub(crate) fn inches_of(&self, i: usize, convert: impl Fn(f64) -> f64) -> [f64; 3] {
        let m = self.vertices[i];
        match self.vertices_in.get(i) {
            Some(x) if x.map(|v| v * METERS_PER_INCH).map(f64::to_bits) == m.map(f64::to_bits) => {
                *x
            }
            _ => m.map(convert),
        }
    }
}

/// A face as ordered vertex-index rings: the outer ring counter-clockwise
/// around `normal` and each hole clockwise, as the file stores them.
#[derive(Debug, Clone)]
pub struct MeshFace {
    /// The entity's persistent id (§4i).
    pub pid: u32,
    pub outer: Vec<u32>,
    pub holes: Vec<Vec<u32>>,
    /// Unit normal, from the face's decoded plane.
    pub normal: [f64; 3],
    /// Raw archive material indexes (`0` = none); link via
    /// `RawModel::material_of`.
    pub front_material: Option<u16>,
    pub back_material: Option<u16>,
    /// Per-entity hidden flag (Phase 3.4, SKP_FORMAT §4q).
    pub hidden: bool,
    /// Whether the face casts and receives shadows (§5.2, §16.4).
    pub casts_shadows: bool,
    pub receives_shadows: bool,
    /// Layer archive slot (0 = default layer); link via `RawModel::layer_of`.
    pub layer: u16,
    /// The face's `CFaceTextureCoords`, when it has one (§4u/§4v).
    /// A painted side WITHOUT one uses the identity placement.
    pub texture: Option<Box<FaceTexture>>,
}

impl Default for MeshFace {
    /// A face facing up that casts and receives shadows, as SketchUp
    /// draws one; the rest zero and empty.
    fn default() -> MeshFace {
        MeshFace {
            pid: 0,
            outer: Vec::new(),
            holes: Vec::new(),
            normal: [0.0, 0.0, 1.0],
            front_material: None,
            back_material: None,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            layer: 0,
            texture: None,
        }
    }
}

/// Per-face texture placement (§4v), boxed on the face — a few faces in a
/// million carry one, and the inline block would otherwise be most of
/// every face's footprint. Each side holds a row-major 3×3
/// PROJECTIVE matrix mapping texture space (inches) to the face-local frame
/// (`[t_u, t_v, 1] · K`, row-vector convention), plus the §4u pin lists.
#[derive(Debug, Clone)]
#[cfg_attr(not(feature = "unstable"), non_exhaustive)]
pub struct FaceTexture {
    /// The front side's matrix.
    pub front: [f64; 9],
    /// The back side's matrix.
    pub back: [f64; 9],
    /// Trailing per-side f64 triples — zero on user faces, TBD (§4v).
    pub front_extra: [f64; 3],
    /// The back side's triple.
    pub back_extra: [f64; 3],
    /// §4u pins `(anchor_u, anchor_v, face_x, face_y)`, inches.
    pub front_pins: Vec<[f64; 4]>,
    /// The back side's pins.
    pub back_pins: Vec<[f64; 4]>,
    /// One per side, front then back. A side with a matrix other than the
    /// identity has a non-zero flag and an unpositioned side 0 in nearly
    /// every file; what the values mean beyond that is not decoded.
    pub flags: [u32; 2],
}

impl FaceTexture {
    /// A placement that maps both sides as an unpositioned face does.
    pub fn identity() -> FaceTexture {
        let unit = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        FaceTexture {
            front: unit,
            back: unit,
            front_extra: [0.0; 3],
            back_extra: [0.0; 3],
            front_pins: Vec::new(),
            back_pins: Vec::new(),
            flags: [0, 0],
        }
    }

    /// The matrix of one side that puts points of a face at the given UV
    /// coordinates: exactly for three points, by least squares for more.
    ///
    /// `normal` is the face's unit normal, each pair a point in inches in
    /// the face's container with its UV pair, and `size` the applied size
    /// of the material in inches. `None` for fewer than three points, for
    /// points on one line, and for coordinates that no placement gives
    /// because they lie on one line themselves. The side's entry of
    /// [`flags`](Self::flags) goes with the matrix: 1 on a positioned side.
    pub fn fit(
        normal: [f64; 3],
        pairs: &[([f64; 3], [f64; 2])],
        size: [f64; 2],
    ) -> Option<[f64; 9]> {
        let given =
            (normal.iter().chain(&size)).chain(pairs.iter().flat_map(|(p, uv)| p.iter().chain(uv)));
        if pairs.len() < 3
            || !given.clone().all(|x| x.is_finite())
            || size.iter().any(|&s| s <= 0.0)
        {
            return None;
        }
        let normal = normalize(normal);
        if normal == [0.0; 3] {
            return None;
        }
        let (u, v) = face_frame(normal);
        let n = pairs.len() as f64;
        let mean = |f: &dyn Fn(usize) -> f64| (0..pairs.len()).map(f).sum::<f64>() / n;
        // The face-local coordinates and the texture's, about their means.
        let column = |f: &dyn Fn(usize) -> f64| -> (f64, Vec<f64>) {
            let m = mean(f);
            (m, (0..pairs.len()).map(|i| f(i) - m).collect())
        };
        let (x0, x) = column(&|i| dot(pairs[i].0, u));
        let (y0, y) = column(&|i| dot(pairs[i].0, v));
        let (s0, s) = column(&|i| pairs[i].1[0] * size[0]);
        let (t0, t) = column(&|i| pairs[i].1[1] * size[1]);
        // Texture = [a b; c d] of (x, y), a row for each of x and y.
        let [a, c] = plane_fit(&x, &y, &s)?;
        let [b, d] = plane_fit(&x, &y, &t)?;
        // The stored matrix goes the other way, from texture to face.
        let det = a * d - b * c;
        if !det.is_finite() || det.abs() <= 1e-12 * (a * a + b * b + c * c + d * d) {
            return None;
        }
        let [ka, kb, kc, kd] = [d / det, -b / det, -c / det, a / det];
        let out = [
            ka,
            kb,
            0.0,
            kc,
            kd,
            0.0,
            x0 - (s0 * ka + t0 * kc),
            y0 - (s0 * kb + t0 * kd),
            1.0,
        ];
        out.iter().all(|k| k.is_finite()).then_some(out)
    }
}

/// The `[p, q]` for which `p x + q y` is nearest `z`, all three about their
/// means; `None` when the points `(x, y)` are on one line.
fn plane_fit(x: &[f64], y: &[f64], z: &[f64]) -> Option<[f64; 2]> {
    let inner = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    // The longer column first.
    if inner(x, x) < inner(y, y) {
        return plane_fit(y, x, z).map(|[q, p]| [p, q]);
    }
    let xx = inner(x, x);
    if xx == 0.0 {
        return None;
    }
    // What of y is not along x, taken twice against rounding.
    let along = inner(x, y) / xx;
    let mut rest: Vec<f64> = y.iter().zip(x).map(|(y, x)| y - along * x).collect();
    let again = inner(x, &rest) / xx;
    rest.iter_mut().zip(x).for_each(|(r, x)| *r -= again * x);
    let rr = inner(&rest, &rest);
    if rr <= 1e-20 * xx {
        return None;
    }
    let q = inner(&rest, z) / rr;
    Some([inner(x, z) / xx - q * (along + again), q])
}

/// Which side of a face a texture query concerns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The side the normal points away from.
    Front,
    /// The other side.
    Back,
}

/// A resolved §4v UV transform for one face side: apply to mesh vertices
/// (meters) to get the exported UV pair.
#[derive(Debug, Clone)]
pub struct UvXform {
    /// Face-local frame axes (unit, world space).
    u_axis: [f64; 3],
    v_axis: [f64; 3],
    /// Inverse of the side's projective map (identity when the side has no
    /// FTC), row-major 3×3: `[x_l, y_l, 1] · K⁻¹ → texture inches`.
    kinv: [f64; 9],
    /// Material applied size, inches.
    w: f64,
    h: f64,
}

impl UvXform {
    /// UV of a world-space point in METERS (§4v formula).
    pub fn apply(&self, p_m: [f64; 3]) -> [f64; 2] {
        self.apply_in(p_m.map(|x| x / METERS_PER_INCH))
    }

    /// UV of a world-space point in inches.
    pub(crate) fn apply_in(&self, p: [f64; 3]) -> [f64; 2] {
        let xl = dot(p, self.u_axis);
        let yl = dot(p, self.v_axis);
        let k = &self.kinv;
        let tu = xl * k[0] + yl * k[3] + k[6];
        let tv = xl * k[1] + yl * k[4] + k[7];
        let tw = xl * k[2] + yl * k[5] + k[8];
        [tu / tw / self.w, tv / tw / self.h]
    }
}

impl MeshFace {
    /// The §4v UV transform for `side`, given the side's material applied
    /// size in inches (`RawModel::material_of` on the side's material slot).
    /// `None` only when the projective map is singular (never observed).
    pub fn uv_xform(&self, side: Side, applied_size_in: (f64, f64)) -> Option<UvXform> {
        let (u_axis, v_axis) = face_frame(self.normal);
        let k = match (&self.texture, side) {
            (Some(t), Side::Front) => t.front,
            (Some(t), Side::Back) => t.back,
            (None, _) => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        Some(UvXform {
            u_axis,
            v_axis,
            kinv: inv3(&k)?,
            w: applied_size_in.0,
            h: applied_size_in.1,
        })
    }
}

/// The §4v face-local texture frame, from the face's FRONT plane normal
/// (both sides share it): horizontal faces pin `v = +Y`; otherwise `v` is
/// the world Z axis projected onto the plane; `u = v × n`.
fn face_frame(n: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let v = if n[2].abs() > 1.0 - 1e-9 {
        [0.0, 1.0, 0.0]
    } else {
        normalize([-n[2] * n[0], -n[2] * n[1], 1.0 - n[2] * n[2]])
    };
    let u = [
        v[1] * n[2] - v[2] * n[1],
        v[2] * n[0] - v[0] * n[2],
        v[0] * n[1] - v[1] * n[0],
    ];
    (u, v)
}

/// Row-major 3×3 inverse; `None` when singular.
fn inv3(k: &[f64; 9]) -> Option<[f64; 9]> {
    let [a, b, c, d, e, f, g, h, i] = *k;
    let ca = e * i - f * h;
    let cb = -(d * i - f * g);
    let cc = d * h - e * g;
    let det = a * ca + b * cb + c * cc;
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    Some([
        ca / det,
        -(b * i - c * h) / det,
        (b * f - c * e) / det,
        cb / det,
        (a * i - c * g) / det,
        -(a * f - c * d) / det,
        cc / det,
        -(a * h - b * g) / det,
        (a * e - b * d) / det,
    ])
}

#[derive(Debug, Clone, Copy)]
pub struct MeshEdge {
    /// The entity's persistent id (§4i).
    pub pid: u32,
    pub v0: u32,
    pub v1: u32,
    pub soft: bool,
    pub smooth: bool,
    /// Per-entity hidden flag (Phase 3.4, SKP_FORMAT §4q).
    pub hidden: bool,
    /// Whether the edge casts and receives shadows (§5.2, §16.4).
    pub casts_shadows: bool,
    pub receives_shadows: bool,
    /// Layer archive slot (0 = default layer); link via `RawModel::layer_of`.
    pub layer: u16,
    /// The material painted on the edge, by archive slot; link via
    /// `RawModel::material_of`.
    pub material: Option<u16>,
    /// Index into the run's `curves` when the edge belongs to a curve.
    pub curve: Option<u32>,
}

impl Default for MeshEdge {
    /// An edge that casts and receives shadows, as SketchUp draws one;
    /// the rest zero and empty.
    fn default() -> MeshEdge {
        MeshEdge {
            pid: 0,
            v0: 0,
            v1: 0,
            soft: false,
            smooth: false,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            layer: 0,
            material: None,
            curve: None,
        }
    }
}

/// Build the mesh from a run's object pool. `base` is the resolver's voted
/// back-ref base: a back-ref `r` targets `map[r - base + 1]`.
pub(crate) fn build(map: &[Slot], base: Option<i64>) -> Mesh {
    build_ranges(map, base, &[(0, map.len())]).0
}

/// The map slot each face and each edge of a mesh was built from.
#[derive(Default)]
pub(crate) struct MeshSlots {
    pub faces: Vec<usize>,
    /// The plane record of each face, as the file holds it.
    pub planes: Vec<[f64; 4]>,
    /// The place of each face's outer loop among its loops as stored; the
    /// holes keep their order.
    pub outer_at: Vec<usize>,
    pub edges: Vec<usize>,
    pub vertices: Vec<usize>,
}

/// [`build`] restricted to the map slots of `ranges` — the continuous walk's
/// per-definition materialization (SKP_FORMAT §4s: ONE global map, each
/// definition's subtree occupying a contiguous slot range). Back-refs still
/// dereference against the WHOLE map (with the continuous path's `base = 1`
/// a back-ref `r` IS `map[r]`), but only in-range vertices/edges/faces
/// enter the mesh.
pub(crate) fn build_ranges(
    map: &[Slot],
    base: Option<i64>,
    ranges: &[(usize, usize)],
) -> (Mesh, MeshSlots) {
    let mut slots_of = MeshSlots::default();
    // The slots of the ranges, in order, each clipped to the map.
    let slots = || {
        ranges.iter().flat_map(|&(lo, hi)| {
            let hi = hi.min(map.len());
            (lo.min(hi)..hi).map(|i| (i, &map[i]))
        })
    };
    let deref = |c: &Child| -> Option<usize> {
        match c {
            // Bounds-checked so every `map[deref(..)?]` below is panic-free
            // even if a Child ever carried an out-of-range object index.
            Child::Obj(i) => (*i < map.len()).then_some(*i),
            Child::Ref(r) => {
                let j = *r as i64 - base?;
                let idx = usize::try_from(j).ok()? + 1;
                (idx < map.len()).then_some(idx)
            }
            Child::Null => None,
        }
    };
    // Vertices, in pool order.
    let mut mesh = Mesh::default();
    let mut vert_of_slot: std::collections::HashMap<usize, u32> = Default::default();
    for (i, slot) in slots() {
        if let Slot::Object(Entity::Vertex { pid, x, y, z, .. }) = slot {
            vert_of_slot.insert(i, mesh.vertices.len() as u32);
            slots_of.vertices.push(i);
            mesh.vertex_pids.push(*pid);
            mesh.vertices_in.push([*x, *y, *z]);
            mesh.vertices.push([
                x * METERS_PER_INCH,
                y * METERS_PER_INCH,
                z * METERS_PER_INCH,
            ]);
        }
    }
    let vert_of_child = |c: &Child| -> Option<u32> { vert_of_slot.get(&deref(c)?).copied() };

    // Curves, in pool order: the index each member edge carries.
    let mut curve_of_slot: std::collections::HashMap<usize, u32> = Default::default();
    for (i, slot) in slots() {
        if matches!(
            slot,
            Slot::Object(Entity::Curve { .. }) | Slot::Object(Entity::ArcCurve { .. })
        ) {
            let n = curve_of_slot.len() as u32;
            curve_of_slot.insert(i, n);
        }
    }
    // Edges, in pool order.
    for (i, slot) in slots() {
        if let Slot::Object(Entity::Edge {
            pid,
            material,
            flags,
            layer,
            v0,
            v1,
            curve,
            ..
        }) = slot
        {
            if let (Some(a), Some(b)) = (vert_of_child(v0), vert_of_child(v1)) {
                slots_of.edges.push(i);
                mesh.edges.push(MeshEdge {
                    pid: *pid,
                    v0: a,
                    v1: b,
                    soft: flags & 0x08 != 0,
                    smooth: flags & 0x10 != 0,
                    hidden: flags & 0x01 != 0,
                    casts_shadows: flags & 0x02 != 0,
                    receives_shadows: flags & 0x04 != 0,
                    layer: *layer,
                    material: (*material != 0).then_some(*material),
                    curve: deref(curve).and_then(|s| curve_of_slot.get(&s).copied()),
                });
            }
        }
    }

    // Faces: chain each loop's edge-uses into a ring.
    let ring_of_loop = |loop_child: &Child| -> Option<Vec<u32>> {
        let Slot::Object(Entity::Loop { edge_uses }) = &map[deref(loop_child)?] else {
            return None;
        };
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        for eu in edge_uses {
            let Slot::Object(Entity::EdgeUse { edge, .. }) = &map[deref(eu)?] else {
                return None;
            };
            let Slot::Object(Entity::Edge { v0, v1, .. }) = &map[deref(edge)?] else {
                return None;
            };
            pairs.push((vert_of_child(v0)?, vert_of_child(v1)?));
        }
        if pairs.len() < 3 {
            return None;
        }
        // Orient the first pair so it chains into the second; then orient
        // each pair to continue from the previous end.
        let (s0, e0) = pairs[0];
        let (s1, e1) = pairs[1];
        let mut ring = Vec::with_capacity(pairs.len());
        let (mut prev_end, first) = if e0 == s1 || e0 == e1 {
            (e0, s0)
        } else if s0 == s1 || s0 == e1 {
            (s0, e0)
        } else {
            return None; // broken chain
        };
        ring.push(first);
        for &(a, b) in &pairs[1..] {
            let next = if a == prev_end {
                b
            } else if b == prev_end {
                a
            } else {
                return None; // broken chain
            };
            ring.push(prev_end);
            prev_end = next;
        }
        (prev_end == first).then_some(ring)
    };

    // The face's FTC hangs off its attribute container (§4s preamble):
    // deref the pointer, then take the container's CFaceTextureCoords child.
    let texture_of = |attrs: &Child| -> Option<FaceTexture> {
        let Slot::Object(Entity::AttrContainer { children }) = &map[deref(attrs)?] else {
            return None;
        };
        children.iter().find_map(|c| {
            let Slot::Object(Entity::FaceTextureCoords { ftc, .. }) = &map[deref(c)?] else {
                return None;
            };
            Some(FaceTexture {
                front: ftc.front,
                back: ftc.back,
                front_extra: ftc.front_extra,
                back_extra: ftc.back_extra,
                front_pins: ftc.front_pins.clone(),
                back_pins: ftc.back_pins.clone(),
                flags: ftc.flags,
            })
        })
    };

    for (i, slot) in slots() {
        let Slot::Object(Entity::Face {
            pid,
            front_material,
            back_material,
            flags,
            layer,
            plane,
            loops,
            attrs,
            ..
        }) = slot
        else {
            continue;
        };
        let mut rings: Vec<Vec<u32>> = loops.iter().filter_map(&ring_of_loop).collect();
        if rings.len() != loops.len() || rings.is_empty() {
            continue; // unresolved loop — leave the face out rather than guess
        }
        let plane_n = normalize([plane[0], plane[1], plane[2]]);
        // Each ring as a hole would be read: clockwise about the normal.
        let as_hole: Vec<bool> = (rings.iter())
            .map(|r| turned_on_read(r, &mesh.vertices, plane, true))
            .collect();
        // Each ring counter-clockwise, as an outer one, to measure it.
        let mut as_outer = Vec::with_capacity(rings.len());
        for ring in &mut rings {
            let turned = turned_on_read(ring, &mesh.vertices, plane, false);
            if turned {
                ring.reverse();
            }
            as_outer.push(turned);
        }
        // The outer ring encloses the largest area; holes are the rest, in
        // serialization order.
        let outer_at = rings
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| {
                // Vertex coordinates are raw file f64s and may be NaN (a
                // crafted or degenerate file), which makes area2 NaN and
                // partial_cmp None — treat that as equal rather than panic.
                area2(a, &mesh.vertices)
                    .partial_cmp(&area2(b, &mesh.vertices))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
            .unwrap();
        // A hole is turned from the outer direction to the stored one when
        // the two reads of it differ.
        for (k, ring) in rings.iter_mut().enumerate() {
            if k != outer_at && as_outer[k] != as_hole[k] {
                ring.reverse();
            }
        }
        let outer = rings.remove(outer_at);
        slots_of.faces.push(i);
        slots_of.planes.push(**plane);
        slots_of.outer_at.push(outer_at);
        mesh.faces.push(MeshFace {
            pid: *pid,
            outer,
            holes: rings,
            normal: plane_n,
            front_material: (*front_material != 0).then_some(*front_material),
            back_material: (*back_material != 0).then_some(*back_material),
            hidden: flags & 0x01 != 0,
            casts_shadows: flags & 0x02 != 0,
            receives_shadows: flags & 0x04 != 0,
            layer: *layer,
            texture: texture_of(attrs).map(Box::new),
        });
    }
    (mesh, slots_of)
}

pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The parameter of `point` on the arc of `center` and axes `x` and `y`,
/// all four in one unit: the `t` of `center + x cos t + y sin t` nearest
/// it. Axes square and equal in length within 1e-9 relative give the
/// angle of the point's projections onto them; other axes are solved for
/// the `a` and `b` of `point - center = a x + b y`, and axes in one line
/// fall back to the projections.
pub(crate) fn arc_parameter(center: [f64; 3], x: [f64; 3], y: [f64; 3], point: [f64; 3]) -> f64 {
    const SHAPE: f64 = 1e-9;
    let d = [
        point[0] - center[0],
        point[1] - center[1],
        point[2] - center[2],
    ];
    let (p, q) = (dot(d, x), dot(d, y));
    let (xx, xy, yy) = (dot(x, x), dot(x, y), dot(y, y));
    let (lx, ly) = (xx.sqrt(), yy.sqrt());
    let circular = (lx - ly).abs() <= SHAPE * lx.max(ly) && xy.abs() <= SHAPE * lx * ly;
    let det = xx * yy - xy * xy;
    if circular || det == 0.0 {
        return q.atan2(p);
    }
    ((xx * q - xy * p) / det).atan2((yy * p - xy * q) / det)
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let m = dot(v, v).sqrt();
    if m == 0.0 {
        v
    } else {
        [v[0] / m, v[1] / m, v[2] / m]
    }
}

/// Whether the stream reader turns `ring` of a face whose plane is
/// `plane` (`[A, B, C, D]`): an outer ring to run counter-clockwise about
/// its normal, when its Newell sum points against that normal, and a
/// `hole` clockwise, when its sum points along it. A hole that bounds no
/// area keeps the direction it is stored in. The sign of an outer ring is
/// taken as summed, so one that bounds no area may be turned either way,
/// or not at all.
pub(crate) fn turned_on_read(
    ring: &[u32],
    verts: &[[f64; 3]],
    plane: &[f64; 4],
    hole: bool,
) -> bool {
    let plane_n = normalize([plane[0], plane[1], plane[2]]);
    let along = dot(newell(ring, verts), plane_n);
    if hole {
        along > 0.0 && !crate::stream_build::bounds_no_area(ring, verts)
    } else {
        along < 0.0
    }
}

/// Newell's method: robust polygon normal from an ordered ring.
fn newell(ring: &[u32], verts: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0f64; 3];
    for k in 0..ring.len() {
        let p = verts[ring[k] as usize];
        let q = verts[ring[(k + 1) % ring.len()] as usize];
        n[0] += (p[1] - q[1]) * (p[2] + q[2]);
        n[1] += (p[2] - q[2]) * (p[0] + q[0]);
        n[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    n
}

/// Squared magnitude of the Newell normal — proportional to enclosed area,
/// orientation-independent (used to pick the outer ring).
fn area2(ring: &[u32], verts: &[[f64; 3]]) -> f64 {
    let n = newell(ring, verts);
    dot(n, n)
}
