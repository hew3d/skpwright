//! Persistent ids: the ids of new entities, the id an entity gets of its
//! own before anything is made to refer to it, and the ids of the objects
//! that are not entities.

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

use crate::carried::{watermark_print, Print};
use crate::settings::Anchor;
use crate::stream_build::definition_order;
use crate::{
    Entities, EntityId, Error, Model, Note, NoteKind, Owner, OwnerId, RawModel, Subject, Watermark,
};

/// The persistent ids of the objects that are not entities: materials,
/// layers and their color materials, saved styles, scenes, component
/// definitions, fonts, layer folders, line styles, matched photos,
/// watermark images, environments and hatch patterns (§5.1, §16). Each
/// list is keyed by the owner's place in its list, in order, and holds no
/// 0; a watermark image is keyed by its name and image, which make it one
/// record of a 2021+ file, however many styles show it. A stream file can
/// hold several records of one name and image, whose ids stand in file
/// order; which was whose is carried (`carried::WatermarkRecord`). Not API: see
/// [`RawModel::object_ids`](crate::RawModel::object_ids).
///
/// An id is content: it stays with its owner through an edit of the owner
/// and the removal of a sibling (`remove.rs` moves the keys), and an owner
/// added later has none, which a writer gives as it gives a new entity's.
#[doc(hidden)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectIds {
    pub(crate) materials: Vec<(usize, u32)>,
    /// A layer's own id and its color material's (`Layer17::pid2`,
    /// `0x3c8f`), either 0 for none.
    pub(crate) layers: Vec<(usize, [u32; 2])>,
    pub(crate) styles: Vec<(usize, u32)>,
    pub(crate) scenes: Vec<(usize, u32)>,
    pub(crate) definitions: Vec<(usize, u32)>,
    pub(crate) fonts: Vec<(usize, u32)>,
    /// By the folder's place in the pre-order of the tree.
    pub(crate) layer_folders: Vec<(usize, u32)>,
    /// By the place in the file's list of line styles.
    pub(crate) line_styles: Vec<(usize, u32)>,
    /// By the index of the scene that shows the photo.
    pub(crate) photos: Vec<(usize, u32)>,
    pub(crate) watermarks: Vec<(Print, u32)>,
    pub(crate) environments: Vec<(usize, u32)>,
    pub(crate) hatch_patterns: Vec<(usize, u32)>,
}

fn keyed<T: Copy + Default>(list: &[(usize, T)], at: usize) -> T {
    let found = list.binary_search_by_key(&at, |x| x.0).ok();
    found
        .and_then(|i| list.get(i))
        .map_or_else(T::default, |x| x.1)
}

/// The watermark images whose ids a read has recorded.
pub(crate) type HeldWatermarks = HashSet<(Print, u32)>;

impl ObjectIds {
    pub(crate) fn material(&self, at: usize) -> u32 {
        keyed(&self.materials, at)
    }
    pub(crate) fn layer(&self, at: usize) -> [u32; 2] {
        keyed(&self.layers, at)
    }
    pub(crate) fn style(&self, at: usize) -> u32 {
        keyed(&self.styles, at)
    }
    pub(crate) fn scene(&self, at: usize) -> u32 {
        keyed(&self.scenes, at)
    }
    pub(crate) fn definition(&self, at: usize) -> u32 {
        keyed(&self.definitions, at)
    }
    pub(crate) fn font(&self, at: usize) -> u32 {
        keyed(&self.fonts, at)
    }
    pub(crate) fn layer_folder(&self, at: usize) -> u32 {
        keyed(&self.layer_folders, at)
    }
    pub(crate) fn line_style(&self, at: usize) -> u32 {
        keyed(&self.line_styles, at)
    }
    pub(crate) fn photo(&self, scene: usize) -> u32 {
        keyed(&self.photos, scene)
    }
    pub(crate) fn environment(&self, at: usize) -> u32 {
        keyed(&self.environments, at)
    }
    pub(crate) fn hatch_pattern(&self, at: usize) -> u32 {
        keyed(&self.hatch_patterns, at)
    }

    /// Record the id of a watermark image by its print, unless it is among
    /// the `held`, those recorded so before.
    pub(crate) fn push_watermark(&mut self, print: Print, id: u32, held: &mut HeldWatermarks) {
        if id != 0 && held.insert((print, id)) {
            self.watermarks.push((print, id));
        }
    }

    /// Record the ids of a list given by a map from id to place.
    pub(crate) fn places(list: &mut Vec<(usize, u32)>, held: impl Iterator<Item = (u32, usize)>) {
        list.extend(held.filter(|x| x.0 != 0).map(|(id, at)| (at, id)));
        list.sort_unstable();
        list.dedup_by_key(|x| x.0);
    }

    /// Record the id of the owner at `at`, the next place after any held.
    pub(crate) fn push(list: &mut Vec<(usize, u32)>, at: usize, id: u32) {
        if id != 0 {
            list.push((at, id));
        }
    }

    /// Every id held, in the order in which owners claim a duplicated one
    /// ([`Claims`]): materials, layers and their color materials, styles,
    /// scenes, definitions, fonts, layer folders, line styles, photos,
    /// watermark images, environments, hatch patterns. The pattern names
    /// every list, so that one added here or not at all does not compile.
    fn all_mut(&mut self) -> impl Iterator<Item = &mut u32> {
        let ObjectIds {
            materials,
            layers,
            styles,
            scenes,
            definitions,
            fonts,
            layer_folders,
            line_styles,
            photos,
            watermarks,
            environments,
            hatch_patterns,
        } = self;
        (materials.iter_mut().map(|x| &mut x.1))
            .chain(layers.iter_mut().flat_map(|x| &mut x.1))
            .chain(styles.iter_mut().map(|x| &mut x.1))
            .chain(scenes.iter_mut().map(|x| &mut x.1))
            .chain(definitions.iter_mut().map(|x| &mut x.1))
            .chain(fonts.iter_mut().map(|x| &mut x.1))
            .chain(layer_folders.iter_mut().map(|x| &mut x.1))
            .chain(line_styles.iter_mut().map(|x| &mut x.1))
            .chain(photos.iter_mut().map(|x| &mut x.1))
            .chain(watermarks.iter_mut().map(|x| &mut x.1))
            .chain(environments.iter_mut().map(|x| &mut x.1))
            .chain(hatch_patterns.iter_mut().map(|x| &mut x.1))
    }

    /// Every id held.
    pub(crate) fn all(&self) -> impl Iterator<Item = u32> {
        let mut held = self.clone();
        let all: Vec<u32> = held.all_mut().map(|id| *id).collect();
        all.into_iter().filter(|&id| id != 0)
    }

    /// The greatest id held, 0 for none.
    pub(crate) fn max(&self) -> u32 {
        self.all().max().unwrap_or(0)
    }
}

/// The id an object holds, and the one it is to be written with: the same,
/// or 0 where an entity or an earlier object holds it too.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Claim {
    pub(crate) held: u32,
    pub(crate) kept: u32,
}

/// Which owner keeps each id of a model's objects. One rule for both
/// writers: an entity keeps its own, then the objects in the order of
/// [`ObjectIds::all_mut`].
#[derive(Debug, Clone)]
pub(crate) struct Claims<'m> {
    held: &'m ObjectIds,
    kept: ObjectIds,
    /// Of the first id of each watermark image, by its print.
    watermarks: HashMap<Print, Claim>,
    /// What each id of a watermark image is written with.
    watermark_ids: HashMap<(Print, u32), u32>,
}

macro_rules! claims {
    ($($name:ident),+) => {$(
        pub(crate) fn $name(&self, at: usize) -> Claim {
            Claim {
                held: self.held.$name(at),
                kept: self.kept.$name(at),
            }
        }
    )+};
}

