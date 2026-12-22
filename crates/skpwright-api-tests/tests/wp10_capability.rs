//! `Capability` and what each release holds, checked against the writers;
//! the states the writers disagree on, which the API cannot build; and
//! `layers_visible`.

#![allow(clippy::field_reassign_with_default)]

use std::collections::HashSet;
use std::path::PathBuf;

use skpwright::{
    Anchor, Camera, Capability, Color, Crs, CurveArc, DefinitionKind, Dictionary, DimensionData,
    EdgeId, Entities, EntityId, Environment, ErrorKind, Feature, FontData, GuideData, HatchPattern,
    MatchPhoto, Model, OwnerId, PbrMaterial, PbrTexture, ProcedureData, Release, RenderHatch,
    RenderingOptions, Side, SnapData, TextData, TextDefaults, Transform, Value, Watermark,
    WriteEnv, WriteOptions,
};

/// A 1x1 PNG.
const PNG: [u8; 69] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0x21, 0x27, 0x07,
    0x00, 0x02, 0xb6, 0x01, 0x05, 0x0a, 0x5b, 0xa6, 0x06, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

fn corpus_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn read(rel: &str) -> Model {
    Model::read(corpus_root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The bytes' model and the notes, or `None` where the write is refused.
fn write(m: &Model, release: Release) -> Option<(Model, Vec<String>)> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    let written = m.to_bytes(&options).ok()?;
    let notes = written
        .notes
        .iter()
        .map(|n| n.message().to_string())
        .collect();
    let back = Model::parse(&written.bytes).unwrap_or_else(|e| panic!("{release}: {e}"));
    Some((back, notes))
}

fn t(x: f64) -> Transform {
    Transform::translation([x, 0.0, 0.0])
}

const SQUARE: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [10.0, 0.0, 0.0],
    [10.0, 10.0, 0.0],
    [0.0, 10.0, 0.0],
];

// capabilities

#[test]
fn every_capability_is_listed_once_and_described() {
    let all: HashSet<Capability> = Capability::ALL.iter().copied().collect();
    assert_eq!(all.len(), Capability::ALL.len());
    let named = [
        Capability::Attributes,
        Capability::TexturePosition,
        Capability::SelectedScene,
        Capability::InstanceNames,
        Capability::Locking,
        Capability::Styles,
        Capability::ScreenTextDefaults,
        Capability::ScenePhotos,
        Capability::DimensionFonts,
        Capability::Preview,
        Capability::Watermarks,
        Capability::DynamicAttributes,
        Capability::SceneThumbnails,
        Capability::InstanceGuids,
        Capability::PersistentIds,
        Capability::SectionPlaneNames,
        Capability::SectionFill,
        Capability::LayerLineStyles,
        Capability::LayerFolders,
        Capability::GuideBounds,
        Capability::AntiAliasedTextures,
        Capability::DefinitionBehavior,
        Capability::CameraView,
        Capability::CameraTargetDistance,
        Capability::FontHeights,
        Capability::ScenePhotoSize,
    ];
    assert!(named.iter().all(|c| all.contains(c)));
    let words: HashSet<&'static str> = Capability::ALL.iter().map(|c| c.describe()).collect();
    assert_eq!(words.len(), all.len());
    assert!(words.iter().all(|w| !w.is_empty()));
}

#[test]
fn layer_folders_are_held_by_2020_not_2021_and_again_from_2022() {
    let held = [
        Release::R2019,
        Release::R2020,
        Release::R2021,
        Release::R2022,
    ]
    .map(|r| r.holds(Capability::LayerFolders));
    assert_eq!(held, [false, true, false, true]);
}

/// One model with a face, a named entity of each kind a capability
/// needs, and nothing the capability is about.
fn plain() -> Model {
    let mut m = Model::new();
    m.add_face(Entities::Root, &SQUARE, &[]).unwrap();
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    m.add_face(Entities::Definition(part), &SQUARE, &[])
        .unwrap();
    m.add_instance(Entities::Root, part, t(20.0)).unwrap();
    m.add_layer("Walls").unwrap();
    m.add_scene("a").unwrap();
    m.add_scene("b").unwrap();
    m.add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -5.0])
        .unwrap();
    m.add_dimension(
        Entities::Root,
        Anchor::Point([0.0; 3]),
        Anchor::Point([10.0, 0.0, 0.0]),
        DimensionData::default(),
    )
    .unwrap();
    m.set_rendering(Some(RenderingOptions::sketchup_default()))
        .unwrap();
    m
}

