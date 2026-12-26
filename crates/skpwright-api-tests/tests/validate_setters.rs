//! The setters for what the getters give and no other call could say: a
//! scene's saved word, the current-settings style record, a colorized
//! texture, a texture's average color and a procedure kind's description.
//! Beside them, the active style's own settings in a written file, and a
//! persistent id that two entities share.

#![allow(clippy::field_reassign_with_default)]

use std::path::PathBuf;

use skpwright::{
    Axes, Camera, Color, CurrentStyle, DefinitionKind, Entities, EntityId, Environment, ErrorKind,
    Model, NoteKind, ProcedureData, Release, RenderingOptions, SceneId, SceneProperties,
    ShadowInfo, WriteEnv, WriteOptions,
};

#[path = "support/rebuild.rs"]
mod rebuild;

/// A 1x1 PNG.
const PNG: [u8; 69] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0x21, 0x27, 0x07,
    0x00, 0x02, 0xb6, 0x01, 0x05, 0x0a, 0x5b, 0xa6, 0x06, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

const CAMERA: u32 = SceneProperties::CAMERA;
const STYLE: u32 = SceneProperties::STYLE_AND_FOG;
const SHADOWS: u32 = SceneProperties::SHADOWS;
const AXES: u32 = SceneProperties::AXES;
const LAYERS: u32 = SceneProperties::VISIBLE_LAYERS;
const PLANES: u32 = SceneProperties::ACTIVE_SECTION_PLANES;
const HIDDEN_BITS: [u32; 3] = [
    SceneProperties::HIDDEN_GEOMETRY,
    SceneProperties::HIDDEN_GEOMETRY_2,
    SceneProperties::HIDDEN_OBJECTS,
];
const ENVIRONMENT: u32 = SceneProperties::ENVIRONMENT;
/// Set in every page seen. A word that holds it is one of the archive
/// container's own, and is written with the hidden bits as they are.
const EVERY_PAGE: u32 = 2048;

const BOTH: [Release; 2] = [Release::R2017, Release::LATEST];

fn read(rel: &str) -> Model {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    Model::read(path).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn write(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    m.to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release}: {e}"))
        .bytes
}

fn reread(m: &Model, release: Release) -> Model {
    Model::parse(&write(m, release)).unwrap_or_else(|e| panic!("{release}: {e}"))
}

fn first_scene(m: &Model) -> SceneId {
    m.scenes().next().unwrap()
}

fn word(m: &Model, s: SceneId) -> u32 {
    m.scene(s).unwrap().saved().0
}

fn set_saved(m: &mut Model, s: SceneId, bits: u32) {
    m.scene_mut(s)
        .unwrap()
        .set_saved(SceneProperties(bits))
        .unwrap();
}

fn some_camera() -> Camera {
    let mut c = Camera::default();
    c.eye = [100.0, 100.0, 100.0];
    c.up = [0.0, 0.0, 1.0];
    c.perspective = true;
    c.fov_deg = 35.0;
    c.scale_2d = 1.0;
    c
}

fn some_axes() -> Axes {
    let mut a = Axes::default();
    a.origin = [1.0, 2.0, 3.0];
    a.x = [1.0, 0.0, 0.0];
    a.y = [0.0, 1.0, 0.0];
    a.z = [0.0, 0.0, 1.0];
    a
}

/// A model with one face and a scene that holds content for the camera,
/// style and fog, shadows and axes.
fn full_scene() -> (Model, SceneId, EntityId) {
    let mut m = Model::new();
    let face = m
        .add_face(
            Entities::Root,
            &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]],
            &[],
        )
        .unwrap();
    let s = m.add_scene("s").unwrap();
    let mut x = m.scene_mut(s).unwrap();
    x.set_camera(Some(some_camera())).unwrap();
    x.set_rendering(Some(RenderingOptions::sketchup_default()))
        .unwrap();
    x.set_shadows(Some(ShadowInfo::default())).unwrap();
    x.set_axes(Some(some_axes())).unwrap();
    (m, s, EntityId::Face(face))
}

