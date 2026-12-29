//! Guides, texts and dimensions: their views, their data structs and what
//! texts and dimensions are attached to.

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

use crate::handles::Container;
use crate::index::{Kind, NOT_VERTICES};
use crate::stream_build::inch;
use crate::tables::{Elem, Table};
use crate::views::view_debug;
use crate::views_mesh::{data_layer, drawn};
use crate::{
    CurveArc, DimensionId, EdgeId, Entities, EntityId, FontId, Guide, GuideId, InstanceId, LayerId,
    Leader, MaterialId, Model, RadialDimension, RadialDimensionId, TextId,
};

/// What a text, or an end of a dimension, is attached to.
///
/// `entity` is in the container that `path`, a chain of placements from the
/// annotation's own container down, ends in; an empty path is the
/// annotation's container itself. [`Point`](Self::Point) is in inches. The
/// points of [`OnFace`](Self::OnFace) and [`EdgesMeet`](Self::EdgesMeet)
/// are not: they are the stored numbers, in a unit and frame that are not
/// decoded (§16.25, a candidate).
///
/// An anchor whose entity is removed becomes a [`Point`](Self::Point)
/// where the geometry put it: the vertex, the edge's midpoint, the arc's
/// center, the crossing of the two edges, and for `OnFace` the average of
/// the face's corners, which is a point of the face and not the point the
/// annotation was attached at.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Anchor {
    /// Attached to nothing.
    None,
    /// A point.
    Point([f64; 3]),
    /// A vertex.
    Vertex {
        /// The vertex.
        entity: EntityId,
        /// The placements leading to it.
        path: Vec<InstanceId>,
    },
    /// The midpoint of an edge.
    EdgeMidpoint {
        /// The edge.
        entity: EntityId,
        /// The placements leading to it.
        path: Vec<InstanceId>,
    },
    /// A point on an edge.
    OnEdge {
        /// The edge.
        entity: EntityId,
        /// The placements leading to it.
        path: Vec<InstanceId>,
        /// Where on the edge: a fraction of it, counted from the edge's
        /// first end. A candidate, seen in one sample.
        parameter: f64,
    },
    /// A point on a face.
    OnFace {
        /// The face.
        entity: EntityId,
        /// The placements leading to it.
        path: Vec<InstanceId>,
        /// The point, as stored: its unit and frame are not decoded.
        point: [f64; 3],
    },
    /// Where two edges meet.
    EdgesMeet {
        /// The first edge.
        first: EntityId,
        /// The placements leading to it.
        first_path: Vec<InstanceId>,
        /// The second edge.
        second: EntityId,
        /// The placements leading to it.
        second_path: Vec<InstanceId>,
        /// The point, as stored: its unit and frame are not decoded.
        point: [f64; 3],
    },
    /// The center of an arc.
    ArcCenter {
        /// An entity of the arc.
        entity: EntityId,
        /// The placements leading to it.
        path: Vec<InstanceId>,
    },
    /// An anchor none of the other variants describes: an unknown kind,
    /// one whose entity is not found, or one holding more than its kind
    /// does. It is kept as the file has it.
    Other(OtherAnchor),
}

/// A copy of an anchor that [`Anchor`] does not describe. It can be read
/// back and stored, not built.
#[derive(Debug, Clone, PartialEq)]
pub struct OtherAnchor(pub(crate) crate::settings::Anchor);

/// What a [`GuideRef`] holds besides its point and direction.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct GuideData {
    /// Where the line starts and ends, as parameters along its direction in
    /// inches; -1e30 and 1e30 for a line without ends.
    pub bounds: [f64; 2],
    /// The dash pattern as a 16-bit mask, `0xFFFF` solid.
    pub stipple: u16,
    /// Whether it is hidden.
    pub hidden: bool,
    /// The layer (tag); `None` for the default layer.
    pub layer: Option<LayerId>,
    /// The material.
    pub material: Option<MaterialId>,
    /// Whether it casts shadows.
    pub casts_shadows: bool,
    /// Whether it receives shadows.
    pub receives_shadows: bool,
}

