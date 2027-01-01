//! The views of the model's own lists (scenes, styles, fonts, watermarks,
//! classifications and the post-2017 kinds), the attribute dictionaries and
//! the model-wide settings.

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

use crate::index::{Keyed, Kind, Place};
use crate::stream_build::inch;
use crate::views::view_debug;
use crate::views_mesh::data_layer;
use crate::{
    Animation, Axes, Camera, Classification, ClassificationId, Crs, CurrentStyle, DefinitionId,
    Dictionary, DimensionDefaults, Entities, EntityId, Environment, EnvironmentId, FontId,
    HatchPattern, HatchPatternId, LayerFolderId, LayerId, MatchPhoto, MaterialId, Model, Owner,
    OwnerId, ProcedureId, ProcedureKind, RenderHatch, RenderingOptions, SceneId, SceneProperties,
    SectionPlaneId, ShadowInfo, SnapId, Strokes, StyleId, StyleItem, TextDefaults, Transform,
    Units, Value, Watermark, WatermarkId,
};

/// What a [`SceneRef`] holds of a page beyond the properties it saves.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct PageExtras {
    /// The layer folders the page lists (a candidate: those hidden on it).
    pub hidden_layer_folders: Vec<LayerFolderId>,
    /// The page's display name when it is not its name.
    pub display_name: Option<String>,
    /// The page's own transition time in seconds; `None` for the model's.
    pub transition_s: Option<f64>,
    /// The page's own delay in seconds; `None` for the model's.
    pub delay_s: Option<f64>,
}

/// What a [`FontRef`] holds.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FontData {
    /// The family name.
    pub family: String,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// The size in points.
    pub size_pt: u32,
    /// Sized by `height` rather than in points.
    pub model_height: bool,
    /// The height in the model, inches.
    pub height: f64,
}

impl Default for FontData {
    /// The font the writers give a model that has none.
    fn default() -> FontData {
        let f = crate::settings::Font::default();
        FontData {
            family: f.family,
            bold: f.bold,
            italic: f.italic,
            size_pt: f.size_pt,
            model_height: f.model_height,
            height: 10.0,
        }
    }
}

/// What a [`SnapRef`] holds besides the definition that owns it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SnapData {
    /// The position, inches.
    pub position: [f64; 3],
    /// The unit normal.
    pub normal: [f64; 3],
    /// The x axis crossed with the normal, as stored.
    pub third_axis: [f64; 3],
    /// The x axis.
    pub x_axis: [f64; 3],
    /// The kind (a candidate).
    pub kind: u32,
}

impl Default for SnapData {
    /// A snap at the origin facing up with its x axis along x.
    fn default() -> SnapData {
        let s = crate::Snap::default();
        SnapData {
            position: [0.0; 3],
            normal: s.normal,
            third_axis: s.third_axis,
            x_axis: s.x_axis,
            kind: s.kind,
        }
    }
}

/// A placement among the results of a procedure.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ProcedureResult {
    /// The definition placed; `None` when the file names none that it holds.
    pub definition: Option<DefinitionId>,
    /// Where it is put.
    pub transform: Transform,
    /// The material painted on the placement.
    pub material: Option<MaterialId>,
    /// The layer (tag); `None` for the default layer.
    pub layer: Option<LayerId>,
    /// Whether it is a group.
    pub is_group: bool,
    /// Whether it is hidden.
    pub hidden: bool,
    /// Whether it casts shadows.
    pub casts_shadows: bool,
    /// Whether it receives shadows.
    pub receives_shadows: bool,
    /// Whether it is locked.
    pub locked: bool,
    /// The placement's identifier string; empty has a writer pick one.
    pub guid: String,
}

impl Default for ProcedureResult {
    /// A visible placement of no definition, where it stands.
    fn default() -> ProcedureResult {
        ProcedureResult {
            definition: None,
            transform: Transform::IDENTITY,
            material: None,
            layer: None,
            is_group: false,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            locked: false,
            guid: String::new(),
        }
    }
}

/// What a [`ProcedureRef`] holds besides the definition that owns it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ProcedureData {
    /// The procedure's name.
    pub name: String,
    /// The version (a candidate).
    pub version: u32,
    /// Flags (a candidate).
    pub flags: u32,
    /// The parameters, a JSON document.
    pub parameters: String,
    /// The placements it made.
    pub results: Vec<ProcedureResult>,
}

impl Default for ProcedureData {
    fn default() -> ProcedureData {
        ProcedureData {
            name: String::new(),
            version: 1,
            flags: 0,
            parameters: String::new(),
            results: Vec::new(),
        }
    }
}