// the saved word: content bits

#[test]
fn the_word_given_is_the_word_read_back() {
    let (mut m, s, _) = full_scene();
    for bits in [
        CAMERA | STYLE | SHADOWS | AXES | EVERY_PAGE,
        CAMERA | STYLE | SHADOWS | AXES | LAYERS | PLANES | ENVIRONMENT | EVERY_PAGE,
    ] {
        set_saved(&mut m, s, bits);
        assert_eq!(word(&m, s), bits);
        let back = reread(&m, Release::LATEST);
        assert_eq!(word(&back, first_scene(&back)), bits);
    }
}

#[test]
fn a_content_bit_given_off_drops_the_content() {
    let all = CAMERA | STYLE | SHADOWS | AXES;
    for off in [CAMERA, STYLE, SHADOWS, AXES] {
        let (mut m, s, _) = full_scene();
        set_saved(&mut m, s, (all & !off) | EVERY_PAGE);
        assert_eq!(word(&m, s), (all & !off) | EVERY_PAGE, "{off}");
        let mut written = vec![reread(&m, Release::LATEST)];
        written.push(m);
        for m in &written {
            let r = m.scene(first_scene(m)).unwrap();
            assert_eq!(r.camera().is_none(), off == CAMERA, "{off}");
            assert_eq!(r.rendering().is_none(), off == STYLE, "{off}");
            assert_eq!(r.shadows().is_none(), off == SHADOWS, "{off}");
            assert_eq!(r.axes().is_none(), off == AXES, "{off}");
        }
        let back = reread(&written[1], Release::R2017);
        assert_eq!(word(&back, first_scene(&back)) & all, all & !off, "{off}");
    }
}

#[test]
fn a_content_bit_given_on_without_content_is_not_taken() {
    let mut m = Model::new();
    let s = m.add_scene("s").unwrap();
    set_saved(&mut m, s, CAMERA | STYLE | SHADOWS | AXES | EVERY_PAGE);
    assert_eq!(word(&m, s), EVERY_PAGE);
    let r = m.scene(s).unwrap();
    assert_eq!((r.camera(), r.axes()), (None, None));
    assert!(r.rendering().is_none() && r.shadows().is_none());
    for release in BOTH {
        let back = reread(&m, release);
        let bits = word(&back, first_scene(&back));
        assert_eq!(bits & (CAMERA | STYLE | SHADOWS | AXES), 0, "{release}");
    }
}

#[test]
fn style_and_fog_off_keeps_the_name_of_the_style() {
    let mut m = Model::new();
    let style = m
        .add_style("Look", RenderingOptions::sketchup_default())
        .unwrap();
    let s = m.add_scene("s").unwrap();
    m.scene_mut(s).unwrap().set_style(Some(style)).unwrap();
    assert_eq!(word(&m, s), STYLE);
    set_saved(&mut m, s, EVERY_PAGE);
    let r = m.scene(s).unwrap();
    assert_eq!(word(&m, s), EVERY_PAGE);
    assert!(r.rendering().is_none());
    assert_eq!((r.style(), r.style_name()), (Some(style), "Look"));
    // The stream container holds no name for such a scene.
    let back = reread(&m, Release::LATEST);
    let r = back.scene(first_scene(&back)).unwrap();
    assert!(r.rendering().is_none());
    assert_eq!(r.style_name(), "Look");
    assert_eq!(r.saved().0, EVERY_PAGE);
}

// the saved word: the hidden bits

/// Every non-empty set of the three hidden bits.
fn hidden_sets() -> impl Iterator<Item = u32> {
    (1..8u32).map(|n| {
        (0..3)
            .filter(|k| n & (1 << k) != 0)
            .fold(0, |bits, k| bits | HIDDEN_BITS[k])
    })
}

