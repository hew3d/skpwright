//! D5 for mesh elements, curves, the run's lists, annotations, scenes,
//! styles, fonts, watermarks, classifications, attributes and the
//! post-2017 kinds: each accessor agrees with the `RawModel` field on
//! every committed file. Final place: `tests/wp5_accessors.rs`.
//!
//! Names assumed beyond the design: a kind `k` has `ks()` / `ks(within)`
//! and `k(id)` with `k` the raw list's name in the singular (`vertex` is
//! read by `point`); an accessor is named as the raw field less `_m`;
//! `ProcedureResult`, `PageExtras` are the public values of R5.5 and R5.9.

use std::path::{Path, PathBuf};

use skpwright::unstable::raw::{AttrValue, Attributes, GeometryRun, RawModel};
use skpwright::{
    Anchor, CurveArc, DefinitionId, Diagnostic, Entities, EntityId, FontId, GeoLocation,
    InstanceId, LayerId, MaterialId, Model, OwnerId, SceneProperties, Side, Value,
};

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

fn corpus() -> Vec<(String, Model)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files = Vec::new();
    skp_files(&root, &mut files);
    files.sort();
    assert!(files.len() > 500, "only {} files found", files.len());
    files
        .iter()
        .filter_map(|p| {
            let m = Model::read(p).ok()?;
            let fell_back = m.diagnostics().iter().any(|d| {
                matches!(
                    d,
                    Diagnostic::ContinuousFallback { .. } | Diagnostic::WholeFileRefused { .. }
                )
            });
            (!fell_back).then(|| (p.strip_prefix(&root).unwrap().display().to_string(), m))
        })
        .collect()
}

/// Inches `inches` of a raw length in metres, as the two readers give it.
fn near(inches: f64, metres: f64, what: &str) {
    assert!(
        (inches * 0.0254 - metres).abs() <= 1e-9 * (1.0 + metres.abs()),
        "{what}: {inches} in vs {metres} m"
    );
}

fn near3(inches: [f64; 3], metres: [f64; 3], what: &str) {
    for k in 0..3 {
        near(inches[k], metres[k], what);
    }
}

struct Ids<'a> {
    raw: &'a RawModel,
    materials: Vec<MaterialId>,
    layers: Vec<LayerId>,
    definitions: Vec<DefinitionId>,
    default: LayerId,
}

