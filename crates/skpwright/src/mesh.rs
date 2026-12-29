//! Concrete mesh materialization (Phase 3.1): turn a walked run's object
//! pool into vertices (meters), faces as ordered vertex rings (outer +
//! holes), and edges with their flags — everything a mesh importer consumes.
//!
//! Winding: each loop's ring is recovered by chaining its edge-uses, each
//! run the way its direction byte says or, where those do not close,
//! through shared endpoints. It is given as stored: the outer ring's Newell
//! normal agrees with the face plane's and a hole's opposes it in every
//! file seen, and a ring that runs the other way is not turned.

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

use crate::budget::Budget;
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
    // bound: every caller passes the index of a vertex of this mesh.
    #[allow(clippy::indexing_slicing)]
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

/// A face as ordered vertex-index rings, as the file stores them: the outer
/// ring counter-clockwise around `normal` and each hole clockwise, unless
/// the file holds one that runs the other way.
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
    /// The face's `CFaceTextureCoords`, in file order (§4u/§4v). A
    /// painted side of a face WITHOUT one uses the identity placement;
    /// which of several SketchUp applies is not established.
    pub textures: Box<[FaceTexture]>,
    /// Not API: which face read from a file this is, where its loops' edge
    /// uses are kept as stored. A face built in code has the default.
    #[doc(hidden)]
    pub held: crate::carried::HeldLoops,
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
            textures: Box::default(),
            held: Default::default(),
        }
    }
}

