//! The views of mesh elements, curves and the other lists of a container:
//! section planes, guide points and polylines.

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

use std::collections::HashMap;

use crate::handles::Container;
use crate::stream_build::{inch, inch_v};
use crate::tables::Elem;
use crate::views::view_debug;
use crate::{
    Curve, CurveArc, CurveId, EdgeId, Entities, FaceId, FaceTexture, GeometryRun, GuidePoint,
    GuidePointId, HatchPatternId, LayerId, Material, MaterialId, Mesh, MeshEdge, MeshFace, Model,
    Polyline, PolylineId, SectionPlane, SectionPlaneId, Side, UvXform, VertexId,
};

/// The accessors every drawn thing has, for a view that holds its raw
/// struct in the field `$raw`, with a material slot read by `$slot`.
macro_rules! drawn {
    ($view:ident, $raw:ident) => {
        impl<'a> $view<'a> {
            /// The persistent id; 0 when the file gives none.
            pub fn persistent_id(&self) -> u32 {
                self.$raw.pid
            }

            /// Whether it is hidden.
            pub fn hidden(&self) -> bool {
                self.$raw.hidden
            }

            /// Whether it casts shadows.
            pub fn casts_shadows(&self) -> bool {
                self.$raw.casts_shadows
            }

            /// Whether it receives shadows.
            pub fn receives_shadows(&self) -> bool {
                self.$raw.receives_shadows
            }

            /// The layer (tag).
            pub fn layer(&self) -> crate::LayerId {
                self.model.layer_of_slot(self.$raw.layer)
            }
        }
    };
}
pub(crate) use drawn;

impl Model {
    /// The handle numbers of the list `list` of a container.
    fn list<T>(
        &self,
        within: Entities,
        kind: Elem,
        list: fn(&GeometryRun) -> &[T],
    ) -> impl Iterator<Item = (Container, u32)> + '_ {
        let len = self.run(within).map_or(0, |r| list(r).len());
        let within = Container::of(within);
        (0..len).map(move |p| (within, self.tables.elements.id(within, kind, p)))
    }

    /// The run, position and entry of a handle of a container's list.
    fn entry<T>(
        &self,
        within: Container,
        kind: Elem,
        n: u32,
        list: fn(&GeometryRun) -> &[T],
    ) -> Option<(usize, &GeometryRun, &T)> {
        let run = self.run(within.entities())?;
        let entries = list(run);
        let at = self
            .tables
            .elements
            .position(within, kind, n, entries.len())?;
        Some((at, run, entries.get(at)?))
    }

    /// The vertex at a position of a container's mesh.
    pub(crate) fn vertex_at(&self, within: Container, position: usize) -> VertexId {
        let n = self.tables.elements.id(within, Elem::Vertex, position);
        VertexId { within, n }
    }

    /// The edge at a position of a container's mesh.
    pub(crate) fn edge_at(&self, within: Container, position: usize) -> EdgeId {
        let n = self.tables.elements.id(within, Elem::Edge, position);
        EdgeId { within, n }
    }

    /// The vertices of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn vertices(&self, within: Entities) -> impl Iterator<Item = VertexId> + '_ {
        self.list(within, Elem::Vertex, |r| &r.mesh.vertices)
            .map(|(within, n)| VertexId { within, n })
    }

    /// The vertex of a handle.
    pub fn vertex(&self, id: VertexId) -> Option<VertexRef<'_>> {
        let (at, run, _) = self.entry(id.within, Elem::Vertex, id.n, |r| &r.mesh.vertices)?;
        Some(VertexRef {
            mesh: &run.mesh,
            position: at,
        })
    }

    /// Where a vertex is, in inches, in its container's coordinates.
    pub fn point(&self, v: VertexId) -> Option<[f64; 3]> {
        self.vertex(v).map(|v| v.point())
    }

    /// The edges of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn edges(&self, within: Entities) -> impl Iterator<Item = EdgeId> + '_ {
        self.list(within, Elem::Edge, |r| &r.mesh.edges)
            .map(|(within, n)| EdgeId { within, n })
    }

    /// The edge of a handle.
    pub fn edge(&self, id: EdgeId) -> Option<EdgeRef<'_>> {
        let (at, run, edge) = self.entry(id.within, Elem::Edge, id.n, |r| &r.mesh.edges)?;
        Some(EdgeRef {
            model: self,
            within: id.within,
            at,
            run,
            edge,
        })
    }

    /// The face of a handle.
    pub fn face(&self, id: FaceId) -> Option<FaceRef<'_>> {
        let (_, run, face) = self.entry(id.within, Elem::Face, id.n, |r| &r.mesh.faces)?;
        Some(FaceRef {
            model: self,
            within: id.within,
            mesh: &run.mesh,
            face,
        })
    }

    /// The curves and arcs of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn curves(&self, within: Entities) -> impl Iterator<Item = CurveId> + '_ {
        self.list(within, Elem::Curve, |r| &r.curves)
            .map(|(within, n)| CurveId { within, n })
    }

    /// The curve of a handle.
    pub fn curve(&self, id: CurveId) -> Option<CurveRef<'_>> {
        let (position, _, curve) = self.entry(id.within, Elem::Curve, id.n, |r| &r.curves)?;
        Some(CurveRef {
            model: self,
            within: id.within,
            position,
            curve,
        })
    }

    /// The section planes of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn section_planes(&self, within: Entities) -> impl Iterator<Item = SectionPlaneId> + '_ {
        self.list(within, Elem::SectionPlane, |r| &r.sections)
            .map(|(within, n)| SectionPlaneId { within, n })
    }

    /// The section plane of a handle.
    pub fn section_plane(&self, id: SectionPlaneId) -> Option<SectionPlaneRef<'_>> {
        let (_, _, plane) = self.entry(id.within, Elem::SectionPlane, id.n, |r| &r.sections)?;
        Some(SectionPlaneRef { model: self, plane })
    }

    /// The section plane that cuts a container's entities, when one does.
    pub fn active_section_plane(&self, within: Entities) -> Option<SectionPlaneId> {
        let run = self.run(within)?;
        // Id 0 names nothing.
        let pid = run.active_section.filter(|&p| p != 0)?;
        let at = run.sections.iter().position(|s| s.pid == pid)?;
        let within = Container::of(within);
        let n = self.tables.elements.id(within, Elem::SectionPlane, at);
        Some(SectionPlaneId { within, n })
    }

    /// The guide points of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn guide_points(&self, within: Entities) -> impl Iterator<Item = GuidePointId> + '_ {
        self.list(within, Elem::GuidePoint, |r| &r.guide_points)
            .map(|(within, n)| GuidePointId { within, n })
    }

    /// The guide point of a handle.
    pub fn guide_point(&self, id: GuidePointId) -> Option<GuidePointRef<'_>> {
        let (_, _, point) = self.entry(id.within, Elem::GuidePoint, id.n, |r| &r.guide_points)?;
        Some(GuidePointRef { model: self, point })
    }

    /// The 3D polylines of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn polylines(&self, within: Entities) -> impl Iterator<Item = PolylineId> + '_ {
        self.list(within, Elem::Polyline, |r| &r.polylines)
            .map(|(within, n)| PolylineId { within, n })
    }

    /// The polyline of a handle.
    pub fn polyline(&self, id: PolylineId) -> Option<PolylineRef<'_>> {
        let (_, _, line) = self.entry(id.within, Elem::Polyline, id.n, |r| &r.polylines)?;
        Some(PolylineRef { model: self, line })
    }

    /// The texture coordinates `material` would have on a side of a face,
    /// placed as the face places it. `None` for a material with no texture
    /// or no applied size, for a removed face or material, and for a
    /// placement that cannot be inverted.
    pub fn uv_map(&self, face: FaceId, side: Side, material: MaterialId) -> Option<UvMap> {
        let at = self.tables.materials.position(material.0)?;
        let Material::Textured {
            applied_size_in: Some((w, h)),
            ..
        } = self.raw.materials.get(at)?
        else {
            return None;
        };
        self.uv_map_at(face, side, (*w, *h))
    }

    /// As [`uv_map`](Self::uv_map), with the texture's size given instead
    /// of taken from a material. `size` is width and height in inches; a
    /// size that is not finite or not above zero gives `None`.
    pub fn uv_map_sized(&self, face: FaceId, side: Side, size: [f64; 2]) -> Option<UvMap> {
        if !size.iter().all(|s| s.is_finite()) {
            return None;
        }
        self.uv_map_at(face, side, (size[0], size[1]))
    }

    /// The map at a size above zero, `None` for any other. An infinite size
    /// is not refused here: `uv_map` gives a map for a material whose stored
    /// size is infinite, and `uv_map_sized` refuses one before it calls.
    fn uv_map_at(&self, face: FaceId, side: Side, (w, h): (f64, f64)) -> Option<UvMap> {
        if !(w > 0.0 && h > 0.0) {
            return None;
        }
        let face = self.face(face)?.face;
        face.uv_xform(side, (w, h)).map(UvMap)
    }
}

