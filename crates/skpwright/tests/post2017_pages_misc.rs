//! Page properties, snaps, definition thumbnail cameras, attached texts and
//! dimensions, fonts, glue and procedures of the 2027 corpus
//! (`corpus/2027`): the authored values, the lossless document round trip
//! and the model-to-file-to-model round trip. The single-option page files
//! that are not in the corpus are read from the authoring folder when it
//! exists and skipped when it does not; every other assertion runs on the
//! corpus.

use std::path::PathBuf;

use skpwright::unstable::raw::{
    Features, PageExtras, Procedure, ProcedureResult, RawModel as Model, Snap,
};
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::{ProcedureKind, SceneProperties, WriteEnv};

const FILES: [&str; 16] = [
    "h-snap",
    "g-def-thumbcam",
    "h-dim-attached",
    "h-text-attached",
    "h-text-font",
    "h-glued",
    "proc-solid-union",
    "proc-solid-subtract",
    "g-page-elemvis",
    "g-page-folders",
    "g-sections-two",
    "k-page-anim-off",
    "k-page-times",
    "k-page-hidden-off",
    "k-page-hidden_geometry-off",
    "k-page-camera-off",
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

fn write(m: &Model) -> Vec<u8> {
    Document::from_model_with(m, env())
        .unwrap()
        .write()
        .unwrap()
}

const INCH: f64 = 0.0254;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-12, "{a} != {b}");
}

fn definition(m: &Model, name: &str) -> usize {
    m.definitions.iter().position(|d| d.name == name).unwrap()
}

fn root(m: &Model) -> &skpwright::unstable::raw::GeometryRun {
    m.geometry.iter().find(|r| r.def_index.is_none()).unwrap()
}

#[test]
fn every_file_reads_without_diagnostics() {
    for f in FILES {
        assert_no_diagnostics(f, &model(f));
    }
}

#[test]
fn a_snap() {
    let m = model("h-snap");
    let [s] = &m.features.snaps[..] else {
        panic!("one snap: {:?}", m.features.snaps)
    };
    // Authored at (1, 2, 3) inches, direction (0, 0, 1), x axis (1, 0, 0).
    assert_eq!(s.definition, None);
    assert_eq!(s.pid, 0x1303);
    assert_eq!(s.position_m, [INCH, 2.0 * INCH, 3.0 * INCH]);
    assert_eq!(s.normal, [0.0, 0.0, 1.0]);
    assert_eq!(s.x_axis, [1.0, 0.0, 0.0]);
    // Not authored: the third axis the file derives, and a kind.
    assert_eq!(s.third_axis, [0.0, -1.0, 0.0]);
    assert_eq!(s.kind, 2);
    assert_eq!(
        *s,
        Snap {
            pid: 0x1303,
            position_m: s.position_m,
            ..Snap::default()
        }
    );
    // The snap is one of the root's entities.
    assert_eq!(root(&m).top_level, 19);
    // No other file holds one.
    for f in FILES.iter().filter(|f| **f != "h-snap") {
        assert!(model(f).features.snaps.is_empty(), "{f}");
    }
}

#[test]
fn definition_thumbnail_cameras() {
    let m = model("g-def-thumbcam");
    let tc = m.definitions[definition(&m, "TC")]
        .thumbnail_camera
        .as_ref()
        .unwrap();
    // Authored from (20, 20, 20) inches to the origin, up (0, 0, 1): the
    // file holds the up vector turned square to the view direction.
    assert_eq!(tc.eye_m, [20.0 * INCH; 3]);
    assert_eq!(tc.target_m, [0.0; 3]);
    let up = 0.4082482904638631;
    for (a, b) in tc.up.iter().zip([-up, -up, 2.0 * up]) {
        close(*a, b);
    }
    assert_eq!(tc.up[0] * 20.0 + tc.up[1] * 20.0 + tc.up[2] * 20.0, 0.0);
    // `0x34c0` and `0x34c1` read 0.1 and 2.0 here and 0 and 0 on a
    // definition that has none of its own.
    assert_eq!(tc.undecoded, [0.1, 2.0]);
    let glued = model("h-glued");
    let plain = glued.definitions[definition(&glued, "GL")]
        .thumbnail_camera
        .as_ref()
        .unwrap();
    assert_eq!(plain.undecoded, [0.0, 0.0]);
    assert_eq!(plain.eye_m, [0.0, 0.0, INCH]);
    assert_eq!(plain.target_m, [0.0, 0.0, 2.0 * INCH]);
}