/// A texture placement of a face or an edge (§4v), kept outside its holder:
/// a few in a million carry one, and the inline block would otherwise be
/// most of every face's footprint. Each side holds a row-major 3×3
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

    /// Every bit of the placement, two of which are equal only where the
    /// placements are.
    pub(crate) fn bits(&self) -> Vec<u64> {
        let sides = self.front.iter().chain(&self.back);
        let extra = self.front_extra.iter().chain(&self.back_extra);
        let pins = self.front_pins.iter().chain(&self.back_pins).flatten();
        let numbers = sides.chain(extra).chain(pins).map(|x| x.to_bits());
        let counts = [self.front_pins.len(), self.back_pins.len()].map(|n| n as u64);
        numbers
            .chain(counts)
            .chain(self.flags.map(u64::from))
            .collect()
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
        type Pair = ([f64; 3], [f64; 2]);
        let mean = |f: &dyn Fn(&Pair) -> f64| pairs.iter().map(f).sum::<f64>() / n;
        // The face-local coordinates and the texture's, about their means.
        let column = |f: &dyn Fn(&Pair) -> f64| -> (f64, Vec<f64>) {
            let m = mean(f);
            (m, pairs.iter().map(|p| f(p) - m).collect())
        };
        let (x0, x) = column(&|p| dot(p.0, u));
        let (y0, y) = column(&|p| dot(p.0, v));
        let (s0, s) = column(&|p| p.1[0] * size[0]);
        let (t0, t) = column(&|p| p.1[1] * size[1]);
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
    /// The §4v UV transform for `side`, by the face's first placement,
    /// given the side's material applied size in inches
    /// (`RawModel::material_of` on the side's material slot). `None` only
    /// when the projective map is singular (never observed).
    pub fn uv_xform(&self, side: Side, applied_size_in: (f64, f64)) -> Option<UvXform> {
        let (u_axis, v_axis) = face_frame(self.normal);
        let k = match (self.textures.first(), side) {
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
pub(crate) fn build(map: &[Slot], base: Option<i64>, budget: &Budget) -> (Mesh, MeshSlots) {
    build_ranges(map, base, &[(0, map.len())], budget)
}

/// The ring the uses of a loop stand for, given the ends of each use's edge
/// and its direction byte: the vertex each use starts at. A byte of 0 runs along
/// the edge and any other against it; uses that do not close so are chained
/// through the vertices they share, from either end of the first edge. `None` for fewer than two uses and for uses that
/// close neither way.
pub(crate) fn ring_of_uses(uses: &[([u32; 2], u8)]) -> Option<Vec<u32>> {
    if uses.len() < 2 {
        return None;
    }
    let along = |&([a, b], dir): &([u32; 2], u8)| if dir == 0 { (a, b) } else { (b, a) };
    let next = uses.iter().cycle().skip(1);
    let closes = (uses.iter().zip(next)).all(|(u, next)| along(u).1 == along(next).0);
    if closes {
        return Some(uses.iter().map(|u| along(u).0).collect());
    }
    let walk = |first: u32| -> Option<Vec<u32>> {
        let mut ring = Vec::with_capacity(uses.len());
        let mut at = first;
        for &([a, b], _) in uses {
            ring.push(at);
            at = match at {
                _ if at == a => b,
                _ if at == b => a,
                _ => return None,
            };
        }
        (at == first).then_some(ring)
    };
    let &([a, b], _) = uses.first()?;
    walk(a).or_else(|| walk(b))
}

/// [`ring_of_uses`], and for three or more uses that close neither way the
/// vertices they arrive at, in the same order: the vertex before use `k` is
/// the end of use `k - 1`. `None` for uses that are no loop.
pub(crate) fn ring_as_stored(uses: &[([u32; 2], u8)]) -> Option<Vec<u32>> {
    ring_of_uses(uses).or_else(|| {
        let arrives = |&([a, b], dir): &([u32; 2], u8)| if dir == 0 { b } else { a };
        let mut ring: Vec<u32> = uses.iter().map(arrives).collect();
        (ring.len() > 2).then(|| {
            ring.rotate_right(1);
            ring
        })
    })
}

/// The place in `map` of what `c` names. Bounds-checked, so indexing `map`
/// by it cannot panic, even if a Child ever carried an out-of-range object
/// index.
fn deref(map: &[Slot], base: Option<i64>, c: &Child) -> Option<usize> {
    match c {
        Child::Obj(i) => (*i < map.len()).then_some(*i),
        Child::Ref(r) => {
            let j = i64::try_from(*r).ok()?.checked_sub(base?)?;
            let idx = usize::try_from(j).ok()?.checked_add(1)?;
            (idx < map.len()).then_some(idx)
        }
        Child::Null => None,
    }
}

/// The texture placements the attribute container at slot `container`
/// holds, in file order; none once `budget` is spent.
pub(crate) fn placements(
    map: &[Slot],
    base: Option<i64>,
    container: usize,
    budget: &Budget,
) -> Vec<FaceTexture> {
    let Some(Slot::Object(Entity::AttrContainer { children })) = map.get(container) else {
        return Vec::new();
    };
    if budget.charge(children.len()).is_err() {
        return Vec::new();
    }
    let held = children
        .iter()
        .filter_map(|c| match map.get(deref(map, base, c)?)? {
            Slot::Object(Entity::FaceTextureCoords { ftc, .. }) => {
                // Any number of faces and edges can name the container.
                let pins = size_of_val(&ftc.front_pins[..])
                    .saturating_add(size_of_val(&ftc.back_pins[..]));
                let held = size_of::<FaceTexture>().saturating_add(pins);
                budget.reserve(held).ok()?;
                Some(FaceTexture {
                    front: ftc.front,
                    back: ftc.back,
                    front_extra: ftc.front_extra,
                    back_extra: ftc.back_extra,
                    front_pins: ftc.front_pins.clone(),
                    back_pins: ftc.back_pins.clone(),
                    flags: ftc.flags,
                })
            }
            _ => None,
        });
    held.collect()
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
    /// The file offset of each face left out: one without a loop, or with a
    /// loop of fewer than three uses that do not close.
    pub skipped_faces: Vec<usize>,
    /// The edges left out, whose two vertices do not resolve.
    pub endless: Vec<usize>,
    /// The uses of each loop, in stored order, that are not those the
    /// stream writer derives from its ring.
    pub uses: crate::carried::loop_uses::OddLoops,
}

/// [`build`] restricted to the map slots of `ranges` — the continuous walk's
/// per-definition materialization (SKP_FORMAT §4s: ONE global map, each
/// definition's subtree occupying a contiguous slot range). Back-refs still
/// dereference against the WHOLE map (with the continuous path's `base = 1`
/// a back-ref `r` IS `map[r]`), but only in-range vertices/edges/faces
/// enter the mesh. A loop is charged to `budget` for every face that names
/// it; a face refused the charge is left out, so the caller asks `budget`.
pub(crate) fn build_ranges(
    map: &[Slot],
    base: Option<i64>,
    ranges: &[(usize, usize)],
    budget: &Budget,
) -> (Mesh, MeshSlots) {
    let mut slots_of = MeshSlots::default();
    // The slots of the ranges, in order, each clipped to the map.
    let slots = || {
        ranges
            .iter()
            .flat_map(|&(lo, hi)| map.iter().enumerate().take(hi).skip(lo))
    };
    let deref = |c: &Child| deref(map, base, c);
    // Vertices, in pool order.
    let mut mesh = Mesh::default();
    let mut vert_of_slot: std::collections::HashMap<usize, u32> = Default::default();
    for (i, slot) in slots() {
        if let Slot::Object(Entity::Vertex { pid, x, y, z, .. }) = slot {
            // A vertex past the last index is left out.
            let Ok(index) = u32::try_from(mesh.vertices.len()) else {
                break;
            };
            vert_of_slot.insert(i, index);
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
            let Ok(n) = u32::try_from(curve_of_slot.len()) else {
                break;
            };
            curve_of_slot.insert(i, n);
        }
    }
    // Edges, in pool order.
    let mut edge_of_slot: std::collections::HashMap<usize, u32> = Default::default();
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
                let Ok(index) = u32::try_from(mesh.edges.len()) else {
                    break;
                };
                edge_of_slot.insert(i, index);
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
            } else {
                slots_of.endless.push(i);
            }
        }
    }

    // Faces: chain each loop's edge-uses into a ring.
    type Uses = Vec<(u32, u8)>;
    let ring_of_loop = |loop_child: &Child| -> Option<(bool, (Vec<u32>, Uses))> {
        let named = deref(loop_child).and_then(|i| map.get(i));
        let Some(Slot::Object(Entity::Loop { outer, edge_uses })) = named else {
            budget.charge(1).ok()?;
            return None;
        };
        // The ends, the uses and the ring, for every face that names the loop;
        // a turn where it has none.
        let n = edge_uses.len();
        budget.charge(n.max(1)).ok()?;
        budget.reserve_of::<[u32; 6]>(n).ok()?;
        let mut ends = Vec::with_capacity(n);
        let mut uses = Vec::with_capacity(n);
        for eu in edge_uses {
            let Some(Slot::Object(Entity::EdgeUse { edge, dir, .. })) = map.get(deref(eu)?) else {
                return None;
            };
            let edge = deref(edge)?;
            let Some(Slot::Object(Entity::Edge { v0, v1, .. })) = map.get(edge) else {
                return None;
            };
            ends.push(([vert_of_child(v0)?, vert_of_child(v1)?], *dir));
            uses.extend(edge_of_slot.get(&edge).map(|&e| (e, *dir)));
        }
        Some((*outer, (ring_as_stored(&ends)?, uses)))
    };
    let by_ends = crate::stream_build::edges_by_ends(&mesh.edges);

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
            at,
            ..
        }) = slot
        else {
            continue;
        };
        let read: Option<Vec<_>> = loops.iter().map(&ring_of_loop).collect();
        let Some(read) = read.filter(|r| !r.is_empty()) else {
            // unresolved loop — leave the face out rather than guess
            slots_of.skipped_faces.push(*at as usize);
            continue;
        };
        type Rings = (Vec<Vec<u32>>, Vec<Uses>);
        let (marks, (mut rings, mut uses)): (Vec<bool>, Rings) = read.into_iter().unzip();
        let [a, b, c, _] = **plane;
        let plane_n = normalize([a, b, c]);
        // The outer ring is the one loop marked so; where none or several
        // are, the one that encloses the largest area. Holes are the rest,
        // in serialization order.
        let mut marked = (marks.iter().enumerate())
            .filter(|(_, &outer)| outer)
            .map(|(k, _)| k);
        let marked = marked.next().filter(|_| marked.next().is_none());
        let largest = || {
            rings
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
                .map_or(0, |(i, _)| i)
        };
        let outer_at = marked.unwrap_or_else(largest);
        let outer = rings.remove(outer_at);
        let outer_uses = uses.remove(outer_at);
        let loops = std::iter::once((&outer, outer_uses)).chain(rings.iter().zip(uses));
        for (k, (ring, uses)) in loops.enumerate() {
            use crate::stream_build::{derived_uses, stored_ring};
            let ring = stored_ring(ring, k, &mesh.vertices, plane_n);
            // An edge of another range is not in the mesh, to be named.
            let named = uses.len() == ring.len();
            if named && derived_uses(&ring, &mesh.edges, &by_ends) != uses {
                let k = u32::try_from(k).unwrap_or(u32::MAX);
                slots_of.uses.push((mesh.faces.len(), k, uses));
            }
        }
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
            // They hang off its attribute container (§4s preamble).
            textures: deref(attrs)
                .map_or_else(Vec::new, |at| placements(map, base, at, budget))
                .into(),
            held: Default::default(),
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

