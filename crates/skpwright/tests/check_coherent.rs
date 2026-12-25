//! `RawModel::check_coherent`: it passes on every committed file that is
//! read with no fallback, and fails on each kind of dangling reference.

use std::path::{Path, PathBuf};

use skpwright::unstable::raw::{
    Anchor, Arc, Attributes, Curve, Definition, Dimension, GeometryRun, Guide, GuidePoint,
    ImagePlacement, Instance, Layer, LayerFolder, Material, Mesh, MeshEdge, MeshFace,
    PageEnvironment, PageExtras, PlacedInstance, Polyline, Procedure, ProcedureResult,
    RadialDimension, RawModel, Scene, SectionPlane, Snap, Style, Text, TextDefaults,
};
use skpwright::{DefinitionKind, Diagnostic, Dictionary, Owner};

fn skp_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            skp_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "skp") {
            out.push(path);
        }
    }
}

fn fell_back(model: &RawModel) -> bool {
    model.diagnostics.iter().any(|d| {
        matches!(
            d,
            Diagnostic::ContinuousFallback { .. }
                | Diagnostic::WholeFileRefused { .. }
                | Diagnostic::HeuristicFraming { .. }
                | Diagnostic::HeuristicAnchor { .. }
                | Diagnostic::HeuristicLinkage { .. }
        )
    })
}

