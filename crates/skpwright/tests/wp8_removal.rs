//! D7 removal, `retain_*`, `clear`, `move_instance`, `remove_unused_*`
//! and `make_persistent_ids_unique`, with R8. Final place:
//! `tests/wp8_removal.rs`.

mod common;

use std::collections::BTreeMap;
use std::time::Instant;

use skpwright::unstable::raw::{
    Definition, GeometryRun, GuidePoint, Instance, Material, PlacedInstance, RawModel,
};
use skpwright::{
    Anchor, CurveArc, DefinitionKind, Dictionary, DimensionData, EdgeId, Entities, EntityId,
    ErrorKind, FontData, Model, Owner, OwnerId, RadialDimensionData, Release, RenderingOptions,
    TextData, Transform, WriteEnv, WriteOptions,
};

#[track_caller]
fn coherent(m: &Model) {
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
}

fn write(m: &Model, release: Release) -> RawModel {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    RawModel::parse(&m.to_bytes(&options).unwrap().bytes).unwrap()
}

/// What a file holds, by kind.
fn counts(m: &RawModel) -> BTreeMap<&'static str, usize> {
    let sum = |f: fn(&skpwright::unstable::raw::GeometryRun) -> usize| -> usize {
        m.geometry.iter().map(f).sum()
    };
    BTreeMap::from([
        ("materials", m.materials.len()),
        ("layers", m.layers.len()),
        ("definitions", m.definitions.len()),
        ("placements", sum(|r| r.placed.len())),
        ("faces", sum(|r| r.mesh.faces.len())),
        ("edges", sum(|r| r.mesh.edges.len())),
        ("vertices", sum(|r| r.mesh.vertices.len())),
        ("curves", sum(|r| r.curves.len())),
        ("sections", sum(|r| r.sections.len())),
        ("guide points", sum(|r| r.guide_points.len())),
        ("polylines", sum(|r| r.polylines.len())),
        ("guides", m.guides.len()),
        ("texts", m.texts.len()),
        ("dimensions", m.dimensions.len()),
        ("radial dimensions", m.radial_dimensions.len()),
        ("scenes", m.scenes.len()),
        ("styles", m.styles.len()),
    ])
}

/// What a file holds, by content: each item of each kind with its
/// references resolved to names and persistent ids, so that two files
/// compare whatever their slots and list positions are.
type Content = BTreeMap<&'static str, Vec<String>>;

fn content(m: &RawModel) -> Content {
    let mat = |slot: Option<u16>| match slot.filter(|&s| s != 0).and_then(|s| m.material_of(s)) {
        Some(Material::Solid { name, .. } | Material::Textured { name, .. }) => name.clone(),
        None => "-".into(),
    };
    let layer = |slot: u16| match m.layer_of(slot) {
        Some(l) if slot != 0 => l.name.clone(),
        _ => "-".into(),
    };
    let definition = |defref: u32| {
        let link = m.definition_links.iter().find(|l| l.0 == defref).unwrap();
        m.definitions[link.1].name.clone()
    };
    let within = |def_index: Option<usize>| match def_index {
        None => "Root".to_string(),
        Some(map) => {
            let d = m.definitions.iter().find(|d| d.map_index == Some(map));
            d.unwrap().name.clone()
        }
    };
    let font = |i: Option<usize>| i.map_or("-".to_string(), |i| m.fonts[i].family.clone());
    let layer_at = |i: usize| m.layers[i].name.clone();
    let mut out = Content::new();
    let mut put = |kind, item: String| out.entry(kind).or_default().push(item);
    for x in &m.materials {
        put("materials", format!("{x:?}"));
    }
    for x in &m.layers {
        put("layers", format!("{x:?}"));
    }
    for x in &m.definitions {
        let mut d = x.clone();
        d.map_index = None;
        d.guid.clear();
        put("definitions", format!("{d:?}"));
    }
    for run in &m.geometry {
        let at = within(run.def_index);
        let mesh = &run.mesh;
        let point = |i: u32| mesh.vertices[i as usize];
        for (i, v) in mesh.vertices.iter().enumerate() {
            let pid = mesh.vertex_pids.get(i);
            put("vertices", format!("[in={at}] {pid:?} {v:?}"));
        }
        for x in &mesh.faces {
            let ring = |l: &[u32]| l.iter().map(|&i| point(i)).collect::<Vec<_>>();
            let holes: Vec<_> = x.holes.iter().map(|h| ring(h)).collect();
            let mut f = x.clone();
            (f.outer, f.holes) = (Vec::new(), Vec::new());
            (f.front_material, f.back_material, f.layer) = (None, None, 0);
            put(
                "faces",
                format!(
                    "[in={at}] {f:?} {:?} {holes:?} [front={}] [back={}] [layer={}]",
                    ring(&x.outer),
                    mat(x.front_material),
                    mat(x.back_material),
                    layer(x.layer),
                ),
            );
        }
        for x in &mesh.edges {
            let curve = x
                .curve
                .map_or("-".to_string(), |c| run.curves[c as usize].pid.to_string());
            let mut e = *x;
            (e.v0, e.v1, e.layer, e.material, e.curve) = (0, 0, 0, None, None);
            put(
                "edges",
                format!(
                    "[in={at}] {e:?} {:?} {:?} [curve={curve}] [mat={}] [layer={}]",
                    point(x.v0),
                    point(x.v1),
                    mat(x.material),
                    layer(x.layer),
                ),
            );
        }
        for x in &run.curves {
            put("curves", format!("[in={at}] {x:?}"));
        }
        for x in &run.placed {
            let mut p = x.clone();
            (p.defref, p.material, p.layer, p.slot) = (0, 0, 0, None);
            p.guid.clear();
            put(
                "placements",
                format!(
                    "[in={at}] {p:?} [def={}] [mat={}] [layer={}]",
                    definition(x.defref),
                    mat(Some(x.material)),
                    layer(x.layer),
                ),
            );
        }
        for x in &run.images {
            let mut p = x.clone();
            (p.defref, p.layer) = (0, 0);
            let of = (definition(x.defref), layer(x.layer));
            put("images", format!("[in={at}] {p:?} {of:?}"));
        }
        for x in &run.sections {
            let mut p = x.clone();
            (p.material, p.layer) = (None, 0);
            put(
                "sections",
                format!(
                    "[in={at}] {p:?} [mat={}] [layer={}]",
                    mat(x.material),
                    layer(x.layer)
                ),
            );
        }
        for x in &run.guide_points {
            let mut p = x.clone();
            (p.material, p.layer) = (None, 0);
            let of = (mat(x.material), layer(x.layer));
            put("guide points", format!("[in={at}] {p:?} {of:?}"));
        }
        for x in &run.polylines {
            let mut p = x.clone();
            (p.material, p.layer) = (None, 0);
            let of = (mat(x.material), layer(x.layer));
            put("polylines", format!("[in={at}] {p:?} {of:?}"));
        }
        if let Some(id) = run.active_section {
            put("active sections", format!("[in={at}] {id}"));
        }
    }
    for x in &m.instances {
        let mut r = x.clone();
        (r.defref, r.offset, r.slot, r.material, r.layer) = (0, 0, None, None, None);
        r.guid.clear();
        put(
            "rows",
            format!(
                "{r:?} [def={}] [mat={}] [layer={}]",
                definition(x.defref),
                mat(x.material),
                layer(x.layer.unwrap_or(0)),
            ),
        );
    }
    macro_rules! annotations {
        ($kind:literal, $list:ident $(, $font:ident)?) => {
            for x in &m.$list {
                let mut a = x.clone();
                (a.def_index, a.material, a.layer) = (None, None, 0);
                $(a.$font = None;)?
                let item = format!(
                    "[in={}] {a:?} [mat={}] [layer={}]",
                    within(x.def_index),
                    mat(x.material),
                    layer(x.layer),
                );
                $(let item = format!("{item} [font={}]", font(x.$font));)?
                put($kind, item);
            }
        };
    }
    annotations!("guides", guides);
    annotations!("texts", texts, font);
    annotations!("dimensions", dimensions, font);
    annotations!("radial dimensions", radial_dimensions, font);
    for x in &m.scenes {
        let mut sc = x.clone();
        let layers: String = (sc.hidden_layers.drain(..))
            .map(|i| format!(" [hidden_layer={}]", layer_at(i)))
            .collect();
        let hides: String = (sc.hidden_entities.drain(..))
            .map(|i| format!(" [hides={i}]"))
            .collect();
        let planes: String = (sc.active_section_planes.drain(..))
            .map(|i| format!(" [plane={i}]"))
            .collect();
        put("scenes", format!("{sc:?}{layers}{hides}{planes}"));
    }
    for x in &m.styles {
        let mut st = x.clone();
        st.guid.clear();
        put("styles", format!("{st:?}"));
    }
    for x in &m.fonts {
        // A read font keeps its height's stored inches beside the meters.
        let mut font = x.clone();
        font.twin = Default::default();
        put("fonts", format!("{font:?}"));
    }
    let mut folders: Vec<_> = m.features.layer_folders.iter().collect();
    while let Some(f) = folders.pop() {
        let held: Vec<_> = f.layers.iter().map(|&i| layer_at(i)).collect();
        put("folders", format!("{} {held:?}", f.name));
        folders.extend(&f.folders);
    }
    let run = |r: usize| &m.geometry[r];
    for a in &m.dictionaries {
        let owner = match a.owner {
            Owner::Material(i) => format!("material {}", mat_name(&m.materials[i])),
            Owner::Layer(i) => format!("layer {}", layer_at(i)),
            Owner::Definition(i) => format!("definition {}", m.definitions[i].name),
            Owner::Face(r, i) => format!("face {}", run(r).mesh.faces[i].pid),
            Owner::Edge(r, i) => format!("edge {}", run(r).mesh.edges[i].pid),
            Owner::Curve(r, i) => format!("curve {}", run(r).curves[i].pid),
            Owner::Instance(r, i) => format!("instance {}", run(r).placed[i].pid),
            Owner::Scene(i) => format!("scene {}", m.scenes[i].name),
            Owner::Style(i) => format!("style {}", m.styles[i].name),
            other => format!("{other:?}"),
        };
        for d in &a.dictionaries {
            put("dictionaries", format!("<{owner}> {d:?}"));
        }
    }
    let name = |i: Option<usize>, of: &dyn Fn(usize) -> String| i.map_or("-".into(), of);
    put(
        "model",
        format!(
            "[selected={}] [active_layer={}] [current={}] [active_style={}]",
            name(m.selected_scene, &|i| m.scenes[i].name.clone()),
            name(m.active_layer.filter(|&i| i != 0), &layer_at),
            name(m.current_material, &|i| mat_name(&m.materials[i])),
            name(m.active_style, &|i| m.styles[i].name.clone()),
        ),
    );
    for items in out.values_mut() {
        items.sort();
    }
    out
}