impl<'m> Claims<'m> {
    /// The claims of the objects of `model`, written with the entities it
    /// lists and others of the ids `more`.
    pub(crate) fn of(model: &'m RawModel, more: impl Iterator<Item = u32>) -> Claims<'m> {
        let mut taken: HashSet<u32> = model.entity_pids().chain(more).collect();
        let mut kept = model.object_ids.clone();
        for id in kept.all_mut() {
            if *id != 0 && !taken.insert(*id) {
                *id = 0;
            }
        }
        let held = &model.object_ids;
        let (mut watermarks, mut watermark_ids) = (HashMap::new(), HashMap::new());
        for (&(print, held), &(_, kept)) in held.watermarks.iter().zip(&kept.watermarks) {
            watermarks.entry(print).or_insert(Claim { held, kept });
            watermark_ids.entry((print, held)).or_insert(kept);
        }
        Claims {
            held,
            kept,
            watermarks,
            watermark_ids,
        }
    }

    claims!(
        material,
        style,
        scene,
        definition,
        font,
        layer_folder,
        line_style,
        photo,
        environment,
        hatch_pattern
    );

    /// The layer's own id and its color material's.
    pub(crate) fn layer(&self, at: usize) -> [Claim; 2] {
        let (held, kept) = (self.held.layer(at), self.kept.layer(at));
        let ([own, color], [kept_own, kept_color]) = (held, kept);
        [(own, kept_own), (color, kept_color)].map(|(held, kept)| Claim { held, kept })
    }

    pub(crate) fn watermark(&self, watermark: &Watermark) -> Claim {
        let print = watermark_print(None, watermark);
        self.watermarks.get(&print).copied().unwrap_or_default()
    }

    /// Of a watermark whose own record held the id `held`, 0 for none.
    pub(crate) fn watermark_record(&self, watermark: &Watermark, held: u32) -> Claim {
        let print = watermark_print(None, watermark);
        let kept = self.watermark_ids.get(&(print, held));
        Claim {
            held,
            kept: kept.copied().unwrap_or(0),
        }
    }
}

/// The ids below the greatest that nothing holds, for a new object when
/// counting past the greatest would leave the 32-bit range. `u32::MAX` is
/// not among them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Gaps {
    /// No id up to this one is looked at again.
    last: u32,
    /// What the model holds, found when the first gap is needed.
    held: Option<HashSet<u32>>,
}

impl Gaps {
    /// The lowest id not given yet that is in neither what `held` finds nor
    /// what `taken` says. None only when all 32-bit ids are in use.
    pub(crate) fn take(
        &mut self,
        held: impl FnOnce() -> HashSet<u32>,
        taken: impl Fn(u32) -> bool,
    ) -> Option<u32> {
        let held = self.held.get_or_insert_with(held);
        let mut free = self.last.saturating_add(1)..u32::MAX;
        let id = free.find(|&id| !held.contains(&id) && !taken(id))?;
        self.last = id;
        Some(id)
    }
}

/// The persistent ids of a model's entities.
#[derive(Debug, Clone, Default)]
pub(crate) struct Pids {
    greatest: u32,
    /// By id other than 0, the number of entities that have it: of the
    /// entities that are not vertices, then of the vertices. The two are
    /// apart: a vertex and another entity with one id do not share it.
    held: [HashMap<u32, u32>; 2],
    gaps: Gaps,
}

/// Every id an entity of the model that is not a vertex holds as its own,
/// 0 included.
fn own_pids(m: &RawModel) -> impl Iterator<Item = u32> + '_ {
    let runs = m.geometry.iter().flat_map(|r| {
        (r.mesh.edges.iter().map(|x| x.pid))
            .chain(r.mesh.faces.iter().map(|x| x.pid))
            .chain(r.curves.iter().map(|x| x.pid))
            .chain(r.placed.iter().map(|x| x.pid))
            .chain(r.images.iter().map(|x| x.pid))
            .chain(r.sections.iter().map(|x| x.pid))
            .chain(r.guide_points.iter().map(|x| x.pid))
            .chain(r.polylines.iter().map(|x| x.pid))
    });
    let results = m.features.procedures.iter().flat_map(|p| &p.results);
    runs.chain(m.guides.iter().map(|x| x.pid))
        .chain(m.texts.iter().map(|x| x.pid))
        .chain(m.dimensions.iter().map(|x| x.pid))
        .chain(m.radial_dimensions.iter().map(|x| x.pid))
        .chain(m.features.snaps.iter().map(|x| x.pid))
        .chain(results.map(|x| x.pid))
}

/// The map of one of the two spaces of ids: the vertices', or the other
/// entities'.
fn space_mut<T>(spaces: &mut [T; 2], vertex: bool) -> &mut T {
    let [others, vertices] = spaces;
    if vertex {
        vertices
    } else {
        others
    }
}

/// What has a persistent id, by position in the raw lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holder {
    Entity(Owner),
    Snap(usize),
    /// A result of a procedure.
    Result(usize, usize),
}

impl Holder {
    fn pid(self, m: &RawModel) -> Option<u32> {
        match self {
            Holder::Entity(owner) => pid_at(m, owner),
            Holder::Snap(i) => Some(m.features.snaps.get(i)?.pid),
            Holder::Result(p, i) => Some(m.features.procedures.get(p)?.results.get(i)?.pid),
        }
    }

    fn set(self, m: &mut RawModel, pid: u32) {
        let f = &mut m.features;
        let held = match self {
            Holder::Snap(i) => f.snaps.get_mut(i).map(|s| &mut s.pid),
            Holder::Result(p, i) => {
                let results = f.procedures.get_mut(p).map(|p| &mut p.results);
                results.and_then(|r| r.get_mut(i)).map(|r| &mut r.pid)
            }
            Holder::Entity(owner) => pid_mut(m, owner),
        };
        if let Some(held) = held {
            *held = pid;
        }
    }
}

/// Everything that has a persistent id, in the order of the lists.
fn holders(m: &RawModel) -> impl Iterator<Item = Holder> + '_ {
    fn run(kind: fn(usize, usize) -> Owner, r: usize, n: usize) -> impl Iterator<Item = Holder> {
        (0..n).map(move |i| Holder::Entity(kind(r, i)))
    }
    fn list(kind: fn(usize) -> Owner, n: usize) -> impl Iterator<Item = Holder> {
        (0..n).map(move |i| Holder::Entity(kind(i)))
    }
    let runs = m.geometry.iter().enumerate().flat_map(|(r, x)| {
        run(Owner::Vertex, r, x.mesh.vertices.len())
            .chain(run(Owner::Edge, r, x.mesh.edges.len()))
            .chain(run(Owner::Face, r, x.mesh.faces.len()))
            .chain(run(Owner::Curve, r, x.curves.len()))
            .chain(run(Owner::Instance, r, x.placed.len()))
            .chain(run(Owner::Image, r, x.images.len()))
            .chain(run(Owner::SectionPlane, r, x.sections.len()))
            .chain(run(Owner::GuidePoint, r, x.guide_points.len()))
            .chain(run(Owner::Polyline, r, x.polylines.len()))
    });
    let procedures = m.features.procedures.iter().enumerate();
    runs.chain(list(Owner::Guide, m.guides.len()))
        .chain(list(Owner::Text, m.texts.len()))
        .chain(list(Owner::Dimension, m.dimensions.len()))
        .chain(list(Owner::RadialDimension, m.radial_dimensions.len()))
        .chain((0..m.features.snaps.len()).map(Holder::Snap))
        .chain(
            procedures.flat_map(|(p, x)| (0..x.results.len()).map(move |i| Holder::Result(p, i))),
        )
}

