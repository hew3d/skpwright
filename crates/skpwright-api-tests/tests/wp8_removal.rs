//! Removal of every kind, `retain_faces`, `retain_edges`, `clear`,
//! `move_instance`, `remove_unused_*`, `make_persistent_ids_unique` and
//! the life of a handle.

#![allow(clippy::field_reassign_with_default)]

use std::collections::HashSet;
use std::path::PathBuf;

use skpwright::{
    Anchor, Color, CurveArc, DefinitionId, DefinitionKind, Dictionary, DimensionData, Entities,
    EntityId, Environment, ErrorKind, FaceId, FontData, GuideData, HatchPattern, InstanceId,
    MaterialId, Model, OwnerId, PbrMaterial, ProcedureData, ProcedureResult, RadialDimensionData,
    Release, RenderingOptions, SceneProperties, SnapData, TextData, TextDefaults, Transform, Value,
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

const BOTH: [Release; 2] = [Release::R2017, Release::LATEST];

fn read(rel: &str) -> Model {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    Model::read(path).unwrap_or_else(|e| panic!("{rel}: {e}"))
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

fn containers(m: &Model) -> Vec<Entities> {
    std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .collect()
}

fn counts(m: &Model, c: Entities) -> (usize, usize, usize) {
    (
        m.vertices(c).count(),
        m.edges(c).count(),
        m.faces(c).count(),
    )
}

fn t(x: f64) -> Transform {
    Transform::translation([x, 0.0, 0.0])
}

fn square(x: f64, y: f64) -> [[f64; 3]; 4] {
    [
        [x, y, 0.0],
        [x + 1.0, y, 0.0],
        [x + 1.0, y + 1.0, 0.0],
        [x, y + 1.0, 0.0],
    ]
}

fn dictionaries() -> Vec<Dictionary> {
    let mut d = Dictionary::new("mine");
    d.entries.push(("k".into(), Value::Int(1)));
    vec![d]
}

fn color() -> Color {
    Color::new(200, 30, 30, 255)
}

fn gone<T>(r: Result<T, skpwright::Error>) {
    match r {
        Ok(_) => panic!("accepted a removed entity"),
        Err(e) => assert_eq!(e.kind(), ErrorKind::NoSuchEntity, "{e}"),
    }
}

// materials, layers, folders

#[test]
fn a_removed_material_leaves_no_reference() {
    let mut m = Model::new();
    let red = m.add_material("Red", color()).unwrap();
    let kept = m.add_material("Kept", color()).unwrap();
    m.material_mut(red)
        .unwrap()
        .set_pbr(Some(PbrMaterial::default()))
        .unwrap();
    let f = m.add_face(Entities::Root, &square(0.0, 0.0), &[]).unwrap();
    m.face_mut(f)
        .unwrap()
        .set_front_material(Some(red))
        .unwrap();
    m.face_mut(f)
        .unwrap()
        .set_back_material(Some(kept))
        .unwrap();
    let e = m.edges(Entities::Root).next().unwrap();
    m.edge_mut(e).unwrap().set_material(Some(red)).unwrap();
    let part = m.add_definition("P", DefinitionKind::Component).unwrap();
    let i = m.add_instance(Entities::Root, part, t(0.0)).unwrap();
    m.instance_mut(i).unwrap().set_material(Some(red)).unwrap();
    let mut data = GuideData::default();
    data.material = Some(red);
    let g = m
        .add_guide(Entities::Root, [0.0; 3], [1.0, 0.0, 0.0], data)
        .unwrap();
    let plane = m
        .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, 0.0])
        .unwrap();
    m.section_plane_mut(plane)
        .unwrap()
        .set_material(Some(red))
        .unwrap();
    m.set_current_material(Some(red)).unwrap();
    m.set_attributes(OwnerId::Material(red), dictionaries())
        .unwrap();

    m.remove_material(red).unwrap();
    assert!(m.material(red).is_none() && m.material_mut(red).is_none());
    assert_eq!(m.materials().collect::<Vec<_>>(), [kept]);
    assert_eq!(m.face(f).unwrap().front_material(), None);
    assert_eq!(m.face(f).unwrap().back_material(), Some(kept));
    assert_eq!(m.edge(e).unwrap().material(), None);
    assert_eq!(m.instance(i).unwrap().material(), None);
    assert_eq!(m.guide(g).unwrap().material(), None);
    assert_eq!(m.section_plane(plane).unwrap().material(), None);
    assert_eq!(m.current_material(), None);
    assert!(m.attributes(OwnerId::Material(red)).is_empty());
    gone(m.remove_material(red));
    gone(m.face_mut(f).unwrap().set_front_material(Some(red)));
    gone(m.set_current_material(Some(red)));
    for release in BOTH {
        let back = reread(&m, release);
        assert_eq!(back.materials().count(), 1, "{release}");
        let f = back.faces(Entities::Root).next().unwrap();
        assert_eq!(back.face(f).unwrap().front_material(), None);
        let kept = back.face(f).unwrap().back_material().unwrap();
        assert_eq!(back.material(kept).unwrap().name(), "Kept");
    }
    // the handle is not given out again
    let next = m.add_material("Next", color()).unwrap();
    assert_ne!(next, red);
}

#[test]
fn everything_on_a_removed_layer_moves_to_the_default_layer() {
    let mut m = Model::new();
    let l = m.add_layer("L").unwrap();
    let f = m.add_face(Entities::Root, &square(0.0, 0.0), &[]).unwrap();
    m.face_mut(f).unwrap().set_layer(l).unwrap();
    let e = m.edges(Entities::Root).next().unwrap();
    m.edge_mut(e).unwrap().set_layer(l).unwrap();
    let part = m.add_definition("P", DefinitionKind::Component).unwrap();
    let i = m.add_instance(Entities::Root, part, t(0.0)).unwrap();
    m.instance_mut(i).unwrap().set_layer(l).unwrap();
    let p = m.add_guide_point(Entities::Root, [0.0; 3]).unwrap();
    m.guide_point_mut(p).unwrap().set_layer(l).unwrap();
    m.set_active_layer(l).unwrap();
    let s = m.add_scene("s").unwrap();
    m.scene_mut(s)
        .unwrap()
        .set_hidden_layers(Some(&[l]))
        .unwrap();
    m.set_attributes(OwnerId::Layer(l), dictionaries()).unwrap();

    let default = m.default_layer();
    let err = m.remove_layer(default).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    m.remove_layer(l).unwrap();
    assert_eq!(m.layers().collect::<Vec<_>>(), [default]);
    assert_eq!(m.face(f).unwrap().layer(), default);
    assert_eq!(m.edge(e).unwrap().layer(), default);
    assert_eq!(m.instance(i).unwrap().layer(), default);
    assert_eq!(m.guide_point(p).unwrap().layer(), default);
    assert_eq!(m.active_layer(), default);
    assert!(m.scene(s).unwrap().hidden_layers().is_empty());
    assert!(m
        .scene(s)
        .unwrap()
        .saved()
        .has(SceneProperties::VISIBLE_LAYERS));
    assert!(m.attributes(OwnerId::Layer(l)).is_empty());
    gone(m.remove_layer(l));
    gone(m.face_mut(f).unwrap().set_layer(l));
    gone(m.set_active_layer(l));
    for release in BOTH {
        let back = reread(&m, release);
        assert_eq!(back.layers().count(), 1, "{release}");
    }
}