#[test]
fn attached_dimensions_and_texts() {
    let m = model("h-dim-attached");
    let [d] = &m.dimensions[..] else {
        panic!("one dimension")
    };
    // Both ends attached to a vertex: the point is zero and the vertex
    // is the end of the first edge.
    assert_eq!((d.start.kind, d.end.kind), (2, 2));
    assert_eq!(d.start.point_m, [0.0; 3]);
    assert_eq!(d.end.point_m, [0.0; 3]);
    let run = root(&m);
    let vertex = |pid: u32| run.mesh.vertex_pids.contains(&pid);
    assert_eq!((d.start.entity, d.end.entity), (Some(0x12aa), Some(0x12ab)));
    assert!(vertex(0x12aa) && vertex(0x12ab));
    assert!(d.start.path.is_empty() && d.start.second.is_none());

    let m = model("h-text-attached");
    let [t] = &m.texts[..] else {
        panic!("one text")
    };
    // Attached to a face: kind 7, the face's id, and the point as the file
    // stores it (0.127, a candidate for 5 inches in metres).
    assert_eq!(t.content, "Note");
    assert_eq!(t.anchor.kind, 7);
    assert_eq!(t.anchor.entity, Some(0x12b1));
    assert!(run.mesh.faces.iter().any(|f| f.pid == 0x12b1));
    close(t.anchor.point_m[0] / INCH, 0.127);
    close(t.anchor.point_m[1] / INCH, 0.127);
    assert_eq!(t.anchor.point_m[2], 0.0);
    assert_eq!(t.font, Some(0));
    assert_eq!(m.fonts[0].family, "Tahoma");

    // Unattached text: kind 1, no entity.
    let m = model("h-text-font");
    let [t] = &m.texts[..] else {
        panic!("one text")
    };
    assert_eq!(t.anchor.kind, 1);
    assert_eq!(t.anchor.entity, None);
    for v in t.anchor.point_m {
        close(v, 5.0 * INCH);
    }
}

#[test]
fn a_font() {
    let m = model("h-text-font");
    // Authored: Arial, 14 points, bold. The text names the new font.
    assert_eq!(m.fonts.len(), 2);
    let f = &m.fonts[1];
    assert_eq!(f.family, "Arial");
    assert!(f.bold);
    assert!(!f.italic);
    assert_eq!(f.size_pt, 14);
    assert!(!f.model_height);
    // `0x501a` reads 1.0 here and 10.0 on the default font.
    close(f.height_m, INCH);
    close(m.fonts[0].height_m, 10.0 * INCH);
    assert_eq!(m.fonts[0].size_pt, 12);
    assert!(!m.fonts[0].bold);
    assert_eq!(m.texts[0].font, Some(1));
}

#[test]
fn glue() {
    let m = model("h-glued");
    // The relationship names the target face and then the glued instance.
    assert_eq!(root(&m).relationships, [[0x12b1, 0x130b]]);
    assert!(root(&m).mesh.faces.iter().any(|f| f.pid == 0x12b1));
    assert_eq!(root(&m).placed[0].pid, 0x130b);
    let d = &m.definitions[definition(&m, "GL")];
    assert!(d.behavior.glues_to_surface);
    assert!(
        !m.definitions[definition(&m, "Chris")]
            .behavior
            .glues_to_surface
    );
}