fn mat_name(m: &Material) -> String {
    let (Material::Solid { name, .. } | Material::Textured { name, .. }) = m;
    name.clone()
}

/// Every item of `kind` that holds `mark` goes; at least one does.
#[track_caller]
fn drop_items(c: &mut Content, kind: &'static str, mark: &str) {
    let items = c.get_mut(kind).unwrap_or_else(|| panic!("no {kind}"));
    let before = items.len();
    items.retain(|x| !x.contains(mark));
    assert!(items.len() < before, "no {kind} holds {mark}");
    if items.is_empty() {
        c.remove(kind);
    }
}

/// `from` reads as `to` in every item; at least one item holds it.
#[track_caller]
fn replace(c: &mut Content, from: &str, to: &str) {
    let mut found = false;
    for items in c.values_mut() {
        for x in items.iter_mut() {
            found |= x.contains(from);
            *x = x.replace(from, to);
        }
        items.sort();
    }
    assert!(found, "nothing holds {from}");
}

struct Built {
    m: Model,
    layer: skpwright::LayerId,
    folder: skpwright::LayerFolderId,
    material: skpwright::MaterialId,
    part: skpwright::DefinitionId,
    instance: skpwright::InstanceId,
    face: skpwright::FaceId,
    edge: skpwright::EdgeId,
    curve: skpwright::CurveId,
    plane: skpwright::SectionPlaneId,
    scene: skpwright::SceneId,
    style: skpwright::StyleId,
    font: skpwright::FontId,
}

/// R8.5: a detached anchor is a point where the anchor was.
#[track_caller]
fn near_point(anchor: Anchor, want: [f64; 3]) {
    let Anchor::Point(p) = anchor else {
        panic!("{anchor:?} is not a point");
    };
    for (a, b) in p.iter().zip(want) {
        assert!((a - b).abs() < 1e-9, "{p:?} != {want:?}");
    }
}