impl Default for GuideData {
    /// A visible, solid guide without ends.
    fn default() -> GuideData {
        let g = Guide::default();
        GuideData {
            bounds: g.bounds,
            stipple: g.stipple,
            hidden: false,
            layer: None,
            material: None,
            casts_shadows: true,
            receives_shadows: true,
        }
    }
}

/// What a [`TextRef`] holds besides its content and anchor.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TextData {
    /// The position of screen text, as fractions of the view.
    pub screen_position: [f64; 2],
    /// The leader's offset: inches for a pushpin leader, screen space for
    /// another.
    pub leader_offset: [f64; 3],
    /// How the text is led to its anchor.
    pub leader: Leader,
    /// 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    pub arrow: u32,
    /// The font.
    pub font: Option<FontId>,
    /// The direction the view looked along when the text was placed.
    pub view_direction: [f64; 3],
    /// Whether the leader is hidden.
    pub leader_hidden: bool,
    /// Whether it is hidden.
    pub hidden: bool,
    /// The layer (tag); `None` for the default layer.
    pub layer: Option<LayerId>,
    /// The material.
    pub material: Option<MaterialId>,
    /// Whether it casts shadows.
    pub casts_shadows: bool,
    /// Whether it receives shadows.
    pub receives_shadows: bool,
}

impl Default for TextData {
    fn default() -> TextData {
        let t = crate::settings::Text::default();
        TextData {
            screen_position: t.screen_position,
            leader_offset: t.leader_offset,
            leader: t.leader,
            arrow: t.arrow,
            font: None,
            view_direction: t.view_direction,
            leader_hidden: false,
            hidden: false,
            layer: None,
            material: None,
            casts_shadows: true,
            receives_shadows: true,
        }
    }
}

/// What a [`DimensionRef`] holds besides its two anchors.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DimensionData {
    /// The text shown instead of the measurement; empty for none.
    pub text_override: String,
    /// The unit normal of the dimension's plane.
    pub normal: [f64; 3],
    /// The x axis of its basis.
    pub x_axis: [f64; 3],
    /// The offset of the dimension line from the measured points, inches.
    pub offset: f64,
    /// 0 above, 1 centered, 3 outside the dimension line.
    pub text_position: u32,
    /// Text aligned to the dimension line (else to the screen).
    pub aligned: bool,
    /// The font.
    pub font: Option<FontId>,
    /// 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    pub arrow: u32,
    /// Which way the basis lies: 1 with `x_axis` along the measured line,
    /// 2 turned a quarter turn. A candidate: the stored value, whose
    /// meaning rests on few samples.
    pub variant: u32,
    /// Whether it is hidden.
    pub hidden: bool,
    /// The layer (tag); `None` for the default layer.
    pub layer: Option<LayerId>,
    /// The material.
    pub material: Option<MaterialId>,
    /// Whether it casts shadows.
    pub casts_shadows: bool,
    /// Whether it receives shadows.
    pub receives_shadows: bool,
}

impl Default for DimensionData {
    fn default() -> DimensionData {
        let d = crate::settings::Dimension::default();
        DimensionData {
            text_override: String::new(),
            normal: d.normal,
            x_axis: d.x_axis,
            offset: 0.0,
            text_position: d.text_position,
            aligned: d.aligned,
            font: None,
            arrow: d.arrow,
            variant: d.variant,
            hidden: false,
            layer: None,
            material: None,
            casts_shadows: true,
            receives_shadows: true,
        }
    }
}

/// What a [`RadialDimensionRef`] holds besides the edge it measures.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RadialDimensionData {
    /// A diameter (else a radius).
    pub diameter: bool,
    /// The leader: its angle on the curve in radians, and its end's offset
    /// from the curve in inches, negative outward.
    pub leader: [f64; 2],
    /// The text shown instead of the measurement; empty for none.
    pub text_override: String,
    /// The font.
    pub font: Option<FontId>,
    /// Text aligned to the dimension line (else to the screen).
    pub aligned: bool,
    /// 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    pub arrow: u32,
    /// Whether it is hidden.
    pub hidden: bool,
    /// The layer (tag); `None` for the default layer.
    pub layer: Option<LayerId>,
    /// The material.
    pub material: Option<MaterialId>,
    /// Whether it casts shadows.
    pub casts_shadows: bool,
    /// Whether it receives shadows.
    pub receives_shadows: bool,
}