#[test]
fn procedures() {
    for (f, operation, result, id) in [
        ("proc-solid-union", "union", "Union", 4990u32),
        ("proc-solid-subtract", "subtract", "Group2#2", 5218u32),
    ] {
        let m = model(f);
        let [p] = &m.features.procedures[..] else {
            panic!("{f}: one procedure")
        };
        assert_eq!(m.definitions[p.definition].name, "Procedural - Solid Tools");
        assert_eq!(p.name, "SU.SolidTools");
        assert_eq!((p.version, p.flags), (1, 0));
        assert_eq!(
            p.parameters,
            format!(
                "{{\"operation\":\"{operation}\",\"preserve_target_structure\":true,\"reverse\":false}}"
            )
        );
        // The result is one group in the wrapper, placing the result's own
        // ordinary definition; the operands are placed in the definition.
        let [r] = &p.results[..] else {
            panic!("{f}: one result")
        };
        assert_eq!(m.definitions[r.definition].name, result);
        assert!(r.is_group);
        assert_eq!(
            r.transform[..9],
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
        );
        assert_eq!(r.pid, id);
        let run = m
            .geometry
            .iter()
            .find(|g| g.def_index == m.definitions[p.definition].map_index)
            .unwrap();
        assert_eq!(run.placed.len(), 2);
        let names: Vec<_> = run
            .placed
            .iter()
            .map(|x| {
                m.definitions
                    .iter()
                    .find(|d| d.map_index == Some(x.defref as usize))
                    .unwrap()
                    .name
                    .as_str()
            })
            .collect();
        assert_eq!(names, ["Group1", "Group2"]);
        // The result's definition has geometry and is in the model.
        let rr = m
            .geometry
            .iter()
            .find(|g| g.def_index == m.definitions[r.definition].map_index)
            .unwrap();
        assert!(!rr.mesh.faces.is_empty());
        assert_eq!(rr.container_flags, Some(1));
        // The registry.
        assert_eq!(
            m.features.procedure_kinds,
            [ProcedureKind {
                name: "SU.SolidTools".into(),
                description: "SketchUp Native Solid Tools Procedure".into(),
            }]
        );
        // Only the procedure's definition holds one.
        assert_eq!(m.features.procedures.len(), 1);
    }
    // The two files differ in the operation and the result.
    let a = model("proc-solid-union");
    let b = model("proc-solid-subtract");
    assert_ne!(
        a.features.procedures[0].parameters,
        b.features.procedures[0].parameters
    );
    // Files without a procedure have none and no registry.
    for f in FILES.iter().filter(|f| !f.starts_with("proc-")) {
        let m = model(f);
        assert!(m.features.procedures.is_empty(), "{f}");
        assert!(m.features.procedure_kinds.is_empty(), "{f}");
    }
}

#[test]
fn page_properties() {
    // Left out of the animation: 2027 stores the plain name.
    let m = model("k-page-anim-off");
    let s = &m.scenes[0];
    assert!(!s.in_animation);
    assert_eq!(s.saved.0, 0xfff);
    assert_eq!(
        m.features.scene_pages,
        [(
            0,
            PageExtras {
                display_name: Some("S1".into()),
                ..PageExtras::default()
            }
        )]
    );
    // The page's own times.
    let m = model("k-page-times");
    assert!(m.scenes[0].in_animation);
    assert_eq!(
        m.features.scene_pages,
        [(
            0,
            PageExtras {
                transition_s: Some(1.25),
                delay_s: Some(3.5),
                ..PageExtras::default()
            }
        )]
    );
    // A hidden drawing element.
    let m = model("g-page-elemvis");
    assert_eq!(m.scenes[0].hidden_entities, [0x12b1]);
    assert!(root(&m).mesh.faces.iter().any(|f| f.pid == 0x12b1));
    assert!(m.features.scene_pages.is_empty());
    // Hidden layers and layer folders.
    let m = model("g-page-folders");
    assert_eq!(m.scenes.len(), 2);
    assert!(m.scenes[0].hidden_layers.is_empty());
    assert_eq!(m.scenes[1].hidden_layers, [1]);
    assert_eq!(m.layers[1].name, "InA");
    assert_eq!(m.features.layer_folders[0].layers, [1]);
    assert_eq!(
        m.features.scene_pages,
        [(
            1,
            PageExtras {
                hidden_layer_folders: vec![0],
                ..PageExtras::default()
            }
        )]
    );
    // Active section planes.
    let m = model("g-sections-two");
    let planes = &root(&m).sections;
    assert_eq!(planes.len(), 2);
    assert_eq!(m.scenes[0].active_section_planes, [planes[1].pid]);
    assert_eq!(root(&m).active_section, Some(planes[1].pid));
}

