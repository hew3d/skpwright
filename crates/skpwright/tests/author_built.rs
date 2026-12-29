//! A model built in code — not read from a file — writes to both
//! containers (`docs/WRITING.md`): the case of a program exporting its
//! own geometry.

use skpwright::unstable::raw::{
    Definition, GeometryRun, Layer, Material, Mesh, MeshEdge, MeshFace, PlacedInstance,
    RawModel as Model,
};
use skpwright::unstable::{ArchiveDocument as Document, StreamDocument};
use skpwright::{Container, DefinitionKind, Diagnostic};

/// A box of `size` meters with its corner at the origin: 8 vertices, 12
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
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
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
            ..Default::default()
        })
        .collect();
    Mesh {
        vertices,
        faces,
        edges,
        ..Default::default()
    }
}

/// A red box among the model's own entities and a component holding a
/// smaller box, placed twice on a second layer.
fn built() -> Model {
    let mut m = Model {
        materials: vec![Material::Solid {
            name: "Red".into(),
            rgba: [200, 30, 30, 255],
            opacity: 1.0,
            colorize_type: 0,
        }],
        material_links: vec![(1, 0)],
        ..Default::default()
    };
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
            1.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0,
            1.0,
            x * skpwright::unstable::INCH,
            0.0,
            0.0,
            1.0,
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
        (
            root.mesh.vertices.len(),
            root.mesh.edges.len(),
            root.mesh.faces.len()
        ),
        (8, 12, 6),
        "{what}: the model's box"
    );
    assert_eq!(root.placed.len(), 2, "{what}: placements");
    for f in &root.mesh.faces {
        assert_eq!(
            read.material_of(f.front_material.unwrap_or(0))
                .map(|m| match m {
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
        (
            part.mesh.vertices.len(),
            part.mesh.edges.len(),
            part.mesh.faces.len()
        ),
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
    let scene = read.scene().unwrap();
    assert_eq!(scene.len(), 2, "{what}: scene nodes");
    let mut xs: Vec<f64> = scene.iter().map(|n| n.world[3]).collect();
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!(
        (xs[0] - 2.0).abs() < 1e-9 && (xs[1] - 3.0).abs() < 1e-9,
        "{what}: {xs:?}"
    );
}

#[test]
fn a_built_model_writes_as_2017() {
    let doc = StreamDocument::from_model(&built(), skpwright::Release::R2017).unwrap();
    assert!(doc.notes().is_empty());
    doc.verify().unwrap();
    let read = Model::parse(&doc.write()).unwrap();
    assert_eq!(read.container, Container::Stream);
    assert!(
        read.diagnostics.iter().all(|d| !d.is_desync()),
        "{:?}",
        read.diagnostics
    );
    assert!(
        read.diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::ContinuousWalk { .. })),
        "{:?}",
        read.diagnostics
    );
    check(&read, "2017");
    assert_eq!(
        read.active_style,
        Some(0),
        "the current settings name the style"
    );
    // With the acceptance procedure's directory set, the file joins the
    // ones SketchUp is asked to open (`docs/WRITING.md`).
    if let Some(dir) = std::env::var_os("SKPWRIGHT_VARIANTS_DIR") {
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
    let doc = StreamDocument::from_model(&m, skpwright::Release::R2017).unwrap();
    doc.verify().unwrap();
    let read = Model::parse(&doc.write()).unwrap();
    assert!(
        read.diagnostics.iter().all(|d| !d.is_desync()),
        "{:?}",
        read.diagnostics
    );
    assert!(read.geometry.iter().all(|r| r.mesh.faces.is_empty()));
    let bytes = Document::from_model(&m).unwrap().write().unwrap();
    assert_eq!(Model::parse(&bytes).unwrap().diagnostics, Vec::new());
}

/// A colorized texture keeps its tint: the 2017 record holds it in both
/// of its colors, where SketchUp looks for the material's.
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
                    avg_rgba,
                    colorized,
                    ..
                } => Some((*avg_rgba, *colorized)),
                _ => None,
            })
            .collect()
    };
    let as_2017 = StreamDocument::from_model(&m, skpwright::Release::R2017).unwrap();
    assert_eq!(read(&as_2017.write()), vec![(Some(tint), true)]);
    let records = as_2017.records().unwrap();
    assert!(records.contains("kind: 2"), "the material's type");
    assert!(
        records.contains("color: [200, 10, 20, 255]")
            && records.contains("rgba: [200, 10, 20, 255]"),
        "the tint in both colours"
    );
    let as_2026 = Document::from_model(&m).unwrap().write().unwrap();
    assert_eq!(read(&as_2026), vec![(Some(tint), true)]);
    // Untinted, the material reads as it did.
    assert!(
        !read(
            &StreamDocument::from_model(&source, skpwright::Release::R2017)
                .unwrap()
                .write()
        )[0]
        .1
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
    assert!(StreamDocument::from_model(&m, skpwright::Release::R2017).is_ok());
    m.diagnostics
        .push(skpwright::Diagnostic::ContinuousFallback {
            stage: "definitions".into(),
            at: 0x9c84,
            detail: "CComponentDefinition".into(),
        });
    for e in [
        StreamDocument::from_model(&m, skpwright::Release::R2017)
            .err()
            .map(|e| e.to_string()),
        Document::from_model(&m).err().map(|e| e.to_string()),
    ] {
        let e = e.expect("refused");
        assert!(
            e.contains("read in part only") && e.contains("0x9c84"),
            "{e}"
        );
    }
}