/// The texture coordinates of one side of a face.
#[derive(Debug, Clone)]
pub struct UvMap(UvXform);

impl UvMap {
    /// The UV pair at a point of the face's plane, in inches in the face's
    /// container.
    pub fn apply(&self, point: [f64; 3]) -> [f64; 2] {
        self.0.apply_in(point)
    }
}

/// The inches of the vertex at `position`; zero where a hand-built model
/// names a vertex it does not hold.
fn point_of(mesh: &Mesh, position: usize) -> [f64; 3] {
    if position < mesh.vertices.len() {
        mesh.inches_of(position, inch_v)
    } else {
        [0.0; 3]
    }
}

/// A vertex of a mesh.
#[derive(Clone, Copy)]
pub struct VertexRef<'a> {
    mesh: &'a Mesh,
    position: usize,
}

impl VertexRef<'_> {
    /// Where the vertex is, in inches.
    pub fn point(&self) -> [f64; 3] {
        point_of(self.mesh, self.position)
    }

    /// The persistent id; 0 when the file gives none.
    pub fn persistent_id(&self) -> u32 {
        let pids = &self.mesh.vertex_pids;
        pids.get(self.position).copied().unwrap_or(0)
    }
}

/// An edge of a mesh.
#[derive(Clone, Copy)]
pub struct EdgeRef<'a> {
    model: &'a Model,
    within: Container,
    /// The place in the run's edges.
    at: usize,
    run: &'a GeometryRun,
    edge: &'a MeshEdge,
}

drawn!(EdgeRef, edge);

impl<'a> EdgeRef<'a> {
    /// The two vertices the edge joins.
    pub fn ends(&self) -> [VertexId; 2] {
        [self.edge.v0, self.edge.v1].map(|v| self.model.vertex_at(self.within, v as usize))
    }

    /// The curve or arc the edge belongs to.
    pub fn curve(&self) -> Option<CurveId> {
        let at = self.edge.curve? as usize;
        if at >= self.run.curves.len() {
            return None;
        }
        let n = self.model.tables.elements.id(self.within, Elem::Curve, at);
        Some(CurveId {
            within: self.within,
            n,
        })
    }

    /// Whether the edge is soft.
    pub fn soft(&self) -> bool {
        self.edge.soft
    }