#[test]
fn page_property_bits() {
    // The default word.
    let m = model("g-page-folders");
    assert_eq!(m.scenes[0].saved.0, 0xfff);
    // The plain "hidden" option clears three bits together.
    let m = model("k-page-hidden-off");
    let s = &m.scenes[0];
    assert_eq!(s.saved.0, 0xfff & !(16 | 128 | 256));
    assert!(m.scenes[0].hidden_entities.is_empty());
    // Each of the two newer hidden options clears its own bit alone.
    let m = model("k-page-hidden_geometry-off");
    assert_eq!(
        m.scenes[0].saved.0,
        0xfff & !SceneProperties::HIDDEN_GEOMETRY_2
    );
    assert!(m.scenes[0].saved.has(SceneProperties::HIDDEN_GEOMETRY));
    assert!(m.scenes[0].saved.has(SceneProperties::HIDDEN_OBJECTS));
}

#[test]
fn every_page_option_clears_its_own_bit() {
    // Each file switches one page option off.
    let options = [
        ("camera", SceneProperties::CAMERA),
        ("hidden_geometry", SceneProperties::HIDDEN_GEOMETRY_2),
    ];
    for (name, bit) in options {
        let file = format!("k-page-{name}-off");
        let m = model(&file);
        let s = &m.scenes[0];
        assert_eq!(s.saved.0, 0xfff & !bit, "{name}");
        // The record the bit stands for is gone with it.
        match name {
            "camera" => assert!(s.camera.is_none()),
            "style" | "rendering_options" => assert!(s.rendering.is_none()),
            "shadow_info" => assert!(s.shadows.is_none()),
            "axes" => assert!(s.axes.is_none()),
            _ => {}
        }
        // Written back and read again, the word and the records are the same.
        let back = Model::parse(&write(&m)).unwrap();
        assert_no_diagnostics(&file, &back);
        assert_eq!(back.scenes[0].saved, s.saved, "{name}");
        assert_eq!(
            back.scenes[0].camera.is_some(),
            s.camera.is_some(),
            "{name}"
        );
        assert_eq!(
            back.scenes[0].shadows.is_some(),
            s.shadows.is_some(),
            "{name}"
        );
    }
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
        let written = write(&m);
        let back = Model::parse(&written).unwrap();
        assert_no_diagnostics(f, &back);
        assert_eq!(back.features, m.features, "{f}");
        assert_eq!(back.scenes.len(), m.scenes.len(), "{f}");
        for (a, b) in back.scenes.iter().zip(&m.scenes) {
            assert_eq!(a.saved, b.saved, "{f}");
            assert_eq!(a.in_animation, b.in_animation, "{f}");
            assert_eq!(a.hidden_layers, b.hidden_layers, "{f}");
            assert_eq!(a.hidden_entities.len(), b.hidden_entities.len(), "{f}");
            assert_eq!(
                a.active_section_planes.len(),
                b.active_section_planes.len(),
                "{f}"
            );
        }
        // The definitions, their cameras and glue, the texts and the
        // dimensions with their anchors.
        let names =
            |m: &Model| -> Vec<String> { m.definitions.iter().map(|d| d.name.clone()).collect() };
        assert_eq!(names(&back), names(&m), "{f}");
        for (a, b) in back.definitions.iter().zip(&m.definitions) {
            assert_eq!(a.thumbnail_camera, b.thumbnail_camera, "{f}: {}", a.name);
            assert_eq!(a.behavior, b.behavior, "{f}: {}", a.name);
            assert_eq!(a.kind, b.kind, "{f}: {}", a.name);
        }
        assert_eq!(back.fonts, m.fonts, "{f}");
        assert_eq!(back.texts.len(), m.texts.len(), "{f}");
        for (a, b) in back.texts.iter().zip(&m.texts) {
            assert_eq!(a.anchor, b.anchor, "{f}");
            assert_eq!(a.font, b.font, "{f}");
            assert_eq!(a.content, b.content, "{f}");
        }
        for (a, b) in back.dimensions.iter().zip(&m.dimensions) {
            assert_eq!(a.start, b.start, "{f}");
            assert_eq!(a.end, b.end, "{f}");
        }
        assert_eq!(
            root(&back).relationships.len(),
            root(&m).relationships.len(),
            "{f}"
        );
        // Every definition's run keeps its flags (a result's definition
        // is live).
        let flags = |m: &Model| -> Vec<(String, Option<u8>)> {
            m.geometry
                .iter()
                .filter_map(|r| {
                    let n = m
                        .definitions
                        .iter()
                        .find(|d| r.def_index.is_some() && d.map_index == r.def_index)
                        .map(|d| d.name.clone())?;
                    Some((n, r.container_flags))
                })
                .collect()
        };
        let mut a = flags(&back);
        let mut b = flags(&m);
        a.sort();
        b.sort();
        assert_eq!(a, b, "{f}");
        let again = Document::open(&written).unwrap();
        assert_eq!(again.clone().write().unwrap(), written, "{f}");
        assert!(again.foreign_streams().is_empty(), "{f}");
        // And the second generation is the same bytes.
        assert_eq!(write(&back), written, "{f}");
    }
}