#[test]
fn each_hidden_bit_is_stored_on_its_own_and_keeps_the_list() {
    let all = HIDDEN_BITS.iter().fold(0, |a, b| a | b);
    for bits in hidden_sets() {
        let (mut m, s, face) = full_scene();
        m.scene_mut(s)
            .unwrap()
            .set_hidden_entities(Some(&[face]))
            .unwrap();
        let rest = word(&m, s) & !all;
        set_saved(&mut m, s, rest | bits | EVERY_PAGE);
        assert_eq!(word(&m, s), rest | bits | EVERY_PAGE, "{bits}");
        assert_eq!(m.scene(s).unwrap().hidden_entities(), [face], "{bits}");

        let back = reread(&m, Release::LATEST);
        let r = back.scene(first_scene(&back)).unwrap();
        assert_eq!(r.saved().0, rest | bits | EVERY_PAGE, "{bits}");
        assert_eq!(r.hidden_entities().len(), 1, "{bits}");

        // The stream container has the first of the three alone.
        if bits & SceneProperties::HIDDEN_GEOMETRY != 0 {
            let back = reread(&m, Release::R2017);
            let r = back.scene(first_scene(&back)).unwrap();
            assert!(r.saved().has(SceneProperties::HIDDEN_GEOMETRY), "{bits}");
            assert_eq!(r.hidden_entities().len(), 1, "{bits}");
        }
    }
}

#[test]
fn the_hidden_list_goes_when_all_three_bits_are_off() {
    let (mut m, s, face) = full_scene();
    m.scene_mut(s)
        .unwrap()
        .set_hidden_entities(Some(&[face]))
        .unwrap();
    let all = HIDDEN_BITS.iter().fold(0, |a, b| a | b);
    let rest = word(&m, s) & !all;
    set_saved(&mut m, s, rest | EVERY_PAGE);
    assert_eq!(word(&m, s), rest | EVERY_PAGE);
    assert!(m.scene(s).unwrap().hidden_entities().is_empty());
    // Saved again, it hides nothing.
    set_saved(&mut m, s, rest | all | EVERY_PAGE);
    assert!(m.scene(s).unwrap().hidden_entities().is_empty());
    for release in BOTH {
        let back = reread(&m, release);
        let r = back.scene(first_scene(&back)).unwrap();
        assert!(r.hidden_entities().is_empty(), "{release}");
    }
}

// the saved word: visible layers and active section planes

#[test]
fn layers_and_section_planes_off_empty_their_lists() {
    let (mut m, s, _) = full_scene();
    let layer = m.add_layer("Walls").unwrap();
    let plane = m
        .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -1.0])
        .unwrap();
    let mut x = m.scene_mut(s).unwrap();
    x.set_hidden_layers(Some(&[layer])).unwrap();
    x.set_active_section_planes(Some(&[plane])).unwrap();
    let base = word(&m, s) & !(LAYERS | PLANES);

    set_saved(&mut m, s, base | LAYERS | PLANES | EVERY_PAGE);
    let r = m.scene(s).unwrap();
    assert_eq!(r.hidden_layers(), [layer]);
    assert_eq!(r.active_section_planes(), [plane]);

    set_saved(&mut m, s, base | EVERY_PAGE);
    let r = m.scene(s).unwrap();
    assert!(r.hidden_layers().is_empty() && r.active_section_planes().is_empty());

    // On without a list, as given.
    set_saved(&mut m, s, base | LAYERS | PLANES | EVERY_PAGE);
    assert_eq!(word(&m, s), base | LAYERS | PLANES | EVERY_PAGE);
    for release in BOTH {
        let back = reread(&m, release);
        let r = back.scene(first_scene(&back)).unwrap();
        assert_eq!(
            r.saved().0 & (LAYERS | PLANES),
            LAYERS | PLANES,
            "{release}"
        );
        assert!(r.hidden_layers().is_empty(), "{release}");
        assert!(r.active_section_planes().is_empty(), "{release}");
    }
}

// the saved word: the environment

