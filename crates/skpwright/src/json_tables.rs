//! The members of each struct of the JSON document: one table a struct,
//! which writes, reads and describes it.
//!
//! A key is the getter's or the public field's name where there is one, else
//! the raw field's. A change here changes the schema, which a test holds
//! equal to `api/skpwright.schema.json`.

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

use serde_json::{json, Map, Value as Json};

use crate::edit_scene::NOT_SAVED;
use crate::features::{
    Crs, CurrentStyle, Environment, EnvironmentImage, HatchLine, HatchPattern, HatchTexture,
    PageEnvironment, PageExtras, PbrMaterial, PbrTexture, Procedure, ProcedureKind,
    ProcedureResult, RenderHatch, Snap,
};
use crate::json_read::{Path, Reader};
use crate::json_refs::{
    AnchorJson, AnyPid, At, Definition as OfDefinition, DefinitionRef, EdgePid,
    Environment as OfEnvironment, Font as OfFont, HatchPattern as OfHatch, InRun, Layer as OfLayer,
    LayerFolder as OfFolder, LayerSlot, Material as OfMaterial, MaterialSlot, RunPid,
    Scene as OfScene, Style as OfStyle, Vertex, Within,
};
use crate::json_shape::{
    exact, fields, names, object, read_list, tagged, Bytes, Codec, Computed, Defs, Derived, Fields,
    List, Obj, Opt, Pairs, Plain, Scalar,
};
use crate::json_write::Writer;
use crate::raw_types::{Arc, AttrValue, Attribute, Image};
use crate::settings::{
    Animation, Axes, Behavior, Camera, Dimension, DimensionDefaults, Font, Leader, MatchPhoto,
    RadialDimension, RenderingOptions, Scene, SceneProperties, ShadowInfo, Strokes, Style,
    StyleItem, StyleValue, Text, TextDefaults, Units, Watermark,
};
use crate::ProcedureData;
use crate::{
    Classification, Container, Curve, Definition, DefinitionKind, Diagnostic, Error, FaceTexture,
    Guide, GuidePoint, ImageOwn, ImagePlacement, Instance, Layer, Material, MeshEdge, MeshFace,
    Owner, PlacedInstance, Polyline, RawModel, RunFilterReason, SaveEntry, SectionPlane, INCH,
};

/// Inches the model stores divided by 39.37…: the description of such a key.
const DIVIDED: &str = "Inches, stored as meters: divided by 39.37007874015748.";
const MULTIPLIED: &str = "Inches, stored as meters: times 0.0254.";

const IDENTITY: [f64; 13] = [
    1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
];

// ---- small values

/// A color as `{"r", "g", "b", "a"}`.
pub(crate) struct Colour;

impl Codec<[u8; 4]> for Colour {
    fn write(v: &[u8; 4], w: &mut Writer<'_>) {
        w.open('{');
        for (key, v) in ["r", "g", "b", "a"].into_iter().zip(v) {
            w.key(key);
            v.put(w);
        }
        w.close('}');
    }
    fn read(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<[u8; 4], Error> {
        let keys = ["r", "g", "b", "a"];
        let mut out = [0; 4];
        let held = crate::json_shape::members(x, at, keys)?;
        for ((out, x), key) in out.iter_mut().zip(held).zip(keys) {
            *out = u8::take(x, r, &Path::Key(at, key))?;
        }
        Ok(out)
    }
    fn same(a: &[u8; 4], b: &[u8; 4]) -> bool {
        a == b
    }
    fn schema(defs: &mut Defs) -> Json {
        let one = u8::shape(defs);
        defs.entry("color")
            .or_insert_with(|| exact(json!({ "r": one, "g": one, "b": one, "a": one })));
        json!({ "$ref": "#/$defs/color" })
    }
}

names!(Container { "stream" = Stream, "archive" = Archive, "unknown" = Unknown });
names!(DefinitionKind { "component" = Component, "group" = Group, "image" = Image });
names!(Leader { "none" = None, "view_based" = ViewBased, "pushpin" = Pushpin });

impl Scalar for SceneProperties {
    fn put(&self, w: &mut Writer<'_>) {
        self.0.put(w);
    }
    fn take(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<SceneProperties, Error> {
        u32::take(x, r, at).map(SceneProperties)
    }
    fn same_bits(&self, other: &SceneProperties) -> bool {
        self == other
    }
    fn shape(defs: &mut Defs) -> Json {
        u32::shape(defs)
    }
}

/// The transform's 13 numbers.
type Numbers = Plain;

type Texts = List<Pairs<Plain, Plain>>;

// ---- settings

/// The inches held for the arc's lengths by the stream container's reader,
/// which divides, given as the getters' inches.
fn arc_center(a: &mut Arc, inches: [f64; 3]) {
    a.center_m = inches.map(|x| x / INCH);
    a.twins.center = crate::twin::Twin::new(inches, a.center_m);
}
fn arc_x_axis(a: &mut Arc, inches: [f64; 3]) {
    a.x_axis_m = inches.map(|x| x / INCH);
    a.twins.x_axis = crate::twin::Twin::new(inches, a.x_axis_m);
}
fn arc_y_axis(a: &mut Arc, inches: [f64; 3]) {
    a.y_axis_m = inches.map(|x| x / INCH);
    a.twins.y_axis = crate::twin::Twin::new(inches, a.y_axis_m);
}
fn arc_radius(a: &mut Arc, inches: f64) {
    a.radius_m = inches / INCH;
    a.twins.radius = crate::twin::Twin::new(inches, a.radius_m);
}

fields! {
    ArcJson("arc"): Arc = Arc::default();
    all "normal" normal: Plain;
    all "start_rad" start_rad: Plain;
    all "end_rad" end_rad: Plain;
    @lengths {
        all "center" center_m, twins.center: Arc::center_in, arc_center, DIVIDED;
        all "x_axis" x_axis_m, twins.x_axis: Arc::x_axis_in, arc_x_axis, DIVIDED;
        all "y_axis" y_axis_m, twins.y_axis: Arc::y_axis_in, arc_y_axis, DIVIDED;
        all "radius" radius_m, twins.radius: Arc::radius_in, arc_radius, DIVIDED;
    }
    @twins { "angles" twins.angles; }
}

/// The view direction of a camera of release 3, with the eye and target it
/// was read with.
impl crate::json_shape::Pair<()> for crate::twin::Direction {
    fn same(&self, other: &Self) -> bool {
        self.held()
            .map(|(a, b, c)| [a, b, c])
            .same_bits(&other.held().map(|(a, b, c)| [a, b, c]))
    }
    fn is_held(&self) -> bool {
        self.held().is_some()
    }
    fn put(&self, w: &mut Writer<'_>) {
        self.put_beside(w);
    }
    fn put_beside(&self, w: &mut Writer<'_>) {
        if let Some((direction, eye, target)) = self.held() {
            w.open('{');
            for (key, v) in [("direction", direction), ("eye", eye), ("target", target)] {
                w.key(key);
                v.put(w);
            }
            w.close('}');
        }
    }
    fn take(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<Self, Error> {
        Self::take_beside(x, r, at)
    }
    fn take_beside(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<Self, Error> {
        let [d, e, t] = crate::json_shape::members(x, at, ["direction", "eye", "target"])?;
        let of = |x, key| <[f64; 3]>::take(x, r, &Path::Key(at, key));
        Ok(Self::new(
            of(d, "direction")?,
            of(e, "eye")?,
            of(t, "target")?,
        ))
    }
    fn shape(defs: &mut Defs) -> Json {
        Self::shape_beside(defs)
    }
    fn shape_beside(defs: &mut Defs) -> Json {
        let point = <[f64; 3]>::shape(defs);
        exact(json!({ "direction": point, "eye": point, "target": point }))
    }
}

fields! {
    CameraJson("camera"): Camera = Camera::default();
    opt "up" up: Plain;
    opt "perspective" perspective: Plain;
    opt "fov_deg" fov_deg: Plain;
    opt "two_point_perspective" two_point_perspective: Plain;
    opt "description" description: Plain;
    opt "aspect_ratio" aspect_ratio: Plain;
    opt "scale_2d" scale_2d: Plain;
    opt "offset_2d" offset_2d: Plain;
    opt "image_width" image_width: Plain;
    @lengths {
        opt "eye" eye_m, twins.eye: Camera::eye_in, Camera::set_eye_in, DIVIDED;
        opt "target" target_m, twins.target: Camera::target_in, Camera::set_target_in, DIVIDED;
        opt "parallel_height" parallel_height_m, twins.parallel_height:
            Camera::parallel_height_in, Camera::set_parallel_height_in, DIVIDED;
    }
    @twins { "direction" twins.direction; }
    @undecoded { "undecoded" undecoded: Plain; }
}

fields! {
    AxesJson("axes"): Axes = Axes::default();
    opt "x" x: Plain;
    opt "y" y: Plain;
    opt "z" z: Plain;
    @lengths { opt "origin" origin_m, twin: Axes::origin_in, Axes::set_origin_in, DIVIDED; }
}

/// The display settings, by the table their readers use. A key holds the
/// field: the fog's distances are in meters.
pub(crate) struct RenderingJson;

impl RenderingJson {
    fn twins(v: &mut RenderingOptions) -> [(&'static str, &mut crate::twin::Twin<f64>); 2] {
        [
            ("fog_start_m", &mut v.fog_twins.start),
            ("fog_end_m", &mut v.fog_twins.end),
        ]
    }
}

fn put_setting(v: &crate::settings::RoValue, w: &mut Writer<'_>) {
    use crate::settings::RoValue;
    match v {
        RoValue::Bool(v) => v.put(w),
        RoValue::U32(v) => v.put(w),
        RoValue::Rgba(v) => v.put(w),
        RoValue::F64(v) => v.put(w),
        RoValue::F32(v) => v.put(w),
    }
}

impl Fields for RenderingJson {
    type T = RenderingOptions;
    const NAME: &'static str = "rendering_options";
    const LATE: &'static [&'static str] = &[];
    const KEYS: &'static [(&'static str, bool)] = &[];