fn face(m: &Model) -> skpwright::FaceId {
    m.faces(Entities::Root).next().unwrap()
}

fn instance(m: &Model) -> skpwright::InstanceId {
    m.instances(Entities::Root).next().unwrap()
}

fn layer(m: &Model) -> skpwright::LayerId {
    m.layers()
        .find(|&l| m.layer(l).unwrap().name() == "Walls")
        .unwrap()
}

fn scene(m: &Model, name: &str) -> skpwright::SceneId {
    m.scenes()
        .find(|&s| m.scene(s).unwrap().name() == name)
        .unwrap()
}

fn dictionary(name: &str) -> Dictionary {
    let mut d = Dictionary::new(name);
    d.entries.push(("k".into(), Value::Int(1)));
    d
}

/// A camera that looks one inch along the x axis, with no 2D view.
fn near_camera() -> Camera {
    let mut c = Camera::default();
    c.eye = [1.0, 1.0, 1.0];
    c.target = [2.0, 1.0, 1.0];
    c.up = [0.0, 0.0, 1.0];
    c.perspective = true;
    c.fov_deg = 35.0;
    c.scale_2d = 1.0;
    c
}

/// A matched photo of no size and no time.
fn photo() -> MatchPhoto {
    let mut photo = MatchPhoto::default();
    photo.path = "p.png".into();
    photo.image = PNG.to_vec();
    photo.scale = 1.0;
    photo
}

fn named_font(model_height: bool) -> FontData {
    let mut font = FontData::default();
    font.family = "Zed".into();
    font.size_pt = 12;
    if model_height {
        font.model_height = true;
        font.height = 5.0;
    }
    font
}