#[test]
fn the_environment_bit_with_none_named_is_a_page_that_names_none() {
    let mut m = Model::new();
    let s = m.add_scene("s").unwrap();
    assert!(!m.scene(s).unwrap().saves_environment());
    set_saved(&mut m, s, ENVIRONMENT | EVERY_PAGE);
    let mut models = vec![reread(&m, Release::LATEST)];
    models.push(m);
    for m in &models {
        let r = m.scene(first_scene(m)).unwrap();
        assert_eq!((r.environment(), r.saves_environment()), (None, true));
        assert_eq!(r.saved().0, ENVIRONMENT | EVERY_PAGE);
    }
}

#[test]
fn the_environment_bit_keeps_or_drops_a_named_environment() {
    let mut m = Model::new();
    let e = m.add_environment(Environment::default()).unwrap();
    let s = m.add_scene("s").unwrap();
    m.scene_mut(s).unwrap().set_environment(Some(e)).unwrap();
    set_saved(&mut m, s, ENVIRONMENT | EVERY_PAGE);
    assert_eq!(m.scene(s).unwrap().environment(), Some(e));
    let back = reread(&m, Release::LATEST);
    assert!(back
        .scene(first_scene(&back))
        .unwrap()
        .environment()
        .is_some());

    set_saved(&mut m, s, EVERY_PAGE);
    let mut models = vec![reread(&m, Release::LATEST)];
    models.push(m);
    for m in &models {
        let r = m.scene(first_scene(m)).unwrap();
        assert_eq!((r.environment(), r.saves_environment()), (None, false));
        assert_eq!(r.saved().0, EVERY_PAGE);
    }
}

// the saved word: every other bit

#[test]
fn every_other_bit_is_stored_as_given() {
    let mut m = Model::new();
    let s = m.add_scene("s").unwrap();
    for bits in [
        SceneProperties::POINT_CLOUD_DATA,
        EVERY_PAGE,
        SceneProperties::POINT_CLOUD_DATA | EVERY_PAGE | 0x1000 | 0x8000_0000,
        0,
    ] {
        set_saved(&mut m, s, bits);
        assert_eq!(word(&m, s), bits);
        let back = reread(&m, Release::LATEST);
        assert_eq!(word(&back, first_scene(&back)), bits, "{bits:#x}");
    }
}

/// A word read from a file and given back changes nothing that is written.
#[test]
fn a_scene_given_its_own_word_writes_the_same_file() {
    for rel in ["2017/house-plus.skp", "2017/feature-pack.skp"] {
        let original = read(rel);
        let mut m = original.clone();
        let scenes: Vec<_> = m.scenes().collect();
        assert!(!scenes.is_empty(), "{rel}");
        for s in scenes {
            let bits = word(&m, s);
            set_saved(&mut m, s, bits);
            assert_eq!(word(&m, s), bits, "{rel}");
        }
        for release in BOTH {
            assert!(
                write(&m, release) == write(&original, release),
                "{rel}: {release}: the file changed"
            );
        }
    }
}

// the saved word: a 2017 word, and bit 512

/// A word with the hidden bit 16 and no bit past 64 other than 512 is a
/// 2017 word, where bit 16 is the one hidden property. Written to an archive
/// file it holds all three bits; bit 512, the environment property, does not
/// stop that.
#[test]
fn a_2017_word_is_written_to_an_archive_file_with_the_three_hidden_bits() {
    let all = HIDDEN_BITS.iter().fold(0, |a, b| a | b);
    for environment in [0, ENVIRONMENT] {
        let (mut m, s, face) = full_scene();
        m.scene_mut(s)
            .unwrap()
            .set_hidden_entities(Some(&[face]))
            .unwrap();
        let content = CAMERA | STYLE | SHADOWS | AXES;
        let bits = content | SceneProperties::HIDDEN_GEOMETRY | environment;
        set_saved(&mut m, s, bits);
        assert_eq!(word(&m, s), bits);

        let back = reread(&m, Release::LATEST);
        let r = back.scene(first_scene(&back)).unwrap();
        let got = r.saved().0;
        assert_eq!(got & all, all, "{bits:#x}: {got:#x}");
        assert_eq!(got & content, content, "{bits:#x}: {got:#x}");
        if environment != 0 {
            assert_eq!(got & ENVIRONMENT, ENVIRONMENT, "{got:#x}");
            assert!(r.saves_environment());
        }
        assert_eq!(r.hidden_entities().len(), 1, "{bits:#x}");
    }
}