/// With the save time and seed supplied, the same model writes the same
/// bytes, in either container: the GUIDs, per-file header bytes and save
/// time are all the environment's.
#[test]
fn a_supplied_environment_makes_the_file_reproducible() {
    let env = skpwright::WriteEnv::new(1_700_000_000, 7);
    let m = built();
    let a = Document::from_model_with(&m, env).unwrap().write().unwrap();
    let b = Document::from_model_with(&m, env).unwrap().write().unwrap();
    assert_eq!(a, b, "2026");
    let other = Document::from_model_with(&m, skpwright::WriteEnv::new(1_700_000_000, 8))
        .unwrap()
        .write()
        .unwrap();
    assert_ne!(a, other, "another seed, other GUIDs");
    check(&Model::parse(&a).unwrap(), "2026 with an environment");
    let a = StreamDocument::from_model_with(&m, skpwright::Release::R2017, env)
        .unwrap()
        .write();
    let b = StreamDocument::from_model_with(&m, skpwright::Release::R2017, env)
        .unwrap()
        .write();
    assert_eq!(a, b, "2017");
    check(&Model::parse(&a).unwrap(), "2017 with an environment");
}

/// A definition is written after the definitions it places, whatever
/// order the model lists them in: SketchUp's web app drops a 2026
/// definition that places one written after it (a group of groups, built
/// outermost first, disappeared from the view and from its re-save).
#[test]
fn a_definition_is_written_after_the_ones_it_places() {
    let mut m = built();
    // "Outer" (listed first) places "Part" (listed second).
    let part = m.definitions.remove(0);
    m.definitions = vec![
        Definition {
            name: "Outer".into(),
            kind: DefinitionKind::Group,
            map_index: Some(2),
            ..Default::default()
        },
        part,
    ];
    m.definition_links = vec![(1, 1), (2, 0)];
    m.geometry.push(GeometryRun {
        def_index: Some(2),
        placed: vec![PlacedInstance {
            pid: 0,
            defref: 1,
            transform: [
                1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
            ],
            is_group: false,
            ..Default::default()
        }],
        ..Default::default()
    });
    m.geometry[1].placed.push(PlacedInstance {
        pid: 0,
        defref: 2,
        transform: [
            1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
        ],
        is_group: true,
        ..Default::default()
    });
    let order = |bytes: &[u8]| -> Vec<String> {
        Model::parse(bytes)
            .unwrap()
            .definitions
            .iter()
            .map(|d| d.name.clone())
            .collect()
    };
    let as_2026 = Document::from_model(&m).unwrap().write().unwrap();
    assert_eq!(order(&as_2026), ["Part", "Outer"]);
    let as_2017 = StreamDocument::from_model(&m, skpwright::Release::R2017)
        .unwrap()
        .write();
    assert_eq!(order(&as_2017), ["Part", "Outer"]);
}