/// Every id that names an entity from elsewhere in the model.
fn named_ids(m: &RawModel) -> HashSet<u32> {
    let mut out = HashSet::new();
    for s in &m.scenes {
        out.extend(s.hidden_entities.iter().chain(&s.active_section_planes));
    }
    for r in &m.geometry {
        out.extend(r.active_section);
        out.extend(r.relationships.iter().flatten());
    }
    out.extend(m.radial_dimensions.iter().filter_map(|d| d.edge));
    let ends = m.dimensions.iter().flat_map(|d| [&d.start, &d.end]);
    for a in m.texts.iter().map(|t| &t.anchor).chain(ends) {
        out.extend(a.entity.iter().chain(&a.second));
        out.extend(a.path.iter().chain(&a.second_path));
    }
    out
}

/// By definition, its place in the order the definitions are written.
pub(crate) fn written_places(m: &RawModel) -> Vec<usize> {
    let mut places = vec![usize::MAX; m.definitions.len()];
    if let Ok(written) = definition_order(m) {
        for (place, at) in written.into_iter().enumerate() {
            if let Some(to) = places.get_mut(at) {
                *to = place;
            }
        }
    }
    places
}

/// What [`Model::written_with_pid`] finds once for one unchanged model.
#[derive(Default)]
struct Written {
    /// Each definition's place in the written order.
    order: Option<Vec<usize>>,
    /// The ids of the snaps and the procedures' results.
    unlisted: Option<HashSet<u32>>,
}

/// Every id the model holds, of an entity or of any other object, and every
/// id that names an entity: what a gap id is apart from.
pub(crate) fn held_pids(m: &RawModel) -> HashSet<u32> {
    (m.entity_pids())
        .chain(m.object_ids.all())
        .chain(m.carried.endless_edges().map(|e| e.pid))
        .chain(m.carried.definition_layer_ids())
        .chain(named_ids(m))
        .collect()
}

/// The note of a write, to a file that stores ids, of a model that holds
/// `u32::MAX`, which the writers give another id. Its subject is the handle
/// of a model made from `model`; a [`Model`] written gives its own
/// ([`name_renumbered`]).
pub(crate) fn renumbered_note(model: &RawModel) -> Option<Note> {
    if model.max_pid() != u32::MAX {
        return None;
    }
    let note = Note::new(
        NoteKind::RenumberedPersistentId,
        format!(
            "no persistent id can follow {}, so what holds it is written with another",
            u32::MAX
        ),
    );
    Some(match Model::from_raw(model.clone()).last_id_subject() {
        Some(subject) => note.about(subject),
        None => note,
    })
}

/// Give the note of a renumbered id among `notes` the caller's `subject`.
pub(crate) fn name_renumbered(notes: &mut [Note], subject: Subject) {
    for note in notes {
        if note.kind() == NoteKind::RenumberedPersistentId {
            *note = note.clone().about(subject);
        }
    }
}

fn missing() -> Error {
    Error::no_such_entity("the entity is not in the model".into())
}

fn no_pid_left() -> Error {
    Error::limit("no persistent id is left".into())
}

fn count(m: &RawModel) -> Pids {
    let mut pids = Pids::default();
    let vertices = m.geometry.iter().flat_map(|r| &r.mesh.vertex_pids);
    let all = own_pids(m).map(|id| (false, id));
    for (vertex, id) in all.chain(vertices.map(|&id| (true, id))) {
        if id != 0 {
            pids.greatest = pids.greatest.max(id);
            let n = space_mut(&mut pids.held, vertex).entry(id).or_insert(0);
            *n = n.saturating_add(1);
        }
    }
    // A new entity takes no id of an object that is not one, nor of what the
    // model does not list.
    let endless = m.carried.endless_edges().map(|e| e.pid);
    let unlisted = endless.chain(m.carried.definition_layer_ids()).max();
    pids.greatest = (pids.greatest.max(m.object_ids.max())).max(unlisted.unwrap_or(0));
    pids
}

impl Model {
    fn pids(&mut self) -> &mut Pids {
        let raw = &self.raw;
        self.tables.pids.get_or_insert_with(|| count(raw))
    }

    /// Count the ids again when next needed. Every removal of an entity
    /// calls this (`retain_placements` does it itself).
    pub(crate) fn forget_pids(&mut self) {
        self.tables.pids = None;
    }