// the current-settings style record

#[test]
fn the_current_style_record_is_stored_as_given() {
    let mut m = Model::new();
    let style = m
        .add_style("Look", RenderingOptions::sketchup_default())
        .unwrap();
    m.set_active_style(Some(style)).unwrap();
    assert_eq!(m.current_style(), None);
    for modified in [true, false] {
        let mut record = CurrentStyle::default();
        record.name = "Renamed".into();
        record.description = "as edited".into();
        record.modified = modified;
        m.set_current_style(Some(record.clone())).unwrap();
        assert_eq!(m.current_style(), Some(&record));
        let back = reread(&m, Release::LATEST);
        assert_eq!(back.current_style(), Some(&record));
        // The stream container leaves the record out.
        assert_eq!(reread(&m, Release::R2017).current_style(), None);
    }
    m.set_current_style(None).unwrap();
    assert_eq!(m.current_style(), None);
    assert_eq!(reread(&m, Release::LATEST).current_style(), None);
}

// the active style's own settings

#[test]
fn the_active_styles_settings_are_written_as_the_model_holds_them() {
    let mut own = RenderingOptions::sketchup_default();
    own.background = [10, 20, 30, 255];
    own.edge_color = [40, 50, 60, 255];
    own.profiles_width = 7;
    own.model_axes = false;
    let mut shown = RenderingOptions::sketchup_default();
    shown.background = [200, 210, 220, 255];
    shown.edge_color = [230, 240, 250, 255];
    shown.profiles_width = 3;
    shown.model_axes = true;

    let mut m = Model::new();
    let style = m.add_style("Look", own.clone()).unwrap();
    m.set_active_style(Some(style)).unwrap();
    m.set_rendering(Some(shown.clone())).unwrap();
    let pick = |r: &RenderingOptions| (r.background, r.edge_color, r.profiles_width, r.model_axes);
    for release in BOTH {
        let back = reread(&m, release);
        let active = back.active_style().unwrap();
        let settings = back.style(active).unwrap().settings();
        assert_eq!(pick(settings), pick(&own), "{release}: the style");
        let display = back.rendering().unwrap();
        assert_eq!(pick(display), pick(&shown), "{release}: the display");
    }
}

/// Two committed saves whose active style differs from their display
/// settings, with no current-settings record.
#[test]
fn a_rebuilt_save_keeps_the_active_styles_settings() {
    let pick = |m: &Model| {
        let active = m.active_style().unwrap();
        let s = m.style(active).unwrap().settings().clone();
        (
            s.background,
            s.edge_color,
            s.section_fill_color,
            s.fog_uses_background,
        )
    };
    for rel in [
        "2025/material_folder_names_2025.skp",
        "2022/v_slot_RPI_mount.skp",
    ] {
        let source = read(rel);
        let rebuilt =
            rebuild::rebuild_through_api(&source).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let want = pick(&reread(&source, Release::LATEST));
        assert_eq!(pick(&reread(&rebuilt, Release::LATEST)), want, "{rel}");
    }
}

// a colorized texture and a texture's average color

fn textured() -> (Model, skpwright::MaterialId) {
    let mut m = Model::new();
    let id = m
        .add_textured_material("Brick", PNG.to_vec(), [10.0, 10.0])
        .unwrap();
    m.material_mut(id)
        .unwrap()
        .set_color(Color::new(1, 2, 3, 255))
        .unwrap();
    (m, id)
}

fn only_material(m: &Model) -> skpwright::MaterialRef<'_> {
    let id = m
        .materials()
        .find(|&i| m.material(i).unwrap().name() == "Brick")
        .unwrap();
    m.material(id).unwrap()
}

#[test]
fn a_textured_material_is_colorized_or_not() {
    let (mut m, id) = textured();
    for colorized in [true, false] {
        m.material_mut(id)
            .unwrap()
            .set_colorized(colorized)
            .unwrap();
        assert_eq!(m.material(id).unwrap().colorized(), colorized);
        for release in BOTH {
            let back = reread(&m, release);
            assert_eq!(only_material(&back).colorized(), colorized, "{release}");
        }
    }
}

