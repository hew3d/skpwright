//! The model's own values, its styles and scenes and the settings they hold.

use std::collections::BTreeMap;

use serde_json::Value;
use skpwright::{
    Axes, Camera, Entities, RenderingOptions, SceneId, SceneProperties, ShadowInfo, StyleId,
};

use crate::check::{dashed_guid, items, k6, point, text, Check, Diff, Module};
use crate::load::num;
use crate::table::{compare, row, Class, Table, Val};

pub const MODULE: Module = Module {
    keys,
    index: |_| {},
    ref_key: |_, _, _| None,
    compare: run,
};

const INCH: f64 = 39.370_078_740_157_48;

/// Whose settings: the model's own (`None`) or a scene's.
type Owner = Option<SceneId>;

fn string(s: &str) -> Val {
    Val::Str(s.into())
}

fn int(x: u32) -> Val {
    Val::Int(x.into())
}

fn color(c: [u8; 4]) -> Val {
    Val::Color(c)
}

fn nums(p: [f64; 3]) -> Val {
    Val::Nums(p.to_vec())
}

fn camera(c: &Check, owner: Owner) -> Option<Camera> {
    match owner {
        None => c.model.camera(),
        Some(id) => c.model.scene(id)?.camera(),
    }
}

fn rendering<'a>(c: &Check<'a>, owner: Owner) -> Option<&'a RenderingOptions> {
    match owner {
        None => c.model.rendering(),
        Some(id) => c.model.scene(id)?.rendering(),
    }
}

fn shadows<'a>(c: &Check<'a>, owner: Owner) -> Option<&'a ShadowInfo> {
    match owner {
        None => c.model.shadows(),
        Some(id) => c.model.scene(id)?.shadows(),
    }
}

fn axes(c: &Check, owner: Owner) -> Option<Axes> {
    match owner {
        None => c.model.axes(),
        Some(id) => c.model.scene(id)?.axes(),
    }
}

/// A row of the camera, the display settings, the shadow settings or the
/// axes, read from the value `$of` gives.
macro_rules! of {
    ($of:ident, $key:literal, $class:expr, |$x:ident| $val:expr) => {
        row($key, $class, |c, owner: Owner| {
            let $x = $of(c, owner)?;
            Some($val)
        })
    };
}

const CAMERA: Table<Owner> = Table {
    kinds: &["camera", "scene_camera"],
    rows: &[
        of!(camera, "eye", Class::Exact, |x| nums(x.eye)),
        of!(camera, "target", Class::Exact, |x| nums(x.target)),
        // A unit vector SketchUp normalizes.
        of!(camera, "up", Class::Ulp(4), |x| nums(x.up)),
        of!(camera, "perspective", Class::Exact, |x| Val::Bool(
            x.perspective
        )),
        of!(camera, "fov_deg", Class::Exact, |x| Val::Num(x.fov_deg)),
        // The console gives a height for a parallel projection only.
        of!(
            camera,
            "parallel_height",
            Class::Exact,
            |x| if x.perspective {
                Val::Null
            } else {
                Val::Num(x.parallel_height)
            }
        ),
        of!(camera, "description", Class::Exact, |x| string(
            &x.description
        )),
        of!(camera, "aspect_ratio", Class::Exact, |x| Val::Num(
            x.aspect_ratio
        )),
        of!(camera, "scale_2d", Class::Exact, |x| Val::Num(x.scale_2d)),
        // The console's center is a point; the getter has no third number.
        of!(camera, "offset_2d", Class::Exact, |x| nums([
            x.offset_2d[0],
            x.offset_2d[1],
            0.0
        ])),
        of!(camera, "image_width", Class::Exact, |x| Val::Num(
            x.image_width
        )),
    ],
};

/// Fog distances are meters in the getter and inches in the dump; a
/// negative value means unset and is not converted.
fn fog(meters: f64) -> Val {
    Val::Num(if meters < 0.0 { meters } else { meters * INCH })
}

macro_rules! ro {
    ($key:literal, $class:expr, |$x:ident| $val:expr) => {
        of!(rendering, $key, $class, |$x| $val)
    };
}