impl<'a> Ids<'a> {
    fn of(m: &'a Model) -> Ids<'a> {
        Ids {
            raw: m.as_raw(),
            materials: m.materials().collect(),
            layers: m.layers().collect(),
            definitions: m.definitions().collect(),
            default: m.default_layer(),
        }
    }

    fn material(&self, slot: Option<u16>) -> Option<MaterialId> {
        let (_, i) = self.raw.material_links.iter().find(|l| Some(l.0) == slot)?;
        Some(self.materials[*i])
    }

    fn layer(&self, slot: u16) -> LayerId {
        match self.raw.layer_links.iter().find(|l| l.0 == slot) {
            Some(&(slot, i)) if slot != 0 => self.layers[i],
            _ => self.default,
        }
    }

    fn within(&self, def_index: Option<usize>) -> Entities {
        match def_index {
            None => Entities::Root,
            Some(map) => {
                let i = self
                    .raw
                    .definitions
                    .iter()
                    .position(|d| d.map_index == Some(map))
                    .unwrap();
                Entities::Definition(self.definitions[i])
            }
        }
    }

    fn containers(&self) -> Vec<(Entities, &'a GeometryRun)> {
        let runs = &self.raw.geometry;
        runs.iter().map(|r| (self.within(r.def_index), r)).collect()
    }
}

#[test]
fn mesh_elements_agree() {
    for (name, m) in corpus() {
        let ids = Ids::of(&m);
        for (within, run) in ids.containers() {
            let mesh = &run.mesh;
            let vertices: Vec<_> = m.vertices(within).collect();
            assert_eq!(vertices.len(), mesh.vertices.len(), "{name}");
            for (i, &v) in vertices.iter().enumerate() {
                let p = m.point(v).unwrap();
                near3(p, mesh.vertices[i], &name);
                if let Some(stored) = mesh.vertices_in.get(i) {
                    if stored.map(|c| c * 0.0254) == mesh.vertices[i] {
                        assert_eq!(p, *stored, "{name}: the stored inches");
                    }
                }
            }
            let curves: Vec<_> = m.curves(within).collect();
            assert_eq!(curves.len(), run.curves.len(), "{name}");
            let edges: Vec<_> = m.edges(within).collect();
            assert_eq!(edges.len(), mesh.edges.len(), "{name}");
            for (&id, e) in edges.iter().zip(&mesh.edges) {
                let r = m.edge(id).unwrap();
                assert_eq!(
                    r.ends(),
                    [vertices[e.v0 as usize], vertices[e.v1 as usize]],
                    "{name}"
                );
                assert_eq!(r.curve(), e.curve.map(|c| curves[c as usize]), "{name}");
                assert_eq!(r.soft(), e.soft, "{name}");
                assert_eq!(r.smooth(), e.smooth, "{name}");
                assert_eq!(r.hidden(), e.hidden, "{name}");
                assert_eq!(r.casts_shadows(), e.casts_shadows, "{name}");
                assert_eq!(r.receives_shadows(), e.receives_shadows, "{name}");
                assert_eq!(r.layer(), ids.layer(e.layer), "{name}");
                assert_eq!(r.material(), ids.material(e.material), "{name}");
                assert_eq!(r.persistent_id(), e.pid, "{name}");
                assert_eq!(m.entities_of(EntityId::Edge(id)), Some(within), "{name}");
            }
            let faces: Vec<_> = m.faces(within).collect();
            assert_eq!(faces.len(), mesh.faces.len(), "{name}");
            for (&id, f) in faces.iter().zip(&mesh.faces) {
                let r = m.face(id).unwrap();
                let ring = |l: &[u32]| l.iter().map(|&i| vertices[i as usize]).collect::<Vec<_>>();
                assert_eq!(r.outer().len(), f.outer.len(), "{name}");
                assert_eq!(r.outer().vertices().collect::<Vec<_>>(), ring(&f.outer));
                let points: Vec<_> = r.outer().points().collect();
                for (p, &i) in points.iter().zip(&f.outer) {
                    near3(*p, mesh.vertices[i as usize], &name);
                }
                let holes: Vec<Vec<_>> = r.holes().map(|h| h.vertices().collect()).collect();
                assert_eq!(holes, f.holes.iter().map(|h| ring(h)).collect::<Vec<_>>());
                assert_eq!(r.normal(), f.normal, "{name}");
                assert_eq!(r.front_material(), ids.material(f.front_material), "{name}");
                assert_eq!(r.back_material(), ids.material(f.back_material), "{name}");
                assert_eq!(r.layer(), ids.layer(f.layer), "{name}");
                assert_eq!(r.hidden(), f.hidden, "{name}");
                assert_eq!(r.casts_shadows(), f.casts_shadows, "{name}");
                assert_eq!(r.receives_shadows(), f.receives_shadows, "{name}");
                assert_eq!(r.persistent_id(), f.pid, "{name}");
                let texture = f.texture.as_deref();
                assert_eq!(format!("{:?}", r.texture()), format!("{texture:?}"));
                for (side, slot) in [
                    (Side::Front, f.front_material),
                    (Side::Back, f.back_material),
                ] {
                    let (Some(material), Some(size)) = (
                        ids.material(slot),
                        slot.and_then(|s| ids.raw.applied_size_of(s)),
                    ) else {
                        continue;
                    };
                    let map = m.uv_map(id, side, material).unwrap();
                    let raw = f.uv_xform(side, size).unwrap();
                    for &i in &f.outer {
                        let metres = mesh.vertices[i as usize];
                        let got = map.apply(m.point(vertices[i as usize]).unwrap());
                        let want = raw.apply(metres);
                        for k in 0..2 {
                            assert!((got[k] - want[k]).abs() < 1e-7 * (1.0 + want[k].abs()));
                        }
                    }
                }
            }
            for (&id, (i, c)) in curves.iter().zip(run.curves.iter().enumerate()) {
                let r = m.curve(id).unwrap();
                let members: Vec<_> = edges
                    .iter()
                    .zip(&mesh.edges)
                    .filter(|(_, e)| e.curve == Some(i as u32))
                    .map(|(&id, _)| id)
                    .collect();
                // The same edges; `edges` gives them in chain order.
                let held = r.edges();
                assert_eq!(held.len(), members.len(), "{name}");
                assert!(members.iter().all(|e| held.contains(e)), "{name}");
                assert_eq!(r.persistent_id(), c.pid, "{name}");
                match (&c.arc, r.arc()) {
                    (None, None) => {}
                    (Some(a), Some(b)) => same_arc(&b, a, &name),
                    (a, b) => panic!("{name}: {a:?} vs {b:?}"),
                }
            }
        }
    }
}

fn same_arc(b: &CurveArc, a: &skpwright::unstable::raw::Arc, what: &str) {
    near3(b.center, a.center_m, what);
    near3(b.x_axis, a.x_axis_m, what);
    near3(b.y_axis, a.y_axis_m, what);
    near(b.radius, a.radius_m, what);
    assert_eq!(b.normal, a.normal, "{what}");
    assert_eq!((b.start_rad, b.end_rad), (a.start_rad, a.end_rad), "{what}");
}

#[test]
fn the_run_lists_agree() {
    for (name, m) in corpus() {
        let ids = Ids::of(&m);
        for (within, run) in ids.containers() {
            let planes: Vec<_> = m.section_planes(within).collect();
            assert_eq!(planes.len(), run.sections.len(), "{name}");
            for (&id, s) in planes.iter().zip(&run.sections) {
                let r = m.section_plane(id).unwrap();
                assert_eq!(r.plane(), s.plane, "{name}");
                assert_eq!(r.name(), s.name, "{name}");
                assert_eq!(r.symbol(), s.symbol, "{name}");
                assert_eq!(r.hidden(), s.hidden, "{name}");
                assert_eq!(r.layer(), ids.layer(s.layer), "{name}");
                assert_eq!(r.material(), ids.material(s.material), "{name}");
                let patterns: Vec<_> = m.hatch_patterns().collect();
                let hatch = s.hatch.and_then(|i| patterns.get(i).copied());
                assert_eq!(r.hatch(), hatch, "{name}");
                assert_eq!(r.persistent_id(), s.pid, "{name}");
            }
            let active = run
                .active_section
                .map(|pid| planes[run.sections.iter().position(|s| s.pid == pid).unwrap()]);
            assert_eq!(m.active_section_plane(within), active, "{name}");
            let points: Vec<_> = m.guide_points(within).collect();
            assert_eq!(points.len(), run.guide_points.len(), "{name}");
            for (&id, g) in points.iter().zip(&run.guide_points) {
                let r = m.guide_point(id).unwrap();
                near3(r.point(), g.point_m, &name);
                near3(r.anchor(), g.anchor_m, &name);
                assert_eq!(r.layer(), ids.layer(g.layer), "{name}");
                assert_eq!(r.hidden(), g.hidden, "{name}");
            }
            let lines: Vec<_> = m.polylines(within).collect();
            assert_eq!(lines.len(), run.polylines.len(), "{name}");
            for (&id, p) in lines.iter().zip(&run.polylines) {
                let got = m.polyline(id).unwrap().points();
                assert_eq!(got.len(), p.points_m.len(), "{name}");
                for (a, b) in got.iter().zip(&p.points_m) {
                    near3(*a, *b, &name);
                }
            }
        }
    }
}

/// The container an instance path of raw ids ends in, starting at `from`:
/// each step the first placement with that id in the container reached
/// (R5.3).
fn raw_walk(raw: &RawModel, from: Option<usize>, path: &[u32]) -> Option<Vec<Option<usize>>> {
    let mut at = from;
    let mut out = Vec::new();
    for &step in path.iter() {
        let run = raw.geometry.iter().find(|r| r.def_index == at)?;
        let placed = run.placed.iter().find(|p| p.pid == step && step != 0)?;
        let link = raw.definition_links.iter().find(|l| l.0 == placed.defref)?;
        at = Some(raw.definitions[link.1].map_index.unwrap_or(link.0 as usize));
        out.push(at);
    }
    Some(out)
}

/// Whether the container `at` holds an entity, a vertex or not, with `id`.
fn raw_holds(raw: &RawModel, at: Option<usize>, id: u32) -> bool {
    let run = raw.geometry.iter().find(|r| r.def_index == at);
    let listed = run.is_some_and(|r| {
        r.mesh.vertex_pids.contains(&id)
            || r.mesh.edges.iter().any(|x| x.pid == id)
            || r.mesh.faces.iter().any(|x| x.pid == id)
            || r.curves.iter().any(|x| x.pid == id)
            || r.placed.iter().any(|x| x.pid == id)
            || r.images.iter().any(|x| x.pid == id)
            || r.sections.iter().any(|x| x.pid == id)
            || r.guide_points.iter().any(|x| x.pid == id)
            || r.polylines.iter().any(|x| x.pid == id)
    });
    id != 0
        && (listed
            || (raw.guides.iter()).any(|x| x.def_index == at && x.pid == id)
            || (raw.texts.iter()).any(|x| x.def_index == at && x.pid == id)
            || (raw.dimensions.iter()).any(|x| x.def_index == at && x.pid == id)
            || (raw.radial_dimensions.iter()).any(|x| x.def_index == at && x.pid == id))
}

/// The ids of the steps an anchor of an annotation in `from` reads with,
/// and the container they end in; `None` when the entity is not found. A
/// path from the model's root through a placement of `from` reads as the
/// steps after it (D2).
fn raw_resolve(
    raw: &RawModel,
    from: Option<usize>,
    entity: Option<u32>,
    path: &[u32],
) -> Option<(Vec<u32>, Option<usize>)> {
    let id = entity?;
    if let Some(at) = raw_walk(raw, from, path) {
        let end = at.last().copied().unwrap_or(from);
        if raw_holds(raw, end, id) {
            return Some((path.to_vec(), end));
        }
    }
    from?;
    let at = raw_walk(raw, None, path)?;
    let end = at.last().copied().unwrap_or(None);
    let k = at.iter().rposition(|&c| c == from)?;
    raw_holds(raw, end, id).then(|| (path[k + 1..].to_vec(), end))
}

/// An anchor read through the API beside the raw one.
fn same_anchor(
    m: &Model,
    within: Entities,
    got: &Anchor,
    a: &skpwright::unstable::raw::Anchor,
    name: &str,
) {
    let raw = m.as_raw();
    let from = match within {
        Entities::Definition(d) => {
            let i = m.definitions().position(|x| x == d).unwrap();
            raw.definitions[i].map_index
        }
        _ => None,
    };
    let at = |entity: EntityId, path: &[InstanceId], stored: Option<u32>, steps: &[u32]| {
        let (want, end) = raw_resolve(raw, from, stored, steps)
            .unwrap_or_else(|| panic!("{name}: {got:?} from an anchor that does not resolve"));
        let path: Vec<u32> = path
            .iter()
            .map(|&i| m.instance(i).unwrap().persistent_id())
            .collect();
        assert_eq!(path, want, "{name}");
        assert_eq!(Some(pid_of(m, entity)), stored, "{name}");
        let in_end = m.entities_of(entity).unwrap();
        let end_index = match in_end {
            Entities::Definition(d) => {
                let i = m.definitions().position(|x| x == d).unwrap();
                raw.definitions[i].map_index
            }
            _ => None,
        };
        assert_eq!(end_index, end, "{name}");
    };
    let one = |entity: &EntityId, path: &[InstanceId]| at(*entity, path, a.entity, &a.path);
    match got {
        Anchor::None => assert_eq!((a.kind, a.entity), (0, None), "{name}"),
        Anchor::Point(p) => {
            assert_eq!(a.kind, 1, "{name}");
            near3(*p, a.point_m, name);
        }
        Anchor::Vertex { entity, path } => {
            assert_eq!(a.kind, 2, "{name}");
            one(entity, path);
        }
        Anchor::EdgeMidpoint { entity, path } => {
            assert_eq!(a.kind, 4, "{name}");
            one(entity, path);
        }
        Anchor::OnEdge {
            entity,
            path,
            parameter,
        } => {
            assert_eq!((a.kind, *parameter), (5, a.point_m[0]), "{name}");
            one(entity, path);
        }
        Anchor::OnFace {
            entity,
            path,
            point,
        } => {
            assert_eq!(a.kind, 7, "{name}");
            near3(*point, a.point_m, name);
            one(entity, path);
        }
        Anchor::EdgesMeet {
            first,
            first_path,
            second,
            second_path,
            point,
        } => {
            assert_eq!(a.kind, 9, "{name}");
            near3(*point, a.point_m, name);
            one(first, first_path);
            at(*second, second_path, a.second, &a.second_path);
        }
        Anchor::ArcCenter { entity, path } => {
            assert_eq!(a.kind, 10, "{name}");
            one(entity, path);
        }
        // Only what no variant holds: another kind, or an entity that is
        // not there.
        Anchor::Other(_) => {
            let typed = matches!(a.kind, 2 | 4 | 10) && a.point_m == [0.0; 3] && a.second.is_none();
            assert!(
                !typed || raw_resolve(raw, from, a.entity, &a.path).is_none(),
                "{name}: {a:?} reads as Other"
            );
        }
        other => panic!("{name}: {other:?}"),
    }
}

/// The handles of one container's annotations beside their raw entries.
fn listed<'a, T, I: Copy>(
    all: &'a [T],
    def_index: impl Fn(&T) -> Option<usize>,
    want: Option<usize>,
    ids: Vec<I>,
    name: &str,
) -> Vec<(I, &'a T)> {
    let mine: Vec<&T> = all.iter().filter(|x| def_index(x) == want).collect();
    assert_eq!(ids.len(), mine.len(), "{name}");
    ids.into_iter().zip(mine).collect()
}

