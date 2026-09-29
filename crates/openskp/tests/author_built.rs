//! A model built in code — not read from a file — writes to both
//! containers (`docs/WRITING.md`): the case of a program exporting its
//! own geometry.

use openskp::{
    Container, Definition, DefinitionKind, Diagnostic, Document, Document17, GeometryRun, Layer,
    Material, Mesh, MeshEdge, MeshFace, Model, PlacedInstance,
};

/// A box of `size` metres with its corner at the origin: 8 vertices, 12
/// edges, 6 faces wound counter-clockwise seen from outside.
fn cube(size: f64, material: Option<u16>) -> Mesh {
    let s = size;
    let vertices = vec![
        [0.0, 0.0, 0.0],
        [s, 0.0, 0.0],
        [s, s, 0.0],
        [0.0, s, 0.0],
        [0.0, 0.0, s],
        [s, 0.0, s],
        [s, s, s],
        [0.0, s, s],
    ];
    let pairs = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    let edges = pairs
        .iter()
        .map(|&(v0, v1)| MeshEdge {
            pid: 0,
            v0,
            v1,
            soft: false,
            smooth: false,
            ..Default::default()
        })
        .collect();
    let rings: [([u32; 4], [f64; 3]); 6] = [
        ([0, 3, 2, 1], [0.0, 0.0, -1.0]),
        ([4, 5, 6, 7], [0.0, 0.0, 1.0]),
        ([0, 1, 5, 4], [0.0, -1.0, 0.0]),
        ([1, 2, 6, 5], [1.0, 0.0, 0.0]),
        ([2, 3, 7, 6], [0.0, 1.0, 0.0]),
        ([3, 0, 4, 7], [-1.0, 0.0, 0.0]),
    ];
    let faces = rings
        .iter()
        .map(|(ring, normal)| MeshFace {
            pid: 0,
            outer: ring.to_vec(),
            holes: vec![],
            normal: *normal,
            front_material: material,
            back_material: None,
            hidden: false,
            layer: 0,
            texture: None,
        })
        .collect();
    Mesh {
        vertices,
        vertex_pids: vec![],
        faces,
        edges,
    }
}

/// A red box among the model's own entities and a component holding a
/// smaller box, placed twice on a second layer.
fn built() -> Model {
    let mut m = Model::default();
    m.materials = vec![Material::Solid {
        name: "Red".into(),
        rgba: [200, 30, 30, 255],
        opacity: 1.0,
        colorize_type: 0,
    }];
    m.material_links = vec![(1, 0)];
    m.layers = vec![
        Layer {
            name: "Layer0".into(),
            visible: true,
            rgba: [255, 84, 84, 255],
        },
        Layer {
            name: "Parts".into(),
            visible: true,
            rgba: [60, 120, 200, 255],
        },
    ];
    m.layer_links = vec![(0, 0), (1, 1)];
    m.definitions = vec![Definition {
        name: "Part".into(),
        guid: String::new(),
        kind: DefinitionKind::Component,
        description: "A half-metre box".into(),
        source_path: String::new(),
        map_index: Some(1),
        ..Default::default()
    }];
    m.definition_links = vec![(1, 0)];
    let place = |x: f64| PlacedInstance {
        pid: 0,
        defref: 1,
        transform: [
            1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, x * openskp::INCH, 0.0, 0.0, 1.0,
        ],
        is_group: false,
        material: 0,
        hidden: false,
        layer: 1,
        casts_shadows: true,
        receives_shadows: true,
        ..Default::default()
    };
    m.geometry = vec![
        GeometryRun {
            def_index: Some(1),
            mesh: cube(0.5, None),
            ..Default::default()
        },
        GeometryRun {
            def_index: None,
            mesh: cube(1.0, Some(1)),
            placed: vec![place(2.0), place(3.0)],
            ..Default::default()
        },
    ];
    m
}

fn check(read: &Model, what: &str) {
    assert_eq!(read.definitions.len(), 1, "{what}");
    assert_eq!(read.definitions[0].name, "Part", "{what}");
    assert_eq!(read.layers.len(), 2, "{what}");
    assert!(
        read.materials
            .iter()
            .any(|m| matches!(m, Material::Solid { name, rgba, .. } if name == "Red" && rgba[..3] == [200, 30, 30])),
        "{what}: {:?}",
        read.materials
    );
    let root = read
        .geometry
        .iter()
        .find(|r| r.def_index.is_none())
        .unwrap_or_else(|| panic!("{what}: no root run"));
    assert_eq!(
        (root.mesh.vertices.len(), root.mesh.edges.len(), root.mesh.faces.len()),
        (8, 12, 6),
        "{what}: the model's box"
    );
    assert_eq!(root.placed.len(), 2, "{what}: placements");
    for f in &root.mesh.faces {
        assert_eq!(
            read.material_of(f.front_material.unwrap_or(0)).map(|m| match m {
                Material::Solid { name, .. } | Material::Textured { name, .. } => name.clone(),
            }),
            Some("Red".to_string()),
            "{what}: face material"
        );
    }
    let part = read
        .geometry
        .iter()
        .find(|r| r.def_index.is_some())
        .unwrap_or_else(|| panic!("{what}: no definition run"));
    assert_eq!(
        (part.mesh.vertices.len(), part.mesh.edges.len(), part.mesh.faces.len()),
        (8, 12, 6),
        "{what}: the component's box"
    );
    let far = part
        .mesh
        .vertices
        .iter()
        .map(|v| v[0].max(v[1]).max(v[2]))
        .fold(0.0f64, f64::max);
    assert!((far - 0.5).abs() < 1e-12, "{what}: half a metre, got {far}");
    let scene = read.scene();
    assert_eq!(scene.len(), 2, "{what}: scene nodes");
    let mut xs: Vec<f64> = scene.iter().map(|n| n.world[3]).collect();
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!((xs[0] - 2.0).abs() < 1e-9 && (xs[1] - 3.0).abs() < 1e-9, "{what}: {xs:?}");
}