impl Default for RadialDimensionData {
    fn default() -> RadialDimensionData {
        let d = RadialDimension::default();
        RadialDimensionData {
            diameter: false,
            leader: d.leader,
            text_override: String::new(),
            font: None,
            aligned: false,
            arrow: d.arrow,
            hidden: false,
            layer: None,
            material: None,
            casts_shadows: true,
            receives_shadows: true,
        }
    }
}

impl Model {
    /// The `def_index` the annotations of a container carry: the inner
    /// `None` is the model's own. The outer `None` is a container that no
    /// annotation can name.
    fn map_of(&self, within: Entities) -> Option<Option<usize>> {
        let Entities::Definition(d) = within else {
            return Some(None);
        };
        let at = self.tables.definitions.position(d.0)?;
        // A definition without a map index has the one of its linked run.
        let map = self.raw.definitions.get(at)?.map_index;
        let map = map.or_else(|| self.run(within)?.def_index)?;
        // Of two definitions with one index the first holds them.
        (self.entities_of_map(Some(map)) == Some(within)).then_some(Some(map))
    }

    /// The handles of the entries of a model-level annotation list that are
    /// in a container, in file order.
    fn listed<'a>(
        &'a self,
        kind: Kind,
        table: &'a Table,
        within: Entities,
    ) -> impl Iterator<Item = u32> + 'a {
        let want = self.map_of(within);
        let held = want.map_or(&[][..], |m| self.raw.annotations().of(kind, m));
        held.iter().filter_map(move |&at| table.id(at))
    }

    /// The construction lines of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn guides(&self, within: Entities) -> impl Iterator<Item = GuideId> + '_ {
        self.listed(Kind::Guide, &self.tables.guides, within)
            .map(GuideId)
    }

    /// The construction line of a handle.
    pub fn guide(&self, id: GuideId) -> Option<GuideRef<'_>> {
        let guide = self.raw.guides.get(self.tables.guides.position(id.0)?)?;
        Some(GuideRef { model: self, guide })
    }

    /// The texts of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn texts(&self, within: Entities) -> impl Iterator<Item = TextId> + '_ {
        self.listed(Kind::Text, &self.tables.texts, within)
            .map(TextId)
    }

    /// The text of a handle.
    pub fn text(&self, id: TextId) -> Option<TextRef<'_>> {
        let text = self.raw.texts.get(self.tables.texts.position(id.0)?)?;
        Some(TextRef { model: self, text })
    }

    /// The linear dimensions of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn dimensions(&self, within: Entities) -> impl Iterator<Item = DimensionId> + '_ {
        self.listed(Kind::Dimension, &self.tables.dimensions, within)
            .map(DimensionId)
    }

    /// The linear dimension of a handle.
    pub fn dimension(&self, id: DimensionId) -> Option<DimensionRef<'_>> {
        let at = self.tables.dimensions.position(id.0)?;
        let dimension = self.raw.dimensions.get(at)?;
        Some(DimensionRef {
            model: self,
            dimension,
        })
    }

    /// The radius and diameter dimensions of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn radial_dimensions(
        &self,
        within: Entities,
    ) -> impl Iterator<Item = RadialDimensionId> + '_ {
        self.listed(
            Kind::RadialDimension,
            &self.tables.radial_dimensions,
            within,
        )
        .map(RadialDimensionId)
    }

    /// The radius or diameter dimension of a handle.
    pub fn radial_dimension(&self, id: RadialDimensionId) -> Option<RadialDimensionRef<'_>> {
        let at = self.tables.radial_dimensions.position(id.0)?;
        let dimension = self.raw.radial_dimensions.get(at)?;
        Some(RadialDimensionRef {
            model: self,
            dimension,
        })
    }

    pub(crate) fn font_at(&self, position: Option<usize>) -> Option<FontId> {
        self.tables.fonts.id(position?).map(FontId)
    }

    /// The handle of the entry at `position` of a list of `within`; of an
    /// annotation list, at `position` of the model's.
    pub(crate) fn entity_at(
        &self,
        within: Entities,
        kind: Kind,
        position: usize,
    ) -> Option<EntityId> {
        let c = Container::of(within);
        let n = |kind| self.tables.elements.id(c, kind, position);
        let t = &self.tables;
        macro_rules! element {
            ($kind:ident, $id:ident) => {
                EntityId::$kind(crate::handles::$id {
                    within: c,
                    n: n(Elem::$kind),
                })
            };
        }
        Some(match kind {
            Kind::Vertex => EntityId::Vertex(self.vertex_at(c, position)),
            Kind::Edge => element!(Edge, EdgeId),
            Kind::Face => element!(Face, FaceId),
            Kind::Curve => element!(Curve, CurveId),
            Kind::SectionPlane => element!(SectionPlane, SectionPlaneId),
            Kind::GuidePoint => element!(GuidePoint, GuidePointId),
            Kind::Polyline => element!(Polyline, PolylineId),
            Kind::Instance => EntityId::Instance(t.instance_at(t.run(within)?, position)),
            Kind::Image => EntityId::Image(t.image_at(t.run(within)?, position)),
            Kind::Guide => EntityId::Guide(GuideId(t.guides.id(position)?)),
            Kind::Text => EntityId::Text(TextId(t.texts.id(position)?)),
            Kind::Dimension => EntityId::Dimension(DimensionId(t.dimensions.id(position)?)),
            Kind::RadialDimension => {
                EntityId::RadialDimension(RadialDimensionId(t.radial_dimensions.id(position)?))
            }
        })
    }

    /// The entity of a container with a persistent id: the first, in the
    /// order the stream writer numbers them, with vertices before the rest
    /// for a vertex anchor and after them for another.
    pub(crate) fn entity_with_pid(
        &self,
        within: Entities,
        pid: u32,
        vertex: bool,
    ) -> Option<EntityId> {
        if pid == 0 {
            return None;
        }
        let run = self.tables.run(within);
        let in_run = |kind| self.raw.first_in_run(run?, kind, pid);
        let a_vertex = || {
            let at = in_run(Kind::Vertex)?;
            (at < self.run(within)?.mesh.vertices.len())
                .then(|| self.entity_at(within, Kind::Vertex, at))
                .flatten()
        };
        let other = || {
            let map = self.map_of(within);
            NOT_VERTICES.into_iter().find_map(|kind| {
                let at = if kind.is_annotation() {
                    self.raw.annotations().first(kind, map?, pid)
                } else {
                    in_run(kind)
                };
                self.entity_at(within, kind, at?)
            })
        };
        if vertex {
            a_vertex().or_else(other)
        } else {
            other().or_else(a_vertex)
        }
    }

    /// The entity and placement path an anchor of an annotation in `from`
    /// names; `None` when a step or the entity is not found. In a
    /// definition, a path from the model's root through a placement of it,
    /// as the archive container stores one, reads as the steps after that
    /// placement.
    pub(crate) fn anchored(
        &self,
        from: Entities,
        entity: Option<u32>,
        path: &[u32],
        vertex: bool,
    ) -> Option<(EntityId, Vec<InstanceId>)> {
        if let Some(found) = self.anchored_from(from, entity, path, vertex) {
            return Some(found);
        }
        let Entities::Definition(own) = from else {
            return None;
        };
        let (entity, mut path) = self.anchored_from(Entities::Root, entity, path, vertex)?;
        let k = path
            .iter()
            .rposition(|&i| self.instance(i).and_then(|i| i.definition()) == Some(own))?;
        path.drain(..=k);
        Some((entity, path))
    }

    /// Whether every step of a path resolves, starting in `from`.
    pub(crate) fn path_resolves(&self, from: Entities, path: &[u32]) -> bool {
        self.walk_path(from, path).1.is_some()
    }

    /// The placements the steps of a path resolve to, starting in `from`,
    /// as far as they go; and the container the path ends in, when all do.
    pub(crate) fn walk_path(
        &self,
        from: Entities,
        path: &[u32],
    ) -> (Vec<InstanceId>, Option<Entities>) {
        let mut within = from;
        let mut out = Vec::with_capacity(path.len());
        for &step in path {
            // Id 0 names nothing.
            let found = (step != 0).then(|| self.tables.run(within)).flatten();
            let found = found.and_then(|run| {
                let at = self.raw.first_in_run(run, Kind::Instance, step)?;
                let placed = self.raw.geometry.get(run)?.placed.get(at)?;
                Some((self.tables.instance_at(run, at), placed.defref))
            });
            let Some((instance, defref)) = found else {
                return (out, None);
            };
            out.push(instance);
            let Some(child) = self.definition_of_ref(defref) else {
                return (out, None);
            };
            within = Entities::Definition(child);
        }
        (out, Some(within))
    }

    fn anchored_from(
        &self,
        from: Entities,
        entity: Option<u32>,
        path: &[u32],
        vertex: bool,
    ) -> Option<(EntityId, Vec<InstanceId>)> {
        let (out, within) = self.walk_path(from, path);
        Some((self.entity_with_pid(within?, entity?, vertex)?, out))
    }

    /// The public form of an anchor of an annotation in `from`.
    pub(crate) fn anchor_of(&self, from: Option<Entities>, a: &crate::settings::Anchor) -> Anchor {
        self.typed_anchor(from, a)
            .unwrap_or_else(|| Anchor::Other(OtherAnchor(a.clone())))
    }

    /// The variant that holds all of an anchor, if one does.
    fn typed_anchor(&self, from: Option<Entities>, a: &crate::settings::Anchor) -> Option<Anchor> {
        let [first, b, c] = a.point_m;
        let no_point = a.point_m == [0.0; 3];
        let single = a.second.is_none() && a.second_path.is_empty();
        if a.kind == 0 || a.kind == 1 {
            let bare = single && a.entity.is_none() && a.path.is_empty();
            return match a.kind {
                0 => (bare && no_point).then_some(Anchor::None),
                _ => bare.then(|| Anchor::Point(a.point_in())),
            };
        }
        let holds = match a.kind {
            2 | 4 | 10 => single && no_point,
            5 => single && b == 0.0 && c == 0.0,
            7 => single,
            9 => true,
            _ => false,
        };
        if !holds {
            return None;
        }
        let from = from?;
        let (entity, path) = self.anchored(from, a.entity, &a.path, a.kind == 2)?;
        Some(match a.kind {
            2 => Anchor::Vertex { entity, path },
            4 => Anchor::EdgeMidpoint { entity, path },
            5 => Anchor::OnEdge {
                entity,
                path,
                parameter: first,
            },
            7 => Anchor::OnFace {
                entity,
                path,
                point: a.point_in(),
            },
            10 => Anchor::ArcCenter { entity, path },
            _ => {
                let (second, second_path) = self.anchored(from, a.second, &a.second_path, false)?;
                Anchor::EdgesMeet {
                    first: entity,
                    first_path: path,
                    second,
                    second_path,
                    point: a.point_in(),
                }
            }
        })
    }
}