/// A display setting that is `None` where the file has no record of it.
macro_rules! ro_opt {
    ($key:literal, $class:expr, $field:ident, $val:expr) => {
        row($key, $class, |c, owner: Owner| {
            rendering(c, owner)?.$field.map($val)
        })
    };
}

const RENDERING: Table<Owner> = Table {
    kinds: &["rendering", "scene_rendering"],
    rows: &[
        ro!("BackgroundColor", Class::Byte, |x| color(x.background)),
        ro!("ConstructionColor", Class::Byte, |x| color(x.guides_color)),
        ro!("DepthQueWidth", Class::Exact, |x| int(x.depth_cue_width)),
        ro!("DisplayColorByLayer", Class::Exact, |x| Val::Bool(
            x.color_by_layer
        )),
        ro_opt!("DisplayDims", Class::Exact, display_dimensions, Val::Bool),
        ro!("DisplayFog", Class::Exact, |x| Val::Bool(x.fog)),
        ro!("DisplayInstanceAxes", Class::Exact, |x| Val::Bool(
            x.component_axes
        )),
        ro!("DisplaySectionCuts", Class::Exact, |x| Val::Bool(
            x.section_cuts()
        )),
        ro!("DisplaySectionPlanes", Class::Exact, |x| Val::Bool(
            x.section_planes()
        )),
        ro!("DisplaySketchAxes", Class::Exact, |x| Val::Bool(
            x.model_axes
        )),
        ro_opt!("DisplayText", Class::Exact, display_text, Val::Bool),
        ro!("DisplayWatermarks", Class::Exact, |x| Val::Bool(
            x.watermarks
        )),
        ro!("DrawBackEdges", Class::Exact, |x| Val::Bool(x.back_edges)),
        ro!("DrawDepthQue", Class::Exact, |x| Val::Bool(x.depth_cue)),
        ro!("DrawGround", Class::Exact, |x| Val::Bool(x.ground)),
        // A stream file has one setting for both getters.
        ro!("DrawHidden", Class::Exact, |x| Val::Bool(x.hidden_geometry)),
        ro!("DrawHidden", Class::Exact, |x| Val::Bool(x.hidden_objects)),
        ro!("DrawHorizon", Class::Exact, |x| Val::Bool(x.sky)),
        ro!("DrawLineEnds", Class::Exact, |x| Val::Bool(x.endpoints)),
        ro!("DrawSilhouettes", Class::Exact, |x| Val::Bool(x.profiles)),
        ro!("DrawUnderground", Class::Exact, |x| Val::Bool(
            x.ground_from_below
        )),
        ro!("EdgeColorMode", Class::Exact, |x| int(x.edge_color_mode)),
        ro!("EdgeDisplayMode", Class::Exact, |x| int(x
            .edges_mode
            .unwrap_or(x.edges.into()))),
        ro_opt!("EdgeType", Class::Exact, edge_type, int),
        ro!("ExtendLines", Class::Exact, |x| Val::Bool(x.extension)),
        ro!("FaceBackColor", Class::Byte, |x| color(x.back_color)),
        ro!("FaceFrontColor", Class::Byte, |x| color(x.front_color)),
        ro!("FogColor", Class::Byte, |x| color(x.fog_color)),
        ro!("FogEndDist", Class::Exact, |x| fog(x.fog_end_m)),
        // The distance is a public field in meters, so the file's inches can
        // come back one unit off.
        ro!("FogStartDist", Class::Ulp(1), |x| fog(x.fog_start_m)),
        ro!("FogUseBkColor", Class::Exact, |x| Val::Bool(
            x.fog_uses_background
        )),
        ro!("ForegroundColor", Class::Byte, |x| color(x.edge_color)),
        ro!("GroundColor", Class::Byte, |x| color(x.ground_color)),
        ro!("GroundTransparency", Class::Exact, |x| int(
            x.ground_transparency
        )),
        ro!("HideConstructionGeometry", Class::Exact, |x| Val::Bool(
            x.guides_hidden
        )),
        ro!("HighlightColor", Class::Byte, |x| color(x.selected_color)),
        ro_opt!("HorizonColor", Class::Byte, horizon_color, color),
        ro!("InactiveFade", Class::Exact, |x| Val::Num(
            x.fade_rest_of_model
        )),
        ro!("InactiveHidden", Class::Exact, |x| Val::Bool(
            x.hide_rest_of_model
        )),
        ro!("InstanceFade", Class::Exact, |x| Val::Num(
            x.fade_similar_components
        )),
        ro!("InstanceHidden", Class::Exact, |x| Val::Bool(
            x.hide_similar_components
        )),
        ro!("JitterEdges", Class::Exact, |x| Val::Bool(x.jitter)),
        ro!("LineEndWidth", Class::Exact, |x| int(x.endpoints_length)),
        ro!("LineExtension", Class::Exact, |x| int(x.extension_length)),
        ro!("LockedColor", Class::Byte, |x| color(x.locked_color)),
        ro!("MaterialTransparency", Class::Exact, |x| Val::Bool(
            x.material_transparency
        )),
        ro!("ModelTransparency", Class::Exact, |x| Val::Bool(x.xray)),
        ro!("RenderMode", Class::Exact, |x| int(x.face_style)),
        ro!("SectionActiveColor", Class::Byte, |x| color(
            x.active_section_color
        )),
        ro!(
            "SectionCutWidth",
            Class::Exact,
            |x| int(x.section_cut_width)
        ),
        ro!("SectionDefaultCutColor", Class::Byte, |x| color(
            x.section_cut_color
        )),
        ro!("SectionInactiveColor", Class::Byte, |x| color(
            x.inactive_section_color
        )),
        ro!("SilhouetteWidth", Class::Exact, |x| int(x.profiles_width)),
        ro!("SkyColor", Class::Byte, |x| color(x.sky_color)),
        ro!("Texture", Class::Exact, |x| Val::Bool(x.textures)),
        ro!("TransparencySort", Class::Exact, |x| int(
            x.transparency_quality
        )),
    ],
};