    /// What holds the id `u32::MAX`, where exactly one thing does and it
    /// has a handle.
    pub(crate) fn last_id_subject(&self) -> Option<Subject> {
        let m = &*self.raw;
        let ids = &m.object_ids;
        fn last(
            list: &[(usize, u32)],
            kind: fn(usize) -> Owner,
        ) -> impl Iterator<Item = Owner> + '_ {
            let held = list.iter().filter(|x| x.1 == u32::MAX);
            held.map(move |x| kind(x.0))
        }
        // A snap or a procedure's result has no handle, so it never names
        // the subject and does not stop a face from being it.
        let entities = holders(m)
            .filter(|h| h.pid(m) == Some(u32::MAX))
            .filter_map(|h| match h {
                Holder::Entity(owner) => Some(owner),
                Holder::Snap(_) | Holder::Result(..) => None,
            });
        let layers = (ids.layers.iter()).filter(|x| x.1.contains(&u32::MAX));
        let mut found = entities
            .chain(last(&ids.layer_folders, Owner::LayerFolder))
            .chain(last(&ids.materials, Owner::Material))
            .chain(layers.map(|x| Owner::Layer(x.0)))
            .chain(last(&ids.styles, Owner::Style))
            .chain(last(&ids.scenes, Owner::Scene))
            .chain(last(&ids.definitions, Owner::Definition))
            .chain(last(&ids.hatch_patterns, Owner::HatchPattern));
        let (first, second) = (found.next(), found.next());
        match (first, second) {
            (Some(owner), None) => Some(self.subject_of(owner)),
            _ => None,
        }
    }

    /// The id of a new entity, one more than the greatest in the model, or,
    /// when that leaves no id below `u32::MAX`, one that nothing holds; the
    /// caller gives it to exactly one entity.
    pub(crate) fn next_pid(&mut self) -> Result<u32, Error> {
        let raw = &self.raw;
        let pids = self.tables.pids.get_or_insert_with(|| count(raw));
        let above = pids.greatest.checked_add(1).filter(|&id| id < u32::MAX);
        let id = match above {
            Some(id) => {
                pids.greatest = id;
                id
            }
            None => {
                let held = &pids.held;
                let taken = |id| held.iter().any(|h| h.contains_key(&id));
                let gap = pids.gaps.take(|| held_pids(raw), taken);
                gap.ok_or_else(no_pid_left)?
            }
        };
        // Which of the two the entity is in does not matter: no other
        // entity gets the id.
        for held in &mut pids.held {
            held.insert(id, 1);
        }
        Ok(id)
    }

    /// The id of an entity, to be referred to by: one that is 0 or that
    /// another entity of its kind of space (vertex or not) has too is
    /// replaced first, and whatever named the old id and thereby this
    /// entity names the new one.
    pub(crate) fn ensure_own_pid(&mut self, id: EntityId) -> Result<u32, Error> {
        let old = self.pid_of(id)?;
        let vertex = matches!(id, EntityId::Vertex(_));
        if old != 0 && (space_mut(&mut self.pids().held, vertex).get(&old)).is_some_and(|&n| n == 1)
        {
            return Ok(old);
        }
        self.renew_pid(id)
    }

    /// Whether more than one of the entities that are not vertices, snaps
    /// and procedure results included, has an id.
    pub(crate) fn pid_shared(&mut self, pid: u32) -> bool {
        self.pids().held[0].get(&pid).is_some_and(|&n| n > 1)
    }

    /// Give an entity an id of its own, out of one it shares, and leave
    /// every scene hiding what it hid: a list that names the entity by the
    /// old id names the new one instead, and one that names another by it
    /// is not given the new one. A relationship by the old id stays only if
    /// something else in the entity's container has it.
    pub(crate) fn part_hidden_pid(&mut self, id: EntityId) -> Result<(), Error> {
        let old = self.pid_of(id)?;
        let found = self.named(old) == Some(id);
        let within = self.entities_of(id).ok_or_else(missing)?;
        self.carry(|m| {
            let lists = m.raw.scenes.iter().enumerate();
            let lists: Vec<usize> = lists
                .filter(|(_, s)| s.hidden_entities.contains(&old))
                .map(|(at, _)| at)
                .collect();
            let new = m.ensure_own_pid(id)?;
            let kept = [false, true].map(|vertex| m.holds_pid(within, old, vertex));
            if kept == [false; 2] {
                let run = m.tables.run(within);
                if let Some(run) = run.and_then(|r| m.raw.geometry.get_mut(r)) {
                    let pairs = &mut run.relationships;
                    pairs.retain(|pair| !pair.contains(&old));
                }
            }
            for at in lists {
                let Some(scene) = m.raw.scenes.get_mut(at) else {
                    continue;
                };
                let list = &mut scene.hidden_entities;
                list.retain(|&x| x != new);
                if found {
                    list.iter_mut()
                        .filter(|x| **x == old)
                        .for_each(|x| *x = new);
                }
            }
            Ok(())
        })
    }

    /// An id by which an anchor in the container of `id` finds `id`: its
    /// own, or a new one where an entity of the other space shadows it.
    pub(crate) fn anchor_pid(&mut self, id: EntityId, vertex: bool) -> Result<u32, Error> {
        let pid = self.ensure_own_pid(id)?;
        // The id is the entity's own among those of its space, so only one
        // of the other space, looked for first, can come before it.
        let is_vertex = matches!(id, EntityId::Vertex(_));
        let shadowed = is_vertex != vertex
            && (self.entities_of(id)).is_some_and(|w| self.holds_pid(w, pid, vertex));
        if shadowed {
            return self.renew_pid(id);
        }
        Ok(pid)
    }

    /// Whether a vertex, or else another entity, of a container has an id.
    pub(crate) fn holds_pid(&self, within: Entities, pid: u32, vertex: bool) -> bool {
        let Some(run) = self.run(within) else {
            return false;
        };
        if vertex {
            return run.mesh.vertex_pids.contains(&pid);
        }
        let mut own = (run.mesh.edges.iter().map(|x| x.pid))
            .chain(run.mesh.faces.iter().map(|x| x.pid))
            .chain(run.curves.iter().map(|x| x.pid))
            .chain(run.placed.iter().map(|x| x.pid))
            .chain(run.images.iter().map(|x| x.pid))
            .chain(run.sections.iter().map(|x| x.pid))
            .chain(run.guide_points.iter().map(|x| x.pid))
            .chain(run.polylines.iter().map(|x| x.pid));
        let here = |map: Option<usize>| self.entities_of_map(map) == Some(within);
        let m = &*self.raw;
        own.any(|x| x == pid)
            || (m.guides.iter()).any(|x| x.pid == pid && here(x.def_index))
            || (m.texts.iter()).any(|x| x.pid == pid && here(x.def_index))
            || (m.dimensions.iter()).any(|x| x.pid == pid && here(x.def_index))
            || (m.radial_dimensions.iter()).any(|x| x.pid == pid && here(x.def_index))
    }

    /// The ids that name these entities, none of them vertices, in a list.
    /// Of the entities that share an id, the one the writers resolve it to
    /// keeps it and every other one listed gets its own. Each id once.
    pub(crate) fn listed_pids(&mut self, listed: &[EntityId]) -> Result<Vec<u32>, Error> {
        let mut seen = HashSet::new();
        let entities: Vec<EntityId> = listed.iter().copied().filter(|e| seen.insert(*e)).collect();
        let mut renew = Vec::new();
        let mut written = Written::default();
        // Nothing changes until all are resolved, so each id is once.
        let mut keepers: HashMap<u32, Option<EntityId>> = HashMap::new();
        for &e in &entities {
            let pid = self.pid_of(e)?;
            let shared = self.pids().held[0].get(&pid).is_none_or(|&n| n != 1);
            let mut keeper = || {
                *keepers
                    .entry(pid)
                    .or_insert_with(|| self.written_with_pid(pid, &mut written))
            };
            if pid == 0 || (shared && keeper() != Some(e)) {
                renew.push(e);
            }
        }
        // Every id is given before any is read.
        for e in renew {
            self.ensure_own_pid(e)?;
        }
        let mut seen = HashSet::new();
        let mut out = Vec::with_capacity(entities.len());
        for &e in &entities {
            let pid = self.pid_of(e)?;
            if seen.insert(pid) {
                out.push(pid);
            }
        }
        Ok(out)
    }

    /// The entity, not a vertex, that the writers resolve an id to: the
    /// last of the model's own in the order they are written, else the
    /// first of the definitions'. `None` where a snap or a procedure's
    /// result, which no list names, has the id too. `written` keeps what
    /// does not change from one call to the next.
    fn written_with_pid(&self, pid: u32, written: &mut Written) -> Option<EntityId> {
        let m = &*self.raw;
        let unlisted = written.unlisted.get_or_insert_with(|| {
            let results = m.features.procedures.iter().flat_map(|p| &p.results);
            (m.features.snaps.iter().map(|s| s.pid))
                .chain(results.map(|r| r.pid))
                .collect()
        });
        if unlisted.contains(&pid) {
            return None;
        }
        let order = written.order.get_or_insert_with(|| written_places(m));
        type Rank = (crate::index::Kind, usize);
        let mut own: Option<(Rank, Entities, crate::index::Place)> = None;
        let mut other: Option<((Option<usize>, Rank), Entities, crate::index::Place)> = None;
        for place in self.raw.with_pid(pid) {
            let (def_index, within) = if place.kind.is_annotation() {
                (place.list, self.entities_of_map(place.list))
            } else {
                let def_index = m.geometry.get(place.list?)?.def_index;
                (def_index, self.entities_of_map(def_index))
            };
            let Some(within) = within else {
                continue;
            };
            let rank = (place.kind, place.position);
            if def_index.is_none() {
                if own.is_none_or(|(held, ..)| held < rank) {
                    own = Some((rank, within, *place));
                }
            } else {
                let Entities::Definition(d) = within else {
                    continue;
                };
                let at = self.tables.definitions.position(d.0)?;
                let rank = (order.get(at).copied(), rank);
                if other.is_none_or(|(held, ..)| rank < held) {
                    other = Some((rank, within, *place));
                }
            }
        }
        let (within, place) = own
            .map(|x| (x.1, x.2))
            .or_else(|| other.map(|x| (x.1, x.2)))?;
        self.entity_at(within, place.kind, place.position)
    }

    /// Give every entity a persistent id of its own, and return how many
    /// ids changed. Of the entities that share an id, the one a written
    /// file resolves it to keeps it. Whatever was hidden, attached or
    /// related by an id stays so. A vertex shares an id only with another
    /// vertex.
    pub fn make_persistent_ids_unique(&mut self) -> usize {
        // The fingerprints of carried values are taken anew once, at the end.
        self.carry(|m| m.carry_loops(Model::renew_pids))
    }

    fn renew_pids(&mut self) -> usize {
        let m = &*self.raw;
        let mut renew = Vec::new();
        let mut held: [HashMap<u32, Vec<(usize, Holder)>>; 2] = Default::default();
        for (n, holder) in holders(m).enumerate() {
            let vertex = matches!(holder, Holder::Entity(Owner::Vertex(..)));
            match holder.pid(m) {
                Some(0) => renew.push((n, holder, 0)),
                Some(pid) => space_mut(&mut held, vertex)
                    .entry(pid)
                    .or_default()
                    .push((n, holder)),
                None => {}
            }
        }
        let mut written = Written::default();
        for (space, held) in held.iter().enumerate() {
            for (&pid, shared) in held.iter().filter(|x| x.1.len() > 1) {
                let keeper = if space == 1 {
                    self.written_vertex(shared, &mut written.order)
                } else if let Some(e) = self.written_with_pid(pid, &mut written) {
                    self.raw_owner(OwnerId::from(e)).map(Holder::Entity)
                } else {
                    let mut listed = shared.iter().map(|x| x.1);
                    listed.find(|h| !matches!(h, Holder::Entity(_)))
                };
                let Some(keeper) = keeper.or_else(|| shared.first().map(|x| x.1)) else {
                    continue;
                };
                let others = shared.iter().filter(|x| x.1 != keeper);
                renew.extend(others.map(|&(n, h)| (n, h, pid)));
            }
        }
        // The new ids follow the order of the lists.
        renew.sort_unstable_by_key(|x| x.0);
        let named = named_ids(m);
        let mut changed = 0usize;
        for (_, holder, old) in renew {
            let entity = match holder {
                Holder::Entity(owner) if named.contains(&old) => self.entity_of(owner),
                _ => None,
            };
            let done = match entity {
                Some(e) => self.renew_pid(e),
                None => self.next_pid().inspect(|&new| {
                    if let Holder::Entity(Owner::Instance(r, i)) = holder {
                        if let Some(row) = self.tables.row(r, i) {
                            if let Some(instance) = self.raw.instances.get_mut(row) {
                                instance.pid = new;
                            }
                        }
                    }
                    match holder {
                        Holder::Entity(owner) => {
                            self.carry_id(owner, |m| holder.set(&mut m.raw, new));
                        }
                        _ => holder.set(&mut self.raw, new),
                    }
                }),
            };
            if done.is_err() {
                break;
            }
            if old != 0 {
                // A carried record of the file might name the old id (D8).
                self.raw.carried.unrecognized.renew();
            }
            changed = changed.saturating_add(1);
        }
        if changed != 0 {
            self.changed = true;
            self.forget_pids();
        }
        changed
    }

    /// Of the vertices that share an id, the one the archive writer resolves
    /// it to: the last of the model's own, else the first of the
    /// definitions' in the order they are written.
    fn written_vertex(
        &self,
        shared: &[(usize, Holder)],
        order: &mut Option<Vec<usize>>,
    ) -> Option<Holder> {
        let m = &*self.raw;
        let run = |h: &Holder| match h {
            Holder::Entity(Owner::Vertex(r, _)) => self.tables.owner(*r),
            _ => None,
        };
        let shared = shared.iter().map(|x| x.1);
        let own = shared
            .clone()
            .rev()
            .find(|h| run(h) == Some(Entities::Root));
        let order = order.get_or_insert_with(|| written_places(m));
        let place = |h: &Holder| match run(h) {
            Some(Entities::Definition(d)) => {
                let at = self.tables.definitions.position(d.0);
                at.and_then(|at| order.get(at).copied())
            }
            _ => None,
        };
        let others = shared.filter(|h| place(h).is_some());
        own.or_else(|| others.min_by_key(place))
    }

    /// The entity an owner is, if a container of the model holds it.
    fn entity_of(&self, owner: Owner) -> Option<EntityId> {
        use crate::index::Kind;
        let m = &*self.raw;
        let run = |kind, r: usize, i| (kind, self.tables.owner(r), i);
        let list = |kind, map, i| (kind, self.entities_of_map(map), i);
        let (kind, within, at) = match owner {
            Owner::Vertex(r, i) => run(Kind::Vertex, r, i),
            Owner::Edge(r, i) => run(Kind::Edge, r, i),
            Owner::Face(r, i) => run(Kind::Face, r, i),
            Owner::Curve(r, i) => run(Kind::Curve, r, i),
            Owner::Instance(r, i) => run(Kind::Instance, r, i),
            Owner::Image(r, i) => run(Kind::Image, r, i),
            Owner::SectionPlane(r, i) => run(Kind::SectionPlane, r, i),
            Owner::GuidePoint(r, i) => run(Kind::GuidePoint, r, i),
            Owner::Polyline(r, i) => run(Kind::Polyline, r, i),
            Owner::Guide(i) => list(Kind::Guide, m.guides.get(i)?.def_index, i),
            Owner::Text(i) => list(Kind::Text, m.texts.get(i)?.def_index, i),
            Owner::Dimension(i) => list(Kind::Dimension, m.dimensions.get(i)?.def_index, i),
            Owner::RadialDimension(i) => {
                let map = m.radial_dimensions.get(i)?.def_index;
                list(Kind::RadialDimension, map, i)
            }
            _ => return None,
        };
        self.entity_at(within?, kind, at)
    }

    fn pid_of(&mut self, id: EntityId) -> Result<u32, Error> {
        let owner = self.raw_owner(OwnerId::from(id)).ok_or_else(missing)?;
        pid_at(&self.raw, owner).ok_or_else(missing)
    }

    fn renew_pid(&mut self, id: EntityId) -> Result<u32, Error> {
        let within = self.entities_of(id).ok_or_else(missing)?;
        let owner = self.raw_owner(OwnerId::from(id)).ok_or_else(missing)?;
        let old = self.pid_of(id)?;
        let vertex = matches!(id, EntityId::Vertex(_));
        // What names the entity is found while it still has the old id.
        let named = (old != 0).then(|| self.references(id, within, owner, old));
        let new = self.next_pid()?;
        if let Some(n) = space_mut(&mut self.pids().held, vertex).get_mut(&old) {
            *n = n.saturating_sub(1);
        }
        // An instance's row mirrors its id.
        let row = match id {
            EntityId::Instance(i) => self.placement_row(i),
            _ => None,
        };
        let run = match owner {
            Owner::Vertex(r, _)
            | Owner::Edge(r, _)
            | Owner::Face(r, _)
            | Owner::Curve(r, _)
            | Owner::Instance(r, _)
            | Owner::Image(r, _)
            | Owner::SectionPlane(r, _)
            | Owner::GuidePoint(r, _)
            | Owner::Polyline(r, _) => Some(r),
            _ => None,
        };
        if let Some(row) = row {
            if let Some(instance) = self.raw.adding(run).instances.get_mut(row) {
                instance.pid = new;
            }
        }
        self.carry_id(owner, |m| {
            *pid_mut(m.raw.adding(run), owner).ok_or_else(missing)? = new;
            if let Some(named) = named {
                named.rename(&mut m.raw, old, new);
            }
            Ok(())
        })?;
        if old != 0 {
            // A carried record of the file might name the old id (D8).
            self.raw.carried.unrecognized.renew();
        }
        self.changed = true;
        Ok(new)
    }

    /// The single references to an entity: those that resolve to it, the
    /// first with its id, not to another that shares the id.
    fn references(&self, id: EntityId, within: Entities, owner: Owner, pid: u32) -> Named {
        let mut named = Named {
            vertex: matches!(id, EntityId::Vertex(_)),
            section_plane: matches!(id, EntityId::SectionPlane(_)),
            active_section: false,
            run: self.tables.run(within),
            anchors: Vec::new(),
            radials: Vec::new(),
        };
        let run = self.run(within);
        if let (EntityId::SectionPlane(_), Owner::SectionPlane(_, at), Some(run)) = (id, owner, run)
        {
            named.active_section = run.sections.iter().position(|s| s.pid == pid) == Some(at);
        }
        if let (EntityId::Edge(_), Owner::Edge(_, at), Some(run)) = (id, owner, run) {
            let first = run.mesh.edges.iter().position(|e| e.pid == pid) == Some(at);
            for (i, d) in self.raw.radial_dimensions.iter().enumerate() {
                if first && d.edge == Some(pid) && self.entities_of_map(d.def_index) == Some(within)
                {
                    named.radials.push(i);
                }
            }
        }
        let texts = self.raw.texts.iter().enumerate();
        let texts = texts.map(|(i, t)| (At::Text(i), t.def_index, &t.anchor));
        let dimensions = self.raw.dimensions.iter().enumerate();
        let dimensions = dimensions.flat_map(|(i, d)| {
            [
                (At::Start(i), d.def_index, &d.start),
                (At::End(i), d.def_index, &d.end),
            ]
        });
        for (at, def_index, anchor) in texts.chain(dimensions) {
            let Some(from) = self.entities_of_map(def_index) else {
                continue;
            };
            let ends = [
                (false, anchor.entity, &anchor.path),
                (true, anchor.second, &anchor.second_path),
            ];
            for (second, entity, path) in ends {
                // A path the archive container stores from the model's
                // root resolves from there.
                let from = if self.path_resolves(from, path) {
                    from
                } else {
                    Entities::Root
                };
                let mut container = from;
                let mut steps = Vec::new();
                let mut resolved = true;
                for (n, &step) in path.iter().enumerate() {
                    let placed = self.run(container).and_then(|r| {
                        // Id 0 names nothing.
                        let mut placed = r.placed.iter().enumerate();
                        placed.find(|(_, p)| step != 0 && p.pid == step)
                    });
                    let child = placed.and_then(|(at, p)| {
                        let run = self.tables.run(container)?;
                        if EntityId::Instance(self.tables.instance_at(run, at)) == id {
                            steps.push(n);
                        }
                        self.definition_of_ref(p.defref)
                    });
                    let Some(child) = child else {
                        resolved = false;
                        break;
                    };
                    container = Entities::Definition(child);
                }
                let last = resolved
                    && entity == Some(pid)
                    && self.entity_with_pid(container, pid, anchor.kind == 2) == Some(id);
                if last || !steps.is_empty() {
                    named.anchors.push(AnchorEnd {
                        at,
                        second,
                        entity: last,
                        steps,
                    });
                }
            }
        }
        named
    }
}