/// The color and the average are two values, and both containers hold both,
/// the average with all four channels.
#[test]
fn an_average_color_set_leaves_the_color() {
    let (mut m, id) = textured();
    let color = m.material(id).unwrap().color();
    let average = Color::new(10, 20, 30, 136);
    m.material_mut(id)
        .unwrap()
        .set_texture_average(average)
        .unwrap();
    let r = m.material(id).unwrap();
    assert_eq!((r.color(), r.texture_average()), (color, Some(average)));
    let options = WriteOptions::new()
        .release(Release::LATEST)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    let notes = m.to_bytes(&options).unwrap().notes;
    assert!(
        notes
            .iter()
            .all(|n| n.kind() != NoteKind::MaterialColorAlpha),
        "{notes:?}"
    );
    for release in BOTH {
        let back = reread(&m, release);
        let r = only_material(&back);
        assert_eq!(
            (r.color(), r.texture_average()),
            (color, Some(average)),
            "{release}"
        );
    }
}

#[test]
fn a_color_set_leaves_the_average_and_takes_no_alpha() {
    let (mut m, id) = textured();
    let average = Color::new(10, 20, 30, 136);
    m.material_mut(id)
        .unwrap()
        .set_texture_average(average)
        .unwrap();
    let alpha = m.material(id).unwrap().color().a;
    m.material_mut(id)
        .unwrap()
        .set_color(Color::new(40, 50, 60, 7))
        .unwrap();
    let want = Color::new(40, 50, 60, alpha);
    let r = m.material(id).unwrap();
    assert_eq!((r.color(), r.texture_average()), (want, Some(average)));
    let back = reread(&m, Release::LATEST);
    let r = only_material(&back);
    assert_eq!((r.color(), r.texture_average()), (want, Some(average)));
}

/// `pin-one.skp` holds a color and an average that differ, on a material
/// that is not colorized.
#[test]
fn a_color_and_an_average_that_differ_survive_a_rebuild() {
    let source = read("2017/pin-one.skp");
    let differing = |m: &Model| -> Vec<(Color, Color)> {
        m.materials()
            .filter_map(|i| {
                let r = m.material(i).unwrap();
                let average = r.texture_average()?;
                (!r.colorized() && r.color() != average).then(|| (r.color(), average))
            })
            .collect()
    };
    let want = [(
        Color::new(204, 176, 127, 255),
        Color::new(203, 176, 126, 255),
    )];
    assert_eq!(differing(&source), want);
    let rebuilt = rebuild::rebuild_through_api(&source).unwrap();
    assert_eq!(differing(&rebuilt), want);
    assert_eq!(differing(&reread(&rebuilt, Release::R2017)), want);
}

#[test]
fn a_colorized_materials_color_and_average_are_set_apart() {
    let (mut m, id) = textured();
    let average = Color::new(10, 20, 30, 136);
    let color = m.material(id).unwrap().color();
    let mut x = m.material_mut(id).unwrap();
    x.set_colorized(true).unwrap();
    x.set_texture_average(average).unwrap();
    let r = m.material(id).unwrap();
    assert_eq!((r.color(), r.texture_average()), (color, Some(average)));
    let tint = Color::new(40, 50, 60, color.a);
    m.material_mut(id).unwrap().set_color(tint).unwrap();
    let r = m.material(id).unwrap();
    assert_eq!((r.color(), r.texture_average()), (tint, Some(average)));
}

/// An archive file holds a colorized texture's color and average apart,
/// the average with all four channels.
#[test]
fn a_colorized_textures_average_color_reads_back() {
    let (mut m, id) = textured();
    let average = Color::new(10, 20, 30, 136);
    let mut x = m.material_mut(id).unwrap();
    x.set_colorized(true).unwrap();
    x.set_texture_average(average).unwrap();
    let back = reread(&m, Release::LATEST);
    let r = only_material(&back);
    assert_eq!(r.texture_average(), Some(average));
    let c = r.color();
    assert_eq!((c.r, c.g, c.b), (1, 2, 3));
}

