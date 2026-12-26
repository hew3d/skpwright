//! D11 over the 21 releases, D9's table and `layers_visible`. Final
//! place: `tests/wp10_capabilities.rs`.

#![allow(clippy::field_reassign_with_default)]

mod common;

use skpwright::unstable::raw::{
    Arc, Definition, Dimension, GeometryRun, Guide, LayerFolder, Material, Mesh, MeshEdge,
    MeshFace, PageEnvironment, PageExtras, PlacedInstance, RadialDimension, RawModel, Scene,
    SectionPlane, Snap, Style,
};
use skpwright::{
    Capability, DefinitionKind, Dictionary, Entities, ErrorKind, FaceTexture, Feature, Model,
    Owner, Release, RenderingOptions, Transform, Value, WriteEnv, WriteOptions,
};

fn png() -> Vec<u8> {
    let file = common::model("2017/png-texture.skp");
    file.materials
        .iter()
        .find_map(|m| match m {
            Material::Textured { image_bytes, .. } => image_bytes.clone(),
            _ => None,
        })
        .unwrap()
}

fn textured(name: &str) -> Material {
    Material::Textured {
        name: name.into(),
        texture: Some("t.png".into()),
        applied_size_in: Some((10.0, 10.0)),
        jpeg_quality: None,
        image_bytes: Some(png()),
        avg_rgba: Some([128, 128, 128, 255]),
        colorized: false,
        texture_avg_rgba: None,
        colorize_type: 0,
        opacity: 1.0,
    }
}

