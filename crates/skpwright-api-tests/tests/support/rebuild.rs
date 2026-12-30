//! Rebuilds a model through the stable public API alone: everything a
//! model's getters give goes back in through `add_` calls and setters, in
//! the order of creation of the design (D9). A value the API cannot carry
//! is left out, so that a comparison of the two models reports it.
//!
//! Included by `#[path]` from `rebuild_smoke.rs`, from the `rebuild_corpus`
//! test of the core crate and from the `acceptance` example. It names no
//! `unstable` item.
#![allow(dead_code, clippy::field_reassign_with_default)]

use std::collections::{HashMap, HashSet, VecDeque};

use skpwright::{
    Anchor, CurveId, DefinitionId, DefinitionKind, Dictionary, DimensionId, EdgeId, Entities,
    EntityId, EnvironmentId, Error, FaceId, FontId, GuideId, GuidePointId, HatchPatternId, ImageId,
    InstanceId, LayerFolderId, LayerId, MaterialId, Model, OwnerId, PolylineId, RadialDimensionId,
    SceneId, SceneProperties, SectionPlaneId, StyleId, TextId, VertexId,
};

/// The stock line styles, each of which may own dictionaries.
const LINE_STYLES: usize = 12;

/// A call of the API that returned an error.
#[derive(Debug)]
pub struct Trip {
    pub call: &'static str,
    pub error: Error,
}

/// The model rebuilt from `source`, or the error of the first call that
/// refused something.
pub fn rebuild_through_api(source: &Model) -> Result<Model, Error> {
    let (out, trips) = rebuild_reporting(source);
    match trips.into_iter().next() {
        Some(trip) => Err(trip.error),
        None => Ok(out),
    }
}

/// The model rebuilt from `source` as far as the API allows, with every
/// call that returned an error. The rebuild goes on past one, and leaves
/// out what depends on what was not made.
pub fn rebuild_reporting(source: &Model) -> (Model, Vec<Trip>) {
    let mut r = Rebuild {
        src: source,
        out: Model::new(),
        trips: Vec::new(),
        made: Vec::new(),
        h: Handles::default(),
    };
    r.run();
    (r.out, r.trips)
}

/// From each handle of the source to the handle made for it.
#[derive(Default)]
struct Handles {
    fonts: HashMap<FontId, FontId>,
    hatches: HashMap<HatchPatternId, HatchPatternId>,
    environments: HashMap<EnvironmentId, EnvironmentId>,
    materials: HashMap<MaterialId, MaterialId>,
    folders: HashMap<LayerFolderId, LayerFolderId>,
    layers: HashMap<LayerId, LayerId>,
    styles: HashMap<StyleId, StyleId>,
    definitions: HashMap<DefinitionId, DefinitionId>,
    scenes: HashMap<SceneId, SceneId>,
    vertices: HashMap<VertexId, VertexId>,
    edges: HashMap<EdgeId, EdgeId>,
    faces: HashMap<FaceId, FaceId>,
    curves: HashMap<CurveId, CurveId>,
    instances: HashMap<InstanceId, InstanceId>,
    images: HashMap<ImageId, ImageId>,
    sections: HashMap<SectionPlaneId, SectionPlaneId>,
    guide_points: HashMap<GuidePointId, GuidePointId>,
    polylines: HashMap<PolylineId, PolylineId>,
    guides: HashMap<GuideId, GuideId>,
    texts: HashMap<TextId, TextId>,
    dimensions: HashMap<DimensionId, DimensionId>,
    radials: HashMap<RadialDimensionId, RadialDimensionId>,
}

struct Rebuild<'a> {
    src: &'a Model,
    out: Model,
    trips: Vec<Trip>,
    /// Every entity and list entry made, for its attribute dictionaries.
    made: Vec<(OwnerId, OwnerId)>,
    h: Handles,
}

/// A point as welding sees it: -0.0 is 0.0.
fn bits(p: [f64; 3]) -> [u64; 3] {
    p.map(|x| (x + 0.0).to_bits())
}