#[test]
fn a_removed_folder_hands_its_content_to_its_parent() {
    let mut m = Model::new();
    let top = m.add_layer_folder("top", None).unwrap();
    let mid = m.add_layer_folder("mid", Some(top)).unwrap();
    let low = m.add_layer_folder("low", Some(mid)).unwrap();
    let l = m.add_layer("L").unwrap();
    m.layer_mut(l).unwrap().set_folder(Some(mid)).unwrap();
    m.set_attributes(OwnerId::LayerFolder(mid), dictionaries())
        .unwrap();
    m.set_attributes(OwnerId::LayerFolder(low), dictionaries())
        .unwrap();

    m.remove_layer_folder(mid).unwrap();
    assert!(m.layer_folder(mid).is_none());
    assert_eq!(m.layer(l).unwrap().folder(), Some(top));
    assert_eq!(m.layer_folder(low).unwrap().parent(), Some(top));
    assert_eq!(m.layer_folder(top).unwrap().folders(), [low]);
    assert!(m.attributes(OwnerId::LayerFolder(mid)).is_empty());
    // the pre-order position moved; the dictionaries moved with it
    assert_eq!(m.attributes(OwnerId::LayerFolder(low)).len(), 1);
    gone(m.remove_layer_folder(mid));
    gone(m.add_layer_folder("x", Some(mid)));
    m.remove_layer_folder(top).unwrap();
    assert_eq!(m.layer(l).unwrap().folder(), None);
    assert_eq!(m.layer_folder(low).unwrap().parent(), None);
    let back = reread(&m, Release::LATEST);
    assert_eq!(back.layer_folders().count(), 1);
}

// definitions and placements

#[test]
fn a_removed_definition_takes_its_content_and_every_placement() {
    let mut m = Model::new();
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    let outer = m
        .add_definition("Outer", DefinitionKind::Component)
        .unwrap();
    let inside = Entities::Definition(part);
    m.add_face(inside, &square(0.0, 0.0), &[]).unwrap();
    let face = m.faces(inside).next().unwrap();
    let text = m
        .add_text(inside, "t", Anchor::None, TextData::default())
        .unwrap();
    let dim = m
        .add_dimension(
            inside,
            Anchor::Point([0.0; 3]),
            Anchor::Point([1.0, 0.0, 0.0]),
            DimensionData::default(),
        )
        .unwrap();
    let guide = m
        .add_guide(inside, [0.0; 3], [1.0, 0.0, 0.0], GuideData::default())
        .unwrap();
    let a = m.add_instance(Entities::Root, part, t(0.0)).unwrap();
    let b = m
        .add_instance(Entities::Definition(outer), part, t(1.0))
        .unwrap();
    let c = m.add_instance(Entities::Root, outer, t(2.0)).unwrap();
    let snap = m.add_snap(Some(part), SnapData::default()).unwrap();
    let own = m.add_procedure(part, ProcedureData::default()).unwrap();
    let mut data = ProcedureData::default();
    let mut result = ProcedureResult::default();
    result.definition = Some(part);
    data.results = vec![result];
    let naming = m.add_procedure(outer, data).unwrap();
    m.set_attributes(OwnerId::Definition(part), dictionaries())
        .unwrap();

    m.remove_definition(part).unwrap();
    assert_eq!(m.definitions().collect::<Vec<_>>(), [outer]);
    assert!(m.definition(part).is_none() && m.face(face).is_none());
    assert!(m.text(text).is_none() && m.dimension(dim).is_none() && m.guide(guide).is_none());
    assert!(m.instance(a).is_none() && m.instance(b).is_none());
    assert_eq!(m.definition(outer).unwrap().instances(), [c]);
    assert_eq!(m.instances(Entities::Root).collect::<Vec<_>>(), [c]);
    assert_eq!(m.instances(Entities::Definition(outer)).count(), 0);
    assert!(m.snap(snap).is_none() && m.procedure(own).is_none());
    assert!(m.procedure(naming).unwrap().results().is_empty());
    assert_eq!(m.faces(inside).count(), 0);
    assert_eq!(m.entities_of(EntityId::Face(face)), None);
    gone(m.remove_definition(part));
    gone(m.add_instance(Entities::Root, part, t(0.0)));
    gone(m.add_edge(inside, [0.0; 3], [1.0; 3]));
    gone(m.clear(inside));
    gone(m.instance_mut(c).unwrap().set_definition(part));
    for release in BOTH {
        let back = reread(&m, release);
        assert_eq!(back.definitions().count(), 1, "{release}");
        assert_eq!(back.placement_count(100), Some(1), "{release}");
    }
}

#[test]
fn removing_an_image_definition_removes_its_placements() {
    let mut m = Model::new();
    let (d, i) = m
        .add_image(Entities::Root, PNG.to_vec(), [5.0, 5.0], t(0.0))
        .unwrap();
    m.remove_definition(d).unwrap();
    assert!(m.image(i).is_none());
    assert_eq!(m.images(Entities::Root).count(), 0);

    let (_, i) = m
        .add_image(Entities::Root, PNG.to_vec(), [5.0, 5.0], t(0.0))
        .unwrap();
    m.remove_image(i).unwrap();
    assert!(m.image(i).is_none() && m.image_mut(i).is_none());
    gone(m.remove_image(i));
    for release in BOTH {
        assert_eq!(reread(&m, release).images(Entities::Root).count(), 0);
    }
}

