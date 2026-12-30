//! Physically based materials, environments and page environments of the
//! 2027 corpus (`corpus/2027`): the authored values, the lossless
//! document round trip and the model-to-file-to-model round trip.

#[path = "common/census.rs"]
mod census;

use std::path::PathBuf;

use skpwright::unstable::raw::{Features, PageEnvironment, RawModel as Model};
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::{Environment, PbrMaterial, PbrTexture, WriteEnv};

const FILES: [&str; 20] = [
    "f-material-pbr",
    "g-pbr-full",
    "m-plain",
    "m-metal",
    "m-normal_style_opengl",
    "m-tex-metallic",
    "m-tex-normal",
    "m-alpha",
    "m-rough",
    "m-nscale",
    "m-aostr",
    "m-en-metalness",
    "m-tex-roughness",
    "k-env-same-name",
    "k-page-env-only",
    "g-env",
    "k-env-flags",
    "k-env-two",
    "g-page-env",
    "k-page-env-use-off",
];

fn corpus(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/2027")
        .join(format!("{name}.skp"))
}

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(corpus(name)).unwrap()
}

fn model(name: &str) -> Model {
    Model::parse(&bytes(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn env() -> WriteEnv {
    WriteEnv::new(1_700_000_000, 7)
}

fn assert_no_diagnostics(name: &str, m: &Model) {
    assert!(m.diagnostics.is_empty(), "{name}: {:?}", m.diagnostics);
}

/// The physically based properties of the one material the file adds
/// (named `P`, `Pbr` or `PbrFull`).
fn pbr(m: &Model) -> &PbrMaterial {
    let [(i, p)] = &m.features.material_pbr[..] else {
        panic!("one set of properties: {:?}", m.features.material_pbr)
    };
    assert!(["P", "Pbr", "PbrFull"].contains(&material_name(m, *i)));
    p
}

fn material_name(m: &Model, i: usize) -> &str {
    match &m.materials[i] {
        skpwright::unstable::raw::Material::Solid { name, .. }
        | skpwright::unstable::raw::Material::Textured { name, .. } => name,
    }
}

/// The color type byte of a PNG (0 gray, 2 RGB, 6 RGBA).
fn colour_type(png: &[u8]) -> u8 {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    png[25]
}

/// What a material made in SketchUp 2027 holds besides its color.
fn made() -> PbrMaterial {
    PbrMaterial {
        promo_state: 2,
        trans_unused: Some(0.5),
        ..PbrMaterial::default()
    }
}

#[test]
fn every_file_reads_without_diagnostics() {
    for f in FILES {
        assert_no_diagnostics(f, &model(f));
    }
}

#[test]
fn a_plain_material() {
    // The base file's own material is the default and is not listed.
    let m = model("m-plain");
    assert_eq!(pbr(&m), &made());
    assert!(m.features.environments.is_empty());
    assert_eq!(m.features.current_environment, None);
    assert!(m.features.scene_environment.is_empty());
    assert!(!m.features.material_pbr.iter().any(|(i, _)| *i == 0));
}

#[test]
fn factors_alone_keep_the_classic_workflow() {
    let p = pbr(&model("f-material-pbr")).clone();
    assert_eq!(p.metallic_factor, 0.7);
    assert_eq!(p.roughness_factor, 0.3);
    assert_eq!(
        p,
        PbrMaterial {
            metallic_factor: 0.7,
            roughness_factor: 0.3,
            ..made()
        }
    );
    let p = pbr(&model("m-metal")).clone();
    assert_eq!(
        p,
        PbrMaterial {
            metallic_factor: 0.25,
            ..made()
        }
    );
}

#[test]
fn normal_map_style() {
    // 0 is OpenGL and 1 (the default) DirectX: each set on its own.
    let p = pbr(&model("m-normal_style_opengl")).clone();
    assert_eq!(
        p,
        PbrMaterial {
            normal_map_style: 0,
            ..made()
        }
    );
    assert_eq!(pbr(&model("m-plain")), &made());
}

#[test]
fn a_full_material() {
    let m = model("g-pbr-full");
    let p = pbr(&m);
    assert_eq!(p.workflow, 1);
    assert_eq!(p.promo_state, 2);
    assert_eq!(p.metallic_factor, 0.7);
    assert_eq!(p.roughness_factor, 0.3);
    assert_eq!(p.normal_scale, 0.6);
    assert_eq!(p.occlusion_strength, 0.4);
    assert_eq!(p.normal_map_style, 1);
    assert!(p.enable_metalness && p.enable_roughness && p.enable_normal && p.enable_occlusion);
    assert!(!p.roughness_texture_invert);
    assert_eq!(p.base_color_factor, 0xFFFF_FFFF);
    assert_eq!(p.scale, None);
    let slots: Vec<&PbrTexture> = [&p.metallic, &p.roughness, &p.normal, &p.occlusion]
        .into_iter()
        .map(|t| t.as_ref().unwrap())
        .collect();
    let paths: Vec<&str> = slots.iter().map(|t| t.path.as_str()).collect();
    assert_eq!(
        paths,
        ["./tex.png", "./tex_1.png", "./tex_2.png", "./tex_3.png"]
    );
    assert_eq!(slots.iter().map(|t| t.id).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert!(slots.iter().all(|t| t.file_name == "tex.png"));
    // The same source image, stored per slot: gray for three, RGB for the
    // normal map.
    assert_eq!(slots[0].png.len(), 120);
    assert_eq!(slots[0].png, slots[1].png);
    assert_eq!(slots[0].png, slots[3].png);
    assert_ne!(slots[0].png, slots[2].png);
    let types: Vec<u8> = slots.iter().map(|t| colour_type(&t.png)).collect();
    assert_eq!(types, [0, 0, 2, 0]);
    // Not a texture of the material itself.
    assert!(matches!(
        m.materials[m.features.material_pbr[0].0],
        skpwright::unstable::raw::Material::Solid { .. }
    ));
}

#[test]
fn one_slot_sets_the_workflow() {
    let p = pbr(&model("m-tex-metallic")).clone();
    assert_eq!(p.workflow, 1);
    assert!(p.enable_metalness);
    assert!(!p.enable_roughness && !p.enable_normal && !p.enable_occlusion);
    let t = p.metallic.as_ref().unwrap();
    assert_eq!(
        (t.id, t.path.as_str(), t.file_name.as_str()),
        (1, "./tex.png", "tex.png")
    );
    assert_eq!(colour_type(&t.png), 0);
    assert!(p.roughness.is_none() && p.normal.is_none() && p.occlusion.is_none());
    let p = pbr(&model("m-tex-normal")).clone();
    assert!(p.enable_normal && p.normal.is_some() && p.metallic.is_none());
    assert_eq!(colour_type(&p.normal.as_ref().unwrap().png), 2);
}

#[test]
fn opacity_is_not_a_physically_based_property() {
    let m = model("m-alpha");
    let p = pbr(&m);
    assert_eq!(
        p,
        &PbrMaterial {
            promo_state: 2,
            ..PbrMaterial::default()
        }
    );
    let i = m.features.material_pbr[0].0;
    let skpwright::unstable::raw::Material::Solid { opacity, .. } = &m.materials[i] else {
        panic!("solid")
    };
    assert_eq!(*opacity, 0.4);
}

#[test]
fn single_properties() {
    let one = |name: &str, f: &dyn Fn(PbrMaterial) -> PbrMaterial| {
        assert_eq!(pbr(&model(name)), &f(made()), "{name}");
    };
    one("m-rough", &|p| PbrMaterial {
        roughness_factor: 0.75,
        ..p
    });
    one("m-nscale", &|p| PbrMaterial {
        normal_scale: 2.5,
        ..p
    });
    one("m-aostr", &|p| PbrMaterial {
        occlusion_strength: 0.9,
        ..p
    });
    // Enabling a map without an image sets the workflow all the same.
    one("m-en-metalness", &|p| PbrMaterial {
        workflow: 1,
        enable_metalness: true,
        ..p
    });
    let name = "m-tex-roughness";
    let m = model(name);
    let p = pbr(&m);
    assert_eq!(p.workflow, 1, "{name}");
    let t = p.roughness.as_ref().unwrap();
    assert_eq!(t.id, 1, "{name}");
    assert_eq!(colour_type(&t.png), 0, "{name}");
}

#[test]
fn an_environment() {
    let m = model("g-env");
    let [e] = &m.features.environments[..] else {
        panic!("one environment")
    };
    assert_eq!(e.name, "MySky");
    assert_eq!(e.description, "");
    assert!(e.ibl_enabled && e.skybox_enabled && !e.shadow_light_enabled);
    assert_eq!(e.rotation_angle, 0.5);
    assert_eq!(e.skybox_gain, 0.7);
    assert_eq!(e.reflection_gain, 1.0);
    assert_eq!(e.shadow_light_position, [0.0, 0.0]);
    assert_eq!(e.ibl_filename, "sky.hdr");
    assert_eq!(
        (
            e.image.id,
            e.image.path.as_str(),
            e.image.file_name.as_str()
        ),
        (1, "./sky.hdr", "sky.hdr")
    );
    // The image is the source file, untouched.
    assert_eq!(e.hdr.len(), 77);
    assert!(e.hdr.starts_with(b"#?RADIANCE"));
    assert_eq!(e.thumbnail.as_ref().map(Vec::len), Some(2701));
    assert!(e.thumbnail.as_ref().unwrap().starts_with(&[0xFF, 0xD8]));
    assert!(e.other_attrs.is_empty());
    assert_eq!(m.features.current_environment, Some(0));
}

#[test]
fn environment_options() {
    let m = model("k-env-flags");
    let [e] = &m.features.environments[..] else {
        panic!("one environment")
    };
    assert_eq!(e.name, "E1");
    assert_eq!(e.description, "d1");
    assert!(!e.ibl_enabled && !e.skybox_enabled && !e.shadow_light_enabled);
    assert_eq!(e.reflection_gain, 0.3);
    assert_eq!(e.skybox_gain, 1.0);
    assert_eq!(m.features.current_environment, Some(0));
}

#[test]
fn two_environments() {
    let m = model("k-env-two");
    let names: Vec<&str> = m
        .features
        .environments
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(names, ["A1", "B1"]);
    assert_eq!(m.features.current_environment, Some(1));
    {
        let m = model("k-env-same-name");
        // The second environment could not take the first one's name.
        let names: Vec<&str> = m
            .features
            .environments
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(names, ["Same", "sky"]);
        assert_eq!(m.features.current_environment, None);
    }
}

#[test]
fn a_page_with_an_environment() {
    let m = model("g-page-env");
    assert_eq!(m.features.environments.len(), 1);
    assert_eq!(m.features.environments[0].name, "sky");
    // Added, never made current.
    assert_eq!(m.features.current_environment, None);
    assert_eq!(
        m.features.scene_environment,
        [(
            0,
            PageEnvironment {
                saved: true,
                environment: Some(0),
                flag_a: true,
                flag_b: true,
            }
        )]
    );
    {
        let m = model("k-page-env-only");
        assert_eq!(m.features.scene_environment[0].1.environment, Some(0));
        assert!(m.features.scene_environment[0].1.flag_a);
    }
}

#[test]
fn a_page_that_does_not_use_the_environment() {
    // The environment is assigned, then the page's option is switched
    // off: the page keeps neither the id nor the flags, and its saved
    // properties lose bit 0x200.
    let m = model("k-page-env-use-off");
    assert_eq!(m.features.environments.len(), 1);
    assert_eq!(
        m.features.scene_environment,
        [(
            0,
            PageEnvironment {
                saved: false,
                environment: None,
                flag_a: false,
                flag_b: false,
            }
        )]
    );
    assert_eq!(m.scenes[0].saved.0 & 0x200, 0);
}

#[test]
fn a_page_without_an_environment_is_not_listed() {
    // The scenes of the older corpus keep the default.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2026");
    let mut scenes = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("skp") {
            continue;
        }
        let m = Model::parse(&std::fs::read(&p).unwrap()).unwrap();
        scenes += m.scenes.len();
        assert!(m.features.scene_environment.is_empty(), "{}", p.display());
        assert!(m.features.material_pbr.is_empty(), "{}", p.display());
        assert!(m.features.environments.is_empty(), "{}", p.display());
    }
    assert!(scenes > 0);
}

#[test]
fn the_document_round_trip_is_lossless() {
    for f in FILES {
        let b = bytes(f);
        let doc = Document::open(&b).unwrap();
        assert_eq!(doc.clone().write().unwrap(), b, "{f}");
        assert!(doc.foreign_streams().is_empty(), "{f}");
    }
}

#[test]
fn model_to_file_to_model() {
    for f in FILES {
        let m = model(f);
        let written = Document::from_model_with(&m, env())
            .unwrap()
            .write()
            .unwrap();
        let back = Model::parse(&written).unwrap();
        assert_eq!(back.features, m.features, "{f}");
        assert_eq!(back.scenes.len(), m.scenes.len(), "{f}");
        for (a, b) in back.scenes.iter().zip(&m.scenes) {
            assert_eq!(a.saved, b.saved, "{f}");
        }
        assert!(back.diagnostics.is_empty(), "{f}: {:?}", back.diagnostics);
        let again = Document::open(&written).unwrap();
        assert_eq!(again.clone().write().unwrap(), written, "{f}");
        assert!(again.foreign_streams().is_empty(), "{f}");
    }
}

#[test]
fn the_written_side_files_are_the_ones_sketchup_writes() {
    for f in ["g-env", "k-env-flags", "g-page-env"] {
        let m = model(f);
        let original = Document::open(&bytes(f)).unwrap();
        let written = Document::from_model_with(&m, env())
            .unwrap()
            .write()
            .unwrap();
        let written = Document::open(&written).unwrap();
        let xmls: Vec<&str> = original
            .entry_names()
            .into_iter()
            .filter(|n| n.starts_with("environments/"))
            .collect();
        assert!(xmls.len() >= 3, "{f}");
        for n in xmls {
            assert_eq!(written.entry(n), original.entry(n), "{f}: {n}");
        }
    }
    for f in [
        "f-material-pbr",
        "g-pbr-full",
        "m-plain",
        "m-alpha",
        "m-normal_style_opengl",
    ] {
        let original = Document::open(&bytes(f)).unwrap();
        let written = Document::from_model_with(&model(f), env())
            .unwrap()
            .write()
            .unwrap();
        let written = Document::open(&written).unwrap();
        for n in original.entry_names() {
            if n.starts_with("materials/") && !n.contains("Layer_") {
                assert_eq!(written.entry(n), original.entry(n), "{f}: {n}");
            }
        }
    }
}

#[test]
fn a_model_without_the_features_writes_none_of_their_records() {
    let mut m = model("g-page-env");
    m.features = Features::default();
    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    let doc = Document::open(&written).unwrap();
    let records = doc.records().unwrap();
    for tag in ["0x7b0c", "0x7b0d", "0x7b0e", "0x791a", "0x715a"] {
        assert!(!records.contains(tag), "{tag}");
    }
    assert!(doc
        .entry_names()
        .iter()
        .all(|n| !n.starts_with("environments/")));
    let back = doc.model().unwrap();
    assert!(back.features.is_empty());
    assert!(back.diagnostics.is_empty());
    assert!(!back.to_json().contains("\"features\""));
    // The plain material's document is the constant one.
    let plain = Document::open(&bytes("m-plain")).unwrap();
    assert_eq!(
        doc.entry("materials/Default/material.xml"),
        plain.entry("materials/Default/material.xml")
    );
    // And a second write is the same bytes.
    let again = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    assert_eq!(again, written);
}

#[test]
fn an_authored_model() {
    let mut m = model("g-page-env");
    // A second page, a second environment, a material with everything
    // set, and values the reader keeps but SketchUp never wrote.
    let mut second = m.scenes[0].clone();
    second.name = "S2".into();
    m.scenes.push(second);
    m.features.environments.push(Environment {
        name: "Dusk & <glow>".into(),
        description: "d".into(),
        ibl_enabled: false,
        rotation_angle: -1.25,
        skybox_gain: 0.125,
        reflection_gain: 2.0,
        shadow_light_enabled: true,
        shadow_light_position: [0.5, -0.5],
        ibl_filename: "x.hdr".into(),
        image: skpwright::EnvironmentImage {
            id: 1,
            path: "./x.hdr".into(),
            file_name: "x.hdr".into(),
        },
        hdr: b"#?RADIANCE\nxyz".to_vec(),
        thumbnail: None,
        other_attrs: vec![("extra".into(), "a\"b".into())],
        ..Environment::default()
    });
    m.features.current_environment = Some(1);
    m.features.scene_environment.push((
        1,
        PageEnvironment {
            saved: true,
            environment: Some(1),
            flag_a: true,
            flag_b: false,
        },
    ));
    let texture = |id: u32, path: &str| {
        Some(PbrTexture {
            id,
            path: path.into(),
            file_name: "src & co.png".into(),
            png: vec![0x89, b'P', b'N', b'G', id as u8],
            other_attrs: vec![("note".into(), "n".into())],
        })
    };
    m.features.material_pbr = vec![(
        0,
        PbrMaterial {
            workflow: 1,
            promo_state: 3,
            trans_unused: Some(0.25),
            enable_metalness: true,
            enable_roughness: false,
            enable_normal: true,
            enable_occlusion: true,
            roughness_texture_invert: true,
            metallic_factor: 0.1,
            roughness_factor: 0.9,
            normal_map_style: 0,
            normal_scale: 1.5,
            occlusion_strength: 0.35,
            base_color_factor: 0x1234_5678,
            scale: Some([2.0, 3.5]),
            metallic: texture(1, "./m.png"),
            roughness: None,
            normal: texture(2, "./n.png"),
            occlusion: texture(3, "./sub/o.png"),
            other_material_attrs: vec![("future".into(), "<1>".into())],
            other_pbr_attrs: vec![("unit".into(), "m".into())],
            other_elements: vec!["<mat:clearcoat>0.5</mat:clearcoat>".into()],
        },
    )];
    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    let back = Model::parse(&written).unwrap();
    assert_eq!(back.features, m.features);
    assert!(back.diagnostics.is_empty(), "{:?}", back.diagnostics);
    let again = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    assert_eq!(written, again);
    let doc = Document::open(&written).unwrap();
    assert_eq!(doc.clone().write().unwrap(), written);
    assert!(doc.foreign_streams().is_empty());
}

#[test]
fn a_reference_that_names_nothing_is_refused() {
    let write = |m: &Model| Document::from_model_with(m, env());
    let mut m = model("g-pbr-full");
    m.features.material_pbr[0].0 = 99;
    assert!(write(&m).is_err());
    let mut m = model("g-pbr-full");
    let dup = m.features.material_pbr[0].clone();
    m.features.material_pbr.push(dup);
    assert!(write(&m).is_err());
    let mut m = model("g-pbr-full");
    m.features.material_pbr[0].1.metallic.as_mut().unwrap().path = "../x.png".into();
    assert!(write(&m).is_err());
    let mut m = model("g-pbr-full");
    m.features.material_pbr[0]
        .1
        .other_pbr_attrs
        .push(("a b".into(), "x".into()));
    assert!(write(&m).is_err());
    let mut m = model("g-env");
    m.features.current_environment = Some(1);
    assert!(write(&m).is_err());
    let mut m = model("g-env");
    m.features.environments[0].image.path = "/etc/x".into();
    assert!(write(&m).is_err());
    let mut m = model("g-page-env");
    m.features.scene_environment[0].1.environment = Some(5);
    assert!(write(&m).is_err());
    let mut m = model("g-page-env");
    m.features
        .scene_environment
        .push((3, PageEnvironment::default()));
    assert!(write(&m).is_err());
    let mut m = model("k-page-env-use-off");
    m.features.scene_environment[0].1.environment = Some(0);
    assert!(write(&m).is_err());
}

#[test]
fn entries_that_share_a_name_are_refused() {
    let write = |m: &Model| Document::from_model_with(m, env());
    // An environment image named like a sibling the writer generates.
    for name in ["thumbnail.jpg", "./thumbnail.jpg", "environment.xml"] {
        let mut m = model("g-env");
        m.features.environments[0].image.path = name.into();
        let e = write(&m).expect_err(name);
        assert!(e.to_string().contains("another entry"), "{name}: {e}");
    }
    // A PBR image named like the material's definition.
    let mut m = model("g-pbr-full");
    m.features.material_pbr[0].1.metallic.as_mut().unwrap().path = "./material.xml".into();
    assert!(write(&m).is_err());
    // Two slots at one path with different images; the same image is fine.
    let mut m = model("g-pbr-full");
    let p = &mut m.features.material_pbr[0].1;
    let path = p.metallic.as_ref().unwrap().path.clone();
    let same = p.roughness.as_ref().unwrap().png == p.metallic.as_ref().unwrap().png;
    p.roughness.as_mut().unwrap().path = path;
    assert!(same);
    assert!(write(&m).is_ok());
    m.features.material_pbr[0]
        .1
        .roughness
        .as_mut()
        .unwrap()
        .png
        .push(0);
    assert!(write(&m).is_err());
    // A texture attribute that would duplicate or break the element.
    for key in ["x\" injected=\"1", "path", "a b"] {
        let mut m = model("g-pbr-full");
        m.features.material_pbr[0]
            .1
            .metallic
            .as_mut()
            .unwrap()
            .other_attrs
            .push((key.into(), "v".into()));
        assert!(write(&m).is_err(), "{key}");
    }
}

#[test]
fn hostile_material_xml_never_panics() {
    let b = bytes("g-pbr-full");
    let doc = Document::open(&b).unwrap();
    let entry = doc
        .entry_names()
        .into_iter()
        .find(|n| n.ends_with("/material.xml") && n.starts_with("materials/PbrFull"))
        .unwrap()
        .to_string();
    let hostile = [
        r#"<mat:material name="a>b" workflow="1"/><mat:pbrMR><a b="</a>">x</a></mat:pbrMR>"#,
        r#"<mat:pbrMR xScale="2" yScale="2"><mat:metallic_texture id="1" path="a>b" file_name="x"/><mat:enable_metalness>1</mat:enable_metalness></mat:pbrMR>"#,
        r#"<mat:pbrMR><b c="</b>"#,
        "<mat:material ",
    ];
    for x in hostile {
        let mut d = doc.clone();
        d.set_entry(&entry, x.as_bytes().to_vec());
        let m = Model::parse(&d.write().unwrap()).unwrap();
        let _ = m.features.material_pbr.len();
    }
    // A raw `>` in an attribute value does not hide the later elements.
    let mut d = doc.clone();
    d.set_entry(
        &entry,
        br#"<mat:material name="PbrFull" note="a>b" workflow="1"/><mat:pbrMR><mat:metallic_texture id="1" path="a>b" file_name="x"/><mat:enable_metalness>1</mat:enable_metalness></mat:pbrMR>"#.to_vec(),
    );
    let m = Model::parse(&d.write().unwrap()).unwrap();
    let p = pbr(&m);
    assert_eq!(p.workflow, 1);
    assert!(p.enable_metalness);
}

#[test]
fn the_json_names_the_new_features() {
    let j = model("g-pbr-full").to_json();
    assert!(j.contains("\"material_pbr\""));
    assert!(j.contains("\"normal_map_style\":1"));
    assert!(j.contains("\"path\":\"./tex_2.png\""));
    let j = model("g-env").to_json();
    assert!(j.contains("\"environments\":[{\"name\":\"MySky\""));
    assert!(j.contains("\"current_environment\":0"));
    let j = model("g-page-env").to_json();
    assert!(j.contains("\"scene_environment\":[{\"scene\":0,\"saved\":true,\"environment\":0"));
}

// ------------------------- slot paths given as whole entry names

/// The folder the writer gives the material of `g-pbr-full`.
const FULL: &str = "materials/PbrFull/";

/// The four slots, in slot order.
fn slots(p: &PbrMaterial) -> [&PbrTexture; 4] {
    [&p.metallic, &p.roughness, &p.normal, &p.occlusion].map(|t| t.as_ref().expect("a slot"))
}

/// Write `m` and read it back: every slot keeps its image, and no entry
/// stands in a folder nested under the material's own.
fn assert_images_kept(what: &str, m: &Model, written: &[u8]) {
    let doc = Document::open(written).unwrap();
    let nested: Vec<&str> = doc
        .entry_names()
        .into_iter()
        .filter(|n| {
            n.strip_prefix(FULL)
                .is_some_and(|r| r.starts_with("materials/"))
        })
        .collect();
    assert!(nested.is_empty(), "{what}: nested entries {nested:?}");
    let back = Model::parse(written).unwrap();
    assert_no_diagnostics(what, &back);
    for (i, (got, want)) in slots(pbr(&back)).into_iter().zip(slots(pbr(m))).enumerate() {
        assert!(
            got.png == want.png,
            "{what}: slot {i} at {:?} holds {} bytes, {} were read",
            got.path,
            got.png.len(),
            want.png.len()
        );
    }
}

/// A file whose `material.xml` names a slot by its whole entry name, with
/// the entry left where it was.
#[test]
fn a_slot_given_as_a_whole_entry_name_keeps_its_image() {
    let mut doc = Document::open(&bytes("g-pbr-full")).unwrap();
    let entry = format!("{FULL}material.xml");
    let xml = String::from_utf8(doc.entry(&entry).unwrap().to_vec()).unwrap();
    assert!(xml.contains("path=\"./tex.png\""), "{xml}");
    let xml = xml.replace("path=\"./tex.png\"", &format!("path=\"{FULL}tex.png\""));
    doc.set_entry(&entry, xml.into_bytes());
    let m = Model::parse(&doc.write().unwrap()).unwrap();
    assert_eq!(slots(pbr(&m))[0].path, format!("{FULL}tex.png"));
    assert!(!slots(pbr(&m))[0].png.is_empty(), "the image is read");

    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    assert_images_kept("a whole entry name", &m, &written);
}

/// A whole entry name in another material's folder is written there when
/// the slot holds its image. It is refused without an image, in another
/// spelling of the folder's case, in a folder of no material, and where it
/// names another material's XML.
#[test]
fn a_slot_in_another_folder_is_written_only_with_its_image() {
    let mut wrong = Vec::new();
    for (path, image, accepted) in [
        ("materials/Default/tex.png", true, true),
        ("materials/Default/tex.png", false, false),
        ("materials/default/tex.png", true, false),
        ("materials/default/tex.png", false, false),
        ("materials/DEFAULT/other.png", true, false),
        ("materials/DEFAULT/other.png", false, false),
        ("materials/Elsewhere/tex.png", true, false),
        ("materials/Elsewhere/tex.png", false, false),
        ("materials/Default/material.xml", true, false),
        ("materials/Default/../Elsewhere/tex.png", true, false),
    ] {
        let mut m = model("g-pbr-full");
        assert!(m.materials.iter().any(|x| matches!(
            x,
            skpwright::unstable::raw::Material::Solid { name, .. } if name == "Default"
        )));
        set_metallic_path(&mut m, path.into());
        if !image {
            m.features.material_pbr[0]
                .1
                .metallic
                .as_mut()
                .unwrap()
                .png
                .clear();
        }
        match (Document::from_model_with(&m, env()), accepted) {
            (Ok(doc), true) => {
                let written = doc.write().unwrap();
                assert_images_kept(path, &m, &written);
                let back = Model::parse(&written).unwrap();
                assert_eq!(slots(pbr(&back))[0].path, path);
            }
            (Err(e), true) => wrong.push(format!("{path}, image {image}: refused: {e}")),
            (Ok(_), false) => wrong.push(format!("{path}, image {image}: written")),
            (Err(_), false) => {}
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// ------------------------------- a slot image in another material's folder

/// The index of the material named `name`.
fn material_at(m: &Model, name: &str) -> usize {
    (0..m.materials.len())
        .find(|&i| material_name(m, i) == name)
        .unwrap_or_else(|| panic!("material {name}"))
}

/// The properties of the material named `name`.
fn pbr_named<'a>(m: &'a Model, name: &str) -> &'a PbrMaterial {
    let at = material_at(m, name);
    let found = m.features.material_pbr.iter().find(|p| p.0 == at);
    &found.unwrap_or_else(|| panic!("properties of {name}")).1
}

/// `g-pbr-full` with a second material, `PbrTwo`, whose one slot is a
/// normal map holding the same image as the first material's.
fn two_pbr_materials() -> Model {
    let mut m = model("g-pbr-full");
    let first = material_at(&m, "PbrFull");
    let mut second = m.materials[first].clone();
    match &mut second {
        skpwright::unstable::raw::Material::Solid { name, .. } => *name = "PbrTwo".into(),
        _ => panic!("a solid material"),
    }
    let mut p = pbr(&m).clone();
    (p.metallic, p.roughness, p.occlusion) = (None, None, None);
    m.features.material_pbr.push((m.materials.len(), p));
    m.materials.push(second);
    m
}

/// `file` with the normal map of the material in folder `user` pointed at
/// the whole entry name `target`, and its own member removed: the layout a
/// SketchUp web-app save keeps for a shared normal map.
fn normal_pointed_at(file: &[u8], user: &str, target: &str) -> Vec<u8> {
    let mut doc = Document::open(file).unwrap();
    let entry = format!("materials/{user}/material.xml");
    let xml = String::from_utf8(doc.entry(&entry).unwrap().to_vec()).unwrap();
    let element = xml
        .split('<')
        .find(|e| e.starts_with("mat:normal_texture "))
        .expect("a normal map");
    let at = element.find("path=\"./").expect("a relative path");
    let value = &element[at + "path=\"./".len()..];
    let member = &value[..value.find('"').unwrap()];
    let new = element.replace(
        &format!("path=\"./{member}\""),
        &format!("path=\"{target}\""),
    );
    doc.set_entry(&entry, xml.replace(element, &new).into_bytes());
    assert!(doc.remove_entry(&format!("materials/{user}/{member}")));
    doc.write().unwrap()
}

/// The image members in the folder of the material `folder`.
fn images_in(file: &[u8], folder: &str) -> Vec<String> {
    let prefix = format!("materials/{folder}/");
    Document::open(file)
        .unwrap()
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with(&prefix) && !n.ends_with(".xml"))
        .map(str::to_string)
        .collect()
}

/// Read `file`, where `user`'s normal map is at `target`, and rewrite it:
/// the image is read, the path stays and no second member is made.
fn shared_slot_is_kept(file: &[u8], user: &str, target: &str, image: &[u8]) {
    let m = Model::parse(file).unwrap();
    assert_no_diagnostics(target, &m);
    let normal = |m: &Model| {
        let t = pbr_named(m, user).normal.clone().expect("a normal map");
        (t.path, t.png)
    };
    assert_eq!(normal(&m), (target.to_string(), image.to_vec()), "read");
    for release in [skpwright::Release::R2025, skpwright::Release::R2027] {
        let (written, _) = m
            .to_archive_with(skpwright::unstable::ArchiveTarget::Release(release), env())
            .unwrap_or_else(|e| panic!("{release:?}: {e}"));
        let back = Model::parse(&written).unwrap();
        assert_no_diagnostics("rewritten", &back);
        assert_eq!(
            normal(&back),
            (target.to_string(), image.to_vec()),
            "{release:?}"
        );
        // The user's own members are those of the input and no other: none
        // for the shared normal map. A 2025 row holds no occlusion texture,
        // so its member goes with it.
        let mut own = images_in(file, user);
        if release == skpwright::Release::R2025 {
            if let Some(t) = &pbr_named(&m, user).occlusion {
                let member = format!("materials/{user}/{}", t.path.trim_start_matches("./"));
                assert!(own.contains(&member), "{member} in {own:?}");
                own.retain(|n| *n != member);
            }
        }
        own.sort();
        let mut got = images_in(&written, user);
        got.sort();
        assert_eq!(got, own, "{release:?}: the user's own members");
    }
}

/// The member belongs to the normal map of another material, before or
/// after the one that points at it.
#[test]
fn a_slot_image_shared_from_another_material_is_read_and_rewritten() {
    let m = two_pbr_materials();
    let image = pbr_named(&m, "PbrTwo").normal.clone().unwrap().png;
    let file = write_model(&m);
    for (user, owner) in [("PbrTwo", "PbrFull"), ("PbrFull", "PbrTwo")] {
        let own = pbr_named(&Model::parse(&file).unwrap(), owner)
            .normal
            .clone()
            .unwrap()
            .path;
        let target = format!("materials/{owner}/{}", own.trim_start_matches("./"));
        let shared = normal_pointed_at(&file, user, &target);
        shared_slot_is_kept(&shared, user, &target, &image);
    }
}

/// The member is another material's texture image.
#[test]
fn a_slot_image_shared_with_another_materials_texture_is_read_and_rewritten() {
    let mut m = two_pbr_materials();
    let image = pbr_named(&m, "PbrTwo").normal.clone().unwrap().png;
    let first = material_at(&m, "PbrFull");
    m.materials[first] = skpwright::unstable::raw::Material::Textured {
        name: "PbrFull".into(),
        texture: Some("own.png".into()),
        applied_size_in: Some((1.0, 1.0)),
        jpeg_quality: None,
        image_bytes: Some(image.clone()),
        avg_rgba: Some([180, 180, 40, 255]),
        colorized: false,
        texture_avg_rgba: Some([180, 180, 40, 255]),
        colorize_type: 0,
        opacity: 1.0,
    };
    let target = "materials/PbrFull/own.png";
    let shared = normal_pointed_at(&write_model(&m), "PbrTwo", target);
    shared_slot_is_kept(&shared, "PbrTwo", target, &image);
}

/// Two different images cannot share the member.
#[test]
fn a_slot_with_another_image_at_another_materials_member_is_refused() {
    let mut m = two_pbr_materials();
    let second = &mut m.features.material_pbr[1].1;
    let normal = second.normal.as_mut().unwrap();
    normal.path = "materials/PbrFull/tex_2.png".into();
    normal.png.push(0);
    assert!(Document::from_model_with(&m, env()).is_err());
}

// --------------------------------------------------------------- image ids

/// (element, id) of every image of the material in `folder`.
fn image_ids(file: &[u8], folder: &str) -> Vec<(String, u32)> {
    let doc = Document::open(file).unwrap();
    let entry = doc.entry(&format!("materials/{folder}/material.xml"));
    let xml = String::from_utf8(entry.expect("material.xml").to_vec()).unwrap();
    xml.split('<')
        .filter_map(|e| {
            let name = e.split_whitespace().next()?;
            let image = name == "mat:image" || name.ends_with("_texture");
            let id = e.split_once(" id=\"")?.1.split_once('"')?.0;
            image.then(|| (name.to_string(), id.parse().unwrap()))
        })
        .collect()
}

/// `g-pbr-full` with its material textured, keeping the slots `keep` of the
/// four, numbered as given.
fn textured_pbr(keep: &[(usize, u32)]) -> Model {
    let mut m = model("g-pbr-full");
    let first = material_at(&m, "PbrFull");
    let image = slots(pbr(&m))[0].png.clone();
    m.materials[first] = skpwright::unstable::raw::Material::Textured {
        name: "PbrFull".into(),
        texture: Some("own.png".into()),
        applied_size_in: Some((1.0, 1.0)),
        jpeg_quality: None,
        image_bytes: Some(image),
        avg_rgba: Some([180, 180, 40, 255]),
        colorized: false,
        texture_avg_rgba: Some([180, 180, 40, 255]),
        colorize_type: 0,
        opacity: 1.0,
    };
    let p = &mut m.features.material_pbr[0].1;
    for (i, slot) in [
        &mut p.metallic,
        &mut p.roughness,
        &mut p.normal,
        &mut p.occlusion,
    ]
    .into_iter()
    .enumerate()
    {
        match keep.iter().find(|k| k.0 == i) {
            Some(k) => slot.as_mut().expect("a slot").id = k.1,
            None => *slot = None,
        }
    }
    m
}

/// Every image of one `material.xml` has an id of its own, and the texture
/// image keeps 1. A SketchUp web-app save renumbers a slot that repeats it.
#[test]
fn the_texture_and_slot_images_of_a_material_have_distinct_ids() {
    let mut repeated = Vec::new();
    for keep in [
        &[(2, 1)][..],
        &[(0, 1), (1, 2), (2, 3), (3, 4)],
        &[(0, 2), (2, 2)],
    ] {
        let written = write_model(&textured_pbr(keep));
        let ids = image_ids(&written, "PbrFull");
        assert_eq!(ids.len(), keep.len() + 1, "{ids:?}");
        assert_eq!(ids[0], ("mat:image".to_string(), 1), "{ids:?}");
        let mut seen: Vec<u32> = ids.iter().map(|i| i.1).collect();
        seen.sort_unstable();
        seen.dedup();
        if seen.len() != ids.len() {
            repeated.push(format!("{keep:?}: {ids:?}"));
        }
        assert_no_diagnostics("textured", &Model::parse(&written).unwrap());
    }
    assert!(repeated.is_empty(), "an id twice: {repeated:#?}");
}

/// An id that repeats no other is written as the model holds it.
#[test]
fn a_slot_id_of_its_own_is_kept() {
    let written = write_model(&textured_pbr(&[(2, 2)]));
    assert_eq!(
        image_ids(&written, "PbrFull"),
        [
            ("mat:image".to_string(), 1),
            ("mat:normal_texture".to_string(), 2)
        ]
    );
}

/// Folders are one whatever their case: the material's own folder in another
/// spelling is refused, or written without a second folder.
#[test]
fn a_slot_in_the_own_folder_under_another_case_makes_no_second_folder() {
    let mut m = model("g-pbr-full");
    set_metallic_path(&mut m, "materials/pbrfull/tex.png".into());
    if let Ok(doc) = Document::from_model_with(&m, env()) {
        let written = doc.write().unwrap();
        assert_images_kept("another case", &m, &written);
        let doc = Document::open(&written).unwrap();
        let other: Vec<&str> = doc
            .entry_names()
            .into_iter()
            .filter(|n| n.to_lowercase().starts_with(&FULL.to_lowercase()) && !n.starts_with(FULL))
            .collect();
        assert!(other.is_empty(), "{other:?}");
    }
}

/// A bare name is relative to the material's folder, as a `./` path is.
#[test]
fn a_slot_given_as_a_bare_name_keeps_its_image() {
    let mut m = model("g-pbr-full");
    set_metallic_path(&mut m, "tex.png".into());
    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    assert_images_kept("a bare name", &m, &written);
}

#[test]
fn a_bare_slot_name_in_a_file_is_read_from_the_materials_folder() {
    let mut doc = Document::open(&bytes("g-pbr-full")).unwrap();
    let entry = format!("{FULL}material.xml");
    let xml = String::from_utf8(doc.entry(&entry).unwrap().to_vec()).unwrap();
    assert!(xml.contains("path=\"./tex.png\""), "{xml}");
    let xml = xml.replace("path=\"./tex.png\"", "path=\"tex.png\"");
    doc.set_entry(&entry, xml.into_bytes());
    let image = doc.entry(&format!("{FULL}tex.png")).unwrap().to_vec();
    let m = Model::parse(&doc.write().unwrap()).unwrap();
    assert_eq!(slots(pbr(&m))[0].path, "tex.png");
    assert_eq!(slots(pbr(&m))[0].png, image);
}

/// The material's XML under another spelling of its name is its XML still.
#[test]
fn a_slot_named_like_the_definition_in_another_case_is_refused() {
    for path in [
        "./Material.XML".to_string(),
        "MATERIAL.xml".to_string(),
        format!("{FULL}Material.xml"),
    ] {
        let mut m = model("g-pbr-full");
        set_metallic_path(&mut m, path.clone());
        assert!(Document::from_model_with(&m, env()).is_err(), "{path}");
    }
}

fn set_metallic_path(m: &mut Model, path: String) {
    m.features.material_pbr[0].1.metallic.as_mut().unwrap().path = path;
}

#[test]
fn the_definition_given_as_a_whole_entry_name_is_refused() {
    let mut m = model("g-pbr-full");
    set_metallic_path(&mut m, format!("{FULL}material.xml"));
    assert!(Document::from_model_with(&m, env()).is_err());
}

#[test]
fn the_texture_given_as_a_whole_entry_name_is_refused() {
    let write = |m: &Model| Document::from_model_with(m, env());
    let mut m = model("g-pbr-full");
    let index = m.features.material_pbr[0].0;
    m.materials[index] = skpwright::unstable::raw::Material::Textured {
        name: "PbrFull".into(),
        texture: Some("own.png".into()),
        applied_size_in: Some((10.0, 10.0)),
        jpeg_quality: None,
        image_bytes: Some(slots(pbr(&m))[1].png.clone()),
        avg_rgba: Some([180, 180, 40, 255]),
        colorized: false,
        texture_avg_rgba: Some([180, 180, 40, 255]),
        colorize_type: 0,
        opacity: 1.0,
    };
    assert!(write(&m).is_ok(), "the material without a shared name");
    set_metallic_path(&mut m, "./own.png".into());
    assert!(write(&m).is_err(), "the texture in the folder");
    set_metallic_path(&mut m, format!("{FULL}own.png"));
    assert!(write(&m).is_err(), "the texture by its entry name");
}

#[test]
fn two_images_at_one_entry_named_in_both_forms_are_refused() {
    let mut m = model("g-pbr-full");
    let p = &mut m.features.material_pbr[0].1;
    assert_eq!(p.metallic.as_ref().unwrap().path, "./tex.png");
    p.roughness.as_mut().unwrap().path = format!("{FULL}tex.png");
    p.roughness.as_mut().unwrap().png.push(0);
    assert!(Document::from_model_with(&m, env()).is_err());
}

#[test]
fn an_environment_entry_named_in_another_case_is_refused() {
    for name in [
        "Thumbnail.jpg",
        "./THUMBNAIL.JPG",
        "ENVIRONMENT.xml",
        "./Environment.Xml",
    ] {
        let mut m = model("g-env");
        m.features.environments[0].image.path = name.into();
        assert!(Document::from_model_with(&m, env()).is_err(), "{name}");
    }
}

#[test]
fn a_slot_named_like_the_texture_in_another_case_is_refused() {
    let mut m = model("g-pbr-full");
    let index = m.features.material_pbr[0].0;
    m.materials[index] = skpwright::unstable::raw::Material::Textured {
        name: "PbrFull".into(),
        texture: Some("own.png".into()),
        applied_size_in: Some((10.0, 10.0)),
        jpeg_quality: None,
        image_bytes: Some(slots(pbr(&m))[1].png.clone()),
        avg_rgba: Some([180, 180, 40, 255]),
        colorized: false,
        texture_avg_rgba: Some([180, 180, 40, 255]),
        colorize_type: 0,
        opacity: 1.0,
    };
    for path in [
        "./OWN.png".to_string(),
        "Own.PNG".to_string(),
        format!("{FULL}OWN.PNG"),
    ] {
        set_metallic_path(&mut m, path.clone());
        assert!(Document::from_model_with(&m, env()).is_err(), "{path}");
    }
}

#[test]
fn two_images_at_slot_paths_differing_in_case_are_refused() {
    let mut m = model("g-pbr-full");
    let p = &mut m.features.material_pbr[0].1;
    assert_eq!(p.metallic.as_ref().unwrap().path, "./tex.png");
    p.roughness.as_mut().unwrap().path = "./TEX.png".into();
    p.roughness.as_mut().unwrap().png.push(0);
    assert!(Document::from_model_with(&m, env()).is_err());
}

/// An attribute the writer emits itself cannot be given again: the element
/// would hold it twice.
#[test]
fn an_attribute_named_like_a_fixed_one_is_refused() {
    let refused = |m: &Model| Document::from_model_with(m, env()).is_err();
    let pair = |k: &str| (k.to_string(), "1".to_string());
    let mut written = Vec::new();

    for key in [
        "name",
        "description",
        "ibl_enabled",
        "rotation_angle",
        "skybox_enabled",
        "skybox_gain",
        "reflection_gain",
        "shadow_light_enabled",
        "shadow_light_positionX",
        "shadow_light_positionY",
        "ibl_filename",
    ] {
        let mut m = model("g-env");
        m.features.environments[0].other_attrs.push(pair(key));
        if !refused(&m) {
            written.push(format!("env:environment {key}"));
        }
    }
    for key in [
        "name",
        "type",
        "workflow",
        "colorRed",
        "colorGreen",
        "colorBlue",
        "colorizeType",
        "trans",
        "useTrans",
        "pbrPromoState",
        "hasTexture",
    ] {
        let mut m = model("g-pbr-full");
        m.features.material_pbr[0]
            .1
            .other_material_attrs
            .push(pair(key));
        if !refused(&m) {
            written.push(format!("mat:material {key}"));
        }
    }
    for key in ["xScale", "yScale"] {
        let mut m = model("g-pbr-full");
        m.features.material_pbr[0].1.other_pbr_attrs.push(pair(key));
        if !refused(&m) {
            written.push(format!("mat:pbrMR {key}"));
        }
    }
    for key in ["id", "path", "file_name"] {
        let mut m = model("g-pbr-full");
        m.features.material_pbr[0]
            .1
            .metallic
            .as_mut()
            .unwrap()
            .other_attrs
            .push(pair(key));
        if !refused(&m) {
            written.push(format!("texture {key}"));
        }
    }
    assert!(written.is_empty(), "written twice: {written:?}");
}

/// The image path of an environment is relative to its folder whether or not
/// it starts with `./`, on write and on read.
#[test]
fn an_environment_image_given_as_a_bare_name_keeps_its_image() {
    let mut m = model("g-env");
    let want = m.features.environments[0].hdr.clone();
    assert_eq!(m.features.environments[0].image.path, "./sky.hdr");
    m.features.environments[0].image.path = "sky.hdr".into();
    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    let doc = Document::open(&written).unwrap();
    let images: Vec<&str> = doc
        .entry_names()
        .into_iter()
        .filter(|n| n.ends_with("sky.hdr"))
        .collect();
    assert!(
        matches!(images[..], [n] if n.starts_with("environments/") && n.split('/').count() == 3),
        "{images:?}"
    );
    let back = Model::parse(&written).unwrap();
    assert_no_diagnostics("a bare name", &back);
    assert_eq!(back.features.environments[0].image.path, "sky.hdr");
    assert_eq!(back.features.environments[0].hdr, want);
}

#[test]
fn a_bare_environment_image_name_in_a_file_is_read_from_its_folder() {
    let mut doc = Document::open(&bytes("g-env")).unwrap();
    let entry = doc
        .entry_names()
        .into_iter()
        .find(|n| n.ends_with("/environment.xml"))
        .expect("an environment")
        .to_string();
    let xml = String::from_utf8(doc.entry(&entry).unwrap().to_vec()).unwrap();
    assert!(xml.contains("path=\"./sky.hdr\""), "{xml}");
    let xml = xml.replace("path=\"./sky.hdr\"", "path=\"sky.hdr\"");
    doc.set_entry(&entry, xml.into_bytes());
    let m = Model::parse(&doc.write().unwrap()).unwrap();
    assert_no_diagnostics("a bare name", &m);
    assert_eq!(
        m.features.environments[0].hdr,
        model("g-env").features.environments[0].hdr
    );
}

/// A key given twice in one list would be written twice on its element.
#[test]
fn a_key_repeated_in_one_list_is_refused() {
    type Add = fn(&mut Model, (String, String));
    let lists: [(&str, &str, Add); 4] = [
        ("env:environment", "g-env", |m, a| {
            m.features.environments[0].other_attrs.push(a)
        }),
        ("mat:material", "g-pbr-full", |m, a| {
            m.features.material_pbr[0].1.other_material_attrs.push(a)
        }),
        ("mat:pbrMR", "g-pbr-full", |m, a| {
            m.features.material_pbr[0].1.other_pbr_attrs.push(a)
        }),
        ("texture", "g-pbr-full", |m, a| {
            let p = &mut m.features.material_pbr[0].1;
            p.metallic.as_mut().unwrap().other_attrs.push(a)
        }),
    ];
    let mut written = Vec::new();
    for (what, file, add) in lists {
        for second in ["1", "2"] {
            let mut m = model(file);
            add(&mut m, ("extra".into(), "1".into()));
            assert!(
                Document::from_model_with(&m, env()).is_ok(),
                "{what}: one is written"
            );
            add(&mut m, ("extra".into(), second.into()));
            if Document::from_model_with(&m, env()).is_ok() {
                written.push(format!("{what} {second}"));
            }
        }
    }
    assert!(written.is_empty(), "written twice: {written:?}");
}

fn write_model(m: &Model) -> Vec<u8> {
    Document::from_model_with(m, env())
        .unwrap_or_else(|e| panic!("{e}"))
        .write()
        .unwrap()
}

/// The entries under `environments/`.
fn environment_entries(written: &[u8]) -> Vec<String> {
    Document::open(written)
        .unwrap()
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with("environments/"))
        .map(str::to_string)
        .collect()
}

/// An environment with an empty image path is written without an image.
#[test]
fn an_environment_with_an_empty_image_path_is_written_without_an_image() {
    for keep_bytes in [false, true] {
        let mut m = model("g-env");
        let e = &mut m.features.environments[0];
        e.image = Default::default();
        assert_eq!(e.image.path, "");
        if !keep_bytes {
            e.hdr.clear();
        }
        let written = write_model(&m);
        let extra: Vec<String> = environment_entries(&written)
            .into_iter()
            .filter(|n| !n.ends_with("/environment.xml") && !n.ends_with("/thumbnail.jpg"))
            .collect();
        assert!(extra.is_empty(), "bytes {keep_bytes}: {extra:?}");
        let back = Model::parse(&written).unwrap();
        assert_no_diagnostics("an empty image path", &back);
        let [e] = &back.features.environments[..] else {
            panic!("one environment")
        };
        assert_eq!(e.name, m.features.environments[0].name);
        assert_eq!(e.image.path, "");
        assert!(e.hdr.is_empty());
        // What was read is written again.
        let again = Model::parse(&write_model(&back)).unwrap();
        assert_eq!(again.features.environments, back.features.environments);
    }
}

/// Without a thumbnail an environment's folder is found from its name, and
/// two names can give one folder name.
#[test]
fn environments_whose_folder_names_collide_keep_their_own_image() {
    for names in [["a/b", "a_b"], ["a_b", "a/b"]] {
        let mut m = model("g-env");
        let mut first = m.features.environments[0].clone();
        first.thumbnail = None;
        let mut second = first.clone();
        first.name = names[0].into();
        first.hdr = b"first image".to_vec();
        second.name = names[1].into();
        second.hdr = b"second image, another".to_vec();
        m.features.environments = vec![first, second];
        let back = Model::parse(&write_model(&m)).unwrap();
        assert_no_diagnostics(names[0], &back);
        let got: Vec<(&str, &[u8])> = back
            .features
            .environments
            .iter()
            .map(|e| (e.name.as_str(), e.hdr.as_slice()))
            .collect();
        let want: Vec<(&str, &[u8])> = m
            .features
            .environments
            .iter()
            .map(|e| (e.name.as_str(), e.hdr.as_slice()))
            .collect();
        assert_eq!(got, want, "{names:?}");
    }
}

/// XML drops a character it cannot carry, so the path would name another
/// entry than the one written.
#[test]
fn an_environment_image_path_xml_cannot_carry_is_refused() {
    let mut written = Vec::new();
    for c in ['\u{1}', '\u{0}', '\u{1f}', '\u{fffe}', '\u{ffff}'] {
        for image in [true, false] {
            let mut m = model("g-env");
            let e = &mut m.features.environments[0];
            e.image.path = format!("./s{c}ky.hdr");
            if !image {
                e.hdr.clear();
            }
            if Document::from_model_with(&m, env()).is_ok() {
                written.push(format!("{c:?}, image {image}"));
            }
        }
    }
    assert!(written.is_empty(), "written: {written:?}");
}

/// The folder of the one environment of `g-env`, as written.
fn environment_folder() -> String {
    let entry = environment_entries(&write_model(&model("g-env")))
        .into_iter()
        .find(|n| n.ends_with("/environment.xml"))
        .expect("an environment");
    entry.strip_suffix("environment.xml").unwrap().to_string()
}

/// A path can be the whole entry name, as a physically based slot's can.
#[test]
fn an_environment_image_given_as_a_whole_entry_name_keeps_its_image() {
    let folder = environment_folder();
    let mut m = model("g-env");
    let want = m.features.environments[0].hdr.clone();
    let path = format!("{folder}sky.hdr");
    m.features.environments[0].image.path = path.clone();
    let written = write_model(&m);
    let images: Vec<String> = environment_entries(&written)
        .into_iter()
        .filter(|n| n.ends_with("sky.hdr"))
        .collect();
    assert_eq!(images, std::slice::from_ref(&path));
    let back = Model::parse(&written).unwrap();
    assert_no_diagnostics("a whole entry name", &back);
    assert_eq!(back.features.environments[0].image.path, path);
    assert_eq!(back.features.environments[0].hdr, want);
}

#[test]
fn an_environment_image_in_another_folder_is_refused() {
    let folder = environment_folder();
    let mut written = Vec::new();
    for path in [
        "environments/Elsewhere/sky.hdr".to_string(),
        format!("{folder}../Elsewhere/sky.hdr"),
        format!("{folder}environment.xml"),
        format!("{folder}Thumbnail.jpg"),
    ] {
        for image in [true, false] {
            let mut m = model("g-env");
            m.features.environments[0].image.path = path.clone();
            if !image {
                m.features.environments[0].hdr.clear();
            }
            if Document::from_model_with(&m, env()).is_ok() {
                written.push(format!("{path}, image {image}"));
            }
        }
    }
    // Another environment's folder.
    let mut m = model("g-env");
    let mut other = m.features.environments[0].clone();
    other.name = "Other".into();
    other.image.path = format!("{folder}other.hdr");
    m.features.environments.push(other);
    if Document::from_model_with(&m, env()).is_ok() {
        written.push("the first environment's folder".into());
    }
    assert!(written.is_empty(), "written: {written:?}");
}

/// The XML cannot carry every character a name can hold, and an environment
/// whose XML does not carry its record's name is not found again. The write
/// is refused, or the image comes back.
#[test]
fn an_environment_name_xml_cannot_carry_is_refused_or_keeps_its_image() {
    let mut lost = Vec::new();
    for c in ['\u{1}', '\u{1f}', '\u{fffe}', '\u{ffff}'] {
        for thumbnail in [true, false] {
            let mut m = model("g-env");
            let e = &mut m.features.environments[0];
            e.name = format!("s{c}ky");
            if !thumbnail {
                e.thumbnail = None;
            }
            let want = e.hdr.clone();
            assert!(!want.is_empty());
            let Ok(doc) = Document::from_model_with(&m, env()) else {
                continue;
            };
            let back = Model::parse(&doc.write().unwrap()).unwrap();
            let kept = matches!(&back.features.environments[..], [e] if e.hdr == want);
            if !kept || !back.diagnostics.is_empty() {
                lost.push(format!(
                    "{c:?}, thumbnail {thumbnail}: image kept {kept}, {:?}",
                    back.diagnostics
                ));
            }
        }
    }
    assert!(lost.is_empty(), "written and lost: {lost:#?}");
}

/// `file` with `from`, found once in the XML entry `entry`, replaced by
/// `to`, and with the entries `add`.
fn patched(file: &[u8], entry: &str, from: &str, to: &str, add: &[(&str, &[u8])]) -> Vec<u8> {
    let mut doc = Document::open(file).unwrap();
    let xml = String::from_utf8(doc.entry(entry).unwrap().to_vec()).unwrap();
    assert_eq!(xml.matches(from).count(), 1, "{from} in {xml}");
    let xml = xml.replace(from, to);
    doc.set_entry(entry, xml.into_bytes());
    for (name, data) in add {
        doc.set_entry(name, data.to_vec());
    }
    doc.write().unwrap()
}

/// A slot path into another material's folder is read where the entry is
/// there, and a rewrite keeps image and path. In another spelling of the
/// folder's case, in a folder of no material, or climbing out through `..`,
/// it is reported.
#[test]
fn a_slot_path_into_another_folder_in_a_file_is_read_or_reported() {
    let file = bytes("g-pbr-full");
    assert_no_diagnostics("as saved", &model("g-pbr-full"));
    let entry = format!("{FULL}material.xml");
    let image = Document::open(&file)
        .unwrap()
        .entry(&format!("{FULL}tex.png"))
        .unwrap()
        .to_vec();
    // The image the slot named before goes with the path, or it would be an
    // entry nothing names.
    let with_path = |path: &str| {
        let file = patched(
            &file,
            &entry,
            "path=\"./tex.png\"",
            &format!("path=\"{path}\""),
            &[(path, &image)],
        );
        let mut doc = Document::open(&file).unwrap();
        assert!(doc.remove_entry(&format!("{FULL}tex.png")));
        doc.write().unwrap()
    };
    let mut silent = Vec::new();
    for path in [
        "materials/default/other.png",
        "materials/Elsewhere/tex.png",
        "materials/Default/../Elsewhere/tex.png",
    ] {
        if Model::parse(&with_path(path))
            .unwrap()
            .diagnostics
            .is_empty()
        {
            silent.push(path);
        }
    }
    assert!(silent.is_empty(), "read without a diagnostic: {silent:?}");

    let path = "materials/Default/other.png";
    let m = Model::parse(&with_path(path)).unwrap();
    assert_no_diagnostics(path, &m);
    assert_eq!(slots(pbr(&m))[0].path, path);
    assert_eq!(slots(pbr(&m))[0].png, image);
    let written = write_model(&m);
    assert_images_kept("another material's folder", &m, &written);
    assert_eq!(slots(pbr(&Model::parse(&written).unwrap()))[0].path, path);
}

/// The same for an environment's image path.
#[test]
fn an_environment_image_path_into_another_folder_in_a_file_is_reported() {
    let mut m = model("g-env");
    let mut other = m.features.environments[0].clone();
    other.name = "Other".into();
    other.image.path = "./other.hdr".into();
    other.hdr = b"the other image".to_vec();
    m.features.environments.push(other);
    let file = write_model(&m);
    assert_no_diagnostics("as written", &Model::parse(&file).unwrap());
    let entries = environment_entries(&file);
    let entry_of = |suffix: &str| {
        entries
            .iter()
            .find(|n| n.ends_with(suffix))
            .unwrap_or_else(|| panic!("{suffix} in {entries:?}"))
            .as_str()
    };
    let first_image = entry_of("/sky.hdr");
    let other_folder = entry_of("/other.hdr").strip_suffix("other.hdr").unwrap();
    let definition = format!("{other_folder}environment.xml");
    let mut silent = Vec::new();
    // Another environment's image, and a folder of no environment.
    for path in [first_image, "environments/Elsewhere/sky.hdr"] {
        let add: &[(&str, &[u8])] = if path == first_image {
            &[]
        } else {
            &[(path, b"a stray image")]
        };
        let written = patched(
            &file,
            &definition,
            "path=\"./other.hdr\"",
            &format!("path=\"{path}\""),
            add,
        );
        if Model::parse(&written).unwrap().diagnostics.is_empty() {
            silent.push(path);
        }
    }
    assert!(silent.is_empty(), "read without a diagnostic: {silent:?}");
}

/// A folder whose XML carries another name than the record is not taken for
/// the record's, and the read says so.
#[test]
fn an_environment_folder_under_another_name_is_reported() {
    let file = bytes("g-env");
    let m = model("g-env");
    let entry = Document::open(&file)
        .unwrap()
        .entry_names()
        .into_iter()
        .find(|n| n.ends_with("/environment.xml"))
        .expect("an environment")
        .to_string();
    let name = format!(" name=\"{}\"", m.features.environments[0].name);
    let written = patched(&file, &entry, &name, " name=\"Another\"", &[]);
    let back = Model::parse(&written).unwrap();
    assert!(!back.diagnostics.is_empty());
}

/// An image path that leaves its folder through `..` is reported when it is
/// read, whether or not the entry it spells is there, and the model that was
/// read can be written.
fn climbing_path_is_reported(
    file: &[u8],
    definition: &str,
    from: &str,
    path: &str,
    entry: &str,
    image: &[u8],
) {
    let mut wrong = Vec::new();
    for present in [false, true] {
        let add: &[(&str, &[u8])] = if present { &[(entry, image)] } else { &[] };
        let written = patched(file, definition, from, &format!("path=\"{path}\""), add);
        let m = Model::parse(&written).unwrap();
        if m.diagnostics.is_empty() {
            wrong.push(format!("entry {present}: read without a diagnostic"));
        }
        if let Err(e) = Document::from_model_with(&m, env()) {
            wrong.push(format!("entry {present}: not written: {e}"));
        }
    }
    assert!(wrong.is_empty(), "{path}: {wrong:#?}");
}

#[test]
fn an_environment_image_path_that_climbs_out_of_its_folder_is_reported() {
    let file = bytes("g-env");
    let folder = environment_folder();
    climbing_path_is_reported(
        &file,
        &format!("{folder}environment.xml"),
        "path=\"./sky.hdr\"",
        "./../Other/x.hdr",
        &format!("{folder}../Other/x.hdr"),
        b"a stray image",
    );
}

#[test]
fn a_slot_path_that_climbs_out_of_its_folder_is_reported() {
    let file = bytes("g-pbr-full");
    let image = Document::open(&file)
        .unwrap()
        .entry(&format!("{FULL}tex.png"))
        .unwrap()
        .to_vec();
    climbing_path_is_reported(
        &file,
        &format!("{FULL}material.xml"),
        "path=\"./tex.png\"",
        "./../Other/tex.png",
        &format!("{FULL}../Other/tex.png"),
        &image,
    );
}

// ------------------------- a slot path at another material's preview

/// A slot never takes the member of another material's preview, in any
/// letter case: the write is refused, or the slot's image goes elsewhere
/// with a note.
#[test]
fn a_slot_at_another_materials_preview_leaves_the_preview() {
    let file = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/pairs/webapp/box-mat-alu.skp"),
    )
    .unwrap();
    let preview = "materials/[Aluminum]/thumbnail.jpg";
    let held = Document::open(&file)
        .unwrap()
        .entry(preview)
        .expect("a preview")
        .to_vec();
    let donor = model("g-pbr-full");
    let image = b"\x89PNG\r\n\x1a\n".to_vec();
    let with_slot = |path: &str| {
        let mut m = Model::parse(&file).unwrap();
        assert_no_diagnostics("box-mat-alu", &m);
        let mut material = donor.materials[material_at(&donor, "PbrFull")].clone();
        match &mut material {
            skpwright::unstable::raw::Material::Solid { name, .. } => *name = "PbrTwo".into(),
            _ => panic!("a solid material"),
        }
        let mut p = pbr(&donor).clone();
        (p.roughness, p.normal, p.occlusion) = (None, None, None);
        let slot = p.metallic.as_mut().expect("a slot");
        slot.path = path.to_string();
        slot.png = image.clone();
        m.features.material_pbr.push((m.materials.len(), p));
        m.materials.push(material);
        m
    };
    let write = |m: &Model| {
        m.to_archive_with(
            skpwright::unstable::ArchiveTarget::Release(skpwright::Release::R2027),
            env(),
        )
    };
    let (control, control_notes) = write(&with_slot("./tex.png")).expect("a slot of its own");
    assert_eq!(
        Document::open(&control).unwrap().entry(preview),
        Some(&held[..]),
        "the preview is carried"
    );

    let mut wrong = Vec::new();
    for path in [
        preview,
        "materials/[Aluminum]/Thumbnail.JPG",
        "materials/[Aluminum]/THUMBNAIL.jpg",
    ] {
        let Ok((written, notes)) = write(&with_slot(path)) else {
            continue;
        };
        let doc = Document::open(&written).unwrap();
        let previews: Vec<(&str, usize)> = doc
            .entry_names()
            .into_iter()
            .filter(|n| n.eq_ignore_ascii_case(preview))
            .map(|n| (n, doc.entry(n).unwrap().len()))
            .collect();
        if previews != [(preview, held.len())] || doc.entry(preview) != Some(&held[..]) {
            wrong.push(format!(
                "{path}: preview members {previews:?}, {} bytes before",
                held.len()
            ));
            continue;
        }
        if notes.iter().all(|n| control_notes.contains(n)) {
            wrong.push(format!("{path}: moved without a note: {notes:?}"));
        }
        let back = Model::parse(&written).unwrap();
        let slot = pbr_named(&back, "PbrTwo").metallic.as_ref();
        if slot.map(|t| &t.png) != Some(&image) {
            wrong.push(format!("{path}: the slot image is lost: {slot:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// ----------------- another material's folder under the name the file has

/// The folder, under `materials/`, of the material `name` in `file`.
fn folder_of(file: &[u8], name: &str) -> String {
    let doc = Document::open(file).unwrap();
    let tag = format!("<mat:material name=\"{name}\" ");
    doc.entry_names()
        .into_iter()
        .filter(|n| {
            n.ends_with("/material.xml")
                && String::from_utf8_lossy(doc.entry(n).unwrap()).contains(&tag)
        })
        .map(|n| n["materials/".len()..n.len() - "/material.xml".len()].to_string())
        .next()
        .unwrap_or_else(|| panic!("the folder of {name}"))
}

/// Give the material in `folder` a normal map at `path`.
fn add_normal_map(doc: &mut Document, folder: &str, path: &str) {
    let entry = format!("materials/{folder}/material.xml");
    let xml = String::from_utf8(doc.entry(&entry).unwrap().to_vec()).unwrap();
    let at = "<mat:metallicFactor>";
    assert_eq!(xml.matches(at).count(), 1, "{xml}");
    let slot =
        format!("<mat:normal_texture id=\"1\" path=\"{path}\" file_name=\"tex.png\"/>\n      ");
    let xml = xml
        .replace(at, &format!("{slot}{at}"))
        .replace(
            "<mat:enable_normal>0</mat:enable_normal>",
            "<mat:enable_normal>1</mat:enable_normal>",
        )
        .replace("workflow=\"0\"", "workflow=\"1\"");
    doc.set_entry(&entry, xml.into_bytes());
}

/// SketchUp's folder names are not all those the writer derives from the
/// material names. A slot naming another material's folder as the file has
/// it is read, and a rewrite points it at that material's image under the
/// folder the rewrite gives it.
#[test]
fn a_slot_in_another_materials_folder_as_the_file_names_it_is_read_and_rewritten() {
    let file = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/2025/material_folder_names_2025.skp"),
    )
    .unwrap();
    assert_no_diagnostics("as saved", &Model::parse(&file).unwrap());
    let image = Document::open(&bytes("g-pbr-full"))
        .unwrap()
        .entry(&format!("{FULL}tex_2.png"))
        .unwrap()
        .to_vec();
    let long = Document::open(&file)
        .unwrap()
        .entry_names()
        .into_iter()
        .find_map(|n| {
            let folder = n
                .strip_prefix("materials/")?
                .strip_suffix("/material.xml")?;
            folder.starts_with("xxx").then(|| folder.to_string())
        })
        .expect("the truncated folder");
    let xml = Document::open(&file)
        .unwrap()
        .entry(&format!("materials/{long}/material.xml"))
        .map(|x| String::from_utf8(x.to_vec()).unwrap())
        .unwrap();
    let long_name = xml
        .split_once("<mat:material name=\"")
        .and_then(|r| r.1.split_once('"'))
        .unwrap()
        .0
        .to_string();

    let mut wrong = Vec::new();
    // (owner, user), by material name.
    for (owner, user) in [
        ("a_b", "a/b"),
        ("a*b", "a/b"),
        (".", "a/b"),
        (long_name.as_str(), "a/b"),
    ] {
        let owner_folder = folder_of(&file, owner);
        let target = format!("materials/{owner_folder}/tex.png");
        let mut doc = Document::open(&file).unwrap();
        add_normal_map(&mut doc, &owner_folder, "./tex.png");
        doc.set_entry(&target, image.clone());
        add_normal_map(&mut doc, &folder_of(&file, user), &target);
        let m = Model::parse(&doc.write().unwrap()).unwrap();
        if !m.diagnostics.is_empty() {
            wrong.push(format!("{target}: read: {:?}", m.diagnostics));
            continue;
        }
        let normal = |m: &Model, name: &str| pbr_named(m, name).normal.clone().unwrap();
        assert_eq!(normal(&m, user).png, image, "{target}: read");
        assert_eq!(normal(&m, owner).png, image, "{target}: read");
        for release in [skpwright::Release::R2025, skpwright::Release::R2027] {
            let written = match m
                .to_archive_with(skpwright::unstable::ArchiveTarget::Release(release), env())
            {
                Ok(w) => w.0,
                Err(e) => {
                    wrong.push(format!("{target}, {release:?}: {e}"));
                    continue;
                }
            };
            let back = Model::parse(&written).unwrap();
            assert_no_diagnostics(&target, &back);
            let now = folder_of(&written, owner);
            let path = normal(&back, user).path;
            assert!(
                path.starts_with(&format!("materials/{now}/")),
                "{target}, {release:?}: {path:?} is not in {now:?}"
            );
            assert_eq!(
                Document::open(&written).unwrap().entry(&path),
                Some(&image[..]),
                "{target}, {release:?}: {path}"
            );
            assert_eq!(normal(&back, user).png, image, "{target}, {release:?}");
            assert_eq!(normal(&back, owner).png, image, "{target}, {release:?}");
            let own = images_in(&written, &folder_of(&written, user));
            assert!(own.is_empty(), "{target}, {release:?}: {own:?}");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// ------------------ renaming and removing materials whose images are read

fn set_name(m: &mut Model, from: &str, to: &str) {
    let at = material_at(m, from);
    match &mut m.materials[at] {
        skpwright::unstable::raw::Material::Solid { name, .. }
        | skpwright::unstable::raw::Material::Textured { name, .. } => *name = to.into(),
    }
}

/// Remove the material `name`, with everything that names it by index.
fn remove_material(m: &mut Model, name: &str) {
    let at = material_at(m, name);
    m.materials.remove(at);
    let moved = |i: usize| if i > at { i - 1 } else { i };
    m.features.material_pbr.retain(|p| p.0 != at);
    for p in &mut m.features.material_pbr {
        p.0 = moved(p.0);
    }
    m.features.material_hatch.retain(|h| h.0 != at);
    for h in &mut m.features.material_hatch {
        h.0 = moved(h.0);
    }
    m.material_links.retain(|l| l.1 != at);
    for l in &mut m.material_links {
        l.1 = moved(l.1);
    }
    m.current_material = m.current_material.filter(|&i| i != at).map(moved);
}

/// The slot images of every physically based material, by material name.
fn slot_images(m: &Model) -> Vec<(String, [Option<Vec<u8>>; 4])> {
    let mut all: Vec<_> = m
        .features
        .material_pbr
        .iter()
        .map(|(i, p)| {
            let images = [&p.metallic, &p.roughness, &p.normal, &p.occlusion]
                .map(|t| t.as_ref().map(|t| t.png.clone()));
            (material_name(m, *i).to_string(), images)
        })
        .collect();
    all.sort();
    all
}

/// Write the edited `m`: it is written, reads without a diagnostic, and
/// every slot holds the image it held.
fn written_with_images(what: &str, m: &Model) -> Result<(), String> {
    let (written, _) = m
        .to_archive_with(
            skpwright::unstable::ArchiveTarget::Release(skpwright::Release::R2027),
            env(),
        )
        .map_err(|e| format!("{what}: refused: {e}"))?;
    let back = Model::parse(&written).unwrap();
    if !back.diagnostics.is_empty() {
        return Err(format!("{what}: {:?}", back.diagnostics));
    }
    let size = |m: &Model| -> Vec<(String, [Option<usize>; 4])> {
        slot_images(m)
            .into_iter()
            .map(|(n, s)| (n, s.map(|t| t.map(|t| t.len()))))
            .collect()
    };
    if slot_images(&back) != slot_images(m) {
        return Err(format!(
            "{what}: images {:?}, were {:?}",
            size(&back),
            size(m)
        ));
    }
    Ok(())
}

/// A file as read where the normal map of `user` is the member of `owner`'s
/// normal map.
fn read_sharing_a_slot(user: &str, owner: &str) -> Model {
    let file = write_model(&two_pbr_materials());
    let own = pbr_named(&Model::parse(&file).unwrap(), owner)
        .normal
        .clone()
        .unwrap()
        .path;
    let target = format!("materials/{owner}/{}", own.trim_start_matches("./"));
    let m = Model::parse(&normal_pointed_at(&file, user, &target)).unwrap();
    assert_no_diagnostics(&target, &m);
    m
}

/// A file as read where the normal map of `PbrTwo` is the texture of
/// `PbrFull`.
fn read_sharing_a_texture() -> Model {
    let mut m = two_pbr_materials();
    let image = pbr_named(&m, "PbrTwo").normal.clone().unwrap().png;
    let first = material_at(&m, "PbrFull");
    m.materials[first] = skpwright::unstable::raw::Material::Textured {
        name: "PbrFull".into(),
        texture: Some("own.png".into()),
        applied_size_in: Some((1.0, 1.0)),
        jpeg_quality: None,
        image_bytes: Some(image),
        avg_rgba: Some([180, 180, 40, 255]),
        colorized: false,
        texture_avg_rgba: Some([180, 180, 40, 255]),
        colorize_type: 0,
        opacity: 1.0,
    };
    let file = normal_pointed_at(&write_model(&m), "PbrTwo", "materials/PbrFull/own.png");
    let m = Model::parse(&file).unwrap();
    assert_no_diagnostics("a shared texture", &m);
    m
}

/// The files of the sharing tests, each with the material that owns the
/// shared member.
fn sharing_reads() -> [(&'static str, Model, &'static str); 3] {
    [
        (
            "owner first",
            read_sharing_a_slot("PbrTwo", "PbrFull"),
            "PbrFull",
        ),
        (
            "owner last",
            read_sharing_a_slot("PbrFull", "PbrTwo"),
            "PbrTwo",
        ),
        ("a texture", read_sharing_a_texture(), "PbrFull"),
    ]
}

#[test]
fn renaming_the_owner_of_a_shared_image_leaves_the_model_writable() {
    let mut wrong = Vec::new();
    for (what, mut m, owner) in sharing_reads() {
        set_name(&mut m, owner, "Renamed");
        wrong.extend(written_with_images(what, &m).err());
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn removing_the_owner_of_a_shared_image_leaves_the_model_writable() {
    let mut wrong = Vec::new();
    for (what, mut m, owner) in sharing_reads() {
        remove_material(&mut m, owner);
        wrong.extend(written_with_images(what, &m).err());
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The owner, `a/b`, has a namesake, `a:b`, whose folder takes the owner's
/// name once the owner is gone, with another image at the same member.
#[test]
fn removing_the_owner_of_a_shared_image_before_its_namesake_keeps_each_image() {
    let mut m = two_pbr_materials();
    let mut namesake = m.materials[material_at(&m, "PbrTwo")].clone();
    match &mut namesake {
        skpwright::unstable::raw::Material::Solid { name, .. } => *name = "a:b".into(),
        _ => panic!("a solid material"),
    }
    let mut p = pbr_named(&m, "PbrTwo").clone();
    p.normal.as_mut().unwrap().png.push(0);
    set_name(&mut m, "PbrFull", "a/b");
    m.features.material_pbr.push((m.materials.len(), p));
    m.materials.push(namesake);

    let file = write_model(&m);
    let owned = pbr_named(&Model::parse(&file).unwrap(), "a/b")
        .normal
        .clone()
        .unwrap();
    let target = format!("materials/a_b/{}", owned.path.trim_start_matches("./"));
    let user = folder_of(&file, "PbrTwo");
    let mut m = Model::parse(&normal_pointed_at(&file, &user, &target)).unwrap();
    assert_no_diagnostics(&target, &m);
    remove_material(&mut m, "a/b");
    if let Err(e) = written_with_images("a namesake", &m) {
        panic!("{e}");
    }
}

#[test]
fn renaming_a_material_with_images_of_its_own_leaves_the_model_writable() {
    let mut m = model("g-pbr-full");
    set_name(&mut m, "PbrFull", "Renamed");
    if let Err(e) = written_with_images("relative paths", &m) {
        panic!("{e}");
    }
}

/// The same where the file names a slot of the material's own folder by its
/// whole entry name.
#[test]
fn renaming_a_material_whose_own_slot_is_a_whole_entry_name_leaves_it_writable() {
    let file = patched(
        &bytes("g-pbr-full"),
        &format!("{FULL}material.xml"),
        "path=\"./tex.png\"",
        &format!("path=\"{FULL}tex.png\""),
        &[],
    );
    let mut m = Model::parse(&file).unwrap();
    assert_no_diagnostics("a whole entry name", &m);
    set_name(&mut m, "PbrFull", "Renamed");
    if let Err(e) = written_with_images("a whole entry name", &m) {
        panic!("{e}");
    }
}

// ------------------------------- the owner of a shared image gets a new one

/// Write `m`, read with `user`'s normal map at `target` holding `old`, after
/// the owner's image there was replaced: the user's slot keeps `old` under
/// an entry of its own. Returns the written models.
fn old_image_moves_off(m: &Model, user: &str, target: &str, old: &[u8]) -> Vec<Model> {
    [skpwright::Release::R2025, skpwright::Release::R2027]
        .into_iter()
        .map(|release| {
            let (written, _) = m
                .to_archive_with(skpwright::unstable::ArchiveTarget::Release(release), env())
                .unwrap_or_else(|e| panic!("{release:?}: {e}"));
            let back = Model::parse(&written).unwrap();
            assert_no_diagnostics("rewritten", &back);
            let slot = pbr_named(&back, user).normal.clone().expect("a normal map");
            assert_eq!(slot.png, old, "{release:?}: the slot's image");
            assert_ne!(
                slot.path, target,
                "{release:?}: still at the owner's member"
            );
            back
        })
        .collect()
}

#[test]
fn replacing_the_normal_map_that_another_slot_shares_leaves_the_model_writable() {
    let m = two_pbr_materials();
    let old = pbr_named(&m, "PbrTwo").normal.clone().unwrap().png;
    let file = write_model(&m);
    let own = pbr_named(&Model::parse(&file).unwrap(), "PbrFull")
        .normal
        .clone()
        .unwrap()
        .path;
    let target = format!("materials/PbrFull/{}", own.trim_start_matches("./"));
    let mut m = Model::parse(&normal_pointed_at(&file, "PbrTwo", &target)).unwrap();
    assert_no_diagnostics(&target, &m);

    let new = [&old[..], &[0]].concat();
    let at = material_at(&m, "PbrFull");
    let owner = m.features.material_pbr.iter_mut().find(|p| p.0 == at);
    owner.unwrap().1.normal.as_mut().unwrap().png = new.clone();

    for back in old_image_moves_off(&m, "PbrTwo", &target, &old) {
        assert_eq!(
            pbr_named(&back, "PbrFull").normal.as_ref().unwrap().png,
            new
        );
    }
}

#[test]
fn replacing_the_texture_image_that_a_slot_shares_leaves_the_model_writable() {
    let mut m = two_pbr_materials();
    let old = pbr_named(&m, "PbrTwo").normal.clone().unwrap().png;
    let first = material_at(&m, "PbrFull");
    m.materials[first] = skpwright::unstable::raw::Material::Textured {
        name: "PbrFull".into(),
        texture: Some("own.png".into()),
        applied_size_in: Some((1.0, 1.0)),
        jpeg_quality: None,
        image_bytes: Some(old.clone()),
        avg_rgba: Some([180, 180, 40, 255]),
        colorized: false,
        texture_avg_rgba: Some([180, 180, 40, 255]),
        colorize_type: 0,
        opacity: 1.0,
    };
    let target = "materials/PbrFull/own.png";
    let shared = normal_pointed_at(&write_model(&m), "PbrTwo", target);
    let mut m = Model::parse(&shared).unwrap();
    assert_no_diagnostics(target, &m);

    let new = [&old[..], &[0]].concat();
    let at = material_at(&m, "PbrFull");
    match &mut m.materials[at] {
        skpwright::unstable::raw::Material::Textured { image_bytes, .. } => {
            *image_bytes = Some(new.clone())
        }
        _ => panic!("a textured material"),
    }

    for back in old_image_moves_off(&m, "PbrTwo", target, &old) {
        match &back.materials[material_at(&back, "PbrFull")] {
            skpwright::unstable::raw::Material::Textured { image_bytes, .. } => {
                assert_eq!(image_bytes.as_ref(), Some(&new))
            }
            _ => panic!("a textured material"),
        }
    }
}

/// Slot ids at the top of their range leave no next number above them; the
/// images of the document still have an id each.
#[test]
fn slot_ids_at_the_largest_number_still_give_distinct_image_ids() {
    const MAX: u32 = u32::MAX;
    let mut plain = model("g-pbr-full");
    let p = &mut plain.features.material_pbr[0].1;
    p.metallic.as_mut().unwrap().id = MAX;
    p.roughness.as_mut().unwrap().id = MAX;
    let cases = [
        ("two slots at the largest", plain),
        ("a slot at 1", textured_pbr(&[(0, 1), (1, MAX)])),
        ("two slots at 1", textured_pbr(&[(0, 1), (1, 1), (2, MAX)])),
    ];
    let mut repeated = Vec::new();
    for (what, m) in cases {
        let ids = image_ids(&write_model(&m), "PbrFull");
        let mut seen: Vec<u32> = ids.iter().map(|i| i.1).collect();
        seen.sort_unstable();
        seen.dedup();
        if seen.len() != ids.len() {
            repeated.push(format!("{what}: {ids:?}"));
        }
    }
    assert!(repeated.is_empty(), "an id twice: {repeated:#?}");
}

/// A physically based material of 2025 with an occlusion map, which only
/// the rows of 2026 and later hold: a write at the file's own row leaves
/// the map out with a note, and changes nothing else of the material.
#[test]
fn an_occlusion_map_in_a_file_of_2025() {
    let path = corpus("x").with_file_name("../2025/material_folder_names_2025.skp");
    let file = std::fs::read(path).unwrap();
    let losses = |file: &[u8]| {
        let census = census::census(file, false, "an occlusion map")
            .unwrap_or_else(|skip| panic!("not compared: {skip:?}"));
        let mut lost: Vec<(&str, String)> = (census.diffs.iter())
            .filter(|d| d.class == census::Class::Loss && d.path.starts_with("materials/"))
            .map(|d| {
                let leaf = d.path.rsplit_once("/pbrMR/").map_or(
                    d.path.rsplit_once('/').expect("a folder").1,
                    |(_, below)| below,
                );
                (d.kind(), leaf.to_string())
            })
            .collect();
        lost.sort_unstable();
        (lost, census.notes)
    };
    assert_eq!(losses(&file).0, []);

    let doc = Document::open(&file).unwrap();
    let name = (doc.entry_names().into_iter())
        .find(|n| n.ends_with("/material.xml") && !n.contains("/Layer_"))
        .expect("a material")
        .to_string();
    let png = doc.entry("meta/model_thumbnail.png").expect("a PNG");
    let on = patched(
        &file,
        &name,
        "<mat:enable_occlusion>0<",
        "<mat:enable_occlusion>1<",
        &[],
    );
    let map = format!(
        "{}occlusion.png",
        name.strip_suffix("material.xml").unwrap()
    );
    let edited = patched(
        &on,
        &name,
        "<mat:metallicFactor>",
        "<mat:occlusion_texture id=\"5\" path=\"./occlusion.png\" \
         file_name=\"occlusion.png\"/>\n      <mat:metallicFactor>",
        &[(&map, png)],
    );
    let (lost, notes) = losses(&edited);
    let lost: Vec<(&str, &str)> = lost.iter().map(|(k, p)| (*k, p.as_str())).collect();
    assert_eq!(
        lost,
        [
            ("changed", "enable_occlusion#text"),
            ("removed", "occlusion.png"),
            ("removed", "occlusion_texture[5]@file_name"),
            ("removed", "occlusion_texture[5]@id"),
            ("removed", "occlusion_texture[5]@path"),
        ]
    );
    assert!(
        notes.contains(&skpwright::NoteKind::PbrAttributes),
        "{notes:?}"
    );
}

/// `validate` and a checked write agree about a slot path that follows its
/// renamed material, in both containers.
#[test]
fn a_renamed_material_with_a_slot_path_is_written_to_both_containers() {
    let mut doc = Document::open(&bytes("g-pbr-full")).unwrap();
    let entry = format!("{FULL}material.xml");
    let xml = String::from_utf8(doc.entry(&entry).unwrap().to_vec()).unwrap();
    let from = "path=\"./tex.png\"";
    assert!(xml.contains(from));
    let xml = xml.replace(from, &format!("path=\"{FULL}tex.png\""));
    doc.set_entry(&entry, xml.into_bytes());
    let mut m = skpwright::Model::parse(&doc.write().unwrap()).unwrap();
    let ids: Vec<_> = m.materials().collect();
    let id = ids
        .into_iter()
        .find(|id| m.material(*id).unwrap().name() == "PbrFull")
        .unwrap();
    m.material_mut(id).unwrap().set_name("renamed").unwrap();
    assert_eq!(m.validate(), []);
    for release in [skpwright::Release::R2017, skpwright::Release::R2027] {
        if let Err(e) = m.to_bytes(&skpwright::WriteOptions::new().release(release)) {
            panic!("{release:?}: {e}");
        }
    }
}
