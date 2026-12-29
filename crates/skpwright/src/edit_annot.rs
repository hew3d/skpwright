//! Adding and changing texts, dimensions, radial dimensions and fonts, and
//! storing what an annotation is attached to.

use crate::edit::gone;
use crate::edit_draw::{drawn_mut, painted_mut};
use crate::settings::{Anchor as RawAnchor, Font, Text};
use crate::twin::Length;
use crate::{
    Anchor, Dimension, DimensionData, DimensionId, EdgeId, Entities, EntityId, Error, FontData,
    FontId, InstanceId, Leader, Model, RadialDimension, RadialDimensionData, RadialDimensionId,
    TextData, TextId,
};

/// The placements and entity of one end of an anchor, and whether it is a
/// vertex anchor.
pub(crate) type End<'a> = (EntityId, &'a [InstanceId], bool);

/// The entities an anchor names.
pub(crate) fn ends(anchor: &Anchor) -> Vec<End<'_>> {
    match anchor {
        Anchor::None | Anchor::Point(_) | Anchor::Other(_) => Vec::new(),
        Anchor::Vertex { entity, path } => vec![(*entity, path, true)],
        Anchor::EdgeMidpoint { entity, path }
        | Anchor::OnEdge { entity, path, .. }
        | Anchor::OnFace { entity, path, .. }
        | Anchor::ArcCenter { entity, path } => vec![(*entity, path, false)],
        Anchor::EdgesMeet {
            first,
            first_path,
            second,
            second_path,
            ..
        } => vec![(*first, first_path, false), (*second, second_path, false)],
    }
}

/// Which anchor of the model: a text's, or an end of a dimension.
#[derive(Clone, Copy)]
pub(crate) enum Held {
    Text(usize),
    Start(usize),
    End(usize),
}

fn between(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    std::array::from_fn(|k| a[k] + t * (b[k] - a[k]))
}

/// The middle of the shortest segment between the lines of two edges;
/// `None` if they are parallel or an edge has no length.
fn crossing([a, b]: [[f64; 3]; 2], [c, d]: [[f64; 3]; 2]) -> Option<[f64; 3]> {
    let minus = |p: [f64; 3], q: [f64; 3]| -> [f64; 3] { std::array::from_fn(|k| p[k] - q[k]) };
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let cross = |p: [f64; 3], q: [f64; 3]| {
        [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ]
    };
    let (u, v, w) = (minus(b, a), minus(d, c), minus(c, a));
    let n = cross(u, v);
    let square = dot(n, n);
    // Edges that make an angle of 1e-10 or less are parallel.
    let apart = square > 1e-20 * dot(u, u) * dot(v, v);
    if !apart {
        return None;
    }
    let on_first = between(a, b, dot(cross(w, v), n) / square);
    let on_second = between(c, d, dot(cross(w, u), n) / square);
    Some(between(on_first, on_second, 0.5))
}

impl Model {
    /// Where an entity that a vertex anchor names is, in its container.
    fn place_of(&self, entity: EntityId) -> Option<[f64; 3]> {
        Some(match entity {
            EntityId::Vertex(v) => self.point(v)?,
            EntityId::GuidePoint(g) => self.guide_point(g)?.point(),
            EntityId::Instance(i) => self.instance(i)?.transform().apply([0.0; 3]),
            EntityId::Image(i) => self.image(i)?.transform().apply([0.0; 3]),
            _ => return None,
        })
    }