/// Where the model is on the earth.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct GeoLocation {
    /// Degrees north.
    pub latitude: f64,
    /// Degrees east.
    pub longitude: f64,
    /// The angle of north, in degrees.
    pub north_angle: f64,
    /// The model's translation, as stored: its unit is not converted.
    pub model_translation: [f64; 2],
    /// Whether the location is in use.
    pub uses_georeferencing: bool,
}

/// The names of the geo-location entries.
const NORTH: &str = "GeoReferenceNorthAngle";
const LATITUDE: &str = "Latitude";
const LONGITUDE: &str = "Longitude";
const TRANSLATION_X: &str = "ModelTranslationX";
const TRANSLATION_Y: &str = "ModelTranslationY";
const USES: &str = "UsesGeoReferencing";

fn number(v: &Value) -> f64 {
    match v {
        Value::Double(x) => *x,
        Value::Float(x) => f64::from(*x),
        Value::Int(x) => f64::from(*x),
        Value::Bool(x) => f64::from(u8::from(*x)),
        _ => 0.0,
    }
}

impl GeoLocation {
    /// From the entries `get` finds by name.
    fn of(get: impl Fn(&str) -> Option<f64>) -> GeoLocation {
        let n = |k| get(k).unwrap_or(0.0);
        GeoLocation {
            latitude: n(LATITUDE),
            longitude: n(LONGITUDE),
            north_angle: n(NORTH),
            model_translation: [n(TRANSLATION_X), n(TRANSLATION_Y)],
            uses_georeferencing: n(USES) > 0.0,
        }
    }
}