/// One of everything, with references between them.
fn built() -> Built {
    let mut m = Model::new();
    let folder = m.add_layer_folder("F", None).unwrap();
    let layer = m.add_layer("Walls").unwrap();
    m.layer_mut(layer)
        .unwrap()
        .set_folder(Some(folder))
        .unwrap();
    let material = m
        .add_material(
            "Red",
            skpwright::Color {
                r: 200,
                g: 0,
                b: 0,
                a: 255,
            },
        )
        .unwrap();
    // A second material and layer, after the ones the rows remove, so that
    // a shifted reference or the wrong removal shows.
    let blue = m
        .add_material("Blue", skpwright::Color::new(0, 0, 200, 255))
        .unwrap();
    let roof = m.add_layer("Roof").unwrap();
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    let square = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    m.add_face(Entities::Definition(part), &square, &[])
        .unwrap();
    let instance = m
        .add_instance(
            Entities::Root,
            part,
            Transform::translation([20.0, 0.0, 0.0]),
        )
        .unwrap();
    m.instance_mut(instance).unwrap().set_layer(layer).unwrap();
    m.instance_mut(instance)
        .unwrap()
        .set_material(Some(material))
        .unwrap();
    m.instance_mut(instance).unwrap().set_name("one").unwrap();
    let face = m.add_face(Entities::Root, &square, &[]).unwrap();
    m.face_mut(face)
        .unwrap()
        .set_front_material(Some(material))
        .unwrap();
    m.face_mut(face).unwrap().set_layer(layer).unwrap();
    m.face_mut(face)
        .unwrap()
        .set_back_material(Some(blue))
        .unwrap();
    let points = [[10.0, 30.0, 0.0], [0.0, 40.0, 0.0], [-10.0, 30.0, 0.0]];
    let a = m.add_edge(Entities::Root, points[0], points[1]).unwrap();
    let b = m.add_edge(Entities::Root, points[1], points[2]).unwrap();
    let mut arc = CurveArc::default();
    arc.center = [0.0, 30.0, 0.0];
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [10.0, 0.0, 0.0];
    arc.y_axis = [0.0, 10.0, 0.0];
    arc.radius = 10.0;
    arc.start_rad = 0.0;
    arc.end_rad = std::f64::consts::PI;
    let curve = m.add_curve(Entities::Root, &[a, b], Some(arc)).unwrap();
    let plane = m
        .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -5.0])
        .unwrap();
    m.set_active_section_plane(Entities::Root, Some(plane))
        .unwrap();
    let point = m.add_guide_point(Entities::Root, [1.0, 1.0, 1.0]).unwrap();
    m.guide_point_mut(point).unwrap().set_layer(roof).unwrap();
    m.add_polyline(Entities::Root, &[[0.0; 3], [1.0, 1.0, 1.0]])
        .unwrap();
    m.add_guide(
        Entities::Root,
        [0.0; 3],
        [1.0, 0.0, 0.0],
        Default::default(),
    )
    .unwrap();
    let mut font = FontData::default();
    font.family = "Arial".into();
    let font = m.add_font(font).unwrap();
    let anchor = Anchor::EdgeMidpoint {
        entity: EntityId::Edge(a),
        path: vec![],
    };
    let mut text = TextData::default();
    text.font = Some(font);
    m.add_text(Entities::Root, "note", anchor.clone(), text)
        .unwrap();
    let mut dimension = DimensionData::default();
    dimension.font = Some(font);
    m.add_dimension(
        Entities::Root,
        Anchor::Point([0.0; 3]),
        Anchor::Point([10.0, 0.0, 0.0]),
        dimension,
    )
    .unwrap();
    m.add_radial_dimension(Entities::Root, a, RadialDimensionData::default())
        .unwrap();
    let style = m
        .add_style("Plain", RenderingOptions::sketchup_default())
        .unwrap();
    m.set_active_style(Some(style)).unwrap();
    // A model with no style is written with a default one, so one remains.
    m.add_style("Other", RenderingOptions::sketchup_default())
        .unwrap();
    let scene = m.add_scene("S").unwrap();
    let mut s = m.scene_mut(scene).unwrap();
    s.set_style(Some(style)).unwrap();
    s.set_hidden_layers(Some(&[layer])).unwrap();
    s.set_hidden_entities(Some(&[EntityId::Instance(instance), EntityId::Face(face)]))
        .unwrap();
    s.set_active_section_planes(Some(&[plane])).unwrap();
    m.set_selected_scene(Some(scene)).unwrap();
    m.set_active_layer(layer).unwrap();
    m.set_current_material(Some(material)).unwrap();
    for owner in [
        OwnerId::Material(material),
        OwnerId::Material(blue),
        OwnerId::Layer(layer),
        OwnerId::Layer(roof),
        OwnerId::Definition(part),
        OwnerId::Instance(instance),
        OwnerId::Face(face),
        OwnerId::Edge(a),
        OwnerId::Curve(curve),
        OwnerId::Scene(scene),
        OwnerId::Style(style),
    ] {
        m.set_attributes(
            owner,
            vec![Dictionary {
                name: "d".into(),
                ..Default::default()
            }],
        )
        .unwrap();
    }
    coherent(&m);
    Built {
        m,
        layer,
        folder,
        material,
        part,
        instance,
        face,
        edge: a,
        curve,
        plane,
        scene,
        style,
        font,
    }
}