    /// Where an anchor's entity is, in the annotation's container; `None`
    /// for one that names no point.
    pub(crate) fn anchor_point(&self, anchor: &Anchor) -> Option<[f64; 3]> {
        let ends_of = |e: EntityId| {
            let EntityId::Edge(e) = e else {
                return None;
            };
            let [a, b] = self.edge(e)?.ends();
            Some((self.point(a)?, self.point(b)?))
        };
        let along = |e: EntityId, t: f64| {
            let (a, b) = ends_of(e)?;
            Some(between(a, b, t))
        };
        let (point, path) = match anchor {
            Anchor::None | Anchor::Other(_) => return None,
            // Held in the annotation's container already.
            Anchor::Point(p) => return Some(*p),
            // The frame of the point stored with a face or a crossing is
            // not known, so the place comes from the geometry.
            Anchor::OnFace { entity, path, .. } => (self.middle_of(*entity)?, path),
            Anchor::EdgesMeet {
                first,
                first_path,
                second,
                second_path,
                ..
            } => {
                let (a, b) = ends_of(*first)?;
                let one = [a, b].map(|p| self.lifted(p, first_path));
                let two =
                    ends_of(*second).map(|(a, b)| [a, b].map(|p| self.lifted(p, second_path)));
                let [Some(a), Some(b)] = one else {
                    return None;
                };
                let met = match two {
                    Some([Some(c), Some(d)]) => crossing([a, b], [c, d]),
                    _ => None,
                };
                return Some(met.unwrap_or_else(|| between(a, b, 0.5)));
            }
            Anchor::Vertex { entity, path } => (self.place_of(*entity)?, path),
            Anchor::EdgeMidpoint { entity, path } => (along(*entity, 0.5)?, path),
            Anchor::OnEdge {
                entity,
                path,
                parameter,
            } => (along(*entity, *parameter)?, path),
            Anchor::ArcCenter { entity, path } => {
                let curve = match *entity {
                    EntityId::Edge(e) => self.edge(e)?.curve()?,
                    EntityId::Curve(c) => c,
                    _ => return None,
                };
                (self.curve(curve)?.arc()?.center, path)
            }
        };
        self.lifted(point, path)
    }

    /// A point at the end of a path, in the container the path starts in.
    fn lifted(&self, point: [f64; 3], path: &[InstanceId]) -> Option<[f64; 3]> {
        path.iter().rev().try_fold(point, |p, &step| {
            Some(self.instance(step)?.transform().apply(p))
        })
    }

    /// The average of the vertices of a face's outer loop.
    fn middle_of(&self, face: EntityId) -> Option<[f64; 3]> {
        let EntityId::Face(face) = face else {
            return None;
        };
        let (mut sum, mut n) = ([0.0; 3], 0.0);
        for v in self.face(face)?.outer().vertices() {
            let p = self.point(v)?;
            sum = std::array::from_fn(|k| sum[k] + p[k]);
            n += 1.0;
        }
        (n > 0.0).then(|| sum.map(|x| x / n))
    }

    /// Whether each path of an anchor of an annotation in `from` is a path
    /// of placements that ends in the container of its entity.
    fn check_anchor(&self, from: Entities, anchor: &Anchor) -> Result<(), Error> {
        for (entity, path, _) in ends(anchor) {
            let mut within = from;
            for &step in path {
                if self.entities_of(EntityId::Instance(step)) != Some(within) {
                    return Err(gone("instance on the anchor's path"));
                }
                let definition = self.instance(step).and_then(|i| i.definition());
                within = Entities::Definition(
                    definition.ok_or_else(|| gone("definition on the anchor's path"))?,
                );
            }
            if self.entities_of(entity) != Some(within) {
                return Err(gone("anchored entity"));
            }
        }
        Ok(())
    }