/// A construction line.
#[derive(Clone, Copy)]
pub struct GuideRef<'a> {
    model: &'a Model,
    guide: &'a Guide,
}

drawn!(GuideRef, guide);

impl GuideRef<'_> {
    /// A point the line runs through, in inches.
    pub fn point(&self) -> [f64; 3] {
        self.guide.point_in()
    }

    /// The direction of the line.
    pub fn direction(&self) -> [f64; 3] {
        self.guide.direction
    }

    /// Where the line starts and ends, as parameters along its direction in
    /// inches; -1e30 and 1e30 for a line without ends.
    pub fn bounds(&self) -> [f64; 2] {
        self.guide.bounds
    }

    /// The dash pattern as a 16-bit mask, `0xFFFF` solid.
    pub fn stipple(&self) -> u16 {
        self.guide.stipple
    }

    /// The material.
    pub fn material(&self) -> Option<MaterialId> {
        self.model
            .material_of_slot(self.guide.material.unwrap_or(0))
    }

    /// Everything but the point and the direction.
    pub fn data(&self) -> GuideData {
        GuideData {
            bounds: self.bounds(),
            stipple: self.stipple(),
            hidden: self.hidden(),
            layer: data_layer(self.model, self.layer()),
            material: self.material(),
            casts_shadows: self.casts_shadows(),
            receives_shadows: self.receives_shadows(),
        }
    }
}