#[test]
fn a_model_built_in_code_opens_as_a_new_sketchup_model_does() {
    // SketchUp's default document draws faces shaded with their textures,
    // edges and profiles on — the all-zero options are a wireframe
    // without edges, which is how a program's export used to open.
    let m = built();
    assert!(m.rendering.is_none() && m.styles.is_empty());
    let as_2026 = Document::from_model(&m).unwrap().write().unwrap();
    let as_2017 = StreamDocument::from_model(&m, skpwright::Release::R2017)
        .unwrap()
        .write();
    for (what, bytes) in [("2026", as_2026), ("2017", as_2017)] {
        let back = Model::parse(&bytes).unwrap();
        let view = back.rendering.as_ref().expect(what);
        let style = &back.styles[back.active_style.expect(what)].settings;
        for ro in [view, style] {
            assert_eq!(ro.face_style, 2, "{what}: shaded");
            assert!(ro.textures, "{what}: with textures");
            assert!(ro.edges, "{what}: edges");
        }
        // And a new SketchUp model's units: architectural inches to 1/16",
        // snapping on (all zero is whole inches without snapping).
        let u = &back.units;
        assert_eq!(
            (u.length_format, u.length_unit, u.length_precision),
            (1, 0, 4),
            "{what}"
        );
        assert!(u.length_snap && u.angle_snap, "{what}");
        assert_eq!(
            (u.length_snap_length, u.snap_angle),
            (0.0625, 15.0),
            "{what}"
        );
    }
}

/// A translucent material writes its transparency, one minus the opacity
/// (§8.1, §16.6): 20% opacity stores 0.8, and both containers read it
/// back as 20%.
#[test]
fn a_translucent_material_writes_its_transparency() {
    let mut m = built();
    m.materials = vec![Material::Solid {
        name: "Glass".into(),
        rgba: [7, 201, 240, 51],
        opacity: 0.2,
        colorize_type: 0,
    }];
    let doc26 = Document::from_model(&m).unwrap();
    let xml = doc26
        .entry_names()
        .into_iter()
        .filter(|n| n.ends_with("/material.xml"))
        .filter_map(|n| {
            doc26
                .entry(n)
                .map(|x| String::from_utf8_lossy(x).into_owned())
        })
        .find(|x| x.contains("name=\"Glass\""))
        .unwrap();
    assert!(
        xml.contains("trans=\"0.80000000000000004\" useTrans=\"1\""),
        "{xml}"
    );
    let as_2026 = doc26.write().unwrap();
    let as_2017 = StreamDocument::from_model(&m, skpwright::Release::R2017)
        .unwrap()
        .write();
    for (what, bytes) in [("2026", as_2026), ("2017", as_2017)] {
        let back = Model::parse(&bytes).unwrap();
        let glass = back
            .materials
            .iter()
            .find_map(|x| match x {
                Material::Solid {
                    name,
                    rgba,
                    opacity,
                    ..
                } if name == "Glass" => Some((*rgba, *opacity)),
                _ => None,
            })
            .expect(what);
        assert_eq!(glass.1, 0.2, "{what}");
        assert_eq!(
            glass.0[3], 51,
            "{what}: the colour's alpha is the model's byte"
        );
    }
}