    /// The raw form of an anchor that passed `check_anchor`; what it names
    /// gets ids of its own first.
    fn make_anchor(&mut self, anchor: &Anchor) -> Result<RawAnchor, Error> {
        if let Anchor::Other(other) = anchor {
            return Ok(other.0.clone());
        }
        let mut held = Vec::new();
        for (entity, path, vertex) in ends(anchor) {
            let mut steps = Vec::with_capacity(path.len());
            for &step in path {
                steps.push(self.ensure_own_pid(EntityId::Instance(step))?);
            }
            held.push((self.anchor_pid(entity, vertex)?, steps));
        }
        let mut held = held.into_iter();
        let mut raw = RawAnchor::default();
        if let Some((pid, path)) = held.next() {
            (raw.entity, raw.path) = (Some(pid), path);
        }
        if let Some((pid, path)) = held.next() {
            (raw.second, raw.second_path) = (Some(pid), path);
        }
        let (kind, point) = match *anchor {
            Anchor::None | Anchor::Other(_) => (0, None),
            Anchor::Point(p) => (1, Some(p)),
            Anchor::Vertex { .. } => (2, None),
            Anchor::EdgeMidpoint { .. } => (4, None),
            Anchor::OnEdge { parameter, .. } => (5, Some([parameter, 0.0, 0.0])),
            Anchor::OnFace { point, .. } => (7, Some(point)),
            Anchor::EdgesMeet { point, .. } => (9, Some(point)),
            Anchor::ArcCenter { .. } => (10, None),
        };
        raw.kind = kind;
        if let Some(point) = point {
            raw.set_point_in(point);
        }
        Ok(raw)
    }

    /// The position of a font handle, or none.
    pub(crate) fn font_position(&self, font: Option<FontId>) -> Result<Option<usize>, Error> {
        font.map(|f| (self.tables.fonts.position(f.0)).ok_or_else(|| gone("font")))
            .transpose()
    }

    /// The `def_index` an annotation of a container carries, the run made
    /// if the container has none.
    fn annotation_list(&mut self, within: Entities) -> Result<Option<usize>, Error> {
        let run = self.run_of_container(within)?;
        Ok(self.raw.geometry[run].def_index)
    }

    /// Add a text attached to `anchor`.
    pub fn add_text(
        &mut self,
        within: Entities,
        text: &str,
        anchor: Anchor,
        data: TextData,
    ) -> Result<TextId, Error> {
        self.check_refs(data.layer, data.material)?;
        let font = self.font_position(data.font)?;
        self.check_anchor(within, &anchor)?;
        let def_index = self.annotation_list(within)?;
        let anchor = self.make_anchor(&anchor)?;
        let (layer, material) = self.slots(data.layer, data.material)?;
        let mut held = Text {
            pid: self.next_pid()?,
            def_index,
            content: text.into(),
            screen_position: data.screen_position,
            anchor,
            leader: data.leader,
            arrow: data.arrow,
            font,
            layer,
            material,
            hidden: data.hidden,
            casts_shadows: data.casts_shadows,
            receives_shadows: data.receives_shadows,
            view_direction: data.view_direction,
            leader_hidden: data.leader_hidden,
            ..Default::default()
        };
        held.set_leader_offset_in(data.leader_offset);
        let at = self.raw.texts.len();
        self.carry(|m| m.raw.adding(None).texts.push(held));
        self.changed = true;
        Ok(TextId(self.tables.texts.insert(at)))
    }

    /// Add a linear dimension from one anchor to another.
    pub fn add_dimension(
        &mut self,
        within: Entities,
        from: Anchor,
        to: Anchor,
        data: DimensionData,
    ) -> Result<DimensionId, Error> {
        self.check_refs(data.layer, data.material)?;
        let font = self.font_position(data.font)?;
        self.check_anchor(within, &from)?;
        self.check_anchor(within, &to)?;
        let def_index = self.annotation_list(within)?;
        // Every id is given before any is read.
        self.make_anchor(&from)?;
        self.make_anchor(&to)?;
        let (start, end) = (self.make_anchor(&from)?, self.make_anchor(&to)?);
        let (layer, material) = self.slots(data.layer, data.material)?;
        let mut held = Dimension {
            pid: self.next_pid()?,
            def_index,
            text_override: data.text_override,
            start,
            end,
            normal: data.normal,
            x_axis: data.x_axis,
            text_position: data.text_position,
            aligned: data.aligned,
            font,
            arrow: data.arrow,
            variant: data.variant,
            layer,
            material,
            hidden: data.hidden,
            casts_shadows: data.casts_shadows,
            receives_shadows: data.receives_shadows,
            ..Default::default()
        };
        held.set_offset_in(data.offset);
        let at = self.raw.dimensions.len();
        self.carry(|m| m.raw.adding(None).dimensions.push(held));
        self.changed = true;
        Ok(DimensionId(self.tables.dimensions.insert(at)))
    }