/// A text.
#[derive(Clone, Copy)]
pub struct TextRef<'a> {
    model: &'a Model,
    text: &'a crate::settings::Text,
}

drawn!(TextRef, text);

impl<'a> TextRef<'a> {
    /// The text itself.
    pub fn content(&self) -> &'a str {
        &self.text.content
    }

    /// The position of screen text, as fractions of the view.
    pub fn screen_position(&self) -> [f64; 2] {
        self.text.screen_position
    }

    /// What the text is attached to.
    pub fn anchor(&self) -> Anchor {
        let from = self.model.entities_of_map(self.text.def_index);
        self.model.anchor_of(from, &self.text.anchor)
    }

    /// The leader's offset: inches for a pushpin leader, screen space for
    /// another.
    pub fn leader_offset(&self) -> [f64; 3] {
        self.text.leader_offset_in()
    }

    /// How the text is led to its anchor.
    pub fn leader(&self) -> Leader {
        self.text.leader
    }

    /// 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    pub fn arrow(&self) -> u32 {
        self.text.arrow
    }

    /// The font.
    pub fn font(&self) -> Option<FontId> {
        self.model.font_at(self.text.font)
    }

    /// The direction the view looked along when the text was placed.
    pub fn view_direction(&self) -> [f64; 3] {
        self.text.view_direction
    }

    /// Whether the leader is hidden.
    pub fn leader_hidden(&self) -> bool {
        self.text.leader_hidden
    }

    /// The material.
    pub fn material(&self) -> Option<MaterialId> {
        self.model.material_of_slot(self.text.material.unwrap_or(0))
    }

    /// Everything but the content and the anchor.
    pub fn data(&self) -> TextData {
        TextData {
            screen_position: self.screen_position(),
            leader_offset: self.leader_offset(),
            leader: self.leader(),
            arrow: self.arrow(),
            font: self.font(),
            view_direction: self.view_direction(),
            leader_hidden: self.leader_hidden(),
            hidden: self.hidden(),
            layer: data_layer(self.model, self.layer()),
            material: self.material(),
            casts_shadows: self.casts_shadows(),
            receives_shadows: self.receives_shadows(),
        }
    }
}