#[test]
fn a_removed_instance_takes_the_annotations_that_name_only_it() {
    let mut m = Model::new();
    let part = m.add_definition("P", DefinitionKind::Component).unwrap();
    m.add_face(Entities::Definition(part), &square(0.0, 0.0), &[])
        .unwrap();
    let v: Vec<_> = m.vertices(Entities::Definition(part)).collect();
    let i = m.add_instance(Entities::Root, part, t(0.0)).unwrap();
    let j = m.add_instance(Entities::Root, part, t(5.0)).unwrap();
    m.instance_mut(i).unwrap().set_name("gone").unwrap();
    m.instance_mut(j).unwrap().set_name("kept").unwrap();
    let h = m.add_hatch_pattern(HatchPattern::default()).unwrap();
    m.instance_mut(i).unwrap().set_hatch(Some(h)).unwrap();
    let at = |k: usize, instance: InstanceId| Anchor::Vertex {
        entity: EntityId::Vertex(v[k]),
        path: vec![instance],
    };
    let only = m
        .add_text(Entities::Root, "only", at(0, i), TextData::default())
        .unwrap();
    let other = m
        .add_text(Entities::Root, "other", at(0, j), TextData::default())
        .unwrap();
    let both_ends = m
        .add_dimension(Entities::Root, at(0, i), at(1, i), DimensionData::default())
        .unwrap();
    let one_end = m
        .add_dimension(
            Entities::Root,
            at(0, i),
            Anchor::Point([9.0, 9.0, 0.0]),
            DimensionData::default(),
        )
        .unwrap();
    let s = m.add_scene("s").unwrap();
    m.scene_mut(s)
        .unwrap()
        .set_hidden_entities(Some(&[EntityId::Instance(i), EntityId::Instance(j)]))
        .unwrap();
    m.set_attributes(OwnerId::Instance(i), dictionaries())
        .unwrap();

    // where the lost end was, in the root
    let was = m.point(v[0]).unwrap();
    m.remove_instance(i).unwrap();
    assert!(m.instance(i).is_none() && m.instance_mut(i).is_none());
    assert!(m.text(only).is_none());
    assert_eq!(m.text(other).unwrap().anchor(), at(0, j));
    assert!(m.dimension(both_ends).is_none());
    let start = m.dimension(one_end).unwrap().start();
    let Anchor::Point(p) = start else {
        panic!("a detached anchor is a point: {start:?}");
    };
    assert!(
        (0..3).all(|k| (p[k] - was[k]).abs() < 1e-9),
        "{p:?} {was:?}"
    );
    assert_eq!(
        m.dimension(one_end).unwrap().end(),
        Anchor::Point([9.0, 9.0, 0.0])
    );
    assert_eq!(
        m.scene(s).unwrap().hidden_entities(),
        [EntityId::Instance(j)]
    );
    assert_eq!(m.instance(j).unwrap().name(), "kept");
    assert!(m.attributes(OwnerId::Instance(i)).is_empty());
    assert_eq!(m.definition(part).unwrap().instances(), [j]);
    gone(m.remove_instance(i));
    for release in BOTH {
        let back = reread(&m, release);
        assert_eq!(back.instances(Entities::Root).count(), 1);
        let i = back.instances(Entities::Root).next().unwrap();
        assert_eq!(back.instance(i).unwrap().name(), "kept", "{release}");
    }
}

// mesh elements and curves

#[test]
fn a_removed_face_leaves_its_edges() {
    let mut m = Model::new();
    let a = m.add_face(Entities::Root, &square(0.0, 0.0), &[]).unwrap();
    let b = m.add_face(Entities::Root, &square(1.0, 0.0), &[]).unwrap();
    let points: Vec<_> = m.face(b).unwrap().outer().points().collect();
    m.set_attributes(OwnerId::Face(a), dictionaries()).unwrap();
    m.set_attributes(OwnerId::Face(b), dictionaries()).unwrap();
    m.remove_face(a).unwrap();
    assert!(m.face(a).is_none());
    assert_eq!(counts(&m, Entities::Root), (6, 7, 1));
    assert_eq!(
        m.face(b).unwrap().outer().points().collect::<Vec<_>>(),
        points
    );
    assert!(m.attributes(OwnerId::Face(a)).is_empty());
    assert_eq!(m.attributes(OwnerId::Face(b)).len(), 1);
    gone(m.remove_face(a));
    for release in BOTH {
        assert_eq!(counts(&reread(&m, release), Entities::Root), (6, 7, 1));
    }
}

fn find_edge(m: &Model, p: [f64; 3], q: [f64; 3]) -> skpwright::EdgeId {
    m.edges(Entities::Root)
        .find(|&e| {
            let ends = m.edge(e).unwrap().ends().map(|v| m.point(v).unwrap());
            ends == [p, q] || ends == [q, p]
        })
        .unwrap()
}

#[test]
fn a_removed_edge_takes_its_faces_and_bare_vertices() {
    let mut m = Model::new();
    let a = m.add_face(Entities::Root, &square(0.0, 0.0), &[]).unwrap();
    let b = m.add_face(Entities::Root, &square(1.0, 0.0), &[]).unwrap();
    let shared = find_edge(&m, [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]);
    let spur = m
        .add_edge(Entities::Root, [0.0; 3], [-1.0, 0.0, 0.0])
        .unwrap();
    let v: Vec<_> = m.edge(spur).unwrap().ends().to_vec();

    m.remove_edge(spur).unwrap();
    assert!(m.point(v[1]).is_none() || m.point(v[0]).is_none());
    assert_eq!(counts(&m, Entities::Root), (6, 7, 2));

    m.remove_edge(shared).unwrap();
    assert!(m.face(a).is_none() && m.face(b).is_none());
    assert_eq!(counts(&m, Entities::Root), (6, 6, 0));
    assert!(m.edge(shared).is_none());
    gone(m.remove_edge(shared));
    for release in BOTH {
        assert_eq!(counts(&reread(&m, release), Entities::Root), (6, 6, 0));
    }
}

/// Six edges of a quarter arc of radius 10, as an arc curve.
fn arc_curve(m: &mut Model) -> (skpwright::CurveId, Vec<skpwright::EdgeId>) {
    let points: Vec<[f64; 3]> = (0..=6)
        .map(|i| {
            let a = std::f64::consts::FRAC_PI_2 * f64::from(i) / 6.0;
            [10.0 * a.cos(), 10.0 * a.sin(), 0.0]
        })
        .collect();
    let edges: Vec<_> = points
        .windows(2)
        .map(|p| m.add_edge(Entities::Root, p[0], p[1]).unwrap())
        .collect();
    let mut arc = CurveArc::default();
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [10.0, 0.0, 0.0];
    arc.y_axis = [0.0, 10.0, 0.0];
    arc.radius = 10.0;
    arc.end_rad = std::f64::consts::FRAC_PI_2;
    let c = m.add_curve(Entities::Root, &edges, Some(arc)).unwrap();
    (c, edges)
}

#[test]
fn a_radial_dimension_goes_with_its_edge_or_curve() {
    for by_curve in [false, true] {
        let mut m = Model::new();
        let (c, edges) = arc_curve(&mut m);
        let r = m
            .add_radial_dimension(Entities::Root, edges[2], RadialDimensionData::default())
            .unwrap();
        if by_curve {
            m.remove_curve(c).unwrap();
            assert!(m.curve(c).is_none());
            assert!(edges.iter().all(|&e| m.edge(e).unwrap().curve().is_none()));
        } else {
            m.remove_edge(edges[2]).unwrap();
            assert_eq!(m.curve(c).unwrap().edges().len(), 5);
        }
        assert!(m.radial_dimension(r).is_none());
        assert_eq!(m.radial_dimensions(Entities::Root).count(), 0);
        reread(&m, Release::R2017);
        reread(&m, Release::LATEST);
    }
    let mut m = Model::new();
    let (c, edges) = arc_curve(&mut m);
    for &e in &edges {
        m.remove_edge(e).unwrap();
    }
    assert!(m.curve(c).is_none(), "a curve with no edge goes");
    assert_eq!(counts(&m, Entities::Root), (0, 0, 0));
    gone(m.remove_curve(c));
}

// the other kinds