#[derive(Clone, Copy)]
enum At {
    Text(usize),
    Start(usize),
    End(usize),
}

struct AnchorEnd {
    at: At,
    second: bool,
    entity: bool,
    /// The steps of the path that are the entity.
    steps: Vec<usize>,
}

/// What names an entity by its id, apart from the lists that hold ids of
/// several: those gain the new id beside the old.
struct Named {
    /// A vertex: the scenes' lists name none.
    vertex: bool,
    section_plane: bool,
    active_section: bool,
    run: Option<usize>,
    anchors: Vec<AnchorEnd>,
    radials: Vec<usize>,
}

impl Named {
    fn rename(self, m: &mut RawModel, old: u32, new: u32) {
        let also = |list: &mut Vec<u32>| {
            if list.contains(&old) {
                list.push(new);
            }
        };
        for scene in m.scenes.iter_mut().filter(|_| !self.vertex) {
            also(&mut scene.hidden_entities);
            if self.section_plane {
                also(&mut scene.active_section_planes);
            }
        }
        if let Some(run) = self.run.and_then(|r| m.geometry.get_mut(r)) {
            if self.active_section && run.active_section == Some(old) {
                run.active_section = Some(new);
            }
            let renamed: Vec<[u32; 2]> = (run.relationships.iter())
                .filter(|pair| pair.contains(&old))
                .map(|pair| pair.map(|x| if x == old { new } else { x }))
                .collect();
            run.relationships.extend(renamed);
        }
        for i in self.radials {
            if let Some(radial) = m.radial_dimensions.get_mut(i) {
                radial.edge = Some(new);
            }
        }
        for end in self.anchors {
            let anchor: Option<&mut Anchor> = match end.at {
                At::Text(i) => m.texts.get_mut(i).map(|x| &mut x.anchor),
                At::Start(i) => m.dimensions.get_mut(i).map(|x| &mut x.start),
                At::End(i) => m.dimensions.get_mut(i).map(|x| &mut x.end),
            };
            let Some(anchor) = anchor else {
                continue;
            };
            let (entity, path) = if end.second {
                (&mut anchor.second, &mut anchor.second_path)
            } else {
                (&mut anchor.entity, &mut anchor.path)
            };
            if end.entity {
                *entity = Some(new);
            }
            for n in end.steps {
                if let Some(step) = path.get_mut(n) {
                    *step = new;
                }
            }
        }
    }
}