/// The model without the capability, and the same with it.
fn case(what: Capability) -> (Model, Model) {
    let base = match what {
        Capability::InstanceGuids => read("2017/box-component.skp"),
        _ => plain(),
    };
    let mut m = base.clone();
    match what {
        Capability::Attributes => {
            let owner = OwnerId::from(layer(&m));
            m.set_attributes(owner, vec![dictionary("mine")]).unwrap();
        }
        Capability::TexturePosition => {
            // both hold the textured face; only one positions it
            let mut base = base;
            for x in [&mut base, &mut m] {
                let brick = x
                    .add_textured_material("Brick", PNG.to_vec(), [10.0, 10.0])
                    .unwrap();
                let f = face(x);
                x.face_mut(f)
                    .unwrap()
                    .set_front_material(Some(brick))
                    .unwrap();
            }
            let mut tex = skpwright::FaceTexture::identity();
            tex.front = [2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 3.0, 4.0, 1.0];
            tex.flags = [1, 0];
            let f = face(&m);
            m.face_mut(f).unwrap().set_texture(Some(tex)).unwrap();
            return (base, m);
        }
        Capability::SelectedScene => {
            let b = scene(&m, "b");
            m.set_selected_scene(Some(b)).unwrap();
        }
        Capability::InstanceNames => {
            let i = instance(&m);
            m.instance_mut(i).unwrap().set_name("N").unwrap();
        }
        Capability::Locking => {
            let i = instance(&m);
            m.instance_mut(i).unwrap().set_locked(true).unwrap();
        }
        Capability::Styles => {
            m.add_style("Look", RenderingOptions::sketchup_default())
                .unwrap();
        }
        Capability::ScreenTextDefaults => {
            // both have text defaults; only one says how screen text looks
            let mut base = base;
            for x in [&mut base, &mut m] {
                x.set_text_defaults(Some(TextDefaults::default())).unwrap();
            }
            let mut font = FontData::default();
            font.family = "Zed".into();
            font.size_pt = 12;
            let font = m.add_font(font).unwrap();
            let mut defaults = TextDefaults::default();
            defaults.screen_font = Some(font);
            defaults.screen_text_color = Color::new(200, 30, 30, 255);
            m.set_text_defaults(Some(defaults)).unwrap();
            return (base, m);
        }
        Capability::ScenePhotos => {
            // a photo's size is another matter than the photo
            let a = scene(&m, "a");
            m.scene_mut(a)
                .unwrap()
                .set_match_photo(Some(photo()))
                .unwrap();
        }
        Capability::DimensionFonts => {
            let mut font = FontData::default();
            font.family = "Zed".into();
            font.size_pt = 12;
            let font = m.add_font(font).unwrap();
            let d = m.dimensions(Entities::Root).next().unwrap();
            m.dimension_mut(d).unwrap().set_font(Some(font)).unwrap();
        }
        Capability::Preview => {
            m.set_preview(Some(PNG.to_vec())).unwrap();
        }
        Capability::Watermarks => {
            let mut w = Watermark::default();
            w.name = "Mark".into();
            w.image_bytes = Some(PNG.to_vec());
            w.scale = 1.0;
            m.add_watermark(w).unwrap();
        }
        Capability::DynamicAttributes => {
            let part = m.definitions().next().unwrap();
            m.set_attributes(
                OwnerId::Definition(part),
                vec![dictionary("dynamic_attributes")],
            )
            .unwrap();
        }
        Capability::SceneThumbnails => {
            let a = scene(&m, "a");
            m.scene_mut(a)
                .unwrap()
                .set_thumbnail(Some(PNG.to_vec()))
                .unwrap();
        }
        // the file's own guid, and ids the API gave
        Capability::InstanceGuids | Capability::PersistentIds => {}
        Capability::SectionPlaneNames => {
            let p = m.section_planes(Entities::Root).next().unwrap();
            m.section_plane_mut(p).unwrap().set_name("Cut A").unwrap();
        }
        Capability::SectionFill => {
            let mut ro = RenderingOptions::sketchup_default();
            ro.section_fill = Some(false);
            ro.section_fill_color = Some([10, 20, 30, 255]);
            m.set_rendering(Some(ro)).unwrap();
        }
        Capability::LayerLineStyles => {
            let l = layer(&m);
            m.layer_mut(l).unwrap().set_line_style(Some(2)).unwrap();
        }
        Capability::LayerFolders => {
            let folder = m.add_layer_folder("Folder", None).unwrap();
            let l = layer(&m);
            m.layer_mut(l).unwrap().set_folder(Some(folder)).unwrap();
        }
        Capability::GuideBounds => {
            let mut base = base;
            for x in [&mut base, &mut m] {
                x.add_guide(
                    Entities::Root,
                    [0.0; 3],
                    [1.0, 0.0, 0.0],
                    GuideData::default(),
                )
                .unwrap();
            }
            let g = m.guides(Entities::Root).next().unwrap();
            m.guide_mut(g).unwrap().set_bounds([0.0, 5.0]).unwrap();
            return (base, m);
        }
        Capability::AntiAliasedTextures => {
            m.set_anti_aliased_textures(Some(false)).unwrap();
        }
        Capability::DefinitionBehavior => {
            let part = m.definitions().next().unwrap();
            let mut behavior = m.definition(part).unwrap().behavior().clone();
            behavior.always_faces_camera = true;
            behavior.shadows_face_sun = true;
            m.definition_mut(part)
                .unwrap()
                .set_behavior(behavior)
                .unwrap();
        }
        Capability::CameraView => {
            let mut base = base;
            base.set_camera(Some(near_camera())).unwrap();
            let mut camera = near_camera();
            camera.two_point_perspective = true;
            camera.scale_2d = 2.0;
            camera.offset_2d = [0.25, 0.125];
            m.set_camera(Some(camera)).unwrap();
            return (base, m);
        }
        Capability::CameraTargetDistance => {
            let mut base = base;
            base.set_camera(Some(near_camera())).unwrap();
            let mut camera = near_camera();
            camera.target = [41.0, 1.0, 1.0];
            m.set_camera(Some(camera)).unwrap();
            return (base, m);
        }
        Capability::FontHeights => {
            let mut base = base;
            base.add_font(named_font(false)).unwrap();
            m.add_font(named_font(true)).unwrap();
            return (base, m);
        }
        Capability::ScenePhotoSize => {
            let mut base = base;
            let a = scene(&base, "a");
            base.scene_mut(a)
                .unwrap()
                .set_match_photo(Some(photo()))
                .unwrap();
            let mut sized = photo();
            sized.width = 640;
            sized.height = 480;
            sized.time = 12;
            let a = scene(&m, "a");
            m.scene_mut(a)
                .unwrap()
                .set_match_photo(Some(sized))
                .unwrap();
            return (base, m);
        }
        other => panic!("no model uses {other:?}: add one here"),
    }
    (base, m)
}