#[test]
fn a_removed_scene_and_style() {
    let mut m = Model::new();
    let ro = RenderingOptions::sketchup_default();
    let a = m.add_style("A", ro.clone()).unwrap();
    let b = m.add_style("B", ro.clone()).unwrap();
    m.set_active_style(Some(b)).unwrap();
    let s = m.add_scene("s").unwrap();
    let u = m.add_scene("u").unwrap();
    m.scene_mut(s).unwrap().set_style(Some(b)).unwrap();
    m.scene_mut(u).unwrap().set_style(Some(a)).unwrap();
    m.set_selected_scene(Some(u)).unwrap();
    m.set_attributes(OwnerId::Scene(u), dictionaries()).unwrap();
    m.set_attributes(OwnerId::SceneRendering(u), dictionaries())
        .unwrap();
    m.set_attributes(OwnerId::Style(b), dictionaries()).unwrap();

    m.remove_style(b).unwrap();
    assert!(m.style(b).is_none() && m.style_mut(b).is_none());
    let r = m.scene(s).unwrap();
    assert_eq!((r.style(), r.style_name()), (None, ""));
    assert!(r.rendering().is_some());
    assert_eq!(m.scene(u).unwrap().style(), Some(a));
    assert_eq!(m.active_style(), Some(a));
    assert!(m.attributes(OwnerId::Style(b)).is_empty());
    gone(m.remove_style(b));
    gone(m.scene_mut(s).unwrap().set_style(Some(b)));
    gone(m.set_active_style(Some(b)));

    m.remove_scene(u).unwrap();
    assert!(m.scene(u).is_none() && m.scene_mut(u).is_none());
    assert_eq!(m.selected_scene(), None);
    assert!(m.attributes(OwnerId::Scene(u)).is_empty());
    assert!(m.attributes(OwnerId::SceneRendering(u)).is_empty());
    assert_eq!(m.scenes().collect::<Vec<_>>(), [s]);
    gone(m.remove_scene(u));
    gone(m.set_selected_scene(Some(u)));
    m.remove_style(a).unwrap();
    assert_eq!(m.active_style(), None);
    assert!(m.current_style().is_none());
    reread(&m, Release::R2017);
    reread(&m, Release::LATEST);
}

#[test]
fn fonts_hatch_patterns_environments_and_section_planes() {
    let mut m = Model::new();
    let font = m.add_font(FontData::default()).unwrap();
    let mut data = TextData::default();
    data.font = Some(font);
    let x = m.add_text(Entities::Root, "x", Anchor::None, data).unwrap();
    let mut data = DimensionData::default();
    data.font = Some(font);
    let d = m
        .add_dimension(
            Entities::Root,
            Anchor::Point([0.0; 3]),
            Anchor::Point([1.0, 0.0, 0.0]),
            data,
        )
        .unwrap();
    let (_, edges) = arc_curve(&mut m);
    let mut data = RadialDimensionData::default();
    data.font = Some(font);
    let r = m
        .add_radial_dimension(Entities::Root, edges[0], data)
        .unwrap();
    let mut defaults = TextDefaults::default();
    defaults.font = Some(font);
    defaults.screen_font = Some(font);
    m.set_text_defaults(Some(defaults.clone())).unwrap();
    m.remove_font(font).unwrap();
    assert!(m.font(font).is_none() && m.font_mut(font).is_none());
    assert_eq!(m.text(x).unwrap().font(), None);
    assert_eq!(m.dimension(d).unwrap().font(), None);
    assert_eq!(m.radial_dimension(r).unwrap().font(), None);
    let now = m.text_defaults().unwrap();
    assert_eq!((now.font, now.screen_font), (None, None));
    gone(m.set_text_defaults(Some(defaults)));
    gone(m.text_mut(x).unwrap().set_font(Some(font)));
    gone(m.remove_font(font));

    let h = m.add_hatch_pattern(HatchPattern::default()).unwrap();
    let mat = m.add_material("m", color()).unwrap();
    m.material_mut(mat).unwrap().set_hatch(Some(h)).unwrap();
    let plane = m
        .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, 0.0])
        .unwrap();
    m.section_plane_mut(plane)
        .unwrap()
        .set_hatch(Some(h))
        .unwrap();
    m.remove_hatch_pattern(h).unwrap();
    assert!(m.hatch_pattern(h).is_none() && m.hatch_pattern_mut(h).is_none());
    assert_eq!(m.material(mat).unwrap().hatch(), None);
    assert_eq!(m.section_plane(plane).unwrap().hatch(), None);
    gone(m.material_mut(mat).unwrap().set_hatch(Some(h)));
    gone(m.remove_hatch_pattern(h));

    let e = m.add_environment(Environment::default()).unwrap();
    m.set_current_environment(Some(e)).unwrap();
    let s = m.add_scene("s").unwrap();
    m.scene_mut(s).unwrap().set_environment(Some(e)).unwrap();
    m.remove_environment(e).unwrap();
    assert!(m.environment(e).is_none() && m.environment_mut(e).is_none());
    assert_eq!(m.current_environment(), None);
    assert_eq!(m.scene(s).unwrap().environment(), None);
    assert!(!m.scene(s).unwrap().saves_environment());
    gone(m.set_current_environment(Some(e)));
    gone(m.remove_environment(e));

    m.set_active_section_plane(Entities::Root, Some(plane))
        .unwrap();
    m.scene_mut(s)
        .unwrap()
        .set_active_section_planes(Some(&[plane]))
        .unwrap();
    m.remove_section_plane(plane).unwrap();
    assert!(m.section_plane(plane).is_none() && m.section_plane_mut(plane).is_none());
    assert_eq!(m.active_section_plane(Entities::Root), None);
    assert!(m.scene(s).unwrap().active_section_planes().is_empty());
    gone(m.set_active_section_plane(Entities::Root, Some(plane)));
    gone(m.remove_section_plane(plane));
    reread(&m, Release::R2017);
    reread(&m, Release::LATEST);
}

