//! `add_` calls and setters of every kind except faces, edges and curves,
//! with the name, slot, id, instance, scene and style rules, attribute
//! dictionaries, the geo location and the exact bits of lengths.

#![allow(clippy::field_reassign_with_default)]

use std::collections::HashSet;
use std::path::PathBuf;

use skpwright::{
    repack, Anchor, Animation, Axes, Camera, Color, Crs, DefinitionKind, Dictionary, DimensionData,
    DimensionDefaults, Entities, EntityId, Environment, ErrorKind, FaceTexture, Feature, FontData,
    GeoLocation, GuideData, HatchPattern, InstanceId, LayerId, Leader, Model, OwnerId, PbrMaterial,
    ProcedureData, ProcedureResult, Release, RenderHatch, RenderingOptions, SceneProperties,
    ShadowInfo, SnapData, TextData, TextDefaults, Transform, Units, Value, Watermark, WriteEnv,
    WriteOptions,
};

/// Two 1x1 PNGs, red and blue.
const PNG: [u8; 69] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0x21, 0x27, 0x07,
    0x00, 0x02, 0xb6, 0x01, 0x05, 0x0a, 0x5b, 0xa6, 0x06, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];
const PNG2: [u8; 69] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x90, 0x93, 0x3b, 0x01,
    0x00, 0x01, 0x62, 0x01, 0x05, 0x2f, 0xe6, 0x70, 0x8d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

fn corpus_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

fn read(rel: &str) -> Model {
    Model::read(corpus_path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn options(release: Release) -> WriteOptions {
    WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
}

fn reread(m: &Model, release: Release) -> Model {
    let written = m
        .to_bytes(&options(release))
        .unwrap_or_else(|e| panic!("{release}: {e}"));
    Model::parse(&written.bytes).unwrap_or_else(|e| panic!("{release}: {e}"))
}

/// The stream container and the archive container.
const BOTH: [Release; 2] = [Release::R2017, Release::LATEST];

fn t(x: f64) -> Transform {
    Transform::translation([x, 0.0, 0.0])
}

// materials

#[test]
fn a_solid_material() {
    let mut m = Model::new();
    let id = m.add_material("Red", Color::new(200, 30, 30, 255)).unwrap();
    let r = m.material(id).unwrap();
    assert_eq!(r.name(), "Red");
    assert_eq!(r.color(), Color::new(200, 30, 30, 255));
    assert_eq!(r.opacity(), 1.0);
    assert!(r.texture().is_none());
    assert_eq!(r.jpeg_quality(), None);
    assert!(!r.colorized());
    assert_eq!(r.texture_average(), None);
    assert_eq!((r.pbr(), r.hatch()), (None, None));
    assert_eq!(m.materials().collect::<Vec<_>>(), [id]);

    let half = m.add_material("Half", Color::new(1, 2, 3, 51)).unwrap();
    assert!((m.material(half).unwrap().opacity() - 0.2).abs() < 1e-9);
}

#[test]
fn material_setters() {
    let mut m = Model::new();
    let id = m.add_material("A", Color::new(1, 2, 3, 255)).unwrap();
    let hatch = m.add_hatch_pattern(HatchPattern::default()).unwrap();
    m.material_mut(id).unwrap().set_name("B").unwrap();
    m.material_mut(id)
        .unwrap()
        .set_color(Color::new(4, 5, 6, 255))
        .unwrap();
    m.material_mut(id).unwrap().set_opacity(0.5).unwrap();
    m.material_mut(id).unwrap().set_colorize_type(1).unwrap();
    m.material_mut(id)
        .unwrap()
        .set_pbr(Some(PbrMaterial::default()))
        .unwrap();
    m.material_mut(id).unwrap().set_hatch(Some(hatch)).unwrap();
    let r = m.material(id).unwrap();
    assert_eq!(r.name(), "B");
    let c = r.color();
    assert_eq!((c.r, c.g, c.b), (4, 5, 6));
    assert_eq!(r.opacity(), 0.5);
    assert_eq!(r.colorize_type(), 1);
    assert!(r.pbr().is_some());
    assert_eq!(r.hatch(), Some(hatch));
    m.material_mut(id).unwrap().set_pbr(None).unwrap();
    m.material_mut(id).unwrap().set_hatch(None).unwrap();
    assert_eq!(m.material(id).unwrap().hatch(), None);
    assert!(m.material(id).unwrap().pbr().is_none());
}

#[test]
fn a_textured_material_and_the_change_between_solid_and_textured() {
    let mut m = Model::new();
    let id = m
        .add_textured_material("Brick", PNG.to_vec(), [10.0, 1.0 / 3.0])
        .unwrap();
    let r = m.material(id).unwrap();
    let tex = r.texture().unwrap();
    assert_eq!(tex.image(), PNG);
    assert_eq!(tex.size()[0].to_bits(), 10.0f64.to_bits());
    assert_eq!(tex.size()[1].to_bits(), (1.0f64 / 3.0).to_bits());
    assert_eq!(tex.file_name(), "Brick.png");

    m.material_mut(id).unwrap().set_size([20.0, 30.0]).unwrap();
    m.material_mut(id)
        .unwrap()
        .set_file_name("wall.png")
        .unwrap();
    m.material_mut(id)
        .unwrap()
        .set_color(Color::new(9, 8, 7, 255))
        .unwrap();
    let r = m.material(id).unwrap();
    assert_eq!(r.texture().unwrap().size(), [20.0, 30.0]);
    assert_eq!(r.texture().unwrap().file_name(), "wall.png");
    let c = r.color();
    assert_eq!((c.r, c.g, c.b), (9, 8, 7));

    m.material_mut(id).unwrap().set_opacity(0.25).unwrap();
    m.material_mut(id).unwrap().set_texture(None).unwrap();
    let r = m.material(id).unwrap();
    assert!(r.texture().is_none());
    assert_eq!(r.name(), "Brick");
    assert_eq!(r.opacity(), 0.25);
    let c = r.color();
    assert_eq!((c.r, c.g, c.b), (9, 8, 7), "the average color stays");

    for err in [
        m.material_mut(id).unwrap().set_size([1.0, 1.0]),
        m.material_mut(id).unwrap().set_file_name("x.png"),
    ] {
        assert_eq!(err.unwrap_err().kind(), ErrorKind::InvalidInput);
    }
    m.material_mut(id)
        .unwrap()
        .set_texture(Some((PNG2.to_vec(), [2.0, 3.0])))
        .unwrap();
    let r = m.material(id).unwrap();
    assert_eq!(r.texture().unwrap().image(), PNG2);
    assert_eq!(r.texture().unwrap().size(), [2.0, 3.0]);
    assert_eq!(r.opacity(), 0.25);
    assert_eq!(r.texture_average(), None);
}

#[test]
fn a_textured_material_takes_png_jpeg_bmp_and_tiff_by_magic_bytes() {
    let mut m = Model::new();
    let heads: [(&[u8], &str); 4] = [
        (&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a], "png"),
        (&[0xff, 0xd8, 0xff, 0xe0], "jp"),
        (b"BM", "bmp"),
        (b"II*\0", "tif"),
    ];
    for (head, ext) in heads {
        let mut image = head.to_vec();
        image.extend([0u8; 32]);
        let id = m
            .add_textured_material(ext, image, [1.0, 1.0])
            .unwrap_or_else(|e| panic!("{ext}: {e}"));
        let r = m.material(id).unwrap();
        let name = r.texture().unwrap().file_name();
        assert!(
            name.starts_with(&format!("{ext}.{ext}")),
            "the name plus the extension: {name}"
        );
    }
    let count = m.materials().count();
    for bad in [&b""[..], b"GIF89a......", b"not an image"] {
        let err = m
            .add_textured_material("bad", bad.to_vec(), [1.0, 1.0])
            .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
    }
    assert_eq!(m.materials().count(), count);
}

// names

#[test]
fn names_are_made_unique_among_the_entities_of_a_kind() {
    let mut m = Model::new();
    let names: Vec<String> = (0..3)
        .map(|_| {
            let id = m.add_layer("Walls").unwrap();
            m.layer(id).unwrap().name().to_string()
        })
        .collect();
    assert_eq!(names, ["Walls", "Walls#1", "Walls#2"]);
    let id = m.add_layer("Layer0").unwrap();
    assert_eq!(m.layer(id).unwrap().name(), "Layer0#1");

    let c = Color::new(0, 0, 0, 255);
    let a = m.add_material("Red", c).unwrap();
    let b = m.add_material("Red", c).unwrap();
    assert_eq!(m.material(b).unwrap().name(), "Red#1");
    // a material and a layer may share a name
    let x = m.add_material("Walls", c).unwrap();
    assert_eq!(m.material(x).unwrap().name(), "Walls");
    // set_name follows the same rule, and a rename to the held name is none
    m.material_mut(a).unwrap().set_name("Red").unwrap();
    assert_eq!(m.material(a).unwrap().name(), "Red");
    m.material_mut(a).unwrap().set_name("Red#1").unwrap();
    assert_eq!(m.material(a).unwrap().name(), "Red#1#1");

    let d = m.add_definition("Part", DefinitionKind::Component).unwrap();
    let e = m.add_definition("Part", DefinitionKind::Group).unwrap();
    assert_eq!(m.definition(d).unwrap().name(), "Part");
    assert_eq!(m.definition(e).unwrap().name(), "Part#1");
    m.definition_mut(e).unwrap().set_name("Part").unwrap();
    assert_eq!(m.definition(e).unwrap().name(), "Part#1");

    let s = m.add_scene("Front").unwrap();
    let s2 = m.add_scene("Front").unwrap();
    assert_eq!(m.scene(s2).unwrap().name(), "Front#1");
    m.scene_mut(s).unwrap().set_name("Front#1").unwrap();
    assert_eq!(m.scene(s).unwrap().name(), "Front#1#1");

    let ro = RenderingOptions::sketchup_default();
    m.add_style("Plain", ro.clone()).unwrap();
    let y = m.add_style("Plain", ro).unwrap();
    assert_eq!(m.style(y).unwrap().name(), "Plain#1");

    for (hatch, want) in [("Brick", "Brick"), ("Brick", "Brick#1"), ("", "Pattern")] {
        let mut h = HatchPattern::default();
        h.name = hatch.into();
        let id = m.add_hatch_pattern(h).unwrap();
        assert_eq!(m.hatch_pattern(id).unwrap().name(), want);
    }
    for (env, want) in [("Sky", "Sky"), ("Sky", "Sky#1"), ("", "Environment")] {
        let mut e = Environment::default();
        e.name = env.into();
        let id = m.add_environment(e).unwrap();
        assert_eq!(m.environment(id).unwrap().name(), want);
    }
}

#[test]
fn an_empty_name_becomes_the_word_of_its_kind() {
    let mut m = Model::new();
    let l = m.add_layer("").unwrap();
    assert_eq!(m.layer(l).unwrap().name(), "Tag");
    let x = m.add_material("", Color::new(0, 0, 0, 255)).unwrap();
    assert_eq!(m.material(x).unwrap().name(), "Material");
    let c = m.add_definition("", DefinitionKind::Component).unwrap();
    assert_eq!(m.definition(c).unwrap().name(), "Component");
    let g = m.add_definition("", DefinitionKind::Group).unwrap();
    assert_eq!(m.definition(g).unwrap().name(), "Group");
    let s = m.add_scene("").unwrap();
    assert_eq!(m.scene(s).unwrap().name(), "Scene");
    let y = m
        .add_style("", RenderingOptions::sketchup_default())
        .unwrap();
    assert_eq!(m.style(y).unwrap().name(), "Style");
}

#[test]
fn some_names_are_stored_as_given() {
    let mut m = Model::new();
    let a = m.add_layer_folder("F", None).unwrap();
    let b = m.add_layer_folder("F", None).unwrap();
    let c = m.add_layer_folder("", None).unwrap();
    let names: Vec<_> = [a, b, c]
        .iter()
        .map(|&f| m.layer_folder(f).unwrap().name())
        .collect();
    assert_eq!(names, ["F", "F", ""]);

    let mut font = FontData::default();
    font.family = "Arial".into();
    let f1 = m.add_font(font.clone()).unwrap();
    let f2 = m.add_font(font).unwrap();
    assert_ne!(f1, f2);
    assert_eq!(m.font(f2).unwrap().family(), "Arial");

    let mut w = Watermark::default();
    w.name = "W".into();
    m.add_watermark(w.clone()).unwrap();
    let w2 = m.add_watermark(w).unwrap();
    assert_eq!(m.watermark(w2).unwrap().name(), "W");

    let p1 = m
        .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, 0.0])
        .unwrap();
    let p2 = m
        .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -1.0])
        .unwrap();
    for p in [p1, p2] {
        assert!(m.section_plane(p).unwrap().name().starts_with("Section "));
    }
    assert_ne!(
        m.section_plane(p1).unwrap().name(),
        m.section_plane(p2).unwrap().name()
    );
    m.section_plane_mut(p2).unwrap().set_name("A").unwrap();
    m.section_plane_mut(p1).unwrap().set_name("A").unwrap();
    assert_eq!(m.section_plane(p1).unwrap().name(), "A");
}

// layers and folders

#[test]
fn a_layer_and_its_setters() {
    let mut m = Model::new();
    let id = m.add_layer("Walls").unwrap();
    let r = m.layer(id).unwrap();
    assert!(r.visible());
    assert_eq!(r.folder(), None);
    let folder = m.add_layer_folder("Shell", None).unwrap();
    m.layer_mut(id).unwrap().set_visible(false).unwrap();
    m.layer_mut(id)
        .unwrap()
        .set_color(Color::new(1, 2, 3, 255))
        .unwrap();
    m.layer_mut(id).unwrap().set_line_style(Some(2)).unwrap();
    m.layer_mut(id).unwrap().set_page_behavior(1).unwrap();
    m.layer_mut(id).unwrap().set_folder(Some(folder)).unwrap();
    let r = m.layer(id).unwrap();
    assert!(!r.visible());
    assert_eq!(r.color(), Color::new(1, 2, 3, 255));
    assert_eq!(r.line_style(), Some(2));
    assert_eq!(r.page_behavior(), 1);
    assert_eq!(r.folder(), Some(folder));
    assert_eq!(m.layer_folder(folder).unwrap().layers(), [id]);
    m.layer_mut(id).unwrap().set_folder(None).unwrap();
    m.layer_mut(id).unwrap().set_page_behavior(0).unwrap();
    m.layer_mut(id).unwrap().set_line_style(None).unwrap();
    assert!(m.layer_folder(folder).unwrap().layers().is_empty());
    let r = m.layer(id).unwrap();
    assert_eq!(
        (r.folder(), r.page_behavior(), r.line_style()),
        (None, 0, None)
    );
}