/// A linear dimension.
#[derive(Clone, Copy)]
pub struct DimensionRef<'a> {
    model: &'a Model,
    dimension: &'a crate::settings::Dimension,
}

drawn!(DimensionRef, dimension);

impl<'a> DimensionRef<'a> {
    /// The text shown instead of the measurement; empty for none.
    pub fn text_override(&self) -> &'a str {
        &self.dimension.text_override
    }

    /// What the dimension measures from.
    pub fn start(&self) -> Anchor {
        let from = self.model.entities_of_map(self.dimension.def_index);
        self.model.anchor_of(from, &self.dimension.start)
    }

    /// What the dimension measures to.
    pub fn end(&self) -> Anchor {
        let from = self.model.entities_of_map(self.dimension.def_index);
        self.model.anchor_of(from, &self.dimension.end)
    }

    /// The unit normal of the dimension's plane.
    pub fn normal(&self) -> [f64; 3] {
        self.dimension.normal
    }

    /// The x axis of its basis.
    pub fn x_axis(&self) -> [f64; 3] {
        self.dimension.x_axis
    }

    /// The offset of the dimension line from the measured points, inches.
    pub fn offset(&self) -> f64 {
        let d = self.dimension;
        d.twin.inches_of(d.offset_m, inch)
    }

    /// 0 above, 1 centered, 3 outside the dimension line.
    pub fn text_position(&self) -> u32 {
        self.dimension.text_position
    }

    /// Text aligned to the dimension line (else to the screen).
    pub fn aligned(&self) -> bool {
        self.dimension.aligned
    }

    /// The font.
    pub fn font(&self) -> Option<FontId> {
        self.model.font_at(self.dimension.font)
    }

    /// 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    pub fn arrow(&self) -> u32 {
        self.dimension.arrow
    }

    /// Which way the basis lies: 1 with `x_axis` along the measured line,
    /// 2 turned a quarter turn. A candidate: the stored value, whose
    /// meaning rests on few samples.
    pub fn variant(&self) -> u32 {
        self.dimension.variant
    }

    /// The material.
    pub fn material(&self) -> Option<MaterialId> {
        let slot = self.dimension.material.unwrap_or(0);
        self.model.material_of_slot(slot)
    }

    /// Everything but the two anchors.
    pub fn data(&self) -> DimensionData {
        DimensionData {
            text_override: self.text_override().to_owned(),
            normal: self.normal(),
            x_axis: self.x_axis(),
            offset: self.offset(),
            text_position: self.text_position(),
            aligned: self.aligned(),
            font: self.font(),
            arrow: self.arrow(),
            variant: self.variant(),
            hidden: self.hidden(),
            layer: data_layer(self.model, self.layer()),
            material: self.material(),
            casts_shadows: self.casts_shadows(),
            receives_shadows: self.receives_shadows(),
        }
    }
}