/// Newell's method: robust polygon normal from an ordered ring.
// bound: a ring holds indices of vertices of its mesh, and `k + 1` is at
// most the ring's length, which is not 0 inside the loop.
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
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
/// orientation-independent (picks the outer ring where no flag does).
fn area2(ring: &[u32], verts: &[[f64; 3]]) -> f64 {
    let n = newell(ring, verts);
    dot(n, n)
}

#[cfg(test)]
mod tests {
    use super::ring_of_uses;

    /// The direction bytes decide where they close, the shared vertices
    /// where they do not; the walk starts at either end of the first edge.
    #[test]
    fn a_loop_closes_by_its_bytes_or_by_its_vertices() {
        let spur = [([1, 0], 1), ([1, 0], 0), ([0, 2], 0), ([2, 0], 0)];
        assert_eq!(ring_of_uses(&spur), Some(vec![0, 1, 0, 2]));
        let twice = [([0, 1], 1), ([0, 1], 1), ([1, 2], 0), ([1, 2], 1)];
        assert_eq!(ring_of_uses(&twice), Some(vec![1, 0, 1, 2]));
        assert_eq!(ring_of_uses(&[([0, 1], 0), ([0, 1], 0)]), Some(vec![0, 1]));
        let square = [([0, 1], 1), ([1, 2], 1), ([2, 0], 1)];
        assert_eq!(ring_of_uses(&square), Some(vec![0, 1, 2]));
        assert_eq!(ring_of_uses(&[([0, 1], 0), ([1, 2], 0)]), None);
        assert_eq!(ring_of_uses(&[([0, 0], 0)]), None);
        assert_eq!(ring_of_uses(&[]), None);
    }
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    /// A face can name one loop many times, two bytes each: every naming
    /// makes a ring and is charged for it.
    #[test]
    fn a_loop_named_again_is_charged_again() {
        let vertex = |x: f64, y: f64| {
            Slot::Object(Entity::Vertex {
                pid: 0,
                x,
                y,
                z: 0.0,
                at: 0,
            })
        };
        let edge = |a: usize, b: usize| {
            Slot::Object(Entity::Edge {
                pid: 0,
                at: 0,
                material: 0,
                flags: 0,
                layer: 0,
                v0: Child::Obj(a),
                v1: Child::Obj(b),
                curve: Child::Null,
            })
        };
        let side = |e: usize| {
            Slot::Object(Entity::EdgeUse {
                edge: Child::Obj(e),
                dir: 0,
                parent: Child::Null,
            })
        };
        let map = |times: usize| {
            vec![
                Slot::Sentinel,
                vertex(0.0, 0.0),
                vertex(1.0, 0.0),
                vertex(0.0, 1.0),
                edge(1, 2),
                edge(2, 3),
                edge(3, 1),
                side(4),
                side(5),
                side(6),
                Slot::Object(Entity::Loop {
                    outer: true,
                    edge_uses: (7..10).map(Child::Obj).collect(),
                }),
                Slot::Object(Entity::Face {
                    pid: 0,
                    at: 0,
                    front_material: 0,
                    back_material: 0,
                    flags: 0,
                    layer: 0,
                    plane: Box::new([0.0, 0.0, 1.0, 0.0]),
                    loops: vec![Child::Obj(10); times],
                    attrs: Child::Null,
                }),
            ]
        };
        let (one, many) = (Budget::unlimited(), Budget::unlimited());
        assert_eq!(build(&map(1), Some(1), &one).0.faces[0].holes.len(), 0);
        assert_eq!(build(&map(101), Some(1), &many).0.faces[0].holes.len(), 100);
        let ring = 3 * size_of::<[u32; 3]>() as u64;
        assert!(many.used().1 - one.used().1 >= 100 * ring);
        assert!(many.used().0 - one.used().0 >= 300);

        let budget = crate::ReadOptions::new().memory(50 * ring).budget();
        assert!(build(&map(101), Some(1), &budget).0.faces.is_empty());
        assert!(budget.check().is_err());
    }