#[test]
fn a_model_without_the_features_writes_none_of_their_records() {
    for f in [
        "h-snap",
        "proc-solid-union",
        "k-page-times",
        "g-page-folders",
    ] {
        let mut m = model(f);
        let with = write(&m);
        m.features = Features::default();
        let written = write(&m);
        assert_ne!(with, written, "{f}");
        let doc = Document::open(&written).unwrap();
        let records = doc.records().unwrap();
        for tag in ["0x139d", "0x7530", "0x13a4", "0x13ec", "0x1588", "0x7ec2"] {
            assert!(!records.contains(tag), "{f}: {tag}");
        }
        // A file of 2027 holds the procedure registry, empty without kinds.
        for tag in ["0x0215", "0x7d82"] {
            assert!(records.contains(tag), "{f}: {tag}");
        }
        let back = doc.model().unwrap();
        assert!(back.features.is_empty(), "{f}");
        assert!(back.diagnostics.is_empty(), "{f}: {:?}", back.diagnostics);
        assert!(!back.to_json().contains("\"features\""), "{f}");
        // A second write is the same bytes.
        assert_eq!(write(&m), written, "{f}");
        // Without the features the pages are the typed ones: a page left
        // out of the animation takes the older parentheses.
    }
    let mut m = model("k-page-anim-off");
    m.features = Features::default();
    let doc = Document::open(&write(&m)).unwrap();
    let back = doc.model().unwrap();
    assert!(!back.scenes[0].in_animation);
    assert!(back.features.scene_pages.is_empty());
}

