//! What becomes of a text or a dimension when what it is attached to goes,
//! or is no longer where its anchor's path leads.

use std::collections::HashSet;

use crate::edit_annot::{ends, Held};
use crate::remove::{Ids, Removal};
use crate::settings::Anchor as RawAnchor;
use crate::{Anchor, Entities, EntityId, InstanceId, Model, Owner};

/// What becomes of an anchor.
enum Fate {
    Stays,
    /// It leads where it did, by this form of it.
    Now(RawAnchor),
    /// What it names is gone from there.
    Lost {
        /// A placement or an image went, not a part of the mesh.
        placement: bool,
        now: RawAnchor,
    },
}

/// The ids both ends of an anchor name, with their paths.
fn named(a: &RawAnchor) -> [(Option<u32>, &[u32]); 2] {
    [(a.entity, &a.path), (a.second, &a.second_path)]
}

/// Whether an entity is a placement or an image, not a part of the mesh.
fn is_placed(entity: EntityId) -> bool {
    matches!(entity, EntityId::Instance(_) | EntityId::Image(_))
}

impl Model {
    /// The anchors of the annotations that stay, with the containers they
    /// are in.
    fn anchors<'a>(
        &'a self,
        taken: &'a Removal,
    ) -> impl Iterator<Item = (Held, Entities, &'a RawAnchor)> + 'a {
        let texts = self.raw.texts.iter().enumerate();
        let texts = texts.map(|(i, t)| (Held::Text(i), t.def_index, &t.anchor));
        let dimensions = self.raw.dimensions.iter().enumerate();
        let dimensions = dimensions.flat_map(|(i, d)| {
            [
                (Held::Start(i), d.def_index, &d.start),
                (Held::End(i), d.def_index, &d.end),
            ]
        });
        texts.chain(dimensions).filter_map(|(at, map, anchor)| {
            let gone = match at {
                Held::Text(i) => taken.texts.has(i),
                Held::Start(i) | Held::End(i) => taken.dimensions.has(i),
            };
            // Nothing is done about one in no container.
            let within = self.entities_of_map(map).filter(|_| !gone)?;
            Some((at, within, anchor))
        })
    }

    pub(crate) fn store_anchor(&mut self, at: Held, anchor: RawAnchor) {
        match at {
            Held::Text(i) => self.raw.texts[i].anchor = anchor,
            Held::Start(i) => self.raw.dimensions[i].start = anchor,
            Held::End(i) => self.raw.dimensions[i].end = anchor,
        }
    }

    /// The anchors a removal changes, as they are to be stored: one that is
    /// lost becomes a point where it was, or none when [`Anchor`] does not
    /// describe it. A text whose anchor is lost with a placement or an image,
    /// and a dimension both of whose ends are, are added to the removal.
    pub(crate) fn settle_anchors(&self, taken: &mut Removal) -> Vec<(Held, RawAnchor)> {
        if self.raw.texts.is_empty() && self.raw.dimensions.is_empty() {
            return Vec::new();
        }
        // An annotation that goes can be what another is attached to.
        loop {
            let ids = self.taken_ids(taken);
            let mut now = Vec::new();
            let mut hung = Vec::new();
            for (at, from, anchor) in self.anchors(taken) {
                match self.fate(taken, &ids, None, from, anchor) {
                    Fate::Stays => {}
                    Fate::Now(anchor) => now.push((at, anchor)),
                    Fate::Lost {
                        placement,
                        now: anchor,
                    } => {
                        now.push((at, anchor));
                        if placement {
                            hung.push(at);
                        }
                    }
                }
            }
            let starts: HashSet<usize> = (hung.iter())
                .filter_map(|at| match at {
                    Held::Start(i) => Some(*i),
                    _ => None,
                })
                .collect();
            let mut more = false;
            for at in hung {
                match at {
                    Held::Text(i) => taken.texts.add(i),
                    Held::End(i) if starts.contains(&i) => taken.dimensions.add(i),
                    _ => continue,
                }
                more = true;
            }
            if !more {
                return now;
            }
        }
    }

    /// Before a placement stops leading to what is below it: every anchor
    /// that leads through it is detached.
    pub(crate) fn detach_anchors_through(&mut self, instance: InstanceId) {
        let Some((run, position, _)) = self.tables.placement(instance) else {
            return;
        };
        let stays = Some(EntityId::Instance(instance));
        self.detach_anchors(&Removal::placement(run, position), stays);
    }

    /// Before what `taken` names is no longer where it is: every anchor that
    /// leads through it, or is on it and not on `stays`, becomes a point
    /// where it is; one that [`Anchor`] does not describe becomes none. No
    /// annotation goes.
    pub(crate) fn detach_anchors(&mut self, taken: &Removal, stays: Option<EntityId>) {
        let ids = self.taken_ids(taken);
        let mut changed = Vec::new();
        for (at, from, anchor) in self.anchors(taken) {
            match self.fate(taken, &ids, stays, from, anchor) {
                Fate::Stays => {}
                Fate::Now(now) | Fate::Lost { now, .. } => changed.push((at, now)),
            }
        }
        for (at, anchor) in changed {
            self.changed = true;
            self.store_anchor(at, anchor);
        }
    }

    /// What becomes of an anchor of an annotation in `from` that stays.
    /// `stays` is a placement that is still there, though what is below it
    /// is not.
    fn fate(
        &self,
        taken: &Removal,
        ids: &Ids,
        stays: Option<EntityId>,
        from: Entities,
        raw: &RawAnchor,
    ) -> Fate {
        let mut held = named(raw)
            .into_iter()
            .flat_map(|(e, path)| path.iter().copied().chain(e));
        let names = held.clone().any(|pid| ids.all.contains(&pid));
        if held.next().is_none() || (!names && !taken.unplaces()) {
            return Fate::Stays;
        }
        let gone = |e: EntityId| Some(e) != stays && self.is_taken(taken, e);
        let step_gone = |i: &InstanceId| self.is_taken(taken, EntityId::Instance(*i));
        let typed = self.anchor_of(Some(from), raw);
        if matches!(typed, Anchor::Other(_)) {
            let (mut lost, mut placement) = (false, false);
            for (entity, path) in named(raw) {
                if let Some((e, steps)) = self.anchored(from, entity, path, raw.kind == 2) {
                    let hung = steps.iter().any(step_gone);
                    lost |= hung || gone(e);
                    placement |= hung || (gone(e) && is_placed(e));
                }
            }
            // What a path the file left short names is somewhere below its
            // end, and may not be any more.
            if self.grounded(None, stays, from, raw) {
                let without = |all| self.grounded(Some((taken, all)), stays, from, raw);
                lost |= !without(true);
                placement |= lost && !without(false);
            }
            if !lost {
                return Fate::Stays;
            }
            return Fate::Lost {
                placement,
                now: RawAnchor::default(),
            };
        }
        let of_arc = matches!(typed, Anchor::ArcCenter { .. });
        let (mut lost, mut placement) = (false, false);
        for (entity, path, _) in ends(&typed) {
            let hung = path.iter().any(step_gone);
            let itself = gone(entity) || (of_arc && self.arc_taken(taken, entity));
            lost |= hung || itself;
            placement |= hung || (itself && is_placed(entity));
        }
        if lost {
            let now = self.anchor_point(&typed).map(|p| {
                let mut point = RawAnchor {
                    kind: 1,
                    ..Default::default()
                };
                point.set_point_in(p);
                point
            });
            return Fate::Lost {
                placement,
                now: now.unwrap_or_default(),
            };
        }
        // A path stored from the model's root: its steps down to the
        // annotation's own container may go, and the rest is then stored.
        let leads = |path: &[u32]| {
            let (steps, end) = self.walk_path(from, path);
            let steps = match end {
                Some(_) => steps,
                None => self.walk_path(Entities::Root, path).0,
            };
            steps.iter().any(step_gone)
        };
        if !leads(&raw.path) && !leads(&raw.second_path) {
            return Fate::Stays;
        }
        let mut own = raw.clone();
        let lengths: Vec<usize> = ends(&typed).iter().map(|e| e.1.len()).collect();
        for (path, n) in [&mut own.path, &mut own.second_path]
            .into_iter()
            .zip(lengths)
        {
            path.drain(..path.len().saturating_sub(n));
        }
        Fate::Now(own)
    }

    /// Whether an entity of an arc stays while its arc does not.
    fn arc_taken(&self, taken: &Removal, entity: EntityId) -> bool {
        match self.raw_owner(entity.into()) {
            Some(Owner::Edge(r, at)) => self.loses_curve(taken, r, at),
            _ => false,
        }
    }

    /// Whether the paths of an anchor lead somewhere and what it names is
    /// there or below, with `taken` out of the model: all of it, or its
    /// placements and images alone.
    fn grounded(
        &self,
        taken: Option<(&Removal, bool)>,
        stays: Option<EntityId>,
        from: Entities,
        raw: &RawAnchor,
    ) -> bool {
        let there = |o: Owner| {
            taken.is_none_or(|(t, all)| {
                let counts = all || matches!(o, Owner::Instance(..) | Owner::Image(..));
                !counts || t.owner(o).is_some()
            })
        };
        // The placements of a container that are there, by id.
        let placed = |within: Entities| {
            let run = self.tables.run(within);
            let held = run.map_or(&[][..], |r| &self.raw.geometry[r].placed[..]);
            let held = held.iter().enumerate();
            held.filter(move |x| run.is_some_and(|r| there(Owner::Instance(r, x.0))))
                .filter_map(|x| Some((x.1.pid, self.definition_of_ref(x.1.defref)?)))
        };
        let walk = |start: Entities, path: &[u32]| -> Option<Vec<Entities>> {
            let mut out = vec![start];
            for &step in path {
                let at = *out.last()?;
                let next = placed(at).find(|x| x.0 == step)?.1;
                out.push(Entities::Definition(next));
            }
            Some(out)
        };
        let entity_there =
            |e: EntityId| Some(e) == stays || self.raw_owner(e.into()).is_some_and(there);
        named(raw).into_iter().all(|(entity, path)| {
            let end = walk(from, path).or_else(|| {
                let steps = walk(Entities::Root, path)?;
                steps[1..].contains(&from).then_some(steps)
            });
            let Some(end) = end.and_then(|steps| steps.last().copied()) else {
                return false;
            };
            let Some(pid) = entity else {
                return true;
            };
            let mut holders = HashSet::new();
            for p in self.raw.with_pid(pid) {
                let within = if p.kind.is_annotation() {
                    self.entities_of_map(p.list)
                } else {
                    p.list.and_then(|r| self.tables.owner(r))
                };
                let entity = within.and_then(|w| self.entity_at(w, p.kind, p.position));
                holders.extend(within.filter(|_| entity.is_some_and(entity_there)));
            }
            let mut open = vec![end];
            let mut seen = HashSet::new();
            while let Some(at) = open.pop() {
                if !seen.insert(at) {
                    continue;
                }
                let run = self.tables.run(at);
                let vertex = run.is_some_and(|r| {
                    let mut pids = self.raw.geometry[r].mesh.vertex_pids.iter().enumerate();
                    pids.any(|(i, &p)| p == pid && there(Owner::Vertex(r, i)))
                });
                if holders.contains(&at) || (pid != 0 && vertex) {
                    return true;
                }
                open.extend(placed(at).map(|x| Entities::Definition(x.1)));
            }
            false
        })
    }
}