#[test]
fn each_remaining_kind_is_removed_once() {
    let mut m = Model::new();
    let part = m.add_definition("P", DefinitionKind::Component).unwrap();
    macro_rules! removed {
        ($id:expr, $get:ident, $get_mut:ident, $remove:ident) => {{
            let id = $id;
            assert!(m.$get(id).is_some());
            m.$remove(id).unwrap();
            assert!(m.$get(id).is_none());
            assert!(m.$get_mut(id).is_none());
            gone(m.$remove(id));
        }};
    }
    removed!(
        m.add_guide(
            Entities::Root,
            [0.0; 3],
            [1.0, 0.0, 0.0],
            GuideData::default()
        )
        .unwrap(),
        guide,
        guide_mut,
        remove_guide
    );
    removed!(
        m.add_guide_point(Entities::Root, [0.0; 3]).unwrap(),
        guide_point,
        guide_point_mut,
        remove_guide_point
    );
    removed!(
        m.add_polyline(Entities::Root, &[[0.0; 3], [1.0; 3]])
            .unwrap(),
        polyline,
        polyline_mut,
        remove_polyline
    );
    removed!(
        m.add_text(Entities::Root, "t", Anchor::None, TextData::default())
            .unwrap(),
        text,
        text_mut,
        remove_text
    );
    removed!(
        m.add_dimension(
            Entities::Root,
            Anchor::Point([0.0; 3]),
            Anchor::Point([1.0; 3]),
            DimensionData::default()
        )
        .unwrap(),
        dimension,
        dimension_mut,
        remove_dimension
    );
    let (_, edges) = arc_curve(&mut m);
    removed!(
        m.add_radial_dimension(Entities::Root, edges[0], RadialDimensionData::default())
            .unwrap(),
        radial_dimension,
        radial_dimension_mut,
        remove_radial_dimension
    );
    removed!(
        m.add_watermark(Default::default()).unwrap(),
        watermark,
        watermark_mut,
        remove_watermark
    );
    removed!(
        m.add_classification(Default::default()).unwrap(),
        classification,
        classification_mut,
        remove_classification
    );
    removed!(
        m.add_snap(None, SnapData::default()).unwrap(),
        snap,
        snap_mut,
        remove_snap
    );
    removed!(
        m.add_procedure(part, ProcedureData::default()).unwrap(),
        procedure,
        procedure_mut,
        remove_procedure
    );
}

// remove_unused_*

#[test]
fn remove_unused_materials_and_layers() {
    let mut m = Model::new();
    let used = m.add_material("used", color()).unwrap();
    let current = m.add_material("current", color()).unwrap();
    let a = m.add_material("a", color()).unwrap();
    let b = m.add_material("b", color()).unwrap();
    let on = m.add_layer("on").unwrap();
    let off = m.add_layer("off").unwrap();
    let f = m.add_face(Entities::Root, &square(0.0, 0.0), &[]).unwrap();
    m.face_mut(f)
        .unwrap()
        .set_back_material(Some(used))
        .unwrap();
    m.face_mut(f).unwrap().set_layer(on).unwrap();
    m.set_current_material(Some(current)).unwrap();
    assert_eq!(m.remove_unused_materials(), [a, b]);
    assert_eq!(m.materials().collect::<Vec<_>>(), [used, current]);
    assert_eq!(m.remove_unused_layers(), [off]);
    assert_eq!(m.layers().collect::<Vec<_>>(), [m.default_layer(), on]);
    let none: Vec<MaterialId> = m.remove_unused_materials();
    assert!(none.is_empty());
}

#[test]
fn remove_unplaced_groups_repeats_until_none_is_unplaced() {
    let mut m = Model::new();
    let outer = m.add_definition("o", DefinitionKind::Group).unwrap();
    let inner = m.add_definition("i", DefinitionKind::Group).unwrap();
    let component = m.add_definition("c", DefinitionKind::Component).unwrap();
    m.add_instance(Entities::Definition(outer), inner, t(0.0))
        .unwrap();
    let (kept, _) = m.add_group(Entities::Root, "kept", t(0.0)).unwrap();
    let removed: Vec<DefinitionId> = m.remove_unplaced_groups();
    assert_eq!(
        removed.iter().collect::<HashSet<_>>(),
        [outer, inner].iter().collect::<HashSet<_>>()
    );
    assert_eq!(m.definitions().collect::<Vec<_>>(), [component, kept]);
}

#[test]
fn unused_content_of_a_large_file_is_removed_and_the_file_still_writes() {
    let mut m = read("third-party/theater-2026.skp");
    let before: Vec<String> = m
        .materials()
        .map(|x| m.material(x).unwrap().name().to_string())
        .collect();
    let removed = m.remove_unused_materials();
    let count = m.placement_count(u64::MAX).unwrap();
    let first = m.instances(Entities::Root).next().unwrap();
    let definition = m.instance(first).unwrap().definition().unwrap();
    let name = m.definition(definition).unwrap().name().to_string();
    m.remove_definition(definition).unwrap();
    let back = reread(&m, Release::LATEST);
    assert_eq!(back.materials().count(), before.len() - removed.len());
    assert!(back.placement_count(u64::MAX).unwrap() < count);
    assert!(back
        .definitions()
        .all(|d| back.definition(d).unwrap().name() != name));
}

// retain_* and clear

#[test]
fn retain_faces_and_edges() {
    let mut m = Model::new();
    let faces: Vec<FaceId> = (0..5)
        .map(|i| {
            m.add_face(Entities::Root, &square(f64::from(i) * 2.0, 0.0), &[])
                .unwrap()
        })
        .collect();
    let keep = [faces[1], faces[3]];
    let mut asked = Vec::new();
    m.retain_faces(Entities::Root, |f| {
        asked.push(f);
        keep.contains(&f)
    })
    .unwrap();
    assert_eq!(asked, faces);
    assert_eq!(m.faces(Entities::Root).collect::<Vec<_>>(), keep);
    assert_eq!(counts(&m, Entities::Root), (20, 20, 2));
    let bounding: HashSet<_> = m
        .edges(Entities::Root)
        .filter(|&e| {
            m.edge(e)
                .unwrap()
                .ends()
                .iter()
                .all(|&v| m.point(v).unwrap()[0] < 2.0)
        })
        .collect();
    assert_eq!(bounding.len(), 4);
    m.retain_edges(Entities::Root, |e| !bounding.contains(&e))
        .unwrap();
    assert_eq!(counts(&m, Entities::Root), (16, 16, 2));
    assert!(faces
        .iter()
        .all(|&f| m.face(f).is_some() == keep.contains(&f)));
    for release in BOTH {
        assert_eq!(counts(&reread(&m, release), Entities::Root), (16, 16, 2));
    }
}

#[test]
fn retain_faces_is_linear() {
    let mut m = Model::new();
    for x in 0..100 {
        for y in 0..200 {
            m.add_face(Entities::Root, &square(f64::from(x), f64::from(y)), &[])
                .unwrap();
        }
    }
    let faces: Vec<FaceId> = m.faces(Entities::Root).collect();
    assert_eq!(faces.len(), 20_000);
    let gone: HashSet<FaceId> = faces.iter().step_by(2).copied().collect();
    let mut one_by_one = m.clone();
    let start = std::time::Instant::now();
    m.retain_faces(Entities::Root, |f| !gone.contains(&f))
        .unwrap();
    let at_once = start.elapsed();
    let start = std::time::Instant::now();
    for &f in faces.iter().step_by(2) {
        one_by_one.remove_face(f).unwrap();
    }
    let singly = start.elapsed();
    assert!(at_once * 10 < singly, "{at_once:?} against {singly:?}");
    assert_eq!(m.faces(Entities::Root).count(), 10_000);
    assert_eq!(
        m.faces(Entities::Root).collect::<Vec<_>>(),
        one_by_one.faces(Entities::Root).collect::<Vec<_>>()
    );
}