    /// Whether an edge can be measured by a radial dimension of a
    /// container: one of its own, of a curve with an arc.
    fn check_radial_edge(&self, within: Entities, edge: EdgeId) -> Result<(), Error> {
        let held = self.edge(edge).ok_or_else(|| gone("edge"))?;
        let arc = held
            .curve()
            .and_then(|c| self.curve(c))
            .and_then(|c| c.arc());
        if self.entities_of(EntityId::Edge(edge)) != Some(within) || arc.is_none() {
            return Err(Error::invalid_input(
                "a radial dimension measures an arc's edge of its own container".into(),
            ));
        }
        Ok(())
    }

    /// Add a radius or diameter dimension of the arc `edge` belongs to.
    pub fn add_radial_dimension(
        &mut self,
        within: Entities,
        edge: EdgeId,
        data: RadialDimensionData,
    ) -> Result<RadialDimensionId, Error> {
        self.check_refs(data.layer, data.material)?;
        let font = self.font_position(data.font)?;
        self.check_radial_edge(within, edge)?;
        let def_index = self.annotation_list(within)?;
        let edge = self.ensure_own_pid(EntityId::Edge(edge))?;
        let (layer, material) = self.slots(data.layer, data.material)?;
        let held = RadialDimension {
            pid: self.next_pid()?,
            def_index,
            edge: Some(edge),
            arc: None,
            diameter: data.diameter,
            leader: data.leader,
            text_override: data.text_override,
            font,
            aligned: data.aligned,
            arrow: data.arrow,
            layer,
            material,
            hidden: data.hidden,
            casts_shadows: data.casts_shadows,
            receives_shadows: data.receives_shadows,
        };
        let at = self.raw.radial_dimensions.len();
        self.carry(|m| m.raw.adding(None).radial_dimensions.push(held));
        self.changed = true;
        Ok(RadialDimensionId(self.tables.radial_dimensions.insert(at)))
    }

    /// Add a font, stored as given.
    pub fn add_font(&mut self, data: FontData) -> Result<FontId, Error> {
        let mut font = Font {
            family: data.family,
            bold: data.bold,
            italic: data.italic,
            size_pt: data.size_pt,
            model_height: data.model_height,
            ..Default::default()
        };
        font.set_height_in(data.height);
        let at = self.raw.fonts.len();
        self.raw.fonts.push(font);
        self.changed = true;
        Ok(FontId(self.tables.fonts.insert(at)))
    }
}

/// A `…Mut` of an entry of a model-level list.
macro_rules! listed_mut {
    ($(#[$doc:meta])* $view:ident, $id:ident, $get_mut:ident, $data:ty, $list:ident) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $view<'a> {
            model: &'a mut Model,
            at: usize,
        }

        impl Model {
            #[doc = concat!("The entry of a handle in `", stringify!($list), "`, to change it.")]
            pub fn $get_mut(&mut self, id: $id) -> Option<$view<'_>> {
                let at = self.tables.$list.position(id.0)?;
                (at < self.raw.$list.len()).then_some($view { model: self, at })
            }
        }

        impl $view<'_> {
            fn held(&self) -> &$data {
                &self.model.raw.$list[self.at]
            }

            fn raw(&mut self) -> &mut $data {
                self.model.changed = true;
                &mut self.model.raw.changing_fields(None).$list[self.at]
            }
        }
    };
}
pub(crate) use listed_mut;

listed_mut!(
    /// A text, to change it.
    TextMut,
    TextId,
    text_mut,
    Text,
    texts
);
listed_mut!(
    /// A linear dimension, to change it.
    DimensionMut,
    DimensionId,
    dimension_mut,
    Dimension,
    dimensions
);
listed_mut!(
    /// A radius or diameter dimension, to change it.
    RadialDimensionMut,
    RadialDimensionId,
    radial_dimension_mut,
    RadialDimension,
    radial_dimensions
);
listed_mut!(
    /// A font, to change it.
    FontMut,
    FontId,
    font_mut,
    Font,
    fonts
);

