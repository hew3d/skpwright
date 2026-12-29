//! Taking things out of a model: every public removal says what goes, as
//! positions in the raw lists, and one pass takes all of it out and brings
//! what refers to anything by position, slot or id up to date.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::constants::EntityKind;
use crate::edit::gone;
use crate::edit_scene::NOT_SAVED;
use crate::features::PageExtras;
use crate::handles::Container;
use crate::index::{Kind, Place};
use crate::model::geo_located_in;
use crate::tables::{Elem, Table};
use crate::weld::pair;
use crate::{
    ClassificationId, CurveId, DefinitionId, DefinitionKind, DimensionId, EdgeId, Entities,
    EntityId, EnvironmentId, Error, FaceId, FontId, GuideId, GuidePointId, HatchPatternId, ImageId,
    InstanceId, LayerFolder, LayerFolderId, LayerId, MaterialId, Model, Owner, OwnerId, PolylineId,
    ProcedureId, RadialDimensionId, RawModel, SceneId, SceneProperties, SectionPlaneId, SnapId,
    StyleId, TextId, WatermarkId,
};

/// The positions taken out of one list, in order.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cut(Vec<usize>);

impl Cut {
    pub(crate) fn one(position: usize) -> Cut {
        Cut(vec![position])
    }

    fn all(len: usize) -> Cut {
        Cut((0..len).collect())
    }

    /// The positions of a list for which `f` is true.
    fn of<T>(list: &[T], mut f: impl FnMut(&T) -> bool) -> Cut {
        let found = list.iter().enumerate().filter(|x| f(x.1));
        Cut(found.map(|x| x.0).collect())
    }

    /// These positions, given once each in any order.
    fn unordered(positions: impl Iterator<Item = usize>) -> Cut {
        let mut held: Vec<usize> = positions.collect();
        held.sort_unstable();
        Cut(held)
    }

    /// Add one position. For many out of order there is
    /// [`unordered`](Self::unordered): each of those moves all after it.
    pub(crate) fn add(&mut self, position: usize) {
        match self.0.last() {
            Some(&last) if last >= position => {
                if let Err(at) = self.0.binary_search(&position) {
                    self.0.insert(at, position);
                }
            }
            _ => self.0.push(position),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn has(&self, position: usize) -> bool {
        self.0.binary_search(&position).is_ok()
    }

    /// Where the entry at `position` is afterwards; `None` for one taken.
    pub(crate) fn moved(&self, position: usize) -> Option<usize> {
        self.0.binary_search(&position).err().map(|n| position - n)
    }

    /// Take the positions out of their list.
    pub(crate) fn list<T>(&self, list: &mut Vec<T>) {
        if let [one] = self.0[..] {
            list.remove(one);
        } else if !self.is_empty() {
            let (mut position, mut next) = (0, self.0.iter().peekable());
            list.retain(|_| {
                let taken = next.next_if_eq(&&position).is_some();
                position += 1;
                !taken
            });
        }
    }

    fn table(&self, table: &mut Table) {
        if let [one] = self.0[..] {
            table.remove(one);
        } else if !self.is_empty() {
            table.retain(|position| !self.has(position));
        }
    }

    /// A list of positions loses those taken; the others follow.
    fn positions(&self, held: &mut Vec<usize>) {
        if !self.is_empty() {
            held.retain_mut(|p| self.moved(*p).map(|to| *p = to).is_some());
        }
    }

    /// As [`positions`](Self::positions), for a list keyed by position.
    fn keys<T>(&self, held: &mut Vec<(usize, T)>) {
        if !self.is_empty() {
            held.retain_mut(|x| self.moved(x.0).map(|to| x.0 = to).is_some());
        }
    }

    fn single(&self, held: &mut Option<usize>) {
        *held = held.and_then(|p| self.moved(p));
    }
}

/// What is taken out of the lists of one run.
#[derive(Debug, Clone, Default)]
pub(crate) struct RunCut {
    pub(crate) placed: Cut,
    images: Cut,
    vertices: Cut,
    edges: Cut,
    faces: Cut,
    curves: Cut,
    sections: Cut,
    guide_points: Cut,
    polylines: Cut,
}

impl RunCut {
    /// Of the entities of `kind`; `None` for a kind no run lists.
    pub(crate) fn of(&self, kind: EntityKind) -> Option<&Cut> {
        Some(match kind {
            EntityKind::Edge => &self.edges,
            EntityKind::Face => &self.faces,
            EntityKind::Curve => &self.curves,
            EntityKind::Instance => &self.placed,
            EntityKind::Image => &self.images,
            EntityKind::SectionPlane => &self.sections,
            EntityKind::GuidePoint => &self.guide_points,
            EntityKind::Polyline => &self.polylines,
            _ => return None,
        })
    }
}

/// What is taken out of a model, as positions before any of it is.
#[derive(Debug, Clone, Default)]
pub(crate) struct Removal {
    /// Of the runs that stay.
    pub(crate) runs: BTreeMap<usize, RunCut>,
    /// The runs that go with everything in them.
    gone_runs: Cut,
    pub(crate) definitions: Cut,
    pub(crate) materials: Cut,
    pub(crate) layers: Cut,
    folders: Cut,
    pub(crate) scenes: Cut,
    pub(crate) styles: Cut,
    fonts: Cut,
    pub(crate) watermarks: Cut,
    classifications: Cut,
    hatch_patterns: Cut,
    environments: Cut,
    pub(crate) snaps: Cut,
    pub(crate) procedures: Cut,
    pub(crate) guides: Cut,
    pub(crate) texts: Cut,
    pub(crate) dimensions: Cut,
    pub(crate) radial_dimensions: Cut,
}

impl Removal {
    /// The removal of one placement.
    pub(crate) fn placement(run: usize, position: usize) -> Removal {
        let mut gone = Removal::default();
        gone.runs.entry(run).or_default().placed = Cut::one(position);
        gone
    }

    /// The removal of one image.
    pub(crate) fn image(run: usize, position: usize) -> Removal {
        let mut gone = Removal::default();
        gone.runs.entry(run).or_default().images = Cut::one(position);
        gone
    }

    /// Whether a component, a group or an image is no longer placed
    /// somewhere it was.
    pub(crate) fn unplaces(&self) -> bool {
        !self.gone_runs.is_empty()
            || (self.runs.values()).any(|c| !c.placed.is_empty() || !c.images.is_empty())
    }

    /// Where the run at `run` is afterwards; `None` for one taken.
    pub(crate) fn run(&self, run: usize) -> Option<usize> {
        self.gone_runs.moved(run)
    }

    /// Where the snap at `position` is afterwards; `None` for one taken.
    pub(crate) fn snap(&self, position: usize) -> Option<usize> {
        self.snaps.moved(position)
    }

    /// Whether the entity list of the run at `run` changes: it loses an
    /// entity, or one it names moves in its list, or the run moves.
    pub(crate) fn lists_change(&self, run: usize) -> bool {
        !self.gone_runs.is_empty()
            || self.runs.contains_key(&run)
            || !self.guides.is_empty()
            || !self.texts.is_empty()
            || !self.dimensions.is_empty()
            || !self.radial_dimensions.is_empty()
            || !self.snaps.is_empty()
    }

    /// Where what an owner names is afterwards; `None` for what is taken.
    pub(crate) fn owner(&self, owner: Owner) -> Option<Owner> {
        let of = |r: usize, i: usize, list: fn(&RunCut) -> &Cut| -> Option<(usize, usize)> {
            let to = self.gone_runs.moved(r)?;
            let cut = self.runs.get(&r).map(list);
            Some((to, cut.map_or(Some(i), |c| c.moved(i))?))
        };
        let held = |(r, i), kind: fn(usize, usize) -> Owner| kind(r, i);
        Some(match owner {
            Owner::Definition(i) => Owner::Definition(self.definitions.moved(i)?),
            Owner::Material(i) => Owner::Material(self.materials.moved(i)?),
            Owner::Layer(i) => Owner::Layer(self.layers.moved(i)?),
            Owner::Face(r, i) => held(of(r, i, |c| &c.faces)?, Owner::Face),
            Owner::Vertex(r, i) => held(of(r, i, |c| &c.vertices)?, Owner::Vertex),
            Owner::Edge(r, i) => held(of(r, i, |c| &c.edges)?, Owner::Edge),
            Owner::Curve(r, i) => held(of(r, i, |c| &c.curves)?, Owner::Curve),
            Owner::Instance(r, i) => held(of(r, i, |c| &c.placed)?, Owner::Instance),
            Owner::Image(r, i) => held(of(r, i, |c| &c.images)?, Owner::Image),
            Owner::SectionPlane(r, i) => held(of(r, i, |c| &c.sections)?, Owner::SectionPlane),
            Owner::GuidePoint(r, i) => held(of(r, i, |c| &c.guide_points)?, Owner::GuidePoint),
            Owner::Polyline(r, i) => held(of(r, i, |c| &c.polylines)?, Owner::Polyline),
            Owner::Guide(i) => Owner::Guide(self.guides.moved(i)?),
            Owner::Text(i) => Owner::Text(self.texts.moved(i)?),
            Owner::Dimension(i) => Owner::Dimension(self.dimensions.moved(i)?),
            Owner::RadialDimension(i) => Owner::RadialDimension(self.radial_dimensions.moved(i)?),
            Owner::Scene(i) => Owner::Scene(self.scenes.moved(i)?),
            Owner::SceneRendering(i) => Owner::SceneRendering(self.scenes.moved(i)?),
            Owner::SceneShadowInfo(i) => Owner::SceneShadowInfo(self.scenes.moved(i)?),
            Owner::SceneAxes(i) => Owner::SceneAxes(self.scenes.moved(i)?),
            Owner::LayerFolder(i) => Owner::LayerFolder(self.folders.moved(i)?),
            Owner::HatchPattern(i) => Owner::HatchPattern(self.hatch_patterns.moved(i)?),
            Owner::Style(i) => Owner::Style(self.styles.moved(i)?),
            Owner::LineStyle(_)
            | Owner::Model
            | Owner::RenderingOptions
            | Owner::CurrentStyle
            | Owner::Axes
            | Owner::ShadowInfo
            | Owner::Materials
            | Owner::Layers
            | Owner::Definitions
            | Owner::Scenes
            | Owner::Styles
            | Owner::LineStyles
            | Owner::HatchPatterns
            | Owner::Environments => owner,
        })
    }
}

/// The persistent ids of what is taken.
#[derive(Default)]
pub(crate) struct Ids {
    /// Of everything but vertices.
    entities: HashSet<u32>,
    /// Of the section planes.
    planes: HashSet<u32>,
    /// Of everything, vertices too, and of the edges of a curve that goes:
    /// all an anchor that is lost can name.
    pub(crate) all: HashSet<u32>,
    /// With the run each was in.
    by_run: HashSet<(usize, u32)>,
}

/// The vertices that stay of those with an id something taken had.
#[derive(Default)]
struct StayingVertices {
    /// By run.
    of_run: HashSet<(usize, u32)>,
    any: HashSet<u32>,
}

/// The pairs of vertices the rings of a face join.
fn sides(face: &crate::MeshFace) -> impl Iterator<Item = (u32, u32)> + '_ {
    let rings = std::iter::once(&face.outer).chain(&face.holes);
    rings.flat_map(|ring| {
        let next = ring.iter().cycle().skip(1);
        ring.iter().zip(next).map(|(&a, &b)| pair(a, b))
    })
}

/// Take a folder out of a tree by its position in the pre-order: its
/// subfolders take its place, and its layers are given back for the folder
/// that held it.
fn take_folder(list: &mut Vec<LayerFolder>, position: &mut usize) -> Option<Vec<usize>> {
    for i in 0..list.len() {
        if *position == 0 {
            let folder = list.remove(i);
            list.splice(i..i, folder.folders);
            return Some(folder.layers);
        }
        *position -= 1;
        if let Some(layers) = take_folder(&mut list[i].folders, position) {
            list[i].layers.extend(layers);
            return Some(Vec::new());
        }
    }
    None
}

/// Give every slot of a material, then of a layer, that the model holds to
/// a call; no material is 0.
fn each_slot(
    m: &mut RawModel,
    material: &mut dyn FnMut(&mut u16),
    layer: &mut dyn FnMut(&mut u16),
) {
    let mut paint = |slot: &mut Option<u16>| {
        if let Some(s) = slot {
            let was = *s;
            material(s);
            if was != 0 && *s == 0 {
                *slot = None;
            }
        }
    };
    for run in &mut m.geometry {
        for x in &mut run.mesh.faces {
            paint(&mut x.front_material);
            paint(&mut x.back_material);
            layer(&mut x.layer);
        }
        for x in &mut run.mesh.edges {
            paint(&mut x.material);
            layer(&mut x.layer);
        }
        for x in &mut run.sections {
            paint(&mut x.material);
            layer(&mut x.layer);
        }
        for x in &mut run.guide_points {
            paint(&mut x.material);
            layer(&mut x.layer);
        }
        for x in &mut run.polylines {
            paint(&mut x.material);
            layer(&mut x.layer);
        }
        run.images.iter_mut().for_each(|x| layer(&mut x.layer));
    }
    macro_rules! annotations {
        ($($list:ident),+) => {$(
            for x in &mut m.$list {
                paint(&mut x.material);
                layer(&mut x.layer);
            }
        )+};
    }
    annotations!(guides, texts, dimensions, radial_dimensions);
    for x in m.geometry.iter_mut().flat_map(|r| &mut r.placed) {
        material(&mut x.material);
        layer(&mut x.layer);
    }
    for x in m.image_own.values_mut() {
        material(&mut x.material);
    }
    for row in &mut m.instances {
        row.material.iter_mut().for_each(&mut *material);
        row.layer.iter_mut().for_each(&mut *layer);
    }
    m.carried.each_endless_slot(&mut *material, &mut *layer);
    for x in (m.features.procedures.iter_mut()).flat_map(|p| &mut p.results) {
        material(&mut x.material);
        layer(&mut x.layer);
    }
}

/// The owner form of an entry of the lookups.
fn owner_of(place: &Place) -> Option<Owner> {
    let at = place.position;
    let run = place.list;
    Some(match place.kind {
        Kind::Curve => Owner::Curve(run?, at),
        Kind::Edge => Owner::Edge(run?, at),
        Kind::Face => Owner::Face(run?, at),
        Kind::Instance => Owner::Instance(run?, at),
        Kind::Image => Owner::Image(run?, at),
        Kind::GuidePoint => Owner::GuidePoint(run?, at),
        Kind::Polyline => Owner::Polyline(run?, at),
        Kind::SectionPlane => Owner::SectionPlane(run?, at),
        Kind::Vertex => Owner::Vertex(run?, at),
        Kind::Guide => Owner::Guide(at),
        Kind::Text => Owner::Text(at),
        Kind::Dimension => Owner::Dimension(at),
        Kind::RadialDimension => Owner::RadialDimension(at),
    })
}

impl Model {
    /// Whether an entity is taken.
    pub(crate) fn is_taken(&self, taken: &Removal, id: EntityId) -> bool {
        let owner = self.raw_owner(id.into());
        owner.is_some_and(|o| taken.owner(o).is_none())
    }