#[test]
fn a_solid_material_takes_neither() {
    let mut m = Model::new();
    let id = m.add_material("Red", Color::new(200, 30, 30, 255)).unwrap();
    let e = m.material_mut(id).unwrap().set_colorized(true).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::InvalidInput);
    let e = m
        .material_mut(id)
        .unwrap()
        .set_texture_average(Color::new(1, 2, 3, 4))
        .unwrap_err();
    assert_eq!(e.kind(), ErrorKind::InvalidInput);
    let r = m.material(id).unwrap();
    assert!(!r.colorized());
    assert_eq!(r.texture_average(), None);
}

// the alpha byte of a textured material's color

/// `png-texture.skp` holds an image average whose alpha is 136, and a color
/// of alpha 255, on a material of full opacity.
#[test]
fn a_textured_materials_color_alpha_survives_a_rebuild() {
    let source = read("2017/png-texture.skp");
    let held = |m: &Model| -> (Color, Option<Color>, f64) {
        m.materials()
            .filter_map(|i| m.material(i))
            .find(|r| r.name() == "TextureWithAlpha")
            .map(|r| (r.color(), r.texture_average(), r.opacity()))
            .unwrap()
    };
    let want = (
        Color::new(112, 112, 112, 255),
        Some(Color::new(112, 112, 112, 136)),
        1.0,
    );
    assert_eq!(held(&source), want);
    let rebuilt = rebuild::rebuild_through_api(&source).unwrap();
    assert_eq!(held(&rebuilt), want);
    for release in BOTH {
        assert_eq!(held(&reread(&rebuilt, release)), want, "{release}");
    }
}

/// The alpha is set alone: the color, the opacity and the average stay, and
/// a color set afterwards keeps it. The color attributes of an archive file
/// hold no alpha, so the color reads opaque from there.
#[test]
fn a_color_alpha_set_leaves_the_rest() {
    let (mut m, id) = textured();
    let average = Color::new(10, 20, 30, 200);
    let mut x = m.material_mut(id).unwrap();
    x.set_texture_average(average).unwrap();
    x.set_color_alpha(136).unwrap();
    let r = m.material(id).unwrap();
    assert_eq!(r.color(), Color::new(1, 2, 3, 136));
    assert_eq!((r.opacity(), r.texture_average()), (1.0, Some(average)));
    for (release, alpha) in [(Release::R2017, 136), (Release::LATEST, 255)] {
        let back = reread(&m, release);
        let r = only_material(&back);
        assert_eq!(r.color(), Color::new(1, 2, 3, alpha), "{release}");
        assert_eq!(r.texture_average(), Some(average), "{release}");
        assert_eq!(r.opacity(), 1.0, "{release}");
    }
    let mut x = m.material_mut(id).unwrap();
    x.set_color(Color::new(40, 50, 60, 7)).unwrap();
    assert_eq!(m.material(id).unwrap().color(), Color::new(40, 50, 60, 136));
}

/// The archive container stores no alpha for a material's color (§16.6), so
/// a write of a colorized texture that holds one says that it is left out.
#[test]
fn a_colorized_textures_color_alpha_is_kept_or_noted() {
    let mut m = read("2017/png-texture.skp");
    let id = m
        .materials()
        .find(|&i| m.material(i).unwrap().name() == "TextureWithAlpha")
        .unwrap();
    let mut x = m.material_mut(id).unwrap();
    x.set_colorized(true).unwrap();
    x.set_color_alpha(128).unwrap();
    let alpha = |m: &Model| {
        m.materials()
            .filter_map(|i| m.material(i))
            .find(|r| r.name() == "TextureWithAlpha")
            .unwrap()
            .color()
            .a
    };
    assert_eq!(alpha(&reread(&m, Release::R2017)), 128);

    let options = WriteOptions::new()
        .release(Release::LATEST)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    let written = m.to_bytes(&options).unwrap();
    let back = alpha(&Model::parse(&written.bytes).unwrap());
    let notes: Vec<String> = written.notes.iter().map(ToString::to_string).collect();
    assert!(
        back == 128 || notes.iter().any(|n| n.contains("alpha")),
        "the alpha reads back {back} and no note says so: {notes:?}"
    );
}