impl Model {
    /// The scenes, in order.
    ///
    /// For a model as read, the order is that of the file's lists, the same
    /// bytes give the same order on every read, and that order is part of the
    /// API.
    pub fn scenes(&self) -> impl Iterator<Item = SceneId> + '_ {
        self.tables.scenes.ids().map(SceneId)
    }

    /// The scene of a handle.
    pub fn scene(&self, id: SceneId) -> Option<SceneRef<'_>> {
        let position = self.tables.scenes.position(id.0)?;
        Some(SceneRef {
            model: self,
            position,
            scene: self.raw.scenes.get(position)?,
        })
    }

    /// The styles, in order.
    ///
    /// For a model as read, the order is that of the file's lists, the same
    /// bytes give the same order on every read, and that order is part of the
    /// API.
    pub fn styles(&self) -> impl Iterator<Item = StyleId> + '_ {
        self.tables.styles.ids().map(StyleId)
    }

    /// The style of a handle.
    pub fn style(&self, id: StyleId) -> Option<StyleRef<'_>> {
        let at = self.tables.styles.position(id.0)?;
        Some(StyleRef {
            style: self.raw.styles.get(at)?,
        })
    }

    /// The fonts of texts and dimensions, in order.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn fonts(&self) -> impl Iterator<Item = FontId> + '_ {
        self.tables.fonts.ids().map(FontId)
    }

    /// The font of a handle.
    pub fn font(&self, id: FontId) -> Option<FontRef<'_>> {
        let at = self.tables.fonts.position(id.0)?;
        Some(FontRef {
            font: self.raw.fonts.get(at)?,
        })
    }

    /// The watermarks of the current view, in order.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn watermarks(&self) -> impl Iterator<Item = WatermarkId> + '_ {
        self.tables.watermarks.ids().map(WatermarkId)
    }

    /// The watermark of a handle.
    pub fn watermark(&self, id: WatermarkId) -> Option<WatermarkRef<'_>> {
        let at = self.tables.watermarks.position(id.0)?;
        Some(WatermarkRef {
            data: self.raw.watermarks.get(at)?,
        })
    }

    /// The classification schemas, in order.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn classifications(&self) -> impl Iterator<Item = ClassificationId> + '_ {
        self.tables.classifications.ids().map(ClassificationId)
    }

    /// The classification schema of a handle.
    pub fn classification(&self, id: ClassificationId) -> Option<ClassificationRef<'_>> {
        let at = self.tables.classifications.position(id.0)?;
        Some(ClassificationRef {
            data: self.raw.classifications.get(at)?,
        })
    }

    /// The hatch patterns, in order.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn hatch_patterns(&self) -> impl Iterator<Item = HatchPatternId> + '_ {
        self.tables.hatch_patterns.ids().map(HatchPatternId)
    }

    /// The hatch pattern of a handle.
    pub fn hatch_pattern(&self, id: HatchPatternId) -> Option<HatchPatternRef<'_>> {
        let at = self.tables.hatch_patterns.position(id.0)?;
        Some(HatchPatternRef {
            data: self.raw.features.hatch_patterns.get(at)?,
        })
    }

    /// The environments, in order.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn environments(&self) -> impl Iterator<Item = EnvironmentId> + '_ {
        self.tables.environments.ids().map(EnvironmentId)
    }

    /// The environment of a handle.
    pub fn environment(&self, id: EnvironmentId) -> Option<EnvironmentRef<'_>> {
        let at = self.tables.environments.position(id.0)?;
        Some(EnvironmentRef {
            data: self.raw.features.environments.get(at)?,
        })
    }

    /// The snaps of the model and of its definitions, in order.
    ///
    /// For a model as read, the model's own snaps come first, then those of
    /// each definition, the definitions in the order of
    /// [`definitions`](Self::definitions). The order is the same on every
    /// read of the same bytes, and that order is part of the API.
    pub fn snaps(&self) -> impl Iterator<Item = SnapId> + '_ {
        self.tables.snaps.ids().map(SnapId)
    }

    /// The snap of a handle.
    pub fn snap(&self, id: SnapId) -> Option<SnapRef<'_>> {
        let at = self.tables.snaps.position(id.0)?;
        Some(SnapRef {
            model: self,
            snap: self.raw.features.snaps.get(at)?,
        })
    }

    /// The procedures, in order.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn procedures(&self) -> impl Iterator<Item = ProcedureId> + '_ {
        self.tables.procedures.ids().map(ProcedureId)
    }

    /// The procedure of a handle.
    pub fn procedure(&self, id: ProcedureId) -> Option<ProcedureRef<'_>> {
        let at = self.tables.procedures.position(id.0)?;
        Some(ProcedureRef {
            model: self,
            procedure: self.raw.features.procedures.get(at)?,
        })
    }

    /// The registry of procedure names the model holds.
    pub fn procedure_kinds(&self) -> &[ProcedureKind] {
        &self.raw.features.procedure_kinds
    }

    fn definition_at(&self, position: usize) -> Option<DefinitionId> {
        self.tables.definitions.id(position).map(DefinitionId)
    }

    fn environment_at(&self, position: usize) -> Option<EnvironmentId> {
        self.tables.environments.id(position).map(EnvironmentId)
    }

    /// The raw owner a handle names; `None` for a removed one.
    pub(crate) fn raw_owner(&self, owner: OwnerId) -> Option<Owner> {
        let t = &self.tables;
        // The run and position of an entity of a container's list.
        let held = |id: EntityId| -> Option<(usize, usize)> {
            use crate::tables::Elem;
            let run = t.run(self.entities_of(id)?)?;
            let (within, kind, n) = match id {
                EntityId::Vertex(i) => (i.within, Elem::Vertex, i.n),
                EntityId::Edge(i) => (i.within, Elem::Edge, i.n),
                EntityId::Face(i) => (i.within, Elem::Face, i.n),
                EntityId::Curve(i) => (i.within, Elem::Curve, i.n),
                EntityId::SectionPlane(i) => (i.within, Elem::SectionPlane, i.n),
                EntityId::GuidePoint(i) => (i.within, Elem::GuidePoint, i.n),
                EntityId::Polyline(i) => (i.within, Elem::Polyline, i.n),
                EntityId::Instance(i) => return t.placement(i).map(|p| (p.0, p.1)),
                EntityId::Image(i) => return t.image(i).map(|p| (p.0, p.1)),
                _ => return None,
            };
            // `entities_of` found the handle, so the length does not matter.
            let at = t.elements.position(within, kind, n, usize::MAX)?;
            Some((run, at))
        };
        Some(match owner {
            OwnerId::Model => Owner::Model,
            OwnerId::Definition(i) => Owner::Definition(t.definitions.position(i.0)?),
            OwnerId::Material(i) => Owner::Material(t.materials.position(i.0)?),
            OwnerId::Layer(i) => Owner::Layer(t.layers.position(i.0)?),
            OwnerId::Face(i) => held(i.into()).map(|(r, p)| Owner::Face(r, p))?,
            OwnerId::Vertex(i) => held(i.into()).map(|(r, p)| Owner::Vertex(r, p))?,
            OwnerId::Edge(i) => held(i.into()).map(|(r, p)| Owner::Edge(r, p))?,
            OwnerId::Curve(i) => held(i.into()).map(|(r, p)| Owner::Curve(r, p))?,
            OwnerId::Instance(i) => held(i.into()).map(|(r, p)| Owner::Instance(r, p))?,
            OwnerId::Image(i) => held(i.into()).map(|(r, p)| Owner::Image(r, p))?,
            OwnerId::SectionPlane(i) => held(i.into()).map(|(r, p)| Owner::SectionPlane(r, p))?,
            OwnerId::GuidePoint(i) => held(i.into()).map(|(r, p)| Owner::GuidePoint(r, p))?,
            OwnerId::Polyline(i) => held(i.into()).map(|(r, p)| Owner::Polyline(r, p))?,
            OwnerId::Guide(i) => Owner::Guide(t.guides.position(i.0)?),
            OwnerId::Text(i) => Owner::Text(t.texts.position(i.0)?),
            OwnerId::Dimension(i) => Owner::Dimension(t.dimensions.position(i.0)?),
            OwnerId::RadialDimension(i) => {
                Owner::RadialDimension(t.radial_dimensions.position(i.0)?)
            }
            OwnerId::RenderingOptions => Owner::RenderingOptions,
            OwnerId::CurrentStyle => Owner::CurrentStyle,
            OwnerId::Axes => Owner::Axes,
            OwnerId::ShadowInfo => Owner::ShadowInfo,
            OwnerId::LineStyle(i) => Owner::LineStyle(i),
            OwnerId::Scene(i) => Owner::Scene(t.scenes.position(i.0)?),
            OwnerId::SceneRendering(i) => Owner::SceneRendering(t.scenes.position(i.0)?),
            OwnerId::LayerFolder(i) => Owner::LayerFolder(t.folders.position(i.0)?),
            OwnerId::HatchPattern(i) => Owner::HatchPattern(t.hatch_patterns.position(i.0)?),
            OwnerId::Style(i) => Owner::Style(t.styles.position(i.0)?),
            OwnerId::SceneShadowInfo(i) => Owner::SceneShadowInfo(t.scenes.position(i.0)?),
            OwnerId::SceneAxes(i) => Owner::SceneAxes(t.scenes.position(i.0)?),
            OwnerId::Materials => Owner::Materials,
            OwnerId::Layers => Owner::Layers,
            OwnerId::Definitions => Owner::Definitions,
            OwnerId::Scenes => Owner::Scenes,
            OwnerId::Styles => Owner::Styles,
            OwnerId::LineStyles => Owner::LineStyles,
            OwnerId::HatchPatterns => Owner::HatchPatterns,
            OwnerId::Environments => Owner::Environments,
        })
    }

    /// Every attribute dictionary of an owner, in the order the model holds
    /// them; empty for a removed owner.
    pub fn attributes(&self, owner: OwnerId) -> Vec<&Dictionary> {
        let Some(owner) = self.raw_owner(owner) else {
            return Vec::new();
        };
        let held = self.raw.dictionaries_of(owner).iter();
        held.filter_map(|&at| self.raw.dictionaries.get(at))
            .flat_map(|d| &d.dictionaries)
            .collect()
    }

    /// The container and handle of a listed entry that is not a vertex, and
    /// its place in the order of the lists: the containers (the model's own
    /// entities, then each definition's), then the kinds, then the file.
    fn sharer(&self, p: &Place) -> Option<((usize, Kind, usize), EntityId)> {
        let within = if p.kind.is_annotation() {
            self.entities_of_map(p.list)?
        } else {
            self.tables.owner(p.list?)?
        };
        let rank = match within {
            Entities::Root => 0,
            Entities::Definition(d) => self.tables.definitions.position(d.0)?.saturating_add(1),
        };
        let id = self.entity_at(within, p.kind, p.position)?;
        Some(((rank, p.kind, p.position), id))
    }

    /// The entity a persistent id in a list names, whatever its kind: the
    /// last of the model's own in the order they are written, else the first
    /// of the definitions'. The writers resolve the id so.
    pub(crate) fn named(&self, pid: u32) -> Option<EntityId> {
        match self.raw.with_pid(pid) {
            [] => None,
            [only] => Some(self.sharer(only)?.1),
            _ => {
                let chosen = self.raw.named_among(pid, |all| self.choose_shared(all))?;
                Some(self.sharer(&chosen)?.1)
            }
        }
    }

    /// The entry each shared persistent id names, worked out once for all.
    fn choose_shared(&self, all: &HashMap<u32, Vec<Place>>) -> HashMap<u32, Place> {
        let mut order = None;
        let shared = all.iter().filter(|(_, places)| places.len() > 1);
        let chosen = shared.filter_map(|(&pid, places)| {
            let held = places.iter().filter_map(|p| Some((self.sharer(p)?.0, *p)));
            let held: Vec<_> = held.collect();
            let own = held.iter().filter(|h| h.0 .0 == 0).max_by_key(|h| h.0);
            let first = own.or_else(|| {
                let order = order.get_or_insert_with(|| crate::ids::written_places(&self.raw));
                // A definition's rank is one past its position.
                held.iter().min_by_key(|h| {
                    let rank = h.0 .0.checked_sub(1);
                    (rank.and_then(|r| order.get(r)).copied(), h.0)
                })
            });
            Some((pid, first?.1))
        });
        chosen.collect()
    }

    /// The current view.
    ///
    /// An unset setting is written as the target container's default, so it
    /// can read back differently from the two containers.
    pub fn camera(&self) -> Option<Camera> {
        self.raw.camera.as_ref().map(Camera::of)
    }

    /// The display settings.
    ///
    /// An unset setting is written as the target container's default, so it
    /// can read back differently from the two containers.
    pub fn rendering(&self) -> Option<&RenderingOptions> {
        self.raw.rendering.as_ref()
    }

    /// The shadow settings.
    ///
    /// An unset setting is written as the target container's default, so it
    /// can read back differently from the two containers.
    pub fn shadows(&self) -> Option<&ShadowInfo> {
        self.raw.shadows.as_ref()
    }

    /// The unit settings.
    pub fn units(&self) -> &Units {
        &self.raw.units
    }

    /// The model's drawing axes.
    pub fn axes(&self) -> Option<Axes> {
        self.raw.axes.as_ref().map(Axes::of)
    }

    /// The animation settings.
    pub fn animation(&self) -> &Animation {
        &self.raw.animation
    }

    /// The selected scene.
    pub fn selected_scene(&self) -> Option<SceneId> {
        let at = self.raw.selected_scene?;
        self.tables.scenes.id(at).map(SceneId)
    }

    /// The active style: the stored one, else the first; `None` only for a
    /// model with no style.
    pub fn active_style(&self) -> Option<StyleId> {
        let styles = &self.tables.styles;
        let stored = self.raw.active_style.and_then(|i| styles.id(i));
        stored.or_else(|| styles.id(0)).map(StyleId)
    }

    /// The material the paint tool applies.
    pub fn current_material(&self) -> Option<MaterialId> {
        self.material_at(self.raw.current_material?)
    }

    /// The environment in use.
    pub fn current_environment(&self) -> Option<EnvironmentId> {
        self.environment_at(self.raw.features.current_environment?)
    }

    /// The coordinate reference system.
    pub fn coordinate_reference(&self) -> Option<&Crs> {
        self.raw.features.crs.as_ref()
    }

    /// The hatch drawn on section cuts, as the display settings hold it.
    pub fn render_hatch(&self) -> Option<&RenderHatch> {
        self.raw.features.render_hatch.as_ref()
    }

    /// Whether the current settings are marked as modified from the active
    /// style's.
    pub fn style_modified(&self) -> bool {
        self.raw.modified_flag()
    }

    /// The record of current settings that differ from the active style's.
    pub fn current_style(&self) -> Option<&CurrentStyle> {
        self.raw.features.current_style.as_ref()
    }

    /// The location as a written file would store it: from the model's
    /// `GeoReference` dictionary, or from the location entries of a model
    /// that holds no dictionaries.
    pub fn geo_location(&self) -> Option<GeoLocation> {
        let raw = &self.raw;
        if raw.dictionaries.is_empty() {
            let keys = [
                NORTH,
                LATITUDE,
                LONGITUDE,
                TRANSLATION_X,
                TRANSLATION_Y,
                USES,
            ];
            let entry = |k: &str| raw.attributes.iter().find(|a| a.key == k);
            if !raw.geo_located && keys.iter().all(|k| entry(k).is_none()) {
                return None;
            }
            return Some(GeoLocation::of(|k| match entry(k).map(|a| &a.value) {
                Some(crate::AttrValue::Int(i)) => Some(f64::from(*i)),
                Some(crate::AttrValue::F64(x)) => Some(*x),
                Some(crate::AttrValue::Bool(b)) => Some(f64::from(u8::from(*b))),
                // A writer stores the flag when no entry says.
                None if k == USES => Some(f64::from(u8::from(raw.geo_located))),
                None => None,
            }));
        }
        let held = self.attributes(OwnerId::Model);
        let found = held.iter().find(|d| d.name == "GeoReference")?;
        Some(GeoLocation::of(|k| {
            let entry = found.entries.iter().find(|e| e.0 == k);
            entry.map(|e| number(&e.1))
        }))
    }

    /// Whether textures are drawn anti-aliased; `None` when the model does
    /// not say.
    pub fn anti_aliased_textures(&self) -> Option<bool> {
        self.raw.anti_aliased_textures
    }

    /// The defaults for new texts.
    pub fn text_defaults(&self) -> Option<TextDefaults> {
        let d = self.raw.text_defaults.as_ref()?;
        let [r, g, b, a] = d.leader_text_color;
        let [sr, sg, sb, sa] = d.screen_text_color;
        Some(TextDefaults {
            font: self.font_at(d.font),
            screen_font: self.font_at(d.screen_font),
            arrow: d.arrow,
            leader_text_color: crate::Color::new(r, g, b, a),
            screen_text_color: crate::Color::new(sr, sg, sb, sa),
            leader: d.leader,
        })
    }

    /// The defaults for new dimensions.
    pub fn dimension_defaults(&self) -> Option<DimensionDefaults> {
        let d = self.raw.dimension_defaults.as_ref()?;
        let [r, g, b, a] = d.color;
        Some(DimensionDefaults {
            font: self.font_at(d.font),
            aligned: d.aligned,
            arrow: d.arrow,
            text_position: d.text_position,
            color: crate::Color::new(r, g, b, a),
            highlight_non_associated: d.highlight_non_associated,
            radius_prefix: d.radius_prefix,
            hide_foreshortened: d.hide_foreshortened,
            hide_small: d.hide_small,
        })
    }
}