    /// The entries but vertices that have an id and stay.
    pub(crate) fn staying<'a>(
        &'a self,
        taken: &'a Removal,
        pid: u32,
    ) -> impl Iterator<Item = &'a Place> + 'a {
        let held = self.raw.with_pid(pid).iter();
        held.filter(|p| owner_of(p).is_some_and(|o| taken.owner(o).is_some()))
    }

    /// Take edges of a run out, and with them the faces that lose a side,
    /// the vertices and curves left without an edge. A side two edges join
    /// is lost with the last of them.
    fn cut_edges(&self, taken: &mut Removal, run: usize, edges: Cut) {
        let held = &self.raw.geometry[run];
        let mesh = &held.mesh;
        let mut lost = HashSet::new();
        let mut bare = HashSet::new();
        let mut curves = HashSet::new();
        for &at in &edges.0 {
            let e = &mesh.edges[at];
            lost.insert(pair(e.v0, e.v1));
            bare.extend([e.v0, e.v1]);
            curves.extend(e.curve.filter(|&c| (c as usize) < held.curves.len()));
        }
        for (at, e) in mesh.edges.iter().enumerate() {
            if !edges.has(at) {
                lost.remove(&pair(e.v0, e.v1));
                bare.remove(&e.v0);
                bare.remove(&e.v1);
                if let Some(c) = &e.curve {
                    curves.remove(c);
                }
            }
        }
        let faces = Cut::of(&mesh.faces, |f| sides(f).any(|s| lost.contains(&s)));
        if !bare.is_empty() {
            // A ring may run over vertices no edge joins; they stay with it.
            for (_, f) in mesh.faces.iter().enumerate().filter(|x| !faces.has(x.0)) {
                for v in std::iter::once(&f.outer).chain(&f.holes).flatten() {
                    bare.remove(v);
                }
            }
        }
        let cut = taken.runs.entry(run).or_default();
        cut.edges = edges;
        cut.faces = faces;
        cut.vertices = Cut::unordered(bare.into_iter().map(|v| v as usize));
        cut.curves = Cut::unordered(curves.into_iter().map(|c| c as usize));
    }

    /// Take definitions out, with their runs, every placement of them and
    /// what the model holds for them.
    fn cut_definitions(&self, definitions: Cut) -> Removal {
        let raw = &*self.raw;
        let mut taken = Removal::default();
        let links = raw.definition_links.iter();
        let keys: HashSet<u32> = links
            .filter(|l| definitions.has(l.1))
            .map(|l| l.0)
            .collect();
        let mut within = HashSet::new();
        let mut runs = Vec::new();
        for &at in &definitions.0 {
            let id = self.tables.definitions.id(at);
            let Some(d) = id.map(|id| Entities::Definition(DefinitionId(id))) else {
                continue;
            };
            runs.extend(self.tables.run(d));
            within.insert(d);
        }
        taken.gone_runs = Cut::unordered(runs.into_iter());
        for (r, run) in raw.geometry.iter().enumerate() {
            if taken.gone_runs.has(r) {
                continue;
            }
            let placed = Cut::of(&run.placed, |p| keys.contains(&p.defref));
            let images = Cut::of(&run.images, |p| keys.contains(&p.defref));
            if !placed.is_empty() || !images.is_empty() {
                let cut = taken.runs.entry(r).or_default();
                (cut.placed, cut.images) = (placed, images);
            }
        }
        self.cut_annotations(&mut taken, |w| within.contains(&w));
        let owned = |d: Option<usize>| d.is_some_and(|d| definitions.has(d));
        taken.snaps = Cut::of(&raw.features.snaps, |s| owned(s.definition));
        taken.procedures = Cut::of(&raw.features.procedures, |p| owned(Some(p.definition)));
        taken.definitions = definitions;
        taken
    }