#[test]
fn folders_nest_to_a_depth_of_64() {
    let mut m = Model::new();
    let top = m.add_layer_folder("0", None).unwrap();
    let child = m.add_layer_folder("1", Some(top)).unwrap();
    let second = m.add_layer_folder("1b", Some(top)).unwrap();
    assert_eq!(m.layer_folder(top).unwrap().folders(), [child, second]);
    assert_eq!(m.layer_folder(child).unwrap().parent(), Some(top));
    assert_eq!(m.layer_folder(top).unwrap().parent(), None);
    // file order is the tree's pre-order
    let under = m.add_layer_folder("2", Some(child)).unwrap();
    assert_eq!(
        m.layer_folders().collect::<Vec<_>>(),
        [top, child, under, second]
    );
    m.layer_folder_mut(under).unwrap().set_name("x").unwrap();
    m.layer_folder_mut(under).unwrap().set_hidden(true).unwrap();
    m.layer_folder_mut(under)
        .unwrap()
        .set_hidden_on_new_pages(true)
        .unwrap();
    let r = m.layer_folder(under).unwrap();
    assert_eq!(
        (r.name(), r.hidden(), r.hidden_on_new_pages()),
        ("x", true, true)
    );

    let mut at = under;
    for depth in 3..64 {
        at = m
            .add_layer_folder("d", Some(at))
            .unwrap_or_else(|e| panic!("{depth}: {e}"));
    }
    let err = m.add_layer_folder("too deep", Some(at)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(m.layer_folders().count(), 65);
}

#[test]
#[ignore = "65,535 creations of each kind; run with --ignored"]
fn a_kind_with_no_free_slot_reports_limit() {
    let mut m = Model::new();
    let c = Color::new(0, 0, 0, 255);
    for i in 0..65_535 {
        m.add_material(&format!("m{i}"), c).unwrap();
    }
    assert_eq!(
        m.add_material("last", c).unwrap_err().kind(),
        ErrorKind::Limit
    );
    let mut m = Model::new();
    for i in 0..65_535 {
        m.add_layer(&format!("l{i}")).unwrap();
    }
    assert_eq!(m.add_layer("last").unwrap_err().kind(), ErrorKind::Limit);
}

// definitions, instances, groups, images

#[test]
fn a_definition_and_its_setters() {
    let mut m = Model::new();
    let d = m.add_definition("Part", DefinitionKind::Component).unwrap();
    let err = m.add_definition("P", DefinitionKind::Image).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    let r = m.definition(d).unwrap();
    assert_eq!(r.guid(), "");
    assert_eq!(r.kind(), DefinitionKind::Component);
    assert!(r.instances().is_empty());
    assert_eq!(m.definition_count(), 1);

    let mut behavior = r.behavior().clone();
    behavior.cuts_opening = true;
    let mut camera = Camera::default();
    camera.eye = [1.0, 2.0, 3.0];
    camera.up = [0.0, 0.0, 1.0];
    m.definition_mut(d)
        .unwrap()
        .set_description("desc")
        .unwrap();
    m.definition_mut(d)
        .unwrap()
        .set_source_path("/a/b")
        .unwrap();
    m.definition_mut(d)
        .unwrap()
        .set_behavior(behavior.clone())
        .unwrap();
    m.definition_mut(d).unwrap().set_timestamp(123).unwrap();
    m.definition_mut(d)
        .unwrap()
        .set_thumbnail(Some(PNG.to_vec()))
        .unwrap();
    m.definition_mut(d)
        .unwrap()
        .set_thumbnail_camera(Some(camera.clone()))
        .unwrap();
    let r = m.definition(d).unwrap();
    assert_eq!((r.description(), r.source_path()), ("desc", "/a/b"));
    assert_eq!(*r.behavior(), behavior);
    assert_eq!(r.timestamp(), 123);
    assert_eq!(r.thumbnail(), Some(&PNG[..]));
    assert_eq!(r.thumbnail_camera(), Some(camera));
    // a definition point has no setter and reads zero for a built model
    assert_eq!(r.point(), [0.0; 3]);
}

#[test]
fn an_instance_and_its_setters() {
    let mut m = Model::new();
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    let group = m.add_definition("G", DefinitionKind::Group).unwrap();
    let layer = m.add_layer("L").unwrap();
    let red = m.add_material("Red", Color::new(255, 0, 0, 255)).unwrap();
    let hatch = m.add_hatch_pattern(HatchPattern::default()).unwrap();
    let i = m.add_instance(Entities::Root, part, t(1.0)).unwrap();
    let r = m.instance(i).unwrap();
    assert_eq!(r.definition(), Some(part));
    assert_eq!(r.transform(), t(1.0));
    assert!(!r.is_group());
    assert_eq!(r.name(), "");
    assert_eq!(r.layer(), m.default_layer());
    assert_eq!(r.material(), None);
    assert!(r.casts_shadows() && r.receives_shadows() && !r.locked() && !r.hidden());
    assert_eq!(m.definition(part).unwrap().instances(), [i]);
    assert_eq!(m.entities_of(EntityId::Instance(i)), Some(Entities::Root));

    m.instance_mut(i).unwrap().set_name("One").unwrap();
    m.instance_mut(i).unwrap().set_transform(t(2.0)).unwrap();
    m.instance_mut(i).unwrap().set_material(Some(red)).unwrap();
    m.instance_mut(i).unwrap().set_layer(layer).unwrap();
    m.instance_mut(i).unwrap().set_hidden(true).unwrap();
    m.instance_mut(i).unwrap().set_casts_shadows(false).unwrap();
    m.instance_mut(i)
        .unwrap()
        .set_receives_shadows(false)
        .unwrap();
    m.instance_mut(i).unwrap().set_locked(true).unwrap();
    m.instance_mut(i).unwrap().set_hatch(Some(hatch)).unwrap();
    m.instance_mut(i).unwrap().set_definition(group).unwrap();
    let r = m.instance(i).unwrap();
    assert_eq!(r.name(), "One");
    assert_eq!(r.transform(), t(2.0));
    assert_eq!(r.material(), Some(red));
    assert_eq!(r.layer(), layer);
    assert!(r.hidden() && r.locked() && !r.casts_shadows() && !r.receives_shadows());
    assert_eq!(r.hatch(), Some(hatch));
    assert_eq!(r.definition(), Some(group));
    assert!(r.is_group());
    assert!(m.definition(part).unwrap().instances().is_empty());

    // instance names are stored as given
    let j = m.add_instance(Entities::Root, part, t(3.0)).unwrap();
    m.instance_mut(j).unwrap().set_name("One").unwrap();
    assert_eq!(m.instance(j).unwrap().name(), "One");
    assert_eq!(m.instance(i).unwrap().name(), "One");
}

#[test]
fn a_group_is_a_group_definition_and_one_instance() {
    let mut m = Model::new();
    let (d1, i1) = m.add_group(Entities::Root, "Box", t(0.0)).unwrap();
    let (d2, i2) = m.add_group(Entities::Root, "Box", t(1.0)).unwrap();
    assert_ne!(d1, d2);
    let (a, b) = (
        m.definition(d1).unwrap().name(),
        m.definition(d2).unwrap().name(),
    );
    assert_eq!(a, "Group#1");
    assert!(b.starts_with("Group#") && a != b, "{a} {b}");
    assert_eq!(m.definition(d1).unwrap().kind(), DefinitionKind::Group);
    for (d, i) in [(d1, i1), (d2, i2)] {
        assert_eq!(m.instance(i).unwrap().name(), "Box");
        assert!(m.instance(i).unwrap().is_group());
        assert_eq!(m.definition(d).unwrap().instances(), [i]);
    }
}

#[test]
fn a_cycle_of_two_definitions_is_refused_and_a_self_placement_is_not() {
    let mut m = Model::new();
    let a = m.add_definition("A", DefinitionKind::Component).unwrap();
    let b = m.add_definition("B", DefinitionKind::Component).unwrap();
    let c = m.add_definition("C", DefinitionKind::Component).unwrap();
    m.add_instance(Entities::Definition(a), b, t(0.0)).unwrap();
    m.add_instance(Entities::Definition(b), c, t(0.0)).unwrap();
    for (within, def) in [(b, a), (c, a), (c, b)] {
        let err = m
            .add_instance(Entities::Definition(within), def, t(0.0))
            .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidModel);
    }
    // set_definition applies the same rule
    let d = m.add_definition("D", DefinitionKind::Component).unwrap();
    let i = m.add_instance(Entities::Definition(c), d, t(0.0)).unwrap();
    let err = m.instance_mut(i).unwrap().set_definition(a).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidModel);
    assert_eq!(m.instance(i).unwrap().definition(), Some(d));

    let own = m.add_instance(Entities::Definition(c), c, t(1.0)).unwrap();
    m.add_instance(Entities::Root, a, t(0.0)).unwrap();
    let mut walk = m.walk(1000);
    let visits: Vec<_> = walk.by_ref().collect();
    assert!(!walk.truncated());
    // a, b, c, then in c: d's placement and c itself, not descended
    assert_eq!(visits.len(), 5);
    let last: Vec<_> = visits.iter().filter(|v| v.recursive()).collect();
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].instance(), own);
    assert_eq!(m.placement_count(1000), Some(5));
    assert_eq!(m.placement_count(4), None);
}

#[test]
fn a_definitions_point_is_kept_by_a_stream_file() {
    let mut m = Model::new();
    let d = m.add_definition("A", DefinitionKind::Component).unwrap();
    m.add_instance(Entities::Root, d, t(0.0)).unwrap();
    let point = [1.0, -2.5, 39.37007874015748];
    m.definition_mut(d).unwrap().set_point(point).unwrap();
    assert_eq!(m.definition(d).unwrap().point(), point);
    let back = reread(&m, Release::R2017);
    let held = back.definitions().next().unwrap();
    let read = back.definition(held).unwrap().point();
    for k in 0..3 {
        assert!((read[k] - point[k]).abs() < 1e-12, "{read:?}");
    }
    // An archive-container file has no place for it.
    let back = reread(&m, Release::LATEST);
    let held = back.definitions().next().unwrap();
    assert_eq!(back.definition(held).unwrap().point(), [0.0; 3]);
}

#[test]
fn a_self_placement_is_kept_by_a_stream_file() {
    let mut m = Model::new();
    let d = m.add_definition("A", DefinitionKind::Component).unwrap();
    m.add_instance(Entities::Definition(d), d, t(1.0)).unwrap();
    m.add_instance(Entities::Root, d, t(0.0)).unwrap();
    let written = m.to_bytes(&options(Release::R2017).unchecked()).unwrap();
    let notes: Vec<_> = written.notes.iter().map(|n| n.message()).collect();
    assert!(
        !notes
            .iter()
            .any(|n| n.contains("a definition that is not written")),
        "{notes:?}"
    );
    let back = Model::parse(&written.bytes).unwrap();
    let held = back.definitions().next().unwrap();
    assert_eq!(back.definition(held).unwrap().instances().len(), 2);
    let own: Vec<_> = back.walk(1000).filter(|v| v.recursive()).collect();
    assert_eq!(own.len(), 1);
    assert_eq!(repack(&written.bytes).unwrap(), written.bytes);
}

#[test]
fn a_chain_of_200_definitions_walks_to_its_end() {
    let mut m = Model::new();
    let defs: Vec<_> = (0..200)
        .map(|i| {
            m.add_definition(&format!("d{i}"), DefinitionKind::Component)
                .unwrap()
        })
        .collect();
    for pair in defs.windows(2) {
        m.add_instance(Entities::Definition(pair[0]), pair[1], t(1.0))
            .unwrap();
    }
    m.add_instance(Entities::Root, defs[0], t(1.0)).unwrap();
    let visits: Vec<_> = m.walk(u64::MAX).collect();
    assert_eq!(visits.len(), 200);
    assert_eq!(visits[199].path().len(), 200);
    assert_eq!(visits[199].transform().apply([0.0; 3]), [200.0, 0.0, 0.0]);
    assert!(visits.iter().all(|v| !v.recursive()));
    assert_eq!(m.placement_count(u64::MAX), Some(200));
}

#[test]
fn placement_count_does_not_walk_an_exponential_tree() {
    let mut m = Model::new();
    let mut inner = m.add_definition("0", DefinitionKind::Component).unwrap();
    for i in 1..=60 {
        let outer = m
            .add_definition(&i.to_string(), DefinitionKind::Component)
            .unwrap();
        for x in [0.0, 1.0] {
            m.add_instance(Entities::Definition(outer), inner, t(x))
                .unwrap();
        }
        inner = outer;
    }
    m.add_instance(Entities::Root, inner, t(0.0)).unwrap();
    assert_eq!(m.placement_count(u64::MAX), Some((1u64 << 61) - 1));
    assert_eq!(m.placement_count(1000), None);
    let mut walk = m.walk(100);
    assert_eq!(walk.by_ref().count(), 100);
    assert!(walk.truncated());
}

#[test]
fn an_image_is_an_image_definition_and_one_placement() {
    let mut m = Model::new();
    let (d, i) = m
        .add_image(Entities::Root, PNG.to_vec(), [39.0, 1.0 / 3.0], t(5.0))
        .unwrap();
    assert_eq!(m.definition(d).unwrap().kind(), DefinitionKind::Image);
    let r = m.image(i).unwrap();
    assert_eq!(r.definition(), Some(d));
    assert_eq!(r.image(), PNG);
    assert_eq!(r.size(), [39.0, 1.0 / 3.0]);
    assert_eq!(r.transform(), t(5.0));
    let layer = m.add_layer("L").unwrap();
    m.image_mut(i).unwrap().set_transform(t(6.0)).unwrap();
    m.image_mut(i).unwrap().set_hidden(true).unwrap();
    m.image_mut(i).unwrap().set_layer(layer).unwrap();
    m.image_mut(i).unwrap().set_casts_shadows(true).unwrap();
    m.image_mut(i).unwrap().set_receives_shadows(true).unwrap();
    let r = m.image(i).unwrap();
    assert_eq!(r.transform(), t(6.0));
    assert!(r.hidden() && r.casts_shadows() && r.receives_shadows());
    assert_eq!(r.layer(), layer);
    assert_eq!(m.images(Entities::Root).collect::<Vec<_>>(), [i]);
}

// the run's lists and annotations