#[test]
fn annotations_agree() {
    for (name, m) in corpus() {
        let ids = Ids::of(&m);
        let raw = ids.raw;
        let mut containers: Vec<Option<usize>> = vec![None];
        containers.extend(raw.definitions.iter().filter_map(|d| d.map_index.map(Some)));
        for map in containers {
            let within = ids.within(map);
            for (id, g) in listed(
                &raw.guides,
                |x| x.def_index,
                map,
                m.guides(within).collect(),
                &name,
            ) {
                let r = m.guide(id).unwrap();
                near3(r.point(), g.point_m, &name);
                assert_eq!(r.direction(), g.direction, "{name}");
                assert_eq!(r.bounds(), g.bounds, "{name}");
                assert_eq!(r.stipple(), g.stipple, "{name}");
                assert_eq!(r.layer(), ids.layer(g.layer), "{name}");
                assert_eq!(r.hidden(), g.hidden, "{name}");
                assert_eq!(r.material(), ids.material(g.material), "{name}");
                assert_eq!(m.entities_of(EntityId::Guide(id)), Some(within), "{name}");
            }
            for (id, t) in listed(
                &raw.texts,
                |x| x.def_index,
                map,
                m.texts(within).collect(),
                &name,
            ) {
                let r = m.text(id).unwrap();
                assert_eq!(r.content(), t.content, "{name}");
                same_anchor(&m, within, &r.anchor(), &t.anchor, &name);
                assert_eq!(r.layer(), ids.layer(t.layer), "{name}");
                assert_eq!(r.material(), ids.material(t.material), "{name}");
                assert_eq!(r.hidden(), t.hidden, "{name}");
                assert_eq!(r.casts_shadows(), t.casts_shadows, "{name}");
                assert_eq!(r.receives_shadows(), t.receives_shadows, "{name}");
                assert_eq!(r.persistent_id(), t.pid, "{name}");
                assert_eq!(r.screen_position(), t.screen_position, "{name}");
                assert_eq!(r.leader(), t.leader, "{name}");
                assert_eq!(r.arrow(), t.arrow, "{name}");
                assert_eq!(r.font(), font_at(&m, t.font), "{name}");
                assert_eq!(r.view_direction(), t.view_direction, "{name}");
                assert_eq!(r.leader_hidden(), t.leader_hidden, "{name}");
                if t.leader == skpwright::Leader::Pushpin {
                    near3(r.leader_offset(), t.leader_offset, &name);
                } else {
                    assert_eq!(r.leader_offset(), t.leader_offset, "{name}");
                }
            }
            for (id, d) in listed(
                &raw.dimensions,
                |x| x.def_index,
                map,
                m.dimensions(within).collect(),
                &name,
            ) {
                let r = m.dimension(id).unwrap();
                assert_eq!(r.text_override(), d.text_override, "{name}");
                same_anchor(&m, within, &r.start(), &d.start, &name);
                same_anchor(&m, within, &r.end(), &d.end, &name);
                assert_eq!(r.layer(), ids.layer(d.layer), "{name}");
                assert_eq!(r.material(), ids.material(d.material), "{name}");
                assert_eq!(r.hidden(), d.hidden, "{name}");
                assert_eq!(r.casts_shadows(), d.casts_shadows, "{name}");
                assert_eq!(r.receives_shadows(), d.receives_shadows, "{name}");
                assert_eq!(r.persistent_id(), d.pid, "{name}");
                near(r.offset(), d.offset_m, &name);
                assert_eq!(r.normal(), d.normal, "{name}");
                assert_eq!(r.x_axis(), d.x_axis, "{name}");
                assert_eq!(r.text_position(), d.text_position, "{name}");
                assert_eq!(r.aligned(), d.aligned, "{name}");
                assert_eq!(r.arrow(), d.arrow, "{name}");
                assert_eq!(r.variant(), d.variant, "{name}");
                assert_eq!(r.font(), font_at(&m, d.font), "{name}");
            }
            for (id, d) in listed(
                &raw.radial_dimensions,
                |x| x.def_index,
                map,
                m.radial_dimensions(within).collect(),
                &name,
            ) {
                let r = m.radial_dimension(id).unwrap();
                assert_eq!(r.diameter(), d.diameter, "{name}");
                assert_eq!(r.leader(), d.leader, "{name}");
                assert_eq!(r.text_override(), d.text_override, "{name}");
                assert_eq!(r.font(), font_at(&m, d.font), "{name}");
                let edge = d.edge.and_then(|pid| {
                    let run = raw.geometry.iter().find(|g| g.def_index == map)?;
                    let i = run.mesh.edges.iter().position(|e| e.pid == pid)?;
                    m.edges(within).nth(i)
                });
                assert_eq!(r.edge(), edge, "{name}");
                assert_eq!(r.arc().is_some(), d.arc.is_some(), "{name}");
                if let (Some(a), Some(b)) = (r.arc(), &d.arc) {
                    same_arc(&a, b, &name);
                }
                assert_eq!(r.layer(), ids.layer(d.layer), "{name}");
                assert_eq!(r.material(), ids.material(d.material), "{name}");
                assert_eq!(r.hidden(), d.hidden, "{name}");
                assert_eq!(r.casts_shadows(), d.casts_shadows, "{name}");
                assert_eq!(r.receives_shadows(), d.receives_shadows, "{name}");
                assert_eq!(r.persistent_id(), d.pid, "{name}");
            }
        }
    }
}