/// A scene.
#[derive(Clone, Copy)]
pub struct SceneRef<'a> {
    model: &'a Model,
    position: usize,
    scene: &'a crate::settings::Scene,
}

impl<'a> SceneRef<'a> {
    /// The scene's name.
    pub fn name(&self) -> &'a str {
        &self.scene.name
    }

    /// The description.
    pub fn description(&self) -> &'a str {
        &self.scene.description
    }

    /// The flags of a scene of a stream-container file of 2017 or earlier
    /// past the seven properties every release shares.
    pub fn stream_flags(&self) -> u32 {
        self.scene.stream_flags
    }

    /// Which properties the scene saves. The environment bit is
    /// [`saves_environment`](Self::saves_environment): a page of a file
    /// older than the property reads as saving it with no environment,
    /// which is what a write for a release that has the property stores.
    pub fn saved(&self) -> SceneProperties {
        let bit = SceneProperties::ENVIRONMENT;
        let other = self.scene.saved.0 & !bit;
        SceneProperties(other | if self.saves_environment() { bit } else { 0 })
    }

    /// The camera, when the scene saves one.
    pub fn camera(&self) -> Option<Camera> {
        self.scene.camera.as_ref().map(Camera::of)
    }

    /// The display settings, when the scene saves them.
    pub fn rendering(&self) -> Option<&'a RenderingOptions> {
        self.scene.rendering.as_ref()
    }

    /// The shadow settings, when the scene saves them.
    pub fn shadows(&self) -> Option<&'a ShadowInfo> {
        self.scene.shadows.as_ref()
    }

    /// The drawing axes, when the scene saves them.
    pub fn axes(&self) -> Option<Axes> {
        self.scene.axes.as_ref().map(Axes::of)
    }

    /// The first style with the name the scene gives.
    pub fn style(&self) -> Option<StyleId> {
        let name = self.scene.style.as_ref()?;
        let at = self.model.raw.style_named(name)?;
        self.model.tables.styles.id(at).map(StyleId)
    }

    /// The name of the scene's style as stored; empty when it saves none.
    pub fn style_name(&self) -> &'a str {
        self.scene.style.as_deref().unwrap_or_default()
    }

    /// The entities the scene hides: one for each stored persistent id, in
    /// the stored order. Where entities other than vertices share an id, it
    /// names one of the model's own entities if it has any, else one of a
    /// definition's: the one a write keeps the id on. An id that only a
    /// vertex has names nothing.
    pub fn hidden_entities(&self) -> Vec<EntityId> {
        let pids = self.scene.hidden_entities.iter();
        pids.filter_map(|&pid| self.model.named(pid)).collect()
    }

    /// The section planes that are active on the scene: for each stored
    /// persistent id, the entity it names as in
    /// [`hidden_entities`](Self::hidden_entities), where that is a section
    /// plane. An id that names an entity of another kind names no plane, as
    /// a write keeps it on that entity.
    pub fn active_section_planes(&self) -> Vec<SectionPlaneId> {
        let pids = self.scene.active_section_planes.iter();
        pids.filter_map(|&pid| match self.model.named(pid)? {
            EntityId::SectionPlane(id) => Some(id),
            _ => None,
        })
        .collect()
    }

    /// The persistent ids the scene stores for the entities it hides, in
    /// the stored order, including an id that no entity holds.
    ///
    /// [`hidden_entities`](Self::hidden_entities) gives one entity for each
    /// id. More than one entity can hold an id, a group and a guide point
    /// for instance, and with these ids a caller can hide every holder.
    pub fn hidden_entity_persistent_ids(&self) -> &'a [u32] {
        &self.scene.hidden_entities
    }

    /// The persistent ids the scene stores for its active section planes,
    /// in the stored order, including an id that no entity holds.
    ///
    /// [`active_section_planes`](Self::active_section_planes) gives a plane
    /// for an id only where the one entity it resolves the id to is a
    /// section plane.
    pub fn active_section_plane_persistent_ids(&self) -> &'a [u32] {
        &self.scene.active_section_planes
    }

    /// The layers the scene hides.
    pub fn hidden_layers(&self) -> Vec<LayerId> {
        let held = self.scene.hidden_layers.iter();
        held.filter_map(|&i| self.model.layer_at(i)).collect()
    }

    /// Whether the scene takes part in the animation.
    pub fn in_animation(&self) -> bool {
        self.scene.in_animation
    }

    /// The preview image, a PNG.
    pub fn thumbnail(&self) -> Option<&'a [u8]> {
        self.scene.thumbnail.as_deref()
    }

    /// The photo of a Match Photo scene.
    pub fn match_photo(&self) -> Option<&'a MatchPhoto> {
        self.scene.match_photo.as_ref()
    }

    /// What the page holds beyond its saved properties.
    pub fn page_extras(&self) -> Option<PageExtras> {
        let model = self.model;
        let at = model.raw.keyed(Keyed::ScenePage, self.position)?;
        let (_, extra) = model.raw.features.scene_pages.get(at)?;
        let count = model.raw.folder_count();
        let hidden = extra.hidden_layer_folders.iter();
        Some(PageExtras {
            hidden_layer_folders: hidden
                .filter(|&&i| i < count)
                .filter_map(|&i| model.tables.folders.id(i).map(LayerFolderId))
                .collect(),
            display_name: extra.display_name.clone(),
            transition_s: extra.transition_s,
            delay_s: extra.delay_s,
        })
    }

    fn page_environment(&self) -> Option<&'a crate::PageEnvironment> {
        let raw = &self.model.raw;
        let at = raw.keyed(Keyed::SceneEnvironment, self.position)?;
        raw.features.scene_environment.get(at).map(|p| &p.1)
    }

    /// The page's environment.
    pub fn environment(&self) -> Option<EnvironmentId> {
        let at = self.page_environment()?.environment?;
        self.model.environment_at(at)
    }

    /// Whether the page saves the environment property. A page that holds
    /// no entry for it, as every page of a file older than the property,
    /// saves it and names no environment.
    pub fn saves_environment(&self) -> bool {
        self.page_environment().is_none_or(|p| p.saved)
    }
}