/// The id of the entity at a position of the raw lists, 0 for a vertex of a
/// mesh without vertex ids.
pub(crate) fn pid_at(m: &RawModel, owner: Owner) -> Option<u32> {
    let geometry = &m.geometry;
    match owner {
        Owner::Vertex(r, i) => {
            let mesh = &geometry.get(r)?.mesh;
            if mesh.vertex_pids.is_empty() {
                (i < mesh.vertices.len()).then_some(0)
            } else {
                mesh.vertex_pids.get(i).copied()
            }
        }
        Owner::Edge(r, i) => Some(geometry.get(r)?.mesh.edges.get(i)?.pid),
        Owner::Face(r, i) => Some(geometry.get(r)?.mesh.faces.get(i)?.pid),
        Owner::Curve(r, i) => Some(geometry.get(r)?.curves.get(i)?.pid),
        Owner::Instance(r, i) => Some(geometry.get(r)?.placed.get(i)?.pid),
        Owner::Image(r, i) => Some(geometry.get(r)?.images.get(i)?.pid),
        Owner::SectionPlane(r, i) => Some(geometry.get(r)?.sections.get(i)?.pid),
        Owner::GuidePoint(r, i) => Some(geometry.get(r)?.guide_points.get(i)?.pid),
        Owner::Polyline(r, i) => Some(geometry.get(r)?.polylines.get(i)?.pid),
        Owner::Guide(i) => Some(m.guides.get(i)?.pid),
        Owner::Text(i) => Some(m.texts.get(i)?.pid),
        Owner::Dimension(i) => Some(m.dimensions.get(i)?.pid),
        Owner::RadialDimension(i) => Some(m.radial_dimensions.get(i)?.pid),
        _ => None,
    }
}