/// A triangle, a definition placed once and a textured material: content
/// every release holds.
fn base() -> RawModel {
    let mesh = Mesh {
        vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        edges: [(0, 1), (1, 2), (2, 0)]
            .iter()
            .map(|&(v0, v1)| MeshEdge {
                v0,
                v1,
                ..Default::default()
            })
            .collect(),
        faces: vec![MeshFace {
            outer: vec![0, 1, 2],
            front_material: Some(1),
            ..Default::default()
        }],
        ..Default::default()
    };
    RawModel {
        materials: vec![textured("Brick")],
        material_links: vec![(1, 0)],
        layers: vec![skpwright::unstable::raw::Layer {
            name: "Layer0".into(),
            visible: true,
            rgba: [255, 84, 84, 255],
        }],
        layer_links: vec![(0, 0)],
        definitions: vec![Definition {
            name: "Part".into(),
            map_index: Some(1),
            ..Default::default()
        }],
        definition_links: vec![(1, 0)],
        geometry: vec![
            GeometryRun {
                def_index: Some(1),
                mesh: mesh.clone(),
                ..Default::default()
            },
            GeometryRun {
                mesh,
                placed: vec![PlacedInstance {
                    pid: 50,
                    defref: 1,
                    transform: Transform::IDENTITY.0,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn root(m: &mut RawModel) -> &mut GeometryRun {
    &mut m.geometry[1]
}

fn back_root(m: &RawModel) -> Option<&GeometryRun> {
    m.geometry.iter().find(|r| r.def_index.is_none())
}

fn dictionary(owner: Owner, name: &str) -> skpwright::unstable::raw::Attributes {
    skpwright::unstable::raw::Attributes {
        owner,
        dictionaries: vec![Dictionary {
            name: name.into(),
            entries: vec![("k".into(), Value::Int(7))],
            ..Default::default()
        }],
    }
}

fn has_dictionary(m: &RawModel, name: &str) -> bool {
    m.dictionaries
        .iter()
        .flat_map(|a| &a.dictionaries)
        .any(|d| d.name == name)
}

fn scene(name: &str) -> Scene {
    Scene {
        name: name.into(),
        camera: Some(skpwright::unstable::raw::Camera {
            eye_m: [1.0; 3],
            target_m: [0.0; 3],
            up: [0.0, 0.0, 1.0],
            perspective: true,
            fov_deg: 35.0,
            parallel_height_m: 1.0,
            two_point_perspective: false,
            description: String::new(),
            undecoded: [1.0, 1000.0],
            aspect_ratio: 0.0,
            scale_2d: 1.0,
            offset_2d: [0.0; 2],
            image_width: 0.0,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn row_of_placement(m: &mut RawModel) {
    let p = m.geometry[1].placed[0].clone();
    m.instances = vec![skpwright::unstable::raw::Instance {
        pid: p.pid,
        definition: Some("Part".into()),
        defref: p.defref,
        offset: 0,
        translation_m: [0.0; 3],
        transform: p.transform,
        material: Some(0),
        name: Some("probe".into()),
        is_group: Some(false),
        hidden: Some(false),
        layer: Some(0),
        slot: None,
        guid: p.guid.clone(),
        casts_shadows: Some(true),
        receives_shadows: Some(true),
        locked: Some(false),
    }];
}

type Case = (fn(&mut RawModel), fn(&RawModel) -> bool);

const METERS_PER_INCH: f64 = 0.0254;

/// A camera with its eye at (1, 1, 1) inches, looking at `target` inches.
fn camera(target: [f64; 3], up: [f64; 3]) -> skpwright::unstable::raw::Camera {
    skpwright::unstable::raw::Camera {
        eye_m: [METERS_PER_INCH; 3],
        target_m: target.map(|v| v * METERS_PER_INCH),
        up,
        ..Default::default()
    }
}

/// For each capability: content that uses it, and whether a file read
/// back holds that content.
fn case(what: Capability) -> Case {
    use Capability as C;
    match what {
        C::Attributes => (
            |m| m.dictionaries = vec![dictionary(Owner::Definition(0), "probe")],
            |m| has_dictionary(m, "probe"),
        ),
        C::DynamicAttributes => (
            |m| m.dictionaries = vec![dictionary(Owner::Definition(0), "dynamic_attributes")],
            |m| has_dictionary(m, "dynamic_attributes"),
        ),
        C::TexturePosition => (
            |m| {
                let mut t = FaceTexture::identity();
                t.front[6] = 3.0;
                m.geometry[1].mesh.faces[0].texture = Some(Box::new(t));
            },
            |m| {
                back_root(m).is_some_and(|r| {
                    r.mesh.faces.iter().any(|f| {
                        f.texture
                            .as_ref()
                            .is_some_and(|t| (t.front[6] - 3.0).abs() < 1e-6)
                    })
                })
            },
        ),
        C::SelectedScene => (
            |m| {
                m.scenes = vec![scene("a"), scene("b")];
                m.selected_scene = Some(0);
            },
            |m| m.selected_scene == Some(0),
        ),
        C::InstanceNames => (row_of_placement, |m| {
            m.instances
                .iter()
                .any(|i| i.name.as_deref() == Some("probe"))
        }),
        C::Locking => (
            |m| root(m).placed[0].locked = true,
            |m| back_root(m).is_some_and(|r| r.placed.iter().any(|p| p.locked)),
        ),
        C::Styles => (
            |m| {
                m.styles = vec![Style {
                    name: "probe".into(),
                    description: String::new(),
                    guid: String::new(),
                    settings: RenderingOptions::default(),
                    watermarks: Vec::new(),
                    strokes: None,
                    items: Vec::new(),
                }];
                m.active_style = Some(0);
            },
            |m| m.styles.iter().any(|s| s.name == "probe"),
        ),
        // The screen-text settings (§10.11); a screen text itself is
        // held by every release.
        C::ScreenTextDefaults => (
            |m| {
                m.text_defaults = Some(skpwright::unstable::raw::TextDefaults {
                    font: None,
                    screen_font: None,
                    arrow: 0,
                    leader_text_color: [0, 0, 0, 255],
                    screen_text_color: [10, 20, 30, 255],
                    leader: 2,
                })
            },
            |m| {
                m.text_defaults
                    .as_ref()
                    .is_some_and(|t| t.screen_text_color == [10, 20, 30, 255])
            },
        ),
        C::ScenePhotos => (
            |m| {
                let mut s = scene("a");
                s.match_photo = Some(skpwright::MatchPhoto {
                    path: "p.png".into(),
                    image: png(),
                    width: 0,
                    height: 0,
                    time: 0,
                    scale: 1.0,
                    points: vec![[0.5, 0.5, 0.0]; 8],
                });
                m.scenes = vec![s];
            },
            |m| m.scenes.iter().any(|s| s.match_photo.is_some()),
        ),
        C::DimensionFonts => (
            |m| {
                m.fonts = vec![skpwright::unstable::raw::Font {
                    family: "Courier".into(),
                    bold: false,
                    italic: false,
                    size_pt: 10,
                    model_height: false,
                    height_m: 0.254,
                    ..Default::default()
                }];
                m.dimensions = vec![linear_dimension(Some(0))];
            },
            |m| {
                m.dimensions
                    .iter()
                    .any(|d| d.font.is_some_and(|f| m.fonts[f].family == "Courier"))
            },
        ),
        // The model's preview image, stored beside its properties
        // dictionary (§10.5).
        C::Preview => (|m| m.preview = Some(png()), |m| m.preview == Some(png())),
        C::Watermarks => (
            |m| {
                m.watermarks = vec![skpwright::Watermark {
                    name: "probe".into(),
                    image_bytes: Some(png()),
                    blend: 1.0,
                    scale: 1.0,
                    ..Default::default()
                }]
            },
            |m| m.watermarks.iter().any(|w| w.name == "probe"),
        ),
        C::SceneThumbnails => (
            |m| {
                let mut s = scene("a");
                s.thumbnail = Some(png());
                m.scenes = vec![s];
            },
            |m| m.scenes.iter().any(|s| s.thumbnail.is_some()),
        ),
        C::InstanceGuids => (
            |m| root(m).placed[0].guid = "0123456789abcdef0123456789abcdef".into(),
            |m| {
                back_root(m).is_some_and(|r| {
                    r.placed
                        .iter()
                        .any(|p| p.guid == "0123456789abcdef0123456789abcdef")
                })
            },
        ),
        C::PersistentIds => (
            |m| root(m).mesh.faces[0].pid = 4242,
            |m| back_root(m).is_some_and(|r| r.mesh.faces.iter().any(|f| f.pid == 4242)),
        ),
        C::SectionPlaneNames => (
            |m| root(m).sections = vec![section("Cut")],
            |m| back_root(m).is_some_and(|r| r.sections.iter().any(|s| s.name == "Cut")),
        ),
        C::SectionFill => (
            |m| {
                let mut ro = RenderingOptions::default();
                ro.section_fill = Some(true);
                ro.section_fill_color = Some([10, 20, 30, 255]);
                m.rendering = Some(ro);
            },
            |m| {
                m.rendering
                    .as_ref()
                    .is_some_and(|r| r.section_fill_color == Some([10, 20, 30, 255]))
            },
        ),
        C::LayerLineStyles => (
            |m| m.features.layer_line_styles = vec![(0, 2)],
            |m| m.features.layer_line_styles.iter().any(|s| s.1 == 2),
        ),
        C::LayerFolders => (
            |m| {
                m.features.layer_folders = vec![LayerFolder {
                    name: "probe".into(),
                    ..Default::default()
                }]
            },
            |m| m.features.layer_folders.iter().any(|f| f.name == "probe"),
        ),
        C::GuideBounds => (
            |m| {
                m.guides = vec![Guide {
                    pid: 63,
                    bounds: [0.0, 5.0],
                    ..Default::default()
                }]
            },
            |m| {
                m.guides
                    .iter()
                    .any(|g| (g.bounds[0]).abs() < 1e-6 && (g.bounds[1] - 5.0).abs() < 1e-6)
            },
        ),
        C::AntiAliasedTextures => (
            |m| m.anti_aliased_textures = Some(false),
            |m| m.anti_aliased_textures == Some(false),
        ),
        C::DefinitionBehavior => (
            |m| {
                m.definitions[0].behavior.always_faces_camera = true;
                m.definitions[0].behavior.shadows_face_sun = true;
            },
            |m| {
                m.definitions.iter().any(|d| {
                    d.name == "Part"
                        && d.behavior.always_faces_camera
                        && d.behavior.shadows_face_sun
                })
            },
        ),
        // The target stays one inch from the eye, so only the view's own
        // settings are asked for.
        C::CameraView => (
            |m| {
                let mut c = camera([1.0, 1.0, 0.0], [0.0, 1.0, 0.0]);
                c.two_point_perspective = true;
                c.scale_2d = 2.0;
                c.offset_2d = [0.25, -0.125];
                m.camera = Some(c);
            },
            |m| {
                m.camera.as_ref().is_some_and(|c| {
                    c.two_point_perspective
                        && (c.scale_2d - 2.0).abs() < 1e-6
                        && (c.offset_2d[0] - 0.25).abs() < 1e-6
                        && (c.offset_2d[1] + 0.125).abs() < 1e-6
                })
            },
        ),
        C::CameraTargetDistance => (
            |m| m.camera = Some(camera([41.0, 1.0, 1.0], [0.0, 0.0, 1.0])),
            |m| {
                m.camera.as_ref().is_some_and(|c| {
                    let d: f64 = (0..3).map(|k| (c.target_m[k] - c.eye_m[k]).powi(2)).sum();
                    (d.sqrt() - 40.0 * METERS_PER_INCH).abs() < 1e-6
                })
            },
        ),
        C::FontHeights => (
            |m| {
                m.fonts = vec![skpwright::unstable::raw::Font {
                    family: "Courier".into(),
                    size_pt: 10,
                    model_height: true,
                    height_m: 5.0 * METERS_PER_INCH,
                    ..Default::default()
                }]
            },
            |m| {
                m.fonts.iter().any(|f| {
                    f.family == "Courier"
                        && f.model_height
                        && (f.height_m - 5.0 * METERS_PER_INCH).abs() < 1e-6
                })
            },
        ),
        C::ScenePhotoSize => (
            |m| {
                let mut s = scene("a");
                s.match_photo = Some(skpwright::MatchPhoto {
                    path: "p.png".into(),
                    image: png(),
                    width: 640,
                    height: 480,
                    time: 12,
                    scale: 1.0,
                    points: vec![[0.5, 0.5, 0.0]; 8],
                });
                m.scenes = vec![s];
            },
            |m| {
                m.scenes.iter().any(|s| {
                    s.match_photo
                        .as_ref()
                        .is_some_and(|p| p.width == 640 && p.height == 480 && p.time == 12)
                })
            },
        ),
        other => panic!("no content for the capability {other:?}: add one"),
    }
}

fn section(name: &str) -> SectionPlane {
    SectionPlane {
        pid: 60,
        plane: [0.0, 0.0, 1.0, 0.0],
        name: name.into(),
        ..Default::default()
    }
}

fn linear_dimension(font: Option<usize>) -> Dimension {
    let point = |x: f64| skpwright::unstable::raw::Anchor {
        kind: 1,
        point_m: [x, 0.0, 0.0],
        ..Default::default()
    };
    Dimension {
        pid: 61,
        def_index: None,
        text_override: String::new(),
        start: point(0.0),
        end: point(1.0),
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        offset_m: 0.1,
        text_position: 0,
        aligned: false,
        font,
        arrow: 1,
        layer: 0,
        material: None,
        hidden: false,
        casts_shadows: true,
        receives_shadows: true,
        variant: 1,
        undecoded: 0.0,
        ..Default::default()
    }
}

fn arc() -> Arc {
    Arc {
        center_m: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        x_axis_m: [1.0, 0.0, 0.0],
        y_axis_m: [0.0, 1.0, 0.0],
        radius_m: 1.0,
        start_rad: 0.0,
        end_rad: 1.0,
        ..Default::default()
    }
}

/// For each post-2017 feature, content that uses it.
#[allow(unreachable_patterns)]
fn use_feature(what: Feature, m: &mut RawModel) {
    use Feature as F;
    let pattern = || skpwright::HatchPattern {
        name: "probe".into(),
        ..Default::default()
    };
    let current = || skpwright::CurrentStyle {
        name: "probe_1".into(),
        ..Default::default()
    };
    let environment = || skpwright::Environment {
        name: "probe".into(),
        ..Default::default()
    };
    match what {
        F::HatchPatterns => m.features.hatch_patterns = vec![pattern()],
        F::MaterialHatch => {
            m.features.hatch_patterns = vec![pattern()];
            m.features.material_hatch = vec![(0, 0)];
        }
        F::InstanceHatch => {
            row_of_placement(m);
            m.features.hatch_patterns = vec![pattern()];
            m.features.instance_hatch = vec![(0, 0)];
        }
        F::SectionHatch => {
            m.features.hatch_patterns = vec![pattern()];
            let mut s = section("s");
            s.hatch = Some(0);
            root(m).sections = vec![s];
        }
        F::RenderHatch => {
            let mut hatch = skpwright::RenderHatch::default();
            hatch.x_scale = 2.0;
            m.features.render_hatch = Some(hatch);
        }
        F::LayerFolders => {
            m.features.layer_folders = vec![LayerFolder {
                name: "probe".into(),
                ..Default::default()
            }]
        }
        F::CurrentStyle => m.features.current_style = Some(current()),
        F::ModifiedStyle => m.style_modified = true,
        F::LayerLineStyles => m.features.layer_line_styles = vec![(0, 2)],
        F::LayerPageBehavior => m.features.layer_page_behavior = vec![(0, 1)],
        F::Crs => {
            m.features.crs = Some(skpwright::Crs {
                eastings: 1.0,
                ..Default::default()
            })
        }
        F::PbrMaterials => {
            let mut p = skpwright::PbrMaterial::default();
            p.metallic_factor = 0.5;
            m.features.material_pbr = vec![(0, p)];
        }
        F::OcclusionMaps => {
            let mut p = skpwright::PbrMaterial::default();
            p.occlusion = Some(skpwright::PbrTexture {
                id: 1,
                path: "./ao.png".into(),
                file_name: "ao.png".into(),
                png: png(),
                ..Default::default()
            });
            m.features.material_pbr = vec![(0, p)];
        }
        F::Environments => {
            m.features.environments = vec![environment()];
            m.features.current_environment = Some(0);
        }
        F::PageEnvironments => {
            m.scenes = vec![scene("a")];
            m.features.environments = vec![environment()];
            m.features.scene_environment = vec![(
                0,
                PageEnvironment {
                    saved: true,
                    environment: Some(0),
                    flag_a: true,
                    flag_b: true,
                },
            )];
        }
        F::PageExtras => {
            m.scenes = vec![scene("a")];
            m.features.scene_pages = vec![(
                0,
                PageExtras {
                    display_name: Some("Shown".into()),
                    transition_s: Some(2.0),
                    delay_s: Some(3.0),
                    ..Default::default()
                },
            )];
        }
        F::Snaps => {
            m.features.snaps = vec![Snap {
                pid: 62,
                ..Default::default()
            }]
        }
        F::Procedures | F::ProcedureKinds => {
            m.features.procedure_kinds = vec![skpwright::ProcedureKind {
                name: "Union".into(),
                ..Default::default()
            }];
            if what == F::Procedures {
                m.features.procedures = vec![skpwright::unstable::raw::Procedure {
                    definition: 0,
                    name: "Union".into(),
                    version: 1,
                    flags: 0,
                    parameters: "{}".into(),
                    results: Vec::new(),
                }];
            }
        }
        F::DefaultSectionFillStyle => {
            let mut ro = RenderingOptions::default();
            ro.default_section_fill_style = Some(true);
            m.rendering = Some(ro);
        }
        other => panic!("no content for the feature {other:?}: add one"),
    }
}

/// Whether a write of the model held everything: no note, and the content
/// read back.
fn held(m: &RawModel, release: Release, read_back: impl Fn(&RawModel) -> bool) -> bool {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    let written = Model::from_raw(m.clone())
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    let back = RawModel::parse(&written.bytes).unwrap();
    written.notes.iter().all(|n| unrelated(&n.to_string())) && read_back(&back)
}

/// A note about something other than the content asked for: the ids, which
/// only `PersistentIds` asks about (its content is read back), and the
/// display settings a release has no field for, of which the content sets
/// only the section fill.
fn unrelated(note: &str) -> bool {
    note.starts_with("persistent ids are not stored")
        || (note.starts_with("display settings are not stored") && !note.contains("section_fill"))
}

#[test]
fn the_base_content_is_held_by_every_release() {
    for release in Release::ALL {
        assert!(
            held(&base(), release, |m| !m.definitions.is_empty()),
            "{release:?}"
        );
    }
}

#[test]
fn holds_is_what_the_writers_do() {
    let mut wrong = Vec::new();
    for &what in Capability::ALL {
        assert!(!what.describe().is_empty());
        let (put, read_back) = case(what);
        let mut m = base();
        put(&mut m);
        for release in Release::ALL {
            let says = release.holds(what);
            if says != held(&m, release, read_back) {
                wrong.push(format!("{what:?} at {release:?}: holds says {says}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn holds_feature_is_what_the_writers_do() {
    use Feature as F;
    let all = [
        F::HatchPatterns,
        F::MaterialHatch,
        F::InstanceHatch,
        F::SectionHatch,
        F::RenderHatch,
        F::LayerFolders,
        F::CurrentStyle,
        F::ModifiedStyle,
        F::LayerLineStyles,
        F::LayerPageBehavior,
        F::Crs,
        F::PbrMaterials,
        F::OcclusionMaps,
        F::Environments,
        F::PageEnvironments,
        F::PageExtras,
        F::Snaps,
        F::Procedures,
        F::ProcedureKinds,
        F::DefaultSectionFillStyle,
    ];
    let mut wrong = Vec::new();
    for what in all {
        let mut m = base();
        use_feature(what, &mut m);
        assert!(m.features_used().contains(&what), "{what:?} is not used");
        for release in Release::ALL {
            let says = release.holds_feature(what);
            let does = held(&m, release, |b| b.features_used().contains(&what));
            if says != does {
                wrong.push(format!(
                    "{what:?} at {release:?}: holds_feature says {says}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The acceptance check of the design's step 8.
#[test]
fn layer_folders_are_held_by_2020_and_from_2022() {
    let holds = |r: Release| r.holds(Capability::LayerFolders);
    assert_eq!(
        [
            Release::R2019,
            Release::R2020,
            Release::R2021,
            Release::R2022
        ]
        .map(holds),
        [false, true, false, true]
    );
}

/// D9 and R10.1: the states the two writers disagree on, found in a model.
/// For a model built through the API.
fn d9_violations(m: &RawModel) -> Vec<String> {
    use skpwright::SceneProperties as P;
    let mut out = Vec::new();
    for (r, run) in m.geometry.iter().enumerate() {
        let mesh = &run.mesh;
        for (i, f) in mesh.faces.iter().enumerate() {
            for ring in std::iter::once(&f.outer).chain(&f.holes) {
                let p: Vec<_> = ring.iter().map(|&v| mesh.vertices[v as usize]).collect();
                let mut n = [0.0; 3];
                for (k, a) in p.iter().enumerate() {
                    let b = p[(k + 1) % p.len()];
                    n[0] += (a[1] - b[1]) * (a[2] + b[2]);
                    n[1] += (a[2] - b[2]) * (a[0] + b[0]);
                    n[2] += (a[0] - b[0]) * (a[1] + b[1]);
                }
                if (0..3).map(|k| n[k] * f.normal[k]).sum::<f64>() <= 0.0 {
                    out.push(format!("run {r} face {i}: a loop against its normal"));
                }
            }
        }
        for v in 0..mesh.vertices.len() as u32 {
            if !mesh.edges.iter().any(|e| e.v0 == v || e.v1 == v) {
                out.push(format!("run {r}: vertex {v} on no edge"));
            }
        }
        for p in &run.placed {
            let map = m
                .definition_links
                .iter()
                .find(|l| l.0 == p.defref)
                .and_then(|l| m.definitions[l.1].map_index);
            if map.is_none() || !m.geometry.iter().any(|g| g.def_index == map) {
                out.push(format!("run {r}: a placed definition without a run"));
            }
        }
    }
    for s in &m.scenes {
        let bit = |b: u32| s.saved.0 & b != 0;
        for (saved, part, what) in [
            (bit(P::CAMERA), s.camera.is_some(), "camera"),
            (bit(P::STYLE_AND_FOG), s.rendering.is_some(), "rendering"),
            (bit(P::SHADOWS), s.shadows.is_some(), "shadows"),
            (bit(P::AXES), s.axes.is_some(), "axes"),
        ] {
            if saved && !part {
                out.push(format!("scene {}: {what} saved with no part", s.name));
            }
        }
        if let Some(style) = &s.style {
            if !m.styles.iter().any(|x| &x.name == style) {
                out.push(format!("scene {}: a style name matching no style", s.name));
            }
        }
    }
    for x in &m.materials {
        if let Material::Textured {
            name,
            applied_size_in,
            image_bytes,
            ..
        } = x
        {
            if applied_size_in.is_none() || image_bytes.is_none() {
                out.push(format!("material {name}: textured without size or image"));
            }
        }
    }
    for s in &m.styles {
        if s.settings.default_section_fill_style == Some(true) {
            out.push(format!(
                "style {}: the default section fill style on",
                s.name
            ));
        }
    }
    for (i, p) in &m.features.material_pbr {
        for t in [&p.metallic, &p.roughness, &p.normal, &p.occlusion]
            .into_iter()
            .flatten()
        {
            let path = t.path.trim_start_matches("./");
            if path.is_empty()
                || path.starts_with('/')
                || path.contains('\\')
                || path.split('/').any(|s| s == "..")
            {
                out.push(format!(
                    "material {i}: a PBR texture path that leaves its folder"
                ));
            }
        }
    }
    if m.material_links.iter().any(|l| l.0 == 0) {
        out.push("a material link at slot 0".into());
    }
    if m.layer_links.iter().any(|l| l.0 == 0 && l.1 != 0) {
        out.push("a layer link at slot 0".into());
    }
    let mut named = std::collections::HashSet::new();
    for row in &m.instances {
        if row.name.as_deref().is_some_and(|n| !n.is_empty())
            && (row.pid == 0 || !named.insert(row.pid))
        {
            out.push(format!(
                "a name record with a zero or shared id {}",
                row.pid
            ));
        }
    }
    for d in &m.radial_dimensions {
        if d.edge.is_none() {
            out.push("an edgeless radial dimension".into());
        }
    }
    for d in &m.definitions {
        if d.point_m != [0.0; 3] {
            out.push(format!("definition {}: a point", d.name));
        }
    }
    out
}

/// The checker finds each state, so a clean result means something.
#[test]
fn the_checker_finds_each_row_of_the_table() {
    let clean = base();
    assert_eq!(d9_violations(&clean), Vec::<String>::new());
    let breaks: [fn(&mut RawModel); 12] = [
        |m| m.geometry[1].mesh.faces[0].normal = [0.0, 0.0, -1.0],
        |m| {
            let mut s = scene("a");
            s.camera = None;
            m.scenes = vec![s];
        },
        |m| {
            if let Material::Textured { image_bytes, .. } = &mut m.materials[0] {
                *image_bytes = None;
            }
        },
        |m| m.geometry[1].mesh.vertices.push([5.0; 3]),
        |m| m.material_links.push((0, 0)),
        |m| {
            row_of_placement(m);
            m.instances[0].pid = 0;
        },
        |m| {
            let mut s = scene("a");
            s.style = Some("gone".into());
            m.scenes = vec![s];
        },
        |m| {
            m.geometry.remove(0);
        },
        |m| {
            m.radial_dimensions = vec![RadialDimension {
                pid: 70,
                def_index: None,
                edge: None,
                arc: Some(arc()),
                diameter: false,
                leader: [0.0; 2],
                text_override: String::new(),
                font: None,
                aligned: false,
                arrow: 3,
                layer: 0,
                material: None,
                hidden: false,
                casts_shadows: true,
                receives_shadows: true,
            }];
        },
        |m| m.definitions[0].point_m = [1.0, 0.0, 0.0],
        |m| {
            let mut settings = RenderingOptions::default();
            settings.default_section_fill_style = Some(true);
            m.styles = vec![Style {
                name: "on".into(),
                description: String::new(),
                guid: String::new(),
                settings,
                watermarks: Vec::new(),
                strokes: None,
                items: Vec::new(),
            }];
        },
        |m| {
            let mut p = skpwright::PbrMaterial::default();
            p.occlusion = Some(skpwright::PbrTexture::default());
            m.features.material_pbr = vec![(0, p)];
        },
    ];
    for (i, b) in breaks.iter().enumerate() {
        let mut m = base();
        b(&mut m);
        assert!(!d9_violations(&m).is_empty(), "break {i} passed");
    }
}

#[test]
fn a_model_built_through_the_api_has_none_of_the_states() {
    let mut m = Model::new();
    let layer = m.add_layer("L").unwrap();
    m.add_textured_material("Brick", png(), [10.0, 10.0])
        .unwrap();
    let (group, instance) = m
        .add_group(Entities::Root, "Box", Transform::IDENTITY)
        .unwrap();
    m.instance_mut(instance).unwrap().set_layer(layer).unwrap();
    m.add_face(
        Entities::Definition(group),
        &[[0.0; 3], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]],
        &[],
    )
    .unwrap();
    let empty = m
        .add_definition("Empty", DefinitionKind::Component)
        .unwrap();
    m.add_instance(Entities::Root, empty, Transform::IDENTITY)
        .unwrap();
    let edge = m
        .add_edge(Entities::Root, [0.0; 3], [0.0, 0.0, 10.0])
        .unwrap();
    m.add_image(Entities::Root, png(), [4.0, 3.0], Transform::IDENTITY)
        .unwrap();
    let style = m
        .add_style("S", RenderingOptions::sketchup_default())
        .unwrap();
    let scene = m.add_scene("Scene 1").unwrap();
    let mut s = m.scene_mut(scene).unwrap();
    s.set_camera(Some(Default::default())).unwrap();
    s.set_style(Some(style)).unwrap();
    s.set_hidden_layers(Some(&[layer])).unwrap();
    m.style_mut(style).unwrap().set_name("T").unwrap();
    m.remove_edge(edge).unwrap();
    m.set_shadows(Some(Default::default())).unwrap();
    assert_eq!(d9_violations(m.as_raw()), Vec::<String>::new());
    let write = |release| {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(1_700_000_000, 7));
        let mut read = RawModel::parse(&m.to_bytes(&options).unwrap().bytes).unwrap();
        // Each write fills an empty identifier, so the containers differ
        // there.
        for run in &mut read.geometry {
            run.placed.iter_mut().for_each(|p| p.guid.clear());
        }
        read.instances.iter_mut().for_each(|r| r.guid.clear());
        for p in &mut read.features.procedures {
            p.results.iter_mut().for_each(|r| r.guid.clear());
        }
        read
    };
    let (stream, archive) = (write(Release::R2017), write(Release::LATEST));
    common::assert_equivalent_geometry(&stream, &archive, "D9", true);
    common::assert_equivalent_settings(&stream, &archive, "D9", true);
}

#[test]
fn layers_visible_follows_the_entity_and_the_path() {
    let mut m = Model::new();
    let off = m.add_layer("Off").unwrap();
    let inner = m.add_layer("Inner").unwrap();
    let part = m.add_definition("P", DefinitionKind::Component).unwrap();
    let edge = m
        .add_edge(Entities::Definition(part), [0.0; 3], [1.0, 0.0, 0.0])
        .unwrap();
    let instance = m
        .add_instance(Entities::Root, part, Transform::IDENTITY)
        .unwrap();
    let path = [instance];
    let visible = |m: &Model| m.layers_visible(edge.into(), &path).unwrap();
    assert!(visible(&m));
    m.edge_mut(edge).unwrap().set_layer(off).unwrap();
    m.layer_mut(off).unwrap().set_visible(false).unwrap();
    assert!(!visible(&m));
    // The active layer counts as visible.
    m.set_active_layer(off).unwrap();
    assert!(visible(&m));
    m.set_active_layer(m.default_layer()).unwrap();
    let default = m.default_layer();
    m.edge_mut(edge).unwrap().set_layer(default).unwrap();
    m.instance_mut(instance).unwrap().set_layer(inner).unwrap();
    m.layer_mut(inner).unwrap().set_visible(false).unwrap();
    assert!(!visible(&m), "the instance's layer on the path");
    // A folder's hidden flag does not enter.
    m.layer_mut(inner).unwrap().set_visible(true).unwrap();
    let folder = m.add_layer_folder("F", None).unwrap();
    m.layer_mut(inner)
        .unwrap()
        .set_folder(Some(folder))
        .unwrap();
    m.layer_folder_mut(folder)
        .unwrap()
        .set_hidden(true)
        .unwrap();
    assert!(visible(&m));
    assert_eq!(
        m.layers_visible(edge.into(), &[]).unwrap_err().kind(),
        ErrorKind::NoSuchEntity
    );
}

#[path = "note_kinds/cases.rs"]
mod note_kind_cases;