#[test]
fn clear_empties_a_container_and_keeps_the_definition() {
    let mut m = Model::new();
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    let inner = m
        .add_definition("Inner", DefinitionKind::Component)
        .unwrap();
    let inside = Entities::Definition(part);
    m.add_face(inside, &square(0.0, 0.0), &[]).unwrap();
    m.add_instance(inside, inner, t(0.0)).unwrap();
    m.add_guide_point(inside, [0.0; 3]).unwrap();
    let plane = m.add_section_plane(inside, [0.0, 0.0, 1.0, 0.0]).unwrap();
    m.set_active_section_plane(inside, Some(plane)).unwrap();
    m.add_text(inside, "t", Anchor::None, TextData::default())
        .unwrap();
    m.add_snap(Some(part), SnapData::default()).unwrap();
    m.add_procedure(part, ProcedureData::default()).unwrap();
    let placed = m.add_instance(Entities::Root, part, t(0.0)).unwrap();
    m.set_attributes(OwnerId::Definition(part), dictionaries())
        .unwrap();
    m.add_edge(Entities::Root, [0.0; 3], [1.0; 3]).unwrap();

    m.clear(inside).unwrap();
    assert_eq!(counts(&m, inside), (0, 0, 0));
    assert_eq!(m.instances(inside).count(), 0);
    assert_eq!(m.guide_points(inside).count(), 0);
    assert_eq!(m.section_planes(inside).count(), 0);
    assert_eq!(m.active_section_plane(inside), None);
    assert_eq!(m.texts(inside).count(), 0);
    assert_eq!(m.snaps().count(), 0);
    assert_eq!(m.procedures().count(), 0);
    assert_eq!(m.definition(part).unwrap().name(), "Part");
    assert_eq!(m.definition(part).unwrap().instances(), [placed]);
    assert_eq!(m.attributes(OwnerId::Definition(part)).len(), 1);
    assert!(m.definition(inner).unwrap().instances().is_empty());
    assert_eq!(m.edges(Entities::Root).count(), 1);
    m.add_face(inside, &square(5.0, 0.0), &[]).unwrap();
    assert_eq!(counts(&m, inside), (4, 4, 1));

    m.clear(Entities::Root).unwrap();
    assert_eq!(counts(&m, Entities::Root), (0, 0, 0));
    assert_eq!(m.instances(Entities::Root).count(), 0);
    assert_eq!(m.definitions().count(), 2);
    reread(&m, Release::R2017);
    reread(&m, Release::LATEST);
}

// move_instance

#[test]
fn a_moved_instance_keeps_its_handle_name_and_dictionaries() {
    let mut m = Model::new();
    let a = m.add_definition("A", DefinitionKind::Component).unwrap();
    let b = m.add_definition("B", DefinitionKind::Component).unwrap();
    let i = m.add_instance(Entities::Root, a, t(1.0)).unwrap();
    let j = m.add_instance(Entities::Root, a, t(2.0)).unwrap();
    m.instance_mut(i).unwrap().set_name("moved").unwrap();
    m.set_attributes(OwnerId::Instance(i), dictionaries())
        .unwrap();
    m.set_attributes(OwnerId::Instance(j), dictionaries())
        .unwrap();

    m.add_edge(Entities::Definition(a), [1.0, 2.0, 0.0], [3.0, 2.0, 0.0])
        .unwrap();
    let v = m.vertices(Entities::Definition(a)).next().unwrap();
    let far = Anchor::Point([9.0, 9.0, 0.0]);
    let through = m
        .add_dimension(
            Entities::Root,
            Anchor::Vertex {
                entity: EntityId::Vertex(v),
                path: vec![i],
            },
            far.clone(),
            DimensionData::default(),
        )
        .unwrap();
    let p = m.point(v).unwrap();
    let was = [p[0] + 1.0, p[1], p[2]];

    let own = m.move_instance(i, Entities::Definition(a));
    assert!(own.is_ok(), "a direct self-placement is accepted");
    m.move_instance(i, Entities::Root).unwrap();
    m.move_instance(i, Entities::Definition(b)).unwrap();
    assert_eq!(
        m.entities_of(EntityId::Instance(i)),
        Some(Entities::Definition(b))
    );
    let r = m.instance(i).unwrap();
    assert_eq!((r.name(), r.transform()), ("moved", t(1.0)));
    assert_eq!(m.attributes(OwnerId::Instance(i)).len(), 1);
    assert_eq!(m.attributes(OwnerId::Instance(j)).len(), 1);
    assert_eq!(m.instances(Entities::Root).collect::<Vec<_>>(), [j]);
    let r = m.dimension(through).unwrap();
    let Anchor::Point(at) = r.start() else {
        panic!("a detached anchor is a point: {:?}", r.start());
    };
    assert!((0..3).all(|k| (at[k] - was[k]).abs() < 1e-9), "{at:?}");
    assert_eq!(r.end(), far);
    // B holds A now: A may not hold B
    let k = m.add_instance(Entities::Root, b, t(0.0)).unwrap();
    let err = m.move_instance(k, Entities::Definition(a)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidModel);
    assert_eq!(m.entities_of(EntityId::Instance(k)), Some(Entities::Root));
    for release in BOTH {
        let back = reread(&m, release);
        assert!(back
            .walk(100)
            .any(|v| back.instance(v.instance()).unwrap().name() == "moved"));
    }
}

#[test]
fn a_move_cannot_close_a_cycle_through_a_result_or_enter_an_image() {
    let mut m = Model::new();
    let x = m.add_definition("X", DefinitionKind::Component).unwrap();
    let y = m.add_definition("Y", DefinitionKind::Component).unwrap();
    let i = m.add_instance(Entities::Root, x, t(0.0)).unwrap();
    let mut result = ProcedureResult::default();
    result.definition = Some(y);
    let mut data = ProcedureData::default();
    data.results = vec![result];
    m.add_procedure(x, data).unwrap();
    let err = m.move_instance(i, Entities::Definition(y)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidModel);
    assert_eq!(m.entities_of(EntityId::Instance(i)), Some(Entities::Root));

    let (image, _) = m
        .add_image(Entities::Definition(x), PNG.to_vec(), [5.0, 5.0], t(0.0))
        .unwrap();
    let err = m.move_instance(i, Entities::Definition(image)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(m.entities_of(EntityId::Instance(i)), Some(Entities::Root));
    reread(&m, Release::R2017);
    reread(&m, Release::LATEST);
}

// move_image

#[test]
fn a_moved_image_keeps_its_handle_and_its_definition() {
    let mut m = Model::new();
    let g = m.add_definition("G", DefinitionKind::Component).unwrap();
    let (d, i) = m
        .add_image(Entities::Root, PNG.to_vec(), [5.0, 5.0], t(0.0))
        .unwrap();
    m.move_image(i, Entities::Definition(g)).unwrap();
    assert_eq!(
        m.entities_of(EntityId::Image(i)),
        Some(Entities::Definition(g))
    );
    assert!(m.image(i).is_some());
    assert_eq!(m.images(Entities::Root).count(), 0);
    assert_eq!(m.images(Entities::Definition(g)).collect::<Vec<_>>(), [i]);
    // the image's own definition still exists and holds nothing else
    assert!(m.definition(d).is_some());
    for release in BOTH {
        let back = reread(&m, release);
        assert_eq!(back.images(Entities::Root).count(), 0);
        assert!(back
            .definitions()
            .any(|x| back.images(Entities::Definition(x)).count() == 1));
    }
}

#[test]
fn a_move_of_an_image_refuses_a_removed_handle_or_its_own_definition() {
    let mut m = Model::new();
    let (d, i) = m
        .add_image(Entities::Root, PNG.to_vec(), [5.0, 5.0], t(0.0))
        .unwrap();
    let err = m.move_image(i, Entities::Definition(d)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidModel);
    assert_eq!(m.entities_of(EntityId::Image(i)), Some(Entities::Root));

    m.remove_image(i).unwrap();
    let err = m.move_image(i, Entities::Root).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NoSuchEntity);
}