impl<'a> Rebuild<'a> {
    fn call<T>(&mut self, call: &'static str, result: Result<T, Error>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.trips.push(Trip { call, error });
                None
            }
        }
    }

    fn calls<const N: usize>(&mut self, results: [(&'static str, Result<(), Error>); N]) {
        for (call, result) in results {
            self.call(call, result);
        }
    }

    fn layer(&self, l: LayerId) -> LayerId {
        self.h
            .layers
            .get(&l)
            .copied()
            .unwrap_or_else(|| self.out.default_layer())
    }

    fn layer_opt(&self, l: Option<LayerId>) -> Option<LayerId> {
        l.and_then(|l| self.h.layers.get(&l).copied())
    }

    fn material(&self, m: Option<MaterialId>) -> Option<MaterialId> {
        m.and_then(|m| self.h.materials.get(&m).copied())
    }

    fn font(&self, f: Option<FontId>) -> Option<FontId> {
        f.and_then(|f| self.h.fonts.get(&f).copied())
    }

    fn hatch(&self, x: Option<HatchPatternId>) -> Option<HatchPatternId> {
        x.and_then(|x| self.h.hatches.get(&x).copied())
    }

    fn entity(&self, id: EntityId) -> Option<EntityId> {
        let h = &self.h;
        Some(match id {
            EntityId::Vertex(x) => EntityId::Vertex(*h.vertices.get(&x)?),
            EntityId::Edge(x) => EntityId::Edge(*h.edges.get(&x)?),
            EntityId::Face(x) => EntityId::Face(*h.faces.get(&x)?),
            EntityId::Curve(x) => EntityId::Curve(*h.curves.get(&x)?),
            EntityId::Instance(x) => EntityId::Instance(*h.instances.get(&x)?),
            EntityId::Image(x) => EntityId::Image(*h.images.get(&x)?),
            EntityId::SectionPlane(x) => EntityId::SectionPlane(*h.sections.get(&x)?),
            EntityId::GuidePoint(x) => EntityId::GuidePoint(*h.guide_points.get(&x)?),
            EntityId::Polyline(x) => EntityId::Polyline(*h.polylines.get(&x)?),
            EntityId::Guide(x) => EntityId::Guide(*h.guides.get(&x)?),
            EntityId::Text(x) => EntityId::Text(*h.texts.get(&x)?),
            EntityId::Dimension(x) => EntityId::Dimension(*h.dimensions.get(&x)?),
            EntityId::RadialDimension(x) => EntityId::RadialDimension(*h.radials.get(&x)?),
            _ => return None,
        })
    }

    fn run(&mut self) {
        self.fonts();
        self.hatch_patterns();
        self.environments();
        self.materials();
        self.folders_and_layers();
        self.classifications_and_watermarks();
        self.styles();
        let containers = self.containers();
        for &(from, to) in &containers {
            self.annotations(from, to);
        }
        for &(from, to) in &containers {
            self.relationships(from, to);
        }
        self.entity_attributes();
        self.scenes();
        self.snaps_and_procedures();
        self.settings();
        self.settings_attributes();
    }

    fn fonts(&mut self) {
        let src = self.src;
        for id in src.fonts() {
            let Some(font) = src.font(id) else { continue };
            let made = self.out.add_font(font.data());
            if let Some(new) = self.call("add_font", made) {
                self.h.fonts.insert(id, new);
            }
        }
    }

    fn hatch_patterns(&mut self) {
        let src = self.src;
        for id in src.hatch_patterns() {
            let Some(x) = src.hatch_pattern(id) else {
                continue;
            };
            let made = self.out.add_hatch_pattern(x.data().clone());
            if let Some(new) = self.call("add_hatch_pattern", made) {
                self.h.hatches.insert(id, new);
                self.made
                    .push((OwnerId::HatchPattern(id), OwnerId::HatchPattern(new)));
            }
        }
    }

    fn environments(&mut self) {
        let src = self.src;
        for id in src.environments() {
            let Some(x) = src.environment(id) else {
                continue;
            };
            let made = self.out.add_environment(x.data().clone());
            if let Some(new) = self.call("add_environment", made) {
                self.h.environments.insert(id, new);
            }
        }
    }

    /// The materials that only the faces of image definitions use:
    /// `add_image` makes each of them.
    fn image_materials(&self) -> HashSet<MaterialId> {
        let src = self.src;
        let mut own = HashSet::new();
        let mut other: HashSet<MaterialId> = src.current_material().into_iter().collect();
        let mut containers = vec![(Entities::Root, false)];
        for d in src.definitions() {
            let image = src
                .definition(d)
                .is_some_and(|x| x.kind() == DefinitionKind::Image);
            containers.push((Entities::Definition(d), image));
        }
        for (within, image) in containers {
            for f in src.faces(within).filter_map(|f| src.face(f)) {
                let used = [f.front_material(), f.back_material()]
                    .into_iter()
                    .flatten();
                if image {
                    own.extend(used);
                } else {
                    other.extend(used);
                }
            }
            other.extend(src.edges(within).filter_map(|x| src.edge(x)?.material()));
            other.extend(
                src.instances(within)
                    .filter_map(|x| src.instance(x)?.material()),
            );
            other.extend(src.guides(within).filter_map(|x| src.guide(x)?.material()));
            other.extend(
                src.guide_points(within)
                    .filter_map(|x| src.guide_point(x)?.material()),
            );
            other.extend(
                src.polylines(within)
                    .filter_map(|x| src.polyline(x)?.material()),
            );
            other.extend(
                src.section_planes(within)
                    .filter_map(|x| src.section_plane(x)?.material()),
            );
            other.extend(src.texts(within).filter_map(|x| src.text(x)?.material()));
            other.extend(
                src.dimensions(within)
                    .filter_map(|x| src.dimension(x)?.material()),
            );
            other.extend(
                src.radial_dimensions(within)
                    .filter_map(|x| src.radial_dimension(x)?.material()),
            );
        }
        for p in src.procedures().filter_map(|p| src.procedure(p)) {
            other.extend(p.results().iter().filter_map(|r| r.material));
        }
        own.retain(|m| !other.contains(m));
        own
    }

    fn materials(&mut self) {
        let src = self.src;
        let skipped = self.image_materials();
        for id in src.materials() {
            if skipped.contains(&id) {
                continue;
            }
            let Some(m) = src.material(id) else { continue };
            let mut made = None;
            if let Some(t) = m.texture() {
                let r = self
                    .out
                    .add_textured_material(m.name(), t.image().to_vec(), t.size());
                made = self.call("add_textured_material", r);
            }
            if made.is_none() {
                // A solid material, and the stand-in for a textured one
                // that was refused, so that what names it still does.
                let r = self.out.add_material(m.name(), m.color());
                made = self.call("add_material", r);
            }
            if let Some(new) = made {
                self.h.materials.insert(id, new);
                self.made
                    .push((OwnerId::Material(id), OwnerId::Material(new)));
                self.material_properties(id, new);
            }
        }
    }

    fn material_properties(&mut self, id: MaterialId, new: MaterialId) {
        let src = self.src;
        let Some(m) = src.material(id) else { return };
        let hatch = self.hatch(m.hatch());
        let Some(mut x) = self.out.material_mut(new) else {
            return;
        };
        // A stand-in solid material has no file name to set, and takes none
        // of the texture setters.
        let texture = m
            .texture()
            .filter(|t| !t.image().is_empty() && t.size().iter().all(|&s| s > 0.0));
        let mut results = Vec::new();
        // On a texture that is not colorized, the color and the average each
        // set both stored colors, so the average is set after the color.
        if texture.is_some() {
            results.push(("MaterialMut::set_colorized", x.set_colorized(m.colorized())));
        }
        results.extend([
            ("MaterialMut::set_color", x.set_color(m.color())),
            ("MaterialMut::set_opacity", x.set_opacity(m.opacity())),
            (
                "MaterialMut::set_colorize_type",
                x.set_colorize_type(m.colorize_type()),
            ),
        ]);
        if let Some(t) = texture {
            // The alpha of a textured material's color is its own value.
            results.push((
                "MaterialMut::set_color_alpha",
                x.set_color_alpha(m.color().a),
            ));
            results.push(("MaterialMut::set_file_name", x.set_file_name(t.file_name())));
            if let Some(average) = m.texture_average() {
                results.push((
                    "MaterialMut::set_texture_average",
                    x.set_texture_average(average),
                ));
            }
        }
        if let Some(pbr) = m.pbr() {
            results.push(("MaterialMut::set_pbr", x.set_pbr(Some(pbr.clone()))));
        }
        if hatch.is_some() {
            results.push(("MaterialMut::set_hatch", x.set_hatch(hatch)));
        }
        for (call, r) in results {
            self.call(call, r);
        }
    }

    fn folders_and_layers(&mut self) {
        let src = self.src;
        for id in src.layer_folders() {
            let Some(f) = src.layer_folder(id) else {
                continue;
            };
            let parent = f.parent().and_then(|p| self.h.folders.get(&p).copied());
            let made = self.out.add_layer_folder(f.name(), parent);
            let Some(new) = self.call("add_layer_folder", made) else {
                continue;
            };
            self.h.folders.insert(id, new);
            self.made
                .push((OwnerId::LayerFolder(id), OwnerId::LayerFolder(new)));
            if let Some(mut x) = self.out.layer_folder_mut(new) {
                let results = [
                    ("LayerFolderMut::set_hidden", x.set_hidden(f.hidden())),
                    (
                        "LayerFolderMut::set_hidden_on_new_pages",
                        x.set_hidden_on_new_pages(f.hidden_on_new_pages()),
                    ),
                ];
                self.calls(results);
            }
        }
        let default = src.default_layer();
        // The default layer of the new model takes the source's name and
        // settings, before any other layer can take the name.
        let others = src.layers().filter(|&l| l != default);
        for id in std::iter::once(default).chain(others) {
            let Some(l) = src.layer(id) else { continue };
            let new = if id == default {
                self.out.default_layer()
            } else {
                let made = self.out.add_layer(l.name());
                let Some(new) = self.call("add_layer", made) else {
                    continue;
                };
                new
            };
            self.h.layers.insert(id, new);
            self.made.push((OwnerId::Layer(id), OwnerId::Layer(new)));
            if let Some(mut x) = self.out.layer_mut(new) {
                let results = [
                    ("LayerMut::set_name", x.set_name(l.name())),
                    ("LayerMut::set_visible", x.set_visible(l.visible())),
                    ("LayerMut::set_color", x.set_color(l.color())),
                    ("LayerMut::set_line_style", x.set_line_style(l.line_style())),
                    (
                        "LayerMut::set_page_behavior",
                        x.set_page_behavior(l.page_behavior()),
                    ),
                ];
                self.calls(results);
            }
        }
        // Each folder's layers in the folder's own order.
        for id in src.layer_folders() {
            let Some(f) = src.layer_folder(id) else {
                continue;
            };
            let Some(&folder) = self.h.folders.get(&id) else {
                continue;
            };
            for l in f.layers() {
                let new = self.layer(l);
                if let Some(mut x) = self.out.layer_mut(new) {
                    let r = x.set_folder(Some(folder));
                    self.call("LayerMut::set_folder", r);
                }
            }
        }
    }

    fn classifications_and_watermarks(&mut self) {
        let src = self.src;
        for x in src.classifications().filter_map(|i| src.classification(i)) {
            let r = self.out.add_classification(x.data().clone());
            self.call("add_classification", r);
        }
        for x in src.watermarks().filter_map(|i| src.watermark(i)) {
            let r = self.out.add_watermark(x.data().clone());
            self.call("add_watermark", r);
        }
    }

    fn styles(&mut self) {
        let src = self.src;
        for id in src.styles() {
            let Some(s) = src.style(id) else { continue };
            let made = self.out.add_style(s.name(), s.settings().clone());
            let Some(new) = self.call("add_style", made) else {
                continue;
            };
            self.h.styles.insert(id, new);
            self.made.push((OwnerId::Style(id), OwnerId::Style(new)));
            if let Some(mut x) = self.out.style_mut(new) {
                let results = [
                    (
                        "StyleMut::set_description",
                        x.set_description(s.description()),
                    ),
                    (
                        "StyleMut::set_watermarks",
                        x.set_watermarks(s.watermarks().to_vec()),
                    ),
                    ("StyleMut::set_strokes", x.set_strokes(s.strokes().cloned())),
                    ("StyleMut::set_items", x.set_items(s.items().to_vec())),
                ];
                self.calls(results);
            }
        }
    }

    fn definition_properties(&mut self, id: DefinitionId, new: DefinitionId) {
        let src = self.src;
        let Some(d) = src.definition(id) else { return };
        let Some(mut x) = self.out.definition_mut(new) else {
            return;
        };
        let results = [
            ("DefinitionMut::set_name", x.set_name(d.name())),
            (
                "DefinitionMut::set_description",
                x.set_description(d.description()),
            ),
            (
                "DefinitionMut::set_source_path",
                x.set_source_path(d.source_path()),
            ),
            ("DefinitionMut::set_point", x.set_point(d.point())),
            (
                "DefinitionMut::set_behavior",
                x.set_behavior(d.behavior().clone()),
            ),
            (
                "DefinitionMut::set_timestamp",
                x.set_timestamp(d.timestamp()),
            ),
            (
                "DefinitionMut::set_thumbnail",
                x.set_thumbnail(d.thumbnail().map(<[u8]>::to_vec)),
            ),
            (
                "DefinitionMut::set_thumbnail_camera",
                x.set_thumbnail_camera(d.thumbnail_camera()),
            ),
        ];
        self.calls(results);
    }

    fn add_definition(&mut self, id: DefinitionId) -> Option<DefinitionId> {
        let d = self.src.definition(id)?;
        let made = self.out.add_definition(d.name(), d.kind());
        let new = self.call("add_definition", made)?;
        self.h.definitions.insert(id, new);
        self.made
            .push((OwnerId::Definition(id), OwnerId::Definition(new)));
        self.definition_properties(id, new);
        Some(new)
    }

    /// Makes the definitions and fills every container but for the
    /// annotations; the containers filled, source and new.
    fn containers(&mut self) -> Vec<(Entities, Entities)> {
        let src = self.src;
        let kind = |d: DefinitionId| src.definition(d).map(|x| x.kind());
        // How often each definition is placed, and where last.
        let mut placed: HashMap<DefinitionId, (usize, Entities)> = HashMap::new();
        let all =
            std::iter::once(Entities::Root).chain(src.definitions().map(Entities::Definition));
        for within in all {
            for i in src.instances(within) {
                if let Some(d) = src.instance(i).and_then(|i| i.definition()) {
                    let entry = placed.entry(d).or_insert((0, within));
                    entry.0 += 1;
                    entry.1 = within;
                }
            }
        }
        // A group placed once, outside itself, is made by `add_group`.
        let groups: HashSet<DefinitionId> = src
            .definitions()
            .filter(|&d| kind(d) == Some(DefinitionKind::Group))
            .filter(|d| {
                placed
                    .get(d)
                    .is_some_and(|&(n, within)| n == 1 && within != Entities::Definition(*d))
            })
            .collect();
        let mut queue = VecDeque::new();
        for d in src.definitions() {
            if kind(d) != Some(DefinitionKind::Image) && !groups.contains(&d) {
                if let Some(new) = self.add_definition(d) {
                    queue.push_back((Entities::Definition(d), Entities::Definition(new)));
                }
            }
        }
        queue.push_back((Entities::Root, Entities::Root));
        let mut done = Vec::new();
        loop {
            while let Some((from, to)) = queue.pop_front() {
                self.geometry(from, to);
                self.images(from, to);
                self.instances(from, to, &groups, &mut queue);
                done.push((from, to));
            }
            // Groups that no filled container places.
            let left = groups
                .iter()
                .copied()
                .filter(|d| !self.h.definitions.contains_key(d))
                .min();
            let Some(left) = left else { break };
            let Some(new) = self.add_definition(left) else {
                break;
            };
            queue.push_back((Entities::Definition(left), Entities::Definition(new)));
        }
        done
    }

    /// Edges, faces, curves, guides, guide points, polylines and section
    /// planes of one container, each kind in the source's order.
    fn geometry(&mut self, from: Entities, to: Entities) {
        let src = self.src;
        for id in src.edges(from) {
            let Some(e) = src.edge(id) else { continue };
            let [a, b] = e.ends().map(|v| src.point(v));
            let (Some(a), Some(b)) = (a, b) else { continue };
            let made = self.out.add_edge(to, a, b);
            let Some(new) = self.call("add_edge", made) else {
                continue;
            };
            self.h.edges.insert(id, new);
            self.made.push((OwnerId::Edge(id), OwnerId::Edge(new)));
            self.edge_properties(id, new);
        }
        for id in src.faces(from) {
            let Some(f) = src.face(id) else { continue };
            let outer: Vec<[f64; 3]> = f.outer().points().collect();
            let holes: Vec<Vec<[f64; 3]>> = f.holes().map(|h| h.points().collect()).collect();
            let holes: Vec<&[[f64; 3]]> = holes.iter().map(Vec::as_slice).collect();
            let made = self.out.add_face(to, &outer, &holes);
            let Some(new) = self.call("add_face", made) else {
                continue;
            };
            self.h.faces.insert(id, new);
            self.made.push((OwnerId::Face(id), OwnerId::Face(new)));
            self.face_properties(id, new);
        }
        self.vertices(from, to);
        for id in src.curves(from) {
            let Some(c) = src.curve(id) else { continue };
            let edges: Vec<EdgeId> = c
                .edges()
                .iter()
                .filter_map(|e| self.h.edges.get(e).copied())
                .collect();
            let made = self.out.add_curve(to, &edges, c.arc());
            if let Some(new) = self.call("add_curve", made) {
                self.h.curves.insert(id, new);
                self.made.push((OwnerId::Curve(id), OwnerId::Curve(new)));
            }
        }
        for id in src.guides(from) {
            let Some(g) = src.guide(id) else { continue };
            let mut data = g.data();
            data.layer = self.layer_opt(data.layer);
            data.material = self.material(data.material);
            let made = self.out.add_guide(to, g.point(), g.direction(), data);
            if let Some(new) = self.call("add_guide", made) {
                self.h.guides.insert(id, new);
                self.made.push((OwnerId::Guide(id), OwnerId::Guide(new)));
            }
        }
        for id in src.guide_points(from) {
            let Some(g) = src.guide_point(id) else {
                continue;
            };
            let made = self.out.add_guide_point(to, g.point());
            let Some(new) = self.call("add_guide_point", made) else {
                continue;
            };
            self.h.guide_points.insert(id, new);
            self.made
                .push((OwnerId::GuidePoint(id), OwnerId::GuidePoint(new)));
            let (layer, material) = (self.layer(g.layer()), self.material(g.material()));
            if let Some(mut x) = self.out.guide_point_mut(new) {
                let results = [
                    ("GuidePointMut::set_anchor", x.set_anchor(g.anchor())),
                    ("GuidePointMut::set_hidden", x.set_hidden(g.hidden())),
                    (
                        "GuidePointMut::set_casts_shadows",
                        x.set_casts_shadows(g.casts_shadows()),
                    ),
                    (
                        "GuidePointMut::set_receives_shadows",
                        x.set_receives_shadows(g.receives_shadows()),
                    ),
                    ("GuidePointMut::set_layer", x.set_layer(layer)),
                    ("GuidePointMut::set_material", x.set_material(material)),
                ];
                self.calls(results);
            }
        }
        for id in src.polylines(from) {
            let Some(p) = src.polyline(id) else { continue };
            let made = self.out.add_polyline(to, &p.points());
            let Some(new) = self.call("add_polyline", made) else {
                continue;
            };
            self.h.polylines.insert(id, new);
            self.made
                .push((OwnerId::Polyline(id), OwnerId::Polyline(new)));
            let (layer, material) = (self.layer(p.layer()), self.material(p.material()));
            if let Some(mut x) = self.out.polyline_mut(new) {
                let results = [
                    ("PolylineMut::set_hidden", x.set_hidden(p.hidden())),
                    (
                        "PolylineMut::set_casts_shadows",
                        x.set_casts_shadows(p.casts_shadows()),
                    ),
                    (
                        "PolylineMut::set_receives_shadows",
                        x.set_receives_shadows(p.receives_shadows()),
                    ),
                    ("PolylineMut::set_layer", x.set_layer(layer)),
                    ("PolylineMut::set_material", x.set_material(material)),
                ];
                self.calls(results);
            }
        }
        for id in src.section_planes(from) {
            let Some(p) = src.section_plane(id) else {
                continue;
            };
            let made = self.out.add_section_plane(to, p.plane());
            let Some(new) = self.call("add_section_plane", made) else {
                continue;
            };
            self.h.sections.insert(id, new);
            self.made
                .push((OwnerId::SectionPlane(id), OwnerId::SectionPlane(new)));
            let (layer, material) = (self.layer(p.layer()), self.material(p.material()));
            let hatch = self.hatch(p.hatch());
            if let Some(mut x) = self.out.section_plane_mut(new) {
                let results = [
                    ("SectionPlaneMut::set_name", x.set_name(p.name())),
                    ("SectionPlaneMut::set_symbol", x.set_symbol(p.symbol())),
                    ("SectionPlaneMut::set_hidden", x.set_hidden(p.hidden())),
                    (
                        "SectionPlaneMut::set_casts_shadows",
                        x.set_casts_shadows(p.casts_shadows()),
                    ),
                    (
                        "SectionPlaneMut::set_receives_shadows",
                        x.set_receives_shadows(p.receives_shadows()),
                    ),
                    ("SectionPlaneMut::set_layer", x.set_layer(layer)),
                    ("SectionPlaneMut::set_material", x.set_material(material)),
                    ("SectionPlaneMut::set_hatch", x.set_hatch(hatch)),
                ];
                self.calls(results);
            }
        }
        if let Some(active) = src.active_section_plane(from) {
            if let Some(&new) = self.h.sections.get(&active) {
                let r = self.out.set_active_section_plane(to, Some(new));
                self.call("set_active_section_plane", r);
            }
        }
    }

    fn edge_properties(&mut self, id: EdgeId, new: EdgeId) {
        let src = self.src;
        let Some(e) = src.edge(id) else { return };
        let (layer, material) = (self.layer(e.layer()), self.material(e.material()));
        if let Some(mut x) = self.out.edge_mut(new) {
            let results = [
                ("EdgeMut::set_soft", x.set_soft(e.soft())),
                ("EdgeMut::set_smooth", x.set_smooth(e.smooth())),
                ("EdgeMut::set_hidden", x.set_hidden(e.hidden())),
                (
                    "EdgeMut::set_casts_shadows",
                    x.set_casts_shadows(e.casts_shadows()),
                ),
                (
                    "EdgeMut::set_receives_shadows",
                    x.set_receives_shadows(e.receives_shadows()),
                ),
                ("EdgeMut::set_layer", x.set_layer(layer)),
                ("EdgeMut::set_material", x.set_material(material)),
                (
                    "EdgeMut::set_textures",
                    x.set_textures(e.textures().to_vec()),
                ),
            ];
            self.calls(results);
        }
    }

    fn face_properties(&mut self, id: FaceId, new: FaceId) {
        let src = self.src;
        let Some(f) = src.face(id) else { return };
        let layer = self.layer(f.layer());
        let front = self.material(f.front_material());
        let back = self.material(f.back_material());
        if let Some(mut x) = self.out.face_mut(new) {
            let results = [
                ("FaceMut::set_front_material", x.set_front_material(front)),
                ("FaceMut::set_back_material", x.set_back_material(back)),
                (
                    "FaceMut::set_textures",
                    x.set_textures(f.textures().to_vec()),
                ),
                ("FaceMut::set_hidden", x.set_hidden(f.hidden())),
                (
                    "FaceMut::set_casts_shadows",
                    x.set_casts_shadows(f.casts_shadows()),
                ),
                (
                    "FaceMut::set_receives_shadows",
                    x.set_receives_shadows(f.receives_shadows()),
                ),
                ("FaceMut::set_layer", x.set_layer(layer)),
            ];
            self.calls(results);
        }
    }

    /// Ties each vertex of a source container to the new vertex at its
    /// point. A vertex on no edge has none: no call makes one.
    fn vertices(&mut self, from: Entities, to: Entities) {
        let src = self.src;
        let at: HashMap<[u64; 3], VertexId> = self
            .out
            .vertices(to)
            .filter_map(|v| Some((bits(self.out.point(v)?), v)))
            .collect();
        for id in src.vertices(from) {
            if let Some(&new) = src.point(id).and_then(|p| at.get(&bits(p))) {
                self.h.vertices.insert(id, new);
                self.made.push((OwnerId::Vertex(id), OwnerId::Vertex(new)));
            }
        }
    }

    fn images(&mut self, from: Entities, to: Entities) {
        let src = self.src;
        for id in src.images(from) {
            let Some(i) = src.image(id) else { continue };
            let made = self
                .out
                .add_image(to, i.image().to_vec(), i.size(), i.transform());
            let Some((definition, new)) = self.call("add_image", made) else {
                continue;
            };
            self.h.images.insert(id, new);
            self.made.push((OwnerId::Image(id), OwnerId::Image(new)));
            let layer = self.layer(i.layer());
            let material = self.material(i.material());
            if let Some(mut x) = self.out.image_mut(new) {
                let results = [
                    ("ImageMut::set_name", x.set_name(i.name())),
                    ("ImageMut::set_material", x.set_material(material)),
                    ("ImageMut::set_locked", x.set_locked(i.locked())),
                    ("ImageMut::set_hidden", x.set_hidden(i.hidden())),
                    (
                        "ImageMut::set_casts_shadows",
                        x.set_casts_shadows(i.casts_shadows()),
                    ),
                    (
                        "ImageMut::set_receives_shadows",
                        x.set_receives_shadows(i.receives_shadows()),
                    ),
                    ("ImageMut::set_layer", x.set_layer(layer)),
                ];
                self.calls(results);
            }
            if let Some(source) = i.definition() {
                self.image_definition(source, definition);
            }
        }
    }

    /// Gives the definition `add_image` made what the source's holds. Its
    /// entities are made already, so only their properties are set.
    fn image_definition(&mut self, id: DefinitionId, new: DefinitionId) {
        let src = self.src;
        self.h.definitions.entry(id).or_insert(new);
        self.made
            .push((OwnerId::Definition(id), OwnerId::Definition(new)));
        self.definition_properties(id, new);
        let (from, to) = (Entities::Definition(id), Entities::Definition(new));
        self.vertices(from, to);
        // The image's material is the one on the new face.
        let painted =
            |m: &Model, within: Entities| m.faces(within).find_map(|f| m.face(f)?.front_material());
        if let (Some(old), Some(made)) = (painted(src, from), painted(&self.out, to)) {
            if let std::collections::hash_map::Entry::Vacant(e) = self.h.materials.entry(old) {
                e.insert(made);
                self.made
                    .push((OwnerId::Material(old), OwnerId::Material(made)));
                if let (Some(m), Some(mut x)) = (src.material(old), self.out.material_mut(made)) {
                    let r = x.set_name(m.name());
                    self.call("MaterialMut::set_name", r);
                }
                self.material_properties(old, made);
            }
        }
        let ends = |m: &Model, e: EdgeId| {
            let mut ends = m.edge(e)?.ends().map(|v| m.point(v).map(bits));
            ends.sort();
            Some(ends)
        };
        for old in src.edges(from) {
            let found = self
                .out
                .edges(to)
                .find(|&e| ends(&self.out, e) == ends(src, old));
            if let Some(found) = found {
                self.h.edges.insert(old, found);
                self.made.push((OwnerId::Edge(old), OwnerId::Edge(found)));
                self.edge_properties(old, found);
            }
        }
        // One face on each side.
        let faces: Vec<(FaceId, FaceId)> = src.faces(from).zip(self.out.faces(to)).collect();
        for (old, found) in faces {
            self.h.faces.insert(old, found);
            self.made.push((OwnerId::Face(old), OwnerId::Face(found)));
            self.face_properties(old, found);
        }
    }

    fn instances(
        &mut self,
        from: Entities,
        to: Entities,
        groups: &HashSet<DefinitionId>,
        queue: &mut VecDeque<(Entities, Entities)>,
    ) {
        let src = self.src;
        for id in src.instances(from) {
            let Some(i) = src.instance(id) else { continue };
            let Some(definition) = i.definition() else {
                continue;
            };
            let grouped =
                groups.contains(&definition) && !self.h.definitions.contains_key(&definition);
            let new = if grouped {
                let made = self.out.add_group(to, i.name(), i.transform());
                let Some((d, new)) = self.call("add_group", made) else {
                    continue;
                };
                self.h.definitions.insert(definition, d);
                self.made
                    .push((OwnerId::Definition(definition), OwnerId::Definition(d)));
                self.definition_properties(definition, d);
                queue.push_back((Entities::Definition(definition), Entities::Definition(d)));
                new
            } else {
                let Some(&d) = self.h.definitions.get(&definition) else {
                    continue;
                };
                let made = self.out.add_instance(to, d, i.transform());
                let Some(new) = self.call("add_instance", made) else {
                    continue;
                };
                new
            };
            self.h.instances.insert(id, new);
            self.made
                .push((OwnerId::Instance(id), OwnerId::Instance(new)));
            let (layer, material) = (self.layer(i.layer()), self.material(i.material()));
            let hatch = self.hatch(i.hatch());
            if let Some(mut x) = self.out.instance_mut(new) {
                let results = [
                    ("InstanceMut::set_name", x.set_name(i.name())),
                    ("InstanceMut::set_material", x.set_material(material)),
                    ("InstanceMut::set_layer", x.set_layer(layer)),
                    ("InstanceMut::set_hidden", x.set_hidden(i.hidden())),
                    (
                        "InstanceMut::set_casts_shadows",
                        x.set_casts_shadows(i.casts_shadows()),
                    ),
                    (
                        "InstanceMut::set_receives_shadows",
                        x.set_receives_shadows(i.receives_shadows()),
                    ),
                    ("InstanceMut::set_locked", x.set_locked(i.locked())),
                    ("InstanceMut::set_hatch", x.set_hatch(hatch)),
                ];
                self.calls(results);
            }
        }
    }

    fn path(&self, path: &[InstanceId]) -> Option<Vec<InstanceId>> {
        path.iter()
            .map(|i| self.h.instances.get(i).copied())
            .collect()
    }

    /// The anchor with the new handles; one that names something that was
    /// not made is left unattached.
    fn anchor(&self, anchor: Anchor) -> Anchor {
        let one = |e: EntityId, p: &[InstanceId]| Some((self.entity(e)?, self.path(p)?));
        let mapped = match &anchor {
            Anchor::Vertex { entity, path } => {
                one(*entity, path).map(|(entity, path)| Anchor::Vertex { entity, path })
            }
            Anchor::EdgeMidpoint { entity, path } => {
                one(*entity, path).map(|(entity, path)| Anchor::EdgeMidpoint { entity, path })
            }
            Anchor::OnEdge {
                entity,
                path,
                parameter,
            } => one(*entity, path).map(|(entity, path)| Anchor::OnEdge {
                entity,
                path,
                parameter: *parameter,
            }),
            Anchor::OnFace {
                entity,
                path,
                point,
            } => one(*entity, path).map(|(entity, path)| Anchor::OnFace {
                entity,
                path,
                point: *point,
            }),
            Anchor::EdgesMeet {
                first,
                first_path,
                second,
                second_path,
                point,
            } => one(*first, first_path).zip(one(*second, second_path)).map(
                |((first, first_path), (second, second_path))| Anchor::EdgesMeet {
                    first,
                    first_path,
                    second,
                    second_path,
                    point: *point,
                },
            ),
            Anchor::ArcCenter { entity, path } => {
                one(*entity, path).map(|(entity, path)| Anchor::ArcCenter { entity, path })
            }
            // Nothing, a point, or an anchor kept as the file has it.
            _ => return anchor.clone(),
        };
        mapped.unwrap_or(Anchor::None)
    }

    /// Texts, dimensions and radial dimensions, after every container is
    /// filled: a path leads into another container.
    fn annotations(&mut self, from: Entities, to: Entities) {
        let src = self.src;
        for id in src.texts(from) {
            let Some(t) = src.text(id) else { continue };
            let mut data = t.data();
            data.layer = self.layer_opt(data.layer);
            data.material = self.material(data.material);
            data.font = self.font(data.font);
            let anchor = self.anchor(t.anchor());
            let made = self.out.add_text(to, t.content(), anchor, data);
            if let Some(new) = self.call("add_text", made) {
                self.h.texts.insert(id, new);
                self.made.push((OwnerId::Text(id), OwnerId::Text(new)));
            }
        }
        for id in src.dimensions(from) {
            let Some(d) = src.dimension(id) else { continue };
            let mut data = d.data();
            data.layer = self.layer_opt(data.layer);
            data.material = self.material(data.material);
            data.font = self.font(data.font);
            let (start, end) = (self.anchor(d.start()), self.anchor(d.end()));
            let made = self.out.add_dimension(to, start, end, data);
            if let Some(new) = self.call("add_dimension", made) {
                self.h.dimensions.insert(id, new);
                self.made
                    .push((OwnerId::Dimension(id), OwnerId::Dimension(new)));
            }
        }
        for id in src.radial_dimensions(from) {
            let Some(d) = src.radial_dimension(id) else {
                continue;
            };
            // One that holds its arc and names no edge has no call.
            let Some(edge) = d.edge().and_then(|e| self.h.edges.get(&e).copied()) else {
                continue;
            };
            let mut data = d.data();
            data.layer = self.layer_opt(data.layer);
            data.material = self.material(data.material);
            data.font = self.font(data.font);
            let made = self.out.add_radial_dimension(to, edge, data);
            if let Some(new) = self.call("add_radial_dimension", made) {
                self.h.radials.insert(id, new);
                self.made
                    .push((OwnerId::RadialDimension(id), OwnerId::RadialDimension(new)));
            }
        }
    }

    /// After the annotations: a pair may name one.
    fn relationships(&mut self, from: Entities, to: Entities) {
        for (a, b) in self.src.relationships(from) {
            let (Some(a), Some(b)) = (self.entity(a), self.entity(b)) else {
                continue;
            };
            let r = self.out.add_relationship(to, a, b);
            self.call("add_relationship", r);
        }
    }

    fn attributes(&mut self, from: OwnerId, to: OwnerId) {
        let held: Vec<Dictionary> = self.src.attributes(from).into_iter().cloned().collect();
        if !held.is_empty() {
            let r = self.out.set_attributes(to, held);
            self.call("set_attributes", r);
        }
    }

    fn entity_attributes(&mut self) {
        self.attributes(OwnerId::Model, OwnerId::Model);
        for (from, to) in std::mem::take(&mut self.made) {
            self.attributes(from, to);
        }
    }

    fn scenes(&mut self) {
        let src = self.src;
        for id in src.scenes() {
            let Some(s) = src.scene(id) else { continue };
            let made = self.out.add_scene(s.name());
            let Some(new) = self.call("add_scene", made) else {
                continue;
            };
            self.h.scenes.insert(id, new);
            self.scene(id, new);
        }
    }

    fn scene(&mut self, id: SceneId, new: SceneId) {
        let src = self.src;
        let Some(s) = src.scene(id) else { return };
        let saved = s.saved();
        let entities: Vec<EntityId> = s
            .hidden_entities()
            .into_iter()
            .filter_map(|e| self.entity(e))
            .collect();
        let layers: Vec<LayerId> = s.hidden_layers().iter().map(|&l| self.layer(l)).collect();
        let planes: Vec<SectionPlaneId> = s
            .active_section_planes()
            .iter()
            .filter_map(|p| self.h.sections.get(p).copied())
            .collect();
        let style = s.style().and_then(|x| self.h.styles.get(&x).copied());
        let environment = s
            .environment()
            .and_then(|e| self.h.environments.get(&e).copied());
        let extras = s.page_extras();
        let folders: Vec<LayerFolderId> = extras
            .iter()
            .flat_map(|x| &x.hidden_layer_folders)
            .filter_map(|f| self.h.folders.get(f).copied())
            .collect();
        let hides = SceneProperties::HIDDEN_GEOMETRY
            | SceneProperties::HIDDEN_GEOMETRY_2
            | SceneProperties::HIDDEN_OBJECTS;
        let Some(mut x) = self.out.scene_mut(new) else {
            return;
        };
        // A setter saves its property, so each is called only for one the
        // source's scene saves; the style's name is kept by a scene that does
        // not save style and fog. `set_saved`, last, gives the word itself.
        let mut results = vec![(
            "SceneMut::set_description",
            x.set_description(s.description()),
        )];
        if saved.has(SceneProperties::CAMERA) {
            results.push(("SceneMut::set_camera", x.set_camera(s.camera())));
        }
        if saved.has(SceneProperties::SHADOWS) {
            results.push(("SceneMut::set_shadows", x.set_shadows(s.shadows().cloned())));
        }
        if saved.has(SceneProperties::AXES) {
            results.push(("SceneMut::set_axes", x.set_axes(s.axes())));
        }
        if saved.has(SceneProperties::STYLE_AND_FOG) {
            results.push((
                "SceneMut::set_rendering",
                x.set_rendering(s.rendering().cloned()),
            ));
        }
        if style.is_some() {
            results.push(("SceneMut::set_style", x.set_style(style)));
        }
        if saved.has(hides) {
            results.push((
                "SceneMut::set_hidden_entities",
                x.set_hidden_entities(Some(&entities)),
            ));
        }
        if saved.has(SceneProperties::VISIBLE_LAYERS) {
            results.push((
                "SceneMut::set_hidden_layers",
                x.set_hidden_layers(Some(&layers)),
            ));
            if !folders.is_empty() {
                results.push((
                    "SceneMut::set_hidden_folders",
                    x.set_hidden_folders(&folders),
                ));
            }
        }
        if saved.has(SceneProperties::ACTIVE_SECTION_PLANES) {
            results.push((
                "SceneMut::set_active_section_planes",
                x.set_active_section_planes(Some(&planes)),
            ));
        }
        if environment.is_some() && s.saves_environment() {
            results.push(("SceneMut::set_environment", x.set_environment(environment)));
        }
        results.push((
            "SceneMut::set_in_animation",
            x.set_in_animation(s.in_animation()),
        ));
        results.push((
            "SceneMut::set_thumbnail",
            x.set_thumbnail(s.thumbnail().map(<[u8]>::to_vec)),
        ));
        results.push((
            "SceneMut::set_match_photo",
            x.set_match_photo(s.match_photo().cloned()),
        ));
        if let Some(extras) = &extras {
            results.push((
                "SceneMut::set_display_name",
                x.set_display_name(extras.display_name.as_deref()),
            ));
            results.push((
                "SceneMut::set_transition_s",
                x.set_transition_s(extras.transition_s),
            ));
            results.push(("SceneMut::set_delay_s", x.set_delay_s(extras.delay_s)));
        }
        results.push(("SceneMut::set_saved", x.set_saved(saved)));
        results.push((
            "SceneMut::set_stream_flags",
            x.set_stream_flags(s.stream_flags()),
        ));
        for (call, r) in results {
            self.call(call, r);
        }
    }

    fn snaps_and_procedures(&mut self) {
        let src = self.src;
        for s in src.snaps().filter_map(|i| src.snap(i)) {
            let definition = s
                .definition()
                .and_then(|d| self.h.definitions.get(&d).copied());
            let r = self.out.add_snap(definition, s.data());
            self.call("add_snap", r);
        }
        // Before the procedures, so that the registry keeps its order.
        for k in src.procedure_kinds() {
            let r = self
                .out
                .set_procedure_kind_description(&k.name, &k.description);
            self.call("set_procedure_kind_description", r);
        }
        for p in src.procedures().filter_map(|i| src.procedure(i)) {
            let Some(definition) = p
                .definition()
                .and_then(|d| self.h.definitions.get(&d).copied())
            else {
                continue;
            };
            let mut data = p.data();
            for r in &mut data.results {
                r.definition = r
                    .definition
                    .and_then(|d| self.h.definitions.get(&d).copied());
                r.material = self.material(r.material);
                r.layer = self.layer_opt(r.layer);
            }
            let r = self.out.add_procedure(definition, data);
            self.call("add_procedure", r);
        }
    }

    fn settings(&mut self) {
        let src = self.src;
        let text = src.text_defaults().map(|mut d| {
            d.font = self.font(d.font);
            d.screen_font = self.font(d.screen_font);
            d
        });
        let dimension = src.dimension_defaults().map(|mut d| {
            d.font = self.font(d.font);
            d
        });
        let environment = src
            .current_environment()
            .and_then(|e| self.h.environments.get(&e).copied());
        let material = self.material(src.current_material());
        let layer = self.layer(src.active_layer());
        let style = src
            .active_style()
            .and_then(|s| self.h.styles.get(&s).copied());
        let scene = src
            .selected_scene()
            .and_then(|s| self.h.scenes.get(&s).copied());
        let out = &mut self.out;
        let results = [
            ("set_camera", out.set_camera(src.camera())),
            ("set_axes", out.set_axes(src.axes())),
            ("set_rendering", out.set_rendering(src.rendering().cloned())),
            ("set_shadows", out.set_shadows(src.shadows().cloned())),
            ("set_units", out.set_units(src.units().clone())),
            ("set_animation", out.set_animation(src.animation().clone())),
            (
                "set_anti_aliased_textures",
                out.set_anti_aliased_textures(src.anti_aliased_textures()),
            ),
            ("set_text_defaults", out.set_text_defaults(text)),
            (
                "set_dimension_defaults",
                out.set_dimension_defaults(dimension),
            ),
            (
                "set_coordinate_reference",
                out.set_coordinate_reference(src.coordinate_reference().cloned()),
            ),
            (
                "set_render_hatch",
                out.set_render_hatch(src.render_hatch().cloned()),
            ),
            (
                "set_thumbnail",
                out.set_thumbnail(src.thumbnail().map(<[u8]>::to_vec)),
            ),
            (
                "set_preview",
                out.set_preview(src.preview().map(<[u8]>::to_vec)),
            ),
            (
                "set_current_environment",
                out.set_current_environment(environment),
            ),
            ("set_current_material", out.set_current_material(material)),
            ("set_active_layer", out.set_active_layer(layer)),
            ("set_active_style", out.set_active_style(style)),
            // After the active style, which renames a held record.
            (
                "set_current_style",
                out.set_current_style(src.current_style().cloned()),
            ),
            ("set_selected_scene", out.set_selected_scene(scene)),
        ];
        self.calls(results);
        // After the current-settings record, which holds the same flag.
        self.out.set_style_modified(src.style_modified());
        if let Some(location) = src.geo_location() {
            let r = self.out.set_geo_location(Some(location));
            self.call("set_geo_location", r);
        }
    }

    /// The dictionaries of the settings and lists, and of the scenes.
    fn settings_attributes(&mut self) {
        for owner in [
            OwnerId::RenderingOptions,
            OwnerId::CurrentStyle,
            OwnerId::Axes,
            OwnerId::ShadowInfo,
            OwnerId::Materials,
            OwnerId::Layers,
            OwnerId::Definitions,
            OwnerId::Scenes,
            OwnerId::Styles,
            OwnerId::LineStyles,
            OwnerId::HatchPatterns,
            OwnerId::Environments,
        ] {
            self.attributes(owner, owner);
        }
        for i in 0..LINE_STYLES {
            self.attributes(OwnerId::LineStyle(i), OwnerId::LineStyle(i));
        }
        let src = self.src;
        for id in src.scenes() {
            let Some(&new) = self.h.scenes.get(&id) else {
                continue;
            };
            self.attributes(OwnerId::Scene(id), OwnerId::Scene(new));
            self.attributes(OwnerId::SceneRendering(id), OwnerId::SceneRendering(new));
            self.attributes(OwnerId::SceneShadowInfo(id), OwnerId::SceneShadowInfo(new));
            self.attributes(OwnerId::SceneAxes(id), OwnerId::SceneAxes(new));
        }
    }
}