    /// Take the annotations out of the containers `f` is true for.
    fn cut_annotations(&self, taken: &mut Removal, f: impl Fn(Entities) -> bool) {
        let raw = &*self.raw;
        let held = |map: Option<usize>| self.entities_of_map(map).is_some_and(&f);
        taken.guides = Cut::of(&raw.guides, |x| held(x.def_index));
        taken.texts = Cut::of(&raw.texts, |x| held(x.def_index));
        taken.dimensions = Cut::of(&raw.dimensions, |x| held(x.def_index));
        taken.radial_dimensions = Cut::of(&raw.radial_dimensions, |x| held(x.def_index));
    }

    /// Whether the edge at a position of a run is taken or its curve is.
    pub(crate) fn loses_curve(&self, taken: &Removal, run: usize, edge: usize) -> bool {
        let Some(cut) = taken.runs.get(&run) else {
            return taken.gone_runs.has(run);
        };
        let curve = self.raw.geometry[run].mesh.edges[edge].curve;
        cut.edges.has(edge) || curve.is_some_and(|c| cut.curves.has(c as usize))
    }

    /// The radial dimensions of the edges that are taken or whose curve is.
    fn cut_radials(&self, taken: &mut Removal) {
        let mut lost = Vec::new();
        for (i, d) in self.raw.radial_dimensions.iter().enumerate() {
            let Some(pid) = d.edge.filter(|&p| p != 0) else {
                continue;
            };
            let run = self.entities_of_map(d.def_index);
            let run = run.and_then(|w| self.tables.run(w));
            let Some(run) = run.filter(|r| {
                (taken.runs.get(r)).is_some_and(|c| !c.edges.is_empty() || !c.curves.is_empty())
            }) else {
                continue;
            };
            let edge = self.raw.first_in_run(run, Kind::Edge, pid);
            if edge.is_some_and(|e| self.loses_curve(taken, run, e)) {
                lost.push(i);
            }
        }
        lost.into_iter()
            .for_each(|i| taken.radial_dimensions.add(i));
    }

    /// The ids of what is taken.
    pub(crate) fn taken_ids(&self, taken: &Removal) -> Ids {
        fn of<T>(cut: &Cut, list: &[T], pid: fn(&T) -> u32, all: bool, out: &mut Vec<u32>) {
            if all {
                out.extend(list.iter().map(pid));
            } else {
                out.extend(cut.0.iter().map(|&i| pid(&list[i])));
            }
        }
        let raw = &*self.raw;
        let mut ids = Ids::default();
        let none = RunCut::default();
        let whole = taken.gone_runs.0.iter().map(|&r| (r, &none, true));
        for (r, cut, all) in whole.chain(taken.runs.iter().map(|(&r, c)| (r, c, false))) {
            let run = &raw.geometry[r];
            let (mut out, mut planes, mut vertices) = (Vec::new(), Vec::new(), Vec::new());
            of(&cut.edges, &run.mesh.edges, |x| x.pid, all, &mut out);
            of(&cut.faces, &run.mesh.faces, |x| x.pid, all, &mut out);
            of(&cut.curves, &run.curves, |x| x.pid, all, &mut out);
            of(&cut.placed, &run.placed, |x| x.pid, all, &mut out);
            of(&cut.images, &run.images, |x| x.pid, all, &mut out);
            of(
                &cut.guide_points,
                &run.guide_points,
                |x| x.pid,
                all,
                &mut out,
            );
            of(&cut.polylines, &run.polylines, |x| x.pid, all, &mut out);
            of(&cut.sections, &run.sections, |x| x.pid, all, &mut planes);
            let vertex_pids = &run.mesh.vertex_pids;
            if vertex_pids.len() == run.mesh.vertices.len() {
                of(&cut.vertices, vertex_pids, |&x| x, all, &mut vertices);
            }
            out.extend(&planes);
            ids.planes.extend(planes);
            for &pid in out.iter().chain(&vertices) {
                ids.by_run.insert((r, pid));
                ids.all.insert(pid);
            }
            ids.entities.extend(out);
            if !cut.curves.is_empty() {
                let named = run.mesh.edges.iter();
                let named = named.filter(|e| e.curve.is_some_and(|c| cut.curves.has(c as usize)));
                ids.all.extend(named.map(|e| e.pid));
            }
        }
        let mut annotation = |map: Option<usize>, pid: u32| {
            ids.entities.insert(pid);
            ids.all.insert(pid);
            let run = self.entities_of_map(map).and_then(|w| self.tables.run(w));
            ids.by_run.extend(run.map(|r| (r, pid)));
        };
        macro_rules! annotations {
            ($($list:ident),+) => {$(
                for &i in &taken.$list.0 {
                    let x = &raw.$list[i];
                    annotation(x.def_index, x.pid);
                }
            )+};
        }
        annotations!(guides, texts, dimensions, radial_dimensions);
        for set in [&mut ids.entities, &mut ids.planes, &mut ids.all] {
            set.remove(&0);
        }
        ids
    }

    /// The run and id of each vertex that stays, of those of an id in `ids`.
    fn staying_vertices(&self, taken: &Removal, ids: &Ids) -> StayingVertices {
        let mut out = StayingVertices::default();
        for (r, held) in self.raw.geometry.iter().enumerate() {
            for (i, &pid) in held.mesh.vertex_pids.iter().enumerate() {
                if ids.all.contains(&pid) && taken.owner(Owner::Vertex(r, i)).is_some() {
                    out.of_run.insert((r, pid));
                    out.any.insert(pid);
                }
            }
        }
        out
    }

    /// Whether an entity that stays, a vertex or not, has an id: of a run,
    /// or of the whole model. `vertices` are the
    /// [`staying_vertices`](Self::staying_vertices).
    fn stays_with_pid(
        &self,
        taken: &Removal,
        vertices: &StayingVertices,
        run: Option<usize>,
        pid: u32,
    ) -> bool {
        let of_run = |p: &&Place| {
            let r = if p.kind.is_annotation() {
                let within = self.entities_of_map(p.list);
                within.and_then(|w| self.tables.run(w))
            } else {
                p.list
            };
            run.is_none() || r == run
        };
        let vertex = match run {
            Some(r) => vertices.of_run.contains(&(r, pid)),
            None => vertices.any.contains(&pid),
        };
        vertex || self.staying(taken, pid).any(|p| of_run(&p))
    }

    /// Take out of the lists that hold ids those that name nothing that
    /// stays. An id something else shares stays, for the other.
    fn forget_ids(&mut self, taken: &Removal, ids: &Ids) {
        let raw = &*self.raw;
        let mut hidden = HashSet::new();
        let mut planes = HashSet::new();
        for s in &raw.scenes {
            hidden.extend(
                s.hidden_entities
                    .iter()
                    .filter(|p| ids.entities.contains(p)),
            );
            planes.extend((s.active_section_planes.iter()).filter(|p| ids.entities.contains(p)));
        }
        hidden.retain(|&pid| self.staying(taken, pid).next().is_none());
        planes.retain(|&pid| {
            let mut stay = self.staying(taken, pid);
            if ids.planes.contains(&pid) {
                stay.all(|p| p.kind != Kind::SectionPlane)
            } else {
                stay.next().is_none()
            }
        });
        let mut inactive = Vec::new();
        let mut pairs = Vec::new();
        // Each id once, however many relationships name it.
        let mut vertices = None;
        let mut stays = HashMap::new();
        for (r, run) in raw.geometry.iter().enumerate() {
            if let Some(cut) = taken.runs.get(&r) {
                let active = run.active_section;
                let at = active.and_then(|id| run.sections.iter().position(|s| s.pid == id));
                if at.is_some_and(|at| cut.sections.has(at)) {
                    inactive.push(r);
                }
            }
            if taken.gone_runs.has(r) {
                continue;
            }
            let mut dead = |pid: u32| {
                ids.all.contains(&pid) && {
                    let run = ids.by_run.contains(&(r, pid)).then_some(r);
                    let vertices =
                        vertices.get_or_insert_with(|| self.staying_vertices(taken, ids));
                    let stays = stays.entry((run, pid));
                    !*stays.or_insert_with(|| self.stays_with_pid(taken, vertices, run, pid))
                }
            };
            let lost = Cut::of(&run.relationships, |pair| pair.iter().any(|&p| dead(p)));
            if !lost.is_empty() {
                pairs.push((r, lost));
            }
        }
        let raw = &mut *self.raw;
        for r in inactive {
            raw.geometry[r].active_section = None;
        }
        for (r, lost) in pairs {
            lost.list(&mut raw.geometry[r].relationships);
        }
        if !hidden.is_empty() || !planes.is_empty() {
            for s in &mut raw.scenes {
                s.hidden_entities.retain(|p| !hidden.contains(p));
                s.active_section_planes.retain(|p| !planes.contains(p));
            }
        }
    }