// persistent ids

/// The ids of the vertices and those of the other entities, which are
/// counted apart.
fn all_ids(m: &Model) -> [Vec<u32>; 2] {
    let mut vertices = Vec::new();
    let mut ids = Vec::new();
    for c in containers(m) {
        vertices.extend(m.vertices(c).map(|x| m.vertex(x).unwrap().persistent_id()));
        ids.extend(m.edges(c).map(|x| m.edge(x).unwrap().persistent_id()));
        ids.extend(m.faces(c).map(|x| m.face(x).unwrap().persistent_id()));
        ids.extend(m.curves(c).map(|x| m.curve(x).unwrap().persistent_id()));
        ids.extend(
            m.instances(c)
                .map(|x| m.instance(x).unwrap().persistent_id()),
        );
        ids.extend(m.images(c).map(|x| m.image(x).unwrap().persistent_id()));
        ids.extend(
            m.section_planes(c)
                .map(|x| m.section_plane(x).unwrap().persistent_id()),
        );
        ids.extend(
            m.guide_points(c)
                .map(|x| m.guide_point(x).unwrap().persistent_id()),
        );
        ids.extend(
            m.polylines(c)
                .map(|x| m.polyline(x).unwrap().persistent_id()),
        );
        ids.extend(m.guides(c).map(|x| m.guide(x).unwrap().persistent_id()));
        ids.extend(m.texts(c).map(|x| m.text(x).unwrap().persistent_id()));
        ids.extend(
            m.dimensions(c)
                .map(|x| m.dimension(x).unwrap().persistent_id()),
        );
        ids.extend(
            m.radial_dimensions(c)
                .map(|x| m.radial_dimension(x).unwrap().persistent_id()),
        );
    }
    ids.extend(m.snaps().map(|x| m.snap(x).unwrap().persistent_id()));
    [vertices, ids]
}

#[test]
fn make_persistent_ids_unique_leaves_no_zero_and_no_repeat() {
    let mut m = read("2017/house.skp");
    let before = all_ids(&m);
    let changed: usize = m.make_persistent_ids_unique();
    let after = all_ids(&m);
    for ids in &after {
        assert!(ids.iter().all(|&i| i != 0));
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
    }
    let differ: usize = before
        .iter()
        .zip(&after)
        .map(|(a, b)| a.iter().zip(b).filter(|(a, b)| a != b).count())
        .sum();
    assert_eq!(changed, differ);
    assert!(changed > 0);
    assert_eq!(m.make_persistent_ids_unique(), 0);

    for rel in [
        "2017/pid-stress.skp",
        "2026/house.skp",
        "third-party/theater-2026.skp",
    ] {
        assert_eq!(read(rel).make_persistent_ids_unique(), 0, "{rel}");
    }
}

// long sequences

struct Seeded(u64);

impl Seeded {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n.max(1)
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        (!items.is_empty()).then(|| items[self.below(items.len())])
    }
}

#[test]
fn five_hundred_additions_and_removals_keep_the_model_writable() {
    for rel in [
        "2017/house.skp",
        "2017/feature-pack.skp",
        "third-party/theater-2026.skp",
    ] {
        let mut m = read(rel);
        let mut rng = Seeded(0x5EED);
        for step in 0..500 {
            let cs = containers(&m);
            let c = rng.pick(&cs).unwrap();
            match rng.below(10) {
                0 => {
                    let id = m.add_material(&format!("m{step}"), color()).unwrap();
                    if let Some(f) = rng.pick(&m.faces(c).collect::<Vec<_>>()) {
                        m.face_mut(f).unwrap().set_front_material(Some(id)).unwrap();
                    }
                }
                1 => {
                    let id = m.add_layer(&format!("l{step}")).unwrap();
                    if let Some(i) = rng.pick(&m.instances(c).collect::<Vec<_>>()) {
                        m.instance_mut(i).unwrap().set_layer(id).unwrap();
                    }
                }
                2 => {
                    let x = 100_000.0 + f64::from(step) * 2.0;
                    m.add_face(c, &square(x, 0.0), &[]).unwrap();
                }
                3 => {
                    m.add_group(c, "g", t(f64::from(step))).unwrap();
                }
                4 => {
                    if let Some(x) = rng.pick(&m.materials().collect::<Vec<_>>()) {
                        m.remove_material(x).unwrap();
                        assert!(m.material(x).is_none());
                    }
                }
                5 => {
                    let layers: Vec<_> = m.layers().filter(|&l| l != m.default_layer()).collect();
                    if let Some(x) = rng.pick(&layers) {
                        m.remove_layer(x).unwrap();
                        assert!(m.layer(x).is_none());
                    }
                }
                6 => {
                    if let Some(x) = rng.pick(&m.faces(c).collect::<Vec<_>>()) {
                        m.remove_face(x).unwrap();
                        assert!(m.face(x).is_none());
                    }
                }
                7 => {
                    if let Some(x) = rng.pick(&m.edges(c).collect::<Vec<_>>()) {
                        m.remove_edge(x).unwrap();
                        assert!(m.edge(x).is_none());
                    }
                }
                8 => {
                    if let Some(x) = rng.pick(&m.instances(c).collect::<Vec<_>>()) {
                        m.remove_instance(x).unwrap();
                        assert!(m.instance(x).is_none());
                    }
                }
                _ => {
                    if rng.below(4) == 0 {
                        if let Some(x) = rng.pick(&m.definitions().collect::<Vec<_>>()) {
                            m.remove_definition(x).unwrap();
                            assert!(m.definition(x).is_none());
                        }
                    }
                }
            }
        }
        // every surviving handle still answers
        for c in containers(&m) {
            for f in m.faces(c) {
                let r = m.face(f).unwrap();
                assert!(r.front_material().is_none_or(|x| m.material(x).is_some()));
                assert!(m.layer(r.layer()).is_some());
                assert!(r.outer().vertices().all(|v| m.point(v).is_some()));
            }
            for i in m.instances(c) {
                let r = m.instance(i).unwrap();
                assert!(m.definition(r.definition().unwrap()).is_some(), "{rel}");
            }
        }
        for release in BOTH {
            let back = reread(&m, release);
            assert_eq!(back.definitions().count(), m.definitions().count(), "{rel}");
        }
    }
}