#[test]
fn scenes_styles_and_model_level_values_agree() {
    for (name, m) in corpus() {
        let ids = Ids::of(&m);
        let raw = ids.raw;
        let scenes: Vec<_> = m.scenes().collect();
        assert_eq!(scenes.len(), raw.scenes.len(), "{name}");
        let styles: Vec<_> = m.styles().collect();
        assert_eq!(styles.len(), raw.styles.len(), "{name}");
        for (&id, s) in scenes.iter().zip(&raw.scenes) {
            let r = m.scene(id).unwrap();
            assert_eq!(r.name(), s.name, "{name}");
            assert_eq!(r.description(), s.description, "{name}");
            // B2: the environment bit is as the writers store it.
            let entry = raw
                .features
                .scene_environment
                .iter()
                .find(|p| scenes[p.0] == id);
            let saves = entry.is_none_or(|p| p.1.saved);
            assert_eq!(r.saves_environment(), saves, "{name}");
            assert_eq!(r.saved().has(SceneProperties::ENVIRONMENT), saves, "{name}");
            assert_eq!(
                r.saved().0 & !SceneProperties::ENVIRONMENT,
                s.saved.0 & !SceneProperties::ENVIRONMENT,
                "{name}"
            );
            assert_eq!(r.camera().is_some(), s.camera.is_some(), "{name}");
            if let (Some(a), Some(b)) = (r.camera(), &s.camera) {
                near3(a.eye, b.eye_m, &name);
                near3(a.target, b.target_m, &name);
                near(a.parallel_height, b.parallel_height_m, &name);
                assert_eq!(a.up, b.up, "{name}");
                assert_eq!(a.perspective, b.perspective, "{name}");
                assert_eq!(a.fov_deg, b.fov_deg, "{name}");
                assert_eq!(a.two_point_perspective, b.two_point_perspective, "{name}");
            }
            assert_eq!(r.rendering(), s.rendering.as_ref(), "{name}");
            assert_eq!(r.shadows(), s.shadows.as_ref(), "{name}");
            assert_eq!(r.axes().is_some(), s.axes.is_some(), "{name}");
            if let (Some(a), Some(b)) = (r.axes(), &s.axes) {
                near3(a.origin, b.origin_m, &name);
                assert_eq!((a.x, a.y, a.z), (b.x, b.y, b.z), "{name}");
            }
            assert_eq!(r.style_name(), s.style.as_deref().unwrap_or(""), "{name}");
            let style = s
                .style
                .as_ref()
                .and_then(|n| raw.styles.iter().position(|x| &x.name == n));
            assert_eq!(r.style(), style.map(|i| styles[i]), "{name}");
            let hidden: Vec<_> = s.hidden_layers.iter().map(|&i| ids.layers[i]).collect();
            assert_eq!(r.hidden_layers(), hidden, "{name}");
            // B1: one entity, not a vertex, for each id that one holds.
            let listed = r.hidden_entities();
            assert!(
                !listed.iter().any(|e| matches!(e, EntityId::Vertex(_))),
                "{name}"
            );
            let mut got: Vec<u32> = listed.iter().map(|&e| pid_of(&m, e)).collect();
            got.sort_unstable();
            let others = non_vertex_pids(&ids);
            let mut wanted = s.hidden_entities.clone();
            wanted.sort_unstable();
            wanted.dedup();
            let want: Vec<u32> = wanted
                .into_iter()
                .filter(|&p| p != 0 && others.contains(&p))
                .collect();
            assert_eq!(got, want, "{name}");
            // R5.2: every section plane with each id, and no other.
            let mut got: Vec<u32> = r
                .active_section_planes()
                .iter()
                .map(|&p| m.section_plane(p).unwrap().persistent_id())
                .collect();
            got.sort_unstable();
            let mut wanted = s.active_section_planes.clone();
            wanted.sort_unstable();
            wanted.dedup();
            let planes: Vec<u32> = (ids.containers().iter())
                .flat_map(|c| c.1.sections.iter().map(|x| x.pid))
                .collect();
            let want: Vec<u32> = wanted
                .iter()
                .flat_map(|&p| planes.iter().copied().filter(move |&x| x == p && p != 0))
                .collect();
            assert_eq!(got, want, "{name}");
            assert_eq!(r.in_animation(), s.in_animation, "{name}");
            assert_eq!(r.thumbnail(), s.thumbnail.as_deref(), "{name}");
            assert_eq!(r.match_photo(), s.match_photo.as_ref(), "{name}");
            let folders: Vec<_> = m.layer_folders().collect();
            let want = raw
                .features
                .scene_pages
                .iter()
                .find(|p| scenes[p.0] == id)
                .map(|(_, x)| {
                    let hidden = x.hidden_layer_folders.iter();
                    (
                        hidden
                            .filter_map(|&i| folders.get(i).copied())
                            .collect::<Vec<_>>(),
                        x.display_name.clone(),
                        x.transition_s,
                        x.delay_s,
                    )
                });
            let got = r.page_extras().map(|x| {
                (
                    x.hidden_layer_folders,
                    x.display_name,
                    x.transition_s,
                    x.delay_s,
                )
            });
            assert_eq!(got, want, "{name}");
        }
        assert_eq!(
            m.selected_scene(),
            raw.selected_scene.map(|i| scenes[i]),
            "{name}"
        );
        assert_eq!(
            m.active_style(),
            // R6.12: the first style when none is stored or the stored
            // index names nothing, as both writers write.
            raw.active_style
                .and_then(|i| styles.get(i))
                .or_else(|| styles.first())
                .copied(),
            "{name}"
        );
        assert_eq!(
            m.current_material(),
            raw.current_material.map(|i| ids.materials[i]),
            "{name}"
        );
        for (&id, s) in styles.iter().zip(&raw.styles) {
            let r = m.style(id).unwrap();
            assert_eq!(r.name(), s.name, "{name}");
            assert_eq!(r.guid(), s.guid, "{name}");
            assert_eq!(r.description(), s.description, "{name}");
            assert_eq!(r.settings(), &s.settings, "{name}");
            assert_eq!(r.watermarks(), &s.watermarks[..], "{name}");
            assert_eq!(r.strokes(), s.strokes.as_ref(), "{name}");
            assert_eq!(r.items(), &s.items[..], "{name}");
        }
        assert_eq!(m.rendering(), raw.rendering.as_ref(), "{name}");
        assert_eq!(m.shadows(), raw.shadows.as_ref(), "{name}");
        assert_eq!(m.units(), &raw.units, "{name}");
        assert_eq!(m.animation(), &raw.animation, "{name}");
        assert_eq!(
            m.anti_aliased_textures(),
            raw.anti_aliased_textures,
            "{name}"
        );
        assert_eq!(
            m.coordinate_reference(),
            raw.features.crs.as_ref(),
            "{name}"
        );
        assert_eq!(
            m.render_hatch(),
            raw.features.render_hatch.as_ref(),
            "{name}"
        );
        assert_eq!(
            m.current_style(),
            raw.features.current_style.as_ref(),
            "{name}"
        );
        assert_eq!(
            m.procedure_kinds(),
            &raw.features.procedure_kinds[..],
            "{name}"
        );
        assert_eq!(m.camera().is_some(), raw.camera.is_some(), "{name}");
        assert_eq!(m.axes().is_some(), raw.axes.is_some(), "{name}");
        let fonts: Vec<_> = m.fonts().collect();
        assert_eq!(fonts.len(), raw.fonts.len(), "{name}");
        for (&id, f) in fonts.iter().zip(&raw.fonts) {
            let r = m.font(id).unwrap();
            assert_eq!(r.family(), f.family, "{name}");
            assert_eq!(r.size_pt(), f.size_pt, "{name}");
            near(r.height(), f.height_m, &name);
            assert_eq!((r.bold(), r.italic()), (f.bold, f.italic), "{name}");
        }
        assert_eq!(m.geo_location(), geo_location(raw), "{name}");
        let watermarks: Vec<_> = m.watermarks().collect();
        assert_eq!(watermarks.len(), raw.watermarks.len(), "{name}");
        for (&id, w) in watermarks.iter().zip(&raw.watermarks) {
            assert_eq!(m.watermark(id).unwrap().data(), w, "{name}");
        }
        let schemas: Vec<_> = m.classifications().collect();
        assert_eq!(schemas.len(), raw.classifications.len(), "{name}");
        for (&id, c) in schemas.iter().zip(&raw.classifications) {
            assert_eq!(m.classification(id).unwrap().data(), c, "{name}");
        }
    }
}