macro_rules! sh {
    ($key:literal, $class:expr, |$x:ident| $val:expr) => {
        of!(shadows, $key, $class, |$x| $val)
    };
}

const SHADOWS: Table<Owner> = Table {
    kinds: &["shadows", "scene_shadows"],
    rows: &[
        sh!("City", Class::Exact, |x| string(&x.city)),
        sh!("Country", Class::Exact, |x| string(&x.country)),
        sh!("Dark", Class::Exact, |x| int(x.dark)),
        sh!("DaylightSavings", Class::Exact, |x| Val::Bool(
            x.daylight_saving
        )),
        sh!("DisplayNorth", Class::Exact, |x| Val::Bool(
            x.north_displayed
        )),
        sh!("DisplayOnAllFaces", Class::Exact, |x| Val::Bool(x.on_faces)),
        sh!("DisplayOnGroundPlane", Class::Exact, |x| Val::Bool(
            x.on_ground
        )),
        sh!("DisplayShadows", Class::Exact, |x| Val::Bool(x.displayed)),
        sh!("EdgesCastShadows", Class::Exact, |x| Val::Bool(
            x.from_edges
        )),
        sh!("Latitude", Class::Exact, |x| Val::Num(x.latitude)),
        sh!("Light", Class::Exact, |x| int(x.light)),
        sh!("Longitude", Class::Exact, |x| Val::Num(x.longitude)),
        // Degrees from the green axis toward the red. Every dump holds 0,
        // so the direction of turn is not tested.
        sh!("NorthAngle", Class::Exact, |x| Val::Num(
            x.north[0].atan2(x.north[1]).to_degrees()
        )),
        sh!("ShadowTime", Class::Exact, |x| int(x.time)),
        sh!("ShadowTime_time_t", Class::Exact, |x| int(x.time)),
        sh!("TZOffset", Class::Exact, |x| Val::Num(x.tz_offset_h)),
        sh!("UseSunForAllShading", Class::Exact, |x| Val::Bool(
            x.use_sun_for_shading
        )),
    ],
};