/// The id of the entity at a position of the raw lists. A mesh without
/// vertex ids gets them, all 0.
fn pid_mut(m: &mut RawModel, owner: Owner) -> Option<&mut u32> {
    let geometry = &mut m.geometry;
    match owner {
        Owner::Vertex(r, i) => {
            let mesh = &mut geometry.get_mut(r)?.mesh;
            if mesh.vertex_pids.is_empty() {
                mesh.vertex_pids = vec![0; mesh.vertices.len()];
            }
            mesh.vertex_pids.get_mut(i)
        }
        Owner::Edge(r, i) => Some(&mut geometry.get_mut(r)?.mesh.edges.get_mut(i)?.pid),
        Owner::Face(r, i) => Some(&mut geometry.get_mut(r)?.mesh.faces.get_mut(i)?.pid),
        Owner::Curve(r, i) => Some(&mut geometry.get_mut(r)?.curves.get_mut(i)?.pid),
        Owner::Instance(r, i) => Some(&mut geometry.get_mut(r)?.placed.get_mut(i)?.pid),
        Owner::Image(r, i) => Some(&mut geometry.get_mut(r)?.images.get_mut(i)?.pid),
        Owner::SectionPlane(r, i) => Some(&mut geometry.get_mut(r)?.sections.get_mut(i)?.pid),
        Owner::GuidePoint(r, i) => Some(&mut geometry.get_mut(r)?.guide_points.get_mut(i)?.pid),
        Owner::Polyline(r, i) => Some(&mut geometry.get_mut(r)?.polylines.get_mut(i)?.pid),
        Owner::Guide(i) => Some(&mut m.guides.get_mut(i)?.pid),
        Owner::Text(i) => Some(&mut m.texts.get_mut(i)?.pid),
        Owner::Dimension(i) => Some(&mut m.dimensions.get_mut(i)?.pid),
        Owner::RadialDimension(i) => Some(&mut m.radial_dimensions.get_mut(i)?.pid),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::census::{leaves, recording, LeafValue};
    use crate::{Release, WriteEnv, WriteOptions};

    fn corpus(name: &str) -> Vec<u8> {
        let path = format!("{}/../../corpus/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(path).unwrap()
    }

    fn write(m: &RawModel, release: Release) -> Vec<u8> {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(1_700_000_000, 7));
        m.to_bytes(&options).unwrap().bytes
    }

    /// The id the object named `name` is written with, by the path of the
    /// name's leaf.
    fn id_of(bytes: &[u8], suffix: &str, name: &str) -> u32 {
        let found = leaves(bytes).unwrap().into_iter().find(|l| {
            l.path.ends_with(suffix) && matches!(&l.value, LeafValue::Str(s) if s == name)
        });
        found.and_then(|l| l.owner).expect(name)
    }

    #[test]
    fn one_owner_keeps_a_duplicated_id_in_both_containers() {
        let mut m = RawModel::parse(&corpus("2018/match-photo.skp")).unwrap();
        let material = m.object_ids.material(0);
        let scene = m.object_ids.scene(0);
        assert!(material != 0 && scene != 0);
        m.object_ids.fonts = vec![(0, material)];
        m.object_ids.photos = vec![(0, scene)];
        let font = m.fonts[0].family.clone();
        let (crate::Material::Solid { name, .. } | crate::Material::Textured { name, .. }) =
            &m.materials[0];
        let material_name = name.clone();
        let scene_name = m.scenes[0].name.clone();
        let photo = m.scenes[0].match_photo.as_ref().unwrap().path.clone();
        for (release, paths) in [
            (
                Release::R2020,
                [
                    "Material17.name",
                    "Font17.name",
                    "Scene17.name",
                    "BackgroundImage17.path",
                ],
            ),
            (
                Release::R2027,
                [
                    "/30d5/32c8/32cc",
                    "/5014/5015",
                    "/7148/6f54/6f55",
                    "/2904/2905/2af8/2af9",
                ],
            ),
        ] {
            let out = write(&m, release);
            assert_eq!(
                id_of(&out, paths[0], &material_name),
                material,
                "{release:?}"
            );
            assert_ne!(id_of(&out, paths[1], &font), material, "{release:?}: font");
            assert_eq!(id_of(&out, paths[2], &scene_name), scene, "{release:?}");
            assert_ne!(id_of(&out, paths[3], &photo), scene, "{release:?}: photo");
        }
    }

    /// A stream line style or layer folder given a fresh id, its own being
    /// taken, is in the id map of the write.
    #[test]
    fn a_stream_write_reports_the_ids_it_gives_anew() {
        let source = RawModel::parse(&corpus("2020/layer-folder.skp")).unwrap();
        let taken = source.entity_pids().find(|&id| id != 0).unwrap();
        for (path, name, folder) in [
            ("LayerGroup17.name", "Folder A", true),
            ("LineStyle17.name", "Solid Basic", false),
        ] {
            let mut m = source.clone();
            let list = if folder {
                &mut m.object_ids.layer_folders
            } else {
                &mut m.object_ids.line_styles
            };
            list[0].1 = taken;
            let (out, ids, _) = recording(|| write(&m, Release::R2020));
            let given = id_of(&out, path, name);
            assert_ne!(given, taken, "{name}");
            assert_eq!(ids.map.get(&taken), Some(&given), "{name}");
        }
    }

    /// An object that is not an entity and holds `u32::MAX` is written
    /// with another id, as an entity is, and the note is about it.
    #[test]
    fn an_object_holding_the_last_id_is_written_with_another() {
        let mut m = Model::from_raw(RawModel::parse(&corpus("2017/box.skp")).unwrap());
        m.add_material("Last", crate::Color::new(1, 2, 3, 255))
            .unwrap();
        let material = m.materials().next().unwrap();
        m.raw.object_ids.materials = vec![(0, u32::MAX)];
        for release in [Release::R2017, Release::R2020, Release::R2027] {
            let options = WriteOptions::new()
                .release(release)
                .env(WriteEnv::new(1_700_000_000, 7));
            let written = m.to_bytes(&options).unwrap();
            let note = (written.notes.iter())
                .find(|n| n.kind() == NoteKind::RenumberedPersistentId)
                .unwrap_or_else(|| panic!("{release:?}: {:?}", written.notes));
            assert_eq!(
                note.subject(),
                Some(Subject::Owner(OwnerId::Material(material))),
                "{release:?}"
            );
            let back = RawModel::parse(&written.bytes).unwrap();
            let id = back.object_ids.material(0);
            assert!(id != 0 && id != u32::MAX, "{release:?}: {id}");
        }
        assert_eq!(m.raw.object_ids.material(0), u32::MAX);
    }

    /// Every list of ids is in [`ObjectIds::all`], which the greatest id
    /// and with it a new entity's counts. The literal names every list.
    #[test]
    fn a_new_entity_takes_an_id_above_every_list() {
        let mut m = Model::new();
        let watermark = Watermark::default();
        let held = ObjectIds {
            materials: vec![(0, 101)],
            layers: vec![(0, [102, 103])],
            styles: vec![(0, 104)],
            scenes: vec![(0, 105)],
            definitions: vec![(0, 106)],
            fonts: vec![(0, 107)],
            layer_folders: vec![(0, 108)],
            line_styles: vec![(0, 109)],
            photos: vec![(0, 110)],
            watermarks: vec![(watermark_print(None, &watermark), 111)],
            environments: vec![(0, 112)],
            hatch_patterns: vec![(0, 113)],
        };
        let mut all: Vec<u32> = held.all().collect();
        all.sort_unstable();
        assert_eq!(all, (101..=113).collect::<Vec<_>>());
        m.raw.object_ids = held;
        let added = m.add_guide_point(Entities::Root, [1.0, 1.0, 1.0]).unwrap();
        assert_eq!(m.guide_point(added).unwrap().persistent_id(), 114);
    }

    /// A model with two owners of every kind that can be removed, and an id
    /// or an image's own value on each.
    fn two_of_each() -> Model {
        use crate::settings::RenderingOptions;
        let mut raw = RawModel::parse(&corpus("2026/image.skp")).unwrap();
        let run = (raw.geometry.iter().position(|r| !r.images.is_empty())).unwrap();
        let image = raw.geometry[run].images[0].clone();
        raw.geometry[run].images = vec![image.clone(), image];
        raw.geometry[run].images[1].pid += 0x1000;
        let own = |name: &str| crate::ImageOwn {
            name: name.into(),
            ..Default::default()
        };
        raw.image_own = [((run, 0), own("first")), ((run, 1), own("second"))].into();

        let mut m = Model::from_raw(raw);
        for name in ["A", "B"] {
            m.add_material(name, crate::Color::new(1, 2, 3, 255))
                .unwrap();
            m.add_layer(name).unwrap();
            m.add_style(name, RenderingOptions::default()).unwrap();
            m.add_scene(name).unwrap();
            m.add_definition(name, crate::DefinitionKind::Component)
                .unwrap();
            let font = crate::FontData {
                family: name.into(),
                ..Default::default()
            };
            m.add_font(font).unwrap();
            m.add_layer_folder(name, None).unwrap();
        }
        let env = RawModel::parse(&corpus("2027/k-env-two.skp")).unwrap();
        for e in &env.features.environments {
            m.add_environment(e.clone()).unwrap();
        }
        let hatch = RawModel::parse(&corpus("2027/i-hatch-two.skp")).unwrap();
        for h in &hatch.features.hatch_patterns {
            m.add_hatch_pattern(h.clone()).unwrap();
        }
        m
    }

    /// What an image holds is keyed by its run and its place in it: the
    /// removal of a definition whose run comes before moves the run.
    #[test]
    fn an_image_s_values_follow_its_run_past_a_removed_definition() {
        let mut m = two_of_each();
        let from = (m.raw.geometry.iter().position(|r| !r.images.is_empty())).unwrap();
        let [a, b] = ["A", "B"].map(|name| {
            let definition = m.raw.definitions.iter().find(|d| d.name == name);
            let map_index = definition.and_then(|d| d.map_index);
            (m.raw.geometry.iter())
                .position(|r| map_index.is_some() && r.def_index == map_index)
                .unwrap()
        });
        assert!(a < b, "{a} {b}");
        m.raw.geometry[b].images = std::mem::take(&mut m.raw.geometry[from].images);
        m.raw.image_own = std::mem::take(&mut m.raw.image_own)
            .into_iter()
            .map(|((_, place), own)| ((b, place), own))
            .collect();
        let mut m = Model::from_raw(m.into_raw());

        let id = (m.definitions())
            .find(|&d| m.definition(d).unwrap().name() == "A")
            .unwrap();
        m.remove_definition(id).unwrap();

        let held: Vec<_> = (m.raw.image_own.iter())
            .map(|(&key, own)| (key, own.name.as_str()))
            .collect();
        assert_eq!(held, [((b - 1, 0), "first"), ((b - 1, 1), "second")]);
    }

    /// Every table keyed by position follows the removal of an owner before
    /// the one it holds a value for. Both patterns name every field, so a
    /// table added to the model or to its ids has to be named here.
    #[test]
    fn every_hidden_table_follows_a_removal() {
        let mut m = two_of_each();
        // The place of the first removable owner of each list, and of the
        // one after it: Layer0 is not removable.
        let layers = m.raw.layers.len();
        let count = [
            m.raw.materials.len(),
            m.raw.styles.len(),
            m.raw.scenes.len(),
            m.raw.definitions.len(),
            m.raw.fonts.len(),
        ];
        assert!(
            layers >= 3 && count.iter().all(|&n| n >= 2),
            "{layers} {count:?}"
        );
        let two = |first: u32| vec![(0, first), (1, first + 1)];
        let line_styles = two(900);
        let watermarks = vec![(watermark_print(None, &Watermark::default()), 950)];
        m.raw.object_ids = ObjectIds {
            materials: two(100),
            layers: vec![(1, [200, 201]), (2, [202, 203])],
            styles: two(300),
            scenes: two(400),
            definitions: vec![(1, 500), (2, 501)],
            fonts: two(600),
            layer_folders: two(700),
            line_styles: line_styles.clone(),
            photos: two(800),
            watermarks: watermarks.clone(),
            environments: two(1000),
            hatch_patterns: two(1100),
        };

        let id = m.materials().next().unwrap();
        m.remove_material(id).unwrap();
        let id = m.layers().nth(1).unwrap();
        m.remove_layer(id).unwrap();
        let id = m.styles().next().unwrap();
        m.remove_style(id).unwrap();
        let id = m.scenes().next().unwrap();
        m.remove_scene(id).unwrap();
        let id = m.fonts().next().unwrap();
        m.remove_font(id).unwrap();
        let id = m.layer_folders().next().unwrap();
        m.remove_layer_folder(id).unwrap();
        let id = m.environments().next().unwrap();
        m.remove_environment(id).unwrap();
        let id = m.hatch_patterns().next().unwrap();
        m.remove_hatch_pattern(id).unwrap();
        let image = m.images(Entities::Root).next().unwrap();
        m.remove_image(image).unwrap();
        // The second definition: the first is that of the images.
        let id = m.definitions().nth(1).unwrap();
        m.remove_definition(id).unwrap();

        let RawModel {
            object_ids,
            image_own,
            carried: _,
            version: _,
            container: _,
            model_guid: _,
            definitions: _,
            instances: _,
            geometry: _,
            materials: _,
            layers: _,
            active_layer: _,
            current_material: _,
            scenes: _,
            selected_scene: _,
            guides: _,
            attributes: _,
            dictionaries: _,
            edge_textures: _,
            classifications: _,
            images: _,
            thumbnail: _,
            preview: _,
            camera: _,
            rendering: _,
            shadows: _,
            units: _,
            styles: _,
            active_style: _,
            watermarks: _,
            fonts: _,
            texts: _,
            dimensions: _,
            radial_dimensions: _,
            axes: _,
            text_defaults: _,
            dimension_defaults: _,
            anti_aliased_textures: _,
            style_modified: _,
            app_session_count: _,
            revision: _,
            save_history: _,
            features: _,
            animation: _,
            geo_located: _,
            definition_links: _,
            layer_links: _,
            material_links: _,
            diagnostics: _,
            cut_short: _,
        } = m.into_raw();
        let second = |first: u32| vec![(0, first + 1)];
        let expected = ObjectIds {
            materials: second(100),
            layers: vec![(1, [202, 203])],
            styles: second(300),
            scenes: second(400),
            definitions: vec![(1, 501)],
            fonts: second(600),
            layer_folders: second(700),
            // No call removes a line style.
            line_styles,
            photos: second(800),
            // Keyed by name and image, not by a place.
            watermarks,
            environments: second(1000),
            hatch_patterns: second(1100),
        };
        assert_eq!(object_ids, expected);
        let names: Vec<_> = image_own
            .iter()
            .map(|(k, o)| (k.1, o.name.as_str()))
            .collect();
        assert_eq!(names, [(0, "second")]);
    }

    /// The id of each of many watermark images, of names of their own, is
    /// kept and claimed.
    #[test]
    fn the_ids_of_many_watermarks_are_kept_and_claimed_in_linear_time() {
        let make = |n: usize| {
            let watermarks = (0..n)
                .map(|k| Watermark {
                    name: format!("w{k}"),
                    ..Default::default()
                })
                .collect();
            let mut m = RawModel {
                watermarks,
                ..Default::default()
            };
            let held = m.watermarks.iter().zip(1..);
            m.object_ids.watermarks = held.map(|(w, id)| (watermark_print(None, w), id)).collect();
            m
        };
        crate::growth::assert_near_linear(8_000, make, |m| {
            let claims = Claims::of(m, std::iter::empty());
            for (w, id) in m.watermarks.iter().zip(1..) {
                assert_eq!(claims.watermark(w).kept, id);
                assert_eq!(claims.watermark_record(w, id).kept, id);
                assert_eq!(claims.watermark_record(w, id + 1).kept, 0);
            }
        });
    }
}