    /// Whether the edge is smooth.
    pub fn smooth(&self) -> bool {
        self.edge.smooth
    }

    /// The material painted on the edge.
    pub fn material(&self) -> Option<MaterialId> {
        self.model.material_of_slot(self.edge.material.unwrap_or(0))
    }

    /// The texture placements the edge holds, in file order. SketchUp
    /// stores some on edges; what it does with them is not established.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn textures(&self) -> &'a [FaceTexture] {
        let all = &self.model.raw.edge_textures;
        if all.is_empty() {
            return &[];
        }
        let run = self.model.tables.run(self.within.entities());
        let held = run.and_then(|r| all.get(&crate::Owner::Edge(r, self.at)));
        held.map_or(&[], Vec::as_slice)
    }
}

/// A face of a mesh.
#[derive(Clone, Copy)]
pub struct FaceRef<'a> {
    model: &'a Model,
    within: Container,
    mesh: &'a Mesh,
    face: &'a MeshFace,
}

drawn!(FaceRef, face);

impl<'a> FaceRef<'a> {
    fn ring(&self, ring: &'a [u32]) -> Loop<'a> {
        Loop {
            model: self.model,
            within: self.within,
            mesh: self.mesh,
            ring,
        }
    }

    /// The outer loop, counter-clockwise about the normal. One a file stores
    /// the other way is given as stored, and `Model::validate` reports it as
    /// `NormalDisagrees`.
    pub fn outer(&self) -> Loop<'a> {
        self.ring(&self.face.outer)
    }

    /// The loops of the holes, each clockwise about the normal, as the file
    /// stores them and SketchUp gives them.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn holes(&self) -> impl Iterator<Item = Loop<'a>> + 'a {
        let face = *self;
        face.face.holes.iter().map(move |h| face.ring(h))
    }

    /// The unit normal of the front side.
    pub fn normal(&self) -> [f64; 3] {
        self.face.normal
    }

    /// The material of the front side.
    pub fn front_material(&self) -> Option<MaterialId> {
        let slot = self.face.front_material.unwrap_or(0);
        self.model.material_of_slot(slot)
    }

    /// The material of the back side.
    pub fn back_material(&self) -> Option<MaterialId> {
        let slot = self.face.back_material.unwrap_or(0);
        self.model.material_of_slot(slot)
    }

    /// How the textures are placed: the first of
    /// [`textures`](Self::textures); `None` for an unpositioned face.
    pub fn texture(&self) -> Option<&'a FaceTexture> {
        self.face.textures.first()
    }

    /// Every texture placement the face holds, in file order. Most faces
    /// hold one or none; which of several SketchUp applies is not
    /// established.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn textures(&self) -> &'a [FaceTexture] {
        &self.face.textures
    }
}

/// A loop of a face: its vertices in order.
#[derive(Clone, Copy)]
pub struct Loop<'a> {
    model: &'a Model,
    within: Container,
    mesh: &'a Mesh,
    ring: &'a [u32],
}

impl<'a> Loop<'a> {
    /// The number of vertices.
    pub fn len(&self) -> usize {
        self.ring.len()
    }

    /// Whether the loop has no vertex.
    pub fn is_empty(&self) -> bool {
        self.ring.is_empty()
    }

    /// The vertices, in order.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn vertices(&self) -> impl Iterator<Item = VertexId> + 'a {
        let (model, within) = (self.model, self.within);
        self.ring
            .iter()
            .map(move |&v| model.vertex_at(within, v as usize))
    }

    /// Where the vertices are, in inches.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn points(&self) -> impl Iterator<Item = [f64; 3]> + 'a {
        let mesh = self.mesh;
        self.ring.iter().map(move |&v| point_of(mesh, v as usize))
    }
}

/// A curve or arc: a run of edges drawn as one.
#[derive(Clone, Copy)]
pub struct CurveRef<'a> {
    model: &'a Model,
    within: Container,
    position: usize,
    curve: &'a Curve,
}

impl CurveRef<'_> {
    /// The persistent id; 0 when the file gives none.
    pub fn persistent_id(&self) -> u32 {
        self.curve.pid
    }

    /// The member edges, in chain order from the curve's first end: the
    /// one the file names, else for a plain open curve the chain end
    /// reached through the start vertex of the member stored first, for a
    /// plain closed curve that member, and for an arc the edge at its
    /// start angle. A closed curve runs from there away from its last
    /// edge. Edges off that chain follow in file order.
    pub fn edges(&self) -> Vec<EdgeId> {
        let Some(run) = self.model.tables.run(self.within.entities()) else {
            return Vec::new();
        };
        let Some(held) = self.model.raw.geometry.get(run) else {
            return Vec::new();
        };
        let members = self.model.raw.curve_edges(run, self.position);
        let named = self.model.raw.carried.entity_order().curve_first_ends(
            run,
            self.position,
            &held.mesh.edges,
        );
        chain_order(members, self.curve.arc.as_ref(), &held.mesh, named)
            .into_iter()
            .map(|at| self.model.edge_at(self.within, at))
            .collect()
    }

    /// The geometry of an arc; `None` for a plain curve.
    pub fn arc(&self) -> Option<CurveArc> {
        self.curve.arc.as_ref().map(CurveArc::of)
    }
}