/// A dimension can anchor on a curve (an arc's center, anchor kind 10 in
/// production models): the curve is an entity the writer can name, so the
/// dimension is written, not left out.
#[test]
fn a_dimension_anchored_on_a_curve_is_written() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017/circle.skp");
    let mut m = Model::parse(&std::fs::read(path).unwrap()).unwrap();
    // The circle among the model's own entities (the scale figure's
    // definition holds curves too, unplaced).
    let ri = m
        .geometry
        .iter()
        .position(|r| r.def_index.is_none() && !r.curves.is_empty())
        .expect("a curve among the model's own entities");
    let curve = m.geometry[ri].curves[0].pid;
    let vertex = m.geometry[ri].mesh.vertex_pids[0];
    assert!(curve != 0 && vertex != 0);
    m.dimensions.push(skpwright::unstable::raw::Dimension {
        pid: 0,
        start: skpwright::unstable::raw::Anchor {
            kind: 10,
            entity: Some(curve),
            ..Default::default()
        },
        end: skpwright::unstable::raw::Anchor {
            kind: 2,
            entity: Some(vertex),
            ..Default::default()
        },
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        ..Default::default()
    });
    let doc = StreamDocument::from_model(&m, skpwright::Release::R2017).unwrap();
    assert!(
        doc.notes()
            .iter()
            .all(|n| !n.message().contains("left out")),
        "{:?}",
        doc.notes()
    );
    let back = Model::parse(&doc.write()).unwrap();
    assert_eq!(back.dimensions.len(), 1);
    assert_eq!(back.dimensions[0].start.kind, 10);
    assert!(back.dimensions[0].start.entity.is_some());
    // The 2026 container names the curve too.
    let back = Model::parse(
        &skpwright::unstable::ArchiveDocument::from_model(&m)
            .unwrap()
            .write()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(back.dimensions.len(), 1);
    assert_eq!(back.dimensions[0].start.kind, 10);
    let curves: Vec<u32> = back
        .geometry
        .iter()
        .flat_map(|r| r.curves.iter().map(|c| c.pid))
        .collect();
    assert!(back.dimensions[0]
        .start
        .entity
        .is_some_and(|e| curves.contains(&e)));
}