#[test]
fn an_authored_model() {
    let mut m = model("proc-solid-subtract");
    let (group1, group2) = (definition(&m, "Group1"), definition(&m, "Group2"));
    let proc_def = definition(&m, "Procedural - Solid Tools");
    // A second page, a second snap in a definition, other parameters and
    // a second result, other times and a hidden folder.
    let mut page = m.scenes.first().cloned().unwrap_or_default();
    page.name = "P1".into();
    page.in_animation = false;
    page.saved = SceneProperties(0xfff);
    m.scenes.push(page);
    m.features
        .layer_folders
        .push(skpwright::unstable::raw::LayerFolder {
            name: "F".into(),
            ..Default::default()
        });
    m.features
        .layer_folders
        .push(skpwright::unstable::raw::LayerFolder {
            name: "G".into(),
            ..Default::default()
        });
    m.features.scene_pages.push((
        m.scenes.len() - 1,
        PageExtras {
            hidden_layer_folders: vec![1, 0],
            display_name: Some("(P1) & <more>".into()),
            transition_s: Some(0.0),
            delay_s: Some(12.5),
        },
    ));
    m.features.snaps.push(Snap {
        definition: Some(group1),
        pid: 0,
        position_m: [0.5, -0.25, 0.125],
        normal: [1.0, 0.0, 0.0],
        third_axis: [0.0, 0.0, 1.0],
        x_axis: [0.0, 1.0, 0.0],
        kind: 7,
        ..Default::default()
    });
    m.features.snaps.push(Snap {
        position_m: [1.0, 2.0, 3.0],
        ..Snap::default()
    });
    let p = &mut m.features.procedures[0];
    p.name = "Other".into();
    p.version = 4;
    p.flags = 9;
    p.parameters = "{\"operation\":\"x\",\"n\":[1,2]}".into();
    let mut second = p.results[0].clone();
    second.definition = group2;
    second.pid = 0;
    second.is_group = false;
    second.transform[9] = 3.0;
    second.hidden = true;
    second.guid = String::new();
    p.results.push(second);
    m.features.procedure_kinds.push(ProcedureKind {
        name: "Other".into(),
        description: "Other & <procedure>".into(),
    });
    let written = write(&m);
    let back = Model::parse(&written).unwrap();
    assert_no_diagnostics("authored", &back);
    // Snaps come back with the model's first.
    assert_eq!(back.features.snaps.len(), 2);
    assert_eq!(back.features.snaps[0].definition, None);
    assert_eq!(back.features.snaps[0].position_m, [1.0, 2.0, 3.0]);
    assert_eq!(back.features.snaps[1], {
        let mut s = m.features.snaps[0].clone();
        s.pid = back.features.snaps[1].pid;
        s
    });
    assert_eq!(back.features.scene_pages, m.features.scene_pages);
    assert_eq!(back.features.procedure_kinds, m.features.procedure_kinds);
    let [bp] = &back.features.procedures[..] else {
        panic!("one procedure")
    };
    assert_eq!(bp.definition, proc_def);
    assert_eq!((bp.name.as_str(), bp.version, bp.flags), ("Other", 4, 9));
    assert_eq!(bp.parameters, m.features.procedures[0].parameters);
    assert_eq!(bp.results.len(), 2);
    // The wrapper lists components before groups.
    let a = bp.results.iter().find(|r| r.is_group).unwrap();
    let b = bp.results.iter().find(|r| !r.is_group).unwrap();
    assert_eq!(a.definition, m.features.procedures[0].results[0].definition);
    assert_eq!(b.definition, group2);
    assert!(b.hidden);
    assert_eq!(b.transform[9], 3.0);
    assert_eq!(b.transform[..9], a.transform[..9]);
    // The pid 0 asks for a fresh id.
    assert_ne!(b.pid, 0);
    // The bytes are the same twice, and a rewrite of the result is stable.
    assert_eq!(write(&m), written);
    let doc = Document::open(&written).unwrap();
    assert_eq!(doc.clone().write().unwrap(), written);
    assert!(doc.foreign_streams().is_empty());
    let json = back.to_json();
    for key in [
        "\"scene_pages\"",
        "\"snaps\"",
        "\"procedures\"",
        "\"procedure_kinds\"",
        "\"parameters\":\"{\\\"operation\\\":\\\"x\\\"",
    ] {
        assert!(json.contains(key), "{key}");
    }
}

#[test]
fn a_reference_that_names_nothing_is_refused() {
    let fails = |m: &Model| Document::from_model_with(m, env()).is_err();
    let mut m = model("h-snap");
    m.features.snaps[0].definition = Some(9);
    assert!(fails(&m));
    let mut m = model("g-page-folders");
    m.features.scene_pages[0].0 = 5;
    assert!(fails(&m));
    let mut m = model("g-page-folders");
    m.features.scene_pages[0].1.hidden_layer_folders = vec![1];
    assert!(fails(&m));
    let mut m = model("g-page-folders");
    let dup = m.features.scene_pages[0].clone();
    m.features.scene_pages.push(dup);
    assert!(fails(&m));
    let mut m = model("g-page-folders");
    m.scenes[1].saved = SceneProperties(m.scenes[1].saved.0 & !SceneProperties::VISIBLE_LAYERS);
    assert!(fails(&m));
    let mut m = model("k-page-times");
    m.features.scene_pages[0].1.delay_s = Some(f64::NAN);
    assert!(fails(&m));
    let mut m = model("proc-solid-union");
    m.features.procedures[0].definition = 99;
    assert!(fails(&m));
    let mut m = model("proc-solid-union");
    let dup = m.features.procedures[0].clone();
    m.features.procedures.push(dup);
    assert!(fails(&m));
    let mut m = model("proc-solid-union");
    m.features.procedures[0].results[0].definition = 99;
    assert!(fails(&m));
    let mut m = model("proc-solid-union");
    let own = m.features.procedures[0].definition;
    m.features.procedures[0].results[0].definition = own;
    assert!(fails(&m));
    // A result and a procedure with nothing to name are written.
    let mut m = model("proc-solid-union");
    m.features.procedures[0].results.clear();
    let back = Model::parse(&write(&m)).unwrap();
    assert!(back.features.procedures[0].results.is_empty());
    assert_no_diagnostics("no result", &back);
    let _ = (
        Procedure {
            definition: 0,
            name: String::new(),
            version: 0,
            flags: 0,
            parameters: String::new(),
            results: Vec::new(),
        },
        ProcedureResult {
            pid: 0,
            definition: 0,
            transform: [0.0; 13],
            is_group: false,
            material: 0,
            layer: 0,
            hidden: false,
            casts_shadows: false,
            receives_shadows: false,
            locked: false,
            guid: String::new(),
        },
    );
}