/// A style.
#[derive(Clone, Copy)]
pub struct StyleRef<'a> {
    style: &'a crate::settings::Style,
}

impl<'a> StyleRef<'a> {
    /// The style's name.
    pub fn name(&self) -> &'a str {
        &self.style.name
    }

    /// The description.
    pub fn description(&self) -> &'a str {
        &self.style.description
    }

    /// The style's identifier, 16 bytes in hex.
    pub fn guid(&self) -> &'a str {
        &self.style.guid
    }

    /// The display settings the style holds.
    pub fn settings(&self) -> &'a RenderingOptions {
        &self.style.settings
    }

    /// The style's watermarks.
    pub fn watermarks(&self) -> &'a [Watermark] {
        &self.style.watermarks
    }

    /// The strokes of a sketchy-edge style.
    pub fn strokes(&self) -> Option<&'a Strokes> {
        self.style.strokes.as_ref()
    }

    /// The items the settings do not name.
    pub fn items(&self) -> &'a [StyleItem] {
        &self.style.items
    }
}

/// A font of texts and dimensions.
#[derive(Clone, Copy)]
pub struct FontRef<'a> {
    font: &'a crate::settings::Font,
}

impl<'a> FontRef<'a> {
    /// The family name.
    pub fn family(&self) -> &'a str {
        &self.font.family
    }

    /// Bold.
    pub fn bold(&self) -> bool {
        self.font.bold
    }

    /// Italic.
    pub fn italic(&self) -> bool {
        self.font.italic
    }

    /// The size in points.
    pub fn size_pt(&self) -> u32 {
        self.font.size_pt
    }

    /// Sized by [`height`](Self::height) rather than in points.
    pub fn model_height(&self) -> bool {
        self.font.model_height
    }

    /// The height in the model, inches.
    pub fn height(&self) -> f64 {
        self.font.twin.inches_of(self.font.height_m, inch)
    }

    /// Everything the font holds.
    pub fn data(&self) -> FontData {
        FontData {
            family: self.family().to_owned(),
            bold: self.bold(),
            italic: self.italic(),
            size_pt: self.size_pt(),
            model_height: self.model_height(),
            height: self.height(),
        }
    }
}