const AXES: Table<Owner> = Table {
    kinds: &["axes", "scene_axes"],
    rows: &[
        of!(axes, "origin", Class::Exact, |x| nums(x.origin)),
        // Unit vectors SketchUp normalizes.
        of!(axes, "x", Class::Ulp(4), |x| nums(x.x)),
        of!(axes, "y", Class::Ulp(4), |x| nums(x.y)),
        of!(axes, "z", Class::Ulp(4), |x| nums(x.z)),
    ],
};

const UNITS: Table<()> = Table {
    kinds: &["units"],
    rows: &[
        row("LengthFormat", Class::Exact, |c, ()| {
            Some(int(c.model.units().length_format))
        }),
        row("LengthUnit", Class::Exact, |c, ()| {
            Some(int(c.model.units().length_unit))
        }),
        row("LengthPrecision", Class::Exact, |c, ()| {
            Some(int(c.model.units().length_precision))
        }),
        row("AnglePrecision", Class::Exact, |c, ()| {
            Some(int(c.model.units().angle_precision))
        }),
        row("LengthSnapEnabled", Class::Exact, |c, ()| {
            Some(Val::Bool(c.model.units().length_snap))
        }),
        row("LengthSnapLength", Class::Exact, |c, ()| {
            Some(Val::Num(c.model.units().length_snap_length))
        }),
        row("AngleSnapEnabled", Class::Exact, |c, ()| {
            Some(Val::Bool(c.model.units().angle_snap))
        }),
        row("SnapAngle", Class::Exact, |c, ()| {
            Some(Val::Num(c.model.units().snap_angle))
        }),
        row("SuppressUnitsDisplay", Class::Exact, |c, ()| {
            Some(Val::Bool(c.model.units().suppress_units_display))
        }),
        row("ForceInchDisplay", Class::Exact, |c, ()| {
            Some(Val::Bool(c.model.units().force_inch_display))
        }),
    ],
};

const GEO: Table<()> = Table {
    kinds: &["geo_location"],
    rows: &[
        row("Latitude", Class::Exact, |c, ()| {
            Some(Val::Num(c.model.geo_location()?.latitude))
        }),
        row("Longitude", Class::Exact, |c, ()| {
            Some(Val::Num(c.model.geo_location()?.longitude))
        }),
        row("GeoReferenceNorthAngle", Class::Exact, |c, ()| {
            Some(Val::Num(c.model.geo_location()?.north_angle))
        }),
        // The getter gives the stored number, as SketchUp does.
        row("ModelTranslationX", Class::Exact, |c, ()| {
            Some(Val::Num(c.model.geo_location()?.model_translation[0]))
        }),
        row("ModelTranslationY", Class::Exact, |c, ()| {
            Some(Val::Num(c.model.geo_location()?.model_translation[1]))
        }),
        row("UsesGeoReferencing", Class::Exact, |c, ()| {
            Some(Val::Bool(c.model.geo_location()?.uses_georeferencing))
        }),
    ],
};

const ANIMATION: Table<()> = Table {
    kinds: &["animation"],
    rows: &[
        row("transitions", Class::Exact, |c, ()| {
            Some(Val::Bool(c.model.animation().transitions))
        }),
        row("transition_s", Class::Exact, |c, ()| {
            Some(Val::Num(c.model.animation().transition_s))
        }),
        row("delay_s", Class::Exact, |c, ()| {
            Some(Val::Num(c.model.animation().delay_s))
        }),
        row("loop_slideshow", Class::Exact, |c, ()| {
            Some(Val::Bool(c.model.animation().loop_slideshow))
        }),
    ],
};