/// A radius or diameter dimension.
#[derive(Clone, Copy)]
pub struct RadialDimensionRef<'a> {
    model: &'a Model,
    dimension: &'a RadialDimension,
}

drawn!(RadialDimensionRef, dimension);

impl<'a> RadialDimensionRef<'a> {
    /// The edge of the measured arc, in the dimension's container.
    pub fn edge(&self) -> Option<EdgeId> {
        let pid = self.dimension.edge.filter(|&p| p != 0)?;
        let within = self.model.entities_of_map(self.dimension.def_index)?;
        let run = self.model.tables.run(within)?;
        let at = self.model.raw.first_in_run(run, Kind::Edge, pid)?;
        Some(self.model.edge_at(Container::of(within), at))
    }

    /// The measured arc, held by a dimension of a stream-container file
    /// that names no edge.
    pub fn arc(&self) -> Option<CurveArc> {
        self.dimension.arc.as_ref().map(CurveArc::of)
    }

    /// A diameter (else a radius).
    pub fn diameter(&self) -> bool {
        self.dimension.diameter
    }

    /// The leader: its angle on the curve in radians, and its end's offset
    /// from the curve in inches, negative outward.
    pub fn leader(&self) -> [f64; 2] {
        self.dimension.leader
    }

    /// The text shown instead of the measurement; empty for none.
    pub fn text_override(&self) -> &'a str {
        &self.dimension.text_override
    }

    /// The font.
    pub fn font(&self) -> Option<FontId> {
        self.model.font_at(self.dimension.font)
    }

    /// Text aligned to the dimension line (else to the screen).
    pub fn aligned(&self) -> bool {
        self.dimension.aligned
    }

    /// 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    pub fn arrow(&self) -> u32 {
        self.dimension.arrow
    }

    /// The material.
    pub fn material(&self) -> Option<MaterialId> {
        let slot = self.dimension.material.unwrap_or(0);
        self.model.material_of_slot(slot)
    }

    /// Everything but the edge.
    pub fn data(&self) -> RadialDimensionData {
        RadialDimensionData {
            diameter: self.diameter(),
            leader: self.leader(),
            text_override: self.text_override().to_owned(),
            font: self.font(),
            aligned: self.aligned(),
            arrow: self.arrow(),
            hidden: self.hidden(),
            layer: data_layer(self.model, self.layer()),
            material: self.material(),
            casts_shadows: self.casts_shadows(),
            receives_shadows: self.receives_shadows(),
        }
    }
}

view_debug!(GuideRef,
    "persistent_id": |v| v.persistent_id(),
    "point": |v| v.point(),
    "direction": |v| v.direction(),
);
view_debug!(TextRef,
    "persistent_id": |v| v.persistent_id(),
    "content": |v| v.content(),
);
view_debug!(DimensionRef,
    "persistent_id": |v| v.persistent_id(),
    "text_override": |v| v.text_override(),
);
view_debug!(RadialDimensionRef,
    "persistent_id": |v| v.persistent_id(),
    "diameter": |v| v.diameter(),
);