    /// Take out of the lists of a run that stays, its placements and images
    /// apart.
    fn cut_run(&mut self, r: usize, cut: &RunCut) {
        let run = &mut self.raw.geometry[r];
        let mesh = &mut run.mesh;
        // The declared counts of the curves.
        if !cut.edges.is_empty() || !cut.curves.is_empty() {
            let plain = run.curves.iter().filter(|c| c.arc.is_none()).count();
            let listed = run.curve_members.len() == plain;
            let mut left: HashMap<usize, u32> = HashMap::new();
            for &at in &cut.edges.0 {
                if let Some(c) = mesh.edges[at].curve {
                    *left.entry(c as usize).or_default() += 1;
                }
            }
            for (c, n) in left {
                if let Some(curve) = run.curves.get_mut(c) {
                    curve.members = curve.members.saturating_sub(n);
                }
            }
            if listed {
                let stay = run
                    .curves
                    .iter()
                    .enumerate()
                    .filter(|x| !cut.curves.has(x.0));
                let stay = stay.filter(|x| x.1.arc.is_none());
                run.curve_members = stay.map(|x| x.1.members).collect();
            }
        }
        let curves = run.curves.len();
        let vertices = mesh.vertices.len();
        let within = self.tables.owner(r);
        macro_rules! lists {
            ($($list:expr, $cut:ident, $kind:ident);+ $(;)?) => {$(
                if !cut.$cut.is_empty() {
                    if let Some(w) = within {
                        let (c, len) = (Container::of(w), $list.len());
                        cut.$cut.table(self.tables.elements.table(c, Elem::$kind, len));
                    }
                    cut.$cut.list(&mut $list);
                }
            )+};
        }
        lists!(
            mesh.edges, edges, Edge;
            mesh.faces, faces, Face;
            run.curves, curves, Curve;
            run.sections, sections, SectionPlane;
            run.guide_points, guide_points, GuidePoint;
            run.polylines, polylines, Polyline;
        );
        if !cut.curves.is_empty() {
            for e in &mut mesh.edges {
                // A curve the run does not hold stays named.
                if let Some(c) = e.curve.filter(|&c| (c as usize) < curves) {
                    e.curve = cut.curves.moved(c as usize).map(|c| c as u32);
                }
            }
        }
        if !cut.vertices.is_empty() {
            for list in [&mut mesh.vertices, &mut mesh.vertices_in] {
                if list.len() == vertices {
                    cut.vertices.list(list);
                }
            }
            if mesh.vertex_pids.len() == vertices {
                cut.vertices.list(&mut mesh.vertex_pids);
            }
            let follow = |v: &mut u32| {
                if let Some(to) = cut.vertices.moved(*v as usize) {
                    *v = to as u32;
                }
            };
            for e in &mut mesh.edges {
                follow(&mut e.v0);
                follow(&mut e.v1);
            }
            for f in &mut mesh.faces {
                f.outer.iter_mut().for_each(follow);
                f.holes.iter_mut().flatten().for_each(follow);
            }
            if let Some(w) = within {
                let table = &mut self.tables.elements;
                (cut.vertices).table(table.table(Container::of(w), Elem::Vertex, vertices));
            }
        }
        if let Some(w) = within {
            if !cut.vertices.is_empty() || !cut.edges.is_empty() {
                self.forget_weld(w);
            }
        }
    }

    /// Take out of the model-level lists, and bring what names their
    /// entries by position or slot up to date.
    fn cut_model_lists(&mut self, taken: &Removal) {
        let raw = &mut *self.raw;
        let t = &mut self.tables;
        if !taken.materials.is_empty() || !taken.layers.is_empty() {
            let slots = |links: &[(u16, usize)], cut: &Cut| -> HashSet<u16> {
                let named = links.iter().filter(|l| l.0 != 0 && cut.has(l.1));
                named.map(|l| l.0).collect()
            };
            let materials = slots(&raw.material_links, &taken.materials);
            let layers = slots(&raw.layer_links, &taken.layers);
            let clear = |slots: HashSet<u16>| {
                move |slot: &mut u16| {
                    if slots.contains(slot) {
                        *slot = 0;
                    }
                }
            };
            each_slot(raw, &mut clear(materials), &mut clear(layers));
            for (links, cut) in [
                (&mut raw.material_links, &taken.materials),
                (&mut raw.layer_links, &taken.layers),
            ] {
                links.retain_mut(|l| cut.moved(l.1).map(|to| l.1 = to).is_some());
            }
        }

        let f = &mut raw.features;
        taken.materials.single(&mut raw.current_material);
        taken.materials.keys(&mut f.material_pbr);
        taken.materials.keys(&mut f.material_hatch);

        if raw.active_layer.is_some_and(|l| taken.layers.has(l)) {
            raw.active_layer = Some(0);
        } else {
            taken.layers.single(&mut raw.active_layer);
        }
        taken.layers.keys(&mut f.layer_line_styles);
        taken.layers.keys(&mut f.layer_page_behavior);
        for s in &mut raw.scenes {
            taken.layers.positions(&mut s.hidden_layers);
        }
        let mut open: Vec<&mut LayerFolder> = f.layer_folders.iter_mut().collect();
        while let Some(folder) = open.pop() {
            taken.layers.positions(&mut folder.layers);
            open.extend(folder.folders.iter_mut());
        }

        for &at in taken.folders.0.iter().rev() {
            take_folder(&mut f.layer_folders, &mut { at });
        }
        if !taken.folders.is_empty() {
            f.scene_pages.retain_mut(|(_, page)| {
                let held = page.hidden_layer_folders.len();
                taken.folders.positions(&mut page.hidden_layer_folders);
                page.hidden_layer_folders.len() == held || *page != PageExtras::default()
            });
        }

        taken.scenes.single(&mut raw.selected_scene);
        taken.scenes.keys(&mut f.scene_pages);
        taken.scenes.keys(&mut f.scene_environment);
        taken.styles.single(&mut raw.active_style);

        let ids = &mut raw.object_ids;
        taken.materials.keys(&mut ids.materials);
        taken.layers.keys(&mut ids.layers);
        taken.styles.keys(&mut ids.styles);
        taken.scenes.keys(&mut ids.scenes);
        taken.scenes.keys(&mut ids.photos);
        taken.definitions.keys(&mut ids.definitions);
        taken.fonts.keys(&mut ids.fonts);
        taken.folders.keys(&mut ids.layer_folders);
        taken.environments.keys(&mut ids.environments);
        taken.hatch_patterns.keys(&mut ids.hatch_patterns);

        if !taken.fonts.is_empty() {
            raw.texts
                .iter_mut()
                .for_each(|x| taken.fonts.single(&mut x.font));
            (raw.dimensions.iter_mut()).for_each(|x| taken.fonts.single(&mut x.font));
            (raw.radial_dimensions.iter_mut()).for_each(|x| taken.fonts.single(&mut x.font));
            if let Some(d) = &mut raw.text_defaults {
                taken.fonts.single(&mut d.font);
                taken.fonts.single(&mut d.screen_font);
            }
            if let Some(d) = &mut raw.dimension_defaults {
                taken.fonts.single(&mut d.font);
            }
        }

        if !taken.hatch_patterns.is_empty() {
            for list in [&mut f.material_hatch, &mut f.instance_hatch] {
                list.retain_mut(|h| taken.hatch_patterns.moved(h.1).map(|to| h.1 = to).is_some());
            }
            for s in raw.geometry.iter_mut().flat_map(|r| &mut r.sections) {
                taken.hatch_patterns.single(&mut s.hatch);
            }
        }

        if !taken.environments.is_empty() {
            taken.environments.single(&mut f.current_environment);
            for (scene, page) in &mut f.scene_environment {
                let Some(held) = page.environment else {
                    continue;
                };
                page.environment = taken.environments.moved(held);
                if page.environment.is_none() {
                    *page = NOT_SAVED;
                    if let Some(s) = raw.scenes.get_mut(*scene) {
                        s.saved.0 &= !SceneProperties::ENVIRONMENT;
                    }
                }
            }
        }

        if !taken.definitions.is_empty() {
            (raw.definition_links)
                .retain_mut(|l| taken.definitions.moved(l.1).map(|to| l.1 = to).is_some());
        }
        macro_rules! lists {
            ($($held:expr, $list:ident);+ $(;)?) => {$(
                taken.$list.list(&mut $held);
                taken.$list.table(&mut t.$list);
            )+};
        }
        lists!(
            raw.materials, materials;
            raw.layers, layers;
            raw.definitions, definitions;
            raw.guides, guides;
            raw.texts, texts;
            raw.dimensions, dimensions;
            raw.radial_dimensions, radial_dimensions;
            raw.scenes, scenes;
            raw.styles, styles;
            raw.fonts, fonts;
            raw.watermarks, watermarks;
            raw.classifications, classifications;
            f.hatch_patterns, hatch_patterns;
            f.environments, environments;
            f.snaps, snaps;
            f.procedures, procedures;
        );
        taken.folders.table(&mut t.folders);
        if !taken.definitions.is_empty() {
            for s in &mut f.snaps {
                taken.definitions.single(&mut s.definition);
            }
            for p in &mut f.procedures {
                let to = |d: usize| taken.definitions.moved(d);
                p.definition = to(p.definition).unwrap_or(p.definition);
                (p.results).retain_mut(|r| to(r.definition).map(|to| r.definition = to).is_some());
            }
        }
    }

    /// Take out of the model what `taken` says, the radial dimensions of
    /// what goes and the annotations that hung on it alone; whatever names
    /// any of it, or anything after it in a list, follows, what is carried
    /// for it included.
    fn take_out(&mut self, taken: Removal) {
        self.carry(|m| m.take_out_loose(taken));
    }