const MODEL: Table<()> = Table {
    kinds: &["model"],
    rows: &[
        row("guid", Class::Exact, |c, ()| {
            c.model.guid().map(|g| string(&dashed_guid(g)))
        }),
        row("active_layer", Class::Exact, |c, ()| {
            Some(Val::Str(c.layers.of(c.model.active_layer())))
        }),
        row("selected_scene", Class::Exact, |c, ()| {
            let scene = c.model.selected_scene().and_then(|id| c.model.scene(id));
            Some(scene.map_or(Val::Null, |s| string(s.name())))
        }),
        // Releases 3 to 5 have no style records (spec §14, 5 to 6).
        row("active_style", Class::Exact, |c, ()| {
            let style = c.model.active_style().and_then(|id| c.model.style(id));
            style.map(|s| string(s.name()))
        })
        .stored_from(6),
        row("current_material", Class::Exact, |c, ()| {
            let id = c.model.current_material();
            Some(id.map_or(Val::Null, |id| Val::Str(c.materials.of(id))))
        }),
        // Releases 3 to 6 have no anti-aliased-textures byte (spec §14.4).
        row("anti_aliased_textures", Class::Exact, |c, ()| {
            c.model.anti_aliased_textures().map(Val::Bool)
        })
        .stored_from(7),
    ],
};

const STYLE: Table<StyleId> = Table {
    kinds: &["style"],
    rows: &[
        row("name", Class::Exact, |c, id| {
            Some(string(c.model.style(id)?.name()))
        }),
        row("description", Class::Exact, |c, id| {
            Some(string(c.model.style(id)?.description()))
        }),
        row("active", Class::Exact, |c, id| {
            Some(Val::Bool(c.model.active_style() == Some(id)))
        }),
    ],
};

const SCENE: Table<SceneId> = Table {
    kinds: &["scene"],
    rows: &[
        row("name", Class::Exact, |c, id| {
            Some(string(c.model.scene(id)?.name()))
        }),
        row("description", Class::Exact, |c, id| {
            Some(string(c.model.scene(id)?.description()))
        }),
        row("hidden_layers", Class::Set, |c, id| {
            let layers = c.model.scene(id)?.hidden_layers();
            Some(Val::Set(
                layers.into_iter().map(|l| c.layers.of(l)).collect(),
            ))
        }),
        row("hidden_entities", Class::Set, |c, id| {
            let hidden = c.model.scene(id)?.hidden_entities();
            let keys = hidden.into_iter().map(|e| match c.refs.get(&e) {
                Some(key) => key.clone(),
                None => format!("unindexed {e:?}"),
            });
            Some(Val::Set(keys.collect()))
        }),
    ],
};

fn saved(c: &Check, id: SceneId, bit: u32) -> Option<Val> {
    Some(Val::Bool(c.model.scene(id)?.saved().has(bit)))
}

/// A stream file has one bit for the style and the display settings.
const SAVED: Table<SceneId> = Table {
    kinds: &["saved"],
    rows: &[
        row("camera", Class::Exact, |c, id| {
            saved(c, id, SceneProperties::CAMERA)
        }),
        row("rendering_options", Class::Exact, |c, id| {
            saved(c, id, SceneProperties::STYLE_AND_FOG)
        }),
        row("style", Class::Exact, |c, id| {
            saved(c, id, SceneProperties::STYLE_AND_FOG)
        }),
        row("shadow_info", Class::Exact, |c, id| {
            saved(c, id, SceneProperties::SHADOWS)
        }),
        row("axes", Class::Exact, |c, id| {
            saved(c, id, SceneProperties::AXES)
        }),
        row("hidden", Class::Exact, |c, id| {
            saved(c, id, SceneProperties::HIDDEN_GEOMETRY)
        }),
        row("hidden_layers", Class::Exact, |c, id| {
            saved(c, id, SceneProperties::VISIBLE_LAYERS)
        }),
        row("section_planes", Class::Exact, |c, id| {
            saved(c, id, SceneProperties::ACTIVE_SECTION_PLANES)
        }),
    ],
};

/// The keys checked by hand-written code: whether each side holds the
/// object at all, and what is no single row.
const HAND: &[&str] = &[
    "model.camera",
    "model.rendering",
    "model.shadows",
    "model.units",
    "model.axes",
    "model.animation",
    "model.geo_location",
    "model.active_section_plane",
    "scene.camera",
    "scene.rendering",
    "scene.shadows",
    "scene.axes",
    "scene.style_name",
];

