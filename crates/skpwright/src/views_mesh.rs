//! The views of mesh elements, curves and the other lists of a container:
//! section planes, guide points and polylines.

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

    /// The vertices of a container, in file order.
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

    /// The edges of a container, in file order.
    pub fn edges(&self, within: Entities) -> impl Iterator<Item = EdgeId> + '_ {
        self.list(within, Elem::Edge, |r| &r.mesh.edges)
            .map(|(within, n)| EdgeId { within, n })
    }

    /// The edge of a handle.
    pub fn edge(&self, id: EdgeId) -> Option<EdgeRef<'_>> {
        let (_, run, edge) = self.entry(id.within, Elem::Edge, id.n, |r| &r.mesh.edges)?;
        Some(EdgeRef {
            model: self,
            within: id.within,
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

    /// The curves and arcs of a container, in file order.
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

    /// The section planes of a container, in file order.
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

    /// The guide points of a container, in file order.
    pub fn guide_points(&self, within: Entities) -> impl Iterator<Item = GuidePointId> + '_ {
        self.list(within, Elem::GuidePoint, |r| &r.guide_points)
            .map(|(within, n)| GuidePointId { within, n })
    }

    /// The guide point of a handle.
    pub fn guide_point(&self, id: GuidePointId) -> Option<GuidePointRef<'_>> {
        let (_, _, point) = self.entry(id.within, Elem::GuidePoint, id.n, |r| &r.guide_points)?;
        Some(GuidePointRef { model: self, point })
    }

    /// The 3D polylines of a container, in file order.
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
        let face = self.face(face)?.face;
        let at = self.tables.materials.position(material.0)?;
        let Material::Textured {
            applied_size_in: Some((w, h)),
            ..
        } = self.raw.materials.get(at)?
        else {
            return None;
        };
        if !(*w > 0.0 && *h > 0.0) {
            return None;
        }
        face.uv_xform(side, (*w, *h)).map(UvMap)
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
    run: &'a GeometryRun,
    edge: &'a MeshEdge,
}

drawn!(EdgeRef, edge);

impl EdgeRef<'_> {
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

    /// The outer loop, counter-clockwise about the normal.
    pub fn outer(&self) -> Loop<'a> {
        self.ring(&self.face.outer)
    }

    /// The loops of the holes, each counter-clockwise about the normal too.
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

    /// How the textures are placed; `None` for an unpositioned face.
    pub fn texture(&self) -> Option<&'a FaceTexture> {
        self.face.texture.as_deref()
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
    pub fn vertices(&self) -> impl Iterator<Item = VertexId> + 'a {
        let (model, within) = (self.model, self.within);
        self.ring
            .iter()
            .map(move |&v| model.vertex_at(within, v as usize))
    }

    /// Where the vertices are, in inches.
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

    /// The member edges, in file order.
    pub fn edges(&self) -> Vec<EdgeId> {
        let Some(run) = self.model.tables.run(self.within.entities()) else {
            return Vec::new();
        };
        let held = self.model.raw.curve_edges(run, self.position).iter();
        held.map(|&at| self.model.edge_at(self.within, at))
            .collect()
    }

    /// The geometry of an arc; `None` for a plain curve.
    pub fn arc(&self) -> Option<CurveArc> {
        self.curve.arc.as_ref().map(CurveArc::of)
    }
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