    fn take_out_loose(&mut self, mut taken: Removal) {
        self.changed = true;
        self.tables.greatest_key = None;
        self.tables.lookups = Default::default();
        let raw = &*self.raw;
        let styles = taken.styles.0.iter().filter_map(|&i| raw.styles.get(i));
        let styles: Vec<String> = styles.map(|s| s.name.clone()).collect();
        let active = raw.active_style.is_some_and(|i| taken.styles.has(i));
        let text = !styles.is_empty() && raw.carried.has_current_text(raw);
        if !taken.watermarks.is_empty() {
            self.edit_carried(|carried, m| carried.place_watermarks(&m.watermarks));
        }
        self.cut_radials(&mut taken);
        for (at, anchor) in self.settle_anchors(&mut taken) {
            self.store_anchor(at, anchor);
        }
        let ids = self.taken_ids(&taken);
        self.forget_ids(&taken, &ids);
        let places = self.raw.carried.places_after(&self.raw, &taken);

        let removed: HashSet<u32> = if taken.definitions.is_empty() {
            HashSet::new()
        } else {
            let links = self.raw.definition_links.iter();
            links
                .filter(|l| taken.definitions.has(l.1))
                .map(|l| l.0)
                .collect()
        };
        if !taken.gone_runs.is_empty() || taken.runs.values().any(|c| !c.placed.is_empty()) {
            self.retain_placements(|r, at, _| taken.owner(Owner::Instance(r, at)).is_some());
        }
        if !taken.gone_runs.is_empty() || taken.runs.values().any(|c| !c.images.is_empty()) {
            self.retain_images(|r, at| taken.owner(Owner::Image(r, at)).is_some());
        }
        for (&r, cut) in &taken.runs {
            self.cut_run(r, cut);
        }
        for a in &taken.gone_runs.0 {
            if let Some(within) = self.tables.owner(*a) {
                self.forget_weld(within);
                self.tables.elements.forget(Container::of(within));
            }
        }
        // A row of no placement, all that is left of the definition's.
        if !removed.is_empty() {
            for row in &mut self.raw.instances {
                if removed.contains(&row.defref) {
                    (row.defref, row.definition) = (0, None);
                }
            }
        }
        self.cut_model_lists(&taken);
        let held = self.raw.dictionaries.len();
        (self.raw.dictionaries)
            .retain_mut(|a| taken.owner(a.owner).map(|to| a.owner = to).is_some());
        if !self.raw.edge_textures.is_empty() {
            let held = std::mem::take(&mut self.raw.edge_textures);
            self.raw.edge_textures = (held.into_iter())
                .filter_map(|(owner, t)| Some((taken.owner(owner)?, t)))
                .collect();
        }
        // What an image holds beside its placement goes with it.
        if !self.raw.image_own.is_empty() {
            let held = std::mem::take(&mut self.raw.image_own);
            self.raw.image_own = (held.into_iter())
                .filter_map(|((r, i), o)| match taken.owner(Owner::Image(r, i))? {
                    Owner::Image(r, i) => Some(((r, i), o)),
                    _ => None,
                })
                .collect();
        }
        let left = self.raw.dictionaries.len();
        if left != held {
            self.raw.geo_located = geo_located_in(&self.raw.dictionaries);
        }
        if !taken.definitions.is_empty() {
            self.cut_runs(&taken.gone_runs);
        }
        self.edit_carried(|carried, m| carried.cut(&taken, m, &styles, active, text, &places));
        self.forget_pids();
    }

    /// Take faces out, each by its run and place, with the vertices only
    /// they named.
    pub(crate) fn take_faces(&mut self, faces: impl Iterator<Item = (usize, usize)>) {
        let mut taken = Removal::default();
        for (r, at) in faces {
            taken.runs.entry(r).or_default().faces.add(at);
        }
        for (&r, cut) in &mut taken.runs {
            let mesh = &self.raw.geometry[r].mesh;
            let corners = |f: &crate::MeshFace| -> Vec<u32> {
                std::iter::once(&f.outer)
                    .chain(&f.holes)
                    .flatten()
                    .copied()
                    .collect()
            };
            let (mut bare, mut kept) = (HashSet::new(), HashSet::new());
            for (at, f) in mesh.faces.iter().enumerate() {
                let to = if cut.faces.has(at) {
                    &mut bare
                } else {
                    &mut kept
                };
                to.extend(corners(f));
            }
            kept.extend(mesh.edges.iter().flat_map(|e| [e.v0, e.v1]));
            cut.vertices = Cut::unordered(bare.difference(&kept).map(|&v| v as usize));
        }
        self.take_out(taken);
    }

    fn take_from_run(&mut self, id: EntityId, cut: fn(&mut RunCut) -> &mut Cut) {
        let owner = self.raw_owner(id.into());
        let (run, at) = match owner {
            Some(
                Owner::Image(r, i)
                | Owner::Instance(r, i)
                | Owner::Face(r, i)
                | Owner::Curve(r, i)
                | Owner::SectionPlane(r, i)
                | Owner::GuidePoint(r, i)
                | Owner::Polyline(r, i),
            ) => (r, i),
            _ => return,
        };
        let mut taken = Removal::default();
        *cut(taken.runs.entry(run).or_default()) = Cut::one(at);
        self.take_out(taken);
    }
}