fn keys() -> Vec<String> {
    MODEL
        .keys()
        .chain(CAMERA.keys())
        .chain(RENDERING.keys())
        .chain(SHADOWS.keys())
        .chain(AXES.keys())
        .chain(UNITS.keys())
        .chain(GEO.keys())
        .chain(ANIMATION.keys())
        .chain(STYLE.keys())
        .chain(SCENE.keys())
        .chain(SAVED.keys())
        .chain(HAND.iter().map(|k| k.to_string()))
        .collect()
}

fn diff(property: &str, dump: impl ToString, got: impl ToString) -> Diff {
    Diff {
        property: property.into(),
        dump: dump.to_string(),
        got: got.to_string(),
    }
}

fn presence(property: &str, want: bool, got: bool) -> Option<Diff> {
    let word = |x: bool| if x { "present" } else { "absent" };
    (want != got).then(|| diff(property, word(want), word(got)))
}

/// Pair a dump's named list with handles of the same name, the same-named
/// in order. What is left is reported.
fn pair_by_name<I: Copy>(
    c: &mut Check,
    kind: &str,
    dump: &[Value],
    skp: Vec<(I, String)>,
) -> Vec<(usize, I, String)> {
    let mut places: BTreeMap<String, Vec<I>> = BTreeMap::new();
    for (id, name) in skp.into_iter().rev() {
        places.entry(name).or_default().push(id);
    }
    c.paired_by_name(kind, dump.len(), places.values().map(Vec::len).sum());
    let mut out = Vec::new();
    for (at, value) in dump.iter().enumerate() {
        let name = text(&value["name"]);
        match places.get_mut(name).and_then(Vec::pop) {
            Some(id) => out.push((at, id, name.to_string())),
            None => c.unpaired(None, kind, name, true),
        }
    }
    for (name, left) in places {
        for _ in left {
            c.unpaired(None, kind, &name, false);
        }
    }
    out
}

/// A section plane by its four numbers.
fn plane_key(plane: [f64; 4]) -> String {
    format!("{:?}", plane.map(k6))
}

/// The active section plane of the model's own entities, or of the
/// definition the dump names.
fn active_section_plane(c: &Check, dump: &Value) -> Option<Diff> {
    let entities = match dump["within"].as_str() {
        None => Entities::Root,
        Some(name) => {
            let mut found = c.definitions.pairs.iter();
            let found = found.find(|p| c.definitions.of(p.1) == name);
            found.map_or(Entities::Root, |p| Entities::Definition(p.1))
        }
    };
    let got = c
        .model
        .active_section_plane(entities)
        .and_then(|id| c.model.section_plane(id))
        .map(|p| plane_key(p.plane()));
    let want = dump["plane"].is_array().then(|| {
        let plane = std::array::from_fn(|i| num(&dump["plane"][i]).unwrap_or(f64::NAN));
        plane_key(plane)
    });
    (want != got).then(|| {
        diff(
            "model.active_section_plane",
            format!("{want:?}"),
            format!("{got:?}"),
        )
    })
}

/// The stream container does not hold the setting and no dump has it on, so
/// it is listed as unchecked. In a dumped file a value on either side makes
/// that line stale. A converted file of the 2026 container holds it, and its
/// answer has to be the dump's.
fn profiles_only(c: &Check, owner: Owner, kind: &str, dump: &Value) -> Option<Diff> {
    let want = dump.get("DrawProfilesOnly")?;
    let got = rendering(c, owner)?.profiles_only;
    let wrong = match got {
        Some(got) if c.converted => *want != got,
        got => *want != false || got.is_some(),
    };
    wrong.then(|| {
        let property = format!("{kind}.DrawProfilesOnly");
        diff(&property, want, format!("{got:?}: the line is stale"))
    })
}

/// SketchUp reports the background color for a fog color that is not stored,
/// while the fog uses the background. With it off, what SketchUp reports is
/// not explained, and a candidate entry holds it.
fn unset_fog_color(c: &Check, owner: Owner, kind: &str, dump: &Value, out: &mut Vec<Diff>) {
    let Some(options) = rendering(c, owner) else {
        return;
    };
    let Some(want) = dump.get("FogColor") else {
        return;
    };
    if options.fog_color != [0; 4] {
        return;
    }
    let property = format!("{kind}.FogColor");
    out.retain(|d| d.property != property);
    if !options.fog_uses_background {
        out.push(diff(&property, want, FOG_OWN_COLOR));
    } else if *want != dump["BackgroundColor"] {
        let back = &dump["BackgroundColor"];
        let got = format!("unset, fog uses the background, which the dump gives as {back}");
        out.push(diff(&property, want, got));
    }
}