#[test]
fn guides_guide_points_section_planes_and_polylines() {
    let mut m = Model::new();
    let layer = m.add_layer("L").unwrap();
    let mut data = GuideData::default();
    assert_eq!(data.bounds, [-1e30, 1e30]);
    data.layer = Some(layer);
    data.stipple = 0x1111;
    let g = m
        .add_guide(Entities::Root, [1.0, 2.0, 3.0], [0.0, 1.0, 0.0], data)
        .unwrap();
    let r = m.guide(g).unwrap();
    assert_eq!(
        (r.point(), r.direction()),
        ([1.0, 2.0, 3.0], [0.0, 1.0, 0.0])
    );
    assert_eq!((r.layer(), r.stipple()), (layer, 0x1111));
    let got = r.data().clone();
    assert_eq!(got.layer, Some(layer));
    m.guide_mut(g).unwrap().set_point([4.0, 5.0, 6.0]).unwrap();
    m.guide_mut(g)
        .unwrap()
        .set_direction([1.0, 0.0, 0.0])
        .unwrap();
    m.guide_mut(g).unwrap().set_bounds([0.0, 10.0]).unwrap();
    m.guide_mut(g).unwrap().set_stipple(7).unwrap();
    m.guide_mut(g).unwrap().set_hidden(true).unwrap();
    let default_layer = m.default_layer();
    m.guide_mut(g).unwrap().set_layer(default_layer).unwrap();
    m.guide_mut(g).unwrap().set_material(None).unwrap();
    m.guide_mut(g).unwrap().set_casts_shadows(false).unwrap();
    m.guide_mut(g).unwrap().set_receives_shadows(false).unwrap();
    let r = m.guide(g).unwrap();
    assert_eq!(r.point(), [4.0, 5.0, 6.0]);
    assert_eq!(
        (r.bounds(), r.stipple(), r.hidden()),
        ([0.0, 10.0], 7, true)
    );

    let p = m.add_guide_point(Entities::Root, [1.0, 1.0, 1.0]).unwrap();
    assert_eq!(m.guide_point(p).unwrap().anchor(), [1.0, 1.0, 1.0]);
    m.guide_point_mut(p)
        .unwrap()
        .set_point([2.0, 2.0, 2.0])
        .unwrap();
    assert_eq!(m.guide_point(p).unwrap().anchor(), [1.0, 1.0, 1.0]);
    m.guide_point_mut(p)
        .unwrap()
        .set_anchor([3.0, 3.0, 3.0])
        .unwrap();
    assert_eq!(m.guide_point(p).unwrap().point(), [2.0, 2.0, 2.0]);
    assert_eq!(m.guide_point(p).unwrap().anchor(), [3.0, 3.0, 3.0]);

    let s = m
        .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -20.0])
        .unwrap();
    let h = m.add_hatch_pattern(HatchPattern::default()).unwrap();
    m.section_plane_mut(s)
        .unwrap()
        .set_plane([1.0, 0.0, 0.0, -5.0])
        .unwrap();
    m.section_plane_mut(s).unwrap().set_symbol("A1").unwrap();
    m.section_plane_mut(s).unwrap().set_hatch(Some(h)).unwrap();
    let r = m.section_plane(s).unwrap();
    assert_eq!(r.plane(), [1.0, 0.0, 0.0, -5.0]);
    assert_eq!((r.symbol(), r.hatch()), ("A1", Some(h)));
    assert!(r.casts_shadows() && r.receives_shadows());
    assert_eq!(m.active_section_plane(Entities::Root), None);
    m.set_active_section_plane(Entities::Root, Some(s)).unwrap();
    assert_eq!(m.active_section_plane(Entities::Root), Some(s));
    m.set_active_section_plane(Entities::Root, None).unwrap();
    assert_eq!(m.active_section_plane(Entities::Root), None);

    let pts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
    let l = m.add_polyline(Entities::Root, &pts).unwrap();
    assert_eq!(m.polyline(l).unwrap().points(), pts);
    assert_eq!(m.vertices(Entities::Root).count(), 0);
    m.polyline_mut(l).unwrap().set_points(&pts[..2]).unwrap();
    assert_eq!(m.polyline(l).unwrap().points(), &pts[..2]);
}

#[test]
fn texts_and_dimensions() {
    let mut m = Model::new();
    let mut font = FontData::default();
    assert_eq!(font.height, 10.0);
    font.family = "Arial".into();
    let font = m.add_font(font).unwrap();

    let data = TextData::default();
    assert_eq!(data.view_direction, [0.0, 0.0, -1.0]);
    let x = m
        .add_text(Entities::Root, "hello", Anchor::None, data)
        .unwrap();
    assert_eq!(m.text(x).unwrap().anchor(), Anchor::None);
    m.text_mut(x).unwrap().set_content("bye").unwrap();
    m.text_mut(x)
        .unwrap()
        .set_screen_position([0.25, 0.5])
        .unwrap();
    m.text_mut(x)
        .unwrap()
        .set_anchor(Anchor::Point([1.0, 2.0, 3.0]))
        .unwrap();
    m.text_mut(x).unwrap().set_leader(Leader::Pushpin).unwrap();
    m.text_mut(x)
        .unwrap()
        .set_leader_offset([4.0, 5.0, 6.0])
        .unwrap();
    m.text_mut(x).unwrap().set_arrow(2).unwrap();
    m.text_mut(x).unwrap().set_font(Some(font)).unwrap();
    m.text_mut(x)
        .unwrap()
        .set_view_direction([0.0, 1.0, 0.0])
        .unwrap();
    m.text_mut(x).unwrap().set_leader_hidden(true).unwrap();
    let r = m.text(x).unwrap();
    assert_eq!(r.content(), "bye");
    assert_eq!(r.screen_position(), [0.25, 0.5]);
    assert_eq!(r.anchor(), Anchor::Point([1.0, 2.0, 3.0]));
    assert_eq!(r.leader_offset(), [4.0, 5.0, 6.0]);
    assert_eq!((r.arrow(), r.font()), (2, Some(font)));
    assert!(r.leader_hidden());

    let data = DimensionData::default();
    assert_eq!(
        (data.normal, data.x_axis, data.arrow, data.variant),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 1, 1)
    );
    let d = m
        .add_dimension(
            Entities::Root,
            Anchor::Point([0.0; 3]),
            Anchor::Point([10.0, 0.0, 0.0]),
            data,
        )
        .unwrap();
    m.dimension_mut(d).unwrap().set_text_override("w").unwrap();
    m.dimension_mut(d).unwrap().set_offset(3.0).unwrap();
    m.dimension_mut(d)
        .unwrap()
        .set_normal([0.0, 1.0, 0.0])
        .unwrap();
    m.dimension_mut(d)
        .unwrap()
        .set_x_axis([0.0, 0.0, 1.0])
        .unwrap();
    m.dimension_mut(d).unwrap().set_text_position(1).unwrap();
    m.dimension_mut(d).unwrap().set_aligned(true).unwrap();
    m.dimension_mut(d).unwrap().set_font(Some(font)).unwrap();
    m.dimension_mut(d).unwrap().set_arrow(3).unwrap();
    m.dimension_mut(d).unwrap().set_variant(0).unwrap();
    m.dimension_mut(d)
        .unwrap()
        .set_start(Anchor::Point([1.0, 0.0, 0.0]))
        .unwrap();
    m.dimension_mut(d)
        .unwrap()
        .set_end(Anchor::Point([2.0, 0.0, 0.0]))
        .unwrap();
    let r = m.dimension(d).unwrap();
    assert_eq!(r.text_override(), "w");
    assert_eq!(r.offset(), 3.0);
    assert_eq!((r.text_position(), r.aligned()), (1, true));
    assert_eq!((r.font(), r.arrow(), r.variant()), (Some(font), 3, 0));
    assert_eq!(r.start(), Anchor::Point([1.0, 0.0, 0.0]));
    assert_eq!(r.end(), Anchor::Point([2.0, 0.0, 0.0]));
    assert_eq!(m.texts(Entities::Root).collect::<Vec<_>>(), [x]);
    assert_eq!(m.dimensions(Entities::Root).collect::<Vec<_>>(), [d]);

    // a definition's annotations are listed in it
    let part = m.add_definition("P", DefinitionKind::Component).unwrap();
    let inside = m
        .add_text(
            Entities::Definition(part),
            "in",
            Anchor::None,
            TextData::default(),
        )
        .unwrap();
    assert_eq!(
        m.entities_of(EntityId::Text(inside)),
        Some(Entities::Definition(part))
    );
    assert_eq!(m.texts(Entities::Root).collect::<Vec<_>>(), [x]);
}

#[test]
fn fonts_watermarks_classifications_and_their_setters() {
    let mut m = Model::new();
    let f = m.add_font(FontData::default()).unwrap();
    m.font_mut(f).unwrap().set_family("Tahoma").unwrap();
    m.font_mut(f).unwrap().set_bold(true).unwrap();
    m.font_mut(f).unwrap().set_italic(true).unwrap();
    m.font_mut(f).unwrap().set_size_pt(18).unwrap();
    m.font_mut(f).unwrap().set_model_height(true).unwrap();
    m.font_mut(f).unwrap().set_height(1.0 / 3.0).unwrap();
    let r = m.font(f).unwrap();
    assert_eq!(
        (
            r.family(),
            r.bold(),
            r.italic(),
            r.size_pt(),
            r.model_height()
        ),
        ("Tahoma", true, true, 18, true)
    );
    assert_eq!(r.height().to_bits(), (1.0f64 / 3.0).to_bits());

    let w = m.add_watermark(Watermark::default()).unwrap();
    m.watermark_mut(w).unwrap().set_name("mark").unwrap();
    assert_eq!(m.watermark(w).unwrap().name(), "mark");
    let mut data = m.watermark(w).unwrap().data().clone();
    data.blend = 0.5;
    data.image_bytes = Some(PNG.to_vec());
    m.watermark_mut(w).unwrap().set_data(data).unwrap();
    assert_eq!(m.watermark(w).unwrap().data().blend, 0.5);

    let c = m.add_classification(Default::default()).unwrap();
    m.classification_mut(c).unwrap().set_name("IFC").unwrap();
    let mut data = m.classification(c).unwrap().data().clone();
    data.data = vec![1, 2, 3];
    data.source_path = "p".into();
    m.classification_mut(c).unwrap().set_data(data).unwrap();
    assert_eq!(m.classification(c).unwrap().data().data, [1, 2, 3]);
    assert_eq!(m.watermarks().collect::<Vec<_>>(), [w]);
    assert_eq!(m.classifications().collect::<Vec<_>>(), [c]);
}

// post-2017 kinds

#[test]
fn hatch_patterns_environments_snaps_and_procedures() {
    let mut m = Model::new();
    let h = m.add_hatch_pattern(HatchPattern::default()).unwrap();
    m.hatch_pattern_mut(h).unwrap().set_name("Cross").unwrap();
    let mut data = m.hatch_pattern(h).unwrap().data().clone();
    data.x_scale = 2.0;
    m.hatch_pattern_mut(h).unwrap().set_data(data).unwrap();
    assert_eq!(m.hatch_pattern(h).unwrap().data().x_scale, 2.0);
    assert_eq!(m.hatch_pattern(h).unwrap().name(), "Cross");

    let e = m.add_environment(Environment::default()).unwrap();
    m.environment_mut(e).unwrap().set_name("Dawn").unwrap();
    let mut data = m.environment(e).unwrap().data().clone();
    data.skybox_gain = 2.0;
    m.environment_mut(e).unwrap().set_data(data).unwrap();
    assert_eq!(m.environment(e).unwrap().data().skybox_gain, 2.0);
    m.set_current_environment(Some(e)).unwrap();
    assert_eq!(m.current_environment(), Some(e));

    let part = m.add_definition("P", DefinitionKind::Component).unwrap();
    let data = SnapData::default();
    assert_eq!(
        (data.normal, data.third_axis, data.x_axis, data.kind),
        ([0.0, 0.0, 1.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0], 2)
    );
    let s1 = m.add_snap(None, data.clone()).unwrap();
    let s2 = m.add_snap(Some(part), data).unwrap();
    assert_eq!(m.snap(s1).unwrap().definition(), None);
    assert_eq!(m.snap(s2).unwrap().definition(), Some(part));
    m.snap_mut(s1)
        .unwrap()
        .set_position([1.0, 2.0, 3.0])
        .unwrap();
    m.snap_mut(s1).unwrap().set_normal([1.0, 0.0, 0.0]).unwrap();
    m.snap_mut(s1)
        .unwrap()
        .set_third_axis([0.0, 0.0, 1.0])
        .unwrap();
    m.snap_mut(s1).unwrap().set_x_axis([0.0, 1.0, 0.0]).unwrap();
    m.snap_mut(s1).unwrap().set_kind(1).unwrap();
    let r = m.snap(s1).unwrap();
    assert_eq!((r.position(), r.kind()), ([1.0, 2.0, 3.0], 1));

    let data = ProcedureData::default();
    assert_eq!(data.version, 1);
    let mut data = data;
    data.name = "copy".into();
    data.parameters = "n=2".into();
    let placed = m.add_definition("Q", DefinitionKind::Component).unwrap();
    let mut result = ProcedureResult::default();
    result.definition = Some(placed);
    result.transform = t(1.0);
    data.results = vec![result];
    let p = m.add_procedure(part, data).unwrap();
    assert!(m.procedure_kinds().iter().any(|k| k.name == "copy"));
    let kinds = m.procedure_kinds().len();
    let r = m.procedure(p).unwrap();
    assert_eq!(r.definition(), Some(part));
    assert_eq!(r.results().len(), 1);
    assert_eq!(r.results()[0].transform, t(1.0));
    m.procedure_mut(p).unwrap().set_version(2).unwrap();
    m.procedure_mut(p).unwrap().set_flags(3).unwrap();
    m.procedure_mut(p).unwrap().set_parameters("n=3").unwrap();
    m.procedure_mut(p).unwrap().set_results(Vec::new()).unwrap();
    m.procedure_mut(p).unwrap().set_name("copy").unwrap();
    let r = m.procedure(p).unwrap();
    assert_eq!((r.version(), r.flags(), r.parameters()), (2, 3, "n=3"));
    assert!(r.results().is_empty());
    assert_eq!(m.procedure_kinds().len(), kinds);
}

// persistent ids