/// Whether `back` holds what `m` has of the capability.
fn kept(what: Capability, m: &Model, back: &Model) -> bool {
    let all_faces = |x: &Model| -> Vec<u32> {
        let mut ids: Vec<u32> = x
            .faces(Entities::Root)
            .map(|f| x.face(f).unwrap().persistent_id())
            .collect();
        ids.sort_unstable();
        ids
    };
    match what {
        Capability::Attributes => back.layers().any(|l| {
            back.attributes(OwnerId::from(l))
                .iter()
                .any(|d| d.name == "mine")
        }),
        Capability::TexturePosition => back.faces(Entities::Root).any(|f| {
            let Some(mat) = back.face(f).unwrap().front_material() else {
                return false;
            };
            let want = m
                .uv_map(
                    face(m),
                    Side::Front,
                    m.face(face(m)).unwrap().front_material().unwrap(),
                )
                .unwrap();
            back.uv_map(f, Side::Front, mat).is_some_and(|got| {
                SQUARE.iter().all(|&p| {
                    let (a, b) = (got.apply(p), want.apply(p));
                    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
                })
            })
        }),
        Capability::SelectedScene => back
            .selected_scene()
            .is_some_and(|s| back.scene(s).unwrap().name() == "b"),
        Capability::InstanceNames => back
            .instances(Entities::Root)
            .any(|i| back.instance(i).unwrap().name() == "N"),
        Capability::Locking => back
            .instances(Entities::Root)
            .any(|i| back.instance(i).unwrap().locked()),
        Capability::Styles => back
            .styles()
            .any(|s| back.style(s).unwrap().name() == "Look"),
        Capability::ScreenTextDefaults => back.text_defaults().is_some_and(|d| {
            d.screen_text_color == Color::new(200, 30, 30, 255)
                && d.screen_font
                    .is_some_and(|f| back.font(f).unwrap().family() == "Zed")
        }),
        Capability::ScenePhotos => back
            .scenes()
            .any(|s| back.scene(s).unwrap().match_photo().is_some()),
        Capability::DimensionFonts => back.dimensions(Entities::Root).any(|d| {
            back.dimension(d)
                .unwrap()
                .font()
                .is_some_and(|f| back.font(f).unwrap().family() == "Zed")
        }),
        Capability::Preview => back.preview() == Some(&PNG[..]),
        Capability::Watermarks => {
            back.watermarks()
                .any(|w| back.watermark(w).unwrap().name() == "Mark")
                || back.styles().any(|s| {
                    back.style(s)
                        .unwrap()
                        .watermarks()
                        .iter()
                        .any(|w| w.name == "Mark")
                })
        }
        Capability::DynamicAttributes => back.definitions().any(|d| {
            back.attributes(OwnerId::Definition(d))
                .iter()
                .any(|x| x.name == "dynamic_attributes")
        }),
        Capability::SceneThumbnails => back
            .scenes()
            .any(|s| back.scene(s).unwrap().thumbnail() == Some(&PNG[..])),
        Capability::InstanceGuids => {
            let guids = |x: &Model| -> HashSet<String> {
                x.walk(1000)
                    .map(|v| x.instance(v.instance()).unwrap().guid().to_string())
                    .collect()
            };
            let want = guids(m);
            assert!(want.iter().all(|g| !g.is_empty()));
            guids(back) == want
        }
        Capability::PersistentIds => all_faces(back) == all_faces(m),
        Capability::SectionPlaneNames => back
            .section_planes(Entities::Root)
            .any(|p| back.section_plane(p).unwrap().name() == "Cut A"),
        Capability::SectionFill => back.rendering().is_some_and(|r| {
            r.section_fill == Some(false) && r.section_fill_color == Some([10, 20, 30, 255])
        }),
        Capability::LayerLineStyles => back
            .layers()
            .any(|l| back.layer(l).unwrap().line_style() == Some(2)),
        Capability::LayerFolders => back
            .layer_folders()
            .any(|f| back.layer_folder(f).unwrap().name() == "Folder"),
        Capability::GuideBounds => back.guides(Entities::Root).any(|g| {
            let [a, b] = back.guide(g).unwrap().bounds();
            a.abs() < 1e-9 && (b - 5.0).abs() < 1e-9
        }),
        Capability::AntiAliasedTextures => back.anti_aliased_textures() == Some(false),
        Capability::DefinitionBehavior => back.definitions().any(|d| {
            let b = back.definition(d).unwrap().behavior();
            b.always_faces_camera && b.shadows_face_sun
        }),
        Capability::CameraView => back.camera().is_some_and(|c| {
            c.two_point_perspective
                && (c.scale_2d - 2.0).abs() < 1e-9
                && (c.offset_2d[0] - 0.25).abs() < 1e-9
                && (c.offset_2d[1] - 0.125).abs() < 1e-9
        }),
        Capability::CameraTargetDistance => back.camera().is_some_and(|c| {
            let d = (0..3)
                .map(|k| (c.target[k] - c.eye[k]).powi(2))
                .sum::<f64>()
                .sqrt();
            (d - 40.0).abs() < 1e-6
        }),
        Capability::FontHeights => back.fonts().any(|f| {
            let f = back.font(f).unwrap();
            f.family() == "Zed" && f.model_height() && (f.height() - 5.0).abs() < 1e-9
        }),
        Capability::ScenePhotoSize => back.scenes().any(|s| {
            back.scene(s)
                .unwrap()
                .match_photo()
                .is_some_and(|p| (p.width, p.height, p.time) == (640, 480, 12))
        }),
        other => panic!("no check for {other:?}: add one here"),
    }
}