drawn_mut!(TextMut);
drawn_mut!(DimensionMut);
drawn_mut!(RadialDimensionMut);
painted_mut!(TextMut);
painted_mut!(DimensionMut);
painted_mut!(RadialDimensionMut);

/// Setters of plain fields: the name, the field and its type.
macro_rules! plain {
    ($view:ident, $($(#[$doc:meta])* $set:ident => $field:ident: $ty:ty),+ $(,)?) => {
        impl $view<'_> {
            $(
                $(#[$doc])*
                pub fn $set(&mut self, $field: $ty) -> Result<(), Error> {
                    if !crate::edit::same(&self.held().$field, &$field) {
                        self.raw().$field = $field;
                    }
                    Ok(())
                }
            )+
        }
    };
}

plain!(
    TextMut,
    /// Set the position of screen text, as fractions of the view.
    set_screen_position => screen_position: [f64; 2],
    /// Set the arrow: 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    set_arrow => arrow: u32,
    /// Set the direction the view looked along.
    set_view_direction => view_direction: [f64; 3],
    /// Hide or show the leader.
    set_leader_hidden => leader_hidden: bool,
);
plain!(
    DimensionMut,
    /// Set the unit normal of the dimension's plane.
    set_normal => normal: [f64; 3],
    /// Set the x axis of its basis.
    set_x_axis => x_axis: [f64; 3],
    /// Set where the text is: 0 above, 1 centered, 3 outside.
    set_text_position => text_position: u32,
    /// Align the text to the dimension line, or to the screen.
    set_aligned => aligned: bool,
    /// Set the arrow: 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    set_arrow => arrow: u32,
    /// Set which way the basis lies.
    set_variant => variant: u32,
);
plain!(
    RadialDimensionMut,
    /// Measure the diameter, or the radius.
    set_diameter => diameter: bool,
    /// Set the leader: its angle in radians and its end's offset.
    set_leader => leader: [f64; 2],
    /// Align the text to the dimension line, or to the screen.
    set_aligned => aligned: bool,
    /// Set the arrow: 0 none, 1 slash, 2 dot, 3 closed, 4 open.
    set_arrow => arrow: u32,
);
plain!(
    FontMut,
    /// Set whether the font is bold.
    set_bold => bold: bool,
    /// Set whether the font is italic.
    set_italic => italic: bool,
    /// Set the size in points.
    set_size_pt => size_pt: u32,
    /// Size the font by its height rather than in points.
    set_model_height => model_height: bool,
);

/// `set_font` and `set_text_override` of an annotation.
macro_rules! lettered {
    ($view:ident) => {
        impl $view<'_> {
            /// Set the font.
            pub fn set_font(&mut self, font: Option<FontId>) -> Result<(), Error> {
                let at = self.model.font_position(font)?;
                if self.model.font_at(self.held().font) != font {
                    self.raw().font = at;
                }
                Ok(())
            }
        }
    };
}

lettered!(TextMut);
lettered!(DimensionMut);
lettered!(RadialDimensionMut);

macro_rules! overridden {
    ($view:ident) => {
        impl $view<'_> {
            /// Set the text shown instead of the measurement, empty for none.
            pub fn set_text_override(&mut self, text: &str) -> Result<(), Error> {
                if self.held().text_override != text {
                    self.raw().text_override = text.into();
                }
                Ok(())
            }
        }
    };
}

overridden!(DimensionMut);
overridden!(RadialDimensionMut);