#[test]
fn a_built_model_writes_as_2017() {
    let doc = Document17::from_model(&built()).unwrap();
    assert_eq!(doc.notes(), Vec::<String>::new());
    doc.verify().unwrap();
    let read = Model::parse(&doc.write()).unwrap();
    assert_eq!(read.container, Container::Carchive2017);
    assert!(read.diagnostics.iter().all(|d| !d.is_desync()), "{:?}", read.diagnostics);
    assert!(
        read.diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::ContinuousWalk { .. })),
        "{:?}",
        read.diagnostics
    );
    check(&read, "2017");
    assert_eq!(read.active_style, Some(0), "the current settings name the style");
    // With the acceptance procedure's directory set, the file joins the
    // ones SketchUp is asked to open (`docs/WRITING.md`).
    if let Some(dir) = std::env::var_os("OPENSKP_VARIANTS_DIR") {
        doc.write_to(std::path::Path::new(&dir).join("h1-built-in-code.skp"))
            .unwrap();
    }
}

#[test]
fn a_built_model_writes_as_2026() {
    let bytes = Document::from_model(&built()).unwrap().write().unwrap();
    let read = Model::parse(&bytes).unwrap();
    assert_eq!(read.diagnostics, Vec::new());
    check(&read, "2026");
}

#[test]
fn an_empty_model_writes_to_both_containers() {
    let m = Model::default();
    let doc = Document17::from_model(&m).unwrap();
    doc.verify().unwrap();
    let read = Model::parse(&doc.write()).unwrap();
    assert!(read.diagnostics.iter().all(|d| !d.is_desync()), "{:?}", read.diagnostics);
    assert!(read.geometry.iter().all(|r| r.mesh.faces.is_empty()));
    let bytes = Document::from_model(&m).unwrap().write().unwrap();
    assert_eq!(Model::parse(&bytes).unwrap().diagnostics, Vec::new());
}

/// A colourised texture keeps its tint: the 2017 record holds it in both
/// of its colours, where SketchUp looks for the material's.
#[test]
fn a_tinted_texture_keeps_its_tint() {
    let source = Model::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/2017/material-one-face.skp"),
    )
    .unwrap();
    let mut m = source.clone();
    let tint = [200, 10, 20, 255];
    let mut found = false;
    for mat in m.materials.iter_mut() {
        if let Material::Textured {
            avg_rgba,
            colorized,
            texture_avg_rgba,
            ..
        } = mat
        {
            *texture_avg_rgba = avg_rgba.or(Some([90, 90, 90, 255]));
            *avg_rgba = Some(tint);
            *colorized = true;
            found = true;
        }
    }
    assert!(found, "the corpus file has a textured material");
    let read = |bytes: &[u8]| -> Vec<(Option<[u8; 4]>, bool)> {
        Model::parse(bytes)
            .unwrap()
            .materials
            .iter()
            .filter_map(|x| match x {
                Material::Textured {
                    avg_rgba, colorized, ..
                } => Some((*avg_rgba, *colorized)),
                _ => None,
            })
            .collect()
    };
    let as_2017 = Document17::from_model(&m).unwrap();
    assert_eq!(read(&as_2017.write()), vec![(Some(tint), true)]);
    let records = as_2017.records().unwrap();
    assert!(records.contains("kind: 2"), "the material's type");
    assert!(
        records.contains("color: [200, 10, 20, 255]") && records.contains("rgba: [200, 10, 20, 255]"),
        "the tint in both colours"
    );
    let as_2026 = Document::from_model(&m).unwrap().write().unwrap();
    assert_eq!(read(&as_2026), vec![(Some(tint), true)]);
    // Untinted, the material reads as it did.
    assert_eq!(
        read(&Document17::from_model(&source).unwrap().write())[0].1,
        false
    );
}

/// A model the run-based path read is a part of its file: it is not
/// written as if it were the whole.
#[test]
fn a_model_read_in_part_is_not_written() {
    let mut m = Model::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017/box.skp"),
    )
    .unwrap();
    assert!(Document17::from_model(&m).is_ok());
    m.diagnostics.push(openskp::Diagnostic::ContinuousFallback {
        stage: "definitions".into(),
        at: 0x9c84,
        detail: "CComponentDefinition".into(),
    });
    for e in [
        Document17::from_model(&m).err().map(|e| e.to_string()),
        Document::from_model(&m).err().map(|e| e.to_string()),
    ] {
        let e = e.expect("refused");
        assert!(e.contains("read in part only") && e.contains("0x9c84"), "{e}");
    }
}