/// `remove_…` of the entries of a container's lists that take nothing of
/// the mesh with them.
macro_rules! remove_in_run {
    ($($(#[$doc:meta])* $remove:ident, $get:ident, $id:ty, $list:ident, $what:literal);+ $(;)?) => {
        impl Model {
            $(
                $(#[$doc])*
                pub fn $remove(&mut self, id: $id) -> Result<(), Error> {
                    self.$get(id).ok_or_else(|| gone($what))?;
                    self.take_from_run(id.into(), |c| &mut c.$list);
                    Ok(())
                }
            )+
        }
    };
}

remove_in_run!(
    /// Remove a placement, its name and its dictionaries. A text attached
    /// through it and a dimension attached through it at both ends go too;
    /// a dimension's one end stays as a point where it was.
    remove_instance, instance, InstanceId, placed, "instance";
    /// Remove a placed image; the annotations on it as for
    /// [`remove_instance`](Self::remove_instance). Its definition stays.
    remove_image, image, ImageId, images, "image";
    /// Remove a face. Its edges stay. What was attached to it stays as a
    /// point at the average of the face's corners: a point of the face, not
    /// the point it was attached at, which the file stores in a frame that
    /// is not decoded ([`Anchor::OnFace`](crate::Anchor)).
    remove_face, face, FaceId, faces, "face";
    /// Remove a curve and the radial dimensions on its edges. The edges
    /// stay.
    remove_curve, curve, CurveId, curves, "curve";
    /// Remove a section plane.
    remove_section_plane, section_plane, SectionPlaneId, sections, "section plane";
    /// Remove a construction point.
    remove_guide_point, guide_point, GuidePointId, guide_points, "guide point";
    /// Remove a polyline.
    remove_polyline, polyline, PolylineId, polylines, "polyline";
);

/// `remove_…` of the entries of the model's lists.
macro_rules! remove_listed {
    ($($(#[$doc:meta])* $remove:ident, $id:ty, $list:ident, $what:literal);+ $(;)?) => {
        impl Model {
            $(
                $(#[$doc])*
                pub fn $remove(&mut self, id: $id) -> Result<(), Error> {
                    let at = self.tables.$list.position(id.0).ok_or_else(|| gone($what))?;
                    self.take_out(Removal {
                        $list: Cut::one(at),
                        ..Default::default()
                    });
                    Ok(())
                }
            )+
        }
    };
}

remove_listed!(
    /// Remove a material with its physically based properties and its use of
    /// a hatch pattern. What was painted with it has no material.
    remove_material, MaterialId, materials, "material";
    /// Remove a layer folder. Its layers and subfolders go to the folder
    /// that held it, or to the top level.
    remove_layer_folder, LayerFolderId, folders, "layer folder";
    /// Remove a construction line.
    remove_guide, GuideId, guides, "guide";
    /// Remove a text.
    remove_text, TextId, texts, "text";
    /// Remove a linear dimension.
    remove_dimension, DimensionId, dimensions, "dimension";
    /// Remove a radius or diameter dimension.
    remove_radial_dimension, RadialDimensionId, radial_dimensions, "radial dimension";
    /// Remove a scene. The model has no selected scene if it was that one.
    remove_scene, SceneId, scenes, "scene";
    /// Remove a font. What used it names none.
    remove_font, FontId, fonts, "font";
    /// Remove a watermark of the current view.
    remove_watermark, WatermarkId, watermarks, "watermark";
    /// Remove a classification schema.
    remove_classification, ClassificationId, classifications, "classification";
    /// Remove a hatch pattern. What used it has none.
    remove_hatch_pattern, HatchPatternId, hatch_patterns, "hatch pattern";
    /// Remove an environment. A scene that saved it saves none.
    remove_environment, EnvironmentId, environments, "environment";
    /// Remove a snap.
    remove_snap, SnapId, snaps, "snap";
    /// Remove a procedure. The definition keeps its content.
    remove_procedure, ProcedureId, procedures, "procedure";
);

impl Model {
    /// Remove a layer. Everything on it moves to the default layer, which
    /// is the active one afterwards if it was this one. The default layer
    /// cannot be removed: [`ErrorKind::InvalidInput`](crate::ErrorKind).
    pub fn remove_layer(&mut self, id: LayerId) -> Result<(), Error> {
        let at = (self.tables.layers.position(id.0)).ok_or_else(|| gone("layer"))?;
        if at == 0 {
            return Err(Error::invalid_input(
                "the default layer cannot be removed".into(),
            ));
        }
        self.take_out(Removal {
            layers: Cut::one(at),
            ..Default::default()
        });
        Ok(())
    }

    /// Remove a definition with everything in it, every placement of it,
    /// and what is held for it: its annotations, dictionaries, snaps and
    /// procedure, and the results of other procedures that place it. The
    /// annotations attached through its placements are as for
    /// [`remove_instance`](Self::remove_instance).
    pub fn remove_definition(&mut self, id: DefinitionId) -> Result<(), Error> {
        let at = (self.tables.definitions.position(id.0)).ok_or_else(|| gone("definition"))?;
        self.take_out(self.cut_definitions(Cut::one(at)));
        Ok(())
    }

    /// Remove a style. A scene that names it keeps its display settings and
    /// loses the name. If it was the active style, the first of those left
    /// is.
    pub fn remove_style(&mut self, id: StyleId) -> Result<(), Error> {
        let at = (self.tables.styles.position(id.0)).ok_or_else(|| gone("style"))?;
        let active = self.active_style() == Some(id);
        let stored = self.raw.active_style == Some(at);
        let old = self.raw.styles[at].name.clone();
        // A scene names the first style of a name.
        if self.raw.styles.iter().position(|s| s.name == old) == Some(at) {
            for scene in &mut self.raw.scenes {
                if scene.style.as_ref() == Some(&old) {
                    scene.style = None;
                }
            }
        }
        self.take_out(Removal {
            styles: Cut::one(at),
            ..Default::default()
        });
        if active {
            match self.raw.styles.first().map(|s| s.name.clone()) {
                Some(new) => {
                    if stored {
                        self.raw.active_style = Some(0);
                    }
                    self.rename_current_style(&old, &new);
                }
                None => self.raw.features.current_style = None,
            }
        }
        Ok(())
    }

    /// Remove an edge with every face it bounds, the vertices it leaves
    /// without an edge, the radial dimensions on it and, with its last
    /// edge, its curve. What was attached to any of them stays as a point
    /// where it was.
    pub fn remove_edge(&mut self, id: EdgeId) -> Result<(), Error> {
        self.edge(id).ok_or_else(|| gone("edge"))?;
        let Some(Owner::Edge(run, at)) = self.raw_owner(OwnerId::from(id)) else {
            return Err(gone("edge"));
        };
        let mut taken = Removal::default();
        self.cut_edges(&mut taken, run, Cut::one(at));
        self.take_out(taken);
        Ok(())
    }

    /// The run of a container that is in the model, `None` for one that
    /// holds nothing.
    fn held_run(&self, within: Entities) -> Result<Option<usize>, Error> {
        if let Entities::Definition(d) = within {
            self.definition(d).ok_or_else(|| gone("definition"))?;
        }
        Ok(self.tables.run(within))
    }

    /// Remove the faces of a container for which `keep` is false, in one
    /// pass, as [`remove_face`](Self::remove_face) does each.
    pub fn retain_faces(
        &mut self,
        within: Entities,
        mut keep: impl FnMut(FaceId) -> bool,
    ) -> Result<(), Error> {
        let Some(run) = self.held_run(within)? else {
            return Ok(());
        };
        let mut faces = Cut::default();
        for (at, id) in self.faces(within).enumerate() {
            if !keep(id) {
                faces.add(at);
            }
        }
        if !faces.is_empty() {
            let mut taken = Removal::default();
            taken.runs.entry(run).or_default().faces = faces;
            self.take_out(taken);
        }
        Ok(())
    }

    /// Remove the edges of a container for which `keep` is false, in one
    /// pass, as [`remove_edge`](Self::remove_edge) does each.
    pub fn retain_edges(
        &mut self,
        within: Entities,
        mut keep: impl FnMut(EdgeId) -> bool,
    ) -> Result<(), Error> {
        let Some(run) = self.held_run(within)? else {
            return Ok(());
        };
        let mut edges = Cut::default();
        for (at, id) in self.edges(within).enumerate() {
            if !keep(id) {
                edges.add(at);
            }
        }
        if !edges.is_empty() {
            let mut taken = Removal::default();
            self.cut_edges(&mut taken, run, edges);
            self.take_out(taken);
        }
        Ok(())
    }

    /// Remove everything a container holds, its annotations, snaps and
    /// procedure included. A definition stays, with its name, identifier,
    /// placements and dictionaries, to be filled anew.
    pub fn clear(&mut self, within: Entities) -> Result<(), Error> {
        let run = self.held_run(within)?;
        let own = match within {
            Entities::Root => None,
            Entities::Definition(d) => self.tables.definitions.position(d.0),
        };
        let mut taken = Removal::default();
        self.cut_annotations(&mut taken, |w| w == within);
        let f = &self.raw.features;
        taken.snaps = Cut::of(&f.snaps, |s| s.definition == own);
        taken.procedures = Cut::of(&f.procedures, |p| Some(p.definition) == own);
        if let Some(r) = run {
            let held = &self.raw.geometry[r];
            taken.runs.insert(
                r,
                RunCut {
                    placed: Cut::all(held.placed.len()),
                    images: Cut::all(held.images.len()),
                    vertices: Cut::all(held.mesh.vertices.len()),
                    edges: Cut::all(held.mesh.edges.len()),
                    faces: Cut::all(held.mesh.faces.len()),
                    curves: Cut::all(held.curves.len()),
                    sections: Cut::all(held.sections.len()),
                    guide_points: Cut::all(held.guide_points.len()),
                    polylines: Cut::all(held.polylines.len()),
                },
            );
        }
        self.take_out(taken);
        if let Some(r) = run {
            let held = &mut self.raw.geometry[r];
            held.active_section = None;
            held.relationships.clear();
            held.curve_members.clear();
        }
        Ok(())
    }

    /// Move a placement to another container; it keeps its handle, name,
    /// persistent id and dictionaries. Where an entity of the destination
    /// that is not a vertex has the same persistent id, the placement gets
    /// a new one, and every scene's hidden list that holds the old id holds
    /// the new one beside it. The cycle rule is
    /// [`add_instance`](Self::add_instance)'s. An annotation attached
    /// through the placement stays, as a point where it was. The
    /// relationships of the placement in its old container are dropped.
    ///
    /// Ids that other entities share are not looked at: see
    /// [`move_image`](Self::move_image).
    pub fn move_instance(&mut self, id: InstanceId, to: Entities) -> Result<(), Error> {
        let held = self.instance(id).ok_or_else(|| gone("instance"))?;
        let (definition, pid) = (held.definition(), held.persistent_id());
        self.held_run(to)?;
        if self.entities_of(EntityId::Instance(id)) == Some(to) {
            return Ok(());
        }
        match definition {
            Some(d) => self.placeable(to, d).map(drop)?,
            None => self.check_container(to)?,
        }
        let target = self.ensure_run(to)?;
        self.keep_pid_apart(id.into(), pid, to)?;
        let (run, at, _) = (self.tables.placement(id)).ok_or_else(|| gone("instance"))?;
        let place = self.raw.geometry[target].placed.len();
        self.move_entry(
            Removal::placement(run, at),
            [Owner::Instance(run, at), Owner::Instance(target, place)],
            |m| (m.move_placement(id, target)).ok_or_else(|| gone("instance")),
        )
    }

    /// Move an image to another container; it keeps its handle, persistent
    /// id, definition and dictionaries, its own name, paint, lock and
    /// identifier string, and a scene that hides it goes on hiding it. Where
    /// something else that is not a vertex has the same persistent id, in
    /// any container, the image gets a new one: a scene that hid the image
    /// names the new id, and a scene that hid the other holder keeps the old
    /// one. An annotation attached to the image stays, as a point where it
    /// was. The relationships of the image in its old container are dropped.
    ///
    /// Only the image's own id in the hidden lists is repaired. A move can
    /// change the order in which definitions are written, and an id that
    /// entities of two definitions share then names the other of them; a
    /// scene's active section planes can gain a plane that shared the
    /// image's id.
    /// [`make_persistent_ids_unique`](Self::make_persistent_ids_unique)
    /// before the move rules both out.
    ///
    /// A handle that names no image is
    /// [`ErrorKind::NoSuchEntity`](crate::ErrorKind::NoSuchEntity). A
    /// container that is the image's own definition, or is nested in it, is
    /// [`ErrorKind::InvalidModel`](crate::ErrorKind::InvalidModel), and the
    /// definition of another image is
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind::InvalidInput).
    pub fn move_image(&mut self, id: ImageId, to: Entities) -> Result<(), Error> {
        let held = self.image(id).ok_or_else(|| gone("image"))?;
        let (definition, pid) = (held.definition(), held.persistent_id());
        self.held_run(to)?;
        if self.entities_of(EntityId::Image(id)) == Some(to) {
            return Ok(());
        }
        // Before the rule on image definitions, which has another kind.
        if let (Some(d), Entities::Definition(holder)) = (definition, to) {
            if holder == d || self.nesting().contains(d.0, holder.0) {
                return Err(Error::invalid_model(
                    "the image's definition would contain itself".into(),
                ));
            }
        }
        self.check_container(to)?;
        // An id another entity has too, anywhere, can name the other once
        // the image is elsewhere.
        let shared = self.pid_shared(pid);
        if shared {
            self.check_pids(1)?;
        }
        let target = self.ensure_run(to)?;
        if shared {
            self.part_hidden_pid(id.into())?;
        }
        let (run, at, _) = (self.tables.image(id)).ok_or_else(|| gone("image"))?;
        let place = self.raw.geometry[target].images.len();
        self.move_entry(
            Removal::image(run, at),
            [Owner::Image(run, at), Owner::Image(target, place)],
            |m| (m.move_image_entry(id, target)).ok_or_else(|| gone("image")),
        )
    }

    /// Before an entity with the id `pid` goes to `to`: an anchor there that
    /// finds another entity by the same id goes on finding it.
    fn keep_pid_apart(&mut self, id: EntityId, pid: u32, to: Entities) -> Result<(), Error> {
        if pid != 0 && self.holds_pid(to, pid, false) {
            self.ensure_own_pid(id)?;
        }
        Ok(())
    }

    /// Move a placement or an image to another run by `change`. `taken` is
    /// its removal from where it is; `from` names it before and `now` after.
    /// What is held for it follows; what found it in its old container does
    /// not.
    fn move_entry(
        &mut self,
        taken: Removal,
        [from, now]: [Owner; 2],
        change: impl FnOnce(&mut Model) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.carry(|m| m.detach_anchors(&taken, None));
        let ids = self.taken_ids(&taken);
        let mut vertices = None;
        let mut stays = HashMap::new();
        for &run in taken.runs.keys() {
            let held = &self.raw.geometry[run].relationships;
            let lost = Cut::of(held, |pair| {
                (pair.iter()).any(|&p| {
                    ids.all.contains(&p) && {
                        let vertices =
                            vertices.get_or_insert_with(|| self.staying_vertices(&taken, &ids));
                        let stays = stays.entry((run, p));
                        !*stays
                            .or_insert_with(|| self.stays_with_pid(&taken, vertices, Some(run), p))
                    }
                })
            });
            if !lost.is_empty() {
                lost.list(&mut self.raw.geometry[run].relationships);
            }
        }
        let to = |owner| taken.owner(owner).unwrap_or(now);
        self.carry_but(from, |m| {
            change(m)?;
            for a in &mut m.raw.dictionaries {
                a.owner = to(a.owner);
            }
            // What an image holds beside its placement is kept by place.
            if !m.raw.image_own.is_empty() {
                let held = std::mem::take(&mut m.raw.image_own);
                m.raw.image_own = (held.into_iter())
                    .map(|((r, i), o)| match to(Owner::Image(r, i)) {
                        Owner::Image(to_r, to_i) => ((to_r, to_i), o),
                        _ => ((r, i), o),
                    })
                    .collect();
            }
            m.raw.carried.move_nested(|owner| Some(to(owner)));
            m.raw.carried.move_listed(|owner| Some(to(owner)));
            m.edit_carried(|carried, model| carried.move_constants(model, from, now));
            Ok(())
        })?;
        self.changed = true;
        Ok(())
    }

    /// Remove every material nothing uses, and return their handles. A use
    /// is a painted entity, the current material, or the image of another
    /// material's physically based properties kept in its folder.
    pub fn remove_unused_materials(&mut self) -> Vec<MaterialId> {
        let raw = &*self.raw;
        let [slots, _] = crate::edit::named_slots(raw);
        let links = raw.material_links.iter();
        let mut used: HashSet<usize> = links
            .filter(|l| slots.contains(&l.0))
            .map(|l| l.1)
            .collect();
        used.extend(raw.current_material);
        // The owner of a slot read in another material's folder is, as the
        // writer finds it, the material of that folder with the owner's
        // name, else the first of that name.
        let folders = raw.carried.has_slot_owners().then(|| {
            let mut names = crate::archive_build::FolderNames::default();
            crate::archive_build::document_folders(
                &raw.materials,
                &raw.layers,
                &raw.carried,
                &mut names,
            )
            .0
        });
        let mut place_of = HashMap::new();
        for (i, folder) in folders.iter().flatten().enumerate() {
            place_of.entry(folder.as_str()).or_insert(i);
        }
        let mut shared = HashSet::new();
        for (m, pbr) in &raw.features.material_pbr {
            for t in crate::archive_build_features::slots_of(pbr)
                .into_iter()
                .flatten()
            {
                let Some(name) = raw.carried.slot_owner(&t.path) else {
                    continue;
                };
                let folder = crate::archive_build_features::member_of(&t.path).map(|x| x.0);
                let host = folder
                    .and_then(|f| place_of.get(f).copied())
                    .filter(|&i| crate::edit::material_name(&raw.materials[i]) == name);
                match host {
                    Some(host) if host != *m => {
                        used.insert(host);
                    }
                    Some(_) => {}
                    None => {
                        shared.insert((name, *m));
                    }
                }
            }
        }
        let mut first_of = HashMap::new();
        if !shared.is_empty() {
            for (i, material) in raw.materials.iter().enumerate() {
                first_of
                    .entry(crate::edit::material_name(material))
                    .or_insert(i);
            }
        }
        for (name, m) in shared {
            let own = raw.materials.get(m).map(crate::edit::material_name);
            if own != Some(name) {
                used.extend(first_of.get(name));
            }
        }
        let unused = Cut((0..raw.materials.len())
            .filter(|i| !used.contains(i))
            .collect());
        let ids = (unused.0.iter()).filter_map(|&i| self.tables.materials.id(i));
        let ids: Vec<_> = ids.map(MaterialId).collect();
        if !ids.is_empty() {
            self.take_out(Removal {
                materials: unused,
                ..Default::default()
            });
        }
        ids
    }

    /// Remove every layer nothing uses, and return their handles. A use is
    /// an entity on it, a scene that hides it, a layer folder that lists it
    /// or its being the active layer; the default layer always stays.
    pub fn remove_unused_layers(&mut self) -> Vec<LayerId> {
        let raw = &*self.raw;
        let [_, slots] = crate::edit::named_slots(raw);
        let links = raw.layer_links.iter();
        let mut used: HashSet<usize> = links
            .filter(|l| slots.contains(&l.0))
            .map(|l| l.1)
            .collect();
        used.extend(raw.active_layer);
        used.extend(raw.scenes.iter().flat_map(|s| &s.hidden_layers));
        let folders = crate::tables::folders(&raw.features.layer_folders);
        used.extend(folders.iter().flat_map(|f| &f.1.layers));
        let unused = Cut((1..raw.layers.len())
            .filter(|i| !used.contains(i))
            .collect());
        let ids = (unused.0.iter()).filter_map(|&i| self.tables.layers.id(i));
        let ids: Vec<_> = ids.map(LayerId).collect();
        if !ids.is_empty() {
            self.take_out(Removal {
                layers: unused,
                ..Default::default()
            });
        }
        ids
    }

    /// Remove every group definition nothing places, then those only they
    /// placed, until none is left, and return their handles. A placement by
    /// a procedure counts; one in the group itself does not.
    pub fn remove_unplaced_groups(&mut self) -> Vec<DefinitionId> {
        let raw = &*self.raw;
        let n = raw.definitions.len();
        let links: HashMap<u32, usize> = raw.definition_links.iter().copied().collect();
        // By definition, how often it is placed elsewhere and what it places.
        let mut placed = vec![0usize; n];
        let mut places: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut place = |holder: Option<usize>, d: usize| {
            if d < n && holder != Some(d) {
                placed[d] += 1;
                if let Some(h) = holder.filter(|&h| h < n) {
                    places[h].push(d);
                }
            }
        };
        for (r, run) in raw.geometry.iter().enumerate() {
            let holder = match self.tables.owner(r) {
                Some(Entities::Definition(d)) => self.tables.definitions.position(d.0),
                _ => None,
            };
            let defrefs = run.placed.iter().map(|p| p.defref);
            for defref in defrefs.chain(run.images.iter().map(|i| i.defref)) {
                if let Some(&d) = links.get(&defref) {
                    place(holder, d);
                }
            }
        }
        for p in &raw.features.procedures {
            for r in &p.results {
                place(Some(p.definition), r.definition);
            }
        }
        let group = |d: usize| raw.definitions[d].kind == DefinitionKind::Group;
        let mut order: Vec<usize> = (0..n).filter(|&d| group(d) && placed[d] == 0).collect();
        let mut next = 0;
        while let Some(&d) = order.get(next) {
            next += 1;
            for &inner in &places[d] {
                placed[inner] -= 1;
                if placed[inner] == 0 && group(inner) {
                    order.push(inner);
                }
            }
        }
        let ids = order.iter().filter_map(|&d| self.tables.definitions.id(d));
        let ids: Vec<_> = ids.map(DefinitionId).collect();
        if !ids.is_empty() {
            let cut = Cut::unordered(order.into_iter());
            self.take_out(self.cut_definitions(cut));
        }
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Definition;

    const FILES: [&str; 7] = [
        "2017/house.skp",
        "2017/feature-pack.skp",
        "2017/pid-stress.skp",
        "2016/annotation-order.skp",
        "2026/house.skp",
        "2027/attr-nested.skp",
        "third-party/theater-2026.skp",
    ];

    fn read(file: &str) -> Model {
        let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        Model::parse(&std::fs::read(corpus.join(file)).unwrap()).unwrap()
    }

    /// What is told of an entity: its container, id, dictionaries and layer.
    type Told = (Entities, u32, String, LayerId);

    fn told(m: &Model) -> HashMap<EntityId, Told> {
        let mut out = HashMap::new();
        let all = m.definitions().map(Entities::Definition);
        for c in std::iter::once(Entities::Root).chain(all) {
            macro_rules! tell {
                ($($list:ident, $get:ident, $kind:ident);+ $(;)?) => {$(
                    for id in m.$list(c) {
                        let x = m.$get(id).unwrap();
                        let e = EntityId::$kind(id);
                        assert_eq!(m.entities_of(e), Some(c));
                        let held = format!("{:?}", m.attributes(e.into()));
                        let was = out.insert(e, (c, x.persistent_id(), held, x.layer()));
                        assert!(was.is_none());
                    }
                )+};
            }
            tell!(
                edges, edge, Edge;
                faces, face, Face;
                instances, instance, Instance;
                images, image, Image;
                section_planes, section_plane, SectionPlane;
                guide_points, guide_point, GuidePoint;
                polylines, polyline, Polyline;
                guides, guide, Guide;
                texts, text, Text;
                dimensions, dimension, Dimension;
                radial_dimensions, radial_dimension, RadialDimension;
            );
            for id in m.vertices(c) {
                let pid = m.vertex(id).unwrap().persistent_id();
                out.insert(id.into(), (c, pid, String::new(), m.default_layer()));
            }
            for id in m.curves(c) {
                let pid = m.curve(id).unwrap().persistent_id();
                out.insert(id.into(), (c, pid, String::new(), m.default_layer()));
            }
        }
        out
    }

    /// Every handle that is left tells what it told, and the lookups are
    /// those of the raw model as it is.
    fn sound(m: &Model, before: &HashMap<EntityId, Told>, what: &str) {
        assert_eq!(m.raw.check_coherent(), Ok(()), "{what}");
        let after = told(m);
        for (id, now) in &after {
            let was = &before[id];
            assert_eq!(
                (now.0, now.1, &now.2),
                (was.0, was.1, &was.2),
                "{what}: {id:?}"
            );
            if m.layer(was.3).is_some() {
                assert_eq!(now.3, was.3, "{what}: {id:?}");
            } else {
                assert_eq!(now.3, m.default_layer(), "{what}: {id:?}");
            }
        }
        let anew = Model::from_raw(m.as_raw().clone());
        let pids = |m: &Model| {
            let mut out: Vec<_> = told(m).into_values().map(|x| (x.1, x.2)).collect();
            out.sort();
            out
        };
        assert_eq!(pids(m), pids(&anew), "{what}");
    }

    #[test]
    fn what_stays_keeps_its_handle_and_what_is_held_for_it() {
        for file in FILES {
            let whole = read(file);
            let before = told(&whole);
            let mut kinds: BTreeMap<String, Vec<EntityId>> = BTreeMap::new();
            for id in before.keys() {
                let kind = format!("{id:?}");
                let kind = kind.split('(').next().unwrap().to_string();
                kinds.entry(kind).or_default().push(*id);
            }
            for (kind, mut ids) in kinds {
                ids.sort_by_key(|id| before[id].1);
                let mut m = whole.clone();
                let id = ids[ids.len() / 3];
                match id {
                    EntityId::Vertex(_) => continue,
                    EntityId::Edge(x) => m.remove_edge(x),
                    EntityId::Face(x) => m.remove_face(x),
                    EntityId::Curve(x) => m.remove_curve(x),
                    EntityId::Instance(x) => m.remove_instance(x),
                    EntityId::Image(x) => m.remove_image(x),
                    EntityId::SectionPlane(x) => m.remove_section_plane(x),
                    EntityId::GuidePoint(x) => m.remove_guide_point(x),
                    EntityId::Polyline(x) => m.remove_polyline(x),
                    EntityId::Guide(x) => m.remove_guide(x),
                    EntityId::Text(x) => m.remove_text(x),
                    EntityId::Dimension(x) => m.remove_dimension(x),
                    EntityId::RadialDimension(x) => m.remove_radial_dimension(x),
                }
                .unwrap();
                assert!(!told(&m).contains_key(&id));
                sound(&m, &before, &format!("{file}: {kind}"));
            }
            macro_rules! listed {
                ($($list:ident, $remove:ident);+ $(;)?) => {$(
                    let ids: Vec<_> = whole.$list().collect();
                    if let Some(&id) = ids.get(ids.len() / 2).filter(|_| ids.len() > 1) {
                        let mut m = whole.clone();
                        m.$remove(id).unwrap();
                        sound(&m, &before, &format!("{file}: {}", stringify!($remove)));
                        let left: Vec<_> = m.$list().collect();
                        assert!(!left.contains(&id));
                        assert!(left.iter().all(|x| ids.contains(x)));
                    }
                )+};
            }
            listed!(
                materials, remove_material;
                layers, remove_layer;
                definitions, remove_definition;
                scenes, remove_scene;
                styles, remove_style;
                fonts, remove_font;
            );
            let mut m = whole.clone();
            for d in whole.definitions().step_by(3) {
                m.clear(Entities::Definition(d)).unwrap();
                assert_eq!(
                    m.definition(d).unwrap().name(),
                    whole.definition(d).unwrap().name()
                );
            }
            sound(&m, &before, &format!("{file}: clear"));
        }
    }

    #[test]
    fn a_pass_does_what_the_single_calls_do() {
        for file in FILES {
            let whole = read(file);
            let before = told(&whole);
            let all = whole.definitions().map(Entities::Definition);
            let (mut one, mut each) = (whole.clone(), whole.clone());
            for c in std::iter::once(Entities::Root).chain(all).step_by(5) {
                let edges: Vec<_> = whole.edges(c).step_by(7).take(40).collect();
                one.retain_edges(c, |e| !edges.contains(&e)).unwrap();
                edges.iter().for_each(|&e| each.remove_edge(e).unwrap());
                let faces: Vec<_> = one.faces(c).step_by(3).take(40).collect();
                one.retain_faces(c, |f| !faces.contains(&f)).unwrap();
                faces.iter().for_each(|&f| each.remove_face(f).unwrap());
            }
            sound(&one, &before, file);
            assert!(told(&one) == told(&each), "{file}");
            let raw = |m: &Model| format!("{:?}", m.as_raw());
            assert!(raw(&one) == raw(&each), "{file}");
        }
    }

    /// With a definition go its run and what is held by run or definition;
    /// what comes after it in any list follows.
    #[test]
    fn a_definition_in_the_middle() {
        let mut m = read("2017/house.skp");
        let t = crate::Transform::IDENTITY;
        let add = |m: &mut Model, name: &str| {
            let d = m.add_definition(name, DefinitionKind::Component).unwrap();
            let within = Entities::Definition(d);
            let f = m
                .add_face(within, &[[0.0; 3], [9.0, 0.0, 0.0], [9.0, 9.0, 0.0]], &[])
                .unwrap();
            m.set_attributes(f.into(), vec![crate::Dictionary::new(name)])
                .unwrap();
            (d, f)
        };
        let (a, _) = add(&mut m, "A");
        let (b, on_b) = add(&mut m, "B");
        let ib = m.add_instance(Entities::Root, b, t).unwrap();
        m.add_instance(Entities::Definition(b), a, t).unwrap();
        m.remove_definition(a).unwrap();
        assert_eq!(m.raw.check_coherent(), Ok(()));
        assert_eq!(m.attributes(on_b.into())[0].name, "B");
        assert_eq!(m.instance(ib).unwrap().definition(), Some(b));
        assert_eq!(m.instances(Entities::Definition(b)).count(), 0);
        let named = |d: &Definition| d.name == "A";
        assert!(!m.raw.definitions.iter().any(named));
    }

    #[test]
    fn ids_of_their_own() {
        for file in FILES {
            let mut raw = read(file).into_raw();
            // Every fifth edge has the id of its neighbor, every ninth none;
            // and so the vertices.
            for run in &mut raw.geometry {
                for i in (1..run.mesh.edges.len()).step_by(5) {
                    run.mesh.edges[i].pid = run.mesh.edges[i - 1].pid;
                }
                (run.mesh.edges.iter_mut().step_by(9)).for_each(|e| e.pid = 0);
                for i in (1..run.mesh.vertex_pids.len()).step_by(5) {
                    run.mesh.vertex_pids[i] = run.mesh.vertex_pids[i - 1];
                }
            }
            for s in &mut raw.scenes {
                s.hidden_entities.clear();
            }
            let mut m = Model::from_raw(raw);
            let before = told(&m);
            assert!(m.make_persistent_ids_unique() > 0, "{file}");
            assert_eq!(m.make_persistent_ids_unique(), 0, "{file}");
            let mut seen = [HashSet::new(), HashSet::new()];
            for (id, x) in told(&m) {
                let vertex = matches!(id, EntityId::Vertex(_));
                assert!(
                    x.1 != 0 && seen[usize::from(vertex)].insert(x.1),
                    "{file}: {id:?}"
                );
                assert_eq!(x.2, before[&id].2);
            }
        }
    }

    /// Many vertices beside many relationships that name what goes.
    #[test]
    fn many_relationships_of_a_moved_and_a_removed_placement_cost_linear_time() {
        let make = |n: usize| {
            let mut m = Model::new();
            let kind = crate::DefinitionKind::Component;
            let [a, b] = ["A", "B"].map(|name| m.add_definition(name, kind).unwrap());
            let place = crate::Transform::IDENTITY;
            let i = m.add_instance(Entities::Root, a, place).unwrap();
            m.add_edge(Entities::Definition(a), [0.0; 3], [1.0, 0.0, 0.0])
                .unwrap();
            m.add_edge(Entities::Definition(b), [0.0; 3], [1.0, 0.0, 0.0])
                .unwrap();
            m.add_edge(Entities::Root, [0.0; 3], [1.0, 0.0, 0.0])
                .unwrap();
            let pid = m.instance(i).unwrap().persistent_id();
            let mut raw = m.into_raw();
            let run = (raw.geometry.iter_mut())
                .find(|r| r.def_index.is_none())
                .unwrap();
            for k in 0..n as u32 {
                run.mesh.vertices.push([f64::from(k) + 2.0, 0.0, 0.0]);
                run.mesh.vertex_pids.push(1_000_000 + k);
                run.relationships.push([pid, 1_000_000 + k]);
            }
            Model::from_raw(raw)
        };
        let root = |m: &Model| {
            let held = m.raw.geometry.iter().find(|r| r.def_index.is_none());
            held.unwrap().relationships.len()
        };
        crate::growth::assert_near_linear(3_000, make, |m| {
            let b = m.definitions().nth(1).unwrap();
            let i = m.instances(Entities::Root).next().unwrap();
            m.move_instance(i, Entities::Definition(b)).unwrap();
            assert_eq!(root(m), 0);
        });
        crate::growth::assert_near_linear(3_000, make, |m| {
            let i = m.instances(Entities::Root).next().unwrap();
            m.remove_instance(i).unwrap();
            assert_eq!(root(m), 0);
        });
    }
}