impl TextMut<'_> {
    /// Set the text itself.
    pub fn set_content(&mut self, content: &str) -> Result<(), Error> {
        if self.held().content != content {
            self.raw().content = content.into();
        }
        Ok(())
    }

    /// Attach the text elsewhere. What the anchor names gets persistent ids
    /// of its own; `NoSuchEntity` unless its path leads to it.
    pub fn set_anchor(&mut self, anchor: Anchor) -> Result<(), Error> {
        let from = self.model.entities_of_map(self.held().def_index);
        let held = self.model.anchor_of(from, &self.held().anchor);
        if held == anchor {
            return Ok(());
        }
        let from = from.ok_or_else(|| gone("container of the text"))?;
        self.model.check_anchor(from, &anchor)?;
        let raw = self.model.make_anchor(&anchor)?;
        self.raw().anchor = raw;
        Ok(())
    }

    /// Set how the text is led to its anchor. The three numbers of the
    /// leader's offset are kept and read by the new leader, so set the
    /// offset after the leader.
    pub fn set_leader(&mut self, leader: Leader) -> Result<(), Error> {
        // The twin of a pushpin's offset counts while the numbers keep
        // their bits, so it holds again when the leader is a pushpin again.
        if self.held().leader != leader {
            self.raw().leader = leader;
        }
        Ok(())
    }

    /// Set the leader's offset: inches for a pushpin leader, screen space
    /// for another.
    pub fn set_leader_offset(&mut self, offset: [f64; 3]) -> Result<(), Error> {
        if !self.held().leader_offset_in().same_bits(&offset) {
            self.raw().set_leader_offset_in(offset);
        }
        Ok(())
    }
}

impl DimensionMut<'_> {
    /// Set the offset of the dimension line, inches.
    pub fn set_offset(&mut self, offset: f64) -> Result<(), Error> {
        if !self.held().offset_in().same_bits(&offset) {
            self.raw().set_offset_in(offset);
        }
        Ok(())
    }

    fn set_end_of(&mut self, anchor: Anchor, start: bool) -> Result<(), Error> {
        let from = self.model.entities_of_map(self.held().def_index);
        let d = self.held();
        let held = self
            .model
            .anchor_of(from, if start { &d.start } else { &d.end });
        if held == anchor {
            return Ok(());
        }
        let from = from.ok_or_else(|| gone("container of the dimension"))?;
        self.model.check_anchor(from, &anchor)?;
        let raw = self.model.make_anchor(&anchor)?;
        let d = self.raw();
        *(if start { &mut d.start } else { &mut d.end }) = raw;
        Ok(())
    }

    /// Set what the dimension measures from, as
    /// [`TextMut::set_anchor`] sets an anchor.
    pub fn set_start(&mut self, anchor: Anchor) -> Result<(), Error> {
        self.set_end_of(anchor, true)
    }

    /// Set what the dimension measures to.
    pub fn set_end(&mut self, anchor: Anchor) -> Result<(), Error> {
        self.set_end_of(anchor, false)
    }
}

impl RadialDimensionMut<'_> {
    /// Measure the arc `edge` belongs to, an edge of the dimension's own
    /// container.
    pub fn set_edge(&mut self, edge: EdgeId) -> Result<(), Error> {
        let within = self.model.entities_of_map(self.held().def_index);
        let id = self.model.tables.radial_dimensions.id(self.at);
        let held = id.and_then(|i| self.model.radial_dimension(RadialDimensionId(i))?.edge());
        if held == Some(edge) {
            return Ok(());
        }
        let within = within.ok_or_else(|| gone("container of the dimension"))?;
        self.model.check_radial_edge(within, edge)?;
        let pid = self.model.ensure_own_pid(EntityId::Edge(edge))?;
        let raw = self.raw();
        (raw.edge, raw.arc) = (Some(pid), None);
        Ok(())
    }
}

impl FontMut<'_> {
    /// Set the family name.
    pub fn set_family(&mut self, family: &str) -> Result<(), Error> {
        if self.held().family != family {
            self.raw().family = family.into();
        }
        Ok(())
    }

    /// Set the height in the model, inches.
    pub fn set_height(&mut self, height: f64) -> Result<(), Error> {
        if !self.held().height_in().same_bits(&height) {
            self.raw().set_height_in(height);
        }
        Ok(())
    }
}