/// The persistent id of every entity that is not a vertex, from the raw
/// lists.
fn non_vertex_pids(ids: &Ids) -> Vec<u32> {
    let raw = ids.raw;
    let mut out = Vec::new();
    for (_, run) in ids.containers() {
        out.extend(run.mesh.edges.iter().map(|x| x.pid));
        out.extend(run.mesh.faces.iter().map(|x| x.pid));
        out.extend(run.curves.iter().map(|x| x.pid));
        out.extend(run.placed.iter().map(|x| x.pid));
        out.extend(run.images.iter().map(|x| x.pid));
        out.extend(run.sections.iter().map(|x| x.pid));
        out.extend(run.guide_points.iter().map(|x| x.pid));
        out.extend(run.polylines.iter().map(|x| x.pid));
    }
    out.extend(raw.guides.iter().map(|x| x.pid));
    out.extend(raw.texts.iter().map(|x| x.pid));
    out.extend(raw.dimensions.iter().map(|x| x.pid));
    out.extend(raw.radial_dimensions.iter().map(|x| x.pid));
    out.sort_unstable();
    out
}

fn font_at(m: &Model, i: Option<usize>) -> Option<FontId> {
    i.and_then(|i| m.fonts().nth(i))
}

/// The geo location from the `GeoReference` dictionary of the model, or
/// from the location entries of a model that holds no dictionaries.
fn geo_location(raw: &RawModel) -> Option<GeoLocation> {
    const KEYS: [&str; 6] = [
        "Latitude",
        "Longitude",
        "GeoReferenceNorthAngle",
        "ModelTranslationX",
        "ModelTranslationY",
        "UsesGeoReferencing",
    ];
    let mut values = [None; 6];
    if raw.dictionaries.is_empty() {
        for (value, key) in values.iter_mut().zip(KEYS) {
            *value = raw
                .attributes
                .iter()
                .find(|a| a.key == key)
                .map(|a| match a.value {
                    AttrValue::Int(x) => f64::from(x),
                    AttrValue::F64(x) => x,
                    AttrValue::Bool(x) => f64::from(u8::from(x)),
                });
        }
        if !raw.geo_located && values.iter().all(Option::is_none) {
            return None;
        }
        values[5] = values[5].or(Some(f64::from(u8::from(raw.geo_located))));
    } else {
        let found = raw
            .dictionaries
            .iter()
            .filter(|a| a.owner == skpwright::Owner::Model)
            .flat_map(|a| &a.dictionaries)
            .find(|d| d.name == "GeoReference")?;
        for (value, key) in values.iter_mut().zip(KEYS) {
            *value = found
                .entries
                .iter()
                .find(|e| e.0 == key)
                .map(|e| match e.1 {
                    Value::Double(x) => x,
                    Value::Float(x) => f64::from(x),
                    Value::Int(x) => f64::from(x),
                    Value::Bool(x) => f64::from(u8::from(x)),
                    _ => 0.0,
                });
        }
    }
    let [latitude, longitude, north, x, y, uses] = values.map(|v| v.unwrap_or(0.0));
    let mut out = GeoLocation::default();
    out.latitude = latitude;
    out.longitude = longitude;
    out.north_angle = north;
    out.model_translation = [x, y];
    out.uses_georeferencing = uses > 0.0;
    Some(out)
}