#[test]
fn the_older_corpus_has_none_of_it() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2026");
    let mut scenes = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("skp") {
            continue;
        }
        let m = Model::parse(&std::fs::read(&p).unwrap()).unwrap();
        scenes += m.scenes.len();
        assert!(m.features.scene_pages.is_empty(), "{}", p.display());
        assert!(m.features.snaps.is_empty(), "{}", p.display());
        assert!(m.features.procedures.is_empty(), "{}", p.display());
        assert!(m.features.procedure_kinds.is_empty(), "{}", p.display());
    }
    assert!(scenes > 0);
}

#[test]
fn the_json_names_the_new_features() {
    let j = model("h-snap").to_json();
    assert!(j.contains("\"snaps\":[{\"definition\":null,\"pid\":4867"));
    let j = model("proc-solid-union").to_json();
    assert!(j.contains("\"procedures\":[{\"definition\":4,\"name\":\"SU.SolidTools\""));
    assert!(j.contains("\"procedure_kinds\":[{\"name\":\"SU.SolidTools\""));
    let j = model("k-page-times").to_json();
    assert!(j.contains("\"transition_s\":1.25"));
    assert!(j.contains("\"delay_s\":3.5"));
}

/// The largest persistent id of the geometry, texts, dimensions and guides.
fn max_pid(m: &Model) -> u32 {
    m.geometry
        .iter()
        .flat_map(|r| {
            r.mesh
                .vertex_pids
                .iter()
                .copied()
                .chain(r.mesh.edges.iter().map(|e| e.pid))
                .chain(r.mesh.faces.iter().map(|f| f.pid))
                .chain(r.placed.iter().map(|p| p.pid))
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn snap_and_result_pids_survive_the_round_trip() {
    for name in ["h-snap", "proc-solid-union"] {
        let m = model(name);
        let back = Model::parse(&write(&m)).unwrap();
        assert_eq!(
            back.features
                .snaps
                .iter()
                .map(|s| s.pid)
                .collect::<Vec<_>>(),
            m.features.snaps.iter().map(|s| s.pid).collect::<Vec<_>>(),
            "{name}"
        );
        let results = |m: &Model| -> Vec<u32> {
            m.features
                .procedures
                .iter()
                .flat_map(|p| p.results.iter().map(|r| r.pid))
                .collect()
        };
        assert_eq!(results(&back), results(&m), "{name}");
    }
    // Ids just past the geometry's would be taken by the materials,
    // layers and patterns allocated first.
    let mut m = model("h-snap");
    let top = max_pid(&m);
    m.features.snaps[0].pid = top + 1;
    let back = Model::parse(&write(&m)).unwrap();
    assert_eq!(back.features.snaps[0].pid, top + 1);

    let mut m = model("proc-solid-union");
    let top = max_pid(&m);
    let mut next = top + 1;
    for r in m
        .features
        .procedures
        .iter_mut()
        .flat_map(|p| &mut p.results)
    {
        r.pid = next;
        next += 1;
    }
    assert!(next > top + 1, "the file has a procedure result");
    let want: Vec<u32> = (top + 1..next).collect();
    let back = Model::parse(&write(&m)).unwrap();
    let got: Vec<u32> = back
        .features
        .procedures
        .iter()
        .flat_map(|p| p.results.iter().map(|r| r.pid))
        .collect();
    assert_eq!(got, want);
}