    fn blank() -> RenderingOptions {
        RenderingOptions::default()
    }

    fn write_members(v: &RenderingOptions, w: &mut Writer<'_>) {
        let text = |v: &crate::settings::RoValue| {
            let mut w = Writer::bare();
            put_setting(v, &mut w);
            w.out
        };
        let blank = Self::blank().values();
        for ((name, value), (_, blank)) in v.values().into_iter().zip(blank) {
            // No field of the default is set where the value can be unset.
            let Some(value) = value else { continue };
            let text = text(&value);
            if blank.is_none_or(|b| self::text_of(&b) != text) {
                w.key(name);
                w.text(&text);
            }
        }
        let mut twins = v.clone();
        w.nested("stored", |w| {
            for (key, twin) in Self::twins(&mut twins) {
                if twin.held().is_some() {
                    w.key(key);
                    crate::json_shape::write_twin(&*twin, w);
                }
            }
        });
    }

    fn read_member(
        v: &mut RenderingOptions,
        key: &str,
        x: &Json,
        r: &Reader<'_>,
        at: &Path<'_>,
    ) -> Result<bool, Error> {
        use crate::settings::{RoKind, RoValue, RO_FIELDS};
        let Some(field) = RO_FIELDS.iter().find(|f| f.name == key) else {
            return Ok(false);
        };
        let value = match field.holds {
            RoKind::Bool => RoValue::Bool(Scalar::take(x, r, at)?),
            RoKind::U32 => RoValue::U32(Scalar::take(x, r, at)?),
            RoKind::Rgba => RoValue::Rgba(Scalar::take(x, r, at)?),
            RoKind::F64 => RoValue::F64(Scalar::take(x, r, at)?),
            RoKind::F32 => RoValue::F32(Scalar::take(x, r, at)?),
        };
        v.set(field.name, value);
        Ok(true)
    }

