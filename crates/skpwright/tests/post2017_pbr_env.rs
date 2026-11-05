//! Physically based materials, environments and page environments of the
//! 2027 corpus (`corpus/2027`): the authored values, the lossless
//! document round trip and the model-to-file-to-model round trip.

use std::path::PathBuf;

use skpwright::{
    Document, Environment, Features, Model, PageEnvironment, PbrMaterial, PbrTexture, WriteEnv,
};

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
    WriteEnv {
        unix_time: 1_700_000_000,
        seed: 7,
    }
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
        skpwright::Material::Solid { name, .. } | skpwright::Material::Textured { name, .. } => {
            name
        }
    }
}

/// The colour type byte of a PNG (0 gray, 2 RGB, 6 RGBA).
fn colour_type(png: &[u8]) -> u8 {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    png[25]
}

/// What a material made in SketchUp 2027 holds besides its colour.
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
        skpwright::Material::Solid { .. }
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
    let skpwright::Material::Solid { opacity, .. } = &m.materials[i] else {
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
