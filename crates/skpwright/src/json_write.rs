//! A model as JSON text: its stored state, printed as it stands. What the
//! text looks like is in [`json_tables`](crate::json_tables); this is the
//! printer and what it looks up in the model.

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use crate::carried::Print;
use crate::edit_scene::NOT_SAVED;
use crate::handles::Container;
use crate::index::{Kind, NOT_VERTICES};
use crate::json_refs::{Id, Place, RunPid, SectionPid, Within};
use crate::json_section::Roster;
use crate::json_shape::{Codec, Fields, List, Scalar};
use crate::json_tables::{
    owner_parts, ClassificationJson, CurveElement, CurveJson, DefinitionJson, DimensionJson,
    EdgeElement, EdgeJson, Element, EnvironmentJson, FaceJson, FolderElement, FolderJson, FontJson,
    GuideJson, GuidePointJson, HatchPatternJson, ImageElement, ImageJson, InstanceElement,
    InstanceJson, LayerElement, LayerJson, Links, LinksJson, MaterialElement, MaterialJson,
    ModelJson, OwnerJson, PolylineJson, ProcedureJson, RadialDimensionJson, RowElement, RowJson,
    SceneElement, SceneJson, SectionPlaneJson, SideLists, SideListsJson, SnapJson, SourceJson,
    StyleJson, TextJson, WatermarkFields, WatermarkJson,
};
use crate::settings::Anchor as RawAnchor;
use crate::stream_build::inch_v;
use crate::tables::{folders, Elem};
use crate::{
    Anchor, DefinitionId, Dictionary, Entities, EntityId, GeometryRun, JsonOptions, LayerFolder,
    Model, Owner, RawModel, Value, METERS_PER_INCH,
};

/// The printer.
pub(crate) struct Writer<'m> {
    pub(crate) out: String,
    binary: bool,
    model: Option<&'m Model>,
    /// The run whose elements are written.
    pub(crate) run: usize,
    /// The container of the annotation written.
    pub(crate) within: Option<Entities>,
    /// The first definition of each link key, the first key of each linked
    /// definition, and the definition each map index names.
    pub(crate) definition_of_key: HashMap<u32, usize>,
    pub(crate) key_of_definition: HashMap<usize, u32>,
    pub(crate) definition_of_map: HashMap<usize, usize>,
    /// The persistent id of each watermark, where the elements hold them.
    pub(crate) watermarks: HashMap<Print, u32>,
    pub(crate) roster: Roster,
}

/// The map index each definition is named by: its own, or for one without
/// the lowest key that links it.
pub(crate) fn map_index_of(own: Option<usize>, key: Option<u32>) -> Option<usize> {
    own.or_else(|| key.map(|k| k as usize))
}

/// The lowest key that links each definition.
pub(crate) fn lowest_keys(links: &[(u32, usize)]) -> HashMap<usize, u32> {
    let mut out: HashMap<usize, u32> = HashMap::new();
    for &(key, at) in links {
        out.entry(at)
            .and_modify(|k| *k = (*k).min(key))
            .or_insert(key);
    }
    out
}