/// One row of D7's removal table: the model stays coherent, and both
/// files lose what the row says and nothing else: the counts change by
/// `change`, and the content is that of the file written before, as `edit`
/// changes it (`want`, then what was read).
#[track_caller]
fn row(
    remove: impl Fn(&mut Model, &Built),
    change: &[(&'static str, isize)],
    edit: impl Fn(&Built, &mut Content, &mut Content),
    what: &str,
) -> Model {
    let b = built();
    let mut m = b.m.clone();
    remove(&mut m, &b);
    coherent(&m);
    for release in [Release::R2017, Release::LATEST] {
        let (old, new) = (write(&b.m, release), write(&m, release));
        let (mut want, mut got) = (content(&old), content(&new));
        edit(&b, &mut want, &mut got);
        for kind in want.keys().chain(got.keys()) {
            assert_eq!(got.get(kind), want.get(kind), "{what} {release:?}: {kind}");
        }
        let before = counts(&old);
        let after = counts(&new);
        for (kind, n) in &before {
            let delta = change.iter().find(|c| c.0 == *kind).map_or(0, |c| c.1);
            assert_eq!(
                after[kind] as isize,
                *n as isize + delta,
                "{what} {release:?}: {kind}"
            );
        }
    }
    m
}

fn instance_pid(b: &Built) -> u32 {
    b.m.instance(b.instance).unwrap().persistent_id()
}

/// The instance goes with its row, its place in the scene and its
/// dictionaries.
fn without_instance(b: &Built, want: &mut Content) {
    let pid = instance_pid(b);
    drop_items(want, "placements", &format!("pid: {pid},"));
    drop_items(want, "rows", &format!("pid: {pid},"));
    replace(want, &format!(" [hides={pid}]"), "");
    drop_items(want, "dictionaries", &format!("<instance {pid}>"));
}

#[test]
fn a_material() {
    let m = row(
        |m, b| m.remove_material(b.material).unwrap(),
        &[("materials", -1)],
        |_, want, _| {
            drop_items(want, "materials", "\"Red\"");
            drop_items(want, "dictionaries", "<material Red>");
            replace(want, "=Red]", "=-]");
        },
        "material",
    );
    let raw = m.as_raw();
    assert!(raw.current_material.is_none());
    assert!(raw
        .geometry
        .iter()
        .all(|r| r.mesh.faces.iter().all(|f| f.front_material.is_none())
            && r.placed.iter().all(|p| p.material == 0)));
}

#[test]
fn a_layer_moves_its_entities_to_the_default() {
    let m = row(
        |m, b| m.remove_layer(b.layer).unwrap(),
        &[("layers", -1)],
        |_, want, _| {
            drop_items(want, "layers", "\"Walls\"");
            drop_items(want, "dictionaries", "<layer Walls>");
            replace(want, " [hidden_layer=Walls]", "");
            if want.contains_key("folders") {
                replace(want, "[\"Walls\"]", "[]");
            }
            replace(want, "=Walls]", "=-]");
        },
        "layer",
    );
    let raw = m.as_raw();
    assert!(raw.active_layer.is_none_or(|i| i == 0));
    assert!(raw.scenes[0].hidden_layers.is_empty());
    assert!(raw.geometry.iter().all(
        |r| r.mesh.faces.iter().all(|f| f.layer == 0) && r.placed.iter().all(|p| p.layer == 0)
    ));
}

#[test]
fn a_layer_folder_leaves_its_layers() {
    let m = row(
        |m, b| m.remove_layer_folder(b.folder).unwrap(),
        &[],
        |_, want, _| {
            want.remove("folders");
        },
        "folder",
    );
    assert!(m.as_raw().features.layer_folders.is_empty());
}

#[test]
fn a_definition_takes_its_run_and_placements() {
    let m = row(
        |m, b| m.remove_definition(b.part).unwrap(),
        &[
            ("definitions", -1),
            ("placements", -1),
            ("faces", -1),
            ("edges", -4),
            ("vertices", -4),
        ],
        |b, want, _| {
            drop_items(want, "definitions", "\"Part\"");
            drop_items(want, "dictionaries", "<definition Part>");
            for kind in ["faces", "edges", "vertices"] {
                drop_items(want, kind, "[in=Part]");
            }
            without_instance(b, want);
        },
        "definition",
    );
    assert!(m.as_raw().instances.is_empty());
    assert_eq!(m.as_raw().scenes[0].hidden_entities.len(), 1);
}

#[test]
fn an_instance_takes_its_row() {
    let m = row(
        |m, b| m.remove_instance(b.instance).unwrap(),
        &[("placements", -1)],
        |b, want, _| without_instance(b, want),
        "instance",
    );
    assert!(m.as_raw().instances.is_empty());
}

#[test]
fn a_face_leaves_its_edges() {
    row(
        |m, b| m.remove_face(b.face).unwrap(),
        &[("faces", -1)],
        |b, want, _| {
            let pid = b.m.face(b.face).unwrap().persistent_id();
            drop_items(want, "faces", &format!("pid: {pid},"));
            drop_items(want, "dictionaries", &format!("<face {pid}>"));
            replace(want, &format!(" [hides={pid}]"), "");
        },
        "face",
    );
}

#[test]
fn an_edge_takes_its_faces_vertices_and_radial_dimension() {
    // The curve keeps its other edge; the text anchored on the edge stays
    // and is detached: its anchor becomes the edge's midpoint (R8.5).
    let m = row(
        |m, b| m.remove_edge(b.edge).unwrap(),
        &[("edges", -1), ("vertices", -1), ("radial dimensions", -1)],
        |b, want, got| {
            let edge = b.m.edge(b.edge).unwrap();
            let pid = edge.persistent_id();
            // Its end at (10, 30, 0) is on no other edge.
            let lone = edge
                .ends()
                .into_iter()
                .find(|&v| b.m.point(v).unwrap() == [10.0, 30.0, 0.0])
                .unwrap();
            let lone = b.m.vertex(lone).unwrap().persistent_id();
            drop_items(want, "edges", &format!("pid: {pid},"));
            drop_items(want, "vertices", &format!("Some({lone}) "));
            drop_items(want, "dictionaries", &format!("<edge {pid}>"));
            drop_items(want, "radial dimensions", "[in=Root]");
            replace(want, "members: 2", "members: 1");
            // The detached anchor is asserted below.
            for c in [want, got] {
                for text in c.get_mut("texts").unwrap() {
                    let from = text.find("anchor: ").unwrap();
                    let to = from + text[from..].find("leader_offset").unwrap();
                    text.replace_range(from..to, "");
                }
            }
        },
        "edge",
    );
    assert_eq!(m.as_raw().texts.len(), 1);
    let text = m.texts(Entities::Root).next().unwrap();
    // The midpoint of the edge from (10, 30, 0) to (0, 40, 0).
    near_point(m.text(text).unwrap().anchor(), [5.0, 35.0, 0.0]);
    // A face of the square goes with any of its sides.
    let b = built();
    let mut m = b.m.clone();
    let side = m.edges(Entities::Root).next().unwrap();
    m.remove_edge(side).unwrap();
    coherent(&m);
    assert!(m.face(b.face).is_none());
}

#[test]
fn a_curve_leaves_its_edges() {
    let m = row(
        |m, b| m.remove_curve(b.curve).unwrap(),
        &[("curves", -1), ("radial dimensions", -1)],
        |b, want, _| {
            let pid = b.m.curve(b.curve).unwrap().persistent_id();
            drop_items(want, "curves", &format!("pid: {pid},"));
            drop_items(want, "dictionaries", &format!("<curve {pid}>"));
            drop_items(want, "radial dimensions", "[in=Root]");
            replace(want, &format!("[curve={pid}]"), "[curve=-]");
        },
        "curve",
    );
    assert!(m
        .as_raw()
        .geometry
        .iter()
        .all(|r| r.mesh.edges.iter().all(|e| e.curve.is_none())));
}

#[test]
fn a_section_plane() {
    let m = row(
        |m, b| m.remove_section_plane(b.plane).unwrap(),
        &[("sections", -1)],
        |b, want, _| {
            let pid = b.m.section_plane(b.plane).unwrap().persistent_id();
            drop_items(want, "sections", &format!("pid: {pid},"));
            drop_items(want, "active sections", &pid.to_string());
            replace(want, &format!(" [plane={pid}]"), "");
        },
        "section plane",
    );
    assert!(m
        .as_raw()
        .geometry
        .iter()
        .all(|r| r.active_section.is_none()));
    assert!(m.as_raw().scenes[0].active_section_planes.is_empty());
}

#[test]
fn a_scene_and_a_style() {
    let m = row(
        |m, b| m.remove_scene(b.scene).unwrap(),
        &[("scenes", -1)],
        |_, want, _| {
            drop_items(want, "scenes", "name: \"S\"");
            drop_items(want, "dictionaries", "<scene S>");
            replace(want, "[selected=S]", "[selected=-]");
        },
        "scene",
    );
    assert!(m.as_raw().selected_scene.is_none());
    let m = row(
        |m, b| m.remove_style(b.style).unwrap(),
        &[("styles", -1)],
        |_, want, _| {
            drop_items(want, "styles", "name: \"Plain\"");
            drop_items(want, "dictionaries", "<style Plain>");
            // The scene saves a style, so a write names the active one.
            replace(want, "style: Some(\"Plain\")", "style: Some(\"Other\")");
            replace(want, "[active_style=Plain]", "[active_style=Other]");
        },
        "style",
    );
    let s = &m.as_raw().scenes[0];
    assert!(s.style.is_none() && s.rendering.is_some());
}

/// Removing the only style leaves none; a write then holds the writer's
/// default one.
#[test]
fn removing_the_only_style_leaves_none() {
    let mut m = Model::new();
    let style = m
        .add_style("Only", RenderingOptions::sketchup_default())
        .unwrap();
    m.set_active_style(Some(style)).unwrap();
    m.remove_style(style).unwrap();
    coherent(&m);
    assert_eq!(m.styles().count(), 0);
    assert_eq!(m.active_style(), None);
    for release in [Release::R2017, Release::LATEST] {
        assert_eq!(write(&m, release).styles.len(), 1, "{release:?}");
    }
}

#[test]
fn a_font() {
    let m = row(
        |m, b| m.remove_font(b.font).unwrap(),
        &[],
        |_, want, _| {
            // A write gives an annotation with no font the default one,
            // Tahoma.
            drop_items(want, "fonts", "\"Arial\"");
            let default = format!("{:?}", skpwright::unstable::raw::Font::default());
            want.insert("fonts", vec![default]);
            replace(want, "[font=Arial]", "[font=Tahoma]");
        },
        "font",
    );
    assert!(m.as_raw().texts.iter().all(|t| t.font.is_none()));
    assert!(m.as_raw().dimensions.iter().all(|t| t.font.is_none()));
}

#[test]
fn an_instance_takes_the_annotations_anchored_only_to_it() {
    let b = built();
    let mut m = b.m.clone();
    let inside = m
        .add_guide_point(Entities::Definition(b.part), [1.0, 0.0, 0.0])
        .unwrap();
    let anchor = Anchor::Vertex {
        entity: EntityId::GuidePoint(inside),
        path: vec![b.instance],
    };
    let text = m
        .add_text(Entities::Root, "gone", anchor.clone(), TextData::default())
        .unwrap();
    let kept = m
        .add_dimension(
            Entities::Root,
            anchor,
            Anchor::Point([5.0, 5.0, 0.0]),
            DimensionData::default(),
        )
        .unwrap();
    m.remove_instance(b.instance).unwrap();
    coherent(&m);
    assert!(m.text(text).is_none());
    // The guide point at (1, 0, 0) of a part placed at (20, 0, 0).
    near_point(m.dimension(kept).unwrap().start(), [21.0, 0.0, 0.0]);
}

#[test]
fn a_removed_entity_is_refused() {
    let b = built();
    let mut m = b.m.clone();
    m.remove_face(b.face).unwrap();
    assert_eq!(
        m.remove_face(b.face).unwrap_err().kind(),
        ErrorKind::NoSuchEntity
    );
    assert!(m.face(b.face).is_none());
    // Handles to the others survive the renumbering.
    assert!(m.edge(b.edge).is_some());
    assert!(m.instance(b.instance).is_some());
}

#[test]
fn clear_keeps_the_definition_and_its_placements() {
    let b = built();
    let mut m = b.m.clone();
    m.clear(Entities::Definition(b.part)).unwrap();
    coherent(&m);
    assert!(m.definition(b.part).is_some());
    assert!(m.instance(b.instance).is_some());
    assert_eq!(m.faces(Entities::Definition(b.part)).count(), 0);
    assert_eq!(m.attributes(OwnerId::Definition(b.part)).len(), 1);
    m.clear(Entities::Root).unwrap();
    coherent(&m);
    let raw = m.as_raw();
    assert!(raw.instances.is_empty() && raw.texts.is_empty() && raw.guides.is_empty());
    assert!(raw.radial_dimensions.is_empty() && raw.dimensions.is_empty());
    let root = raw.geometry.iter().find(|r| r.def_index.is_none());
    assert!(root.is_none_or(|r| r.active_section.is_none() && r.relationships.is_empty()));
    write(&m, Release::R2017);
    write(&m, Release::LATEST);
}

#[test]
fn move_instance_keeps_the_handle() {
    let b = built();
    let mut m = b.m.clone();
    let other = m.add_definition("O", DefinitionKind::Component).unwrap();
    m.move_instance(b.instance, Entities::Definition(other))
        .unwrap();
    coherent(&m);
    assert_eq!(
        m.entities_of(EntityId::Instance(b.instance)),
        Some(Entities::Definition(other))
    );
    assert_eq!(m.instance(b.instance).unwrap().name(), "one");
    let refused = m.move_instance(b.instance, Entities::Definition(b.part));
    // A definition placed directly in itself is accepted.
    assert!(refused.is_ok());
    coherent(&m);
}

/// What found the image in its old container: a text on it stays as a point
/// where the image was, a text on something else stays on it, and a
/// relationship of the image goes. An id in use where the image goes is
/// not shared.
#[test]
fn a_moved_image_leaves_what_found_it_where_it_was() {
    let house = Model::parse(&common::corpus_bytes("2017/house-plus.skp")).unwrap();
    let held = house.images(Entities::Root).next().unwrap();
    let bytes = house.image(held).unwrap().image().to_vec();
    let mut m = Model::new();
    let at = Transform::translation([5.0, 6.0, 7.0]);
    let (_, image) = m.add_image(Entities::Root, bytes, [2.0, 1.0], at).unwrap();
    let (group, instance) = m
        .add_group(Entities::Root, "g", Transform::IDENTITY)
        .unwrap();
    let mut text = |entity: EntityId| {
        let anchor = Anchor::Vertex {
            entity,
            path: Vec::new(),
        };
        m.add_text(Entities::Root, "t", anchor, TextData::default())
            .unwrap()
    };
    let (on_image, on_group) = (text(image.into()), text(instance.into()));
    let pid = m.image(image).unwrap().persistent_id();
    let other = m.instance(instance).unwrap().persistent_id();

    let mut raw = m.into_raw();
    let root = raw.geometry.iter().position(|r| r.def_index.is_none());
    let root = root.unwrap();
    raw.geometry[root].relationships = vec![[pid, other], [other, other]];
    let mut m = Model::from_raw(raw);
    let to = Entities::Definition(group);
    m.move_image(image, to).unwrap();
    coherent(&m);
    assert_eq!(m.image(image).unwrap().persistent_id(), pid);
    assert_eq!(
        m.text(on_image).unwrap().anchor(),
        Anchor::Point([5.0, 6.0, 7.0])
    );
    assert!(matches!(
        m.text(on_group).unwrap().anchor(),
        Anchor::Vertex { entity, .. } if entity == instance.into()
    ));
    assert_eq!(m.as_raw().geometry[root].relationships, [[other, other]]);

    // Back to where a guide point has its id by now.
    let mut raw = m.into_raw();
    raw.geometry[root].guide_points = vec![GuidePoint {
        pid,
        ..Default::default()
    }];
    let mut m = Model::from_raw(raw);
    let image = m.images(to).next().unwrap();
    m.move_image(image, Entities::Root).unwrap();
    coherent(&m);
    let new = m.image(image).unwrap().persistent_id();
    assert!(new != pid && new != 0);
}

#[test]
fn unused_materials_layers_and_groups() {
    let b = built();
    let mut m = b.m.clone();
    let unused = m
        .add_material(
            "Unused",
            skpwright::Color {
                r: 1,
                g: 1,
                b: 1,
                a: 255,
            },
        )
        .unwrap();
    let empty = m.add_layer("Empty").unwrap();
    let (outer, _) = m
        .add_group(Entities::Root, "g", Transform::IDENTITY)
        .unwrap();
    let (inner, _) = m
        .add_group(Entities::Definition(outer), "h", Transform::IDENTITY)
        .unwrap();
    let placed = m.definition(outer).unwrap().instances();
    m.remove_instance(placed[0]).unwrap();
    assert_eq!(m.remove_unused_materials(), [unused]);
    coherent(&m);
    assert_eq!(m.remove_unused_layers(), [empty]);
    coherent(&m);
    let mut gone = m.remove_unplaced_groups();
    gone.sort();
    assert_eq!(gone, [outer, inner]);
    coherent(&m);
}

/// A reference from an unreachable holder counts as a use.
#[test]
fn a_dangling_row_still_uses_its_material() {
    let mut raw = built().m.into_raw();
    raw.materials.push(Material::Solid {
        name: "Row only".into(),
        rgba: [0, 0, 0, 255],
        opacity: 1.0,
        colorize_type: 0,
    });
    raw.material_links.push((900, raw.materials.len() - 1));
    let mut row = raw.instances[0].clone();
    row.pid = 4_000_000;
    row.material = Some(900);
    raw.instances.push(row);
    let mut m = Model::from_raw(raw);
    assert!(m.remove_unused_materials().is_empty());
}

#[test]
fn persistent_ids_are_made_unique_keeping_the_first_holder() {
    let mut raw = built().m.into_raw();
    let root = raw
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .unwrap();
    let pid = raw.geometry[root].mesh.faces[0].pid;
    raw.geometry[root].mesh.edges[3].pid = pid;
    // D7: the id stays with the holder the writers resolve it to, which is
    // the one a written scene that names it hides.
    raw.scenes[0].hidden_entities = vec![pid];
    let mut resolved = Vec::new();
    for release in [Release::R2017, Release::LATEST] {
        let file = write(&Model::from_raw(raw.clone()), release);
        let hidden = &file.scenes[0].hidden_entities;
        let faces = file.geometry.iter().flat_map(|r| &r.mesh.faces);
        let edges = file.geometry.iter().flat_map(|r| &r.mesh.edges);
        let face = faces.map(|x| x.pid).any(|x| hidden.contains(&x));
        let edge = edges.map(|x| x.pid).any(|x| hidden.contains(&x));
        assert_eq!(hidden.len(), 1, "{release:?}");
        assert!(face != edge, "{release:?}: {face} {edge}");
        resolved.push(face);
    }
    assert_eq!(resolved[0], resolved[1], "the writers agree");
    let mut m = Model::from_raw(raw);
    assert_eq!(m.make_persistent_ids_unique(), 1);
    coherent(&m);
    assert_eq!(m.make_persistent_ids_unique(), 0);
    let mesh = &m.as_raw().geometry[root].mesh;
    let (kept, renewed) = if resolved[0] {
        (mesh.faces[0].pid, mesh.edges[3].pid)
    } else {
        (mesh.edges[3].pid, mesh.faces[0].pid)
    };
    assert_eq!(kept, pid);
    assert_ne!(renewed, pid);
}

/// An id that a face of the model's own and a section plane of a definition
/// share names the face, in a scene's list of active section planes as in
/// its hidden entities: both writers resolve it so. The view then lists no
/// plane for it, and making the plane active gives the plane an id of its
/// own.
#[test]
fn an_id_shared_across_kinds_names_the_models_own_entity_for_the_section_planes() {
    let mut m = Model::new();
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    m.add_section_plane(Entities::Definition(part), [0.0, 0.0, 1.0, -2.0])
        .unwrap();
    m.add_instance(Entities::Root, part, Transform::IDENTITY)
        .unwrap();
    let square = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    m.add_face(Entities::Root, &square, &[]).unwrap();
    m.add_scene("S").unwrap();
    let mut raw = m.into_raw();
    let root = raw
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .unwrap();
    let inner = raw
        .geometry
        .iter()
        .position(|r| r.def_index.is_some() && !r.sections.is_empty())
        .unwrap();
    let pid = raw.geometry[root].mesh.faces[0].pid;
    raw.geometry[inner].sections[0].pid = pid;
    raw.scenes[0].active_section_planes = vec![pid];
    raw.scenes[0].saved.0 |= skpwright::SceneProperties::ACTIVE_SECTION_PLANES;
    let mut m = Model::from_raw(raw);
    let scene = m.scenes().next().unwrap();
    assert_eq!(m.scene(scene).unwrap().active_section_planes(), []);
    for release in [Release::R2017, Release::LATEST] {
        let back = Model::from_raw(write(&m, release));
        let s = back.scenes().next().unwrap();
        let listed = back.scene(s).unwrap().active_section_planes();
        assert_eq!(listed, [], "{release:?}: the writer names the face");
    }
    let plane = m.section_planes(Entities::Definition(part)).next().unwrap();
    m.scene_mut(scene)
        .unwrap()
        .set_active_section_planes(Some(&[plane]))
        .unwrap();
    assert_eq!(m.scene(scene).unwrap().active_section_planes(), [plane]);
    for release in [Release::R2017, Release::LATEST] {
        let back = Model::from_raw(write(&m, release));
        let s = back.scenes().next().unwrap();
        let listed = back.scene(s).unwrap().active_section_planes();
        assert_eq!(listed.len(), 1, "{release:?}");
    }
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

fn pick<T: Copy>(rng: &mut Rng, items: &[T]) -> Option<T> {
    (!items.is_empty()).then(|| items[rng.below(items.len())])
}

#[test]
fn five_hundred_calls_on_three_corpus_models() {
    for (seed, name) in [
        (1, "2017/house.skp"),
        (2, "2017/feature-pack.skp"),
        (3, "third-party/theater-2017.skp"),
    ] {
        let mut m = Model::parse(&common::corpus_bytes(name)).unwrap();
        let mut rng = Rng(0x9E37_79B9 + seed);
        for step in 0..500 {
            let definitions: Vec<_> = m.definitions().collect();
            let containers: Vec<_> = std::iter::once(Entities::Root)
                .chain(definitions.iter().map(|&d| Entities::Definition(d)))
                .collect();
            let within = pick(&mut rng, &containers).unwrap();
            let layers: Vec<_> = m.layers().collect();
            let materials: Vec<_> = m.materials().collect();
            let scenes: Vec<_> = m.scenes().collect();
            let styles: Vec<_> = m.styles().collect();
            let faces: Vec<_> = m.faces(within).collect();
            let edges: Vec<_> = m.edges(within).collect();
            let curves: Vec<_> = m.curves(within).collect();
            let instances: Vec<_> = m.instances(within).collect();
            let x = step as f64;
            // A call that names something D7 refuses is a fine outcome;
            // the model must stay coherent either way.
            let _ = match rng.below(16) {
                0 => m.add_layer("seeded").map(drop),
                1 => pick(&mut rng, &layers).map_or(Ok(()), |id| m.remove_layer(id)),
                2 => m
                    .add_material(
                        "seeded",
                        skpwright::Color {
                            r: 9,
                            g: 9,
                            b: 9,
                            a: 255,
                        },
                    )
                    .map(drop),
                3 => pick(&mut rng, &materials).map_or(Ok(()), |id| m.remove_material(id)),
                4 => m
                    .add_face(
                        within,
                        &[[x, 0.0, 900.0], [x + 1.0, 0.0, 900.0], [x, 1.0, 900.0]],
                        &[],
                    )
                    .map(drop),
                5 => pick(&mut rng, &faces).map_or(Ok(()), |id| m.remove_face(id)),
                6 => pick(&mut rng, &edges).map_or(Ok(()), |id| m.remove_edge(id)),
                7 => pick(&mut rng, &instances).map_or(Ok(()), |id| m.remove_instance(id)),
                8 => pick(&mut rng, &definitions).map_or(Ok(()), |d| {
                    m.add_instance(within, d, Transform::translation([x, 0.0, 0.0]))
                        .map(drop)
                }),
                9 if step % 5 == 0 => {
                    pick(&mut rng, &definitions).map_or(Ok(()), |id| m.remove_definition(id))
                }
                10 => m.add_scene("seeded").map(drop),
                11 => pick(&mut rng, &scenes).map_or(Ok(()), |id| m.remove_scene(id)),
                12 => pick(&mut rng, &curves).map_or(Ok(()), |id| m.remove_curve(id)),
                13 => pick(&mut rng, &styles).map_or(Ok(()), |id| m.remove_style(id)),
                14 => m.add_guide_point(within, [x, x, x]).map(drop),
                _ => m.add_group(within, "seeded", Transform::IDENTITY).map(drop),
            };
            assert_eq!(m.as_raw().check_coherent(), Ok(()), "{name} step {step}");
        }
        for release in [Release::R2017, Release::LATEST] {
            let read = write(&m, release);
            assert_eq!(read.check_coherent(), Ok(()), "{name} {release:?}");
        }
    }
}

/// 20,000 triangles that share no edge.
fn many_faces() -> Model {
    let mut m = Model::new();
    for i in 0..20_000 {
        let x = 2.0 * i as f64;
        m.add_face(
            Entities::Root,
            &[[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]],
            &[],
        )
        .unwrap();
    }
    m
}

#[test]
fn retain_faces_is_cheaper_than_removing_one_at_a_time() {
    let m = many_faces();
    let faces: Vec<_> = m.faces(Entities::Root).collect();
    let gone: std::collections::HashSet<_> = faces.iter().step_by(2).copied().collect();

    let mut at_once = m.clone();
    let start = Instant::now();
    at_once
        .retain_faces(Entities::Root, |f| !gone.contains(&f))
        .unwrap();
    let fast = start.elapsed();
    assert_eq!(at_once.faces(Entities::Root).count(), 10_000);
    coherent(&at_once);

    let mut one = m.clone();
    let start = Instant::now();
    for &f in &gone {
        one.remove_face(f).unwrap();
    }
    let slow = start.elapsed();
    assert!(fast * 10 < slow, "{fast:?} against {slow:?}");

    let edges: Vec<_> = at_once.edges(Entities::Root).collect();
    let first = edges[0];
    at_once
        .retain_edges(Entities::Root, |e| e != first)
        .unwrap();
    coherent(&at_once);
}

/// A1 and A2: after a move the row is at the placement's position in run
/// order.
#[test]
fn a_moved_placements_row_is_at_its_position() {
    let b = built();
    let mut m = b.m.clone();
    let other = m.add_definition("O", DefinitionKind::Component).unwrap();
    for target in [Entities::Definition(other), Entities::Root] {
        m.move_instance(b.instance, target).unwrap();
        coherent(&m);
        let raw = m.as_raw();
        let placed: Vec<_> = raw.geometry.iter().flat_map(|r| &r.placed).collect();
        assert_eq!(raw.instances.len(), placed.len());
        for (row, placed) in raw.instances.iter().zip(&placed) {
            assert_eq!(row.pid, placed.pid);
        }
        let at = raw
            .instances
            .iter()
            .position(|r| r.name.as_deref() == Some("one"))
            .unwrap();
        assert_eq!(
            placed[at].pid,
            m.instance(b.instance).unwrap().persistent_id()
        );
    }
}

#[test]
fn a_move_keeps_an_instance_hatch() {
    let mut m = Model::parse(&common::corpus_bytes("2027/g-group-hatch.skp")).unwrap();
    let hatched = std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .flat_map(|w| m.instances(w))
        .find(|&i| m.instance(i).unwrap().hatch().is_some())
        .unwrap();
    let hatch = m.instance(hatched).unwrap().hatch();
    let other = m.add_definition("O", DefinitionKind::Component).unwrap();
    for target in [Entities::Definition(other), Entities::Root] {
        m.move_instance(hatched, target).unwrap();
        coherent(&m);
        assert_eq!(m.instance(hatched).unwrap().hatch(), hatch);
    }
}

/// A2: the handle belongs to the model, not to the definition it was made
/// in.
#[test]
fn a_placement_moved_out_of_a_definition_outlives_it() {
    let mut m = Model::new();
    let square = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    m.add_face(Entities::Definition(part), &square, &[])
        .unwrap();
    let a = m.add_definition("A", DefinitionKind::Component).unwrap();
    let i = m
        .add_instance(Entities::Definition(a), part, Transform::IDENTITY)
        .unwrap();
    m.instance_mut(i).unwrap().set_name("moved").unwrap();
    m.move_instance(i, Entities::Root).unwrap();
    coherent(&m);
    m.remove_definition(a).unwrap();
    coherent(&m);
    assert_eq!(m.instance(i).unwrap().name(), "moved");
    assert_eq!(m.entities_of(EntityId::Instance(i)), Some(Entities::Root));
    assert_eq!(
        m.walk(u64::MAX).map(|v| v.instance()).collect::<Vec<_>>(),
        [i]
    );
    let face = m.faces(Entities::Definition(part)).next().unwrap();
    assert_eq!(m.effective_material(face, &[i]).unwrap(), None);
}

/// A3: a definition tied to its run by `definition_links` alone takes
/// that run with it.
#[test]
fn a_definition_found_through_the_links_takes_its_run() {
    let place = |defref: u32, pid: u32| PlacedInstance {
        pid,
        defref,
        transform: Transform::translation([1.0, 0.0, 0.0]).0,
        ..Default::default()
    };
    // D1 places D2, the model places D1; neither has a map index. The
    // model's run is first, so its row joins by position.
    let root = place(1, 1);
    let mut raw = RawModel::default();
    raw.geometry.push(GeometryRun {
        placed: vec![root.clone()],
        ..Default::default()
    });
    for (at, list) in [vec![place(2, 101)], vec![]].into_iter().enumerate() {
        let key = at as u32 + 1;
        raw.definitions.push(Definition {
            name: format!("D{key}"),
            map_index: None,
            ..Default::default()
        });
        raw.definition_links.push((key, at));
        raw.geometry.push(GeometryRun {
            def_index: Some(key as usize),
            placed: list,
            ..Default::default()
        });
    }
    raw.instances.push(Instance {
        pid: root.pid,
        definition: Some("D1".into()),
        defref: root.defref,
        offset: 0,
        translation_m: [root.transform[9] / 39.37007874015748, 0.0, 0.0],
        transform: root.transform,
        material: Some(root.material),
        name: None,
        is_group: Some(root.is_group),
        hidden: Some(root.hidden),
        layer: Some(root.layer),
        slot: None,
        guid: root.guid.clone(),
        casts_shadows: Some(root.casts_shadows),
        receives_shadows: Some(root.receives_shadows),
        locked: Some(root.locked),
    });
    let mut m = Model::from_raw(raw);
    let before = m.as_raw().check_coherent();
    let d1 = m.definitions().next().unwrap();
    m.remove_definition(d1).unwrap();
    assert_eq!(m.as_raw().check_coherent(), before);
    let raw = m.as_raw();
    assert_eq!(raw.definitions.len(), 1);
    assert!(raw.geometry.iter().all(|r| r.def_index != Some(1)));
    assert!(raw.geometry.iter().any(|r| r.def_index == Some(2)));
    assert!(raw.geometry.iter().all(|r| r.placed.is_empty()));
    assert!(raw.instances.is_empty());
}

/// H1: the point a face anchor stores is not a position, so a detach puts
/// the text on the face itself.
#[test]
fn a_text_on_a_removed_face_stays_at_the_face() {
    let mut m = Model::new();
    let square = [
        [0.0, 0.0, 10.0],
        [1.0, 0.0, 10.0],
        [1.0, 1.0, 10.0],
        [0.0, 1.0, 10.0],
    ];
    let face = m.add_face(Entities::Root, &square, &[]).unwrap();
    let anchor = Anchor::OnFace {
        entity: EntityId::Face(face),
        path: vec![],
        point: [7.0, -3.0, 0.0],
    };
    let text = m
        .add_text(Entities::Root, "on", anchor, TextData::default())
        .unwrap();
    m.remove_face(face).unwrap();
    coherent(&m);
    near_point(m.text(text).unwrap().anchor(), [0.5, 0.5, 10.0]);
}

/// H1: where two edges met is taken from the edges.
#[test]
fn a_dimension_end_where_edges_meet_stays_at_the_crossing() {
    let mut m = Model::new();
    let first = m
        .add_edge(Entities::Root, [0.0; 3], [10.0, 10.0, 0.0])
        .unwrap();
    let second = m
        .add_edge(Entities::Root, [0.0, 8.0, 0.0], [8.0, 0.0, 0.0])
        .unwrap();
    let meet = Anchor::EdgesMeet {
        first: EntityId::Edge(first),
        first_path: vec![],
        second: EntityId::Edge(second),
        second_path: vec![],
        point: [100.0, 100.0, 100.0],
    };
    let id = m
        .add_dimension(
            Entities::Root,
            meet,
            Anchor::Point([20.0, 0.0, 0.0]),
            DimensionData::default(),
        )
        .unwrap();
    m.remove_edge(second).unwrap();
    coherent(&m);
    near_point(m.dimension(id).unwrap().start(), [4.0, 4.0, 0.0]);
}

/// H1: edges and faces below a placement are taken through it, and edges
/// that cross nowhere leave the middle of the shortest segment between
/// their lines or, if they are parallel, of the first edge.
#[test]
fn a_lost_anchor_below_a_placement_is_put_where_its_geometry_is() {
    let mut m = Model::new();
    let part = m.add_definition("P", DefinitionKind::Component).unwrap();
    let within = Entities::Definition(part);
    let quarter = Transform::from_matrix([
        [0.0, -1.0, 0.0, 100.0],
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    let i = m.add_instance(Entities::Root, part, quarter).unwrap();
    // Turned and moved: from (100, 0, 6) along y.
    let below = m
        .add_edge(within, [0.0, 0.0, 6.0], [4.0, 0.0, 6.0])
        .unwrap();
    let across = m
        .add_edge(Entities::Root, [90.0, 3.0, 0.0], [96.0, 3.0, 0.0])
        .unwrap();
    let along = m
        .add_edge(Entities::Root, [50.0, 0.0, 0.0], [50.0, 8.0, 0.0])
        .unwrap();
    let square = [[0.0; 3], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0]];
    let face = m.add_face(within, &square, &[]).unwrap();
    let meet = |first: EdgeId| Anchor::EdgesMeet {
        first: EntityId::Edge(first),
        first_path: vec![],
        second: EntityId::Edge(below),
        second_path: vec![i],
        point: [7.0; 3],
    };
    let on = Anchor::OnFace {
        entity: EntityId::Face(face),
        path: vec![i],
        point: [7.0; 3],
    };
    let mut add = |anchor| {
        m.add_text(Entities::Root, "t", anchor, TextData::default())
            .unwrap()
    };
    let (skew, parallel, on) = (add(meet(across)), add(meet(along)), add(on));
    m.remove_edge(below).unwrap();
    m.remove_face(face).unwrap();
    coherent(&m);
    near_point(m.text(skew).unwrap().anchor(), [100.0, 3.0, 3.0]);
    near_point(m.text(parallel).unwrap().anchor(), [50.0, 4.0, 0.0]);
    near_point(m.text(on).unwrap().anchor(), [99.0, 1.0, 0.0]);
}