/// The views of the kinds that are read as their raw struct.
macro_rules! value_view {
    ($(#[$doc:meta])* $view:ident, $data:ty) => {
        $(#[$doc])*
        #[derive(Clone, Copy)]
        pub struct $view<'a> {
            data: &'a $data,
        }

        impl<'a> $view<'a> {
            /// The name.
            pub fn name(&self) -> &'a str {
                &self.data.name
            }

            /// Everything it holds.
            pub fn data(&self) -> &'a $data {
                self.data
            }
        }

        view_debug!($view, "name": |v| v.name());
    };
}

value_view!(
    /// A watermark of the current view.
    WatermarkRef,
    Watermark
);
value_view!(
    /// A classification schema.
    ClassificationRef,
    Classification
);
value_view!(
    /// A hatch pattern.
    HatchPatternRef,
    HatchPattern
);
value_view!(
    /// An environment.
    EnvironmentRef,
    Environment
);

/// A snap.
#[derive(Clone, Copy)]
pub struct SnapRef<'a> {
    model: &'a Model,
    snap: &'a crate::Snap,
}

impl SnapRef<'_> {
    /// The definition that holds it; `None` for the model itself.
    pub fn definition(&self) -> Option<DefinitionId> {
        self.model.definition_at(self.snap.definition?)
    }

    /// The persistent id; 0 when the file gives none.
    pub fn persistent_id(&self) -> u32 {
        self.snap.pid
    }

    /// The position, inches.
    pub fn position(&self) -> [f64; 3] {
        self.snap.position_in()
    }

    /// The unit normal.
    pub fn normal(&self) -> [f64; 3] {
        self.snap.normal
    }

    /// The x axis crossed with the normal, as stored.
    pub fn third_axis(&self) -> [f64; 3] {
        self.snap.third_axis
    }

    /// The x axis.
    pub fn x_axis(&self) -> [f64; 3] {
        self.snap.x_axis
    }

    /// The kind (a candidate).
    pub fn kind(&self) -> u32 {
        self.snap.kind
    }

    /// Everything but the definition.
    pub fn data(&self) -> SnapData {
        SnapData {
            position: self.position(),
            normal: self.normal(),
            third_axis: self.third_axis(),
            x_axis: self.x_axis(),
            kind: self.kind(),
        }
    }
}