fn every_id(m: &Model) -> Vec<u32> {
    let mut ids = Vec::new();
    let containers: Vec<Entities> = std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .collect();
    for c in containers {
        ids.extend(
            m.instances(c)
                .map(|i| m.instance(i).unwrap().persistent_id()),
        );
        ids.extend(m.images(c).map(|i| m.image(i).unwrap().persistent_id()));
        ids.extend(m.guides(c).map(|i| m.guide(i).unwrap().persistent_id()));
        ids.extend(
            m.guide_points(c)
                .map(|i| m.guide_point(i).unwrap().persistent_id()),
        );
        ids.extend(
            m.section_planes(c)
                .map(|i| m.section_plane(i).unwrap().persistent_id()),
        );
        ids.extend(
            m.polylines(c)
                .map(|i| m.polyline(i).unwrap().persistent_id()),
        );
        ids.extend(m.texts(c).map(|i| m.text(i).unwrap().persistent_id()));
        ids.extend(
            m.dimensions(c)
                .map(|i| m.dimension(i).unwrap().persistent_id()),
        );
    }
    ids.extend(m.snaps().map(|i| m.snap(i).unwrap().persistent_id()));
    ids
}

#[test]
fn every_new_entity_has_an_id_of_its_own() {
    let m = one_of_every_kind();
    let ids = every_id(&m);
    assert!(ids.iter().all(|&i| i != 0), "{ids:?}");
    assert_eq!(
        ids.iter().collect::<HashSet<_>>().len(),
        ids.len(),
        "{ids:?}"
    );

    // added to a read model, past the greatest id it holds
    let mut m = read("2017/house.skp");
    let max = every_id(&m).into_iter().max().unwrap();
    let p = m.add_guide_point(Entities::Root, [0.0; 3]).unwrap();
    assert!(m.guide_point(p).unwrap().persistent_id() > max);
}

#[test]
fn an_entity_named_by_the_api_has_an_id_afterwards() {
    let mut m = read("2016/annotation-order.skp");
    let i = std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .flat_map(|c| m.instances(c).collect::<Vec<_>>())
        .next()
        .unwrap();
    m.instance_mut(i).unwrap().set_name("named").unwrap();
    assert_ne!(m.instance(i).unwrap().persistent_id(), 0);
    let back = reread(&m, Release::R2017);
    assert!(back
        .walk(u64::MAX)
        .any(|v| back.instance(v.instance()).unwrap().name() == "named"));
}

fn pid_of(m: &Model, e: EntityId) -> u32 {
    match e {
        EntityId::Edge(id) => m.edge(id).unwrap().persistent_id(),
        EntityId::Face(id) => m.face(id).unwrap().persistent_id(),
        EntityId::Curve(id) => m.curve(id).unwrap().persistent_id(),
        EntityId::Instance(id) => m.instance(id).unwrap().persistent_id(),
        EntityId::Image(id) => m.image(id).unwrap().persistent_id(),
        EntityId::SectionPlane(id) => m.section_plane(id).unwrap().persistent_id(),
        other => panic!("{other:?}"),
    }
}

fn hidden_by(m: &Model, name: Option<&str>) -> Vec<EntityId> {
    m.scenes()
        .map(|s| m.scene(s).unwrap())
        .find(|r| name.map_or(!r.hidden_entities().is_empty(), |n| r.name() == n))
        .unwrap()
        .hidden_entities()
}

/// The two entities of `house-plus.skp` that hold the one id 5209: a face
/// of the model's own, which a scene hides, and an edge of a definition.
fn sharers(m: &Model) -> Vec<EntityId> {
    let two: Vec<EntityId> = std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .flat_map(|c| {
            let edges = m.edges(c).map(EntityId::Edge);
            edges
                .chain(m.faces(c).map(EntityId::Face))
                .collect::<Vec<_>>()
        })
        .filter(|&e| pid_of(m, e) == 5209)
        .collect();
    assert_eq!(two.len(), 2, "{two:?}");
    two
}

#[test]
fn an_entity_referred_to_by_id_gets_one_first() {
    let file = read("2017/house-plus.skp");
    let two = sharers(&file);
    let mut renewed = 0;
    for &x in &two {
        let mut m = file.clone();
        let s = m.add_scene("s").unwrap();
        m.scene_mut(s)
            .unwrap()
            .set_hidden_entities(Some(&[x]))
            .unwrap();
        let listed = m.scene(s).unwrap().hidden_entities();
        // The one the writers find by this id keeps it; the other is
        // given its own.
        if pid_of(&m, x) != 5209 {
            renewed += 1;
            assert_ne!(pid_of(&m, x), 0);
        }
        assert_eq!(listed, [x]);
        for release in BOTH {
            let back = reread(&m, release);
            let got = hidden_by(&back, Some("s"));
            assert_eq!(got.len(), 1, "{release}");
            assert_eq!(
                std::mem::discriminant(&got[0]),
                std::mem::discriminant(&x),
                "{release}"
            );
        }
    }
    assert_eq!(renewed, 1);
}

#[test]
fn hiding_one_more_entity_hides_every_one_listed() {
    let mut m = read("2017/house-plus.skp");
    let scene = m
        .scenes()
        .find(|&s| !m.scene(s).unwrap().hidden_entities().is_empty())
        .unwrap();
    let mut hidden = m.scene(scene).unwrap().hidden_entities();
    let two = sharers(&m);
    let other = two.iter().copied().find(|e| !hidden.contains(e)).unwrap();
    hidden.push(other);
    let listed: Vec<u32> = hidden.iter().map(|&e| pid_of(&m, e)).collect();
    let more = std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .flat_map(|c| m.faces(c).collect::<Vec<_>>())
        .map(EntityId::Face)
        .find(|&e| !listed.contains(&pid_of(&m, e)))
        .unwrap();
    hidden.push(more);
    m.scene_mut(scene)
        .unwrap()
        .set_hidden_entities(Some(&hidden))
        .unwrap();
    let ids = [pid_of(&m, two[0]), pid_of(&m, two[1])];
    assert_ne!(ids[0], ids[1]);
    assert!(ids.contains(&5209), "{ids:?}");
    let kinds = |list: &[EntityId]| {
        let mut out: Vec<String> = list
            .iter()
            .map(|e| format!("{e:?}").split('(').next().unwrap().to_string())
            .collect();
        out.sort();
        out
    };
    let name = m.scene(scene).unwrap().name().to_string();
    for release in BOTH {
        let back = reread(&m, release);
        let got = hidden_by(&back, Some(&name));
        assert_eq!(kinds(&got), kinds(&hidden), "{release}");
    }
}

/// A page that reads as saving the environment and naming none does save
/// it, so telling it not to is a change.
#[test]
fn a_page_with_no_environment_entry_can_be_told_not_to_save_it() {
    let mut m = read("2017/house-plus.skp");
    let s = m.scenes().next().unwrap();
    let r = m.scene(s).unwrap();
    assert_eq!((r.environment(), r.saves_environment()), (None, true));
    m.scene_mut(s).unwrap().set_environment(None).unwrap();
    let r = m.scene(s).unwrap();
    assert_eq!((r.environment(), r.saves_environment()), (None, false));
    assert!(!r.saved().has(SceneProperties::ENVIRONMENT));
}

// anchors and placements

/// Whether an anchor is a point, at `want`.
fn is_point_at(anchor: Anchor, want: [f64; 3]) -> bool {
    matches!(anchor, Anchor::Point(p) if (0..3).all(|k| (p[k] - want[k]).abs() < 1e-9))
}

#[test]
fn an_anchor_is_detached_when_its_placement_takes_another_definition() {
    let mut m = Model::new();
    let a = m.add_definition("A", DefinitionKind::Component).unwrap();
    let b = m.add_definition("B", DefinitionKind::Component).unwrap();
    m.add_edge(Entities::Definition(a), [1.0, 2.0, 0.0], [3.0, 2.0, 0.0])
        .unwrap();
    let v = m.vertices(Entities::Definition(a)).next().unwrap();
    let i = m.add_instance(Entities::Root, a, t(10.0)).unwrap();
    let anchor = Anchor::Vertex {
        entity: EntityId::Vertex(v),
        path: vec![i],
    };
    let text = m
        .add_text(Entities::Root, "x", anchor.clone(), TextData::default())
        .unwrap();
    let p = m.point(v).unwrap();
    let was = [p[0] + 10.0, p[1], p[2]];

    m.instance_mut(i).unwrap().set_definition(a).unwrap();
    assert_eq!(m.text(text).unwrap().anchor(), anchor);
    m.instance_mut(i).unwrap().set_definition(b).unwrap();
    let got = m.text(text).unwrap().anchor();
    assert!(is_point_at(got.clone(), was), "{got:?}");
    for release in BOTH {
        let back = reread(&m, release);
        let text = back.texts(Entities::Root).next().unwrap();
        let got = back.text(text).unwrap().anchor();
        assert!(is_point_at(got.clone(), was), "{release}: {got:?}");
    }
}

/// An edge of a container by the points of its ends.
fn ends_of(m: &Model, e: EntityId) -> Vec<[u64; 3]> {
    let EntityId::Edge(e) = e else {
        panic!("{e:?}");
    };
    let mut ends: Vec<_> = m
        .edge(e)
        .unwrap()
        .ends()
        .iter()
        .map(|&v| m.point(v).unwrap().map(f64::to_bits))
        .collect();
    ends.sort_unstable();
    ends
}

fn point_of(m: &Model, e: EntityId) -> [u64; 3] {
    let EntityId::Vertex(v) = e else {
        panic!("{e:?}");
    };
    m.point(v).unwrap().map(f64::to_bits)
}

#[test]
fn an_anchor_inside_a_placed_definition_reads_back_from_both_containers() {
    for placements in [1, 2] {
        let mut m = Model::new();
        let d = m.add_definition("D", DefinitionKind::Component).unwrap();
        let inside = Entities::Definition(d);
        m.add_face(
            inside,
            &[
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [10.0, 10.0, 0.0],
                [0.0, 10.0, 0.0],
            ],
            &[],
        )
        .unwrap();
        for n in 0..placements {
            m.add_instance(Entities::Root, d, t(20.0 * f64::from(n)))
                .unwrap();
        }
        let v: Vec<_> = m.vertices(inside).map(EntityId::Vertex).collect();
        let e: Vec<_> = m.edges(inside).map(EntityId::Edge).collect();
        let vertex = |entity| Anchor::Vertex {
            entity,
            path: Vec::new(),
        };
        m.add_text(
            inside,
            "mid",
            Anchor::EdgeMidpoint {
                entity: e[0],
                path: Vec::new(),
            },
            TextData::default(),
        )
        .unwrap();
        m.add_text(
            inside,
            "meet",
            Anchor::EdgesMeet {
                first: e[0],
                first_path: Vec::new(),
                second: e[1],
                second_path: Vec::new(),
                point: [10.0, 0.0, 0.0],
            },
            TextData::default(),
        )
        .unwrap();
        m.add_dimension(inside, vertex(v[0]), vertex(v[1]), DimensionData::default())
            .unwrap();
        m.add_dimension(
            inside,
            Anchor::EdgesMeet {
                first: e[0],
                first_path: Vec::new(),
                second: e[1],
                second_path: Vec::new(),
                point: [10.0, 0.0, 0.0],
            },
            vertex(v[3]),
            DimensionData::default(),
        )
        .unwrap();

        for release in BOTH {
            let back = reread(&m, release);
            let d = back.definitions().next().unwrap();
            let inside = Entities::Definition(d);
            let mut seen = 0;
            for x in back.texts(inside) {
                let r = back.text(x).unwrap();
                // The stream reader has never read the second entity of a
                // text's anchor, so where two edges meet is asserted on a
                // text in the archive container only.
                if r.content() == "meet" && release.container() == skpwright::Container::Stream {
                    seen += 1;
                    continue;
                }
                match r.anchor() {
                    Anchor::EdgeMidpoint { entity, path } if r.content() == "mid" => {
                        assert!(path.is_empty(), "{release}: {path:?}");
                        assert_eq!(ends_of(&back, entity), ends_of(&m, e[0]), "{release}");
                    }
                    Anchor::EdgesMeet {
                        first,
                        first_path,
                        second,
                        second_path,
                        point,
                    } if r.content() == "meet" => {
                        assert!(first_path.is_empty() && second_path.is_empty());
                        assert_eq!(ends_of(&back, first), ends_of(&m, e[0]), "{release}");
                        assert_eq!(ends_of(&back, second), ends_of(&m, e[1]), "{release}");
                        assert!(is_point_at(Anchor::Point(point), [10.0, 0.0, 0.0]));
                    }
                    other => panic!("{release} with {placements}: {other:?}"),
                }
                seen += 1;
            }
            assert_eq!(seen, 2, "{release}");
            let dimensions: Vec<_> = back.dimensions(inside).collect();
            assert_eq!(dimensions.len(), 2, "{release}");
            let r = back.dimension(dimensions[1]).unwrap();
            let Anchor::EdgesMeet {
                first,
                first_path,
                second,
                second_path,
                point,
            } = r.start()
            else {
                panic!("{release} with {placements}: {:?}", r.start());
            };
            assert!(first_path.is_empty() && second_path.is_empty());
            assert_eq!(ends_of(&back, first), ends_of(&m, e[0]), "{release}");
            assert_eq!(ends_of(&back, second), ends_of(&m, e[1]), "{release}");
            assert!(is_point_at(Anchor::Point(point), [10.0, 0.0, 0.0]));
            let r = back.dimension(dimensions[0]).unwrap();
            for (got, want) in [(r.start(), v[0]), (r.end(), v[1])] {
                let Anchor::Vertex { entity, path } = got else {
                    panic!("{release} with {placements}: {got:?}");
                };
                assert!(path.is_empty(), "{release}: {path:?}");
                assert_eq!(point_of(&back, entity), point_of(&m, want), "{release}");
            }
        }
    }
}

// what would make definitions place each other

fn files(m: &Model) -> Vec<Vec<u8>> {
    BOTH.iter()
        .map(|&r| {
            m.to_bytes(&options(r))
                .unwrap_or_else(|e| panic!("{r}: {e}"))
                .bytes
        })
        .collect()
}

/// The call is refused with `kind` and the model writes what it wrote.
fn refused<T>(
    m: &mut Model,
    kind: ErrorKind,
    call: impl FnOnce(&mut Model) -> Result<T, skpwright::Error>,
) {
    let before = files(m);
    let Err(err) = call(m) else {
        panic!("the call was accepted");
    };
    assert_eq!(err.kind(), kind, "{err}");
    assert!(files(m) == before, "the model changed");
}

fn placing(d: skpwright::DefinitionId) -> ProcedureData {
    let mut result = ProcedureResult::default();
    result.definition = Some(d);
    let mut data = ProcedureData::default();
    data.results = vec![result];
    data
}