#[test]
fn a_dimension_on_one_placement_of_a_definition_stays_on_it() {
    // anchors/dim-second-instance.skp: a dimension drawn on the second of
    // two placements of one component. Its anchors' paths name that
    // placement, and both writers keep it there (an anchor without its
    // path lands on whichever placement a reader finds first).
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/pairs/anchors/dim-second-instance.skp");
    let m = Model::parse(&std::fs::read(path).unwrap()).unwrap();
    let placed: Vec<u32> = m
        .geometry
        .iter()
        .flat_map(|r| r.placed.iter().map(|p| p.pid))
        .collect();
    assert_eq!(placed, [4808, 4809]);
    let paths = |m: &Model| -> Vec<Vec<u32>> {
        m.dimensions
            .iter()
            .flat_map(|d| [d.start.path.clone(), d.end.path.clone()])
            .collect()
    };
    assert_eq!(paths(&m), [vec![4809], vec![4809]]);
    let w17 = Model::parse(
        &StreamDocument::from_model(&m, skpwright::Release::R2017)
            .unwrap()
            .write(),
    )
    .unwrap();
    assert_eq!(paths(&w17), [vec![4809], vec![4809]], "2017");
    let w26 = Model::parse(
        &skpwright::unstable::ArchiveDocument::from_model(&m)
            .unwrap()
            .write()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(paths(&w26), [vec![4809], vec![4809]], "2026");
}

#[test]
fn a_dimension_where_two_edges_meet_keeps_both_edges() {
    // An anchor on where two edges meet (kind 9) names both edges. SketchUp
    // does not open a 2026 file holding one without its second, so a
    // writer keeps both or leaves the dimension out with a note.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017/box.skp");
    let mut m = Model::parse(&std::fs::read(path).unwrap()).unwrap();
    let ri = m
        .geometry
        .iter()
        .position(|r| r.def_index.is_none() && r.mesh.edges.len() >= 2)
        .expect("edges among the model's own entities");
    let edges = &m.geometry[ri].mesh.edges;
    let first = &edges[0];
    let other = edges[1..]
        .iter()
        .find(|e| {
            [e.v0, e.v1]
                .iter()
                .any(|v| [first.v0, first.v1].contains(v))
        })
        .expect("an edge sharing a vertex with the first");
    let (e1, e2) = (first.pid, other.pid);
    let vertex = m.geometry[ri].mesh.vertex_pids[first.v0 as usize];
    let crossing = |second| skpwright::unstable::raw::Anchor {
        kind: 9,
        entity: Some(e1),
        second,
        ..Default::default()
    };
    let dim = |end| skpwright::unstable::raw::Dimension {
        start: skpwright::unstable::raw::Anchor {
            kind: 2,
            entity: Some(vertex),
            ..Default::default()
        },
        end,
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        variant: 1,
        ..Default::default()
    };
    m.dimensions = vec![dim(crossing(Some(e2)))];
    let w17 = Model::parse(
        &StreamDocument::from_model(&m, skpwright::Release::R2017)
            .unwrap()
            .write(),
    )
    .unwrap();
    let w26 = Model::parse(
        &skpwright::unstable::ArchiveDocument::from_model(&m)
            .unwrap()
            .write()
            .unwrap(),
    )
    .unwrap();
    for (back, container) in [(&w17, "2017"), (&w26, "2026")] {
        assert_eq!(back.dimensions.len(), 1, "{container}");
        let end = &back.dimensions[0].end;
        assert_eq!(
            (end.kind, end.entity, end.second),
            (9, Some(e1), Some(e2)),
            "{container}"
        );
    }

    // Without its second edge: left out, with a note, in both.
    m.dimensions = vec![dim(crossing(None))];
    let d17 = StreamDocument::from_model(&m, skpwright::Release::R2017).unwrap();
    assert!(
        d17.notes().iter().any(|n| n.message().contains("left out")),
        "{:?}",
        d17.notes()
    );
    assert!(Model::parse(&d17.write()).unwrap().dimensions.is_empty());
    let d26 = skpwright::unstable::ArchiveDocument::from_model(&m).unwrap();
    assert!(
        d26.notes()
            .iter()
            .any(|n| n.message().contains("two edges meet")),
        "{:?}",
        d26.notes()
    );
    assert!(Model::parse(&d26.write().unwrap())
        .unwrap()
        .dimensions
        .is_empty());
}

/// The mark on dimensions not anchored to vertices (dimension defaults
/// +22 / `0x5fbd`, §10.11) is a model setting both writers carry: a
/// house model's `~` marks survive a rewrite in either container.
#[test]
fn the_mark_on_dimensions_not_anchored_to_vertices_is_written() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017/circle.skp");
    let mut m = Model::parse(&std::fs::read(path).unwrap()).unwrap();
    let mut dd = m.dimension_defaults.clone().expect("the defaults are read");
    assert!(
        !dd.highlight_non_associated,
        "a default document leaves the mark off"
    );
    dd.highlight_non_associated = true;
    m.dimension_defaults = Some(dd);
    let as_2017 = StreamDocument::from_model(&m, skpwright::Release::R2017)
        .unwrap()
        .write();
    let as_2026 = Document::from_model(&m).unwrap().write().unwrap();
    for (bytes, label) in [(as_2017, "2017"), (as_2026, "2026")] {
        let back = Model::parse(&bytes).unwrap();
        assert!(
            back.dimension_defaults.unwrap().highlight_non_associated,
            "{label}: the mark is written and read back"
        );
    }
}

/// The undecoded f64 of a dimension record (`0x5bd3`; the 2017 f64 after
/// the offset) is carried as read: a user model's nonzero values survive
/// a rewrite in either container.
#[test]
fn a_dimensions_undecoded_float_is_carried() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017/dimension.skp");
    let mut m = Model::parse(&std::fs::read(path).unwrap()).unwrap();
    assert!(!m.dimensions.is_empty(), "the fixture has dimensions");
    assert!(
        m.dimensions.iter().all(|d| d.undecoded == 0.0),
        "authored: zero"
    );
    for (i, d) in m.dimensions.iter_mut().enumerate() {
        d.undecoded = 1.5 + i as f64;
    }
    let as_2017 = StreamDocument::from_model(&m, skpwright::Release::R2017)
        .unwrap()
        .write();
    let as_2026 = Document::from_model(&m).unwrap().write().unwrap();
    for (bytes, label) in [(as_2017, "2017"), (as_2026, "2026")] {
        let back = Model::parse(&bytes).unwrap();
        let mut got: Vec<f64> = back.dimensions.iter().map(|d| d.undecoded).collect();
        got.sort_by(f64::total_cmp);
        let want: Vec<f64> = (0..m.dimensions.len()).map(|i| 1.5 + i as f64).collect();
        assert_eq!(got, want, "{label}: carried as written");
    }
}