    /// What makes no ring takes a turn to look at. The first one leaves its
    /// face out, so each of many faces names one here.
    #[test]
    fn a_loop_that_makes_no_ring_is_charged_each_time_it_is_named() {
        let used = |child: Option<fn() -> Child>| {
            let face = |_| {
                Slot::Object(Entity::Face {
                    pid: 0,
                    at: 0,
                    front_material: 0,
                    back_material: 0,
                    flags: 0,
                    layer: 0,
                    plane: Box::new([0.0, 0.0, 1.0, 0.0]),
                    loops: child.iter().map(|c| c()).collect(),
                    attrs: Child::Null,
                })
            };
            let empty = Slot::Object(Entity::Loop {
                outer: true,
                edge_uses: vec![],
            });
            let mut map = vec![Slot::Sentinel, empty];
            map.extend((0..1000).map(face));
            let budget = Budget::unlimited();
            assert!(build(&map, Some(1), &budget).0.faces.is_empty());
            budget.used().0
        };
        // An empty loop, a face in place of one, and none.
        let named: [fn() -> Child; 3] = [|| Child::Obj(1), || Child::Obj(2), || Child::Null];
        for child in named {
            assert!(used(Some(child)) >= used(None) + 1000);
        }
    }

    /// Any number of faces can name one container: each takes a copy of the
    /// placements it holds, pins and all.
    #[test]
    fn the_placements_of_a_container_named_again_are_memory_again() {
        let ftc = crate::entity::Ftc {
            front: [0.0; 9],
            front_extra: [0.0; 3],
            back: [0.0; 9],
            back_extra: [0.0; 3],
            front_pins: vec![[0.0; 4]; 1000],
            back_pins: vec![[0.0; 4]; 500],
            flags: [0; 2],
        };
        let ftc = Entity::FaceTextureCoords {
            pid: 0,
            ftc: Box::new(ftc),
        };
        let children = vec![Child::Obj(1)];
        let map = [
            Slot::Object(Entity::AttrContainer { children }),
            Slot::Object(ftc),
        ];
        let of = |memory: u64| {
            let budget = crate::ReadOptions::new().memory(memory).budget();
            let held: usize = (0..10)
                .map(|_| placements(&map, None, 0, &budget).len())
                .sum();
            (held, budget.used().1)
        };
        let one = size_of::<FaceTexture>() as u64 + 1500 * 32;
        assert_eq!(of(u64::MAX), (10, 10 * one));
        assert_eq!(of(3 * one).0, 3);
    }
}