impl<'m> Writer<'m> {
    /// A printer of values that name nothing.
    pub(crate) fn bare() -> Writer<'static> {
        Writer {
            out: String::new(),
            binary: true,
            model: None,
            run: 0,
            within: None,
            definition_of_key: HashMap::new(),
            key_of_definition: HashMap::new(),
            definition_of_map: HashMap::new(),
            watermarks: HashMap::new(),
            roster: Roster::default(),
        }
    }

    pub(crate) fn new(model: &'m Model, options: &JsonOptions) -> Writer<'m> {
        let raw = &model.raw;
        let mut w = Writer {
            binary: options.binary,
            model: Some(model),
            key_of_definition: lowest_keys(&raw.definition_links),
            ..Writer::bare()
        };
        for &(key, at) in &raw.definition_links {
            w.definition_of_key.entry(key).or_insert(at);
        }
        for (at, d) in raw.definitions.iter().enumerate() {
            let key = w.key_of_definition.get(&at).copied();
            if let Some(map) = map_index_of(d.map_index, key) {
                w.definition_of_map.entry(map).or_insert(at);
            }
        }
        w
    }

    pub(crate) fn model(&self) -> Option<&'m Model> {
        self.model
    }

    // ---- text

    pub(crate) fn text(&mut self, text: &str) {
        self.out.push_str(text);
    }

    pub(crate) fn open(&mut self, c: char) {
        self.out.push(c);
    }

    pub(crate) fn close(&mut self, c: char) {
        self.out.push(c);
    }

    /// Start an element of an array. No element ends with a bracket that
    /// opens.
    pub(crate) fn item(&mut self) {
        if !self.out.ends_with('[') {
            self.out.push(',');
        }
    }

    /// Start a member of an object.
    pub(crate) fn key(&mut self, key: &str) {
        if !self.out.ends_with('{') {
            self.out.push(',');
        }
        self.string(key);
        self.out.push(':');
    }

    pub(crate) fn string(&mut self, text: &str) {
        self.out.push('"');
        for c in text.chars() {
            match c {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                c if u32::from(c) < 0x20 => {
                    // A string takes every write.
                    let _ = write!(self.out, "\\u{:04x}", u32::from(c));
                }
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }

    pub(crate) fn list<'v, T: 'v>(
        &mut self,
        items: impl Iterator<Item = &'v T>,
        mut write: impl FnMut(&T, &mut Writer<'m>),
    ) {
        self.open('[');
        for v in items {
            self.item();
            write(v, self);
        }
        self.close(']');
    }

    pub(crate) fn bytes(&mut self, bytes: &[u8]) {
        if self.binary {
            self.out.push('"');
            self.out.push_str(&crate::features::base64(bytes));
            self.out.push('"');
        } else {
            let _ = write!(self.out, "{{\"omitted\":{}}}", bytes.len());
        }
    }

    /// The member `key` with the object `write` fills, left out when it
    /// writes nothing.
    pub(crate) fn nested(&mut self, key: &str, write: impl FnOnce(&mut Writer<'m>)) {
        let start = self.out.len();
        self.key(key);
        self.open('{');
        let empty = self.out.len();
        write(self);
        if self.out.len() == empty {
            self.out.truncate(start);
        } else {
            self.close('}');
        }
    }

    // ---- labels

    /// The handle text of the element at `place`; for an element of a run no
    /// container owns, which has no handle, a text no handle has.
    pub(crate) fn label_text(&self, place: Place) -> Option<String> {
        let m = self.model?;
        let (raw, t) = (&m.raw, &m.tables);
        let Place { id, run, at } = place;
        let held = |table: &crate::tables::Table| table.id(at);
        let n = match id {
            Id::Material => held(&t.materials),
            Id::Layer => held(&t.layers),
            Id::LayerFolder => held(&t.folders),
            Id::Definition => held(&t.definitions),
            Id::Scene => held(&t.scenes),
            Id::Style => held(&t.styles),
            Id::Font => held(&t.fonts),
            Id::Watermark => held(&t.watermarks),
            Id::Classification => held(&t.classifications),
            Id::HatchPattern => held(&t.hatch_patterns),
            Id::Environment => held(&t.environments),
            Id::Snap => held(&t.snaps),
            Id::Procedure => held(&t.procedures),
            Id::Guide => held(&t.guides),
            Id::Text => held(&t.texts),
            Id::Dimension => held(&t.dimensions),
            Id::RadialDimension => held(&t.radial_dimensions),
            Id::Instance => {
                raw.geometry.get(run)?.placed.get(at)?;
                Some(t.instance_at(run, at).0)
            }
            Id::Image => {
                raw.geometry.get(run)?.images.get(at)?;
                Some(t.image_at(run, at).0)
            }
            Id::Vertex
            | Id::Edge
            | Id::Face
            | Id::Curve
            | Id::Polyline
            | Id::GuidePoint
            | Id::SectionPlane => {
                let held = raw.geometry.get(run)?;
                let (len, elem) = match id {
                    Id::Vertex => (held.mesh.vertices.len(), Elem::Vertex),
                    Id::Edge => (held.mesh.edges.len(), Elem::Edge),
                    Id::Face => (held.mesh.faces.len(), Elem::Face),
                    Id::Curve => (held.curves.len(), Elem::Curve),
                    Id::Polyline => (held.polylines.len(), Elem::Polyline),
                    Id::GuidePoint => (held.guide_points.len(), Elem::GuidePoint),
                    _ => (held.sections.len(), Elem::SectionPlane),
                };
                if at >= len {
                    return None;
                }
                let word = id.word();
                let Some(owner) = t.owner(run) else {
                    return Some(format!("{word}:run{run}/{at}"));
                };
                let n = t.elements.id(Container::of(owner), elem, at);
                return Some(match owner {
                    Entities::Root => format!("{word}:root/{n}"),
                    Entities::Definition(DefinitionId(d)) => format!("{word}:{d}/{n}"),
                });
            }
        };
        Some(format!("{}:{}", id.word(), n?))
    }

    /// The handle of the element at `place`, for one that has a handle.
    pub(crate) fn handle_text(&self, place: Place) -> Option<String> {
        let owned = |m: &Model| m.tables.owner(place.run).is_some();
        let in_run = matches!(
            place.id,
            Id::Vertex
                | Id::Edge
                | Id::Face
                | Id::Curve
                | Id::Polyline
                | Id::GuidePoint
                | Id::SectionPlane
        );
        self.label_text(place)
            .filter(|_| !in_run || self.model.is_some_and(owned))
    }

    /// Write the label of an element; `false`, and nothing, when there is no
    /// such element.
    pub(crate) fn label(&mut self, place: Place) -> bool {
        // The table of layers has a row for the default layer of a model that
        // lists none.
        let unlisted =
            place.id == Id::Layer && (self.model).is_none_or(|m| place.at >= m.raw.layers.len());
        match self.label_text(place).filter(|_| !unlisted) {
            Some(text) => {
                self.string(&text);
                true
            }
            None => false,
        }
    }

    /// Start the object of an element with its label, and count it.
    pub(crate) fn element(&mut self, place: Place) {
        let label = self.label_text(place).unwrap_or_default();
        self.roster.label(&label);
        self.open('{');
        self.key("id");
        self.string(&label);
    }

    // ---- what references name

    pub(crate) fn place_of(&self, id: EntityId) -> Option<Place> {
        use crate::Owner;
        let (id, run, at) = match self.model?.raw_owner(id.into())? {
            Owner::Vertex(r, i) => (Id::Vertex, r, i),
            Owner::Edge(r, i) => (Id::Edge, r, i),
            Owner::Face(r, i) => (Id::Face, r, i),
            Owner::Curve(r, i) => (Id::Curve, r, i),
            Owner::Instance(r, i) => (Id::Instance, r, i),
            Owner::Image(r, i) => (Id::Image, r, i),
            Owner::SectionPlane(r, i) => (Id::SectionPlane, r, i),
            Owner::GuidePoint(r, i) => (Id::GuidePoint, r, i),
            Owner::Polyline(r, i) => (Id::Polyline, r, i),
            Owner::Guide(i) => (Id::Guide, 0, i),
            Owner::Text(i) => (Id::Text, 0, i),
            Owner::Dimension(i) => (Id::Dimension, 0, i),
            Owner::RadialDimension(i) => (Id::RadialDimension, 0, i),
            _ => return None,
        };
        Some(Place { id, run, at })
    }

    pub(crate) fn pid_of(&self, id: EntityId) -> Option<u32> {
        let Place { id, run, at } = self.place_of(id)?;
        let raw = &self.model?.raw;
        let held = raw.geometry.get(run);
        match id {
            Id::Vertex => held?.mesh.vertex_pids.get(at).copied(),
            Id::Edge => held?.mesh.edges.get(at).map(|x| x.pid),
            Id::Face => held?.mesh.faces.get(at).map(|x| x.pid),
            Id::Curve => held?.curves.get(at).map(|x| x.pid),
            Id::Instance => held?.placed.get(at).map(|x| x.pid),
            Id::Image => held?.images.get(at).map(|x| x.pid),
            Id::SectionPlane => held?.sections.get(at).map(|x| x.pid),
            Id::GuidePoint => held?.guide_points.get(at).map(|x| x.pid),
            Id::Polyline => held?.polylines.get(at).map(|x| x.pid),
            Id::Guide => raw.guides.get(at).map(|x| x.pid),
            Id::Text => raw.texts.get(at).map(|x| x.pid),
            Id::Dimension => raw.dimensions.get(at).map(|x| x.pid),
            Id::RadialDimension => raw.radial_dimensions.get(at).map(|x| x.pid),
            _ => None,
        }
    }

    /// `id`, when the entity has the persistent id `pid`.
    fn with_pid(&self, id: EntityId, pid: u32) -> Option<Place> {
        (self.pid_of(id) == Some(pid)).then(|| self.place_of(id))?
    }

    /// The entity a persistent id names in the model.
    pub(crate) fn named(&self, pid: u32) -> Option<Place> {
        let id = (self.model?).named(pid).filter(|_| pid != 0)?;
        self.with_pid(id, pid)
    }

    /// The entity a persistent id names in the current run: a vertex only
    /// where nothing else has the id.
    pub(crate) fn in_run(&self, pid: u32) -> Option<Place> {
        let raw = &self.model?.raw;
        let kinds = NOT_VERTICES.into_iter().chain([Kind::Vertex]);
        (kinds.filter(|_| pid != 0)).find_map(|kind| {
            let id = match kind {
                Kind::Curve => Id::Curve,
                Kind::Edge => Id::Edge,
                Kind::Face => Id::Face,
                Kind::Instance => Id::Instance,
                Kind::Image => Id::Image,
                Kind::GuidePoint => Id::GuidePoint,
                Kind::Polyline => Id::Polyline,
                Kind::SectionPlane => Id::SectionPlane,
                Kind::Vertex => Id::Vertex,
                Kind::Guide | Kind::Text | Kind::Dimension | Kind::RadialDimension => return None,
            };
            let at = raw.first_in_run(self.run, kind, pid)?;
            Some(Place {
                id,
                run: self.run,
                at,
            })
        })
    }

    /// The first section plane with a persistent id in the current run.
    pub(crate) fn section_in_run(&self, pid: u32) -> Option<Place> {
        let raw = &self.model?.raw;
        let at = raw
            .first_in_run(self.run, Kind::SectionPlane, pid)
            .filter(|_| pid != 0)?;
        Some(Place {
            id: Id::SectionPlane,
            run: self.run,
            at,
        })
    }

    /// The first edge with a persistent id in the container of the annotation
    /// written.
    pub(crate) fn edge_within(&self, pid: u32) -> Option<Place> {
        let m = self.model?;
        let run = m.tables.run(self.within?)?;
        let at = (m.raw)
            .first_in_run(run, Kind::Edge, pid)
            .filter(|_| pid != 0)?;
        Some(Place {
            id: Id::Edge,
            run,
            at,
        })
    }

    /// The public form of an anchor of the annotation written.
    pub(crate) fn anchor(&self, anchor: &RawAnchor) -> Option<Anchor> {
        Some(self.model?.anchor_of(self.within, anchor))
    }
}

// ---- the document

/// Whether the elements of a list of `len` give the pairs back: each names
/// one, in order.
fn ascending<V>(list: &[(usize, V)], len: usize) -> bool {
    let in_order = list.windows(2).all(|w| match w {
        [a, b] => a.0 < b.0,
        _ => true,
    });
    in_order && list.last().is_none_or(|l| l.0 < len)
}

/// The value a list of pairs holds for the element at `at`, or nothing for a
/// list written on its own.
fn beside<V: Clone>(on_its_own: bool, list: &[(usize, V)], at: usize) -> Option<V> {
    if on_its_own {
        return None;
    }
    let found = list.binary_search_by_key(&at, |p| p.0).ok()?;
    list.get(found).map(|p| p.1.clone())
}

/// The ids of watermarks, in the order the elements of the document give
/// them, as the reader collects them.
pub(crate) fn watermark_ids(raw: &RawModel, held: &HashMap<Print, u32>) -> Vec<(Print, u32)> {
    let styles = raw.styles.iter().flat_map(|s| &s.watermarks);
    let mut met = HashSet::new();
    (styles.chain(&raw.watermarks))
        .map(|w| crate::carried::watermark_print(None, w))
        .filter(|print| met.insert(*print))
        .filter_map(|print| Some((print, *held.get(&print)?)))
        .collect()
}

/// The lists the elements do not give back.
fn side_lists(model: &Model, rows: &Rows) -> SideLists {
    let raw = &model.raw;
    let (ids, f) = (&raw.object_ids, &raw.features);
    fn raw_unless<T: Clone>(held: bool, list: &[T]) -> Option<Vec<T>> {
        (!held).then(|| list.to_vec())
    }
    fn of<V: Clone>(list: &[(usize, V)], len: usize) -> Option<Vec<(usize, V)>> {
        raw_unless(ascending(list, len), list)
    }
    let scenes = raw.scenes.len();
    let photo = |at: usize| (raw.scenes.get(at)).is_some_and(|s| s.match_photo.is_some());
    let photos = ascending(&ids.photos, scenes) && ids.photos.iter().all(|p| photo(p.0));
    let prints: HashMap<Print, u32> = ids.watermarks.iter().copied().collect();
    let watermarks = ids.watermarks.is_empty() || watermark_ids(raw, &prints) == ids.watermarks;
    let edge = |owner: &Owner| match *owner {
        Owner::Edge(run, at) => (raw.geometry.get(run)).is_some_and(|r| at < r.mesh.edges.len()),
        _ => false,
    };
    let image =
        |&(run, at): &(usize, usize)| (raw.geometry.get(run)).is_some_and(|r| at < r.images.len());
    let edges = raw.edge_textures.iter();
    // An empty list on an edge is told from none only as stored.
    let edges = edges.filter(|(owner, held)| !edge(owner) || held.is_empty());
    let edges: Vec<_> = edges.map(|(o, t)| (*o, t.clone())).collect();
    let images = raw.image_own.iter().filter(|(key, _)| !image(key));
    let images: Vec<_> = images.map(|(k, o)| ([k.0, k.1], o.clone())).collect();
    SideLists {
        materials: of(&ids.materials, raw.materials.len()),
        layers: of(&ids.layers, raw.layers.len()),
        styles: of(&ids.styles, raw.styles.len()),
        scenes: of(&ids.scenes, scenes),
        definitions: of(&ids.definitions, raw.definitions.len()),
        fonts: of(&ids.fonts, raw.fonts.len()),
        layer_folders: of(&ids.layer_folders, folders(&f.layer_folders).len()),
        // The model has no list of line styles.
        line_styles: raw_unless(ids.line_styles.is_empty(), &ids.line_styles),
        photos: raw_unless(photos, &ids.photos),
        watermarks: (!watermarks).then(|| {
            let list = ids.watermarks.iter();
            list.map(|(print, id)| (print.value(), *id)).collect()
        }),
        environments: of(&ids.environments, f.environments.len()),
        hatch_patterns: of(&ids.hatch_patterns, f.hatch_patterns.len()),
        material_hatch: of(&f.material_hatch, raw.materials.len()),
        material_pbr: of(&f.material_pbr, raw.materials.len()),
        instance_hatch: raw_unless(rows.hatches, &f.instance_hatch),
        layer_line_styles: of(&f.layer_line_styles, raw.layers.len()),
        layer_page_behavior: of(&f.layer_page_behavior, raw.layers.len()),
        scene_environment: of(&f.scene_environment, scenes),
        scene_pages: of(&f.scene_pages, scenes),
        image_own: (!images.is_empty()).then_some(images),
        edge_textures: (!edges.is_empty()).then_some(edges),
    }
}

/// The rows of the model's list of placements against the placements.
struct Rows {
    /// The row each placement gives back, by the placement's place among all.
    of_placement: Vec<Option<usize>>,
    /// The placement that gives each row back.
    of_row: Vec<Option<Place>>,
    /// The hatch patterns of the rows are on their elements.
    hatches: bool,
}

impl Rows {
    fn of(model: &Model) -> Rows {
        let raw = &model.raw;
        let mut of_placement = Vec::new();
        let mut of_row = vec![None; raw.instances.len()];
        for (run, held) in raw.geometry.iter().enumerate() {
            for (at, p) in held.placed.iter().enumerate() {
                let row = model.tables.row(run, at).filter(|&row| {
                    (raw.instances.get(row))
                        .is_some_and(|held| crate::rows::is_as_read(raw, p, held))
                });
                let free = row.filter(|&row| of_row.get(row).is_some_and(Option::is_none));
                if let Some(held) = free.and_then(|row| of_row.get_mut(row)) {
                    let id = Id::Instance;
                    *held = Some(Place { id, run, at });
                }
                of_placement.push(free);
            }
        }
        Rows {
            hatches: ascending(&raw.features.instance_hatch, raw.instances.len()),
            of_placement,
            of_row,
        }
    }

    /// Whether the rows are one of each placement, in order.
    fn plain(&self) -> bool {
        let placed = self.of_placement.iter().enumerate();
        self.of_row.len() == self.of_placement.len()
            && placed.into_iter().all(|(i, r)| *r == Some(i))
    }
}

impl Writer<'_> {
    /// The list `key` of elements, left out when it is empty.
    fn elements<F: Fields>(
        &mut self,
        (key, id, run): (&str, Id, usize),
        len: usize,
        mut of: impl FnMut(usize, &mut Self) -> Option<F::T>,
    ) {
        self.roster.list(id, len);
        if len == 0 {
            return;
        }
        self.key(key);
        self.open('[');
        for at in 0..len {
            let Some(element) = of(at, self) else {
                continue;
            };
            self.item();
            self.element(Place { id, run, at });
            F::write_members(&element, self);
            self.close('}');
        }
        self.close(']');
    }

    fn folder_tree(&mut self, top: &[LayerFolder], ids: &[(usize, u32)], raw_ids: bool) {
        self.roster.list(Id::LayerFolder, top.len());
        if top.is_empty() {
            return;
        }
        self.key("layer_folders");
        self.open('[');
        let mut open = vec![top.iter()];
        let mut at = 0usize;
        while let Some(list) = open.last_mut() {
            let Some(folder) = list.next() else {
                open.pop();
                self.close(']');
                if !open.is_empty() {
                    self.close('}');
                }
                continue;
            };
            self.item();
            let id = Id::LayerFolder;
            self.element(Place { id, run: 0, at });
            let element = FolderElement {
                name: folder.name.clone(),
                persistent_id: beside(raw_ids, ids, at),
                hidden: folder.hidden,
                hidden_on_new_pages: folder.hidden_on_new_pages,
                layers: folder.layers.clone(),
            };
            FolderJson::write_members(&element, self);
            at = at.saturating_add(1);
            self.roster.list(id, folder.folders.len());
            if folder.folders.is_empty() {
                self.close('}');
            } else {
                self.key("folders");
                self.open('[');
                open.push(folder.folders.iter());
            }
        }
    }

    fn run(&mut self, model: &Model, at: usize, run: &GeometryRun, rows: &Rows, side: &SideLists) {
        let raw = &model.raw;
        self.run = at;
        self.open('{');
        self.key("within");
        <Within as Codec<_>>::write(&run.def_index, self);

        let mesh = &run.mesh;
        let with_pids = mesh.vertex_pids.len() == mesh.vertices.len();
        let points: Vec<[f64; 3]> = (0..mesh.vertices.len())
            .map(|i| mesh.inches_of(i, inch_v))
            .collect();
        self.roster.list(Id::Vertex, points.len());
        if !points.is_empty() {
            self.key("vertices");
            self.open('[');
            for (i, point) in points.iter().enumerate() {
                self.item();
                let id = Id::Vertex;
                self.element(Place { id, run: at, at: i });
                if let (Some(pid), true) = (mesh.vertex_pids.get(i), with_pids) {
                    self.key("persistent_id");
                    pid.put(self);
                }
                self.key("point");
                point.put(self);
                self.close('}');
            }
            self.close(']');
        }
        self.elements::<EdgeJson>(("edges", Id::Edge, at), mesh.edges.len(), |i, _| {
            let of = *mesh.edges.get(i)?;
            let held = raw.edge_textures.get(&Owner::Edge(at, i));
            Some(EdgeElement {
                ends: [of.v0, of.v1],
                textures: held.cloned().unwrap_or_default(),
                of,
            })
        });
        self.elements::<FaceJson>(("faces", Id::Face, at), mesh.faces.len(), |i, _| {
            mesh.faces.get(i).cloned()
        });
        let named = edges_of_curves(run);
        self.elements::<CurveJson>(("curves", Id::Curve, at), run.curves.len(), |i, _| {
            Some(CurveElement::of(run.curves.get(i)?, *named.get(i)?))
        });
        self.elements::<PolylineJson>(
            ("polylines", Id::Polyline, at),
            run.polylines.len(),
            |i, _| run.polylines.get(i).cloned(),
        );
        self.elements::<GuidePointJson>(
            ("guide_points", Id::GuidePoint, at),
            run.guide_points.len(),
            |i, _| run.guide_points.get(i).cloned(),
        );
        self.elements::<SectionPlaneJson>(
            ("section_planes", Id::SectionPlane, at),
            run.sections.len(),
            |i, _| run.sections.get(i).cloned(),
        );
        let first = model.tables.run_first.get(at).unwrap_or(0);
        self.elements::<InstanceJson>(("instances", Id::Instance, at), run.placed.len(), |i, _| {
            let row = (rows.of_placement.get(first.saturating_add(i)).copied()).flatten();
            Some(InstanceElement {
                of: run.placed.get(i)?.clone(),
                name: row.and_then(|r| raw.instances.get(r)?.name.clone()),
                hatch: row.and_then(|r| {
                    beside(
                        side.instance_hatch.is_some(),
                        &raw.features.instance_hatch,
                        r,
                    )
                }),
            })
        });
        self.elements::<ImageJson>(("images", Id::Image, at), run.images.len(), |i, _| {
            let own = raw.image_own.get(&(at, i));
            Some(ImageElement::of(run.images.get(i)?, own))
        });

        if !run.relationships.is_empty() {
            self.key("relationships");
            self.list(run.relationships.iter(), <List<RunPid> as Codec<_>>::write);
        }
        if let Some(pid) = &run.active_section {
            self.key("active_section_plane");
            <SectionPid as Codec<_>>::write(pid, self);
        }
        if run.curve_members != plain_members(run) {
            self.key("curve_members");
            run.curve_members.put(self);
        }
        self.nested("stored", |w| {
            let again = points.iter().map(|p| p.map(|x| x * METERS_PER_INCH));
            let as_given = again.zip(&mesh.vertices).all(|(a, b)| a.same_bits(b));
            if !as_given || !points.same_bits(&mesh.vertices_in) {
                w.key("vertices");
                w.open('{');
                w.key("meters");
                mesh.vertices.put(w);
                if !mesh.vertices_in.is_empty() {
                    w.key("twin");
                    mesh.vertices_in.put(w);
                }
                w.close('}');
            }
            if !with_pids {
                w.key("vertex_pids");
                mesh.vertex_pids.put(w);
            }
        });
        self.nested("undecoded", |w| {
            if let Some(flags) = &run.container_flags {
                w.key("container_flags");
                flags.put(w);
            }
        });
        self.close('}');
    }

    /// A row the placement at `place` gives back, or its own values.
    fn row(&mut self, raw: &RawModel, at: usize, place: Option<Place>, hatch: Option<usize>) {
        if place.is_some_and(|p| self.label(p)) {
            return;
        }
        let Some(row) = raw.instances.get(at) else {
            return;
        };
        let given = crate::rows::definition_of(raw, row.defref);
        let translation = crate::rows::translation_as_read(&row.transform);
        let moved = !row.translation_m.same_bits(&translation);
        let element = RowElement {
            definition: (row.definition.as_deref() != given).then(|| row.definition.clone()),
            translation: moved.then_some(row.translation_m),
            hatch,
            of: row.clone(),
        };
        self.open('{');
        RowJson::write_members(&element, self);
        self.close('}');
    }

    fn attributes(&mut self, raw: &RawModel) {
        if raw.dictionaries.is_empty() {
            return;
        }
        self.key("attributes");
        self.open('[');
        for held in &raw.dictionaries {
            self.item();
            self.open('{');
            self.key("owner");
            self.owner(raw, held.owner);
            self.key("dictionaries");
            self.dictionaries(&held.dictionaries);
            self.close('}');
        }
        self.close(']');
    }

    /// The label of the entity, the text of an owner that is none, or the
    /// owner as stored where it names nothing.
    fn owner(&mut self, raw: &RawModel, owner: Owner) {
        let (kind, value) = owner_parts(owner);
        let scene = |at: usize| at < raw.scenes.len();
        let text = match (owner, value.as_slice()) {
            (_, []) => Some(kind.to_string()),
            (Owner::LineStyle(at), _) => Some(format!("{kind}:{at}")),
            (Owner::SceneRendering(at) | Owner::SceneShadowInfo(at) | Owner::SceneAxes(at), _) => {
                scene(at).then(|| format!("{kind}:{at}"))
            }
            // The default layer of a model that lists none has a handle.
            (Owner::Layer(at), _) => self.label_text(Place {
                id: Id::Layer,
                run: 0,
                at,
            }),
            (_, value) => {
                let (run, at) = match *value {
                    [run, at] => (run, at),
                    [at] => (0, at),
                    _ => (0, usize::MAX),
                };
                let id = Id::of_word(kind);
                id.and_then(|id| self.label_text(Place { id, run, at }))
            }
        };
        match text {
            Some(text) => self.string(&text),
            None => {
                self.open('{');
                self.key("raw");
                OwnerJson::write(&owner, self);
                self.close('}');
            }
        }
    }

    /// Dictionaries with those they hold, to any depth.
    fn dictionaries(&mut self, top: &[Dictionary]) {
        self.open('[');
        let mut open = vec![top.iter()];
        while let Some(list) = open.last_mut() {
            let Some(held) = list.next() else {
                open.pop();
                self.close(']');
                if !open.is_empty() {
                    self.close('}');
                }
                continue;
            };
            self.item();
            self.open('{');
            self.key("name");
            self.string(&held.name);
            if held.flag != Dictionary::default().flag {
                self.key("flag");
                held.flag.put(self);
            }
            self.key("entries");
            self.open('[');
            for (key, value) in &held.entries {
                self.item();
                self.open('{');
                self.key("key");
                self.string(key);
                self.key("value");
                self.value(value);
                self.close('}');
            }
            self.close(']');
            if held.children.is_empty() {
                self.close('}');
            } else {
                self.key("children");
                self.open('[');
                open.push(held.children.iter());
            }
        }
    }

    /// A value: `{"type", "value"}`, a list inside a list a bare array.
    pub(crate) fn value(&mut self, value: &Value) {
        let Value::Array(items) = value else {
            return self.leaf(value);
        };
        self.open('{');
        self.key("type");
        self.string("array");
        self.key("value");
        self.open('[');
        let mut open = vec![items.iter()];
        while let Some(list) = open.last_mut() {
            match list.next() {
                None => {
                    open.pop();
                    self.close(']');
                }
                Some(Value::Array(items)) => {
                    self.item();
                    self.open('[');
                    open.push(items.iter());
                }
                Some(value) => {
                    self.item();
                    self.leaf(value);
                }
            }
        }
        self.close('}');
    }

    fn leaf(&mut self, value: &Value) {
        self.open('{');
        self.key("type");
        self.string(match value {
            Value::Nil => "nil",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Double(_) => "double",
            Value::Bool(_) => "bool",
            Value::Time(_) => "time",
            Value::Text(_) => "text",
            Value::Array(_) => "array",
            Value::Bytes8(_) => "bytes8",
            Value::Vector(_) => "vector",
            Value::Direction(_) => "direction",
            Value::Transform(_) => "transform",
        });
        if !matches!(value, Value::Nil) {
            self.key("value");
        }
        match value {
            Value::Nil => {}
            Value::Int(v) => v.put(self),
            Value::Float(v) => v.put(self),
            Value::Double(v) => v.put(self),
            Value::Bool(v) => v.put(self),
            Value::Time(v) => v.put(self),
            Value::Text(v) => v.put(self),
            // `value` writes a list.
            Value::Array(_) => self.text("[]"),
            Value::Bytes8(v) => self.bytes(v),
            Value::Vector(v) | Value::Direction(v) => v.put(self),
            Value::Transform(v) => v.put(self),
        }
        self.close('}');
    }
}

/// How many edges name each curve of a run.
pub(crate) fn edges_of_curves(run: &GeometryRun) -> Vec<u32> {
    let mut named = vec![0u32; run.curves.len()];
    for curve in run.mesh.edges.iter().filter_map(|e| e.curve) {
        if let Some(n) = named.get_mut(curve as usize) {
            *n = n.saturating_add(1);
        }
    }
    named
}

/// The member counts of a run's curves without an arc, in order.
pub(crate) fn plain_members(run: &GeometryRun) -> Vec<u32> {
    let plain = run.curves.iter().filter(|c| c.arc.is_none());
    plain.map(|c| c.members).collect()
}

/// The JSON of `model`.
pub(crate) fn document(model: &Model, options: &JsonOptions) -> String {
    let raw = &model.raw;
    let (ids, f) = (&raw.object_ids, &raw.features);
    let rows = Rows::of(model);
    let side = side_lists(model, &rows);
    let mut writer = Writer::new(model, options);
    let w = &mut writer;
    if side.watermarks.is_none() {
        w.watermarks = ids.watermarks.iter().copied().collect();
    }
    w.text("{\"skpwright\":{\"schema\":1}");
    w.nested("source", |w| SourceJson::write_members(raw, w));
    w.nested("model", |w| {
        ModelJson::write_members(raw, w);
        w.nested("side_lists", |w| SideListsJson::write_members(&side, w));
    });

    w.elements::<MaterialJson>(
        ("materials", Id::Material, 0),
        raw.materials.len(),
        |at, _| {
            Some(MaterialElement {
                persistent_id: beside(side.materials.is_some(), &ids.materials, at),
                hatch: beside(side.material_hatch.is_some(), &f.material_hatch, at),
                pbr: beside(side.material_pbr.is_some(), &f.material_pbr, at),
                ..MaterialElement::of(raw.materials.get(at)?)
            })
        },
    );
    w.elements::<LayerJson>(("layers", Id::Layer, 0), raw.layers.len(), |at, _| {
        let held = beside(side.layers.is_some(), &ids.layers, at);
        Some(LayerElement {
            of: raw.layers.get(at)?.clone(),
            persistent_id: held.map(|[id, _]| id),
            color_material_persistent_id: held.map(|[_, id]| id),
            line_style: beside(side.layer_line_styles.is_some(), &f.layer_line_styles, at),
            page_behavior: beside(
                side.layer_page_behavior.is_some(),
                &f.layer_page_behavior,
                at,
            ),
        })
    });
    w.elements::<DefinitionJson>(
        ("definitions", Id::Definition, 0),
        raw.definitions.len(),
        |at, _| {
            Some(Element {
                of: raw.definitions.get(at)?.clone(),
                persistent_id: beside(side.definitions.is_some(), &ids.definitions, at),
            })
        },
    );
    w.folder_tree(
        &f.layer_folders,
        &ids.layer_folders,
        side.layer_folders.is_some(),
    );
    w.elements::<SceneJson>(("scenes", Id::Scene, 0), raw.scenes.len(), |at, _| {
        let mut of = raw.scenes.get(at)?.clone();
        let photo = of.match_photo.take().map(|of| Element {
            of,
            persistent_id: beside(side.photos.is_some(), &ids.photos, at),
        });
        Some(SceneElement {
            of,
            photo,
            persistent_id: beside(side.scenes.is_some(), &ids.scenes, at),
            // A list written on its own leaves the key out, which is
            // the value of the blank element.
            page_environment: match side.scene_environment {
                Some(_) => Some(NOT_SAVED),
                None => beside(false, &f.scene_environment, at),
            },
            page_extras: beside(side.scene_pages.is_some(), &f.scene_pages, at),
        })
    });
    w.elements::<StyleJson>(("styles", Id::Style, 0), raw.styles.len(), |at, _| {
        Some(Element {
            of: raw.styles.get(at)?.clone(),
            persistent_id: beside(side.styles.is_some(), &ids.styles, at),
        })
    });
    w.elements::<FontJson>(("fonts", Id::Font, 0), raw.fonts.len(), |at, _| {
        Some(Element {
            of: raw.fonts.get(at)?.clone(),
            persistent_id: beside(side.fonts.is_some(), &ids.fonts, at),
        })
    });
    w.elements::<WatermarkFields>(
        ("watermarks", Id::Watermark, 0),
        raw.watermarks.len(),
        |at, w| Some(WatermarkJson::element(raw.watermarks.get(at)?, w)),
    );
    w.elements::<ClassificationJson>(
        ("classifications", Id::Classification, 0),
        raw.classifications.len(),
        |at, _| raw.classifications.get(at).cloned(),
    );
    w.elements::<HatchPatternJson>(
        ("hatch_patterns", Id::HatchPattern, 0),
        f.hatch_patterns.len(),
        |at, _| {
            Some(Element {
                of: f.hatch_patterns.get(at)?.clone(),
                persistent_id: beside(side.hatch_patterns.is_some(), &ids.hatch_patterns, at),
            })
        },
    );
    w.elements::<EnvironmentJson>(
        ("environments", Id::Environment, 0),
        f.environments.len(),
        |at, _| {
            Some(Element {
                of: f.environments.get(at)?.clone(),
                persistent_id: beside(side.environments.is_some(), &ids.environments, at),
            })
        },
    );
    w.elements::<SnapJson>(("snaps", Id::Snap, 0), f.snaps.len(), |at, _| {
        f.snaps.get(at).cloned()
    });
    w.elements::<ProcedureJson>(
        ("procedures", Id::Procedure, 0),
        f.procedures.len(),
        |at, _| f.procedures.get(at).cloned(),
    );
    w.elements::<GuideJson>(("guides", Id::Guide, 0), raw.guides.len(), |at, _| {
        raw.guides.get(at).cloned()
    });
    w.elements::<TextJson>(("texts", Id::Text, 0), raw.texts.len(), |at, w| {
        let held = raw.texts.get(at)?;
        w.within = model.entities_of_map(held.def_index);
        Some(held.clone())
    });
    w.elements::<DimensionJson>(
        ("dimensions", Id::Dimension, 0),
        raw.dimensions.len(),
        |at, w| {
            let held = raw.dimensions.get(at)?;
            w.within = model.entities_of_map(held.def_index);
            Some(held.clone())
        },
    );
    w.elements::<RadialDimensionJson>(
        ("radial_dimensions", Id::RadialDimension, 0),
        raw.radial_dimensions.len(),
        |at, w| {
            let held = raw.radial_dimensions.get(at)?;
            w.within = model.entities_of_map(held.def_index);
            Some(held.clone())
        },
    );

    // Always written: a document without it gets the runs the `add_*` calls
    // would have made.
    w.key("geometry");
    w.open('[');
    for (at, run) in raw.geometry.iter().enumerate() {
        w.item();
        w.run(model, at, run, &rows, &side);
    }
    w.close(']');
    let plain = rows.plain();
    if !plain {
        w.key("instance_rows");
        w.open('[');
        for (at, place) in rows.of_row.iter().enumerate() {
            w.item();
            let hatch = beside(side.instance_hatch.is_some(), &f.instance_hatch, at);
            w.row(raw, at, *place, hatch);
        }
        w.close(']');
    }
    // Without its list of links a document's layers come after the default
    // layer, so that list is always written.
    let links = Links {
        materials: (!raw.material_links.is_empty() || !raw.materials.is_empty())
            .then(|| raw.material_links.clone()),
        layers: Some(raw.layer_links.clone()),
        definitions: (!raw.definition_links.is_empty() || !raw.definitions.is_empty())
            .then(|| raw.definition_links.clone()),
    };
    w.nested("links", |w| LinksJson::write_members(&links, w));
    w.attributes(raw);

    for len in [
        raw.geometry.len(),
        if plain { 0 } else { raw.instances.len() },
        raw.dictionaries.len(),
    ] {
        w.roster.length(len);
    }
    if options.carried {
        if let Some(section) = crate::json_section::section(raw, &w.roster) {
            w.key("carried");
            w.bytes(&section);
        }
    }
    w.close('}');
    writer.out
}