/// A curve's edges as (place among the members, vertex ids), which is
/// how [`crate::stream_file::ends_of`] takes them, and the members at
/// each vertex.
#[allow(clippy::type_complexity)]
// bound: `members` are places of edges of the mesh, of which there are
// fewer than `u32::MAX`, and `v` holds two ends.
#[allow(clippy::indexing_slicing, clippy::cast_possible_truncation)]
fn held_by(
    members: &[usize],
    mesh: &crate::Mesh,
) -> (Vec<(u32, [u32; 2])>, HashMap<u32, Vec<usize>>) {
    let held: Vec<(u32, [u32; 2])> = (members.iter().enumerate())
        .map(|(k, &at)| (k as u32, [mesh.edges[at].v0, mesh.edges[at].v1]))
        .collect();
    let mut at_vertex: HashMap<u32, Vec<usize>> = HashMap::new();
    for (k, (_, v)) in held.iter().enumerate() {
        at_vertex.entry(v[0]).or_default().push(k);
        if v[1] != v[0] {
            at_vertex.entry(v[1]).or_default().push(k);
        }
    }
    (held, at_vertex)
}

/// The first and last edge of a curve whose file names none, by the rule
/// of [`crate::stream_file::curve_ends`]: what [`CurveRef::edges`] starts
/// from and what the 2021+ writer names (§16.4). `members` are the places
/// of its edges in file order; `None` for a curve without any.
///
/// An arc whose frame is off its chain can put the start or end angle
/// inside an open one; the plain chain rule names the ends then. On a chain that is
/// not simple its ends can be inside the chain too.
pub(crate) fn computed_ends(
    members: &[usize],
    arc: Option<&crate::Arc>,
    mesh: &crate::Mesh,
) -> Option<(usize, usize)> {
    if members.is_empty() {
        return None;
    }
    let (held, at_vertex) = held_by(members, mesh);
    let closed = at_vertex.values().all(|on| on.len() != 1);
    let points = (held.iter())
        .flat_map(|(_, v)| *v)
        .map(|v| Some((v, *mesh.vertices.get(v as usize)?)))
        .collect::<Option<_>>()?;
    // As the file's 14 f64; the rule holds in any unit of length.
    let params = arc.map(|a| {
        let mut p = [0.0; 14];
        p[0..3].copy_from_slice(&a.center_m);
        p[3..6].copy_from_slice(&a.normal);
        p[6..9].copy_from_slice(&a.x_axis_m);
        p[9] = a.start_rad;
        p[10] = a.end_rad;
        p[11..14].copy_from_slice(&a.y_axis_m);
        p
    });
    let (mut first, mut last) = crate::stream_file::ends_of(&held, params.as_ref(), &points);
    let end = |v: &u32| at_vertex.get(v).is_some_and(|on| on.len() == 1);
    let at_end = |k: u32| (held.get(k as usize)).is_some_and(|h| h.1.iter().any(end));
    if !closed && !(at_end(first) && at_end(last)) {
        (first, last) = crate::stream_file::chain_ends(&held);
    }
    Some((*members.get(first as usize)?, *members.get(last as usize)?))
}

/// Whether the edge at `edge` can be the first of the curve whose edges
/// are at `members`: any member of a closed curve, a member at a chain
/// end of an open one. A first edge a file names is taken only then, by
/// [`CurveRef::edges`] and, for the pointers of a release before 4, by
/// the 2021+ writer.
pub(crate) fn can_start(members: &[usize], edge: usize, mesh: &crate::Mesh) -> bool {
    let (held, at_vertex) = held_by(members, mesh);
    members.binary_search(&edge).is_ok_and(|k| {
        let end = |v: &u32| at_vertex.get(v).is_some_and(|on| on.len() == 1);
        at_vertex.values().all(|on| on.len() != 1)
            || held.get(k).is_some_and(|h| h.1.iter().any(end))
    })
}

/// The first and last edge a writer names for the curve whose edges are
/// at `members`, where the file names `named` and
/// [`CurveRef::edges`] takes its first: the pair itself where both can be
/// the curve's ends, else the ends of the order the getter gives, so that
/// the file written reads in that order. `None` where the getter does not
/// take the named first edge.
pub(crate) fn kept_ends(
    members: &[usize],
    arc: Option<&crate::Arc>,
    mesh: &crate::Mesh,
    named: [usize; 2],
) -> Option<(usize, usize)> {
    let [first, last] = named;
    if !can_start(members, first, mesh) {
        return None;
    }
    // Two edges of the curve, at its two chain ends or, on a closed
    // curve, neighbors.
    let ends = |e: usize| mesh.edges.get(e).map(|e| [e.v0, e.v1]);
    let fits = members.len() == 1
        || first != last
            && can_start(members, last, mesh)
            && (!is_closed(members, mesh)
                || (ends(first).zip(ends(last)))
                    .is_some_and(|(a, b)| a.iter().any(|v| b.contains(v))));
    if fits {
        return Some((first, last));
    }
    let order = chain_order(members, arc, mesh, Some(named));
    Some((*order.first()?, *order.last()?))
}

fn is_closed(members: &[usize], mesh: &crate::Mesh) -> bool {
    let (_, at_vertex) = held_by(members, mesh);
    at_vertex.values().all(|on| on.len() != 1)
}