/// A solid material's alpha is its opacity.
#[test]
fn a_solid_material_takes_no_color_alpha() {
    let mut m = Model::new();
    let id = m.add_material("Red", Color::new(200, 30, 30, 255)).unwrap();
    let e = m
        .material_mut(id)
        .unwrap()
        .set_color_alpha(136)
        .unwrap_err();
    assert_eq!(e.kind(), ErrorKind::InvalidInput);
    assert_eq!(
        m.material(id).unwrap().color(),
        Color::new(200, 30, 30, 255)
    );
}

// a procedure kind's description

fn kinds(m: &Model) -> Vec<(String, String)> {
    m.procedure_kinds()
        .iter()
        .map(|k| (k.name.clone(), k.description.clone()))
        .collect()
}

fn kind(name: &str, description: &str) -> (String, String) {
    (name.into(), description.into())
}

#[test]
fn a_kind_the_registry_does_not_hold_is_added() {
    let mut m = Model::new();
    m.set_procedure_kind_description("copy", "copies").unwrap();
    assert_eq!(kinds(&m), [kind("copy", "copies")]);
    assert_eq!(
        kinds(&reread(&m, Release::LATEST)),
        [kind("copy", "copies")]
    );
    m.set_procedure_kind_description("copy", "repeats").unwrap();
    assert_eq!(kinds(&m), [kind("copy", "repeats")]);
    assert_eq!(
        kinds(&reread(&m, Release::LATEST)),
        [kind("copy", "repeats")]
    );
}

#[test]
fn a_procedure_keeps_the_description_of_its_kind() {
    let mut m = Model::new();
    let mut data = ProcedureData::default();
    data.name = "copy".into();
    m.set_procedure_kind_description("copy", "copies").unwrap();
    let a = m.add_definition("A", DefinitionKind::Component).unwrap();
    m.add_procedure(a, data.clone()).unwrap();
    assert_eq!(kinds(&m), [kind("copy", "copies")]);
    // A kind a procedure added takes a description afterwards.
    let b = m.add_definition("B", DefinitionKind::Component).unwrap();
    data.name = "grid".into();
    m.add_procedure(b, data).unwrap();
    assert_eq!(kinds(&m), [kind("copy", "copies"), kind("grid", "")]);
    m.set_procedure_kind_description("grid", "grids").unwrap();
    let want = [kind("copy", "copies"), kind("grid", "grids")];
    assert_eq!(kinds(&m), want);
    assert_eq!(kinds(&reread(&m, Release::LATEST)), want);
}

// a persistent id that two entities share

/// `house-plus.skp` gives one id to a face of the model's own and to an
/// edge of a definition. The scene that lists it hides the face, as the
/// file's 2026 conversion does.
#[test]
fn a_hidden_id_that_two_entities_share_names_the_models_own() {
    let file = read("2017/house-plus.skp");
    for m in [
        &file,
        &reread(&file, Release::R2017),
        &reread(&file, Release::LATEST),
        &read("2026/house-plus.skp"),
    ] {
        let listing: Vec<_> = m
            .scenes()
            .map(|s| m.scene(s).unwrap().hidden_entities())
            .collect();
        assert_eq!(listing.len(), 2);
        let faces: Vec<_> = m.faces(Entities::Root).map(EntityId::Face).collect();
        let edges: Vec<_> = m.edges(Entities::Root).map(EntityId::Edge).collect();
        for hidden in listing {
            assert_eq!(hidden.len(), 2, "{hidden:?}");
            assert_eq!(hidden.iter().filter(|e| faces.contains(e)).count(), 1);
            assert_eq!(hidden.iter().filter(|e| edges.contains(e)).count(), 1);
        }
    }
}