#[test]
fn nothing_is_placed_in_an_image_definition() {
    let mut m = Model::new();
    let d = m.add_definition("D", DefinitionKind::Component).unwrap();
    let (image, _) = m
        .add_image(Entities::Definition(d), PNG.to_vec(), [5.0, 5.0], t(0.0))
        .unwrap();
    let other = m.add_definition("O", DefinitionKind::Component).unwrap();
    m.add_instance(Entities::Root, other, t(0.0)).unwrap();
    let inside = Entities::Definition(image);
    let no = ErrorKind::InvalidInput;
    refused(&mut m, no, |m| m.add_instance(inside, d, t(0.0)));
    refused(&mut m, no, |m| m.add_group(inside, "g", t(0.0)));
    refused(&mut m, no, |m| m.add_edge(inside, [0.0; 3], [1.0; 3]));
    refused(&mut m, no, |m| m.add_guide_point(inside, [0.0; 3]));
    refused(&mut m, no, |m| {
        m.add_image(inside, PNG.to_vec(), [5.0, 5.0], t(0.0))
    });
    refused(&mut m, no, |m| {
        m.add_text(inside, "t", Anchor::None, TextData::default())
    });
}

#[test]
fn a_procedure_result_cannot_close_a_cycle() {
    let no = ErrorKind::InvalidModel;
    let two = |m: &mut Model| {
        let d = m.add_definition("D", DefinitionKind::Component).unwrap();
        let e = m.add_definition("E", DefinitionKind::Component).unwrap();
        (d, e)
    };

    // the placement first
    let mut m = Model::new();
    let (d, e) = two(&mut m);
    m.add_instance(Entities::Definition(e), d, t(0.0)).unwrap();
    refused(&mut m, no, |m| m.add_procedure(d, placing(e)));
    let p = m.add_procedure(d, ProcedureData::default()).unwrap();
    refused(&mut m, no, |m| {
        m.procedure_mut(p).unwrap().set_results(placing(e).results)
    });

    // the result first
    let mut m = Model::new();
    let (d, e) = two(&mut m);
    m.add_procedure(d, placing(e)).unwrap();
    refused(&mut m, no, |m| {
        m.add_instance(Entities::Definition(e), d, t(0.0))
    });
}

#[test]
fn a_procedure_cannot_place_its_own_definition() {
    let no = ErrorKind::InvalidModel;
    let mut m = Model::new();
    let d = m.add_definition("D", DefinitionKind::Component).unwrap();
    refused(&mut m, no, |m| m.add_procedure(d, placing(d)));
    let p = m.add_procedure(d, ProcedureData::default()).unwrap();
    refused(&mut m, no, |m| {
        m.procedure_mut(p).unwrap().set_results(placing(d).results)
    });
}

// what the same calls write

#[test]
fn two_models_built_by_the_same_calls_write_the_same_bytes() {
    let (a, b) = (one_of_every_kind(), one_of_every_kind());
    assert!(files(&a) == files(&b));
}

#[test]
fn a_built_placement_has_no_identifier_to_lose() {
    let mut m = Model::new();
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    m.add_guide_point(Entities::Definition(part), [1.0; 3])
        .unwrap();
    let i = m.add_instance(Entities::Root, part, t(0.0)).unwrap();
    let (_, g) = m.add_group(Entities::Root, "g", t(1.0)).unwrap();
    for i in [i, g] {
        assert_eq!(m.instance(i).unwrap().guid(), "");
    }
    let written = m.to_bytes(&options(Release::R2013)).unwrap();
    for note in written.notes {
        assert!(
            !note.message().contains("instance identifiers"),
            "{}",
            note.message()
        );
    }
}

/// The settings of a model's one style, as read after a write.
fn style_read_back(m: &Model, release: Release) -> RenderingOptions {
    let back = reread(m, release);
    let s = back.styles().next().unwrap();
    back.style(s).unwrap().settings().clone()
}

/// An option a style leaves unset is written as the container's default, so
/// those are not compared.
#[test]
fn a_style_with_all_zero_settings_reads_the_same_from_both_containers() {
    let mut m = Model::new();
    m.add_style("zero", RenderingOptions::default()).unwrap();
    let read: Vec<RenderingOptions> = BOTH
        .iter()
        .map(|&r| {
            let mut got = style_read_back(&m, r);
            got.section_fill = None;
            got.section_fill_color = None;
            got.horizon_color = None;
            got.default_section_fill_style = None;
            got.ambient_occlusion = None;
            got.ambient_occlusion_distance = None;
            got.ambient_occlusion_intensity = None;
            got.ambient_occlusion_color_enabled = None;
            got.ambient_occlusion_color = None;
            got.ambient_occlusion_multiplier = None;
            got
        })
        .collect();
    assert_eq!(read[0], read[1]);
}

#[test]
fn an_option_a_style_sets_reads_back_wherever_it_is_held() {
    let mut ro = RenderingOptions::default();
    ro.section_fill = Some(true);
    ro.section_fill_color = Some([10, 20, 30, 255]);
    ro.horizon_color = Some([40, 50, 60, 255]);
    ro.ambient_occlusion = Some(true);
    ro.ambient_occlusion_distance = Some(12.5);
    ro.ambient_occlusion_intensity = Some(0.5);
    ro.ambient_occlusion_color_enabled = Some(true);
    ro.ambient_occlusion_color = Some([1, 2, 3, 255]);
    ro.ambient_occlusion_multiplier = Some(2.0);
    let mut m = Model::new();
    m.add_style("set", ro.clone()).unwrap();

    macro_rules! check {
        ($release:expr, $must:expr, $($field:ident),+) => {{
            let got = style_read_back(&m, $release);
            $(
                if $must || got.$field.is_some() {
                    assert_eq!(got.$field, ro.$field, "{} at {}", stringify!($field), $release);
                }
            )+
        }};
    }
    check!(
        Release::LATEST,
        true,
        section_fill,
        section_fill_color,
        horizon_color,
        ambient_occlusion,
        ambient_occlusion_distance,
        ambient_occlusion_intensity,
        ambient_occlusion_color_enabled,
        ambient_occlusion_color,
        ambient_occlusion_multiplier
    );
    check!(
        Release::R2017,
        true,
        section_fill,
        section_fill_color,
        horizon_color
    );
    check!(
        Release::R2017,
        false,
        ambient_occlusion,
        ambient_occlusion_distance,
        ambient_occlusion_intensity,
        ambient_occlusion_color_enabled,
        ambient_occlusion_color,
        ambient_occlusion_multiplier
    );
}

/// The default section fill style belongs to the model's display settings,
/// which the archive container holds with it on.
#[test]
fn the_models_display_settings_hold_the_default_section_fill_style() {
    let mut ro = RenderingOptions::sketchup_default();
    ro.default_section_fill_style = Some(true);
    let mut m = Model::new();
    m.set_rendering(Some(ro)).unwrap();
    let back = reread(&m, Release::LATEST);
    assert_eq!(
        back.rendering().unwrap().default_section_fill_style,
        Some(true)
    );
}

/// A named style takes the setting on. No 2027 file has a style that
/// holds it on: the archive writer writes it off and says so. A stream
/// file keeps it.
#[test]
fn a_named_style_accepts_the_default_section_fill_style_on() {
    let mut on = RenderingOptions::sketchup_default();
    on.default_section_fill_style = Some(true);
    let mut added = Model::new();
    let id = added.add_style("on", on.clone()).unwrap();
    assert_eq!(added.style(id).unwrap().settings(), &on);
    let mut set = Model::new();
    let off = set
        .add_style("s", RenderingOptions::sketchup_default())
        .unwrap();
    set.style_mut(off)
        .unwrap()
        .set_settings(on.clone())
        .unwrap();
    assert_eq!(set.style(off).unwrap().settings(), &on);
    for m in [&added, &set] {
        let stream = m.to_bytes(&options(Release::R2017)).unwrap();
        let back = Model::parse(&stream.bytes).unwrap();
        let style = back.styles().next().unwrap();
        assert_eq!(
            back.style(style)
                .unwrap()
                .settings()
                .default_section_fill_style,
            Some(true)
        );
        assert_eq!(repack(&stream.bytes).unwrap(), stream.bytes);
        let written = m.to_bytes(&options(Release::LATEST)).unwrap();
        assert!(
            written
                .notes
                .iter()
                .any(|n| n.message().contains("default section fill")),
            "{:?}",
            written.notes
        );
        let back = Model::parse(&written.bytes).unwrap();
        let style = back.styles().next().unwrap();
        assert_ne!(
            back.style(style)
                .unwrap()
                .settings()
                .default_section_fill_style,
            Some(true)
        );
    }
}

// scenes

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

#[test]
fn each_scene_setter_keeps_the_bit_and_its_part_together() {
    let mut m = Model::new();
    let s = m.add_scene("Scene 1").unwrap();
    let r = m.scene(s).unwrap();
    assert_eq!(r.saved().0, 0);
    assert!(r.in_animation());
    assert_eq!((r.camera(), r.style(), r.axes()), (None, None, None));
    assert!(r.rendering().is_none() && r.shadows().is_none());
    assert!(r.page_extras().is_none() && r.environment().is_none());
    assert!(!r.saves_environment());
    assert!(!r.saved().has(SceneProperties::ENVIRONMENT));
    assert!(!m.features_used().contains(&Feature::PageEnvironments));
    let has = |m: &Model, bit: u32| m.scene(s).unwrap().saved().has(bit);

    m.scene_mut(s)
        .unwrap()
        .set_camera(Some(some_camera()))
        .unwrap();
    assert!(has(&m, SceneProperties::CAMERA));
    assert_eq!(m.scene(s).unwrap().camera(), Some(some_camera()));
    m.scene_mut(s).unwrap().set_camera(None).unwrap();
    assert!(!has(&m, SceneProperties::CAMERA));
    assert_eq!(m.scene(s).unwrap().camera(), None);

    m.scene_mut(s)
        .unwrap()
        .set_shadows(Some(ShadowInfo::default()))
        .unwrap();
    m.scene_mut(s).unwrap().set_axes(Some(some_axes())).unwrap();
    assert!(has(&m, SceneProperties::SHADOWS) && has(&m, SceneProperties::AXES));
    assert_eq!(m.scene(s).unwrap().axes(), Some(some_axes()));
    m.scene_mut(s).unwrap().set_shadows(None).unwrap();
    m.scene_mut(s).unwrap().set_axes(None).unwrap();
    assert_eq!(m.scene(s).unwrap().saved().0, 0);
    assert!(m.scene(s).unwrap().shadows().is_none());

    let ro = RenderingOptions::sketchup_default();
    let mut own = ro.clone();
    own.xray = !own.xray;
    m.scene_mut(s)
        .unwrap()
        .set_rendering(Some(own.clone()))
        .unwrap();
    assert!(has(&m, SceneProperties::STYLE_AND_FOG));
    let style = m.add_style("Look", ro.clone()).unwrap();
    m.scene_mut(s).unwrap().set_style(Some(style)).unwrap();
    let r = m.scene(s).unwrap();
    assert_eq!((r.style(), r.style_name()), (Some(style), "Look"));
    assert_eq!(r.rendering(), Some(&own), "the rendering part is kept");
    m.scene_mut(s).unwrap().set_style(None).unwrap();
    let r = m.scene(s).unwrap();
    assert_eq!((r.style(), r.style_name()), (None, ""));
    assert!(r.rendering().is_some() && has(&m, SceneProperties::STYLE_AND_FOG));
    m.scene_mut(s).unwrap().set_style(Some(style)).unwrap();
    m.scene_mut(s).unwrap().set_rendering(None).unwrap();
    let r = m.scene(s).unwrap();
    assert!(r.rendering().is_none());
    assert_eq!((r.style(), r.style_name()), (None, ""));
    assert!(!has(&m, SceneProperties::STYLE_AND_FOG));
    // a style alone brings the style's settings with it
    m.scene_mut(s).unwrap().set_style(Some(style)).unwrap();
    assert_eq!(m.scene(s).unwrap().rendering(), Some(&ro));
    assert!(has(&m, SceneProperties::STYLE_AND_FOG));

    let hidden = [
        SceneProperties::HIDDEN_GEOMETRY,
        SceneProperties::HIDDEN_GEOMETRY_2,
        SceneProperties::HIDDEN_OBJECTS,
    ];
    let p = m.add_guide_point(Entities::Root, [0.0; 3]).unwrap();
    m.scene_mut(s)
        .unwrap()
        .set_hidden_entities(Some(&[EntityId::GuidePoint(p)]))
        .unwrap();
    assert!(hidden.iter().all(|&b| has(&m, b)));
    assert_eq!(
        m.scene(s).unwrap().hidden_entities(),
        [EntityId::GuidePoint(p)]
    );
    // a vertex is not something a scene hides
    m.add_edge(Entities::Root, [0.0; 3], [1.0, 0.0, 0.0])
        .unwrap();
    let v = m.vertices(Entities::Root).next().unwrap();
    let err = m
        .scene_mut(s)
        .unwrap()
        .set_hidden_entities(Some(&[EntityId::GuidePoint(p), EntityId::Vertex(v)]))
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(
        m.scene(s).unwrap().hidden_entities(),
        [EntityId::GuidePoint(p)]
    );
    m.scene_mut(s)
        .unwrap()
        .set_hidden_entities(Some(&[]))
        .unwrap();
    assert!(hidden.iter().all(|&b| has(&m, b)));
    assert!(m.scene(s).unwrap().hidden_entities().is_empty());
    m.scene_mut(s).unwrap().set_hidden_entities(None).unwrap();
    assert!(!hidden.iter().any(|&b| has(&m, b)));

    let folder = m.add_layer_folder("F", None).unwrap();
    let walls = m.add_layer("Walls").unwrap();
    let err = m
        .scene_mut(s)
        .unwrap()
        .set_hidden_folders(&[folder])
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    m.scene_mut(s)
        .unwrap()
        .set_hidden_layers(Some(&[walls]))
        .unwrap();
    assert!(has(&m, SceneProperties::VISIBLE_LAYERS));
    assert_eq!(m.scene(s).unwrap().hidden_layers(), [walls]);
    m.scene_mut(s)
        .unwrap()
        .set_hidden_folders(&[folder])
        .unwrap();
    assert_eq!(
        m.scene(s)
            .unwrap()
            .page_extras()
            .unwrap()
            .hidden_layer_folders,
        [folder]
    );
    m.scene_mut(s).unwrap().set_hidden_layers(None).unwrap();
    assert!(!has(&m, SceneProperties::VISIBLE_LAYERS));
    assert!(m.scene(s).unwrap().hidden_layers().is_empty());
    assert!(m
        .scene(s)
        .unwrap()
        .page_extras()
        .is_none_or(|x| x.hidden_layer_folders.is_empty()));

    let plane = m
        .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, 0.0])
        .unwrap();
    m.scene_mut(s)
        .unwrap()
        .set_active_section_planes(Some(&[plane]))
        .unwrap();
    assert!(has(&m, SceneProperties::ACTIVE_SECTION_PLANES));
    assert_eq!(m.scene(s).unwrap().active_section_planes(), [plane]);
    m.scene_mut(s)
        .unwrap()
        .set_active_section_planes(None)
        .unwrap();
    assert!(!has(&m, SceneProperties::ACTIVE_SECTION_PLANES));
    assert!(m.scene(s).unwrap().active_section_planes().is_empty());

    let env = m.add_environment(Environment::default()).unwrap();
    m.scene_mut(s).unwrap().set_environment(Some(env)).unwrap();
    assert!(has(&m, SceneProperties::ENVIRONMENT));
    let r = m.scene(s).unwrap();
    assert_eq!((r.environment(), r.saves_environment()), (Some(env), true));
    let back = reread(&m, Release::LATEST);
    let r = back.scene(back.scenes().next().unwrap()).unwrap();
    assert!(r.environment().is_some() && r.saves_environment());
    assert!(r.saved().has(SceneProperties::ENVIRONMENT));
    m.scene_mut(s).unwrap().set_environment(None).unwrap();
    assert!(!has(&m, SceneProperties::ENVIRONMENT));
    let r = m.scene(s).unwrap();
    assert_eq!((r.environment(), r.saves_environment()), (None, false));
    let back = reread(&m, Release::LATEST);
    let r = back.scene(back.scenes().next().unwrap()).unwrap();
    assert_eq!((r.environment(), r.saves_environment()), (None, false));
    assert!(!r.saved().has(SceneProperties::ENVIRONMENT));

    // nor does a new scene come to save it by being written
    let mut fresh = Model::new();
    fresh.add_scene("s").unwrap();
    assert!(!fresh.features_used().contains(&Feature::PageEnvironments));
    let back = reread(&fresh, Release::LATEST);
    let r = back.scene(back.scenes().next().unwrap()).unwrap();
    assert!(!r.saves_environment());
    assert!(!r.saved().has(SceneProperties::ENVIRONMENT));
}