pub const FOG_OWN_COLOR: &str = "unset, fog does not use the background";

/// Below release 4 the model's camera has a direction and no target
/// (spec §14), and SketchUp picks the distance. The directions are compared
/// instead.
fn camera_direction(c: &Check, dump: &Value, out: &mut Vec<Diff>) {
    let (Some(camera), Some(_)) = (c.model.camera(), dump.get("target")) else {
        return;
    };
    let unit = |eye: [f64; 3], target: [f64; 3]| -> [f64; 3] {
        let d: [f64; 3] = std::array::from_fn(|i| target[i] - eye[i]);
        let length = d.iter().map(|x| x * x).sum::<f64>().sqrt();
        d.map(|x| x / length)
    };
    let want = unit(point(&dump["eye"]), point(&dump["target"]));
    let got = unit(camera.eye, camera.target);
    out.retain(|d| d.property != "camera.target");
    if !(0..3).all(|i| (want[i] - got[i]).abs() <= DIRECTION) {
        out.push(diff(
            "camera.target",
            format!("direction {want:?}"),
            format!("direction {got:?}"),
        ));
    }
}

/// Computed on both sides; the largest difference measured is 2.0e-14.
const DIRECTION: f64 = 2e-13;

/// The camera, display settings, shadow settings and axes an object holds.
fn settings(c: &Check, owner: Owner, dump: &Value) -> Vec<Diff> {
    let mut out = Vec::new();
    let part = |key: &str| Some(&dump[key]).filter(|v| v.is_object());
    if let Some(v) = part("camera") {
        let kind = if owner.is_some() {
            "scene_camera"
        } else {
            "camera"
        };
        let mut diffs = compare(c, &CAMERA, kind, v, owner);
        if owner.is_none() && c.major < 4 {
            camera_direction(c, v, &mut diffs);
        }
        out.extend(diffs);
    }
    if let Some(v) = part("rendering") {
        let kind = if owner.is_some() {
            "scene_rendering"
        } else {
            "rendering"
        };
        let mut diffs = compare(c, &RENDERING, kind, v, owner);
        unset_fog_color(c, owner, kind, v, &mut diffs);
        out.extend(diffs);
        out.extend(profiles_only(c, owner, kind, v));
    }
    if let Some(v) = part("shadows") {
        let kind = if owner.is_some() {
            "scene_shadows"
        } else {
            "shadows"
        };
        out.extend(compare(c, &SHADOWS, kind, v, owner));
    }
    if let Some(v) = part("axes") {
        let kind = if owner.is_some() {
            "scene_axes"
        } else {
            "axes"
        };
        out.extend(compare(c, &AXES, kind, v, owner));
    }
    out
}

fn model(c: &mut Check) {
    let dump: &Value = &c.dump["model"];
    let mut out = compare(c, &MODEL, "model", dump, ());
    out.extend(compare(c, &UNITS, "units", &dump["units"], ()));
    out.extend(compare(c, &ANIMATION, "animation", &dump["animation"], ()));
    c.note("model.units", &dump["units"]);
    c.note("model.animation", &dump["animation"]);
    let m = c.model;
    for (property, got) in [
        ("model.camera", m.camera().is_some()),
        ("model.rendering", m.rendering().is_some()),
        ("model.shadows", m.shadows().is_some()),
        ("model.axes", m.axes().is_some()),
    ] {
        c.seen.borrow_mut().insert(property.into());
        out.extend(presence(property, true, got));
    }
    out.extend(settings(c, None, dump));
    let geo = &dump["geo_location"];
    c.note("model.geo_location", geo);
    out.extend(presence(
        "model.geo_location",
        geo.is_object(),
        m.geo_location().is_some(),
    ));
    if geo.is_object() {
        out.extend(compare(c, &GEO, "geo_location", geo, ()));
    }
    let active = &dump["active_section_plane"];
    c.note("model.active_section_plane", &active["plane"]);
    out.extend(active_section_plane(c, active));
    c.report(None, "model", out);
}