#[test]
fn every_committed_file_read_with_no_fallback_is_coherent() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files = Vec::new();
    skp_files(&corpus, &mut files);
    files.sort();
    assert!(files.len() > 500, "only {} files found", files.len());
    let (mut checked, mut failures) = (0, Vec::new());
    for path in &files {
        let name = path.strip_prefix(&corpus).unwrap().display().to_string();
        // A file SketchUp refuses, or one that is damaged, has no model.
        let Ok(model) = RawModel::read(path) else {
            continue;
        };
        if fell_back(&model) {
            continue;
        }
        checked += 1;
        if let Err(why) = model.check_coherent() {
            failures.push(format!("{name}: {why}"));
        }
    }
    assert!(checked > 500, "only {checked} files checked");
    assert!(
        failures.is_empty(),
        "{} of {checked} files are not coherent:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

const AT: [f64; 13] = [
    1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
];

/// A coherent model with one of every kind of reference.
fn full() -> RawModel {
    let mesh = Mesh {
        vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        vertex_pids: vec![1, 2, 3],
        edges: [(0, 1), (1, 2), (2, 0)]
            .iter()
            .enumerate()
            .map(|(i, &(v0, v1))| MeshEdge {
                pid: 4 + i as u32,
                v0,
                v1,
                layer: 1,
                material: Some(1),
                curve: (i < 2).then_some(0),
                ..Default::default()
            })
            .collect(),
        faces: vec![MeshFace {
            pid: 7,
            outer: vec![0, 1, 2],
            front_material: Some(1),
            back_material: Some(1),
            layer: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    let root = GeometryRun {
        mesh,
        curves: vec![Curve {
            pid: 8,
            members: 2,
            arc: None,
        }],
        curve_members: vec![2],
        placed: vec![PlacedInstance {
            pid: 9,
            defref: 10,
            transform: AT,
            material: 1,
            layer: 1,
            ..Default::default()
        }],
        images: vec![ImagePlacement {
            pid: 11,
            defref: 10,
            transform: AT,
            hidden: false,
            layer: 1,
            casts_shadows: false,
            receives_shadows: true,
        }],
        sections: vec![SectionPlane {
            pid: 12,
            plane: [0.0, 0.0, 1.0, 0.0],
            layer: 1,
            material: Some(1),
            hatch: Some(0),
            ..Default::default()
        }],
        guide_points: vec![GuidePoint {
            pid: 13,
            layer: 1,
            material: Some(1),
            ..Default::default()
        }],
        polylines: vec![Polyline {
            pid: 14,
            points_m: vec![[0.0; 3], [1.0; 3]],
            layer: 1,
            material: Some(1),
            ..Default::default()
        }],
        active_section: Some(12),
        relationships: vec![[9, 11]],
        ..Default::default()
    };
    let definition = GeometryRun {
        def_index: Some(10),
        mesh: Mesh {
            vertices: vec![[0.0; 3]],
            vertex_pids: vec![20],
            ..Default::default()
        },
        ..Default::default()
    };
    let layer = |name: &str| Layer {
        name: name.into(),
        visible: true,
        rgba: [255, 84, 84, 255],
    };
    let anchor = Anchor {
        kind: 2,
        point_m: [0.0; 3],
        entity: Some(20),
        path: vec![9],
        second: Some(4),
        second_path: vec![],
        ..Default::default()
    };
    let mut m = RawModel {
        definitions: vec![Definition {
            name: "Part".into(),
            kind: DefinitionKind::Component,
            map_index: Some(10),
            ..Default::default()
        }],
        definition_links: vec![(10, 0)],
        materials: vec![Material::Solid {
            name: "Red".into(),
            rgba: [200, 0, 0, 255],
            opacity: 1.0,
            colorize_type: 0,
        }],
        material_links: vec![(1, 0)],
        layers: vec![layer("Layer0"), layer("Walls")],
        layer_links: vec![(0, 0), (1, 1)],
        active_layer: Some(1),
        current_material: Some(0),
        geometry: vec![definition, root],
        instances: vec![Instance {
            pid: 9,
            definition: Some("Part".into()),
            defref: 10,
            offset: 0,
            translation_m: [0.0; 3],
            transform: AT,
            material: Some(1),
            name: Some("One".into()),
            is_group: Some(false),
            hidden: Some(false),
            layer: Some(1),
            slot: None,
            guid: String::new(),
            casts_shadows: Some(true),
            receives_shadows: Some(true),
            locked: Some(false),
        }],
        styles: vec![Style {
            name: "Plain".into(),
            description: String::new(),
            guid: String::new(),
            settings: skpwright::RenderingOptions::default(),
            watermarks: Vec::new(),
            strokes: None,
            items: Vec::new(),
        }],
        active_style: Some(0),
        fonts: vec![font()],
        scenes: vec![Scene {
            name: "One".into(),
            style: Some("Plain".into()),
            hidden_entities: vec![7],
            active_section_planes: vec![12],
            hidden_layers: vec![1],
            ..Default::default()
        }],
        selected_scene: Some(0),
        guides: vec![Guide {
            def_index: Some(10),
            point_m: [0.0; 3],
            direction: [1.0, 0.0, 0.0],
            pid: 15,
            bounds: [-1e30, 1e30],
            layer: 1,
            material: Some(1),
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            stipple: 0xffff,
            ..Default::default()
        }],
        texts: vec![Text {
            pid: 16,
            anchor: anchor.clone(),
            font: Some(0),
            layer: 1,
            material: Some(1),
            ..Default::default()
        }],
        dimensions: vec![Dimension {
            pid: 17,
            def_index: None,
            text_override: String::new(),
            start: anchor.clone(),
            end: anchor,
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            offset_m: 0.0,
            text_position: 0,
            aligned: false,
            font: Some(0),
            arrow: 1,
            layer: 1,
            material: Some(1),
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            variant: 1,
            undecoded: 0.0,
            ..Default::default()
        }],
        radial_dimensions: vec![RadialDimension {
            pid: 18,
            def_index: None,
            edge: Some(4),
            arc: None,
            diameter: false,
            leader: [0.0; 2],
            text_override: String::new(),
            font: Some(0),
            aligned: false,
            arrow: 3,
            layer: 1,
            material: Some(1),
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
        }],
        text_defaults: Some(TextDefaults {
            font: Some(0),
            screen_font: Some(0),
            arrow: 0,
            leader_text_color: [0, 0, 0, 255],
            screen_text_color: [0, 0, 0, 255],
            leader: 2,
        }),
        dictionaries: vec![
            owned(Owner::Face(1, 0)),
            owned(Owner::Definition(0)),
            owned(Owner::LayerFolder(1)),
        ],
        ..Default::default()
    };
    let f = &mut m.features;
    f.hatch_patterns = vec![Default::default()];
    f.material_hatch = vec![(0, 0)];
    f.instance_hatch = vec![(0, 0)];
    f.layer_folders = vec![LayerFolder {
        name: "Top".into(),
        layers: vec![1],
        folders: vec![LayerFolder {
            name: "Sub".into(),
            ..Default::default()
        }],
        ..Default::default()
    }];
    f.layer_line_styles = vec![(1, 2)];
    f.layer_page_behavior = vec![(1, 1)];
    f.material_pbr = vec![(0, Default::default())];
    f.environments = vec![Default::default()];
    f.current_environment = Some(0);
    f.scene_environment = vec![(
        0,
        PageEnvironment {
            environment: Some(0),
            ..Default::default()
        },
    )];
    f.scene_pages = vec![(
        0,
        PageExtras {
            hidden_layer_folders: vec![1],
            ..Default::default()
        },
    )];
    f.snaps = vec![Snap {
        definition: Some(0),
        pid: 19,
        ..Default::default()
    }];
    f.procedures = vec![Procedure {
        definition: 0,
        name: "Union".into(),
        version: 1,
        flags: 0,
        parameters: "{}".into(),
        results: vec![ProcedureResult {
            pid: 21,
            definition: 0,
            transform: AT,
            is_group: false,
            material: 1,
            layer: 1,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            locked: false,
            guid: String::new(),
        }],
    }];
    m
}

fn font() -> skpwright::unstable::raw::Font {
    skpwright::unstable::raw::Font {
        family: "Arial".into(),
        bold: false,
        italic: false,
        size_pt: 10,
        model_height: false,
        height_m: 0.254,
        ..Default::default()
    }
}

fn owned(owner: Owner) -> Attributes {
    Attributes {
        owner,
        dictionaries: vec![Dictionary::default()],
    }
}

fn root(m: &mut RawModel) -> &mut GeometryRun {
    &mut m.geometry[1]
}

#[test]
fn the_full_model_is_coherent_and_so_is_a_new_one() {
    assert_eq!(full().check_coherent(), Ok(()));
    assert_eq!(RawModel::default().check_coherent(), Ok(()));
    assert_eq!(skpwright::Model::new().as_raw().check_coherent(), Ok(()));
}

type Break = (&'static str, fn(&mut RawModel));

/// One dangling holder of each kind.
const BREAKS: &[Break] = &[
    ("definition_links unsorted", |m| {
        m.definitions.push(Definition {
            map_index: Some(30),
            ..Default::default()
        });
        m.definition_links.insert(0, (30, 1));
    }),
    ("definition link index", |m| m.definition_links[0].1 = 5),
    ("definition without link", |m| {
        m.definitions.push(Definition {
            map_index: Some(30),
            ..Default::default()
        })
    }),
    ("two definitions with one map index", |m| {
        let d = m.definitions[0].clone();
        m.definitions.push(d);
    }),
    ("material link index", |m| m.material_links[0].1 = 1),
    ("material link at slot 0", |m| m.material_links.push((0, 0))),
    ("layer link index", |m| m.layer_links[1].1 = 2),
    ("active layer", |m| m.active_layer = Some(2)),
    ("current material", |m| m.current_material = Some(1)),
    ("selected scene", |m| m.selected_scene = Some(1)),
    ("active style", |m| m.active_style = Some(1)),
    ("run def_index", |m| m.geometry[0].def_index = Some(99)),
    ("second root run", |m| {
        m.geometry.push(GeometryRun::default())
    }),
    ("placement defref", |m| root(m).placed[0].defref = 99),
    ("placement material", |m| root(m).placed[0].material = 9),
    ("placement layer", |m| root(m).placed[0].layer = 9),
    ("image defref", |m| root(m).images[0].defref = 99),
    ("image layer", |m| root(m).images[0].layer = 9),
    ("row joined to nothing", |m| m.instances[0].pid = 99),
    ("surplus row", |m| {
        let row = m.instances[0].clone();
        m.instances.push(row);
    }),
    ("row defref", |m| m.instances[0].defref = 99),
    ("row definition name", |m| {
        m.instances[0].definition = Some("Other".into())
    }),
    ("row material", |m| m.instances[0].material = Some(0)),
    ("row layer", |m| m.instances[0].layer = Some(0)),
    ("row transform", |m| m.instances[0].transform[9] = 1.0),
    ("row translation", |m| m.instances[0].translation_m[0] = 1.0),
    ("row hidden", |m| m.instances[0].hidden = Some(true)),
    ("face front material", |m| {
        root(m).mesh.faces[0].front_material = Some(9)
    }),
    ("face back material", |m| {
        root(m).mesh.faces[0].back_material = Some(9)
    }),
    ("face layer", |m| root(m).mesh.faces[0].layer = 9),
    ("face outer vertex", |m| root(m).mesh.faces[0].outer[0] = 3),
    ("face hole vertex", |m| {
        root(m).mesh.faces[0].holes.push(vec![0, 1, 3])
    }),
    ("edge v0", |m| root(m).mesh.edges[0].v0 = 3),
    ("edge v1", |m| root(m).mesh.edges[0].v1 = 3),
    ("edge layer", |m| root(m).mesh.edges[0].layer = 9),
    ("edge material", |m| {
        root(m).mesh.edges[0].material = Some(9)
    }),
    ("edge curve", |m| root(m).mesh.edges[0].curve = Some(1)),
    ("vertex_pids length", |m| {
        root(m).mesh.vertex_pids.pop();
    }),
    ("vertices_in length", |m| {
        root(m).mesh.vertices_in = vec![[0.0; 3]]
    }),
    ("curve member count", |m| root(m).curves[0].members = 3),
    ("curve_members", |m| root(m).curve_members = vec![2, 1]),
    ("active section", |m| root(m).active_section = Some(99)),
    ("relationship", |m| root(m).relationships[0][1] = 99),
    ("image own key", |m| {
        m.image_own.insert((0, 99), Default::default());
    }),
    ("section layer", |m| root(m).sections[0].layer = 9),
    ("section material", |m| {
        root(m).sections[0].material = Some(9)
    }),
    ("section hatch", |m| root(m).sections[0].hatch = Some(1)),
    ("guide point layer", |m| root(m).guide_points[0].layer = 9),
    ("guide point material", |m| {
        root(m).guide_points[0].material = Some(9)
    }),
    ("polyline layer", |m| root(m).polylines[0].layer = 9),
    ("polyline material", |m| {
        root(m).polylines[0].material = Some(9)
    }),
    ("guide def_index", |m| m.guides[0].def_index = Some(99)),
    ("guide layer", |m| m.guides[0].layer = 9),
    ("guide material", |m| m.guides[0].material = Some(9)),
    ("text def_index", |m| m.texts[0].def_index = Some(99)),
    ("text layer", |m| m.texts[0].layer = 9),
    ("text material", |m| m.texts[0].material = Some(9)),
    ("text font", |m| m.texts[0].font = Some(1)),
    ("anchor entity", |m| m.texts[0].anchor.entity = Some(99)),
    ("anchor path a step short", |m| {
        m.texts[0].anchor.path.clear()
    }),
    ("anchor path", |m| m.texts[0].anchor.path = vec![99]),
    ("anchor second", |m| m.texts[0].anchor.second = Some(99)),
    ("anchor second path", |m| {
        m.texts[0].anchor.second_path = vec![99]
    }),
    ("dimension def_index", |m| {
        m.dimensions[0].def_index = Some(99)
    }),
    ("dimension layer", |m| m.dimensions[0].layer = 9),
    ("dimension material", |m| m.dimensions[0].material = Some(9)),
    ("dimension font", |m| m.dimensions[0].font = Some(1)),
    ("dimension start", |m| {
        m.dimensions[0].start.entity = Some(99)
    }),
    ("dimension end", |m| m.dimensions[0].end.path = vec![99]),
    ("radial def_index", |m| {
        m.radial_dimensions[0].def_index = Some(99)
    }),
    ("radial layer", |m| m.radial_dimensions[0].layer = 9),
    ("radial material", |m| {
        m.radial_dimensions[0].material = Some(9)
    }),
    ("radial font", |m| m.radial_dimensions[0].font = Some(1)),
    ("radial edge", |m| m.radial_dimensions[0].edge = Some(7)),
    ("text default font", |m| {
        m.text_defaults.as_mut().unwrap().font = Some(1)
    }),
    ("screen text default font", |m| {
        m.text_defaults.as_mut().unwrap().screen_font = Some(1)
    }),
    ("dimension default font", |m| {
        m.dimension_defaults = Some(skpwright::unstable::raw::DimensionDefaults {
            font: Some(1),
            aligned: false,
            arrow: 0,
            text_position: 0,
            color: [0, 0, 0, 255],
            highlight_non_associated: false,
            radius_prefix: true,
            hide_foreshortened: false,
            hide_small: false,
        })
    }),
    ("scene hidden entity", |m| {
        m.scenes[0].hidden_entities = vec![99]
    }),
    ("scene section plane", |m| {
        m.scenes[0].active_section_planes = vec![99]
    }),
    ("scene hidden layer", |m| {
        m.scenes[0].hidden_layers = vec![2]
    }),
    ("scene style name", |m| {
        m.scenes[0].style = Some("Gone".into())
    }),
    ("dictionaries of a face", |m| {
        m.dictionaries.push(owned(Owner::Face(1, 1)))
    }),
    ("dictionaries of a run", |m| {
        m.dictionaries.push(owned(Owner::Edge(2, 0)))
    }),
    ("dictionaries of a vertex", |m| {
        m.dictionaries.push(owned(Owner::Vertex(0, 1)))
    }),
    ("dictionaries of an edge", |m| {
        m.dictionaries.push(owned(Owner::Edge(1, 3)))
    }),
    ("dictionaries of a curve", |m| {
        m.dictionaries.push(owned(Owner::Curve(1, 1)))
    }),
    ("dictionaries of an instance", |m| {
        m.dictionaries.push(owned(Owner::Instance(1, 1)))
    }),
    ("dictionaries of an image", |m| {
        m.dictionaries.push(owned(Owner::Image(1, 1)))
    }),
    ("dictionaries of a section plane", |m| {
        m.dictionaries.push(owned(Owner::SectionPlane(1, 1)))
    }),
    ("dictionaries of a guide point", |m| {
        m.dictionaries.push(owned(Owner::GuidePoint(1, 1)))
    }),
    ("dictionaries of a polyline", |m| {
        m.dictionaries.push(owned(Owner::Polyline(1, 1)))
    }),
    ("dictionaries of a definition", |m| {
        m.dictionaries.push(owned(Owner::Definition(1)))
    }),
    ("dictionaries of a material", |m| {
        m.dictionaries.push(owned(Owner::Material(1)))
    }),
    ("dictionaries of a layer", |m| {
        m.dictionaries.push(owned(Owner::Layer(2)))
    }),
    ("dictionaries of a guide", |m| {
        m.dictionaries.push(owned(Owner::Guide(1)))
    }),
    ("dictionaries of a text", |m| {
        m.dictionaries.push(owned(Owner::Text(1)))
    }),
    ("dictionaries of a dimension", |m| {
        m.dictionaries.push(owned(Owner::Dimension(1)))
    }),
    ("dictionaries of a radial dimension", |m| {
        m.dictionaries.push(owned(Owner::RadialDimension(1)))
    }),
    ("dictionaries of a scene", |m| {
        m.dictionaries.push(owned(Owner::Scene(1)))
    }),
    ("dictionaries of a scene's rendering", |m| {
        m.dictionaries.push(owned(Owner::SceneRendering(1)))
    }),
    ("dictionaries of a scene's shadows", |m| {
        m.dictionaries.push(owned(Owner::SceneShadowInfo(1)))
    }),
    ("dictionaries of a scene's axes", |m| {
        m.dictionaries.push(owned(Owner::SceneAxes(1)))
    }),
    ("dictionaries of a style", |m| {
        m.dictionaries.push(owned(Owner::Style(1)))
    }),
    ("dictionaries of a folder", |m| {
        m.dictionaries.push(owned(Owner::LayerFolder(2)))
    }),
    ("dictionaries of a hatch pattern", |m| {
        m.dictionaries.push(owned(Owner::HatchPattern(1)))
    }),
    ("dictionaries of a line style", |m| {
        m.dictionaries.push(owned(Owner::LineStyle(12)))
    }),
    ("material_hatch material", |m| {
        m.features.material_hatch[0].0 = 1
    }),
    ("material_hatch pattern", |m| {
        m.features.material_hatch[0].1 = 1
    }),
    ("instance_hatch row", |m| m.features.instance_hatch[0].0 = 1),
    ("instance_hatch pattern", |m| {
        m.features.instance_hatch[0].1 = 1
    }),
    ("folder layer", |m| {
        m.features.layer_folders[0].folders[0].layers = vec![2]
    }),
    ("layer line style layer", |m| {
        m.features.layer_line_styles[0].0 = 2
    }),
    ("layer line style style", |m| {
        m.features.layer_line_styles[0].1 = 12
    }),
    ("layer page behavior", |m| {
        m.features.layer_page_behavior[0].0 = 2
    }),
    ("material pbr", |m| m.features.material_pbr[0].0 = 1),
    ("current environment", |m| {
        m.features.current_environment = Some(1)
    }),
    ("scene environment scene", |m| {
        m.features.scene_environment[0].0 = 1
    }),
    ("scene environment environment", |m| {
        m.features.scene_environment[0].1.environment = Some(1)
    }),
    ("scene page scene", |m| m.features.scene_pages[0].0 = 1),
    ("scene page folder", |m| {
        m.features.scene_pages[0].1.hidden_layer_folders = vec![2]
    }),
    ("snap definition", |m| {
        m.features.snaps[0].definition = Some(1)
    }),
    ("procedure definition", |m| {
        m.features.procedures[0].definition = 1
    }),
    ("procedure result definition", |m| {
        m.features.procedures[0].results[0].definition = 1
    }),
    ("procedure result material", |m| {
        m.features.procedures[0].results[0].material = 9
    }),
    ("procedure result layer", |m| {
        m.features.procedures[0].results[0].layer = 9
    }),
];

#[test]
fn each_kind_of_dangling_holder_is_found() {
    for (what, break_it) in BREAKS {
        let mut m = full();
        break_it(&mut m);
        assert!(m.check_coherent().is_err(), "{what} passed");
    }
}

/// The arc of a radial dimension is its own geometry, not a reference.
#[test]
fn an_edgeless_radial_dimension_is_coherent() {
    let mut m = full();
    m.radial_dimensions[0].edge = None;
    m.radial_dimensions[0].arc = Some(Arc {
        center_m: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        x_axis_m: [1.0, 0.0, 0.0],
        y_axis_m: [0.0, 1.0, 0.0],
        radius_m: 1.0,
        start_rad: 0.0,
        end_rad: 1.0,
        ..Default::default()
    });
    assert_eq!(m.check_coherent(), Ok(()));
}

/// The kept values of a file are keyed by list position.
#[test]
fn a_kept_value_past_its_list_is_found() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2027/j-attr-style.skp");
    let read = RawModel::read(path).unwrap();
    assert_eq!(read.check_coherent(), Ok(()));
    let mut cut = read.clone();
    cut.styles.clear();
    cut.active_style = None;
    cut.scenes.iter_mut().for_each(|s| s.style = None);
    cut.dictionaries
        .retain(|a| !matches!(a.owner, Owner::Style(_)));
    let why = cut.check_coherent().unwrap_err();
    assert!(why.starts_with("carried "), "{why}");
}