#[test]
fn a_release_holds_a_capability_exactly_when_the_writers_keep_it() {
    let mut wrong = Vec::new();
    for &what in Capability::ALL {
        let (base, with) = case(what);
        for release in Release::ALL {
            let keeps = match (write(&base, release), write(&with, release)) {
                (Some((_, plain_notes)), Some((back, notes))) => {
                    // a note the model without it does not get is about it
                    let silent = notes.iter().all(|n| plain_notes.contains(n));
                    silent && kept(what, &with, &back)
                }
                _ => false,
            };
            if release.holds(what) != keeps {
                wrong.push(format!("{what:?} at {release}: the writers say {keeps}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// features

const FEATURES: [Feature; 20] = [
    Feature::HatchPatterns,
    Feature::MaterialHatch,
    Feature::InstanceHatch,
    Feature::SectionHatch,
    Feature::RenderHatch,
    Feature::LayerFolders,
    Feature::CurrentStyle,
    Feature::ModifiedStyle,
    Feature::LayerLineStyles,
    Feature::LayerPageBehavior,
    Feature::Crs,
    Feature::PbrMaterials,
    Feature::OcclusionMaps,
    Feature::Environments,
    Feature::PageEnvironments,
    Feature::PageExtras,
    Feature::Snaps,
    Feature::Procedures,
    Feature::ProcedureKinds,
    Feature::DefaultSectionFillStyle,
];

/// A model that uses the feature, built through the API, or `None` where
/// no call makes it and a file must supply it.
fn built(what: Feature) -> Option<Model> {
    let mut m = plain();
    let hatch = |m: &mut Model| {
        let mut h = HatchPattern::default();
        h.name = "Cross".into();
        m.add_hatch_pattern(h).unwrap()
    };
    match what {
        Feature::HatchPatterns => {
            hatch(&mut m);
        }
        Feature::MaterialHatch => {
            let h = hatch(&mut m);
            let mat = m.add_material("x", Color::new(1, 2, 3, 255)).unwrap();
            let f = face(&m);
            m.face_mut(f)
                .unwrap()
                .set_front_material(Some(mat))
                .unwrap();
            m.material_mut(mat).unwrap().set_hatch(Some(h)).unwrap();
        }
        Feature::InstanceHatch => {
            let h = hatch(&mut m);
            let i = instance(&m);
            m.instance_mut(i).unwrap().set_hatch(Some(h)).unwrap();
        }
        Feature::SectionHatch => {
            let h = hatch(&mut m);
            let p = m.section_planes(Entities::Root).next().unwrap();
            m.section_plane_mut(p).unwrap().set_hatch(Some(h)).unwrap();
        }
        Feature::RenderHatch => {
            let mut h = RenderHatch::default();
            h.x_scale = 2.0;
            h.pat_name = "p".into();
            m.set_render_hatch(Some(h)).unwrap();
        }
        Feature::LayerFolders => {
            m.add_layer_folder("Folder", None).unwrap();
        }
        Feature::LayerLineStyles => {
            let l = layer(&m);
            m.layer_mut(l).unwrap().set_line_style(Some(2)).unwrap();
        }
        Feature::LayerPageBehavior => {
            let l = layer(&m);
            m.layer_mut(l).unwrap().set_page_behavior(1).unwrap();
        }
        Feature::Crs => {
            let mut crs = Crs::default();
            crs.name = "crs".into();
            crs.scale = 1.0;
            crs.x_axis = [1.0, 0.0];
            m.set_coordinate_reference(Some(crs)).unwrap();
        }
        Feature::PbrMaterials | Feature::OcclusionMaps => {
            let mat = m
                .add_textured_material("x", PNG.to_vec(), [1.0, 1.0])
                .unwrap();
            let mut pbr = PbrMaterial::default();
            pbr.enable_roughness = true;
            pbr.roughness_factor = 0.5;
            if what == Feature::OcclusionMaps {
                let mut map = PbrTexture::default();
                map.file_name = "ao.png".into();
                map.path = "ao.png".into();
                map.png = PNG.to_vec();
                pbr.enable_occlusion = true;
                pbr.occlusion = Some(map);
            }
            let f = face(&m);
            m.face_mut(f)
                .unwrap()
                .set_front_material(Some(mat))
                .unwrap();
            m.material_mut(mat).unwrap().set_pbr(Some(pbr)).unwrap();
        }
        Feature::Environments => {
            let mut e = Environment::default();
            e.name = "Dawn".into();
            m.add_environment(e).unwrap();
        }
        Feature::PageEnvironments => {
            let mut e = Environment::default();
            e.name = "Dawn".into();
            let e = m.add_environment(e).unwrap();
            let a = scene(&m, "a");
            m.scene_mut(a).unwrap().set_environment(Some(e)).unwrap();
        }
        Feature::PageExtras => {
            let a = scene(&m, "a");
            m.scene_mut(a)
                .unwrap()
                .set_display_name(Some("Shown"))
                .unwrap();
        }
        Feature::Snaps => {
            m.add_snap(None, SnapData::default()).unwrap();
        }
        Feature::Procedures | Feature::ProcedureKinds => {
            let part = m.definitions().next().unwrap();
            let mut data = ProcedureData::default();
            data.name = "proc".into();
            m.add_procedure(part, data).unwrap();
        }
        Feature::DefaultSectionFillStyle => {
            let mut ro = RenderingOptions::sketchup_default();
            ro.default_section_fill_style = Some(true);
            m.set_rendering(Some(ro)).unwrap();
        }
        _ => return None,
    }
    Some(m)
}

fn from_corpus(what: Feature) -> Model {
    for dir in ["2027", "2025", "2024", "2023", "2022", "2021"] {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(corpus_root().join(dir))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "skp"))
            .collect();
        paths.sort();
        for path in paths {
            if let Ok(m) = Model::read(path) {
                if m.features_used().contains(&what) {
                    return m;
                }
            }
        }
    }
    panic!("no committed file uses {what:?}");
}

#[test]
fn a_release_holds_a_feature_exactly_when_the_writers_keep_it() {
    let mut wrong = Vec::new();
    for what in FEATURES {
        let (base, with) = match built(what) {
            Some(m) => (Some(plain()), m),
            None => (None, from_corpus(what)),
        };
        assert!(with.features_used().contains(&what), "{what:?}");
        for release in Release::ALL {
            let plain_notes = base
                .as_ref()
                .map(|b| write(b, release).map(|(_, n)| n).unwrap_or_default());
            let keeps = write(&with, release).is_some_and(|(back, notes)| {
                let silent = plain_notes
                    .as_ref()
                    .is_none_or(|p| notes.iter().all(|n| p.contains(n)));
                silent && back.features_used().contains(&what)
            });
            if release.holds_feature(what) != keeps {
                wrong.push(format!("{what:?} at {release}: the writers say {keeps}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_pbr_texture_whose_path_leaves_its_folder_is_refused() {
    let mut m = Model::new();
    let mat = m
        .add_textured_material("x", PNG.to_vec(), [1.0, 1.0])
        .unwrap();
    let mut pbr = PbrMaterial::default();
    pbr.enable_roughness = true;
    pbr.roughness_factor = 0.5;
    m.material_mut(mat)
        .unwrap()
        .set_pbr(Some(pbr.clone()))
        .unwrap();
    let held = m.material(mat).unwrap().pbr().cloned();
    for path in ["", "../x.png", "/x.png"] {
        let mut map = PbrTexture::default();
        map.file_name = "x.png".into();
        map.path = path.into();
        map.png = PNG.to_vec();
        let mut bad = pbr.clone();
        bad.enable_occlusion = true;
        bad.occlusion = Some(map);
        let err = m.material_mut(mat).unwrap().set_pbr(Some(bad)).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{path:?}");
        assert_eq!(m.material(mat).unwrap().pbr().cloned(), held, "{path:?}");
    }
}

/// Screen text itself is in every release; its defaults are not.
#[test]
fn a_screen_text_reads_back_at_every_release() {
    let mut m = Model::new();
    let mut data = TextData::default();
    data.screen_position = [0.25, 0.5];
    m.add_text(Entities::Root, "screen", Anchor::None, data)
        .unwrap();
    for release in Release::ALL {
        let (back, _) = write(&m, release).unwrap_or_else(|| panic!("{release}"));
        assert!(
            back.texts(Entities::Root)
                .any(|x| back.text(x).unwrap().content() == "screen"),
            "{release}"
        );
    }
}

// one model means one thing in both containers

/// What a model holds, as the accessors give it, without ids, guids or
/// anything a writer fills in.
fn content(m: &Model) -> Vec<String> {
    let mut out = Vec::new();
    let name_of_layer = |l| m.layer(l).unwrap().name().to_string();
    let name_of_material =
        |x: Option<skpwright::MaterialId>| x.map(|x| m.material(x).unwrap().name().to_string());
    let containers: Vec<(String, Entities)> = std::iter::once((String::new(), Entities::Root))
        .chain(m.definitions().map(|d| {
            (
                m.definition(d).unwrap().name().to_string(),
                Entities::Definition(d),
            )
        }))
        .collect();
    for (name, c) in containers {
        out.push(format!(
            "container {name}: {} vertices, {} edges, {} faces",
            m.vertices(c).count(),
            m.edges(c).count(),
            m.faces(c).count()
        ));
        for f in m.faces(c) {
            let r = m.face(f).unwrap();
            let ring = |l: skpwright::Loop| {
                let mut p: Vec<[u64; 3]> = l.points().map(|p| p.map(f64::to_bits)).collect();
                p.sort_unstable();
                p
            };
            out.push(format!(
                "face {name} {:?} {:?} {:?} {:?} {:?}",
                r.normal(),
                ring(r.outer()),
                r.holes().map(ring).collect::<Vec<_>>(),
                name_of_material(r.front_material()),
                name_of_layer(r.layer()),
            ));
        }
        for i in m.instances(c) {
            let r = m.instance(i).unwrap();
            out.push(format!(
                "instance {name} {:?} of {:?} on {} at {:?}",
                r.name(),
                r.definition().map(|d| m.definition(d).unwrap().name()),
                name_of_layer(r.layer()),
                r.transform().0,
            ));
        }
    }
    for x in m.materials() {
        let r = m.material(x).unwrap();
        out.push(format!(
            "material {} {:?}",
            r.name(),
            r.texture().map(|t| (t.size(), t.image().len()))
        ));
    }
    out.extend(m.layers().map(|l| format!("layer {}", name_of_layer(l))));
    for s in m.scenes() {
        let r = m.scene(s).unwrap();
        out.push(format!(
            "scene {} bits {} camera {} style {:?} hidden {:?}",
            r.name(),
            r.saved().0 & 0x7f,
            r.camera().is_some(),
            r.style().map(|y| m.style(y).unwrap().name()),
            r.hidden_layers()
                .into_iter()
                .map(name_of_layer)
                .collect::<Vec<_>>(),
        ));
    }
    out.sort();
    out
}

#[test]
fn a_model_built_through_every_guard_reads_the_same_from_both_containers() {
    let mut m = Model::new();
    // a hole given clockwise, then the face turned over and renormalized
    let f = m
        .add_face(
            Entities::Root,
            &SQUARE,
            &[&[
                [2.0, 2.0, 0.0],
                [2.0, 4.0, 0.0],
                [4.0, 4.0, 0.0],
                [4.0, 2.0, 0.0],
            ]],
        )
        .unwrap();
    m.face_mut(f).unwrap().reverse().unwrap();
    m.recompute_normal(f).unwrap();
    // a textured material has its size and image
    let brick = m
        .add_textured_material("Brick", PNG.to_vec(), [10.0, 10.0])
        .unwrap();
    m.face_mut(f)
        .unwrap()
        .set_front_material(Some(brick))
        .unwrap();
    // removal leaves no bare vertex
    let spur: EdgeId = m
        .add_edge(Entities::Root, [0.0; 3], [-5.0, 0.0, 0.0])
        .unwrap();
    m.remove_edge(spur).unwrap();
    // a definition with nothing in it has its run; names on two placements
    let empty = m
        .add_definition("Empty", DefinitionKind::Component)
        .unwrap();
    for (x, name) in [(1.0, "one"), (2.0, "two")] {
        let i = m.add_instance(Entities::Root, empty, t(x)).unwrap();
        m.instance_mut(i).unwrap().set_name(name).unwrap();
    }
    // scene bits with their parts, and a style name that follows a rename
    let walls = m.add_layer("Walls").unwrap();
    let style = m
        .add_style("Look", RenderingOptions::sketchup_default())
        .unwrap();
    let scene = m.add_scene("s").unwrap();
    m.scene_mut(scene).unwrap().set_style(Some(style)).unwrap();
    m.scene_mut(scene)
        .unwrap()
        .set_hidden_layers(Some(&[walls]))
        .unwrap();
    m.style_mut(style).unwrap().set_name("Renamed").unwrap();

    let want = content(&m);
    let stream = write(&m, Release::R2017).unwrap().0;
    let archive = write(&m, Release::LATEST).unwrap().0;
    assert_eq!(content(&stream), want);
    assert_eq!(content(&archive), want);
}

// layers_visible

#[test]
fn layers_visible_follows_the_entity_and_every_instance_on_the_path() {
    let mut m = Model::new();
    let on = m.add_layer("on").unwrap();
    let off = m.add_layer("off").unwrap();
    m.layer_mut(off).unwrap().set_visible(false).unwrap();
    let inner = m.add_definition("i", DefinitionKind::Component).unwrap();
    let outer = m.add_definition("o", DefinitionKind::Component).unwrap();
    let f = m
        .add_face(Entities::Definition(inner), &SQUARE, &[])
        .unwrap();
    let a = m
        .add_instance(Entities::Definition(outer), inner, t(0.0))
        .unwrap();
    let b = m.add_instance(Entities::Root, outer, t(0.0)).unwrap();
    let face = EntityId::Face(f);
    let visible = |m: &Model| m.layers_visible(face, &[b, a]).unwrap();
    assert!(visible(&m));

    m.face_mut(f).unwrap().set_layer(off).unwrap();
    assert!(!visible(&m));
    m.face_mut(f).unwrap().set_layer(on).unwrap();
    for i in [a, b] {
        m.instance_mut(i).unwrap().set_layer(off).unwrap();
        assert!(!visible(&m));
        m.instance_mut(i).unwrap().set_layer(on).unwrap();
    }
    assert!(visible(&m));
    assert!(m.layers_visible(EntityId::Instance(b), &[]).unwrap());

    // the active layer counts as visible
    m.instance_mut(b).unwrap().set_layer(off).unwrap();
    m.set_active_layer(off).unwrap();
    assert!(visible(&m));
    m.set_active_layer(on).unwrap();
    assert!(!visible(&m));
    m.instance_mut(b).unwrap().set_layer(on).unwrap();

    // a hidden folder does not hide its layers
    let folder = m.add_layer_folder("F", None).unwrap();
    m.layer_mut(on).unwrap().set_folder(Some(folder)).unwrap();
    m.layer_folder_mut(folder)
        .unwrap()
        .set_hidden(true)
        .unwrap();
    assert!(visible(&m));

    for path in [&[][..], &[b][..], &[a][..], &[a, b][..]] {
        let err = m.layers_visible(face, path).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NoSuchEntity, "{path:?}");
    }
}

/// The curve entity has no layer of its own to consult; the call still
/// answers for one.
#[test]
fn layers_visible_answers_for_every_kind_of_entity() {
    let mut m = Model::new();
    let e = m
        .add_edge(Entities::Root, [10.0, 0.0, 0.0], [0.0, 10.0, 0.0])
        .unwrap();
    let mut arc = CurveArc::default();
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [10.0, 0.0, 0.0];
    arc.y_axis = [0.0, 10.0, 0.0];
    arc.radius = 10.0;
    arc.end_rad = std::f64::consts::FRAC_PI_2;
    let c = m.add_curve(Entities::Root, &[e], Some(arc)).unwrap();
    let p = m.add_guide_point(Entities::Root, [0.0; 3]).unwrap();
    for entity in [
        EntityId::Edge(e),
        EntityId::Curve(c),
        EntityId::GuidePoint(p),
    ] {
        assert!(m.layers_visible(entity, &[]).unwrap(), "{entity:?}");
    }
}
