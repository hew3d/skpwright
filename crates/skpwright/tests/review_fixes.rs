//! States the calls of the model refuse or keep in step, each found by a
//! failing case: image sizes, the location flag, the paths of environments
//! and hatch textures, procedure results, anchors no variant describes, and
//! the cost of building and removing many of a kind.

mod common;

use std::time::{Duration, Instant};

use skpwright::unstable::raw::{Definition, GeometryRun, Material, RawModel};
use skpwright::{
    Anchor, Color, CurveArc, DefinitionId, DefinitionKind, Dictionary, EdgeId, Entities, EntityId,
    Environment, EnvironmentImage, ErrorKind, GuideData, HatchPattern, HatchTexture, InstanceId,
    Model, OwnerId, PbrMaterial, PbrTexture, ProcedureData, ProcedureResult, Release, TextData,
    Transform, Value, WriteEnv, WriteOptions,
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

#[track_caller]
fn coherent(m: &Model) {
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
}

#[track_caller]
fn written(m: &Model, release: Release) -> Model {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    let read = Model::parse(&m.to_bytes(&options).unwrap().bytes).unwrap();
    // A stream file always has some, which say how it was read.
    if release >= Release::R2021 {
        assert!(read.diagnostics().is_empty(), "{:?}", read.diagnostics());
    }
    read
}

#[track_caller]
fn refused<T: std::fmt::Debug>(got: Result<T, skpwright::Error>, what: &str) {
    match got {
        Err(e) => assert_eq!(e.kind(), ErrorKind::InvalidInput, "{what}: {e}"),
        Ok(x) => panic!("{what}: accepted, {x:?}"),
    }
}

// ------------------------------------------------------------- image sizes

#[test]
fn an_image_has_a_finite_and_positive_size() {
    let mut m = Model::new();
    let before = format!("{:?}", m.as_raw());
    for bad in [-10.0, 0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for size in [[bad, 5.0], [5.0, bad]] {
            let got = m.add_image(Entities::Root, png(), size, Transform::IDENTITY);
            refused(got, &format!("{size:?}"));
        }
    }
    assert_eq!(format!("{:?}", m.as_raw()), before);
    m.add_image(Entities::Root, png(), [10.0, 5.0], Transform::IDENTITY)
        .unwrap();
    coherent(&m);
}

/// As for an image: a size no texture has is refused, and the material
/// stays as it was.
#[test]
fn a_texture_has_a_finite_and_positive_size() {
    let mut m = Model::new();
    let brick = m
        .add_textured_material("Brick", png(), [10.0, 5.0])
        .unwrap();
    let grey = m.add_material("Grey", Color::new(9, 9, 9, 255)).unwrap();
    let before = format!("{:?}", m.as_raw());
    for bad in [-10.0, 0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for size in [[bad, 5.0], [5.0, bad]] {
            let what = format!("{size:?}");
            refused(m.add_textured_material("New", png(), size), &what);
            refused(m.material_mut(brick).unwrap().set_size(size), &what);
            for id in [brick, grey] {
                let got = m.material_mut(id).unwrap().set_texture(Some((png(), size)));
                refused(got, &what);
            }
        }
    }
    assert_eq!(format!("{:?}", m.as_raw()), before);
    let mut x = m.material_mut(brick).unwrap();
    x.set_size([2.0, 3.0]).unwrap();
    x.set_texture(Some((png(), [4.0, 5.0]))).unwrap();
    let size = m.material(brick).unwrap().texture().unwrap().size();
    assert_eq!(size, [4.0, 5.0]);
}

/// What a file holds, a size no call gives or none, is set back unchanged.
#[test]
fn a_held_texture_size_is_set_back_as_it_is() {
    for held in [
        None,
        Some((0.0, 0.0)),
        Some((-1.0, 2.0)),
        Some((f64::NAN, f64::INFINITY)),
    ] {
        let mut m = Model::new();
        m.add_textured_material("Brick", png(), [10.0, 5.0])
            .unwrap();
        let mut raw = m.into_raw();
        let Material::Textured {
            applied_size_in, ..
        } = &mut raw.materials[0]
        else {
            panic!("not textured");
        };
        *applied_size_in = held;
        let mut m = Model::from_raw(raw);
        let before = format!("{:?}", m.as_raw());
        let id = m.materials().next().unwrap();
        let texture = m.material(id).unwrap().texture().unwrap();
        let (image, size) = (texture.image().to_vec(), texture.size());
        let mut x = m.material_mut(id).unwrap();
        x.set_size(size).unwrap();
        x.set_texture(Some((image, size))).unwrap();
        assert_eq!(format!("{:?}", m.as_raw()), before, "{held:?}");
    }
}

// ------------------------------------------------------- the location flag

fn located() -> Dictionary {
    let mut d = Dictionary::new("GeoReference");
    d.entries = vec![
        ("Latitude".into(), Value::Double(40.0)),
        ("UsesGeoReferencing".into(), Value::Bool(true)),
    ];
    d
}

/// A guide's dictionary is not the model's location, there or gone.
#[test]
fn removing_the_last_dictionary_leaves_no_location() {
    let mut m = Model::new();
    let g = m
        .add_guide(
            Entities::Root,
            [0.0; 3],
            [1.0, 0.0, 0.0],
            GuideData::default(),
        )
        .unwrap();
    m.set_attributes(OwnerId::Guide(g), vec![located()])
        .unwrap();
    let mut models = vec![m.clone()];
    models.extend([Release::R2017, Release::R2027].map(|r| written(&m, r)));
    for mut m in models {
        assert_eq!(m.geo_location(), None);
        let g = m.guides(Entities::Root).next().unwrap();
        m.remove_guide(g).unwrap();
        coherent(&m);
        assert_eq!(m.geo_location(), None);
        assert!(!m.as_raw().geo_located);
        for release in [Release::R2017, Release::R2027] {
            let back = written(&m, release);
            assert_eq!(back.geo_location(), None, "{release:?}");
            let own = back.attributes(OwnerId::Model);
            let own: Vec<_> = own.iter().map(|d| d.name.as_str()).collect();
            assert!(!own.contains(&"GeoReference"), "{release:?}: {own:?}");
        }
    }
}

// -------------------------------------------------- environments and hatches

fn sky(path: &str) -> Environment {
    Environment {
        name: "Sky".into(),
        hdr: vec![1, 2, 3, 4],
        image: EnvironmentImage {
            path: path.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn an_environment_the_writer_would_refuse_or_empty_is_refused() {
    let mut m = Model::new();
    let kept = m.add_environment(sky("./sky.hdr")).unwrap();
    let held = m.environment(kept).unwrap().data().clone();

    let mut bad: Vec<(&str, Environment)> = [
        ("an image with no path", ""),
        ("a path of nothing", "./"),
        ("a path up", "../x.hdr"),
        ("an absolute path", "/x.hdr"),
        ("a backslash", "a\\x.hdr"),
        ("the definition's entry", "Environment.xml"),
        ("the preview's entry", "./thumbnail.jpg"),
        ("a step that stays", "a/./x.hdr"),
        ("a character XML cannot carry", "x\u{1}.hdr"),
        ("another folder", "environments/Elsewhere/x.hdr"),
    ]
    .map(|(what, path)| (what, sky(path)))
    .into();
    let with = |change: fn(&mut Environment)| {
        let mut e = sky("./sky.hdr");
        change(&mut e);
        e
    };
    bad.push((
        "a name XML cannot carry",
        with(|e| e.name = "a\u{1}".into()),
    ));
    let attrs = |names: &[&str]| -> Vec<(String, String)> {
        names.iter().map(|n| (n.to_string(), "1".into())).collect()
    };
    for (what, names) in [
        ("an attribute name", &["a b"][..]),
        ("an attribute twice", &["a", "a"]),
        ("a field's attribute", &["skybox_gain"]),
    ] {
        let mut e = sky("./sky.hdr");
        e.other_attrs = attrs(names);
        bad.push((what, e));
    }
    for (what, e) in bad {
        refused(m.add_environment(e.clone()), what);
        refused(m.environment_mut(kept).unwrap().set_data(e), what);
        assert_eq!(m.environments().count(), 1, "{what}");
        assert_eq!(*m.environment(kept).unwrap().data(), held, "{what}");
    }
    refused(
        m.environment_mut(kept).unwrap().set_name("a\u{1}"),
        "a name",
    );
    assert_eq!(*m.environment(kept).unwrap().data(), held);

    // Every form of a good path keeps its image.
    for path in ["b.hdr", "./c.hdr", "in/d.hdr"] {
        m.add_environment(sky(path)).unwrap();
    }
    let mut e = sky("environments/Whole/e.hdr");
    e.name = "Whole".into();
    m.add_environment(e).unwrap();
    m.add_environment(Environment::default()).unwrap();
    let back = written(&m, Release::R2027);
    let images: Vec<usize> = back
        .environments()
        .map(|e| back.environment(e).unwrap().data().hdr.len())
        .collect();
    assert_eq!(images, [4, 4, 4, 4, 4, 0]);
}

fn hatched(path: &str) -> HatchPattern {
    HatchPattern {
        name: "Tiles".into(),
        texture: Some(HatchTexture {
            png: png(),
            path: path.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn a_hatch_texture_the_writer_would_refuse_is_refused() {
    let mut m = Model::new();
    let kept = m.add_hatch_pattern(hatched("./tex.png")).unwrap();
    let held = m.hatch_pattern(kept).unwrap().data().clone();
    for path in [
        "",
        "./",
        "../x.png",
        "/x.png",
        "a\\x.png",
        "HatchPattern.xml",
    ] {
        refused(m.add_hatch_pattern(hatched(path)), path);
        let got = m.hatch_pattern_mut(kept).unwrap().set_data(hatched(path));
        refused(got, path);
        assert_eq!(m.hatch_patterns().count(), 1, "{path}");
        assert_eq!(*m.hatch_pattern(kept).unwrap().data(), held, "{path}");
    }
    m.add_hatch_pattern(hatched("tex.png")).unwrap();
    m.add_hatch_pattern(HatchPattern::default()).unwrap();
    assert_eq!(written(&m, Release::R2027).hatch_patterns().count(), 3);
}

// -------------------------------------- images shared between materials

/// A material that shares an image in another one's folder keeps the image
/// whatever becomes of that material, or of a later one with its name.
#[test]
fn a_shared_image_outlives_the_material_whose_folder_it_was_in() {
    let map = |path: &str, png: Vec<u8>| {
        let mut t = PbrTexture::default();
        (t.path, t.file_name, t.png) = (path.into(), "tex.png".into(), png);
        PbrMaterial {
            enable_normal: true,
            normal: Some(t),
            ..Default::default()
        }
    };
    let grey = Color {
        r: 9,
        g: 9,
        b: 9,
        a: 255,
    };
    let other = [&png()[..], &[0]].concat();
    let mut m = Model::new();
    let wood = m.add_material("Wood", grey).unwrap();
    let user = m.add_material("User", grey).unwrap();
    let mut set = |id, pbr| m.material_mut(id).unwrap().set_pbr(Some(pbr)).unwrap();
    set(wood, map("./tex.png", png()));
    set(user, map("materials/Wood/tex.png", png()));
    let read = written(&m, Release::R2027);
    let named = |m: &Model, name: &str| {
        m.materials()
            .find(|&x| m.material(x).unwrap().name() == name)
    };
    let shared = |m: &Model| {
        let x = m.material(named(m, "User").unwrap()).unwrap();
        x.pbr().unwrap().normal.clone().unwrap()
    };
    assert_eq!(shared(&read).path, "materials/Wood/tex.png");

    for later in ["none", "solid", "textured", "own map"] {
        for rename in [false, true] {
            let what = format!("{later}, renamed {rename}");
            let mut m = read.clone();
            m.remove_material(named(&m, "Wood").unwrap()).unwrap();
            let id = match later {
                "none" => None,
                "textured" => Some(
                    m.add_textured_material("Wood", other.clone(), [1.0, 1.0])
                        .unwrap(),
                ),
                _ => Some(m.add_material("Wood", grey).unwrap()),
            };
            if let Some(id) = id {
                let mut x = m.material_mut(id).unwrap();
                if later == "own map" {
                    x.set_pbr(Some(map("./tex.png", other.clone()))).unwrap();
                }
                if rename {
                    x.set_name("Oak").unwrap();
                }
            }
            for release in [Release::R2025, Release::R2027] {
                let back = written(&m, release);
                assert_eq!(shared(&back).png, png(), "{what}, {release:?}");
                let name = if rename { "Oak" } else { "Wood" };
                let Some(x) = named(&back, name) else {
                    assert_eq!(later, "none");
                    continue;
                };
                let x = back.material(x).unwrap();
                let own = x.pbr().and_then(|p| p.normal.as_ref()).map(|t| &t.png);
                let want = (later == "own map").then_some(&other);
                assert_eq!(own, want, "{what}, {release:?}");
                let image = x.texture().map(|t| t.image().to_vec());
                let want = (later == "textured").then(|| other.clone());
                assert_eq!(image, want, "{what}, {release:?}");
            }
        }
    }
}

// ------------------------------------------------------- procedure results

#[test]
fn a_procedure_does_not_place_an_images_definition() {
    let mut m = Model::new();
    let (image, _) = m
        .add_image(Entities::Root, png(), [10.0, 10.0], Transform::IDENTITY)
        .unwrap();
    let part = m.add_definition("Part", DefinitionKind::Component).unwrap();
    let maker = m
        .add_definition("Maker", DefinitionKind::Component)
        .unwrap();
    let result = |d: DefinitionId| {
        let mut r = ProcedureResult::default();
        r.definition = Some(d);
        r
    };
    let data = |d| {
        let mut p = ProcedureData::default();
        p.name = "proc".into();
        p.results = vec![result(d)];
        p
    };
    refused(m.add_procedure(maker, data(image)), "add_procedure");
    refused(m.add_procedure(image, data(part)), "in an image");
    assert_eq!(m.procedures().count(), 0);
    let id = m.add_procedure(maker, data(part)).unwrap();
    let mut p = m.procedure_mut(id).unwrap();
    refused(p.set_results(vec![result(image)]), "set_results");
    let held = m.procedure(id).unwrap().results();
    assert_eq!(held[0].definition, Some(part));
    // A definition still does not contain itself.
    let e = (m.procedure_mut(id).unwrap())
        .set_results(vec![result(maker)])
        .unwrap_err();
    assert_eq!(e.kind(), ErrorKind::InvalidModel);
    coherent(&m);
}

// --------------------------------------------- anchors no variant describes

/// A text whose anchor names a mesh entity stays when that goes, whatever
/// else goes with it, and goes when a placement on the way there does.
#[test]
fn an_undescribed_anchor_goes_with_its_placement_alone() {
    for nested in [false, true] {
        for described in [false, true] {
            let what = format!("nested {nested}, described {described}");
            let mut m = Model::new();
            let d = m.add_definition("D", DefinitionKind::Component).unwrap();
            let q = m.add_definition("Q", DefinitionKind::Component).unwrap();
            let (inside, below) = (Entities::Definition(d), Entities::Definition(q));
            let e = m.add_edge(inside, [0.0; 3], [10.0, 0.0, 0.0]).unwrap();
            let deep = m.add_edge(below, [0.0; 3], [4.0, 0.0, 0.0]).unwrap();
            let i = m
                .add_instance(Entities::Root, d, Transform::IDENTITY)
                .unwrap();
            let hangs = m.add_instance(inside, q, Transform::IDENTITY).unwrap();
            let mut text = |entity, path: Vec<_>| {
                let anchor = Anchor::EdgeMidpoint { entity, path };
                m.add_text(Entities::Root, "note", anchor, TextData::default())
                    .unwrap()
            };
            text(EntityId::Edge(e), vec![i]);
            let on_deep = text(EntityId::Edge(deep), vec![i, hangs]);
            if !nested {
                m.remove_text(on_deep).unwrap();
                m.remove_instance(hangs).unwrap();
            }
            if !described {
                let mut raw = m.into_raw();
                for t in &mut raw.texts {
                    // A midpoint stores no point.
                    t.anchor.point_m = [1.0, 2.0, 3.0];
                }
                m = Model::from_raw(raw);
                for t in m.texts(Entities::Root) {
                    let anchor = m.text(t).unwrap().anchor();
                    assert!(matches!(anchor, Anchor::Other(_)), "{anchor:?}");
                }
            }
            let texts: Vec<_> = m.texts(Entities::Root).collect();
            let inside = m.definitions().next().map(Entities::Definition).unwrap();
            m.clear(inside).unwrap();
            coherent(&m);
            // The one that hung on the nested placement goes, the other stays.
            assert_eq!(
                m.texts(Entities::Root).collect::<Vec<_>>(),
                texts[..1],
                "{what}"
            );
            let anchor = m.text(texts[0]).unwrap().anchor();
            if described {
                assert_eq!(anchor, Anchor::Point([5.0, 0.0, 0.0]), "{what}");
            } else {
                assert_eq!(anchor, Anchor::None, "{what}");
            }
        }
    }
}

// -------------------------------------------------------------------- cost

fn timed<T>(f: impl FnOnce() -> T) -> (Duration, T) {
    let start = Instant::now();
    let out = f();
    (start.elapsed(), out)
}

/// `count` edges no two of which meet.
fn loose_edges(count: usize) -> Model {
    let mut m = Model::new();
    for i in 0..count {
        let x = i as f64;
        m.add_edge(Entities::Root, [x, 0.0, 0.0], [x, 1.0, 0.0])
            .unwrap();
    }
    m
}

#[test]
fn removing_all_edges_costs_no_more_than_drawing_them() {
    let (draw, mut m) = timed(|| loose_edges(300_000));
    let (remove, _) = timed(|| m.retain_edges(Entities::Root, |_| false).unwrap());
    assert_eq!(m.vertices(Entities::Root).count(), 0);
    coherent(&m);
    assert!(remove < draw * 3, "{remove:?} against {draw:?}");
}

#[test]
fn removing_definitions_in_any_order_is_as_cheap() {
    let raw = |reversed: bool| {
        let mut raw = RawModel::default();
        for k in 1..=200_000usize {
            raw.definitions.push(Definition {
                name: format!("D{k}"),
                kind: DefinitionKind::Group,
                map_index: Some(k),
                ..Default::default()
            });
            raw.definition_links.push((k as u32, k - 1));
            raw.geometry.push(GeometryRun {
                def_index: Some(k),
                ..Default::default()
            });
        }
        if reversed {
            raw.geometry.reverse();
        }
        Model::from_raw(raw)
    };
    let [a, b] = [false, true].map(|reversed| {
        let mut m = raw(reversed);
        let (t, gone) = timed(|| m.remove_unplaced_groups());
        assert_eq!(gone.len(), 200_000);
        coherent(&m);
        t
    });
    assert!(b < a * 4, "{b:?} against {a:?}");
}

/// `count` circles of 24 edges, drawn and not yet curves.
fn circles(count: usize) -> (Model, Vec<(Vec<EdgeId>, CurveArc)>) {
    let mut m = Model::new();
    let mut out = Vec::new();
    for i in 0..count {
        let center = [30.0 * i as f64, 0.0, 0.0];
        let at = |k: usize| {
            let (sin, cos) = (std::f64::consts::TAU * (k % 24) as f64 / 24.0).sin_cos();
            [center[0] + 10.0 * cos, 10.0 * sin, 0.0]
        };
        let edges = (0..24).map(|k| m.add_edge(Entities::Root, at(k), at(k + 1)).unwrap());
        let edges = edges.collect();
        let mut arc = CurveArc::default();
        arc.center = center;
        arc.normal = [0.0, 0.0, 1.0];
        arc.x_axis = [10.0, 0.0, 0.0];
        arc.y_axis = [0.0, 10.0, 0.0];
        arc.radius = 10.0;
        arc.end_rad = std::f64::consts::TAU;
        out.push((edges, arc));
    }
    (m, out)
}

#[test]
fn making_curves_costs_no_more_than_drawing_their_edges() {
    let (draw, (mut m, curves)) = timed(|| circles(12_000));
    let (make, _) = timed(|| {
        for (edges, arc) in curves {
            m.add_curve(Entities::Root, &edges, Some(arc)).unwrap();
        }
    });
    coherent(&m);
    assert!(make < draw * 3, "{make:?} against {draw:?}");
}

/// An edge of a file may name a curve its container does not hold. No curve
/// made later takes it in, the first or a later one, removals between.
#[test]
fn a_new_curve_takes_in_no_edge_that_named_its_place() {
    let (m, curves) = circles(3);
    let mut raw = m.into_raw();
    let mesh = &mut raw.geometry[0].mesh;
    let more = mesh.edges.len();
    for k in 0..3 {
        mesh.edges[more - 1 - k].curve = Some(k as u32);
    }
    let mut m = Model::from_raw(raw);
    let mut made = Vec::new();
    for (edges, arc) in &curves[..2] {
        made.push(
            m.add_curve(Entities::Root, edges, Some(arc.clone()))
                .unwrap(),
        );
    }
    m.remove_curve(made[0]).unwrap();
    m.add_curve(Entities::Root, &curves[0].0, Some(curves[0].1.clone()))
        .unwrap();
    for c in m.curves(Entities::Root).collect::<Vec<_>>() {
        assert_eq!(m.curve(c).unwrap().edges().len(), 24);
    }
    let named = m.as_raw().geometry[0].mesh.edges.iter();
    assert_eq!(named.filter(|e| e.curve == Some(2)).count(), 1);
}

/// A group adds a definition and a placement: a few times the cost of a
/// definition alone, however many the model holds.
#[test]
fn adding_a_group_costs_a_few_definitions_in_a_large_model() {
    const COUNT: usize = 128_000;
    let definitions = || {
        let mut m = Model::new();
        for _ in 0..COUNT {
            m.add_definition("", DefinitionKind::Component).unwrap();
        }
        m
    };
    let groups = || {
        let mut m = Model::new();
        for _ in 0..COUNT {
            m.add_group(Entities::Root, "", Transform::IDENTITY)
                .unwrap();
        }
        m
    };
    // The least of three, taken in turns: other work on the machine only
    // ever adds time.
    let (mut one, mut other) = (Duration::MAX, Duration::MAX);
    for _ in 0..3 {
        one = one.min(timed(definitions).0);
        let (t, m) = timed(groups);
        other = other.min(t);
        assert_eq!(m.definitions().count(), COUNT);
    }
    assert!(other < one * 6, "{other:?} against {one:?}");
}

/// A definition alone costs about the same per call at any size: linear
/// growth is eight times for eight times the calls, quadratic sixty-four.
#[test]
fn adding_definitions_costs_linear_time_in_a_large_model() {
    const SMALL: usize = 16_000;
    const LARGE: usize = 128_000;
    let definitions = |count: usize| {
        timed(|| {
            let mut m = Model::new();
            for _ in 0..count {
                m.add_definition("", DefinitionKind::Component).unwrap();
            }
            m
        })
    };
    // The least of three, taken in turns: other work on the machine only
    // ever adds time.
    let (mut small, mut large) = (Duration::MAX, Duration::MAX);
    for _ in 0..3 {
        let (t, m) = definitions(SMALL);
        small = small.min(t);
        assert_eq!(m.definitions().count(), SMALL);
        let (t, m) = definitions(LARGE);
        large = large.min(t);
        assert_eq!(m.definitions().count(), LARGE);
    }
    assert!(large < small * 24, "{large:?} against {small:?}");
}

#[test]
fn many_groups_and_definitions_are_coherent() {
    let mut m = Model::new();
    for _ in 0..16_000 {
        m.add_group(Entities::Root, "", Transform::IDENTITY)
            .unwrap();
        m.add_definition("", DefinitionKind::Component).unwrap();
    }
    assert_eq!(m.definitions().count(), 32_000);
    coherent(&m);
}

/// The placements each container holds, in order, kept beside the model.
type Held = Vec<(Entities, Vec<InstanceId>)>;

/// The definitions went: their containers, and every placement of them.
fn forget(held: &mut Held, placed: &mut Vec<(InstanceId, DefinitionId)>, gone: &[DefinitionId]) {
    let of_gone = |i: &InstanceId| placed.iter().any(|(x, d)| x == i && gone.contains(d));
    held.retain(|(w, _)| !matches!(w, Entities::Definition(d) if gone.contains(d)));
    for (_, list) in held.iter_mut() {
        list.retain(|i| !of_gone(i));
    }
    placed.retain(|(i, _)| held.iter().any(|(_, list)| list.contains(i)));
}

/// Placements added, moved and removed in any order, definitions going
/// between: every container holds what a list kept beside it holds.
#[test]
fn placements_changed_in_any_order_stay_in_their_containers() {
    let (mut added, mut moved) = (0usize, 0usize);
    for seed in 1..=8u64 {
        let mut state = seed;
        let mut next = |n: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as usize % n
        };
        let mut m = Model::new();
        let mut held: Held = vec![(Entities::Root, Vec::new())];
        let mut placed: Vec<(InstanceId, DefinitionId)> = Vec::new();
        for step in 0..600 {
            let within = held[next(held.len())].0;
            let definitions: Vec<_> = m.definitions().collect();
            let at = |held: &mut Held, w: Entities| held.iter().position(|(x, _)| *x == w).unwrap();
            match next(16) {
                0..=3 => {
                    let (d, i) = m.add_group(within, "", Transform::IDENTITY).unwrap();
                    let k = at(&mut held, within);
                    held[k].1.push(i);
                    held.push((Entities::Definition(d), Vec::new()));
                    placed.push((i, d));
                }
                4..=6 if !definitions.is_empty() => {
                    let d = definitions[next(definitions.len())];
                    // Refused where it would contain itself.
                    if let Ok(i) = m.add_instance(within, d, Transform::IDENTITY) {
                        added += 1;
                        let k = at(&mut held, within);
                        held[k].1.push(i);
                        placed.push((i, d));
                    }
                }
                7 => {
                    let d = m.add_definition("", DefinitionKind::Component).unwrap();
                    held.push((Entities::Definition(d), Vec::new()));
                }
                8..=11 if !placed.is_empty() => {
                    let i = placed[next(placed.len())].0;
                    let from = held.iter().position(|(_, l)| l.contains(&i)).unwrap();
                    let accepted = m.move_instance(i, within).is_ok();
                    if accepted {
                        moved += 1;
                    }
                    if accepted && held[from].0 != within {
                        held[from].1.retain(|&x| x != i);
                        let k = at(&mut held, within);
                        held[k].1.push(i);
                    }
                }
                12..=13 if !placed.is_empty() => {
                    let i = placed.remove(next(placed.len())).0;
                    m.remove_instance(i).unwrap();
                    for (_, list) in &mut held {
                        list.retain(|&x| x != i);
                    }
                }
                14 if !definitions.is_empty() => {
                    let d = definitions[next(definitions.len())];
                    m.remove_definition(d).unwrap();
                    forget(&mut held, &mut placed, &[d]);
                }
                15 if next(4) == 0 => {
                    let gone = m.remove_unplaced_groups();
                    forget(&mut held, &mut placed, &gone);
                }
                _ => continue,
            }
            coherent(&m);
            let what = format!("seed {seed}, step {step}");
            assert_eq!(m.definitions().count(), held.len() - 1, "{what}");
            for (w, list) in &held {
                let got: Vec<_> = m.instances(*w).collect();
                assert_eq!(&got, list, "{what}, {w:?}");
                for &i in list {
                    assert_eq!(m.entities_of(EntityId::Instance(i)), Some(*w), "{what}");
                }
            }
            for &(i, d) in &placed {
                assert_eq!(m.instance(i).unwrap().definition(), Some(d), "{what}");
            }
        }
        // A recount from the lists alone finds as many in each.
        let fresh = Model::from_raw(m.as_raw().clone());
        let count = |m: &Model| -> Vec<usize> {
            std::iter::once(Entities::Root)
                .chain(m.definitions().map(Entities::Definition))
                .map(|w| m.instances(w).count())
                .collect()
        };
        assert_eq!(count(&fresh), count(&m), "seed {seed}");
        assert!(count(&m).iter().sum::<usize>() > 0, "seed {seed}");
    }
    assert!(added > 0, "no add_instance succeeded");
    assert!(moved > 0, "no move_instance succeeded");
}

/// The names and keys given to new definitions are those a look at the
/// whole model gives, whatever was renamed or removed before.
#[test]
fn new_definitions_are_named_and_keyed_as_by_a_look_at_all() {
    let mut m = Model::new();
    let name = |m: &Model, d| m.definition(d).unwrap().name().to_owned();
    let key = |m: &Model| m.as_raw().definitions.last().unwrap().map_index;
    let group = |m: &mut Model| {
        m.add_group(Entities::Root, "", Transform::IDENTITY)
            .unwrap()
            .0
    };
    let part = |m: &mut Model, n: &str| m.add_definition(n, DefinitionKind::Component).unwrap();
    let (a, b, c) = (group(&mut m), group(&mut m), group(&mut m));
    assert_eq!(
        [a, b, c].map(|d| name(&m, d)),
        ["Group#1", "Group#2", "Group#3"]
    );
    assert_eq!(key(&m), Some(3));
    m.definition_mut(b).unwrap().set_name("Group").unwrap();
    let d = group(&mut m);
    assert_eq!(name(&m, d), "Group#2");
    m.definition_mut(a).unwrap().set_name("Group#4").unwrap();
    let e = group(&mut m);
    assert_eq!(name(&m, e), "Group#1");
    let f = group(&mut m);
    assert_eq!((name(&m, f), key(&m)), ("Group#5".into(), Some(6)));
    m.remove_definition(f).unwrap();
    m.remove_definition(e).unwrap();
    let g = group(&mut m);
    assert_eq!((name(&m, g), key(&m)), ("Group#1".into(), Some(5)));
    let parts = ["", "", "X", "X", "Component#2", ""].map(|n| part(&mut m, n));
    assert_eq!(
        parts.map(|d| name(&m, d)),
        [
            "Component",
            "Component#1",
            "X",
            "X#1",
            "Component#2",
            "Component#3"
        ]
    );
    coherent(&m);
    let fresh = Model::from_raw(m.as_raw().clone());
    for (was, now) in m.definitions().zip(fresh.definitions()) {
        assert_eq!(name(&m, was), name(&fresh, now));
    }
}

/// A quarter circle about `center` in the root, its arc's radius `by`
/// times the length of its x axis.
fn quarter(m: &mut Model, center: [f64; 3], by: f64) {
    const R: f64 = 39.37;
    let on = |k: usize| {
        let (s, c) = (std::f64::consts::FRAC_PI_2 * k as f64 / 12.0).sin_cos();
        [center[0] + R * c, center[1] + R * s, center[2]]
    };
    let edges: Vec<EdgeId> = (0..12)
        .map(|k| m.add_edge(Entities::Root, on(k), on(k + 1)).unwrap())
        .collect();
    let mut arc = CurveArc::default();
    arc.center = center;
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [R, 0.0, 0.0];
    arc.y_axis = [0.0, R, 0.0];
    arc.radius = by * R;
    arc.end_rad = std::f64::consts::FRAC_PI_2;
    m.add_curve(Entities::Root, &edges, Some(arc)).unwrap();
}

/// The stream container stores no arc radius, so a radius that is not the
/// length of the arc's x axis is left out, with one note that counts the
/// arcs.
#[test]
fn a_stream_write_notes_the_arc_radii_it_leaves_out() {
    let mut m = Model::new();
    quarter(&mut m, [0.0, 0.0, 0.0], 1.1);
    quarter(&mut m, [0.0, 0.0, 100.0], 0.9);
    quarter(&mut m, [0.0, 0.0, 200.0], 1.0);
    let want = "2 arcs have a radius that is not the length of their x axis; a \
                stream-container file stores no radius, and it is left out";
    let count = |release: Release| {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(0, 0));
        let written = m.to_bytes(&options).unwrap();
        let notes: Vec<String> = written.notes.iter().map(|n| n.to_string()).collect();
        (notes.iter().filter(|n| *n == want).count(), notes)
    };
    let (found, notes) = count(Release::R2017);
    assert_eq!(found, 1, "{notes:?}");
    let (found, notes) = count(Release::LATEST);
    assert_eq!(found, 0, "the archive stores the radius: {notes:?}");
}

/// A procedure of a definition the model does not hold is refused, checked
/// or not.
#[test]
fn a_procedure_of_no_definition_is_refused() {
    let mut m = Model::new();
    let d = m.add_definition("D", DefinitionKind::Component).unwrap();
    m.add_procedure(d, ProcedureData::default()).unwrap();
    let mut raw = m.into_raw();
    raw.features.procedures[0].definition = 7;
    let m = Model::from_raw(raw);
    let options = WriteOptions::new().release(Release::LATEST);
    for options in [options.clone(), options.unchecked()] {
        let e = m.to_bytes(&options).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidModel, "{e}");
    }
}