/// A procedure: what made the content of a definition.
#[derive(Clone, Copy)]
pub struct ProcedureRef<'a> {
    model: &'a Model,
    procedure: &'a crate::Procedure,
}

impl<'a> ProcedureRef<'a> {
    /// The definition whose procedure it is.
    pub fn definition(&self) -> Option<DefinitionId> {
        self.model.definition_at(self.procedure.definition)
    }

    /// The procedure's name.
    pub fn name(&self) -> &'a str {
        &self.procedure.name
    }

    /// The version (a candidate).
    pub fn version(&self) -> u32 {
        self.procedure.version
    }

    /// Flags (a candidate).
    pub fn flags(&self) -> u32 {
        self.procedure.flags
    }

    /// The parameters, a JSON document.
    pub fn parameters(&self) -> &'a str {
        &self.procedure.parameters
    }

    /// The placements it made.
    pub fn results(&self) -> Vec<ProcedureResult> {
        let model = self.model;
        let results = self.procedure.results.iter();
        results
            .map(|r| ProcedureResult {
                definition: model.definition_at(r.definition),
                transform: Transform(r.transform),
                material: model.material_of_slot(r.material),
                layer: data_layer(model, model.layer_of_slot(r.layer)),
                is_group: r.is_group,
                hidden: r.hidden,
                casts_shadows: r.casts_shadows,
                receives_shadows: r.receives_shadows,
                locked: r.locked,
                guid: r.guid.clone(),
            })
            .collect()
    }

    /// Everything but the definition.
    pub fn data(&self) -> ProcedureData {
        ProcedureData {
            name: self.name().to_owned(),
            version: self.version(),
            flags: self.flags(),
            parameters: self.parameters().to_owned(),
            results: self.results(),
        }
    }
}

view_debug!(SceneRef,
    "name": |v| v.name(),
    "saved": |v| v.saved(),
);
view_debug!(StyleRef,
    "name": |v| v.name(),
    "guid": |v| v.guid(),
);
view_debug!(FontRef,
    "family": |v| v.family(),
    "size_pt": |v| v.size_pt(),
);
view_debug!(SnapRef,
    "persistent_id": |v| v.persistent_id(),
    "position": |v| v.position(),
);
view_debug!(ProcedureRef,
    "name": |v| v.name(),
    "definition": |v| v.definition(),
);