    fn read_stored(
        v: &mut RenderingOptions,
        key: &str,
        x: &Json,
        r: &Reader<'_>,
        at: &Path<'_>,
    ) -> Result<bool, Error> {
        for (name, twin) in Self::twins(v) {
            if name == key {
                *twin = crate::json_shape::read_twin(x, r, at)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn read_undecoded(
        _: &mut RenderingOptions,
        _: &str,
        _: &Json,
        _: &Reader<'_>,
        _: &Path<'_>,
    ) -> Result<bool, Error> {
        Ok(false)
    }

    fn properties(defs: &mut Defs) -> Map<String, Json> {
        use crate::settings::{RoKind, RO_FIELDS};
        let mut out = Map::new();
        let blank = Self::blank();
        for (field, (_, blank)) in RO_FIELDS.iter().zip(blank.values()) {
            let mut schema = match field.holds {
                RoKind::Bool => bool::shape(defs),
                RoKind::U32 => u32::shape(defs),
                RoKind::Rgba => <[u8; 4]>::shape(defs),
                RoKind::F64 => f64::shape(defs),
                RoKind::F32 => f32::shape(defs),
            };
            let default = blank.and_then(|b| serde_json::from_str(&text_of(&b)).ok());
            if let (Some(schema), Some(default)) = (schema.as_object_mut(), default) {
                schema.insert("default".into(), default);
            }
            out.insert(field.name.into(), schema);
        }
        let mut stored = Map::new();
        for (name, twin) in Self::twins(&mut Self::blank()) {
            stored.insert(name.into(), crate::json_shape::twin_schema(defs, &*twin));
        }
        crate::json_shape::nested(&mut out, stored, Map::new());
        out
    }
}

fn text_of(v: &crate::settings::RoValue) -> String {
    let mut w = Writer::bare();
    put_setting(v, &mut w);
    w.out
}

fields! {
    ShadowInfoJson("shadow_info"): ShadowInfo = ShadowInfo::default();
    opt "time" time: Plain;
    opt "city" city: Plain;
    opt "country" country: Plain;
    opt "longitude" longitude: Plain;
    opt "latitude" latitude: Plain;
    opt "tz_offset_h" tz_offset_h: Plain;
    opt "displayed" displayed: Plain;
    opt "on_faces" on_faces: Plain;
    opt "on_ground" on_ground: Plain;
    opt "from_edges" from_edges: Plain;
    opt "light" light: Plain;
    opt "dark" dark: Plain;
    opt "use_sun_for_shading" use_sun_for_shading: Plain;
    opt "daylight_saving" daylight_saving: Plain;
    opt "north" north: Plain;
    opt "north_displayed" north_displayed: Plain;
}

fields! {
    UnitsJson("units"): Units = RawModel::default().units;
    opt "length_format" length_format: Plain;
    opt "length_unit" length_unit: Plain;
    opt "length_precision" length_precision: Plain;
    opt "angle_precision" angle_precision: Plain;
    opt "length_snap" length_snap: Plain;
    opt "length_snap_length" length_snap_length: Plain;
    opt "angle_snap" angle_snap: Plain;
    opt "snap_angle" snap_angle: Plain;
    opt "suppress_units_display" suppress_units_display: Plain;
    opt "force_inch_display" force_inch_display: Plain;
    opt "area_unit" area_unit: Plain;
    opt "volume_unit" volume_unit: Plain;
    opt "area_precision" area_precision: Plain;
    opt "volume_precision" volume_precision: Plain;
}

fields! {
    AnimationJson("animation"): Animation = RawModel::default().animation;
    opt "transitions" transitions: Plain;
    opt "transition_s" transition_s: Plain;
    opt "delay_s" delay_s: Plain;
    opt "loop_slideshow" loop_slideshow: Plain;
}

fields! {
    TextDefaultsJson("text_defaults"): TextDefaults = TextDefaults::default();
    opt "font" font: Opt<At<OfFont>>;
    opt "screen_font" screen_font: Opt<At<OfFont>>;
    opt "arrow" arrow: Plain;
    opt "leader_text_color" leader_text_color: Colour;
    opt "screen_text_color" screen_text_color: Colour;
    opt "leader" leader: Plain;
}

fields! {
    DimensionDefaultsJson("dimension_defaults"): DimensionDefaults = DimensionDefaults::default();
    opt "font" font: Opt<At<OfFont>>;
    opt "aligned" aligned: Plain;
    opt "arrow" arrow: Plain;
    opt "text_position" text_position: Plain;
    opt "color" color: Colour;
    opt "highlight_non_associated" highlight_non_associated: Plain;
    opt "radius_prefix" radius_prefix: Plain;
    opt "hide_foreshortened" hide_foreshortened: Plain;
    opt "hide_small" hide_small: Plain;
}

tagged! {
    AttrValueJson("option_value"): AttrValue;
    "int" Int { 0 v "value": Plain }
    "f64" F64 { 0 v "value": Plain }
    "bool" Bool { 0 v "value": Plain }
}

fields! {
    AttributeJson("option"): Attribute = Attribute { key: String::new(), value: AttrValue::Int(0) };
    req "key" key: Plain;
    req "value" value: AttrValueJson;
}

// ---- features

fields! {
    HatchLineJson("hatch_line"): HatchLine = HatchLine::default();
    opt "angle" angle: Plain;
    opt "origin" origin: Plain;
    opt "shift" shift: Plain;
    opt "offset" offset: Plain;
    opt "dashes" dashes: Plain;
}

fields! {
    HatchTextureJson("hatch_texture"): HatchTexture = HatchTexture {
        id: 0, path: String::new(), file_name: String::new(), png: Vec::new(),
    };
    opt "id" id: Plain;
    opt "path" path: Plain;
    opt "file_name" file_name: Plain;
    opt "png" png: Bytes;
}

fields! {
    RenderHatchJson("render_hatch"): RenderHatch = RenderHatch::default();
    opt "color" color: Plain;
    opt "x_scale" x_scale: Plain;
    opt "y_scale" y_scale: Plain;
    opt "rotation" rotation: Plain;
    opt "pat_name" pat_name: Plain;
    opt "lines" lines: List<Obj<HatchLineJson>>;
    opt "texture_slots" texture_slots: List<Bytes>;
}

fields! {
    CurrentStyleJson("current_style"): CurrentStyle = CurrentStyle {
        name: String::new(), description: String::new(), modified: false,
    };
    opt "name" name: Plain;
    opt "description" description: Plain;
    opt "modified" modified: Plain;
}

fields! {
    ProcedureKindJson("procedure_kind"): ProcedureKind = ProcedureKind {
        name: String::new(), description: String::new(),
    };
    req "name" name: Plain;
    opt "description" description: Plain;
}

fields! {
    CrsJson("coordinate_reference"): Crs = Crs::default();
    opt "eastings" eastings: Plain;
    opt "northings" northings: Plain;
    opt "height" height: Plain;
    opt "x_axis" x_axis: Plain;
    opt "scale" scale: Plain;
    opt "name" name: Plain;
    opt "description" description: Plain;
    opt "map_zone" map_zone: Plain;
    opt "geodetic_datum" geodetic_datum: Plain;
    opt "vertical_datum" vertical_datum: Plain;
    opt "map_projection" map_projection: Plain;
    opt "map_unit" map_unit: Plain;
    opt "map_unit_meters" map_unit_meters: Plain;
    opt "tgl_id" tgl_id: Plain;
    opt "calibration_file_name" calibration_file_name: Plain;
    opt "unknown" unknown: List<Pairs<Plain, Bytes>>;
}

fields! {
    PbrTextureJson("pbr_texture"): PbrTexture = PbrTexture::default();
    opt "id" id: Plain;
    opt "path" path: Plain;
    opt "file_name" file_name: Plain;
    opt "png" png: Bytes;
    opt "other_attrs" other_attrs: Texts;
}

fields! {
    PbrJson("pbr_material"): PbrMaterial = PbrMaterial::default();
    opt "workflow" workflow: Plain;
    opt "promo_state" promo_state: Plain;
    opt "trans_unused" trans_unused: Plain;
    opt "enable_metalness" enable_metalness: Plain;
    opt "enable_roughness" enable_roughness: Plain;
    opt "enable_normal" enable_normal: Plain;
    opt "enable_occlusion" enable_occlusion: Plain;
    opt "roughness_texture_invert" roughness_texture_invert: Plain;
    opt "metallic_factor" metallic_factor: Plain;
    opt "roughness_factor" roughness_factor: Plain;
    opt "normal_map_style" normal_map_style: Plain;
    opt "normal_scale" normal_scale: Plain;
    opt "occlusion_strength" occlusion_strength: Plain;
    opt "base_color_factor" base_color_factor: Plain;
    opt "scale" scale: Plain;
    opt "metallic" metallic: Opt<Obj<PbrTextureJson>>;
    opt "roughness" roughness: Opt<Obj<PbrTextureJson>>;
    opt "normal" normal: Opt<Obj<PbrTextureJson>>;
    opt "occlusion" occlusion: Opt<Obj<PbrTextureJson>>;
    opt "other_material_attrs" other_material_attrs: Texts;
    opt "other_pbr_attrs" other_pbr_attrs: Texts;
    opt "other_elements" other_elements: Plain;
}

/// An element with the persistent id SketchUp gave the object.
#[derive(Debug, Clone)]
pub(crate) struct Element<T> {
    pub(crate) of: T,
    pub(crate) persistent_id: Option<u32>,
}

impl<T> Element<T> {
    fn new(of: T) -> Element<T> {
        Element {
            of,
            persistent_id: None,
        }
    }
}

fields! {
    HatchPatternJson("hatch_pattern"): Element<HatchPattern> = Element::new(HatchPattern::default());
    req "name" of.name: Plain;
    opt "persistent_id" persistent_id: Plain;
    opt "color" of.color: Plain;
    opt "x_scale" of.x_scale: Plain;
    opt "y_scale" of.y_scale: Plain;
    opt "rotation" of.rotation: Plain;
    opt "pat_name" of.pat_name: Plain;
    opt "lines" of.lines: List<Obj<HatchLineJson>>;
    opt "texture" of.texture: Opt<Obj<HatchTextureJson>>;
    opt "thumbnail" of.thumbnail: Opt<Bytes>;
}

fields! {
    EnvironmentImageJson("environment_image"): EnvironmentImage = EnvironmentImage::default();
    opt "id" id: Plain;
    opt "path" path: Plain;
    opt "file_name" file_name: Plain;
}

fields! {
    EnvironmentJson("environment"): Element<Environment> = Element::new(Environment::default());
    req "name" of.name: Plain;
    opt "persistent_id" persistent_id: Plain;
    opt "description" of.description: Plain;
    opt "ibl_enabled" of.ibl_enabled: Plain;
    opt "rotation_angle" of.rotation_angle: Plain;
    opt "skybox_enabled" of.skybox_enabled: Plain;
    opt "skybox_gain" of.skybox_gain: Plain;
    opt "reflection_gain" of.reflection_gain: Plain;
    opt "shadow_light_enabled" of.shadow_light_enabled: Plain;
    opt "shadow_light_position" of.shadow_light_position: Plain;
    opt "ibl_filename" of.ibl_filename: Plain;
    opt "image" of.image: Obj<EnvironmentImageJson>;
    opt "hdr" of.hdr: Bytes;
    opt "thumbnail" of.thumbnail: Opt<Bytes>;
    opt "other_attrs" of.other_attrs: Texts;
}

fields! {
    SnapJson("snap"): Snap = Snap::default();
    all "persistent_id" pid: Plain;
    opt "definition" definition: Opt<At<OfDefinition>>;
    opt "normal" normal: Plain;
    opt "third_axis" third_axis: Plain;
    opt "x_axis" x_axis: Plain;
    opt "kind" kind: Plain;
    @lengths { all "position" position_m, twin: Snap::position_in, Snap::set_position_in, MULTIPLIED; }
}

fields! {
    ProcedureResultJson("procedure_result"): ProcedureResult = ProcedureResult {
        pid: 0, definition: 0, transform: IDENTITY, is_group: false, material: 0,
        layer: 0, hidden: false, casts_shadows: true, receives_shadows: true, locked: false,
        guid: String::new(),
    };
    all "persistent_id" pid: Plain;
    req "definition" definition: At<OfDefinition>;
    opt "transform" transform: Numbers;
    opt "is_group" is_group: Plain;
    opt "material" material: MaterialSlot;
    opt "layer" layer: LayerSlot;
    opt "hidden" hidden: Plain;
    opt "casts_shadows" casts_shadows: Plain;
    opt "receives_shadows" receives_shadows: Plain;
    opt "locked" locked: Plain;
    opt "guid" guid: Plain;
}

fields! {
    ProcedureJson("procedure"): Procedure = Procedure {
        definition: 0, name: String::new(), version: ProcedureData::default().version,
        flags: 0, parameters: String::new(), results: Vec::new(),
    };
    req "definition" definition: At<OfDefinition>;
    opt "name" name: Plain;
    opt "version" version: Plain;
    opt "flags" flags: Plain;
    opt "parameters" parameters: Plain;
    opt "results" results: List<Obj<ProcedureResultJson>>;
}

fields! {
    PageExtrasJson("page_extras"): PageExtras = PageExtras::default();
    opt "hidden_layer_folders" hidden_layer_folders: List<At<OfFolder>>;
    opt "display_name" display_name: Plain;
    opt "transition_s" transition_s: Plain;
    opt "delay_s" delay_s: Plain;
}

fields! {
    PageEnvironmentJson("page_environment"): PageEnvironment = PageEnvironment::default();
    all "saved" saved: Plain;
    opt "environment" environment: Opt<At<OfEnvironment>>;
    @undecoded {
        "flag_a" flag_a: Plain;
        "flag_b" flag_b: Plain;
    }
}

// ---- styles and scenes

tagged! {
    StyleValueJson("style_value"): StyleValue;
    "bool" Bool { 0 v "value": Plain }
    "int" Int { 0 v "value": Plain }
    "double" Double { 0 v "value": Plain }
    "color" Color { 0 v "value": Plain }
    "other" Other { kind kind "kind": Plain, text text "text": Plain }
}

fields! {
    StyleItemJson("style_item"): StyleItem = StyleItem::default();
    req "id" id: Plain;
    req "value" value: StyleValueJson;
}

fields! {
    StrokesJson("strokes"): Strokes = Strokes {
        dropout_length: 0.0, fade_factor: 0.0, width: 0, halo: false, halo_length: 0, variants: 0,
        lengths: Vec::new(), images: Vec::new(),
    };
    opt "dropout_length" dropout_length: Plain;
    opt "fade_factor" fade_factor: Plain;
    opt "width" width: Plain;
    opt "halo" halo: Plain;
    opt "halo_length" halo_length: Plain;
    opt "variants" variants: Plain;
    opt "lengths" lengths: Plain;
    opt "images" images: List<Bytes>;
}

fields! {
    WatermarkFields("watermark"): Element<Watermark> = Element::new(Watermark::default());
    req "name" of.name: Plain;
    opt "persistent_id" persistent_id: Plain;
    opt "source_file" of.source_file: Plain;
    opt "background" of.background: Plain;
    opt "tiled" of.tiled: Plain;
    opt "stretched" of.stretched: Plain;
    opt "keep_aspect_ratio" of.keep_aspect_ratio: Plain;
    opt "position" of.position: Plain;
    opt "mask" of.mask: Plain;
    opt "blend" of.blend: Plain;
    opt "scale" of.scale: Plain;
    opt "image_bytes" of.image_bytes: Opt<Bytes>;
    opt "time" of.time: Plain;
}

/// A watermark of a style or of the model, with the persistent id the model
/// keeps by its name and image.
pub(crate) struct WatermarkJson;

impl WatermarkJson {
    pub(crate) fn element(v: &Watermark, w: &Writer<'_>) -> Element<Watermark> {
        let id = match w.watermarks.is_empty() {
            true => None,
            false => {
                let print = crate::carried::watermark_print(None, v);
                w.watermarks.get(&print).copied()
            }
        };
        Element {
            of: v.clone(),
            persistent_id: id,
        }
    }

    pub(crate) fn taken(v: Element<Watermark>, r: &Reader<'_>) -> Watermark {
        if let Some(id) = v.persistent_id {
            let print = crate::carried::watermark_print(None, &v.of);
            r.watermarks.borrow_mut().push((print, id));
        }
        v.of
    }
}

impl Codec<Watermark> for WatermarkJson {
    fn write(v: &Watermark, w: &mut Writer<'_>) {
        w.open('{');
        WatermarkFields::write_members(&WatermarkJson::element(v, w), w);
        w.close('}');
    }
    fn read(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<Watermark, Error> {
        <Obj<WatermarkFields>>::read(x, r, at).map(|v| WatermarkJson::taken(v, r))
    }
    fn same(a: &Watermark, b: &Watermark) -> bool {
        a == b
    }
    fn schema(defs: &mut Defs) -> Json {
        <Obj<WatermarkFields>>::schema(defs)
    }
}

fields! {
    StyleJson("style"): Element<Style> = Element::new(Style {
        name: String::new(), description: String::new(), guid: String::new(),
        settings: RenderingOptions::default(), watermarks: Vec::new(), strokes: None,
        items: Vec::new(),
    });
    req "name" of.name: Plain;
    opt "persistent_id" persistent_id: Plain;
    opt "description" of.description: Plain;
    opt "guid" of.guid: Plain;
    all "settings" of.settings: Obj<RenderingJson>;
    opt "watermarks" of.watermarks: List<WatermarkJson>;
    opt "strokes" of.strokes: Opt<Obj<StrokesJson>>;
    opt "items" of.items: List<Obj<StyleItemJson>>;
}

// A match photo, with the persistent id kept for it.
fields! {
    MatchPhotoJson("match_photo"): Element<MatchPhoto> = Element::new(MatchPhoto {
        path: String::new(), image: Vec::new(), width: 0, height: 0, time: 0, scale: 0.0,
        points: Vec::new(),
    });
    opt "persistent_id" persistent_id: Plain;
    opt "path" of.path: Plain;
    opt "image" of.image: Bytes;
    opt "width" of.width: Plain;
    opt "height" of.height: Plain;
    opt "time" of.time: Plain;
    opt "scale" of.scale: Plain;
    opt "points" of.points: Plain;
}

/// A scene with what the model keeps beside it.
#[derive(Clone)]
pub(crate) struct SceneElement {
    pub(crate) of: Scene,
    pub(crate) persistent_id: Option<u32>,
    pub(crate) photo: Option<Element<MatchPhoto>>,
    pub(crate) page_environment: Option<PageEnvironment>,
    pub(crate) page_extras: Option<PageExtras>,
}

fields! {
    SceneJson("scene"): SceneElement = SceneElement {
        of: Scene { saved: SceneProperties(0), ..Scene::default() },
        persistent_id: None, photo: None, page_environment: Some(NOT_SAVED), page_extras: None,
    };
    req "name" of.name: Plain;
    opt "persistent_id" persistent_id: Plain;
    opt "description" of.description: Plain;
    opt "saved" of.saved: Plain;
    opt "stream_flags" of.stream_flags: Plain;
    opt "camera" of.camera: Opt<Obj<CameraJson>>;
    opt "rendering" of.rendering: Opt<Obj<RenderingJson>>;
    opt "style_name" of.style: Plain;
    opt "shadows" of.shadows: Opt<Obj<ShadowInfoJson>>;
    opt "axes" of.axes: Opt<Obj<AxesJson>>;
    opt "hidden_entities" of.hidden_entities: List<AnyPid>;
    opt "active_section_planes" of.active_section_planes: List<AnyPid>;
    opt "hidden_layers" of.hidden_layers: List<At<OfLayer>>;
    opt "in_animation" of.in_animation: Plain;
    opt "thumbnail" of.thumbnail: Opt<Bytes>;
    opt "match_photo" photo: Opt<Obj<MatchPhotoJson>>;
    opt "page_environment" page_environment: Opt<Obj<PageEnvironmentJson>>;
    opt "page_extras" page_extras: Opt<Obj<PageExtrasJson>>;
}

// ---- resources

/// A material's values, a textured one's beside a solid one's.
#[derive(Clone, Default)]
pub(crate) struct MaterialElement {
    pub(crate) name: String,
    pub(crate) persistent_id: Option<u32>,
    pub(crate) opacity: Option<f64>,
    pub(crate) colorize_type: u32,
    pub(crate) color: Option<[u8; 4]>,
    pub(crate) texture: Option<TextureElement>,
    pub(crate) jpeg_quality: Option<u32>,
    pub(crate) colorized: bool,
    pub(crate) texture_average: Option<[u8; 4]>,
    pub(crate) texture_second_color: Option<[u8; 4]>,
    pub(crate) hatch: Option<usize>,
    pub(crate) pbr: Option<PbrMaterial>,
}

#[derive(Clone, Default)]
pub(crate) struct TextureElement {
    pub(crate) file_name: Option<String>,
    pub(crate) size: Option<(f64, f64)>,
    pub(crate) image: Option<Vec<u8>>,
}

impl MaterialElement {
    pub(crate) fn of(material: &Material) -> MaterialElement {
        match material.clone() {
            Material::Solid {
                name,
                rgba,
                opacity,
                colorize_type,
            } => MaterialElement {
                name,
                opacity: Some(opacity),
                colorize_type,
                color: Some(rgba),
                ..Default::default()
            },
            Material::Textured {
                name,
                texture,
                applied_size_in,
                jpeg_quality,
                image_bytes,
                avg_rgba,
                colorized,
                texture_avg_rgba,
                colorize_type,
                opacity,
            } => MaterialElement {
                name,
                opacity: Some(opacity),
                colorize_type,
                color: avg_rgba,
                texture: Some(TextureElement {
                    file_name: texture,
                    size: applied_size_in,
                    image: image_bytes,
                }),
                jpeg_quality,
                colorized,
                texture_average: texture_avg_rgba.filter(|_| colorized),
                texture_second_color: texture_avg_rgba.filter(|_| !colorized),
                ..Default::default()
            },
        }
    }

    pub(crate) fn material(self) -> Material {
        match self.texture {
            Some(texture) => Material::Textured {
                name: self.name,
                texture: texture.file_name,
                applied_size_in: texture.size,
                jpeg_quality: self.jpeg_quality,
                image_bytes: texture.image,
                avg_rgba: self.color,
                colorized: self.colorized,
                texture_avg_rgba: self.texture_average.or(self.texture_second_color),
                colorize_type: self.colorize_type,
                opacity: self.opacity.unwrap_or(1.0),
            },
            None => {
                let rgba = self.color.unwrap_or_default();
                let [.., alpha] = rgba;
                Material::Solid {
                    name: self.name,
                    rgba,
                    opacity: self.opacity.unwrap_or(f64::from(alpha) / 255.0),
                    colorize_type: self.colorize_type,
                }
            }
        }
    }
}

/// The keys of a material its kind does not have are refused.
fn whole_material(v: &mut MaterialElement, _: &Reader<'_>, at: &Path<'_>) -> Result<(), Error> {
    let refused = |key: &'static str, why: &str| Err(Path::Key(at, key).refuse(why));
    if v.texture.is_none() {
        let without = "a material without a texture has none";
        if v.color.is_none() {
            return Err(at.missing("color"));
        }
        if v.jpeg_quality.is_some() {
            return refused("jpeg_quality", without);
        }
        if v.colorized {
            return refused("colorized", without);
        }
        if v.texture_average.is_some() {
            return refused("texture_average", without);
        }
        if v.texture_second_color.is_some() {
            return refused("texture_second_color", without);
        }
    }
    if v.colorized && v.texture_second_color.is_some() {
        return refused("texture_second_color", "a colorized texture has none");
    }
    if !v.colorized && v.texture_average.is_some() {
        return refused(
            "texture_average",
            "a texture that is not colorized has none",
        );
    }
    Ok(())
}

/// A texture's file name, when the document leaves it out.
pub(crate) struct TextureName;

impl Computed for TextureName {
    const TEXT: &'static str = "The texture's file name. Where the key is absent it is the \
        material's name with the extension of the image, and null where the document gives \
        no image.";
}

fields! {
    TextureJson("texture"): TextureElement = TextureElement::default();
    all "file_name" file_name: Derived<Plain, TextureName>;
    opt "size" size: Plain;
    opt "image" image: Opt<Bytes>;
}

fields! {
    MaterialJson("material"): MaterialElement = MaterialElement::default();
    req "name" name: Plain;
    opt "persistent_id" persistent_id: Plain;
    opt "color" color: Opt<Colour>;
    opt "opacity" opacity: Plain;
    opt "colorize_type" colorize_type: Plain;
    opt "texture" texture: Opt<Obj<TextureJson>>;
    opt "jpeg_quality" jpeg_quality: Plain;
    opt "colorized" colorized: Plain;
    opt "texture_average" texture_average: Opt<Colour>;
    opt "texture_second_color" texture_second_color: Opt<Colour>;
    opt "hatch" hatch: Opt<At<OfHatch>>;
    opt "pbr" pbr: Opt<Obj<PbrJson>>;
    @finish whole_material;
}

/// A layer with what the model keeps beside it.
#[derive(Clone)]
pub(crate) struct LayerElement {
    pub(crate) of: Layer,
    pub(crate) persistent_id: Option<u32>,
    pub(crate) color_material_persistent_id: Option<u32>,
    pub(crate) line_style: Option<usize>,
    pub(crate) page_behavior: Option<u32>,
}

fields! {
    LayerJson("layer"): LayerElement = LayerElement {
        of: crate::views::default_layer(), persistent_id: None,
        color_material_persistent_id: None, line_style: None, page_behavior: None,
    };
    req "name" of.name: Plain;
    opt "persistent_id" persistent_id: Plain;
    opt "color_material_persistent_id" color_material_persistent_id: Plain;
    opt "visible" of.visible: Plain;
    opt "color" of.rgba: Colour;
    opt "line_style" line_style: Plain;
    opt "page_behavior" page_behavior: Plain;
}

/// A layer folder without the folders it holds.
#[derive(Clone, Default)]
pub(crate) struct FolderElement {
    pub(crate) name: String,
    pub(crate) persistent_id: Option<u32>,
    pub(crate) hidden: bool,
    pub(crate) hidden_on_new_pages: bool,
    pub(crate) layers: Vec<usize>,
}

fields! {
    FolderJson("layer_folder"): FolderElement = FolderElement::default();
    req "name" name: Plain;
    opt "persistent_id" persistent_id: Plain;
    opt "hidden" hidden: Plain;
    opt "hidden_on_new_pages" hidden_on_new_pages: Plain;
    opt "layers" layers: List<At<OfLayer>>;
}

fields! {
    BehaviorJson("behavior"): Behavior = Behavior::default();
    opt "glues_to_surface" glues_to_surface: Plain;
    opt "glue_plane" glue_plane: Plain;
    opt "cuts_opening" cuts_opening: Plain;
    opt "always_faces_camera" always_faces_camera: Plain;
    opt "shadows_face_sun" shadows_face_sun: Plain;
    opt "extra" extra: Plain;
}

fn definition_point(v: &Element<Definition>) -> [f64; 3] {
    v.of.point_in()
}
fn set_definition_point(v: &mut Element<Definition>, inches: [f64; 3]) {
    v.of.set_point_in(inches);
}

fields! {
    DefinitionJson("definition"): Element<Definition> = Element::new(Definition::default());
    req "name" of.name: Plain;
    req "kind" of.kind: Plain;
    opt "persistent_id" persistent_id: Plain;
    opt "map_index" of.map_index: Plain;
    opt "guid" of.guid: Plain;
    opt "description" of.description: Plain;
    opt "source_path" of.source_path: Plain;
    opt "behavior" of.behavior: Obj<BehaviorJson>;
    opt "timestamp" of.timestamp: Plain;
    opt "thumbnail" of.thumbnail: Opt<Bytes>;
    opt "thumbnail_camera" of.thumbnail_camera: Opt<Obj<CameraJson>>;
    @lengths { opt "point" of.point_m, of.twin: definition_point, set_definition_point, DIVIDED; }
    @undecoded { "flag" of.flag: Plain; }
}

fn font_height(v: &Element<Font>) -> f64 {
    v.of.height_in()
}
fn set_font_height(v: &mut Element<Font>, inches: f64) {
    v.of.set_height_in(inches);
}

fields! {
    FontJson("font"): Element<Font> = Element::new(Font::default());
    opt "persistent_id" persistent_id: Plain;
    opt "family" of.family: Plain;
    opt "bold" of.bold: Plain;
    opt "italic" of.italic: Plain;
    opt "size_pt" of.size_pt: Plain;
    opt "model_height" of.model_height: Plain;
    @lengths { opt "height" of.height_m, of.twin: font_height, set_font_height, DIVIDED; }
}

fields! {
    ClassificationJson("classification"): Classification = Classification {
        name: String::new(), source_path: String::new(), data: Vec::new(),
    };
    req "name" name: Plain;
    opt "source_path" source_path: Plain;
    opt "data" data: Bytes;
}

// ---- annotations

fields! {
    GuideJson("guide"): Guide = Guide::default();
    all "persistent_id" pid: Plain;
    opt "within" def_index: Within;
    req "direction" direction: Plain;
    opt "bounds" bounds: Plain;
    opt "stipple" stipple: Plain;
    opt "layer" layer: LayerSlot;
    opt "material" material: Opt<MaterialSlot>;
    opt "hidden" hidden: Plain;
    opt "casts_shadows" casts_shadows: Plain;
    opt "receives_shadows" receives_shadows: Plain;
    @lengths { req "point" point_m, twin: Guide::point_in, Guide::set_point_in, DIVIDED; }
}

fields! {
    TextJson("text"): Text = Text::default();
    all "persistent_id" pid: Plain;
    opt "within" def_index: Within;
    req "content" content: Plain;
    req "anchor" anchor: AnchorJson;
    opt "screen_position" screen_position: Plain;
    opt "leader" leader: Plain;
    opt "arrow" arrow: Plain;
    opt "font" font: Opt<At<OfFont>>;
    opt "layer" layer: LayerSlot;
    opt "material" material: Opt<MaterialSlot>;
    opt "hidden" hidden: Plain;
    opt "casts_shadows" casts_shadows: Plain;
    opt "receives_shadows" receives_shadows: Plain;
    opt "view_direction" view_direction: Plain;
    opt "leader_hidden" leader_hidden: Plain;
    @lengths {
        opt "leader_offset" leader_offset, twin: Text::leader_offset_in, Text::set_leader_offset_in,
            "Inches with a pushpin leader, stored divided by 39.37007874015748; with another \
             leader the stored value.";
    }
    @like |v: &Text| Text { leader: v.leader, ..Text::default() };
}

fields! {
    DimensionJson("dimension"): Dimension = Dimension::default();
    all "persistent_id" pid: Plain;
    opt "within" def_index: Within;
    req "start" start: AnchorJson;
    req "end" end: AnchorJson;
    opt "text_override" text_override: Plain;
    opt "normal" normal: Plain;
    opt "x_axis" x_axis: Plain;
    opt "text_position" text_position: Plain;
    opt "aligned" aligned: Plain;
    opt "font" font: Opt<At<OfFont>>;
    opt "arrow" arrow: Plain;
    opt "layer" layer: LayerSlot;
    opt "material" material: Opt<MaterialSlot>;
    opt "hidden" hidden: Plain;
    opt "casts_shadows" casts_shadows: Plain;
    opt "receives_shadows" receives_shadows: Plain;
    opt "variant" variant: Plain;
    @lengths { opt "offset" offset_m, twin: Dimension::offset_in, Dimension::set_offset_in, DIVIDED; }
    @undecoded { "undecoded" undecoded: Plain; }
}

fields! {
    RadialDimensionJson("radial_dimension"): RadialDimension = RadialDimension::default();
    all "persistent_id" pid: Plain;
    opt "within" def_index: Within;
    opt "edge" edge: Opt<EdgePid>;
    opt "arc" arc: Opt<Obj<ArcJson>>;
    opt "diameter" diameter: Plain;
    opt "leader" leader: Plain;
    opt "text_override" text_override: Plain;
    opt "font" font: Opt<At<OfFont>>;
    opt "aligned" aligned: Plain;
    opt "arrow" arrow: Plain;
    opt "layer" layer: LayerSlot;
    opt "material" material: Opt<MaterialSlot>;
    opt "hidden" hidden: Plain;
    opt "casts_shadows" casts_shadows: Plain;
    opt "receives_shadows" receives_shadows: Plain;
}

// ---- entities

fields! {
    FaceTextureJson("face_texture"): FaceTexture = FaceTexture::identity();
    opt "front" front: Plain;
    opt "back" back: Plain;
    opt "front_extra" front_extra: Plain;
    opt "back_extra" back_extra: Plain;
    opt "front_pins" front_pins: Plain;
    opt "back_pins" back_pins: Plain;
    opt "flags" flags: Plain;
}

/// An edge with the texture placements the model keeps beside it.
#[derive(Clone, Default)]
pub(crate) struct EdgeElement {
    pub(crate) of: MeshEdge,
    pub(crate) ends: [u32; 2],
    pub(crate) textures: Vec<FaceTexture>,
}

fields! {
    EdgeJson("edge"): EdgeElement = EdgeElement::default();
    all "persistent_id" of.pid: Plain;
    req "ends" ends: List<InRun<Vertex>>;
    opt "soft" of.soft: Plain;
    opt "smooth" of.smooth: Plain;
    opt "hidden" of.hidden: Plain;
    opt "casts_shadows" of.casts_shadows: Plain;
    opt "receives_shadows" of.receives_shadows: Plain;
    opt "layer" of.layer: LayerSlot;
    opt "material" of.material: Opt<MaterialSlot>;
    opt "curve" of.curve: Opt<InRun<crate::json_refs::Curve>>;
    opt "textures" textures: List<Obj<FaceTextureJson>>;
}

/// A face's texture placements, held in a box.
struct BoxedTextures;

impl Codec<Box<[FaceTexture]>> for BoxedTextures {
    fn write(v: &Box<[FaceTexture]>, w: &mut Writer<'_>) {
        w.list(v.iter(), <Obj<FaceTextureJson>>::write);
    }
    fn read(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<Box<[FaceTexture]>, Error> {
        read_list(x, r, at, <Obj<FaceTextureJson>>::read).map(Vec::into_boxed_slice)
    }
    fn same(a: &Box<[FaceTexture]>, b: &Box<[FaceTexture]>) -> bool {
        let pairs = a.iter().zip(b.iter());
        a.len() == b.len()
            && pairs
                .into_iter()
                .all(|(a, b)| <Obj<FaceTextureJson>>::same(a, b))
    }
    fn schema(defs: &mut Defs) -> Json {
        <List<Obj<FaceTextureJson>> as Codec<Vec<FaceTexture>>>::schema(defs)
    }
}

fields! {
    FaceJson("face"): MeshFace = MeshFace::default();
    all "persistent_id" pid: Plain;
    req "outer" outer: List<InRun<Vertex>>;
    opt "holes" holes: List<List<InRun<Vertex>>>;
    all "normal" normal: Plain;
    opt "front_material" front_material: Opt<MaterialSlot>;
    opt "back_material" back_material: Opt<MaterialSlot>;
    opt "hidden" hidden: Plain;
    opt "casts_shadows" casts_shadows: Plain;
    opt "receives_shadows" receives_shadows: Plain;
    opt "layer" layer: LayerSlot;
    opt "textures" textures: BoxedTextures;
}

/// A curve with its member count where that is not the number of edges that
/// name it.
#[derive(Clone, Default)]
pub(crate) struct CurveElement {
    pub(crate) pid: u32,
    pub(crate) arc: Option<Arc>,
    pub(crate) members: Option<u32>,
}

impl CurveElement {
    pub(crate) fn of(curve: &Curve, edges: u32) -> CurveElement {
        CurveElement {
            pid: curve.pid,
            arc: curve.arc.clone(),
            members: (curve.members != edges).then_some(curve.members),
        }
    }
}

fields! {
    CurveJson("curve"): CurveElement = CurveElement::default();
    all "persistent_id" pid: Plain;
    opt "arc" arc: Opt<Obj<ArcJson>>;
    opt "members" members: Plain;
}

fields! {
    PolylineJson("polyline"): Polyline = Polyline::default();
    all "persistent_id" pid: Plain;
    opt "layer" layer: LayerSlot;
    opt "material" material: Opt<MaterialSlot>;
    opt "hidden" hidden: Plain;
    opt "casts_shadows" casts_shadows: Plain;
    opt "receives_shadows" receives_shadows: Plain;
    @lengths { req "points" points_m, twin: Polyline::points_in, Polyline::set_points_in, DIVIDED; }
}

fields! {
    GuidePointJson("guide_point"): GuidePoint = GuidePoint::default();
    all "persistent_id" pid: Plain;
    opt "layer" layer: LayerSlot;
    opt "material" material: Opt<MaterialSlot>;
    opt "hidden" hidden: Plain;
    opt "casts_shadows" casts_shadows: Plain;
    opt "receives_shadows" receives_shadows: Plain;
    @lengths {
        req "point" point_m, twins.point: GuidePoint::point_in, GuidePoint::set_point_in, MULTIPLIED;
        all "anchor" anchor_m, twins.anchor: GuidePoint::anchor_in, GuidePoint::set_anchor_in,
            MULTIPLIED;
    }
    @undecoded { "flag" flag: Plain; }
}

fields! {
    SectionPlaneJson("section_plane"): SectionPlane = SectionPlane::default();
    all "persistent_id" pid: Plain;
    req "plane" plane: Plain;
    all "name" name: Plain;
    all "symbol" symbol: Plain;
    opt "layer" layer: LayerSlot;
    opt "material" material: Opt<MaterialSlot>;
    opt "hidden" hidden: Plain;
    opt "casts_shadows" casts_shadows: Plain;
    opt "receives_shadows" receives_shadows: Plain;
    opt "hatch" hatch: Opt<At<OfHatch>>;
}

/// A placement with the name and the hatch pattern its row holds.
#[derive(Clone, Default)]
pub(crate) struct InstanceElement {
    pub(crate) of: PlacedInstance,
    pub(crate) name: Option<String>,
    pub(crate) hatch: Option<usize>,
}

/// A placement's group flag, when the document leaves it out.
pub(crate) struct GroupFlag;

impl Computed for GroupFlag {
    const TEXT: &'static str = "Whether the placement is of a group. Where the key is absent \
        it is true when the definition is a group, and false otherwise.";
}

fields! {
    InstanceJson("instance"): InstanceElement = InstanceElement::default();
    all "persistent_id" of.pid: Plain;
    req "definition" of.defref: DefinitionRef;
    req "transform" of.transform: Numbers;
    all "is_group" of.is_group: Derived<Plain, GroupFlag>;
    opt "material" of.material: MaterialSlot;
    opt "layer" of.layer: LayerSlot;
    opt "hidden" of.hidden: Plain;
    opt "casts_shadows" of.casts_shadows: Plain;
    opt "receives_shadows" of.receives_shadows: Plain;
    opt "locked" of.locked: Plain;
    opt "guid" of.guid: Plain;
    opt "slot" of.slot: Plain;
    opt "name" name: Plain;
    opt "hatch" hatch: Opt<At<OfHatch>>;
}

/// An image with what the model keeps beside it.
#[derive(Clone)]
pub(crate) struct ImageElement {
    pub(crate) of: ImagePlacement,
    pub(crate) name: Option<String>,
    pub(crate) guid: Option<String>,
    pub(crate) material: Option<u16>,
    pub(crate) locked: Option<bool>,
}

impl ImageElement {
    pub(crate) fn of(of: &ImagePlacement, own: Option<&ImageOwn>) -> ImageElement {
        ImageElement {
            of: of.clone(),
            name: own.map(|o| o.name.clone()),
            guid: own.map(|o| o.guid.clone()),
            material: own.map(|o| o.material),
            locked: own.map(|o| o.locked),
        }
    }

    /// The entry of the image, when a key of one is given.
    pub(crate) fn own(&mut self) -> Option<ImageOwn> {
        let given = self.name.is_some()
            || self.guid.is_some()
            || self.material.is_some()
            || self.locked.is_some();
        given.then(|| ImageOwn {
            name: self.name.take().unwrap_or_default(),
            guid: self.guid.take().unwrap_or_default(),
            material: self.material.unwrap_or_default(),
            locked: self.locked.unwrap_or_default(),
        })
    }
}

fields! {
    ImageJson("image"): ImageElement = ImageElement {
        of: ImagePlacement {
            pid: 0, defref: 0, transform: IDENTITY, hidden: false, layer: 0,
            casts_shadows: false, receives_shadows: true,
        },
        name: None, guid: None, material: None, locked: None,
    };
    all "persistent_id" of.pid: Plain;
    req "definition" of.defref: DefinitionRef;
    req "transform" of.transform: Numbers;
    opt "hidden" of.hidden: Plain;
    opt "layer" of.layer: LayerSlot;
    opt "casts_shadows" of.casts_shadows: Plain;
    opt "receives_shadows" of.receives_shadows: Plain;
    opt "name" name: Plain;
    opt "guid" guid: Plain;
    opt "material" material: Opt<MaterialSlot>;
    opt "locked" locked: Plain;
}

/// A row of the model's list of placements that no placement gives.
#[derive(Clone)]
pub(crate) struct RowElement {
    pub(crate) of: Instance,
    /// The name of the definition where the reference does not give it.
    pub(crate) definition: Option<Option<String>>,
    /// The translation where the transform does not give it.
    pub(crate) translation: Option<[f64; 3]>,
    pub(crate) hatch: Option<usize>,
}

fields! {
    RowJson("instance_row"): RowElement = RowElement {
        of: Instance {
            pid: 0, definition: None, defref: 0, offset: 0, translation_m: [0.0; 3],
            transform: IDENTITY, material: None, name: None, is_group: None,
            hidden: None, layer: None, slot: None, guid: String::new(), casts_shadows: None,
            receives_shadows: None, locked: None,
        },
        definition: None, translation: None, hatch: None,
    };
    all "persistent_id" of.pid: Plain;
    req "definition_ref" of.defref: DefinitionRef;
    req "transform" of.transform: Numbers;
    opt "definition" definition: List1<Plain>;
    opt "translation_m" translation: Plain;
    opt "material" of.material: Opt<MaterialSlot>;
    opt "layer" of.layer: Opt<LayerSlot>;
    opt "name" of.name: Plain;
    opt "is_group" of.is_group: Plain;
    opt "hidden" of.hidden: Plain;
    opt "slot" of.slot: Plain;
    opt "guid" of.guid: Plain;
    opt "casts_shadows" of.casts_shadows: Plain;
    opt "receives_shadows" of.receives_shadows: Plain;
    opt "locked" of.locked: Plain;
    opt "hatch" hatch: Opt<At<OfHatch>>;
}

/// A value that can be absent or null, both of which count.
struct List1<C>(C);

impl<T, C: Codec<Option<T>>> Codec<Option<Option<T>>> for List1<C> {
    const CONSTANT: bool = false;
    fn write(v: &Option<Option<T>>, w: &mut Writer<'_>) {
        if let Some(v) = v {
            C::write(v, w);
        }
    }
    fn read(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<Option<Option<T>>, Error> {
        C::read(x, r, at).map(Some)
    }
    fn same(a: &Option<Option<T>>, b: &Option<Option<T>>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => C::same(a, b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
    fn schema(defs: &mut Defs) -> Json {
        C::schema(defs)
    }
}

/// A pair of two forms as an array of the two.
pub(crate) struct Duo<A, B>(A, B);

impl<A, B, K: Codec<A>, V: Codec<B>> Codec<(A, B)> for Duo<K, V> {
    const CONSTANT: bool = false;
    fn write(v: &(A, B), w: &mut Writer<'_>) {
        w.open('[');
        K::write(&v.0, w);
        w.text(",");
        V::write(&v.1, w);
        w.close(']');
    }
    fn read(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<(A, B), Error> {
        match x.as_array().map(Vec::as_slice) {
            Some([a, b]) => Ok((
                K::read(a, r, &Path::Item(at, 0))?,
                V::read(b, r, &Path::Item(at, 1))?,
            )),
            _ => Err(at.refuse("an array of two is expected")),
        }
    }
    fn same(a: &(A, B), b: &(A, B)) -> bool {
        K::same(&a.0, &b.0) && V::same(&a.1, &b.1)
    }
    fn schema(defs: &mut Defs) -> Json {
        let items = json!([K::schema(defs), V::schema(defs)]);
        json!({ "type": "array", "prefixItems": items, "minItems": 2, "maxItems": 2 })
    }
}

fields! {
    ImageOwnJson("image_own"): ImageOwn = ImageOwn {
        name: String::new(), guid: String::new(), material: 0, locked: false,
    };
    opt "name" name: Plain;
    opt "guid" guid: Plain;
    opt "material" material: MaterialSlot;
    opt "locked" locked: Plain;
}

/// The lists beside the elements that the elements do not give back, each as
/// stored: pairs of a position and a value.
#[derive(Clone, Default)]
pub(crate) struct SideLists {
    pub(crate) materials: Option<Vec<(usize, u32)>>,
    pub(crate) layers: Option<Vec<(usize, [u32; 2])>>,
    pub(crate) styles: Option<Vec<(usize, u32)>>,
    pub(crate) scenes: Option<Vec<(usize, u32)>>,
    pub(crate) definitions: Option<Vec<(usize, u32)>>,
    pub(crate) fonts: Option<Vec<(usize, u32)>>,
    pub(crate) layer_folders: Option<Vec<(usize, u32)>>,
    pub(crate) line_styles: Option<Vec<(usize, u32)>>,
    pub(crate) photos: Option<Vec<(usize, u32)>>,
    pub(crate) watermarks: Option<Vec<(u64, u32)>>,
    pub(crate) environments: Option<Vec<(usize, u32)>>,
    pub(crate) hatch_patterns: Option<Vec<(usize, u32)>>,
    pub(crate) material_hatch: Option<Vec<(usize, usize)>>,
    pub(crate) material_pbr: Option<Vec<(usize, PbrMaterial)>>,
    pub(crate) instance_hatch: Option<Vec<(usize, usize)>>,
    pub(crate) layer_line_styles: Option<Vec<(usize, usize)>>,
    pub(crate) layer_page_behavior: Option<Vec<(usize, u32)>>,
    pub(crate) scene_environment: Option<Vec<(usize, PageEnvironment)>>,
    pub(crate) scene_pages: Option<Vec<(usize, PageExtras)>>,
    pub(crate) image_own: Option<Vec<([usize; 2], ImageOwn)>>,
    pub(crate) edge_textures: Option<Vec<(Owner, Vec<FaceTexture>)>>,
}

type Raw = Opt<List<Duo<Plain, Plain>>>;

fields! {
    SideListsJson("side_lists"): SideLists = SideLists::default();
    opt "materials" materials: Raw;
    opt "layers" layers: Raw;
    opt "styles" styles: Raw;
    opt "scenes" scenes: Raw;
    opt "definitions" definitions: Raw;
    opt "fonts" fonts: Raw;
    opt "layer_folders" layer_folders: Raw;
    opt "line_styles" line_styles: Raw;
    opt "photos" photos: Raw;
    opt "watermarks" watermarks: Raw;
    opt "environments" environments: Raw;
    opt "hatch_patterns" hatch_patterns: Raw;
    opt "material_hatch" material_hatch: Raw;
    opt "material_pbr" material_pbr: Opt<List<Duo<Plain, Obj<PbrJson>>>>;
    opt "instance_hatch" instance_hatch: Raw;
    opt "layer_line_styles" layer_line_styles: Raw;
    opt "layer_page_behavior" layer_page_behavior: Raw;
    opt "scene_environment" scene_environment: Opt<List<Duo<Plain, Obj<PageEnvironmentJson>>>>;
    opt "scene_pages" scene_pages: Opt<List<Duo<Plain, Obj<PageExtrasJson>>>>;
    opt "image_own" image_own: Opt<List<Duo<Plain, Obj<ImageOwnJson>>>>;
    opt "edge_textures" edge_textures: Opt<List<Duo<OwnerJson, List<Obj<FaceTextureJson>>>>>;
}

/// The links of slots and keys to elements.
#[derive(Clone, Default)]
pub(crate) struct Links {
    pub(crate) materials: Option<Vec<(u16, usize)>>,
    pub(crate) layers: Option<Vec<(u16, usize)>>,
    pub(crate) definitions: Option<Vec<(u32, usize)>>,
}

fields! {
    LinksJson("links"): Links = Links::default();
    opt "materials" materials: Opt<List<Duo<Plain, At<OfMaterial>>>>;
    opt "layers" layers: Opt<List<Duo<Plain, At<OfLayer>>>>;
    opt "definitions" definitions: Opt<List<Duo<Plain, At<OfDefinition>>>>;
}

/// The keys of a geometry element beside its lists of elements.
pub(crate) type Relationships = List<List<RunPid>>;

// ---- the file and the model

tagged! {
    RunFilterReasonJson("run_filter_reason"): RunFilterReason;
    "degenerate" Degenerate {}
    "low_confidence" LowConfidence {
        satisfied satisfied "satisfied": Plain,
        constraints constraints "constraints": Plain,
    }
}

tagged! {
    DiagnosticJson("diagnostic"): Diagnostic;
    "resync" Resync {
        at at_ "at": Plain, resumed_at resumed_at "resumed_at": Plain, class class "class": Plain,
    }
    "truncated" Truncated { at at_ "at": Plain }
    "skipped" Skipped { class class "class": Plain, at at_ "at": Plain, bytes bytes "bytes": Plain }
    "unread_value" UnreadValue { at at_ "at": Plain, bytes bytes "bytes": Plain }
    "dictionary_nesting" DictionaryNesting { owner owner "owner": OwnerJson, level level "level": Plain }
    "run_filtered" RunFiltered { start start "start": Plain, reason reason "reason": RunFilterReasonJson }
    "heuristic_framing" HeuristicFraming { at at_ "at": Plain }
    "heuristic_anchor" HeuristicAnchor { at at_ "at": Plain }
    "heuristic_linkage" HeuristicLinkage { definitions definitions "definitions": Plain }
    "whole_file" WholeFile {}
    "whole_file_refused" WholeFileRefused { detail detail "detail": Plain }
    "continuous_walk" ContinuousWalk { base base "base": Plain }
    "continuous_fallback" ContinuousFallback {
        stage stage "stage": Plain, at at_ "at": Plain, detail detail "detail": Plain,
    }
    "pad_slot_bound" PadSlotBound { slot slot "slot": Plain, class class "class": Plain }
    "material_link_fallback" MaterialLinkFallback {
        declared declared "declared": Plain, extracted extracted "extracted": Plain,
    }
    "unresolved_shared_texture" UnresolvedSharedTexture { count count "count": Plain }
    "revision_mismatch" RevisionMismatch { meta meta "meta": Plain, header header "header": Plain }
    "newer_revision" NewerRevision {
        revision revision "revision": Plain, read_as read_as "read_as": Plain,
        unknown_records unknown_records "unknown_records": Plain,
    }
    "malformed_meta" MalformedMeta { detail detail "detail": Plain }
    "slack_after_last_record" SlackAfterLastRecord { at at_ "at": Plain, len len "len": Plain }
    "unknown_code_page" UnknownCodePage { at at_ "at": Plain, bytes bytes "bytes": Plain }
    "unusual_value" UnusualValue { class class "class": Plain, at at_ "at": Plain, count count "count": Plain }
    "earlier_copy" EarlierCopy { len len "len": Plain }
}

/// The owner of dictionaries as stored: the variant's name, with the
/// positions it holds as `value`.
pub(crate) struct OwnerJson;

macro_rules! owners {
    ($( $tag:literal = $v:ident $(($($f:ident),+))? ),+ $(,)?) => {
        /// The name of an owner's variant and the positions it holds.
        pub(crate) fn owner_parts(owner: Owner) -> (&'static str, Vec<usize>) {
            match owner {
                $( Owner::$v $(($($f),+))? => ($tag, vec![$($($f),+)?]), )+
            }
        }

        fn owner_of(tag: &str, value: &[usize]) -> Option<Owner> {
            match (tag, value) {
                $( ($tag, &[$($($f),+)?]) => Some(Owner::$v $(($($f),+))?), )+
                _ => None,
            }
        }

        const OWNERS: &[&str] = &[$($tag),+];
    };
}
owners! {
    "model" = Model,
    "definition" = Definition(at),
    "material" = Material(at),
    "layer" = Layer(at),
    "face" = Face(run, at),
    "vertex" = Vertex(run, at),
    "edge" = Edge(run, at),
    "curve" = Curve(run, at),
    "instance" = Instance(run, at),
    "image" = Image(run, at),
    "section_plane" = SectionPlane(run, at),
    "guide_point" = GuidePoint(run, at),
    "polyline" = Polyline(run, at),
    "guide" = Guide(at),
    "text" = Text(at),
    "dimension" = Dimension(at),
    "radial_dimension" = RadialDimension(at),
    "rendering_options" = RenderingOptions,
    "current_style" = CurrentStyle,
    "axes" = Axes,
    "shadow_info" = ShadowInfo,
    "line_style" = LineStyle(at),
    "scene" = Scene(at),
    "scene_rendering" = SceneRendering(at),
    "layer_folder" = LayerFolder(at),
    "hatch_pattern" = HatchPattern(at),
    "style" = Style(at),
    "scene_shadow_info" = SceneShadowInfo(at),
    "scene_axes" = SceneAxes(at),
    "materials" = Materials,
    "layers" = Layers,
    "definitions" = Definitions,
    "scenes" = Scenes,
    "styles" = Styles,
    "line_styles" = LineStyles,
    "hatch_patterns" = HatchPatterns,
    "environments" = Environments,
}

impl Codec<Owner> for OwnerJson {
    const CONSTANT: bool = false;
    fn write(v: &Owner, w: &mut Writer<'_>) {
        let (tag, value) = owner_parts(*v);
        w.open('{');
        w.key("type");
        w.string(tag);
        match value.as_slice() {
            [] => {}
            [at] => {
                w.key("value");
                at.put(w);
            }
            _ => {
                w.key("value");
                value.put(w);
            }
        }
        w.close('}');
    }
    fn read(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<Owner, Error> {
        let map = object(x, at)?;
        let tag = crate::json_shape::tag(map, at)?;
        let value = match map.get("value") {
            None => {
                crate::json_shape::members(x, at, ["type"])?;
                Vec::new()
            }
            Some(value) => {
                crate::json_shape::members(x, at, ["type", "value"])?;
                let at = &Path::Key(at, "value");
                match value {
                    Json::Array(_) => Vec::take(value, r, at)?,
                    _ => vec![usize::take(value, r, at)?],
                }
            }
        };
        owner_of(tag, &value).ok_or_else(|| at.refuse("no owner has this type and value"))
    }
    fn same(a: &Owner, b: &Owner) -> bool {
        a == b
    }
    fn schema(defs: &mut Defs) -> Json {
        let at = usize::shape(defs);
        defs.entry("owner").or_insert_with(|| {
            json!({
                "type": "object",
                "properties": {
                    "type": { "enum": OWNERS },
                    "value": { "anyOf": [
                        at,
                        { "type": "array", "items": at, "minItems": 2, "maxItems": 2 }
                    ] }
                },
                "required": ["type"],
                "additionalProperties": false
            })
        });
        json!({ "$ref": "#/$defs/owner" })
    }
}

fields! {
    SaveEntryJson("save_entry"): SaveEntry = SaveEntry { app: String::new(), time: 0, build: 0 };
    opt "app" app: Plain;
    opt "time" time: Plain;
    opt "build" build: Plain;
}

fields! {
    FileImageJson("file_image"): Image = Image { kind: String::new(), bytes: 0 };
    opt "kind" kind: Plain;
    opt "bytes" bytes: Plain;
}

fields! {
    SourceJson("source"): RawModel = RawModel::default();
    opt "container" container: Plain;
    opt "version" version: Plain;
    opt "revision" revision: Plain;
    opt "save_history" save_history: List<Obj<SaveEntryJson>>;
    opt "app_session_count" app_session_count: Plain;
    opt "is_cut_short" cut_short: Plain;
    opt "diagnostics" diagnostics: List<DiagnosticJson>;
    opt "images" images: List<Obj<FileImageJson>>;
}

fields! {
    ModelJson("model"): RawModel = RawModel::default();
    opt "guid" model_guid: Plain;
    opt "thumbnail" thumbnail: Opt<Bytes>;
    opt "preview" preview: Opt<Bytes>;
    opt "camera" camera: Opt<Obj<CameraJson>>;
    opt "rendering" rendering: Opt<Obj<RenderingJson>>;
    opt "render_hatch" features.render_hatch: Opt<Obj<RenderHatchJson>>;
    opt "current_style" features.current_style: Opt<Obj<CurrentStyleJson>>;
    opt "active_style" active_style: Opt<At<OfStyle>>;
    opt "style_modified" style_modified: Plain;
    opt "shadows" shadows: Opt<Obj<ShadowInfoJson>>;
    opt "axes" axes: Opt<Obj<AxesJson>>;
    opt "units" units: Obj<UnitsJson>;
    opt "options" attributes: List<Obj<AttributeJson>>;
    opt "animation" animation: Obj<AnimationJson>;
    opt "geo_located" geo_located: Plain;
    opt "coordinate_reference" features.crs: Opt<Obj<CrsJson>>;
    opt "active_layer" active_layer: Opt<At<OfLayer>>;
    opt "current_material" current_material: Opt<At<OfMaterial>>;
    opt "current_environment" features.current_environment: Opt<At<OfEnvironment>>;
    opt "selected_scene" selected_scene: Opt<At<OfScene>>;
    opt "text_defaults" text_defaults: Opt<Obj<TextDefaultsJson>>;
    opt "dimension_defaults" dimension_defaults: Opt<Obj<DimensionDefaultsJson>>;
    opt "anti_aliased_textures" anti_aliased_textures: Plain;
    opt "procedure_kinds" features.procedure_kinds: List<Obj<ProcedureKindJson>>;
}

// ---- the document

fn elements<F: Fields>(defs: &mut Defs) -> Json {
    let of = crate::json_shape::object_schema::<F>(defs, true);
    json!({ "type": "array", "items": of })
}

/// The schema of a document, of JSON Schema draft 2020-12.
#[cfg(any(test, feature = "unstable"))]
pub fn json_schema() -> String {
    let mut held = Defs::new();
    let defs = &mut held;
    let object = |properties: Json, required: &[&str]| {
        json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        })
    };
    let label = json!({ "type": "string", "description": "The name other parts use for it." });

    let point = <[f64; 3]>::shape(defs);
    let points = <Vec<[f64; 3]>>::shape(defs);
    let number = u32::shape(defs);
    let numbers = <Vec<u32>>::shape(defs);
    let vertex = object(
        json!({ "id": label, "persistent_id": number, "point": point }),
        &["id", "point"],
    );
    defs.insert("vertex".into(), vertex);
    let vertices = object(json!({ "meters": points, "twin": points }), &["meters"]);
    let run = json!({
        "within": <Within as Codec<_>>::schema(defs),
        "vertices": { "type": "array", "items": { "$ref": "#/$defs/vertex" } },
        "edges": elements::<EdgeJson>(defs),
        "faces": elements::<FaceJson>(defs),
        "curves": elements::<CurveJson>(defs),
        "polylines": elements::<PolylineJson>(defs),
        "guide_points": elements::<GuidePointJson>(defs),
        "section_planes": elements::<SectionPlaneJson>(defs),
        "instances": elements::<InstanceJson>(defs),
        "images": elements::<ImageJson>(defs),
        "relationships": <Relationships as Codec<Vec<[u32; 2]>>>::schema(defs),
        "active_section_plane": <crate::json_refs::SectionPid as Codec<_>>::schema(defs),
        "curve_members": numbers,
        "stored": object(json!({ "vertices": vertices, "vertex_pids": numbers }), &[]),
        "undecoded": object(json!({ "container_flags": u8::shape(defs) }), &[]),
    });
    defs.insert("geometry".into(), object(run, &["within"]));

    // A folder holds folders of its own form.
    let mut folder = crate::json_shape::object_schema::<FolderJson>(defs, true);
    let folders = json!({ "type": "array", "items": { "$ref": "#/$defs/layer_folder" } });
    if let Some(properties) = folder.get_mut("properties").and_then(Json::as_object_mut) {
        properties.insert("folders".into(), folders.clone());
    }
    defs.insert("layer_folder".into(), folder);

    let mut model = crate::json_shape::object_schema::<ModelJson>(defs, false);
    let side = <Obj<SideListsJson>>::schema(defs);
    if let Some(properties) = model.get_mut("properties").and_then(Json::as_object_mut) {
        properties.insert("side_lists".into(), side);
    }

    let list = json!({ "type": "array", "items": { "$ref": "#/$defs/value_or_list" } });
    let either = json!({ "anyOf": [{ "$ref": "#/$defs/value" }, list] });
    defs.insert("value_or_list".into(), either);
    let mut kinds = vec![object(json!({ "type": { "const": "nil" } }), &["type"])];
    let base64 = <Bytes as Codec<Vec<u8>>>::schema(defs);
    for (kind, value) in [
        ("int", i32::shape(defs)),
        ("float", f32::shape(defs)),
        ("double", f64::shape(defs)),
        ("bool", bool::shape(defs)),
        ("time", u32::shape(defs)),
        ("text", String::shape(defs)),
        ("array", list),
        ("bytes8", base64.clone()),
        ("vector", point.clone()),
        ("direction", point.clone()),
        ("transform", <[f64; 13]>::shape(defs)),
    ] {
        kinds.push(exact(json!({ "type": { "const": kind }, "value": value })));
    }
    defs.insert("value".into(), json!({ "oneOf": kinds }));
    let entry = exact(json!({ "key": { "type": "string" }, "value": { "$ref": "#/$defs/value" } }));
    let dictionaries = json!({ "type": "array", "items": { "$ref": "#/$defs/dictionary" } });
    let mut flag = number.clone();
    if let Some(flag) = flag.as_object_mut() {
        flag.insert("default".into(), json!(0));
    }
    let dictionary = json!({
        "name": { "type": "string" },
        "flag": flag,
        "entries": { "type": "array", "items": entry },
        "children": dictionaries,
    });
    defs.insert("dictionary".into(), object(dictionary, &["name"]));
    let owner = json!({
        "description": "A label, the text of an owner that is no element, or the owner as \
                        stored where it names nothing.",
        "anyOf": [{ "type": "string" }, exact(json!({ "raw": OwnerJson::schema(defs) }))]
    });
    let attributes = exact(json!({ "owner": owner, "dictionaries": dictionaries }));

    let mut layers = elements::<LayerJson>(defs);
    let mut links = <Obj<LinksJson>>::schema(defs);
    for (of, text) in [
        (
            &mut layers,
            "The layers. Without `links.layers` they come after the default layer, `Layer0`, \
             which the model then has beside them: the first one given is `layer:1`. A document \
             whose `links` were taken out so gains a second default layer.",
        ),
        (
            &mut links,
            "The slots and keys by which a file names materials, layers and definitions, each \
             with the element it stands for. A list left out is worked out as for elements added \
             one by one; without `layers`, the document's layers come after a default layer.",
        ),
    ] {
        if let Some(of) = of.as_object_mut() {
            of.insert("description".into(), text.into());
        }
    }

    let row = <Obj<RowJson>>::schema(defs);
    let properties = json!({
        "skpwright": exact(json!({ "schema": { "const": 1 } })),
        "source": <Obj<SourceJson>>::schema(defs),
        "model": model,
        "materials": elements::<MaterialJson>(defs),
        "layers": layers,
        "definitions": elements::<DefinitionJson>(defs),
        "layer_folders": folders,
        "scenes": elements::<SceneJson>(defs),
        "styles": elements::<StyleJson>(defs),
        "fonts": elements::<FontJson>(defs),
        "watermarks": elements::<WatermarkFields>(defs),
        "classifications": elements::<ClassificationJson>(defs),
        "hatch_patterns": elements::<HatchPatternJson>(defs),
        "environments": elements::<EnvironmentJson>(defs),
        "snaps": elements::<SnapJson>(defs),
        "procedures": elements::<ProcedureJson>(defs),
        "guides": elements::<GuideJson>(defs),
        "texts": elements::<TextJson>(defs),
        "dimensions": elements::<DimensionJson>(defs),
        "radial_dimensions": elements::<RadialDimensionJson>(defs),
        "geometry": {
            "type": "array",
            "description": "The runs of entities. Left out, they are those the `add_*` calls \
                            would make: one for the model's own entities where something lives \
                            in them, then one for each definition. Given, they are taken as \
                            they are.",
            "items": { "$ref": "#/$defs/geometry" }
        },
        "instance_rows": {
            "type": "array",
            "items": { "anyOf": [{ "type": "string" }, row] }
        },
        "links": links,
        "attributes": { "type": "array", "items": attributes },
        "carried": base64,
    });
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "A model as Skpwright writes and reads it",
        "type": "object",
        "properties": properties,
        "required": ["skpwright"],
        "additionalProperties": false,
        "$defs": held
    });
    // Printing values cannot fail.
    serde_json::to_string_pretty(&schema).unwrap_or_default() + "\n"
}