fn pid_of(m: &Model, e: EntityId) -> u32 {
    match e {
        EntityId::Vertex(id) => m.vertex(id).unwrap().persistent_id(),
        EntityId::Edge(id) => m.edge(id).unwrap().persistent_id(),
        EntityId::Face(id) => m.face(id).unwrap().persistent_id(),
        EntityId::Curve(id) => m.curve(id).unwrap().persistent_id(),
        EntityId::Instance(id) => m.instance(id).unwrap().persistent_id(),
        EntityId::Image(id) => m.image(id).unwrap().persistent_id(),
        EntityId::SectionPlane(id) => m.section_plane(id).unwrap().persistent_id(),
        EntityId::GuidePoint(id) => m.guide_point(id).unwrap().persistent_id(),
        EntityId::Polyline(id) => m.polyline(id).unwrap().persistent_id(),
        EntityId::Guide(id) => m.guide(id).unwrap().persistent_id(),
        EntityId::Text(id) => m.text(id).unwrap().persistent_id(),
        EntityId::Dimension(id) => m.dimension(id).unwrap().persistent_id(),
        EntityId::RadialDimension(id) => m.radial_dimension(id).unwrap().persistent_id(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_post_2017_kinds_agree() {
    for (name, m) in corpus() {
        let ids = Ids::of(&m);
        let f = &ids.raw.features;
        let patterns: Vec<_> = m.hatch_patterns().collect();
        assert_eq!(patterns.len(), f.hatch_patterns.len(), "{name}");
        for (&id, p) in patterns.iter().zip(&f.hatch_patterns) {
            let r = m.hatch_pattern(id).unwrap();
            assert_eq!(r.name(), p.name, "{name}");
            assert_eq!(r.data(), p, "{name}");
        }
        let environments: Vec<_> = m.environments().collect();
        assert_eq!(environments.len(), f.environments.len(), "{name}");
        for (&id, e) in environments.iter().zip(&f.environments) {
            assert_eq!(m.environment(id).unwrap().data(), e, "{name}");
        }
        assert_eq!(
            m.current_environment(),
            f.current_environment.map(|i| environments[i]),
            "{name}"
        );
        let snaps: Vec<_> = m.snaps().collect();
        assert_eq!(snaps.len(), f.snaps.len(), "{name}");
        for (&id, s) in snaps.iter().zip(&f.snaps) {
            let r = m.snap(id).unwrap();
            assert_eq!(
                r.definition(),
                s.definition.map(|i| ids.definitions[i]),
                "{name}"
            );
            near3(r.position(), s.position_m, &name);
            assert_eq!(r.normal(), s.normal, "{name}");
            assert_eq!(r.third_axis(), s.third_axis, "{name}");
            assert_eq!(r.x_axis(), s.x_axis, "{name}");
            assert_eq!(r.kind(), s.kind, "{name}");
        }
        let procedures: Vec<_> = m.procedures().collect();
        assert_eq!(procedures.len(), f.procedures.len(), "{name}");
        for (&id, p) in procedures.iter().zip(&f.procedures) {
            let r = m.procedure(id).unwrap();
            assert_eq!(
                r.definition(),
                Some(ids.definitions[p.definition]),
                "{name}"
            );
            assert_eq!(r.name(), p.name, "{name}");
            assert_eq!((r.version(), r.flags()), (p.version, p.flags), "{name}");
            assert_eq!(r.parameters(), p.parameters, "{name}");
            let results = r.results();
            assert_eq!(results.len(), p.results.len(), "{name}");
            for (a, b) in results.iter().zip(&p.results) {
                assert_eq!(a.definition, Some(ids.definitions[b.definition]), "{name}");
                assert_eq!(a.transform.0, b.transform, "{name}");
                assert_eq!(a.material, ids.material(Some(b.material)), "{name}");
                assert_eq!(a.is_group, b.is_group, "{name}");
                assert_eq!(a.guid, b.guid, "{name}");
            }
        }
        for (&id, (i, _)) in m
            .scenes()
            .collect::<Vec<_>>()
            .iter()
            .zip(ids.raw.scenes.iter().enumerate())
        {
            let held = f.scene_environment.iter().find(|p| p.0 == i);
            let r = m.scene(id).unwrap();
            let environment = held.and_then(|p| p.1.environment);
            assert_eq!(
                r.environment(),
                environment.map(|e| environments[e]),
                "{name}"
            );
        }
    }
}

#[test]
fn attributes_gather_every_entry_of_an_owner() {
    for (name, m) in corpus() {
        let ids = Ids::of(&m);
        let raw = ids.raw;
        let of = |owner: skpwright::Owner| {
            raw.dictionaries
                .iter()
                .filter(|a| a.owner == owner)
                .flat_map(|a| &a.dictionaries)
                .collect::<Vec<_>>()
        };
        // The position of the model-level annotation `i` in its container.
        fn nth<T>(all: &[T], i: usize, of: impl Fn(&T) -> Option<usize>) -> usize {
            all[..i].iter().filter(|x| of(x) == of(&all[i])).count()
        }
        for Attributes { owner, .. } in &raw.dictionaries {
            use skpwright::Owner as O;
            let run = |r: usize| ids.within(raw.geometry[r].def_index);
            let public = match *owner {
                O::Model => OwnerId::Model,
                O::Definition(i) => OwnerId::Definition(ids.definitions[i]),
                O::Material(i) => OwnerId::Material(ids.materials[i]),
                O::Layer(i) => OwnerId::Layer(ids.layers[i]),
                O::Face(r, i) => OwnerId::Face(m.faces(run(r)).nth(i).unwrap()),
                O::Edge(r, i) => OwnerId::Edge(m.edges(run(r)).nth(i).unwrap()),
                O::Vertex(r, i) => OwnerId::Vertex(m.vertices(run(r)).nth(i).unwrap()),
                O::Instance(r, i) => OwnerId::Instance(m.instances(run(r)).nth(i).unwrap()),
                O::Scene(i) => OwnerId::Scene(m.scenes().nth(i).unwrap()),
                O::Style(i) => OwnerId::Style(m.styles().nth(i).unwrap()),
                O::RenderingOptions => OwnerId::RenderingOptions,
                O::LineStyle(i) => OwnerId::LineStyle(i),
                O::Materials => OwnerId::Materials,
                O::Curve(r, i) => OwnerId::Curve(m.curves(run(r)).nth(i).unwrap()),
                O::Image(r, i) => OwnerId::Image(m.images(run(r)).nth(i).unwrap()),
                O::SectionPlane(r, i) => {
                    OwnerId::SectionPlane(m.section_planes(run(r)).nth(i).unwrap())
                }
                O::GuidePoint(r, i) => OwnerId::GuidePoint(m.guide_points(run(r)).nth(i).unwrap()),
                O::Polyline(r, i) => OwnerId::Polyline(m.polylines(run(r)).nth(i).unwrap()),
                O::Guide(i) => {
                    let within = ids.within(raw.guides[i].def_index);
                    let at = nth(&raw.guides, i, |x| x.def_index);
                    OwnerId::Guide(m.guides(within).nth(at).unwrap())
                }
                O::Text(i) => {
                    let within = ids.within(raw.texts[i].def_index);
                    let at = nth(&raw.texts, i, |x| x.def_index);
                    OwnerId::Text(m.texts(within).nth(at).unwrap())
                }
                O::Dimension(i) => {
                    let within = ids.within(raw.dimensions[i].def_index);
                    let at = nth(&raw.dimensions, i, |x| x.def_index);
                    OwnerId::Dimension(m.dimensions(within).nth(at).unwrap())
                }
                O::RadialDimension(i) => {
                    let within = ids.within(raw.radial_dimensions[i].def_index);
                    let at = nth(&raw.radial_dimensions, i, |x| x.def_index);
                    OwnerId::RadialDimension(m.radial_dimensions(within).nth(at).unwrap())
                }
                O::CurrentStyle => OwnerId::CurrentStyle,
                O::Axes => OwnerId::Axes,
                O::ShadowInfo => OwnerId::ShadowInfo,
                O::SceneRendering(i) => OwnerId::SceneRendering(m.scenes().nth(i).unwrap()),
                _ => continue,
            };
            assert_eq!(m.attributes(public), of(*owner), "{name} {owner:?}");
        }
    }
}

/// The box of `name`, raw.
fn box_raw(name: &str) -> RawModel {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    Model::read(root.join(name)).unwrap().into_raw()
}

/// A definition without a map index, tied to its run by its link, lists the
/// annotations of that run.
#[test]
#[allow(clippy::field_reassign_with_default)]
fn a_linked_definition_lists_its_annotations() {
    use skpwright::unstable::raw::Text;
    let mut raw = box_raw("2017/box.skp");
    let mut definition = skpwright::unstable::raw::Definition::default();
    definition.map_index = None;
    raw.definitions.push(definition);
    let at = raw.definitions.len() - 1;
    raw.definition_links.push((5_000_000, at));
    raw.definition_links.sort_unstable();
    let mut run = GeometryRun::default();
    run.def_index = Some(5_000_000);
    raw.geometry.push(run);
    let mut text = Text::default();
    text.def_index = Some(5_000_000);
    text.pid = 9_000_000;
    raw.texts.push(text);
    let m = Model::from_raw(raw);
    let within = Entities::Definition(m.definitions().nth(at).unwrap());
    let texts: Vec<_> = m.texts(within).collect();
    assert_eq!(texts.len(), 1);
    assert_eq!(m.entities_of(EntityId::Text(texts[0])), Some(within));
}

/// Id 0 names nothing, neither as an active section plane nor as a step of
/// an anchor's path.
#[test]
#[allow(clippy::field_reassign_with_default)]
fn id_zero_names_nothing() {
    use skpwright::unstable::raw::{SectionPlane, Text};
    let mut raw = box_raw("2017/box.skp");
    let run = raw
        .geometry
        .iter_mut()
        .find(|g| g.def_index.is_none())
        .unwrap();
    run.sections.push(SectionPlane::default());
    run.active_section = Some(0);
    let m = Model::from_raw(raw);
    assert_eq!(m.active_section_plane(Entities::Root), None);

    // A group placed with id 0, and a text on a vertex of its definition.
    let mut raw = box_raw("2017/house-plus.skp");
    let root = raw.geometry.iter().position(|g| g.def_index.is_none());
    let root = root.unwrap();
    let defref = raw.geometry[root].placed[0].defref;
    raw.geometry[root].placed[0].pid = 0;
    let link = raw.definition_links.iter().find(|l| l.0 == defref).unwrap();
    let map = raw.definitions[link.1].map_index;
    let run = raw.geometry.iter().find(|g| g.def_index == map).unwrap();
    let vertex = run.mesh.vertex_pids[0];
    assert_ne!(vertex, 0);
    let mut text = Text::default();
    text.anchor.kind = 2;
    text.anchor.entity = Some(vertex);
    text.anchor.path = vec![0];
    raw.texts.push(text);
    let m = Model::from_raw(raw);
    let text = m.texts(Entities::Root).last().unwrap();
    let anchor = m.text(text).unwrap().anchor();
    assert!(matches!(anchor, skpwright::Anchor::Other(_)), "{anchor:?}");
}

/// The lookups of a model are not kept over a change of it.
#[test]
#[allow(clippy::field_reassign_with_default)]
fn a_change_is_seen_by_the_next_lookup() {
    use skpwright::{Dictionary, OwnerId};
    let mut m = Model::from_raw(box_raw("2017/box.skp"));
    let face = OwnerId::Face(m.faces(Entities::Root).next().unwrap());
    assert!(m.attributes(face).is_empty());
    let mut dictionary = Dictionary::default();
    dictionary.name = "a".into();
    m.set_attributes(face, vec![dictionary.clone()]).unwrap();
    assert_eq!(m.attributes(face), [&dictionary]);
    m.set_attributes(face, Vec::new()).unwrap();
    assert!(m.attributes(face).is_empty());
}
