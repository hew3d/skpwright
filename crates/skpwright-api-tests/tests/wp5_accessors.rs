//! Accessors of mesh elements, curves, the container lists, annotations,
//! scenes, styles, fonts, watermarks, classifications, attribute
//! dictionaries, the post-2017 kinds and the model-wide settings, plus
//! `uv_map` and `effective_material`, on committed files whose content is
//! known from the corpus READMEs.

use std::path::PathBuf;

use skpwright::{
    Anchor, Animation, Axes, Camera, Color, Crs, CurrentStyle, CurveArc, DefinitionKind,
    DimensionDefaults, Entities, EntityId, ErrorKind, FaceId, FaceTexture, GeoLocation, Leader,
    MatchPhoto, Model, OwnerId, PageExtras, ProcedureKind, ProcedureResult, RenderHatch,
    RenderingOptions, SceneProperties, ShadowInfo, Side, Strokes, StyleItem, TextDefaults,
    Transform, Units, UvMap, Watermark,
};

const METER: f64 = 39.37007874015748;

fn corpus_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn read(rel: &str) -> Model {
    Model::read(corpus_root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn corpus_models() -> Vec<(String, Model)> {
    fn gather(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                gather(&path, out);
            } else if path.extension().is_some_and(|e| e == "skp") {
                out.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    gather(&corpus_root(), &mut paths);
    paths.sort();
    let models: Vec<_> = paths
        .iter()
        .filter_map(|p| {
            let name = p.strip_prefix(corpus_root()).unwrap().display().to_string();
            Model::read(p).ok().map(|m| (name, m))
        })
        .collect();
    assert!(models.len() > 100, "{}", models.len());
    models
}

fn containers(m: &Model) -> Vec<Entities> {
    std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6
}

fn near3(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| near(*x, y))
}

/// The unnormalized Newell sum of a ring: twice its area vector.
fn newell(p: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0; 3];
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

// mesh elements

#[test]
fn a_box_has_8_vertices_12_edges_and_6_faces() {
    for rel in ["2017/blank-template-box.skp", "2026/box.skp"] {
        let m = read(rel);
        let boxed = containers(&m)
            .into_iter()
            .find(|&c| m.faces(c).count() == 6)
            .unwrap_or_else(|| panic!("{rel}: no container of six faces"));
        assert_eq!(m.vertices(boxed).count(), 8, "{rel}");
        assert_eq!(m.edges(boxed).count(), 12, "{rel}");
        for v in m.vertices(boxed) {
            let p = m.point(v).unwrap();
            assert_eq!(m.vertex(v).unwrap().point(), p, "{rel}");
            let _: u32 = m.vertex(v).unwrap().persistent_id();
            assert!(
                p.iter().all(|&x| near(x, 0.0) || near(x.abs(), METER)),
                "{rel}: {p:?}"
            );
            assert_eq!(m.entities_of(EntityId::Vertex(v)), Some(boxed));
        }
        for f in m.faces(boxed) {
            let face = m.face(f).unwrap();
            assert_eq!(face.outer().len(), 4, "{rel}");
            assert_eq!(face.holes().count(), 0, "{rel}");
            assert!(near(dot(face.normal(), face.normal()), 1.0), "{rel}");
        }
    }
}

#[test]
fn every_mesh_element_of_every_committed_file_is_consistent() {
    let mut holes = 0;
    for (name, m) in corpus_models() {
        let materials: Vec<_> = m.materials().collect();
        let layers: Vec<_> = m.layers().collect();
        for c in containers(&m) {
            let image = matches!(c, Entities::Definition(d)
                if m.definition(d).unwrap().kind() == DefinitionKind::Image);
            let vertices: std::collections::HashSet<_> = m.vertices(c).collect();
            let mut joined = std::collections::HashSet::new();
            for e in m.edges(c) {
                let edge = m.edge(e).unwrap();
                let [a, b] = edge.ends();
                assert!(vertices.contains(&a) && vertices.contains(&b), "{name}");
                joined.insert((a, b));
                joined.insert((b, a));
                let _: u32 = edge.persistent_id();
                let _: (bool, bool, bool, bool, bool) = (
                    edge.soft(),
                    edge.smooth(),
                    edge.hidden(),
                    edge.casts_shadows(),
                    edge.receives_shadows(),
                );
                assert!(layers.contains(&edge.layer()), "{name}");
                assert!(edge.material().is_none_or(|x| materials.contains(&x)));
                if let Some(curve) = edge.curve() {
                    assert!(m.curve(curve).unwrap().edges().contains(&e), "{name}");
                }
                assert_eq!(m.entities_of(EntityId::Edge(e)), Some(c), "{name}");
            }
            for f in m.faces(c) {
                let face = m.face(f).unwrap();
                let _: u32 = face.persistent_id();
                let _: (bool, bool, bool) =
                    (face.hidden(), face.casts_shadows(), face.receives_shadows());
                assert!(layers.contains(&face.layer()), "{name}");
                for mat in [face.front_material(), face.back_material()]
                    .into_iter()
                    .flatten()
                {
                    assert!(materials.contains(&mat), "{name}");
                }
                let _: Option<&FaceTexture> = face.texture();
                let normal = face.normal();
                for (i, ring) in std::iter::once(face.outer())
                    .chain(face.holes())
                    .enumerate()
                {
                    holes += usize::from(i > 0);
                    let ids: Vec<_> = ring.vertices().collect();
                    let points: Vec<_> = ring.points().collect();
                    assert_eq!(ids.len(), ring.len(), "{name}");
                    assert_eq!(
                        points,
                        ids.iter().map(|&v| m.point(v).unwrap()).collect::<Vec<_>>(),
                        "{name}"
                    );
                    for (j, &a) in ids.iter().enumerate() {
                        let b = ids[(j + 1) % ids.len()];
                        assert!(
                            image || joined.contains(&(a, b)),
                            "{name}: a side with no edge"
                        );
                    }
                    let sum = newell(&points);
                    // the outer loop runs counter-clockwise, a hole clockwise
                    let along = dot(sum, normal);
                    let wound = if i == 0 {
                        along >= -1e-6
                    } else {
                        along <= 1e-6
                    };
                    assert!(wound, "{name}: loop {i} of {f:?}");
                }
                assert_eq!(m.entities_of(EntityId::Face(f)), Some(c), "{name}");
            }
            for k in m.curves(c) {
                let curve = m.curve(k).unwrap();
                let _: (u32, Option<CurveArc>) = (curve.persistent_id(), curve.arc());
                for e in curve.edges() {
                    assert_eq!(m.edge(e).unwrap().curve(), Some(k), "{name}");
                }
                assert_eq!(m.entities_of(EntityId::Curve(k)), Some(c), "{name}");
            }
        }
    }
    assert!(holes > 0);
}

#[test]
fn a_face_with_a_hole_has_one_inner_loop() {
    let m = read("2017/face-with-hole.skp");
    assert!(containers(&m).into_iter().any(|c| m.faces(c).any(|f| m
        .face(f)
        .unwrap()
        .holes()
        .count()
        == 1)));
}

#[test]
fn a_hidden_edge_and_a_hidden_face_are_reported() {
    let m = read("2017/hidden-entities.skp");
    let cs = containers(&m);
    let edges = cs
        .iter()
        .flat_map(|&c| m.edges(c))
        .filter(|&e| m.edge(e).unwrap().hidden())
        .count();
    let faces = cs
        .iter()
        .flat_map(|&c| m.faces(c))
        .filter(|&f| m.face(f).unwrap().hidden())
        .count();
    assert!(edges >= 1 && faces >= 1, "{edges} {faces}");
}

// curves

#[test]
fn an_arc_is_in_inches() {
    let m = read("2017/arc.skp");
    let arcs: Vec<CurveArc> = containers(&m)
        .into_iter()
        .flat_map(|c| m.curves(c))
        .filter_map(|k| m.curve(k).unwrap().arc())
        .collect();
    assert!(
        arcs.iter().any(|a| near(a.radius, 0.5 * METER)
            && near(dot(a.x_axis, a.x_axis), a.radius * a.radius)
            && near(dot(a.y_axis, a.y_axis), a.radius * a.radius)
            && near(dot(a.normal, a.normal), 1.0)),
        "{arcs:?}"
    );
    for a in arcs {
        let _: ([f64; 3], f64, f64) = (a.center, a.start_rad, a.end_rad);
    }
    let freehand = read("2017/curve.skp");
    assert!(containers(&freehand)
        .into_iter()
        .flat_map(|c| freehand.curves(c))
        .any(|k| freehand.curve(k).unwrap().arc().is_none()));
}

// container lists

#[test]
fn section_planes_and_the_active_one() {
    let m = read("2017/section-plane-deactivated.skp");
    let planes: Vec<_> = m.section_planes(Entities::Root).collect();
    assert_eq!(planes.len(), 2);
    let active = m.active_section_plane(Entities::Root).unwrap();
    assert_eq!(active, planes[1]);
    for &p in &planes {
        let r = m.section_plane(p).unwrap();
        let [a, b, c, _d] = r.plane();
        assert!(near(a * a + b * b + c * c, 1.0));
        let _: (u32, &str, &str) = (r.persistent_id(), r.name(), r.symbol());
        let _ = (r.hatch(), r.hidden(), r.layer(), r.material());
        let _: (bool, bool) = (r.casts_shadows(), r.receives_shadows());
        assert_eq!(
            m.entities_of(EntityId::SectionPlane(p)),
            Some(Entities::Root)
        );
    }
}

#[test]
fn a_guide_point_and_a_guide_in_inches() {
    let m = read("2017/construction-point.skp");
    let points: Vec<_> = m.guide_points(Entities::Root).collect();
    assert_eq!(points.len(), 1);
    let p = m.guide_point(points[0]).unwrap();
    assert!(
        near3(p.point(), [METER, 2.0 * METER, 3.0 * METER]),
        "{:?}",
        p.point()
    );
    let _: ([f64; 3], u32) = (p.anchor(), p.persistent_id());
    let _ = (p.hidden(), p.layer(), p.material());
    let _: (bool, bool) = (p.casts_shadows(), p.receives_shadows());

    let m = read("2017/guide.skp");
    let guides: Vec<_> = m.guides(Entities::Root).collect();
    assert_eq!(guides.len(), 1);
    let g = m.guide(guides[0]).unwrap();
    assert!(near(dot(g.direction(), g.direction()), 1.0));
    let [lo, hi] = g.bounds();
    assert!(lo <= -1e29 && hi >= 1e29, "{lo} {hi}");
    let _: ([f64; 3], u16, u32) = (g.point(), g.stipple(), g.persistent_id());
    let _ = (g.hidden(), g.layer(), g.material());
    let _: (bool, bool) = (g.casts_shadows(), g.receives_shadows());
    assert_eq!(
        m.entities_of(EntityId::Guide(guides[0])),
        Some(Entities::Root)
    );
}

#[test]
fn a_polyline_of_eight_points() {
    let m = read("2017/polyline3d.skp");
    let lines: Vec<_> = m.polylines(Entities::Root).collect();
    assert_eq!(lines.len(), 1);
    let line = m.polyline(lines[0]).unwrap();
    assert_eq!(line.points().len(), 8);
    let _ = (line.persistent_id(), line.hidden(), line.layer());
    let _ = (
        line.material(),
        line.casts_shadows(),
        line.receives_shadows(),
    );
}

// annotations

#[test]
fn a_leader_text_and_a_screen_text() {
    let m = read("2017/text.skp");
    let texts: Vec<_> = m.texts(Entities::Root).collect();
    assert_eq!(texts.len(), 2);
    let mut leaders = Vec::new();
    for id in texts {
        let t = m.text(id).unwrap();
        let _: skpwright::TextData = t.data().clone();
        assert!(!t.content().is_empty());
        let _: ([f64; 2], [f64; 3], u32) = (t.screen_position(), t.leader_offset(), t.arrow());
        let _: ([f64; 3], bool, u32) = (t.view_direction(), t.leader_hidden(), t.persistent_id());
        let _ = (t.font(), t.hidden(), t.layer(), t.material());
        let _: (bool, bool) = (t.casts_shadows(), t.receives_shadows());
        let _: Anchor = t.anchor();
        let _: Leader = t.leader();
        leaders.push(t.anchor() == Anchor::None);
        assert_eq!(m.entities_of(EntityId::Text(id)), Some(Entities::Root));
    }
    assert!(leaders.contains(&false), "one text is anchored");
}

#[test]
fn two_linear_dimensions() {
    let m = read("2017/dimension.skp");
    let ids: Vec<_> = m.dimensions(Entities::Root).collect();
    assert_eq!(ids.len(), 2);
    for id in ids {
        let d = m.dimension(id).unwrap();
        let _: skpwright::DimensionData = d.data().clone();
        assert_ne!(d.start(), Anchor::None);
        assert_ne!(d.end(), Anchor::None);
        assert!(d.offset() != 0.0);
        let _: (&str, [f64; 3], [f64; 3]) = (d.text_override(), d.normal(), d.x_axis());
        let _: (u32, bool, u32, u32) = (d.text_position(), d.aligned(), d.arrow(), d.variant());
        let _ = (
            d.persistent_id(),
            d.font(),
            d.hidden(),
            d.layer(),
            d.material(),
        );
        let _: (bool, bool) = (d.casts_shadows(), d.receives_shadows());
        assert_eq!(m.entities_of(EntityId::Dimension(id)), Some(Entities::Root));
    }
}

#[test]
fn radial_dimensions_name_their_edge() {
    for (rel, diameter) in [
        ("2017/dimension-radial.skp", true),
        ("2017/dimension-radius-arc.skp", false),
    ] {
        let m = read(rel);
        let ids: Vec<_> = m.radial_dimensions(Entities::Root).collect();
        assert_eq!(ids.len(), 1, "{rel}");
        let d = m.radial_dimension(ids[0]).unwrap();
        let _: skpwright::RadialDimensionData = d.data().clone();
        assert_eq!(d.diameter(), diameter, "{rel}");
        let edge = d.edge().unwrap_or_else(|| panic!("{rel}: no edge"));
        let curve = m.edge(edge).unwrap().curve().unwrap();
        assert!(m.curve(curve).unwrap().arc().is_some(), "{rel}");
        let _: Option<CurveArc> = d.arc();
        let _: ([f64; 2], &str, bool) = (d.leader(), d.text_override(), d.aligned());
        let _: (u32, u32) = (d.arrow(), d.persistent_id());
        let _ = (d.font(), d.hidden(), d.layer(), d.material());
        let _: (bool, bool) = (d.casts_shadows(), d.receives_shadows());
        assert_eq!(
            m.entities_of(EntityId::RadialDimension(ids[0])),
            Some(Entities::Root)
        );
    }
}

// scenes, styles, fonts

#[test]
fn two_scenes_and_their_parts() {
    let m = read("2017/two-scenes.skp");
    let scenes: Vec<_> = m.scenes().collect();
    assert_eq!(scenes.len(), 2);
    for id in scenes {
        let s = m.scene(id).unwrap();
        assert!(!s.name().is_empty());
        assert!(s.saved().has(SceneProperties::CAMERA));
        let camera: Camera = s.camera().unwrap();
        assert!(camera.fov_deg > 0.0);
        let _: Option<&RenderingOptions> = s.rendering();
        let _: Option<&ShadowInfo> = s.shadows();
        let _: Option<Axes> = s.axes();
        let _: (&str, bool) = (s.description(), s.in_animation());
        let _: Vec<EntityId> = s.hidden_entities();
        let _: (usize, usize) = (s.active_section_planes().len(), s.hidden_layers().len());
        let _: (Option<&[u8]>, Option<&MatchPhoto>) = (s.thumbnail(), s.match_photo());
        let _: Option<PageExtras> = s.page_extras();
        let _: (Option<skpwright::EnvironmentId>, bool) = (s.environment(), s.saves_environment());
        if let Some(style) = s.style() {
            assert_eq!(m.style(style).unwrap().name(), s.style_name());
        }
    }
}

#[test]
fn scene_properties_and_a_scene_with_no_camera() {
    let m = read("2017/scene-properties.skp");
    let s = m.scene(m.scenes().next().unwrap()).unwrap();
    assert_eq!(s.description(), "Front view");
    assert!(!s.saved().has(SceneProperties::HIDDEN_GEOMETRY));

    let m = read("2017/scene-no-camera.skp");
    let s = m.scene(m.scenes().next().unwrap()).unwrap();
    assert!(!s.saved().has(SceneProperties::CAMERA));
    assert_eq!(s.camera(), None);

    let m = read("2017/match-photo.skp");
    assert!(m
        .scenes()
        .any(|s| m.scene(s).unwrap().match_photo().is_some()));
}

#[test]
fn styles_of_a_sketchy_edge_file() {
    let m = read("2017/style-sketchy.skp");
    let active = m.active_style().unwrap();
    assert!(m.styles().any(|s| s == active));
    let s = m.style(active).unwrap();
    let strokes: &Strokes = s.strokes().unwrap();
    assert_eq!(strokes.images.len(), 15);
    let _: (&str, &str, &str) = (s.name(), s.description(), s.guid());
    let _: (&RenderingOptions, &[Watermark], &[StyleItem]) =
        (s.settings(), s.watermarks(), s.items());
}

#[test]
fn fonts_are_in_inches() {
    let m = read("2017/text-font-height-3in.skp");
    let fonts: Vec<_> = m.fonts().collect();
    assert!(fonts.iter().any(|&f| {
        let font = m.font(f).unwrap();
        font.model_height() && near(font.height(), 3.0)
    }));
    for f in fonts {
        let font = m.font(f).unwrap();
        let _: (&str, bool, bool, u32) =
            (font.family(), font.bold(), font.italic(), font.size_pt());
        let _ = font.data();
    }
}

#[test]
fn watermarks_and_classifications_iterate() {
    for (name, m) in corpus_models() {
        for w in m.watermarks() {
            let r = m.watermark(w).unwrap();
            assert_eq!(r.name(), r.data().name, "{name}");
        }
        for c in m.classifications() {
            let r = m.classification(c).unwrap();
            assert_eq!(r.name(), r.data().name, "{name}");
        }
    }
}

// attribute dictionaries

#[test]
fn nested_dictionaries_of_the_model_a_face_and_a_material() {
    for rel in ["2017/attr-nested.skp", "2027/attr-nested.skp"] {
        let m = read(rel);
        let model = m.attributes(OwnerId::Model);
        let outer = model.iter().find(|d| d.name == "outer").unwrap();
        let inner = &outer.children[0];
        assert_eq!(inner.name, "inner", "{rel}");
        assert_eq!(inner.children[0].name, "leaf", "{rel}");

        let mat = m
            .materials()
            .find(|&x| m.material(x).unwrap().name() == "attr-mat")
            .unwrap();
        let of_material = m.attributes(OwnerId::from(mat));
        assert!(of_material.iter().any(|d| d.name == "outer"), "{rel}");

        let painted = containers(&m)
            .into_iter()
            .flat_map(|c| m.faces(c))
            .find(|&f| m.face(f).unwrap().front_material() == Some(mat))
            .unwrap();
        for owner in [
            OwnerId::Face(painted),
            OwnerId::from(painted),
            OwnerId::from(EntityId::Face(painted)),
        ] {
            assert!(
                m.attributes(owner).iter().any(|d| d.name == "outer"),
                "{rel}"
            );
        }
    }
}

#[test]
fn each_owner_variant_can_be_asked() {
    let m = read("2017/feature-pack.skp");
    let mut owners = vec![
        OwnerId::Model,
        OwnerId::RenderingOptions,
        OwnerId::CurrentStyle,
        OwnerId::Axes,
        OwnerId::ShadowInfo,
        OwnerId::LineStyle(0),
        OwnerId::Materials,
        OwnerId::Layers,
        OwnerId::Definitions,
        OwnerId::Scenes,
        OwnerId::Styles,
        OwnerId::LineStyles,
        OwnerId::HatchPatterns,
        OwnerId::Environments,
    ];
    for s in m.scenes() {
        owners.extend([
            OwnerId::Scene(s),
            OwnerId::SceneRendering(s),
            OwnerId::SceneShadowInfo(s),
            OwnerId::SceneAxes(s),
        ]);
    }
    owners.extend(m.definitions().map(OwnerId::Definition));
    owners.extend(m.definitions().map(OwnerId::from));
    owners.extend(m.layers().map(OwnerId::Layer));
    owners.extend(m.layers().map(OwnerId::from));
    owners.extend(m.layer_folders().map(OwnerId::LayerFolder));
    owners.extend(m.styles().map(OwnerId::Style));
    owners.extend(m.hatch_patterns().map(OwnerId::HatchPattern));
    for c in containers(&m) {
        owners.extend(m.instances(c).map(OwnerId::Instance));
        owners.extend(m.images(c).map(OwnerId::Image));
        owners.extend(m.curves(c).map(OwnerId::Curve));
        owners.extend(m.vertices(c).map(OwnerId::Vertex));
        owners.extend(m.edges(c).map(OwnerId::Edge));
        owners.extend(m.section_planes(c).map(OwnerId::SectionPlane));
        owners.extend(m.guide_points(c).map(OwnerId::GuidePoint));
        owners.extend(m.polylines(c).map(OwnerId::Polyline));
        owners.extend(m.guides(c).map(OwnerId::Guide));
        owners.extend(m.texts(c).map(OwnerId::Text));
        owners.extend(m.dimensions(c).map(OwnerId::Dimension));
        owners.extend(m.radial_dimensions(c).map(OwnerId::RadialDimension));
    }
    for owner in owners {
        let _ = m.attributes(owner);
    }
}

// post-2017 kinds

#[test]
fn layer_folders_line_styles_and_hatch_patterns() {
    let m = read("2027/f-layer-folder.skp");
    let folders: Vec<_> = m.layer_folders().collect();
    assert!(!folders.is_empty());
    assert!(m.layers().any(|l| m.layer(l).unwrap().folder().is_some()));

    let m = read("2027/f-layer-linestyle.skp");
    assert!(m
        .layers()
        .any(|l| m.layer(l).unwrap().line_style().is_some()));

    let m = read("2027/f-layer-pagebehavior.skp");
    assert!(m.layers().any(|l| m.layer(l).unwrap().page_behavior() != 0));

    let m = read("2027/f-material-hatch.skp");
    let hatches: Vec<_> = m.hatch_patterns().collect();
    assert!(!hatches.is_empty());
    let used = m
        .materials()
        .find_map(|x| m.material(x).unwrap().hatch())
        .unwrap();
    assert!(hatches.contains(&used));
    let pattern = m.hatch_pattern(used).unwrap();
    assert_eq!(pattern.name(), pattern.data().name);

    let m = read("2027/f-section-hatch.skp");
    assert!(containers(&m)
        .into_iter()
        .flat_map(|c| m.section_planes(c))
        .any(|p| m.section_plane(p).unwrap().hatch().is_some()));

    let m = read("2027/f-material-pbr.skp");
    assert!(m
        .materials()
        .any(|x| m.material(x).unwrap().pbr().is_some()));
}

#[test]
fn environments_crs_snaps_and_procedures() {
    let m = read("2027/g-env.skp");
    let ids: Vec<_> = m.environments().collect();
    assert!(!ids.is_empty());
    let e = m.environment(ids[0]).unwrap();
    assert_eq!(e.name(), e.data().name);
    let _ = m.current_environment();

    let m = read("2027/g-page-env.skp");
    assert!(m
        .scenes()
        .any(|s| m.scene(s).unwrap().environment().is_some()));

    let m = read("2027/g-crs.skp");
    let _: &Crs = m.coordinate_reference().unwrap();

    let m = read("2027/h-snap.skp");
    let snaps: Vec<_> = m.snaps().collect();
    assert!(!snaps.is_empty());
    for id in snaps {
        let s = m.snap(id).unwrap();
        let _ = (s.definition(), s.persistent_id(), s.kind());
        let _: ([f64; 3], [f64; 3]) = (s.position(), s.normal());
        let _: ([f64; 3], [f64; 3]) = (s.third_axis(), s.x_axis());
        let _ = s.data();
    }

    let m = read("2027/proc-solid-union.skp");
    let procedures: Vec<_> = m.procedures().collect();
    assert!(!procedures.is_empty());
    for id in procedures {
        let p = m.procedure(id).unwrap();
        let _: Option<skpwright::DefinitionId> = p.definition();
        let _: (&str, u32, u32, &str) = (p.name(), p.version(), p.flags(), p.parameters());
        let results: Vec<ProcedureResult> = p.results();
        for r in results {
            let _: (Transform, bool, bool) = (r.transform, r.is_group, r.hidden);
            let _: (bool, bool, bool) = (r.casts_shadows, r.receives_shadows, r.locked);
            let _ = (r.definition, r.material, r.layer, r.guid);
        }
        let _ = p.data();
    }
    let kinds: &[ProcedureKind] = m.procedure_kinds();
    assert!(!kinds.is_empty());
}

#[test]
fn guide_stipple_and_render_hatch() {
    let m = read("2027/j-guide-stipple.skp");
    assert!(containers(&m)
        .into_iter()
        .flat_map(|c| m.guides(c))
        .next()
        .is_some());
    let m = read("2027/g-render-hatch.skp");
    let _: &RenderHatch = m.render_hatch().unwrap();
    let _: Option<&CurrentStyle> = m.current_style();
}

// model-wide settings

#[test]
fn settings_of_the_document() {
    let m = read("2017/units-engineering.skp");
    let units: &Units = m.units();
    assert_eq!(units.length_format, 2);

    let m = read("2017/animation.skp");
    let animation: &Animation = m.animation();
    assert_eq!(animation.transition_s, 5.0);

    let m = read("2017/render-aa-off.skp");
    assert_eq!(m.anti_aliased_textures(), Some(false));

    let m = read("2017/box.skp");
    let camera: Camera = m.camera().unwrap();
    assert!(dot(camera.up, camera.up) > 0.0);
    let _: &RenderingOptions = m.rendering().unwrap();
    let _: &ShadowInfo = m.shadows().unwrap();
    let _: Option<Axes> = m.axes();
    let _ = (m.selected_scene(), m.current_material());
    let _ = (m.current_environment(), m.current_style(), m.render_hatch());
}

#[test]
fn the_geo_location_of_a_file_that_has_one() {
    let m = read("2017/geo-located.skp");
    let g: GeoLocation = m.geo_location().unwrap();
    assert!(near(g.latitude, 41.5), "{}", g.latitude);
    assert!(near(g.longitude, -100.25), "{}", g.longitude);
    assert!(g.uses_georeferencing);
    let _: (f64, [f64; 2]) = (g.north_angle, g.model_translation);
    assert_eq!(Model::new().geo_location(), None);
}

#[test]
fn text_and_dimension_defaults_colors() {
    let color = |r, g, b| {
        let c: Color = Color::new(r, g, b, 255);
        (c.r, c.g, c.b)
    };
    let rgb = |c: Color| (c.r, c.g, c.b);

    let m = read("2017/text-defaults.skp");
    let t: TextDefaults = m.text_defaults().unwrap();
    assert_eq!(rgb(t.leader_text_color), color(101, 67, 32));
    let _: (u32, u32) = (t.arrow, t.leader);
    for font in [t.font, t.screen_font].into_iter().flatten() {
        assert!(m.font(font).is_some());
    }

    let m = read("2017/text-screen-color.skp");
    assert_eq!(
        rgb(m.text_defaults().unwrap().screen_text_color),
        color(18, 52, 86)
    );

    let m = read("2017/dimension-color.skp");
    let d: DimensionDefaults = m.dimension_defaults().unwrap();
    assert_eq!(rgb(d.color), color(18, 52, 86));
    assert!(d.font.is_none_or(|f| m.font(f).is_some()));

    let m = read("2017/dimension-arrow-none.skp");
    assert_eq!(m.dimension_defaults().unwrap().arrow, 0);
}

// uv_map

#[test]
fn an_unpositioned_texture_maps_by_distance_over_its_size() {
    // the quad is painted on its back; either side is checked where painted
    let m = read("2017/uv-quad.skp");
    let mut checked = 0;
    for c in containers(&m) {
        for f in m.faces(c) {
            let face = m.face(f).unwrap();
            for (side, other, painted) in [
                (Side::Front, Side::Back, face.front_material()),
                (Side::Back, Side::Front, face.back_material()),
            ] {
                let Some(mat) = painted else {
                    continue;
                };
                let Some(texture) = m.material(mat).unwrap().texture() else {
                    continue;
                };
                assert!(face.texture().is_none());
                let size = texture.size();
                let map: UvMap = m.uv_map(f, side, mat).unwrap();
                let p: Vec<_> = face.outer().points().collect();
                for i in 0..p.len() {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    let (ua, ub) = (map.apply(a), map.apply(b));
                    let d = [(ub[0] - ua[0]) * size[0], (ub[1] - ua[1]) * size[1]];
                    let length = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt();
                    assert!(near((d[0] * d[0] + d[1] * d[1]).sqrt(), length));
                }
                assert!(m.uv_map(f, other, mat).is_some());
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn a_material_with_no_texture_has_no_uv_map() {
    let m = read("2017/box-one-material.skp");
    let (f, mat) = containers(&m)
        .into_iter()
        .flat_map(|c| m.faces(c))
        .find_map(|f| m.face(f).unwrap().front_material().map(|x| (f, x)))
        .unwrap();
    assert!(m.uv_map(f, Side::Front, mat).is_none());
    let empty = Model::new();
    assert!(empty.uv_map(f, Side::Front, mat).is_none());
}

// uv_map_sized

#[test]
fn uv_map_sized_at_the_material_size_is_uv_map_and_halves_at_double() {
    let m = read("2017/uv-quad.skp");
    let mut checked = 0;
    for c in containers(&m) {
        for f in m.faces(c) {
            let face = m.face(f).unwrap();
            // the quad is painted on its back; either side is checked where painted
            for (side, painted) in [
                (Side::Front, face.front_material()),
                (Side::Back, face.back_material()),
            ] {
                let Some(mat) = painted else {
                    continue;
                };
                let Some(texture) = m.material(mat).unwrap().texture() else {
                    continue;
                };
                let size = texture.size();
                let base = m.uv_map(f, side, mat).unwrap();
                let sized = m.uv_map_sized(f, side, size).unwrap();
                let double = m
                    .uv_map_sized(f, side, [size[0] * 2.0, size[1] * 2.0])
                    .unwrap();
                for p in face.outer().points() {
                    let (a, b, d) = (base.apply(p), sized.apply(p), double.apply(p));
                    assert!(near(a[0], b[0]) && near(a[1], b[1]), "{a:?} {b:?}");
                    assert!(near(d[0] * 2.0, a[0]) && near(d[1] * 2.0, a[1]), "{d:?}");
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn uv_map_sized_refuses_a_size_that_is_not_finite_or_not_above_zero() {
    let m = read("2017/uv-quad.skp");
    let f = containers(&m)
        .into_iter()
        .flat_map(|c| m.faces(c))
        .next()
        .unwrap();
    for size in [
        [0.0, 1.0],
        [1.0, 0.0],
        [-1.0, 1.0],
        [f64::NAN, 1.0],
        [1.0, f64::INFINITY],
    ] {
        assert!(m.uv_map_sized(f, Side::Front, size).is_none(), "{size:?}");
    }
    assert!(Model::new()
        .uv_map_sized(f, Side::Front, [1.0, 1.0])
        .is_none());
}

// effective_material

#[test]
fn effective_material_is_that_of_the_innermost_painted_instance() {
    let mut inherited = 0;
    for rel in [
        "2017/house.skp",
        "2017/nested-3-deep.skp",
        "2017/mixed-definition.skp",
        "2026/house.skp",
        "third-party/theater-2026.skp",
    ] {
        let m = read(rel);
        let faces_of = |c| m.faces(c).collect::<Vec<FaceId>>();
        for f in faces_of(Entities::Root) {
            assert_eq!(m.effective_material(f, &[]).unwrap(), None, "{rel}");
        }
        for visit in m.walk(200) {
            let Some(d) = m.instance(visit.instance()).unwrap().definition() else {
                continue;
            };
            if m.definition(d).unwrap().kind() == DefinitionKind::Image {
                continue;
            }
            let want = visit
                .path()
                .iter()
                .rev()
                .find_map(|&i| m.instance(i).unwrap().material());
            for f in faces_of(Entities::Definition(d)) {
                assert_eq!(
                    m.effective_material(f, visit.path()).unwrap(),
                    want,
                    "{rel}"
                );
                inherited += usize::from(want.is_some());
            }
        }
    }
    assert!(inherited > 0);
}

#[test]
fn effective_material_refuses_a_path_that_does_not_end_at_the_face() {
    let m = read("2017/box-component.skp");
    let (instance, face) = m
        .instances(Entities::Root)
        .find_map(|i| {
            let d = m.instance(i).unwrap().definition()?;
            let f = m.faces(Entities::Definition(d)).next()?;
            Some((i, f))
        })
        .unwrap();
    assert!(m.effective_material(face, &[instance]).is_ok());
    for path in [&[][..], &[instance, instance][..]] {
        assert_eq!(
            m.effective_material(face, path).unwrap_err().kind(),
            ErrorKind::NoSuchEntity
        );
    }
}