#[test]
fn the_other_scene_setters() {
    let mut m = Model::new();
    let s = m.add_scene("a").unwrap();
    let mut photo = skpwright::MatchPhoto::default();
    photo.path = "p.png".into();
    photo.image = PNG.to_vec();
    photo.width = 1;
    photo.height = 1;
    m.scene_mut(s).unwrap().set_name("b").unwrap();
    m.scene_mut(s).unwrap().set_description("d").unwrap();
    m.scene_mut(s).unwrap().set_in_animation(false).unwrap();
    m.scene_mut(s)
        .unwrap()
        .set_thumbnail(Some(PNG.to_vec()))
        .unwrap();
    m.scene_mut(s)
        .unwrap()
        .set_match_photo(Some(photo.clone()))
        .unwrap();
    m.scene_mut(s)
        .unwrap()
        .set_display_name(Some("Shown"))
        .unwrap();
    m.scene_mut(s).unwrap().set_transition_s(Some(2.5)).unwrap();
    m.scene_mut(s).unwrap().set_delay_s(Some(1.5)).unwrap();
    let r = m.scene(s).unwrap();
    assert_eq!(
        (r.name(), r.description(), r.in_animation()),
        ("b", "d", false)
    );
    assert_eq!(r.thumbnail(), Some(&PNG[..]));
    assert_eq!(r.match_photo(), Some(&photo));
    let x = r.page_extras().unwrap();
    assert_eq!(x.display_name.as_deref(), Some("Shown"));
    assert_eq!((x.transition_s, x.delay_s), (Some(2.5), Some(1.5)));
    assert_eq!(r.saved().0, 0);
}

// styles

#[test]
fn a_style_rename_is_followed_by_the_scenes_that_hold_it() {
    let mut m = Model::new();
    let ro = RenderingOptions::sketchup_default();
    let a = m.add_style("A", ro.clone()).unwrap();
    let b = m.add_style("B", ro.clone()).unwrap();
    assert_eq!(m.style(a).unwrap().guid(), "");
    let s = m.add_scene("s").unwrap();
    let other = m.add_scene("o").unwrap();
    m.scene_mut(s).unwrap().set_style(Some(a)).unwrap();
    m.scene_mut(other).unwrap().set_style(Some(b)).unwrap();
    m.style_mut(a).unwrap().set_name("B").unwrap();
    assert_eq!(m.style(a).unwrap().name(), "B#1");
    assert_eq!(m.scene(s).unwrap().style_name(), "B#1");
    assert_eq!(m.scene(s).unwrap().style(), Some(a));
    assert_eq!(m.scene(other).unwrap().style_name(), "B");

    let mut settings = ro.clone();
    settings.xray = !settings.xray;
    m.style_mut(a).unwrap().set_description("d").unwrap();
    m.style_mut(a)
        .unwrap()
        .set_settings(settings.clone())
        .unwrap();
    m.style_mut(a)
        .unwrap()
        .set_watermarks(vec![Watermark::default()])
        .unwrap();
    m.style_mut(a)
        .unwrap()
        .set_strokes(Some(Default::default()))
        .unwrap();
    m.style_mut(a).unwrap().set_items(Vec::new()).unwrap();
    let r = m.style(a).unwrap();
    assert_eq!(r.description(), "d");
    assert_eq!(*r.settings(), settings);
    assert_eq!(r.watermarks().len(), 1);
    assert!(r.strokes().is_some() && r.items().is_empty());
    assert_eq!(m.watermarks().count(), 0, "the style's list is its own");
}

#[test]
fn adding_a_style_does_not_make_it_active() {
    let mut m = Model::new();
    assert_eq!(m.active_style(), None);
    let ro = RenderingOptions::sketchup_default();
    let a = m.add_style("a", ro.clone()).unwrap();
    // none is stored: the first style, which is what the writers write
    assert_eq!(m.active_style(), Some(a));
    let b = m.add_style("b", ro).unwrap();
    assert_eq!(m.active_style(), Some(a));
    m.set_active_style(Some(b)).unwrap();
    assert_eq!(m.active_style(), Some(b));
    m.set_active_style(None).unwrap();
    assert_eq!(m.active_style(), Some(a));
}

#[test]
fn the_current_style_record_follows_a_rename_of_the_active_style() {
    // vacuous for a file with no record of the `<name>_1` form
    for rel in [
        "2027/j-attr-style.skp",
        "2027/n-attr-style-entry.skp",
        "2027/n-style-edge-colour.skp",
        "2027/n-style-edge-colour-updated.skp",
        "2025/genuine_scenes_2025.skp",
    ] {
        let mut m = read(rel);
        let Some(active) = m.active_style() else {
            continue;
        };
        let old = m.style(active).unwrap().name().to_string();
        let held = m.current_style().map(|c| c.name.clone());
        m.style_mut(active).unwrap().set_name("Renamed").unwrap();
        let now = m.current_style().map(|c| c.name.clone());
        if held == Some(format!("{old}_1")) {
            assert_eq!(now.as_deref(), Some("Renamed_1"), "{rel}");
        } else {
            assert_eq!(now, held, "{rel}");
        }
    }
}

// model-level setters

#[test]
fn the_model_level_setters() {
    let mut m = Model::new();
    m.set_camera(Some(some_camera())).unwrap();
    assert_eq!(m.camera(), Some(some_camera()));
    m.set_axes(Some(some_axes())).unwrap();
    assert_eq!(m.axes(), Some(some_axes()));
    let ro = RenderingOptions::sketchup_default();
    m.set_rendering(Some(ro.clone())).unwrap();
    assert_eq!(m.rendering(), Some(&ro));
    m.set_shadows(Some(ShadowInfo::default())).unwrap();
    assert_eq!(m.shadows(), Some(&ShadowInfo::default()));
    let units = Units::sketchup_default();
    m.set_units(units.clone()).unwrap();
    assert_eq!(*m.units(), units);
    let mut animation = Animation::default();
    animation.transitions = true;
    animation.transition_s = 4.0;
    m.set_animation(animation.clone()).unwrap();
    assert_eq!(*m.animation(), animation);

    let s = m.add_scene("s").unwrap();
    m.set_selected_scene(Some(s)).unwrap();
    assert_eq!(m.selected_scene(), Some(s));
    let y = m.add_style("y", ro).unwrap();
    m.set_active_style(Some(y)).unwrap();
    assert_eq!(m.active_style(), Some(y));
    let l = m.add_layer("L").unwrap();
    m.set_active_layer(l).unwrap();
    assert_eq!(m.active_layer(), l);
    let c = m.add_material("c", Color::new(0, 0, 0, 255)).unwrap();
    m.set_current_material(Some(c)).unwrap();
    assert_eq!(m.current_material(), Some(c));
    m.set_current_material(None).unwrap();
    assert_eq!(m.current_material(), None);

    let mut crs = Crs::default();
    crs.name = "crs".into();
    m.set_coordinate_reference(Some(crs.clone())).unwrap();
    assert_eq!(m.coordinate_reference(), Some(&crs));
    m.set_anti_aliased_textures(Some(false)).unwrap();
    assert_eq!(m.anti_aliased_textures(), Some(false));
    m.set_render_hatch(Some(RenderHatch::default())).unwrap();
    assert_eq!(m.render_hatch(), Some(&RenderHatch::default()));

    let font = m.add_font(FontData::default()).unwrap();
    let mut text = TextDefaults::default();
    text.font = Some(font);
    text.screen_font = Some(font);
    text.leader_text_color = Color::new(1, 2, 3, 255);
    m.set_text_defaults(Some(text.clone())).unwrap();
    assert_eq!(m.text_defaults(), Some(text));
    let mut dim = DimensionDefaults::default();
    dim.font = Some(font);
    dim.color = Color::new(4, 5, 6, 255);
    m.set_dimension_defaults(Some(dim.clone())).unwrap();
    assert_eq!(m.dimension_defaults(), Some(dim));

    m.set_thumbnail(Some(PNG.to_vec())).unwrap();
    m.set_preview(Some(PNG2.to_vec())).unwrap();
    assert_eq!(m.thumbnail(), Some(&PNG[..]));
    assert_eq!(m.preview(), Some(&PNG2[..]));
}

#[test]
fn the_json_of_an_edited_model_shows_the_edit() {
    let mut m = read("2017/box.skp");
    let before = m.to_json();
    m.add_layer("Walls-7f3a").unwrap();
    let after = m.to_json();
    assert_ne!(before, after);
    assert!(after.contains("Walls-7f3a"));
    let mut n = Model::new();
    n.add_material("Mat-91c2", Color::new(1, 2, 3, 255))
        .unwrap();
    n.add_guide_point(Entities::Root, [0.0; 3]).unwrap();
    assert!(n.to_json().contains("Mat-91c2"));
    let _: String = n.mesh_json();
}

// attribute dictionaries

fn dictionary(name: &str, value: i32) -> Dictionary {
    let mut d = Dictionary::new(name);
    d.entries.push(("k".into(), Value::Int(value)));
    let mut child = Dictionary::new("child");
    child.entries.push(("s".into(), Value::Text("x".into())));
    d.children.push(child);
    d
}

#[test]
fn set_attributes_replaces_the_dictionaries_of_an_owner() {
    let mut m = Model::new();
    let l = m.add_layer("L").unwrap();
    let owner = OwnerId::from(l);
    assert!(m.attributes(owner).is_empty());
    m.set_attributes(owner, vec![dictionary("a", 1), dictionary("b", 2)])
        .unwrap();
    let names: Vec<_> = m
        .attributes(owner)
        .iter()
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
    m.set_attributes(owner, vec![dictionary("c", 3)]).unwrap();
    assert_eq!(m.attributes(owner), [&dictionary("c", 3)]);
    m.set_attributes(owner, Vec::new()).unwrap();
    assert!(m.attributes(owner).is_empty());

    m.set_attributes(OwnerId::Model, vec![dictionary("m", 4)])
        .unwrap();
    for release in BOTH {
        let back = reread(&m, release);
        assert!(back
            .attributes(OwnerId::Model)
            .iter()
            .any(|d| **d == dictionary("m", 4)));
    }
}

fn geo() -> GeoLocation {
    let mut g = GeoLocation::default();
    g.latitude = 41.5;
    g.longitude = -100.25;
    g.north_angle = 3.0;
    g.model_translation = [1.0, 2.0];
    g.uses_georeferencing = true;
    g
}

#[test]
fn a_geo_location_is_written_and_read_in_both_containers() {
    let mut m = Model::new();
    assert_eq!(m.geo_location(), None);
    m.set_geo_location(Some(geo())).unwrap();
    assert_eq!(m.geo_location(), Some(geo()));
    for release in BOTH {
        assert_eq!(reread(&m, release).geo_location(), Some(geo()), "{release}");
    }
    m.set_geo_location(None).unwrap();
    assert_eq!(m.geo_location(), None);
    for release in BOTH {
        assert_eq!(reread(&m, release).geo_location(), None, "{release}");
    }
}

#[test]
fn a_geo_location_stays_when_dictionaries_are_set() {
    let mut m = Model::new();
    let l = m.add_layer("L").unwrap();
    m.set_geo_location(Some(geo())).unwrap();
    for owner in [OwnerId::from(l), OwnerId::Model] {
        m.set_attributes(owner, vec![dictionary("mine", 1)])
            .unwrap();
        assert_eq!(m.geo_location(), Some(geo()));
        for release in BOTH {
            assert_eq!(reread(&m, release).geo_location(), Some(geo()), "{release}");
        }
    }
    let mut moved = geo();
    moved.latitude = -10.0;
    m.set_geo_location(Some(moved.clone())).unwrap();
    assert!(m
        .attributes(OwnerId::Model)
        .iter()
        .any(|d| d.name == "mine"));
    assert_eq!(reread(&m, Release::LATEST).geo_location(), Some(moved));
    m.set_geo_location(None).unwrap();
    assert!(!m
        .attributes(OwnerId::Model)
        .iter()
        .any(|d| d.name == "GeoReference"));
}

// a setter given what the getter returns changes nothing