/// The places of a curve's edges in chain order ([`CurveRef::edges`]).
/// `members` are the places in file order; `named` the first and last
/// edge the file names. Named ends that do not fit the chain (a first
/// edge inside an open one) give way to the rule.
fn chain_order(
    members: &[usize],
    arc: Option<&crate::Arc>,
    mesh: &crate::Mesh,
    named: Option<[usize; 2]>,
) -> Vec<usize> {
    if members.len() < 2 {
        return members.to_vec();
    }
    let (held, at_vertex) = held_by(members, mesh);
    let place = |edge: usize| members.binary_search(&edge).ok();
    let named = named
        .filter(|&[a, _]| can_start(members, a, mesh))
        .and_then(|[a, z]| Some((place(a)?, place(z)?)));
    let Some((first, last)) = named.or_else(|| {
        let (a, z) = computed_ends(members, arc, mesh)?;
        Some((place(a)?, place(z)?))
    }) else {
        return members.to_vec();
    };
    // The side of the first edge to leave by: away from a chain end, and
    // on a closed curve away from the last edge.
    let Some(&(_, [v0, v1])) = held.get(first) else {
        return members.to_vec();
    };
    // The chains name every end, so a missing vertex is broken: keep the order.
    let (Some(at0), Some(at1)) = (at_vertex.get(&v0), at_vertex.get(&v1)) else {
        return members.to_vec();
    };
    let alone = |incident: &[usize]| incident.len() == 1;
    let to_last = |incident: &[usize]| incident.iter().any(|&k| k != first && k == last);
    let mut at = if alone(at0) {
        v1
    } else if alone(at1) || (to_last(at1) && !to_last(at0)) {
        v0
    } else {
        v1
    };
    let mut used = vec![false; held.len()];
    let mut untaken = crate::stream_file::Untaken::default();
    let mut order = Vec::with_capacity(held.len());
    let mut next = Some(first);
    while let Some(k) = next {
        let (Some(taken), Some(&member)) = (used.get_mut(k), members.get(k)) else {
            return members.to_vec();
        };
        *taken = true;
        order.push(member);
        let Some(incident) = at_vertex.get(&at) else {
            return members.to_vec();
        };
        next = untaken.at(at, incident, &used);
        if let Some(&(_, v)) = next.and_then(|i| held.get(i)) {
            at = if v[0] == at { v[1] } else { v[0] };
        }
    }
    let left = members.iter().zip(&used).filter(|(_, &taken)| !taken);
    order.extend(left.map(|(&member, _)| member));
    order
}

/// A section plane.
#[derive(Clone, Copy)]
pub struct SectionPlaneRef<'a> {
    model: &'a Model,
    plane: &'a SectionPlane,
}

drawn!(SectionPlaneRef, plane);

impl<'a> SectionPlaneRef<'a> {
    /// The plane `[a, b, c, d]`: a unit normal and the offset in inches, a
    /// point being on it when `a x + b y + c z + d = 0`.
    pub fn plane(&self) -> [f64; 4] {
        self.plane.plane
    }

    /// The name; empty in releases before 2018.
    pub fn name(&self) -> &'a str {
        &self.plane.name
    }

    /// The symbol shown on the plane; empty in releases before 2018.
    pub fn symbol(&self) -> &'a str {
        &self.plane.symbol
    }

    /// The material.
    pub fn material(&self) -> Option<MaterialId> {
        self.model
            .material_of_slot(self.plane.material.unwrap_or(0))
    }

    /// The hatch pattern of the cut.
    pub fn hatch(&self) -> Option<HatchPatternId> {
        let id = self.model.tables.hatch_patterns.id(self.plane.hatch?)?;
        Some(HatchPatternId(id))
    }
}

/// A guide point.
#[derive(Clone, Copy)]
pub struct GuidePointRef<'a> {
    model: &'a Model,
    point: &'a GuidePoint,
}

drawn!(GuidePointRef, point);

impl GuidePointRef<'_> {
    /// Where the point is, in inches.
    pub fn point(&self) -> [f64; 3] {
        self.point.point_in()
    }

    /// Where it was measured from, in inches.
    pub fn anchor(&self) -> [f64; 3] {
        self.point.anchor_in()
    }

    /// The material.
    pub fn material(&self) -> Option<MaterialId> {
        self.model
            .material_of_slot(self.point.material.unwrap_or(0))
    }
}

/// A 3D polyline.
#[derive(Clone, Copy)]
pub struct PolylineRef<'a> {
    model: &'a Model,
    line: &'a Polyline,
}

drawn!(PolylineRef, line);

impl PolylineRef<'_> {
    /// The points of the chain, in inches.
    pub fn points(&self) -> Vec<[f64; 3]> {
        self.line.twin.inches_of(&self.line.points_m, inch)
    }

    /// The material.
    pub fn material(&self) -> Option<MaterialId> {
        self.model.material_of_slot(self.line.material.unwrap_or(0))
    }
}

view_debug!(VertexRef,
    "persistent_id": |v| v.persistent_id(),
    "point": |v| v.point(),
);
view_debug!(EdgeRef,
    "persistent_id": |v| v.persistent_id(),
    "ends": |v| v.ends(),
);
view_debug!(FaceRef,
    "persistent_id": |v| v.persistent_id(),
    "normal": |v| v.normal(),
);
view_debug!(Loop, "vertices": |v| v.len());
view_debug!(CurveRef,
    "persistent_id": |v| v.persistent_id(),
    "arc": |v| v.arc().is_some(),
);
view_debug!(SectionPlaneRef,
    "persistent_id": |v| v.persistent_id(),
    "name": |v| v.name(),
    "plane": |v| v.plane(),
);
view_debug!(GuidePointRef,
    "persistent_id": |v| v.persistent_id(),
    "point": |v| v.point(),
);
view_debug!(PolylineRef, "persistent_id": |v| v.persistent_id());

