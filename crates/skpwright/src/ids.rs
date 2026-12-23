//! Persistent ids: the ids of new entities, and the id an entity gets of
//! its own before anything is made to refer to it.

use std::collections::{HashMap, HashSet};

use crate::settings::Anchor;
use crate::stream_build::definition_order;
use crate::{Entities, EntityId, Error, Model, Owner, OwnerId, RawModel};

/// The persistent ids of a model's entities.
#[derive(Debug, Clone, Default)]
pub(crate) struct Pids {
    greatest: u32,
    /// By id other than 0, the number of entities that have it: of the
    /// entities that are not vertices, then of the vertices. The two are
    /// apart: a vertex and another entity with one id do not share it.
    held: [HashMap<u32, u32>; 2],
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
            places[at] = place;
        }
    }
    places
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
    let all = own_pids(m).map(|id| (0, id));
    for (space, id) in all.chain(vertices.map(|&id| (1, id))) {
        if id != 0 {
            pids.greatest = pids.greatest.max(id);
            *pids.held[space].entry(id).or_insert(0) += 1;
        }
    }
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

    /// The id of a new entity, one more than the greatest in the model; the
    /// caller gives it to exactly one entity.
    pub(crate) fn next_pid(&mut self) -> Result<u32, Error> {
        let pids = self.pids();
        let id = pids.greatest.checked_add(1).ok_or_else(no_pid_left)?;
        pids.greatest = id;
        // Which of the two the entity is in does not matter: no other
        // entity gets the id.
        for held in &mut pids.held {
            held.insert(id, 1);
        }
        Ok(id)
    }

    /// `Limit` unless `n` new entities can get ids, for a call that changes
    /// the model before it asks for the last of them.
    pub(crate) fn check_pids(&mut self, n: u32) -> Result<(), Error> {
        let left = u32::MAX - self.pids().greatest;
        if left < n {
            return Err(no_pid_left());
        }
        Ok(())
    }

    /// The id of an entity, to be referred to by: one that is 0 or that
    /// another entity of its kind of space (vertex or not) has too is
    /// replaced first, and whatever named the old id and thereby this
    /// entity names the new one.
    pub(crate) fn ensure_own_pid(&mut self, id: EntityId) -> Result<u32, Error> {
        let old = self.pid_of(id)?;
        let space = usize::from(matches!(id, EntityId::Vertex(_)));
        if old != 0 && self.pids().held[space].get(&old).is_some_and(|&n| n == 1) {
            return Ok(old);
        }
        self.renew_pid(id)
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
        let mut order = None;
        for &e in &entities {
            let pid = self.pid_of(e)?;
            let shared = self.pids().held[0].get(&pid).is_none_or(|&n| n != 1);
            if pid == 0 || (shared && self.written_with_pid(pid, &mut order) != Some(e)) {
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
    /// result, which no list names, has the id too. `order` keeps each
    /// definition's place in the written order from one call to the next.
    fn written_with_pid(&self, pid: u32, order: &mut Option<Vec<usize>>) -> Option<EntityId> {
        let m = &*self.raw;
        let mut results = m.features.procedures.iter().flat_map(|p| &p.results);
        if m.features.snaps.iter().any(|s| s.pid == pid) || results.any(|r| r.pid == pid) {
            return None;
        }
        let order = order.get_or_insert_with(|| written_places(m));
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
    /// vertex. Nothing more changes once the greatest id is in use.
    pub fn make_persistent_ids_unique(&mut self) -> usize {
        // The fingerprints of carried values are taken anew once, at the end.
        self.carry(Model::renew_pids)
    }

    fn renew_pids(&mut self) -> usize {
        let m = &*self.raw;
        let mut renew = Vec::new();
        let mut held: [HashMap<u32, Vec<(usize, Holder)>>; 2] = Default::default();
        for (n, holder) in holders(m).enumerate() {
            let space = usize::from(matches!(holder, Holder::Entity(Owner::Vertex(..))));
            match holder.pid(m) {
                Some(0) => renew.push((n, holder, 0)),
                Some(pid) => held[space].entry(pid).or_default().push((n, holder)),
                None => {}
            }
        }
        let mut order = None;
        for (space, held) in held.iter().enumerate() {
            for (&pid, shared) in held.iter().filter(|x| x.1.len() > 1) {
                let keeper = if space == 1 {
                    self.written_vertex(shared, &mut order)
                } else if let Some(e) = self.written_with_pid(pid, &mut order) {
                    self.raw_owner(OwnerId::from(e)).map(Holder::Entity)
                } else {
                    let mut listed = shared.iter().map(|x| x.1);
                    listed.find(|h| !matches!(h, Holder::Entity(_)))
                };
                let keeper = keeper.unwrap_or(shared[0].1);
                let others = shared.iter().filter(|x| x.1 != keeper);
                renew.extend(others.map(|&(n, h)| (n, h, pid)));
            }
        }
        // The new ids follow the order of the lists.
        renew.sort_unstable_by_key(|x| x.0);
        let named = named_ids(m);
        let mut changed = 0;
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
                            self.raw.instances[row].pid = new;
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
            changed += 1;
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
        let space = usize::from(matches!(id, EntityId::Vertex(_)));
        // What names the entity is found while it still has the old id.
        let named = (old != 0).then(|| self.references(id, within, owner, old));
        let new = self.next_pid()?;
        if let Some(n) = self.pids().held[space].get_mut(&old) {
            *n -= 1;
        }
        // An instance's row mirrors its id.
        let row = match id {
            EntityId::Instance(i) => self.placement_row(i),
            _ => None,
        };
        if let Some(row) = row {
            self.raw.instances[row].pid = new;
        }
        self.carry_id(owner, |m| {
            *pid_mut(&mut m.raw, owner).ok_or_else(missing)? = new;
            if let Some(named) = named {
                named.rename(&mut m.raw, old, new);
            }
            Ok(())
        })?;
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
                        let at = r.placed.iter().position(|p| step != 0 && p.pid == step)?;
                        Some((at, &r.placed[at]))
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
            m.radial_dimensions[i].edge = Some(new);
        }
        for end in self.anchors {
            let anchor: &mut Anchor = match end.at {
                At::Text(i) => &mut m.texts[i].anchor,
                At::Start(i) => &mut m.dimensions[i].start,
                At::End(i) => &mut m.dimensions[i].end,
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
                path[n] = new;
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