#[test]
fn setting_every_value_read_changes_no_byte() {
    for rel in [
        "2017/feature-pack.skp",
        "2017/annotation-order.skp",
        "2017/house-plus.skp",
        "2017/attributes.skp",
        "2017/style-sketchy.skp",
        "2017/match-photo.skp",
        "2016/annotation-order.skp",
        "2027/g-page-folders.skp",
        "2027/g-env.skp",
        "2027/h-snap.skp",
        "2027/proc-solid-union.skp",
        "2025/genuine_scenes_2025.skp",
        "2021/battery_door.skp",
        "third-party/theater-2026.skp",
    ] {
        let original = read(rel);
        let release = original.release().unwrap_or(Release::LATEST);
        let mut m = original.clone();
        set_everything_back(&mut m);
        let want = original.to_bytes(&options(release)).map(|w| w.bytes);
        let got = m.to_bytes(&options(release)).map(|w| w.bytes);
        match (want, got) {
            (Ok(a), Ok(b)) => assert!(a == b, "{rel}: the bytes differ"),
            (a, b) => assert_eq!(a.is_ok(), b.is_ok(), "{rel}"),
        }
        assert_eq!(original.to_json(), m.to_json(), "{rel}");
    }
}

/// Every setter of this package, each given what its getter returns.
fn set_everything_back(m: &mut Model) {
    macro_rules! back {
        ($get:ident, $get_mut:ident, $id:expr, $($getter:ident => $setter:ident),+) => {
            $({
                let v = m.$get($id).unwrap().$getter().to_owned();
                m.$get_mut($id).unwrap().$setter(v).unwrap();
            })+
        };
    }
    macro_rules! back_ref {
        ($get:ident, $get_mut:ident, $id:expr, $($getter:ident => $setter:ident),+) => {
            $({
                let v = m.$get($id).unwrap().$getter().to_owned();
                m.$get_mut($id).unwrap().$setter(&v).unwrap();
            })+
        };
    }
    for id in m.materials().collect::<Vec<_>>() {
        back_ref!(material, material_mut, id, name => set_name);
        back!(material, material_mut, id, color => set_color, opacity => set_opacity,
            colorize_type => set_colorize_type, hatch => set_hatch);
        let pbr = m.material(id).unwrap().pbr().cloned();
        m.material_mut(id).unwrap().set_pbr(pbr).unwrap();
        let texture = m
            .material(id)
            .unwrap()
            .texture()
            .map(|t| (t.image().to_vec(), t.size(), t.file_name().to_string()));
        match texture {
            Some((image, size, file)) => {
                m.material_mut(id).unwrap().set_size(size).unwrap();
                m.material_mut(id).unwrap().set_file_name(&file).unwrap();
                m.material_mut(id)
                    .unwrap()
                    .set_texture(Some((image, size)))
                    .unwrap();
            }
            None => m.material_mut(id).unwrap().set_texture(None).unwrap(),
        }
    }
    for id in m.layers().collect::<Vec<_>>() {
        back_ref!(layer, layer_mut, id, name => set_name);
        back!(layer, layer_mut, id, visible => set_visible, color => set_color,
            line_style => set_line_style, page_behavior => set_page_behavior,
            folder => set_folder);
    }
    for id in m.layer_folders().collect::<Vec<_>>() {
        back_ref!(layer_folder, layer_folder_mut, id, name => set_name);
        back!(layer_folder, layer_folder_mut, id, hidden => set_hidden,
            hidden_on_new_pages => set_hidden_on_new_pages);
    }
    for id in m.definitions().collect::<Vec<_>>() {
        back_ref!(definition, definition_mut, id, name => set_name,
            description => set_description, source_path => set_source_path);
        back!(definition, definition_mut, id, behavior => set_behavior,
            timestamp => set_timestamp, thumbnail_camera => set_thumbnail_camera);
        let thumb = m.definition(id).unwrap().thumbnail().map(<[u8]>::to_vec);
        m.definition_mut(id).unwrap().set_thumbnail(thumb).unwrap();
    }
    let containers: Vec<Entities> = std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .collect();
    for c in containers {
        for id in m.instances(c).collect::<Vec<InstanceId>>() {
            back_ref!(instance, instance_mut, id, name => set_name);
            back!(instance, instance_mut, id, transform => set_transform,
                material => set_material, hidden => set_hidden, layer => set_layer,
                casts_shadows => set_casts_shadows,
                receives_shadows => set_receives_shadows, locked => set_locked,
                hatch => set_hatch);
            if let Some(d) = m.instance(id).unwrap().definition() {
                m.instance_mut(id).unwrap().set_definition(d).unwrap();
            }
        }
        for id in m.images(c).collect::<Vec<_>>() {
            back!(image, image_mut, id, transform => set_transform, hidden => set_hidden,
                layer => set_layer, casts_shadows => set_casts_shadows,
                receives_shadows => set_receives_shadows);
        }
        for id in m.section_planes(c).collect::<Vec<_>>() {
            back_ref!(section_plane, section_plane_mut, id, name => set_name,
                symbol => set_symbol);
            back!(section_plane, section_plane_mut, id, plane => set_plane,
                hatch => set_hatch, hidden => set_hidden, layer => set_layer,
                material => set_material, casts_shadows => set_casts_shadows,
                receives_shadows => set_receives_shadows);
        }
        for id in m.guide_points(c).collect::<Vec<_>>() {
            back!(guide_point, guide_point_mut, id, point => set_point,
                anchor => set_anchor, hidden => set_hidden, layer => set_layer,
                material => set_material, casts_shadows => set_casts_shadows,
                receives_shadows => set_receives_shadows);
        }
        for id in m.polylines(c).collect::<Vec<_>>() {
            back_ref!(polyline, polyline_mut, id, points => set_points);
            back!(polyline, polyline_mut, id, hidden => set_hidden, layer => set_layer,
                material => set_material, casts_shadows => set_casts_shadows,
                receives_shadows => set_receives_shadows);
        }
        for id in m.guides(c).collect::<Vec<_>>() {
            back!(guide, guide_mut, id, point => set_point, direction => set_direction,
                bounds => set_bounds, stipple => set_stipple, hidden => set_hidden,
                layer => set_layer, material => set_material,
                casts_shadows => set_casts_shadows,
                receives_shadows => set_receives_shadows);
        }
        for id in m.texts(c).collect::<Vec<_>>() {
            back_ref!(text, text_mut, id, content => set_content);
            back!(text, text_mut, id, screen_position => set_screen_position,
                anchor => set_anchor, leader => set_leader,
                leader_offset => set_leader_offset, arrow => set_arrow, font => set_font,
                view_direction => set_view_direction, leader_hidden => set_leader_hidden,
                hidden => set_hidden, layer => set_layer, material => set_material,
                casts_shadows => set_casts_shadows,
                receives_shadows => set_receives_shadows);
        }
        for id in m.dimensions(c).collect::<Vec<_>>() {
            back_ref!(dimension, dimension_mut, id, text_override => set_text_override);
            back!(dimension, dimension_mut, id, start => set_start, end => set_end,
                normal => set_normal, x_axis => set_x_axis, offset => set_offset,
                text_position => set_text_position, aligned => set_aligned,
                font => set_font, arrow => set_arrow, variant => set_variant,
                hidden => set_hidden, layer => set_layer, material => set_material,
                casts_shadows => set_casts_shadows,
                receives_shadows => set_receives_shadows);
        }
        for id in m.radial_dimensions(c).collect::<Vec<_>>() {
            back_ref!(radial_dimension, radial_dimension_mut, id,
                text_override => set_text_override);
            back!(radial_dimension, radial_dimension_mut, id, diameter => set_diameter,
                leader => set_leader, aligned => set_aligned, font => set_font,
                arrow => set_arrow, hidden => set_hidden, layer => set_layer,
                material => set_material, casts_shadows => set_casts_shadows,
                receives_shadows => set_receives_shadows);
            if let Some(e) = m.radial_dimension(id).unwrap().edge() {
                m.radial_dimension_mut(id).unwrap().set_edge(e).unwrap();
            }
        }
        let active = m.active_section_plane(c);
        m.set_active_section_plane(c, active).unwrap();
    }
    for id in m.scenes().collect::<Vec<_>>() {
        back_ref!(scene, scene_mut, id, name => set_name, description => set_description);
        back!(scene, scene_mut, id, camera => set_camera, style => set_style,
            axes => set_axes, in_animation => set_in_animation);
        // "saved, with none" is read and no call sets it
        let r = m.scene(id).unwrap();
        let environment = r.environment();
        if r.saves_environment() == environment.is_some() {
            m.scene_mut(id)
                .unwrap()
                .set_environment(environment)
                .unwrap();
        }
        let r = m.scene(id).unwrap();
        let rendering = r.rendering().cloned();
        let shadows = r.shadows().cloned();
        let photo = r.match_photo().cloned();
        let thumb = r.thumbnail().map(<[u8]>::to_vec);
        let saved = r.saved();
        let entities = r.hidden_entities();
        let layers = r.hidden_layers();
        let planes = r.active_section_planes();
        let extras = r.page_extras();
        m.scene_mut(id).unwrap().set_rendering(rendering).unwrap();
        m.scene_mut(id).unwrap().set_shadows(shadows).unwrap();
        m.scene_mut(id).unwrap().set_match_photo(photo).unwrap();
        m.scene_mut(id).unwrap().set_thumbnail(thumb).unwrap();
        if saved.has(SceneProperties::HIDDEN_GEOMETRY) {
            m.scene_mut(id)
                .unwrap()
                .set_hidden_entities(Some(&entities))
                .unwrap();
        }
        if saved.has(SceneProperties::VISIBLE_LAYERS) {
            m.scene_mut(id)
                .unwrap()
                .set_hidden_layers(Some(&layers))
                .unwrap();
        }
        if saved.has(SceneProperties::ACTIVE_SECTION_PLANES) {
            m.scene_mut(id)
                .unwrap()
                .set_active_section_planes(Some(&planes))
                .unwrap();
        }
        if let Some(x) = extras {
            if saved.has(SceneProperties::VISIBLE_LAYERS) {
                m.scene_mut(id)
                    .unwrap()
                    .set_hidden_folders(&x.hidden_layer_folders)
                    .unwrap();
            }
            m.scene_mut(id)
                .unwrap()
                .set_display_name(x.display_name.as_deref())
                .unwrap();
            m.scene_mut(id)
                .unwrap()
                .set_transition_s(x.transition_s)
                .unwrap();
            m.scene_mut(id).unwrap().set_delay_s(x.delay_s).unwrap();
        }
    }
    for id in m.styles().collect::<Vec<_>>() {
        back_ref!(style, style_mut, id, name => set_name, description => set_description);
        back!(style, style_mut, id, settings => set_settings,
            watermarks => set_watermarks, items => set_items);
        let strokes = m.style(id).unwrap().strokes().cloned();
        m.style_mut(id).unwrap().set_strokes(strokes).unwrap();
    }
    for id in m.fonts().collect::<Vec<_>>() {
        back_ref!(font, font_mut, id, family => set_family);
        back!(font, font_mut, id, bold => set_bold, italic => set_italic,
            size_pt => set_size_pt, model_height => set_model_height,
            height => set_height);
    }
    for id in m.watermarks().collect::<Vec<_>>() {
        back_ref!(watermark, watermark_mut, id, name => set_name);
        back!(watermark, watermark_mut, id, data => set_data);
    }
    for id in m.classifications().collect::<Vec<_>>() {
        back_ref!(classification, classification_mut, id, name => set_name);
        back!(classification, classification_mut, id, data => set_data);
    }
    for id in m.hatch_patterns().collect::<Vec<_>>() {
        back_ref!(hatch_pattern, hatch_pattern_mut, id, name => set_name);
        back!(hatch_pattern, hatch_pattern_mut, id, data => set_data);
    }
    for id in m.environments().collect::<Vec<_>>() {
        back_ref!(environment, environment_mut, id, name => set_name);
        back!(environment, environment_mut, id, data => set_data);
    }
    for id in m.snaps().collect::<Vec<_>>() {
        back!(snap, snap_mut, id, position => set_position, normal => set_normal,
            third_axis => set_third_axis, x_axis => set_x_axis, kind => set_kind);
    }
    for id in m.procedures().collect::<Vec<_>>() {
        back_ref!(procedure, procedure_mut, id, name => set_name,
            parameters => set_parameters);
        back!(procedure, procedure_mut, id, version => set_version, flags => set_flags,
            results => set_results);
    }
    let v = m.camera();
    m.set_camera(v).unwrap();
    let v = m.rendering().cloned();
    m.set_rendering(v).unwrap();
    let v = m.shadows().cloned();
    m.set_shadows(v).unwrap();
    let v = m.units().clone();
    m.set_units(v).unwrap();
    let v = m.axes();
    m.set_axes(v).unwrap();
    let v = m.animation().clone();
    m.set_animation(v).unwrap();
    let v = m.selected_scene();
    m.set_selected_scene(v).unwrap();
    let v = m.active_style();
    m.set_active_style(v).unwrap();
    let v: LayerId = m.active_layer();
    m.set_active_layer(v).unwrap();
    let v = m.current_material();
    m.set_current_material(v).unwrap();
    let v = m.current_environment();
    m.set_current_environment(v).unwrap();
    let v = m.coordinate_reference().cloned();
    m.set_coordinate_reference(v).unwrap();
    let v = m.geo_location();
    m.set_geo_location(v).unwrap();
    let v = m.anti_aliased_textures();
    m.set_anti_aliased_textures(v).unwrap();
    let v = m.text_defaults();
    m.set_text_defaults(v).unwrap();
    let v = m.dimension_defaults();
    m.set_dimension_defaults(v).unwrap();
    let v = m.render_hatch().cloned();
    m.set_render_hatch(v).unwrap();
    let v = m.thumbnail().map(<[u8]>::to_vec);
    m.set_thumbnail(v).unwrap();
    let v = m.preview().map(<[u8]>::to_vec);
    m.set_preview(v).unwrap();
    let mut owners = vec![
        OwnerId::Model,
        OwnerId::RenderingOptions,
        OwnerId::ShadowInfo,
    ];
    owners.extend(m.layers().map(OwnerId::from));
    owners.extend(m.materials().map(OwnerId::from));
    owners.extend(m.definitions().map(OwnerId::from));
    owners.extend(m.scenes().map(OwnerId::Scene));
    for owner in owners {
        let v: Vec<Dictionary> = m.attributes(owner).into_iter().cloned().collect();
        m.set_attributes(owner, v).unwrap();
    }
}

// one of every kind, written to both containers