fn styles(c: &mut Check) {
    let dump: &Value = c.dump;
    let skp = c
        .model
        .styles()
        .map(|id| (id, c.model.style(id).unwrap().name().to_string()))
        .collect();
    let list = items(&dump["styles"]);
    // Releases 3 to 5 have no style records: SketchUp makes one on open.
    if c.major < 6 && c.model.styles().next().is_none() {
        c.paired_by_name("style", list.len(), 0);
        return;
    }
    for (at, id, name) in pair_by_name(c, "style", list, skp) {
        let out = compare(c, &STYLE, "style", &list[at], id);
        c.report(None, &name, out);
    }
}

/// A scene's own transition and delay. Every dump holds -1, SketchUp's value
/// for a scene with no time of its own, so no dump witnesses a time and the
/// getter counts as unchecked. It is still held to give none where the dump
/// gives none, and the dump's time where there is one.
fn page_times(c: &Check, id: SceneId, dump: &Value) -> Vec<Diff> {
    let extras = c.model.scene(id).unwrap().page_extras();
    let held = [
        ("transition_s", extras.as_ref().and_then(|x| x.transition_s)),
        ("delay_s", extras.as_ref().and_then(|x| x.delay_s)),
    ];
    let mut out = Vec::new();
    for (key, got) in held {
        let Some(want) = dump.get(key) else {
            continue;
        };
        let none = num(want) == Some(-1.0);
        let agrees = match got {
            None => none,
            Some(got) => !none && num(want) == Some(got),
        };
        if !agrees {
            out.push(diff(&format!("scene.{key}"), want, format!("{got:?}")));
        }
    }
    out
}

/// A scene's optional parts are present where its flags say it saves them,
/// and are compared there. Of a part that is not saved the console reports
/// the values in effect, which are not the file's.
fn scene(c: &Check, id: SceneId, dump: &Value) -> Vec<Diff> {
    let mut out = compare(c, &SCENE, "scene", dump, id);
    out.extend(compare(c, &SAVED, "saved", &dump["saved"], id));
    out.extend(page_times(c, id, dump));
    let s = c.model.scene(id).unwrap();
    let on = |flag: &str| dump["saved"][flag] == true;
    let mut parts = dump.clone();
    for (key, flag, got) in [
        ("camera", "camera", s.camera().is_some()),
        ("rendering", "rendering_options", s.rendering().is_some()),
        ("shadows", "shadow_info", s.shadows().is_some()),
        ("axes", "axes", s.axes().is_some()),
    ] {
        let property = format!("scene.{key}");
        if on(flag) {
            c.seen.borrow_mut().insert(property.clone());
        }
        out.extend(presence(&property, on(flag), got));
        if !on(flag) {
            parts[key] = Value::Null;
        }
    }
    out.extend(settings(c, Some(id), &parts));
    let want = if on("style") {
        text(&dump["style_name"])
    } else {
        ""
    };
    if !want.is_empty() && c.major >= 6 {
        c.seen.borrow_mut().insert("scene.style_name".into());
    }
    let unstored = c.major < 6 && s.style_name().is_empty();
    if s.style_name() != want && !unstored {
        out.push(diff("scene.style_name", want, s.style_name()));
    }
    out
}

fn scenes(c: &mut Check) {
    let dump: &Value = c.dump;
    let skp = c
        .model
        .scenes()
        .map(|id| (id, c.model.scene(id).unwrap().name().to_string()))
        .collect();
    let list = items(&dump["scenes"]);
    for (at, id, name) in pair_by_name(c, "scene", list, skp) {
        let out = scene(c, id, &list[at]);
        c.report(None, &format!("scene {name}"), out);
    }
}

fn run(c: &mut Check) {
    model(c);
    styles(c);
    scenes(c);
}