// handles

#[test]
fn a_handle_outlives_the_removal_of_others_and_is_never_reissued() {
    let mut m = read("2017/house.skp");
    let faces: Vec<FaceId> = containers(&m)
        .into_iter()
        .flat_map(|c| m.faces(c).collect::<Vec<_>>())
        .collect();
    let shapes: Vec<Vec<[f64; 3]>> = faces
        .iter()
        .map(|&f| m.face(f).unwrap().outer().points().collect())
        .collect();
    let c = m.entities_of(EntityId::Face(faces[0])).unwrap();
    m.remove_face(faces[0]).unwrap();
    for (&f, shape) in faces.iter().zip(&shapes).skip(1) {
        assert_eq!(
            &m.face(f).unwrap().outer().points().collect::<Vec<_>>(),
            shape
        );
    }
    let new = m.add_face(c, &square(1.0e6, 0.0), &[]).unwrap();
    assert!(!faces.contains(&new));
    let clone = m.clone();
    assert_eq!(
        clone.face(faces[1]).unwrap().outer().len(),
        m.face(faces[1]).unwrap().outer().len()
    );
}

/// Records keyed by list position (dictionaries, PBR, hatch, line style,
/// page behavior, page extras, environment) go with their owner: the
/// survivor that takes the removed position gets none of them, and the one
/// after it keeps its own.
#[test]
fn a_survivor_takes_no_record_of_the_removed() {
    fn named(name: &str) -> Vec<Dictionary> {
        vec![Dictionary::new(name)]
    }
    #[track_caller]
    fn holds(m: &Model, owner: OwnerId, want: Option<&str>) {
        let got: Vec<_> = m.attributes(owner).iter().map(|d| d.name.clone()).collect();
        assert_eq!(got, want.into_iter().collect::<Vec<_>>());
    }

    let mut m = Model::new();
    let first = m.add_hatch_pattern(HatchPattern::default()).unwrap();
    let second = m.add_hatch_pattern(HatchPattern::default()).unwrap();
    let env = m.add_environment(Environment::default()).unwrap();
    let ro = RenderingOptions::sketchup_default();
    let materials = ["gone", "plain", "own"].map(|n| m.add_material(n, color()).unwrap());
    let layers = ["gone", "plain", "own"].map(|n| m.add_layer(n).unwrap());
    let parts =
        ["gone", "plain", "own"].map(|n| m.add_definition(n, DefinitionKind::Component).unwrap());
    let holder = m.add_definition("H", DefinitionKind::Component).unwrap();
    let placed = ["gone", "plain", "own"].map(|n| {
        let i = m.add_instance(Entities::Root, holder, t(0.0)).unwrap();
        m.instance_mut(i).unwrap().set_name(n).unwrap();
        i
    });
    let scenes = ["gone", "plain", "own"].map(|n| m.add_scene(n).unwrap());
    let styles = ["gone", "plain", "own"].map(|n| m.add_style(n, ro.clone()).unwrap());

    for (at, hatch, style, behavior, name) in [(0, first, 2, 1, "gone"), (2, second, 3, 2, "own")] {
        let mut material = m.material_mut(materials[at]).unwrap();
        material.set_hatch(Some(hatch)).unwrap();
        // A plain material's record is not stored; this one is.
        let mut pbr = PbrMaterial::default();
        pbr.workflow = 1;
        material.set_pbr(Some(pbr)).unwrap();
        let mut layer = m.layer_mut(layers[at]).unwrap();
        layer.set_line_style(Some(style)).unwrap();
        layer.set_page_behavior(behavior).unwrap();
        m.instance_mut(placed[at])
            .unwrap()
            .set_hatch(Some(hatch))
            .unwrap();
        let mut scene = m.scene_mut(scenes[at]).unwrap();
        // A display name equal to the scene's name is not stored, and the
        // rendering part's dictionaries need that part.
        scene
            .set_display_name(Some(&format!("shown {name}")))
            .unwrap();
        scene.set_rendering(Some(ro.clone())).unwrap();
        scene.set_environment(Some(env)).unwrap();
        for owner in [
            OwnerId::Material(materials[at]),
            OwnerId::Layer(layers[at]),
            OwnerId::Definition(parts[at]),
            OwnerId::Instance(placed[at]),
            OwnerId::Scene(scenes[at]),
            OwnerId::SceneRendering(scenes[at]),
            OwnerId::Style(styles[at]),
        ] {
            m.set_attributes(owner, named(name)).unwrap();
        }
    }

    m.remove_material(materials[0]).unwrap();
    m.remove_layer(layers[0]).unwrap();
    m.remove_definition(parts[0]).unwrap();
    m.remove_instance(placed[0]).unwrap();
    m.remove_scene(scenes[0]).unwrap();
    m.remove_style(styles[0]).unwrap();

    let check = |m: &Model| {
        let patterns: Vec<_> = m.hatch_patterns().collect();
        for (name, own) in [("plain", false), ("own", true)] {
            let want = own.then_some("own");
            let id = m
                .materials()
                .find(|&x| m.material(x).unwrap().name() == name);
            let material = m.material(id.unwrap()).unwrap();
            assert_eq!(material.hatch(), own.then(|| patterns[1]), "{name}");
            assert_eq!(material.pbr().is_some(), own, "{name}");
            holds(m, OwnerId::Material(id.unwrap()), want);

            let id = m.layers().find(|&x| m.layer(x).unwrap().name() == name);
            let layer = m.layer(id.unwrap()).unwrap();
            assert_eq!(layer.line_style(), own.then_some(3), "{name}");
            assert_eq!(layer.page_behavior(), if own { 2 } else { 0 }, "{name}");
            holds(m, OwnerId::Layer(id.unwrap()), want);

            let id = m
                .definitions()
                .find(|&x| m.definition(x).unwrap().name() == name);
            holds(m, OwnerId::Definition(id.unwrap()), want);

            let id = m
                .instances(Entities::Root)
                .find(|&x| m.instance(x).unwrap().name() == name);
            let instance = m.instance(id.unwrap()).unwrap();
            assert_eq!(instance.hatch(), own.then(|| patterns[1]), "{name}");
            holds(m, OwnerId::Instance(id.unwrap()), want);

            let id = m.scenes().find(|&x| m.scene(x).unwrap().name() == name);
            let scene = m.scene(id.unwrap()).unwrap();
            let display = scene.page_extras().and_then(|x| x.display_name);
            assert_eq!(display.as_deref(), own.then_some("shown own"), "{name}");
            assert_eq!(scene.saves_environment(), own, "{name}");
            assert_eq!(scene.environment().is_some(), own, "{name}");
            holds(m, OwnerId::Scene(id.unwrap()), want);
            holds(m, OwnerId::SceneRendering(id.unwrap()), want);

            let id = m.styles().find(|&x| m.style(x).unwrap().name() == name);
            holds(m, OwnerId::Style(id.unwrap()), want);
        }
    };
    check(&m);
    check(&reread(&m, Release::LATEST));
}