/// One entity of every kind this package creates, each with a name or a
/// value [`check_one_of_every_kind`] looks for.
fn one_of_every_kind() -> Model {
    let mut m = Model::new();
    let red = m.add_material("Red", Color::new(200, 30, 30, 255)).unwrap();
    m.add_textured_material("Brick", PNG.to_vec(), [10.0, 10.0])
        .unwrap();
    let folder = m.add_layer_folder("Folder", None).unwrap();
    let walls = m.add_layer("Walls").unwrap();
    m.layer_mut(walls)
        .unwrap()
        .set_folder(Some(folder))
        .unwrap();
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    m.add_guide_point(Entities::Definition(part), [1.0, 1.0, 1.0])
        .unwrap();
    let placed = m.add_instance(Entities::Root, part, t(10.0)).unwrap();
    m.instance_mut(placed).unwrap().set_name("Placed").unwrap();
    m.instance_mut(placed).unwrap().set_layer(walls).unwrap();
    m.instance_mut(placed)
        .unwrap()
        .set_material(Some(red))
        .unwrap();
    let (inner, _) = m.add_group(Entities::Root, "Boxed", t(20.0)).unwrap();
    m.add_guide_point(Entities::Definition(inner), [2.0, 2.0, 2.0])
        .unwrap();
    m.add_image(Entities::Root, PNG2.to_vec(), [5.0, 5.0], t(30.0))
        .unwrap();
    m.add_guide(
        Entities::Root,
        [1.0, 2.0, 3.0],
        [0.0, 0.0, 1.0],
        GuideData::default(),
    )
    .unwrap();
    m.add_guide_point(Entities::Root, [4.0, 5.0, 6.0]).unwrap();
    let plane = m
        .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -20.0])
        .unwrap();
    m.section_plane_mut(plane).unwrap().set_name("Cut").unwrap();
    m.add_polyline(
        Entities::Root,
        &[[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
    )
    .unwrap();
    let mut font = FontData::default();
    font.family = "Arial".into();
    font.size_pt = 12;
    let font = m.add_font(font).unwrap();
    let mut data = TextData::default();
    data.font = Some(font);
    m.add_text(Entities::Root, "note", Anchor::Point([7.0, 8.0, 9.0]), data)
        .unwrap();
    m.add_dimension(
        Entities::Root,
        Anchor::Point([0.0; 3]),
        Anchor::Point([10.0, 0.0, 0.0]),
        DimensionData::default(),
    )
    .unwrap();
    let style = m
        .add_style("Look", RenderingOptions::sketchup_default())
        .unwrap();
    m.set_active_style(Some(style)).unwrap();
    let scene = m.add_scene("View").unwrap();
    m.scene_mut(scene)
        .unwrap()
        .set_camera(Some(some_camera()))
        .unwrap();
    m.scene_mut(scene).unwrap().set_style(Some(style)).unwrap();
    m.scene_mut(scene)
        .unwrap()
        .set_hidden_layers(Some(&[walls]))
        .unwrap();
    m.scene_mut(scene)
        .unwrap()
        .set_hidden_entities(Some(&[EntityId::Instance(placed)]))
        .unwrap();
    let mut w = Watermark::default();
    w.name = "Mark".into();
    w.image_bytes = Some(PNG.to_vec());
    w.scale = 1.0;
    m.add_watermark(w).unwrap();
    let mut c = skpwright::Classification::default();
    c.name = "IFC".into();
    c.data = vec![1, 2, 3];
    m.add_classification(c).unwrap();
    let mut h = HatchPattern::default();
    h.name = "Cross".into();
    let h = m.add_hatch_pattern(h).unwrap();
    m.material_mut(red).unwrap().set_hatch(Some(h)).unwrap();
    let mut e = Environment::default();
    e.name = "Dawn".into();
    let e = m.add_environment(e).unwrap();
    m.set_current_environment(Some(e)).unwrap();
    m.add_snap(Some(part), SnapData::default()).unwrap();
    let mut p = ProcedureData::default();
    p.name = "proc".into();
    m.add_procedure(part, p).unwrap();
    m
}

fn check_one_of_every_kind(m: &Model, release: Release) {
    let material = |name: &str| {
        m.materials()
            .find(|&x| m.material(x).unwrap().name() == name)
            .unwrap_or_else(|| panic!("{release}: no material {name}"))
    };
    let red = m.material(material("Red")).unwrap();
    assert_eq!((red.color().r, red.color().g), (200, 30), "{release}");
    let brick = m.material(material("Brick")).unwrap();
    assert_eq!(brick.texture().unwrap().image(), PNG, "{release}");
    assert_eq!(brick.texture().unwrap().size(), [10.0, 10.0], "{release}");
    let walls = m
        .layers()
        .find(|&l| m.layer(l).unwrap().name() == "Walls")
        .unwrap();
    let placed = m
        .instances(Entities::Root)
        .find(|&i| m.instance(i).unwrap().name() == "Placed")
        .unwrap();
    let r = m.instance(placed).unwrap();
    assert_eq!(r.layer(), walls, "{release}");
    assert_eq!(r.material(), Some(material("Red")), "{release}");
    assert_eq!(r.transform(), t(10.0), "{release}");
    let part = r.definition().unwrap();
    assert_eq!(m.definition(part).unwrap().name(), "Part", "{release}");
    assert_eq!(m.guide_points(Entities::Definition(part)).count(), 1);
    assert!(m
        .instances(Entities::Root)
        .any(|i| m.instance(i).unwrap().name() == "Boxed" && m.instance(i).unwrap().is_group()));
    assert_eq!(m.images(Entities::Root).count(), 1, "{release}");
    assert_eq!(m.guides(Entities::Root).count(), 1, "{release}");
    assert_eq!(m.guide_points(Entities::Root).count(), 1, "{release}");
    assert!(m
        .section_planes(Entities::Root)
        .any(|p| m.section_plane(p).unwrap().name() == "Cut" || release == Release::R2017));
    assert_eq!(m.polylines(Entities::Root).count(), 1, "{release}");
    assert!(m
        .texts(Entities::Root)
        .any(|x| m.text(x).unwrap().content() == "note"));
    assert_eq!(m.dimensions(Entities::Root).count(), 1, "{release}");
    assert!(m.fonts().any(|f| m.font(f).unwrap().family() == "Arial"));
    assert!(m.styles().any(|s| m.style(s).unwrap().name() == "Look"));
    let view = m
        .scenes()
        .find(|&s| m.scene(s).unwrap().name() == "View")
        .unwrap();
    let view = m.scene(view).unwrap();
    assert_eq!(view.hidden_layers(), [walls], "{release}");
    assert_eq!(
        view.hidden_entities(),
        [EntityId::Instance(placed)],
        "{release}"
    );
    assert!(view.camera().is_some(), "{release}");
    if release.container() == skpwright::Container::Archive {
        assert!(m
            .layer_folders()
            .any(|f| m.layer_folder(f).unwrap().name() == "Folder"
                && m.layer_folder(f).unwrap().layers() == [walls]));
        assert!(m
            .hatch_patterns()
            .any(|h| m.hatch_pattern(h).unwrap().name() == "Cross" && red.hatch() == Some(h)));
        assert!(m.current_environment().is_some(), "{release}");
        assert_eq!(m.snaps().count(), 1, "{release}");
        assert_eq!(m.procedures().count(), 1, "{release}");
    }
}

#[test]
fn a_model_with_one_of_every_kind_reads_back_from_both_containers() {
    let m = one_of_every_kind();
    check_one_of_every_kind(&m, Release::LATEST);
    for release in BOTH {
        check_one_of_every_kind(&reread(&m, release), release);
    }
}

// lengths are written with the bits given

/// Seeded values across magnitudes, then the ones named by the design.
fn lengths(count: usize) -> Vec<f64> {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut out: Vec<f64> = (0..count)
        .map(|i| {
            let unit = (next() >> 11) as f64 / (1u64 << 53) as f64;
            (unit - 0.5) * [2.0, 200.0, 20_000.0][i % 3]
        })
        .collect();
    out.extend([0.1, 1.0 / 3.0, 1e-7, 123456.789]);
    out
}

/// A length read back from a file is what the reader's conversion gives:
/// the same number to within 8 units in the last place, and the same bits
/// again after another write. Vertices are read exactly
/// (`wp7_geometry.rs`).
fn near_bits(got: f64, given: f64) -> bool {
    got.to_bits().abs_diff(given.to_bits()) <= 8
}

#[test]
fn lengths_read_as_the_bits_given_and_survive_a_write() {
    let values = lengths(10_000);
    let points: Vec<[f64; 3]> = values
        .chunks(3)
        .map(|c| [c[0], c[c.len() / 2], c[c.len() - 1]])
        .collect();
    let mut m = Model::new();
    let line = m.add_polyline(Entities::Root, &points).unwrap();
    let guides: Vec<_> = points
        .iter()
        .map(|&p| m.add_guide_point(Entities::Root, p).unwrap())
        .collect();
    let bits = |p: [f64; 3]| p.map(f64::to_bits);
    assert_eq!(
        m.polyline(line)
            .unwrap()
            .points()
            .into_iter()
            .map(bits)
            .collect::<Vec<_>>(),
        points.iter().copied().map(bits).collect::<Vec<_>>()
    );
    for (&g, &p) in guides.iter().zip(&points) {
        assert_eq!(bits(m.guide_point(g).unwrap().point()), bits(p));
        assert_eq!(bits(m.guide_point(g).unwrap().anchor()), bits(p));
    }
    for release in BOTH {
        let back = reread(&m, release);
        let l = back.polylines(Entities::Root).next().unwrap();
        let got = back.polyline(l).unwrap().points();
        assert_eq!(got.len(), points.len(), "{release}");
        for (a, b) in got.iter().zip(&points) {
            assert!(
                (0..3).all(|k| near_bits(a[k], b[k])),
                "{release}: {a:?} {b:?}"
            );
        }
        for (g, p) in back.guide_points(Entities::Root).zip(&points) {
            let a = back.guide_point(g).unwrap().point();
            assert!(
                (0..3).all(|k| near_bits(a[k], p[k])),
                "{release}: {a:?} {p:?}"
            );
        }
        let again = reread(&back, release);
        let second = again.polylines(Entities::Root).next().unwrap();
        assert_eq!(
            again
                .polyline(second)
                .unwrap()
                .points()
                .into_iter()
                .map(bits)
                .collect::<Vec<_>>(),
            got.iter().map(|&p| bits(p)).collect::<Vec<_>>(),
            "{release}"
        );
        for (a, b) in again
            .guide_points(Entities::Root)
            .zip(back.guide_points(Entities::Root))
        {
            assert_eq!(
                bits(again.guide_point(a).unwrap().point()),
                bits(back.guide_point(b).unwrap().point()),
                "{release}"
            );
        }
    }
}

#[test]
fn every_length_field_returns_the_bits_given() {
    for v in [0.1, 1.0 / 3.0, 1e-7, 123456.789] {
        let p = [v, -v, v * 3.0];
        let bits = |q: [f64; 3]| q.map(f64::to_bits);
        let mut m = Model::new();
        let mut camera = some_camera();
        camera.eye = p;
        camera.target = [v; 3];
        camera.perspective = false;
        camera.parallel_height = v;
        m.set_camera(Some(camera.clone())).unwrap();
        let got = m.camera().unwrap();
        assert_eq!(bits(got.eye), bits(p));
        assert_eq!(bits(got.target), bits([v; 3]));
        assert_eq!(got.parallel_height.to_bits(), v.to_bits());

        let mut axes = some_axes();
        axes.origin = p;
        m.set_axes(Some(axes)).unwrap();
        assert_eq!(bits(m.axes().unwrap().origin), bits(p));

        let mut font = FontData::default();
        font.height = v;
        let f = m.add_font(font).unwrap();
        assert_eq!(m.font(f).unwrap().height().to_bits(), v.to_bits());

        let mut text = TextData::default();
        text.leader = Leader::Pushpin;
        text.leader_offset = p;
        let x = m
            .add_text(Entities::Root, "t", Anchor::Point(p), text)
            .unwrap();
        assert_eq!(bits(m.text(x).unwrap().leader_offset()), bits(p));
        let Anchor::Point(at) = m.text(x).unwrap().anchor() else {
            panic!("a point anchor");
        };
        assert_eq!(bits(at), bits(p));

        let mut data = DimensionData::default();
        data.offset = v;
        let d = m
            .add_dimension(
                Entities::Root,
                Anchor::Point(p),
                Anchor::Point([v; 3]),
                data,
            )
            .unwrap();
        assert_eq!(m.dimension(d).unwrap().offset().to_bits(), v.to_bits());

        let mut snap = SnapData::default();
        snap.position = p;
        let s = m.add_snap(None, snap).unwrap();
        assert_eq!(bits(m.snap(s).unwrap().position()), bits(p));

        let plane = m
            .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, v])
            .unwrap();
        assert_eq!(
            m.section_plane(plane).unwrap().plane()[3].to_bits(),
            v.to_bits()
        );

        for release in BOTH {
            let back = reread(&m, release);
            let got = back.camera().unwrap();
            assert!((0..3).all(|k| near_bits(got.eye[k], p[k])), "{release}");
            assert!(near_bits(got.parallel_height, v), "{release}");
            let got = back.axes().unwrap().origin;
            assert!((0..3).all(|k| near_bits(got[k], p[k])), "{release}");
            let d = back.dimensions(Entities::Root).next().unwrap();
            assert!(
                near_bits(back.dimension(d).unwrap().offset(), v),
                "{release}"
            );
            let s = back.section_planes(Entities::Root).next().unwrap();
            assert_eq!(
                back.section_plane(s).unwrap().plane()[3].to_bits(),
                v.to_bits(),
                "{release}"
            );
            if release.container() == skpwright::Container::Archive {
                let s = back.snaps().next().unwrap();
                let got = back.snap(s).unwrap().position();
                assert!((0..3).all(|k| near_bits(got[k], p[k])), "{release}");
            }

            // a second write changes no length (a snap's position apart)
            let again = reread(&back, release);
            let (a, b) = (again.camera().unwrap(), back.camera().unwrap());
            assert_eq!(bits(a.eye), bits(b.eye), "{release}");
            assert_eq!(bits(a.target), bits(b.target), "{release}");
            assert_eq!(
                a.parallel_height.to_bits(),
                b.parallel_height.to_bits(),
                "{release}"
            );
            assert_eq!(
                bits(again.axes().unwrap().origin),
                bits(back.axes().unwrap().origin),
                "{release}"
            );
            let offset = |m: &Model| {
                let d = m.dimensions(Entities::Root).next().unwrap();
                m.dimension(d).unwrap().offset().to_bits()
            };
            assert_eq!(offset(&again), offset(&back), "{release}");
        }
    }
}

// texture positions

#[test]
fn the_identity_placement_positions_neither_side() {
    let id = FaceTexture::identity();
    let unit = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    assert_eq!((id.front, id.back), (unit, unit));
    assert!(id.front_pins.is_empty() && id.back_pins.is_empty());
    assert_eq!(id.flags, [0, 0]);
}