/// The layer a data struct holds for a raw layer slot: `None` is the
/// default layer.
pub(crate) fn data_layer(model: &Model, layer: LayerId) -> Option<LayerId> {
    (layer != model.default_layer()).then_some(layer)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use super::{chain_order, computed_ends};
    use crate::Model;

    type Point = [i64; 3];
    type Edge = [Point; 2];

    /// An edge by where its ends are, to a micrometre.
    fn placed(model: &Model, run: usize, edge: usize) -> Edge {
        let mesh = &model.raw.geometry[run].mesh;
        let e = &mesh.edges[edge];
        let mut ends =
            [e.v0, e.v1].map(|v| mesh.vertices[v as usize].map(|x| (x * 1e6).round() as i64));
        ends.sort_unstable();
        ends
    }

    /// Each 2017 file that has a 2026 twin, with the twin.
    fn twins() -> Vec<(std::path::PathBuf, std::path::PathBuf)> {
        let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        let mut pairs: Vec<_> = std::fs::read_dir(corpus.join("2026"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "skp"))
            .map(|twin| {
                (
                    corpus.join("2017").join(twin.file_name().unwrap()),
                    twin.clone(),
                )
            })
            .filter(|(original, _)| original.exists())
            .collect();
        // The web app's conversion kept beside the 2027 files.
        pairs.push((
            corpus.join("2017/attr-nested.skp"),
            corpus.join("2027/attr-nested.skp"),
        ));
        pairs.push((
            corpus.join("third-party/theater-2017.skp"),
            corpus.join("third-party/theater-2026.skp"),
        ));
        pairs
    }

    /// The first and last edge of every curve, by its member edges:
    /// the ones the file names when `stored`, else the ones computed.
    fn ends(model: &Model, stored: bool, file: &Path) -> BTreeMap<Vec<Edge>, Vec<[Edge; 2]>> {
        let mut out: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (run, held) in model.raw.geometry.iter().enumerate() {
            for (k, curve) in held.curves.iter().enumerate() {
                let members = model.raw.curve_edges(run, k);
                if members.is_empty() {
                    continue;
                }
                let [first, last] = if stored {
                    let order = model.raw.carried.entity_order();
                    order
                        .curve_ends(Some(run), k, &held.mesh.edges)
                        .unwrap_or_else(|| panic!("{file:?}: a curve without stored ends"))
                } else {
                    let order = chain_order(members, curve.arc.as_ref(), &held.mesh, None);
                    [order[0], order[order.len() - 1]]
                };
                let mut key: Vec<Edge> = members.iter().map(|&e| placed(model, run, e)).collect();
                key.sort_unstable();
                // A circle's last edge is the other neighbor of its first.
                out.entry(key)
                    .or_default()
                    .push([placed(model, run, first), placed(model, run, last)]);
            }
        }
        out.values_mut().for_each(|v| v.sort_unstable());
        out
    }

    #[test]
    fn a_closed_curve_runs_away_from_the_last_edge_it_is_named() {
        let edge = |v0, v1| crate::MeshEdge {
            v0,
            v1,
            curve: Some(0),
            ..Default::default()
        };
        let mesh = crate::Mesh {
            vertices: vec![[0.0; 3]; 4],
            edges: vec![edge(0, 1), edge(1, 2), edge(2, 3), edge(3, 0)],
            ..Default::default()
        };
        let order = |named| chain_order(&[0, 1, 2, 3], None, &mesh, named);
        assert_eq!(order(None), [0, 1, 2, 3]);
        assert_eq!(order(Some([0, 1])), [0, 3, 2, 1]);
        assert_eq!(order(Some([2, 1])), [2, 3, 0, 1]);
    }

    /// The 2021+ writer's `0x4a3b` and `0x4a3c` of a 2017 file name the
    /// edges its twin, saved by SketchUp, names.
    #[test]
    fn a_2017_file_written_as_the_latest_release_names_the_ends_its_twin_names() {
        let (mut curves, mut wrong) = (0, Vec::new());
        for (original, twin) in twins() {
            let bytes = Model::read(&original)
                .unwrap()
                .to_bytes(&crate::WriteOptions::new())
                .unwrap()
                .bytes;
            let want = ends(&Model::read(&twin).unwrap(), true, &twin);
            let got = ends(&Model::parse(&bytes).unwrap(), true, &original);
            for (members, stored) in &want {
                curves += stored.len();
                if got.get(members) != Some(stored) {
                    wrong.push((original.clone(), members.len()));
                }
            }
            assert_eq!(got.len(), want.len(), "{twin:?}");
        }
        assert!(curves > 0);
        assert!(wrong.is_empty(), "{} of {curves}: {wrong:?}", wrong.len());
    }

    /// The members of each curve of a file, with the first and last edge
    /// `edges()` lists.
    fn listed(bytes: &[u8]) -> Vec<(Vec<Edge>, [Edge; 2])> {
        let model = Model::parse(bytes).unwrap();
        let mut out = Vec::new();
        let containers = std::iter::once(crate::Entities::Root).chain(
            model
                .definitions()
                .map(|d| model.definition(d).unwrap().entities()),
        );
        for within in containers {
            for c in model.curves(within) {
                let order: Vec<Edge> = (model.curve(c).unwrap().edges().into_iter())
                    .map(|e| {
                        let mut ends = model
                            .edge(e)
                            .unwrap()
                            .ends()
                            .map(|v| model.point(v).unwrap().map(|x| (x * 1e6).round() as i64));
                        ends.sort_unstable();
                        ends
                    })
                    .collect();
                let mut members = order.clone();
                members.sort_unstable();
                out.push((members, [order[0], order[order.len() - 1]]));
            }
        }
        out.sort_unstable();
        out
    }

    /// `corpus/3/render-aa-off.skp` with the two edge pointers of one
    /// plain curve replaced by what `pick` gives from the pointers and the
    /// curve's members as (id, vertex ids).
    fn repointed(
        pick: impl Fn([u32; 2], &[(u32, [u32; 2])]) -> Option<[u32; 2]>,
    ) -> (Vec<u8>, Vec<u8>) {
        use crate::stream_file::{flatten, write_flat_slots, Body, File17, Ptr};

        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/3/render-aa-off.skp");
        let data = std::fs::read(&p).unwrap();
        let mut f = File17::read(&data).unwrap();
        let mut table = flatten(&mut f);
        let mut on: BTreeMap<u32, Vec<(u32, [u32; 2])>> = BTreeMap::new();
        for (&id, b) in table.iter() {
            if let Body::Edge(e) = b {
                if let (Some(c), Some(v0), Some(v1)) = (e.curve.id(), e.v0.id(), e.v1.id()) {
                    on.entry(c).or_default().push((id, [v0, v1]));
                }
            }
        }
        let (id, ends) = (on.iter_mut())
            .find_map(|(&id, members)| {
                members.sort_unstable();
                let Body::Curve(c) = &table[&id] else {
                    return None;
                };
                let held = [c.ends[0].id()?, c.ends[1].id()?];
                Some((id, pick(held, members)?))
            })
            .expect("a plain curve to repoint");
        let Some(Body::Curve(curve)) = table.get_mut(&id) else {
            unreachable!()
        };
        curve.ends = ends.map(Ptr::Ref);
        (data, write_flat_slots(&f, table).unwrap().0)
    }

    fn latest(bytes: &[u8]) -> Vec<u8> {
        Model::parse(bytes)
            .unwrap()
            .to_bytes(&crate::WriteOptions::new())
            .unwrap()
            .bytes
    }

    /// A release before 4 names two edges in each curve (§14); a file
    /// that names them the other way round is read the other way round,
    /// and a write as the latest release keeps that order.
    #[test]
    fn a_release_3_curve_starts_at_the_edge_its_pointers_name() {
        // A curve of one edge names it twice.
        let (data, swapped) = repointed(|[a, z], _| (a != z).then_some([z, a]));
        let (before, after) = (listed(&data), listed(&swapped));
        assert_eq!(before.len(), after.len());
        let changed: Vec<_> = (before.iter().zip(&after))
            .filter(|(a, b)| a != b)
            .collect();
        let [(a, b)] = changed[..] else {
            panic!("{} curves changed", changed.len());
        };
        // It now runs from the edge it named last.
        assert_eq!(a.0, b.0);
        assert_eq!(b.1, [a.1[1], a.1[0]]);
        assert_eq!(listed(&latest(&swapped)), after);
    }

    /// Pointers to edges inside an open curve are not read as its ends,
    /// and a write does not name them.
    #[test]
    fn a_release_3_curve_pointing_inside_its_chain_is_written_with_its_ends() {
        let (_, patched) = repointed(|_, members| {
            let shared = |v: u32| members.iter().filter(|m| m.1.contains(&v)).count() > 1;
            let mut inside = members.iter().filter(|m| m.1.into_iter().all(shared));
            let (a, z) = (inside.next()?, inside.next()?);
            // A closed curve has no end to be inside of.
            let open = members.iter().any(|m| !m.1.into_iter().all(shared));
            open.then_some([a.0, z.0])
        });
        let file = Path::new("repointed");
        let want = ends(&Model::parse(&patched).unwrap(), false, file);
        let got = ends(&Model::parse(&latest(&patched)).unwrap(), true, file);
        assert_eq!(got, want);
    }

    /// The first and last edge each curve's record names in `bytes`, and
    /// whether each pair is what a curve of that chain can name: two chain
    /// ends of an open one, two neighbors of a closed one.
    fn named_fit(bytes: &[u8]) -> Vec<bool> {
        let model = Model::parse(bytes).unwrap();
        let mut out = Vec::new();
        for (run, held) in model.raw.geometry.iter().enumerate() {
            for k in 0..held.curves.len() {
                let members = model.raw.curve_edges(run, k);
                let order = model.raw.carried.entity_order();
                let Some([a, z]) = order.curve_first_ends(run, k, &held.mesh.edges) else {
                    continue;
                };
                let ends = |e: usize| [held.mesh.edges[e].v0, held.mesh.edges[e].v1];
                let on = |v: u32| members.iter().filter(|&&e| ends(e).contains(&v)).count();
                let open = members
                    .iter()
                    .any(|&e| ends(e).into_iter().any(|v| on(v) == 1));
                let at_end = |e: usize| ends(e).into_iter().any(|v| on(v) == 1);
                let meet = ends(a).into_iter().any(|v| ends(z).contains(&v));
                out.push(
                    (a != z || members.len() == 1)
                        && if open { at_end(a) && at_end(z) } else { meet },
                );
            }
        }
        out
    }

    fn written_as(bytes: &[u8], release: crate::Release) -> Vec<u8> {
        Model::parse(bytes)
            .unwrap()
            .to_bytes(&crate::WriteOptions::new().release(release))
            .unwrap()
            .bytes
    }

    /// An edit that opens a closed curve leaves the ends the file named
    /// inside the chain; a write names the chain's ends.
    #[test]
    fn a_curve_opened_by_an_edit_is_written_with_its_chain_ends() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2026/circle.skp");
        let mut model = Model::read(&p).unwrap();
        let curve = model.curves(crate::Entities::Root).next().unwrap();
        let edge = model.curve(curve).unwrap().edges()[5];
        model.remove_edge(edge).unwrap();
        let bytes = model.to_bytes(&crate::WriteOptions::new()).unwrap().bytes;
        let fit = named_fit(&bytes);
        assert!(!fit.is_empty());
        assert!(fit.iter().all(|&x| x), "{fit:?}");
        let order = |m: &Model| {
            let c = m.curves(crate::Entities::Root).next().unwrap();
            (m.curve(c).unwrap().edges().into_iter())
                .map(|e| m.edge(e).unwrap().persistent_id())
                .collect::<Vec<_>>()
        };
        assert_eq!(order(&Model::parse(&bytes).unwrap()), order(&model));
    }

    /// One pointer of a release before 4 at a chain end and the other
    /// inside, or both at one edge: a write names two ends of the chain
    /// and keeps the order, in either container.
    #[test]
    fn a_release_3_curve_with_one_bad_pointer_is_written_with_its_ends() {
        let inside = |held: [u32; 2], members: &[(u32, [u32; 2])]| {
            let shared = |v: u32| members.iter().filter(|m| m.1.contains(&v)).count() > 1;
            let open = members.iter().any(|m| !m.1.into_iter().all(shared));
            let inner = members.iter().find(|m| m.1.into_iter().all(shared))?;
            open.then_some([held[0], inner.0])
        };
        let twice = |held: [u32; 2], _: &[(u32, [u32; 2])]| {
            (held[0] != held[1]).then_some([held[0], held[0]])
        };
        for patched in [repointed(inside).1, repointed(twice).1] {
            let want = listed(&patched);
            for release in [crate::Release::LATEST, crate::Release::R3] {
                let bytes = written_as(&patched, release);
                let fit = named_fit(&bytes);
                assert!(fit.iter().all(|&x| x), "{release}: {fit:?}");
                assert_eq!(listed(&bytes), want, "{release}");
            }
        }
    }

    /// The pointers read from a release before 4 are the ones written
    /// back, so the file written reads in the same order.
    #[test]
    fn named_curve_ends_are_written_as_release_3() {
        let (_, swapped) = repointed(|[a, z], _| (a != z).then_some([z, a]));
        let want = listed(&swapped);
        assert_eq!(listed(&written_as(&swapped, crate::Release::R3)), want);
    }

    /// A curve that passes through one vertex many times: petals of two
    /// edges each on one hub. The walk takes time linear in its edges.
    #[test]
    fn a_curve_through_one_vertex_many_times_is_walked_in_linear_time() {
        const PETALS: u32 = 300_000;
        let edge = |v0, v1| crate::MeshEdge {
            v0,
            v1,
            curve: Some(0),
            ..Default::default()
        };
        // Hub 0; petal p is hub - (p + 1) - hub.
        let mesh = crate::Mesh {
            vertices: vec![[0.0; 3]; PETALS as usize + 1],
            edges: (1..=PETALS)
                .flat_map(|p| [edge(0, p), edge(p, 0)])
                .collect(),
            ..Default::default()
        };
        let members: Vec<usize> = (0..2 * PETALS as usize).collect();
        let started = std::time::Instant::now();
        let order = chain_order(&members, None, &mesh, Some([0, 1]));
        let elapsed = started.elapsed();
        // From the first petal's second end back to the hub, then each
        // other petal in file order.
        let mut want = vec![0, 1];
        want.extend(2..members.len());
        assert_eq!(order.len(), want.len());
        println!("{} edges in {elapsed:?}", members.len());
        assert!(elapsed.as_secs() < 5, "{elapsed:?}");
        assert_eq!(order, want);

        // A tail on the hub makes the chain open, so the rule walks it.
        let mut mesh = mesh;
        mesh.vertices.push([0.0; 3]);
        mesh.edges.insert(0, edge(PETALS + 1, 0));
        let members: Vec<usize> = (0..mesh.edges.len()).collect();
        let started = std::time::Instant::now();
        let ends = computed_ends(&members, None, &mesh);
        let elapsed = started.elapsed();
        println!("ends of {} edges in {elapsed:?}", members.len());
        assert!(elapsed.as_secs() < 5, "{elapsed:?}");
        assert_eq!(ends, Some((0, members.len() - 1)));
    }

    /// An arc whose sweep wraps beside the far end of its chain places one
    /// end on a chain end and the other inside: the chain's ends are
    /// named then.
    #[test]
    fn an_arc_with_one_end_inside_its_chain_takes_the_chain_ends() {
        let at = |k: u32| {
            let t = f64::from(k) * std::f64::consts::FRAC_PI_4;
            [t.cos(), t.sin(), 0.0]
        };
        let mesh = crate::Mesh {
            vertices: (0..5).map(at).collect(),
            edges: (0..4)
                .map(|k| crate::MeshEdge {
                    v0: k,
                    v1: k + 1,
                    curve: Some(0),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let arc = crate::Arc {
            x_axis_m: [1.0, 0.0, 0.0],
            y_axis_m: [0.0, 1.0, 0.0],
            radius_m: 1.0,
            start_rad: -1.6,
            end_rad: 0.6,
            ..Default::default()
        };
        assert_eq!(
            computed_ends(&[0, 1, 2, 3], Some(&arc), &mesh),
            Some((0, 3))
        );
    }

    #[test]
    fn the_order_computed_from_a_2017_file_ends_where_its_2026_twin_says() {
        let read = |p: &Path| Model::read(p).unwrap();
        let (mut curves, mut wrong) = (0, Vec::new());
        for (original, twin) in twins() {
            let want = ends(&read(&twin), true, &twin);
            let got = ends(&read(&original), false, &original);
            for (members, stored) in &want {
                curves += stored.len();
                if got.get(members) != Some(stored) {
                    wrong.push((
                        twin.clone(),
                        members.len(),
                        stored.clone(),
                        got.get(members).cloned(),
                    ));
                }
            }
            assert_eq!(got.len(), want.len(), "{twin:?}");
        }
        assert!(curves > 500, "{curves}");
        assert!(
            wrong.is_empty(),
            "{} of {curves}: {:#?}",
            wrong.len(),
            &wrong[..wrong.len().min(5)]
        );
    }
}
