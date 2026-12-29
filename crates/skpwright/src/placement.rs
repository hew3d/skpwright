//! The placement tree of a model: every path of placements from the
//! model's own entities.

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

use crate::{
    DefinitionId, Entities, EntityId, Error, FaceId, InstanceId, LayerId, MaterialId, Model,
    PlacedInstance, Transform,
};

/// One placement path of a model, as [`Walk`] yields it.
#[derive(Debug, Clone)]
pub struct Visit {
    path: Vec<InstanceId>,
    instance: InstanceId,
    transform: Transform,
    recursive: bool,
}

impl Visit {
    /// The placements leading here, the outermost first; never empty.
    pub fn path(&self) -> &[InstanceId] {
        &self.path
    }

    /// The placement visited: the last of [`path`](Self::path).
    pub fn instance(&self) -> InstanceId {
        self.instance
    }

    /// From the placed definition's coordinates to the model's.
    pub fn transform(&self) -> Transform {
        self.transform
    }

    /// Whether the definition placed is already on the path. The walk does
    /// not go into such a placement.
    pub fn recursive(&self) -> bool {
        self.recursive
    }
}

/// A container being walked: its placements from `next` on.
#[derive(Debug)]
struct Frame<'a> {
    /// The position of the container's run.
    run: usize,
    definition: Option<DefinitionId>,
    placed: &'a [PlacedInstance],
    next: usize,
    transform: Transform,
}

/// The walk of a model's placement tree, from [`Model::walk`].
pub struct Walk<'a> {
    model: &'a Model,
    /// The open containers, the model's own first. Each has a placement
    /// left.
    frames: Vec<Frame<'a>>,
    /// The placement that opened each frame after the first.
    path: Vec<InstanceId>,
    /// The definitions of the frames.
    open: HashSet<DefinitionId>,
    left: u64,
    truncated: bool,
}

impl std::fmt::Debug for Walk<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Walk")
            .field("path", &self.path)
            .field("left", &self.left)
            .field("truncated", &self.truncated)
            .finish_non_exhaustive()
    }
}

impl Walk<'_> {
    /// Whether the walk reached its limit with placements left.
    pub fn truncated(&self) -> bool {
        self.truncated
    }
}

impl Iterator for Walk<'_> {
    type Item = Visit;

    fn next(&mut self) -> Option<Visit> {
        if self.left == 0 {
            return None;
        }
        let model = self.model;
        let frame = self.frames.last_mut()?;
        let (run, position) = (frame.run, frame.next);
        let placed = frame.placed.get(position)?;
        frame.next = frame.next.saturating_add(1);
        let transform = Transform(placed.transform).then(&frame.transform);
        let instance = model.tables.instance_at(run, position);
        let definition = model.definition_of_ref(placed.defref);
        let recursive = definition.is_some_and(|d| self.open.contains(&d));
        let mut path = Vec::with_capacity(self.path.len().saturating_add(1));
        path.extend_from_slice(&self.path);
        path.push(instance);

        if let Some(d) = definition.filter(|_| !recursive) {
            if let Some((run, placed)) = model.placed(Entities::Definition(d)) {
                self.open.insert(d);
                self.path.push(instance);
                self.frames.push(Frame {
                    run,
                    definition: Some(d),
                    placed,
                    next: 0,
                    transform,
                });
            }
        }
        while let Some(done) = self.frames.pop_if(|f| f.next >= f.placed.len()) {
            if let Some(d) = done.definition {
                self.open.remove(&d);
                self.path.pop();
            }
        }
        self.left = self.left.saturating_sub(1);
        self.truncated = self.left == 0 && !self.frames.is_empty();
        Some(Visit {
            path,
            instance,
            transform,
            recursive,
        })
    }
}

impl Model {
    /// The run of a container that places something, with its placements.
    fn placed(&self, within: Entities) -> Option<(usize, &[PlacedInstance])> {
        let run = self.tables.run(within)?;
        let placed = &self.raw.geometry.get(run)?.placed;
        (!placed.is_empty()).then_some((run, placed))
    }

    /// Every placement path of the model, depth first in file order, at
    /// most `limit` of them. A placement of a definition that is already on
    /// its path is visited, marked [`recursive`](Visit::recursive) and not
    /// gone into.
    pub fn walk(&self, limit: u64) -> Walk<'_> {
        let mut frames = Vec::new();
        if let Some((run, placed)) = self.placed(Entities::Root) {
            frames.push(Frame {
                run,
                definition: None,
                placed,
                next: 0,
                transform: Transform::IDENTITY,
            });
        }
        Walk {
            model: self,
            truncated: limit == 0 && !frames.is_empty(),
            frames,
            path: Vec::new(),
            open: HashSet::new(),
            left: limit,
        }
    }

    /// How many visits an unlimited [`walk`](Self::walk) makes; `None` when
    /// that is more than `limit`.
    pub fn placement_count(&self, limit: u64) -> Option<u64> {
        match self.count_by_definition() {
            Some(n) => u64::try_from(n).ok().filter(|&n| n <= limit),
            None => {
                // A definition reaches itself: what the walk leaves out
                // depends on the path, so it is walked.
                let mut walk = self.walk(limit);
                let n = walk.by_ref().count() as u64;
                (!walk.truncated()).then_some(n)
            }
        }
    }

    /// The placement count with each definition counted once; `None` when a
    /// definition reaches itself. It saturates far past `u64::MAX`, so that
    /// a count no limit admits stays one.
    fn count_by_definition(&self) -> Option<u128> {
        struct Open<'a> {
            definition: Option<DefinitionId>,
            placed: &'a [PlacedInstance],
            next: usize,
            count: u128,
        }
        let open = |definition: Option<DefinitionId>| {
            let entities = definition.map_or(Entities::Root, Entities::Definition);
            Open {
                definition,
                placed: self.run(entities).map_or(&[][..], |r| &r.placed),
                next: 0,
                count: 0,
            }
        };
        // `None` while a definition is being counted.
        let mut counts: HashMap<DefinitionId, Option<u128>> = HashMap::new();
        let mut stack = vec![open(None)];
        loop {
            let top = stack.last_mut()?;
            if let Some(placed) = top.placed.get(top.next) {
                let Some(d) = self.definition_of_ref(placed.defref) else {
                    top.next = top.next.saturating_add(1);
                    top.count = top.count.saturating_add(1);
                    continue;
                };
                match counts.get(&d) {
                    Some(&Some(below)) => {
                        top.next = top.next.saturating_add(1);
                        top.count = top.count.saturating_add(below).saturating_add(1);
                    }
                    Some(None) => return None,
                    None => {
                        counts.insert(d, None);
                        stack.push(open(Some(d)));
                    }
                }
            } else {
                let done = stack.pop()?;
                match done.definition {
                    Some(d) => counts.insert(d, Some(done.count)),
                    None => return Some(done.count),
                };
            }
        }
    }

    /// The material `face` shows on a side it does not paint itself, when
    /// reached by `path`: that of the innermost placement on the path that
    /// has one. It is the same for both sides; combine it with the face's
    /// own material of each side.
    ///
    /// The format description calls the rule unproven beyond the cases
    /// observed.
    ///
    /// Fails with [`ErrorKind::NoSuchEntity`](crate::ErrorKind) for a face
    /// the model does not hold, and when `path` is not a path of placements
    /// from the model's own entities to the container of `face`.
    pub fn effective_material(
        &self,
        face: FaceId,
        path: &[InstanceId],
    ) -> Result<Option<MaterialId>, Error> {
        self.check_path(face.into(), path)?;
        Ok(path
            .iter()
            .rev()
            .find_map(|&i| self.instance(i)?.material()))
    }

    /// Whether `entity`, reached by `path`, is shown as far as layers
    /// decide it: false when its layer, or the layer of any instance on
    /// `path`, is hidden. The active layer counts as visible. A folder's
    /// hidden flag does not enter, as it does not change whether the
    /// layers in it are visible. A vertex and a curve have no layer of
    /// their own.
    ///
    /// Fails with [`ErrorKind::NoSuchEntity`](crate::ErrorKind) for an
    /// entity the model does not hold, and when `path` is not a path of
    /// placements from the model's own entities to the container of
    /// `entity`.
    pub fn layers_visible(&self, entity: EntityId, path: &[InstanceId]) -> Result<bool, Error> {
        self.check_path(entity, path)?;
        let active = self.active_layer();
        let shown =
            |layer: LayerId| layer == active || self.layer(layer).is_none_or(|l| l.visible());
        Ok(self.layer_of_entity(entity).is_none_or(shown)
            && path
                .iter()
                .filter_map(|&i| self.instance(i))
                .all(|i| shown(i.layer())))
    }

    fn layer_of_entity(&self, entity: EntityId) -> Option<LayerId> {
        match entity {
            EntityId::Vertex(_) | EntityId::Curve(_) => None,
            EntityId::Edge(id) => self.edge(id).map(|x| x.layer()),
            EntityId::Face(id) => self.face(id).map(|x| x.layer()),
            EntityId::Instance(id) => self.instance(id).map(|x| x.layer()),
            EntityId::Image(id) => self.image(id).map(|x| x.layer()),
            EntityId::SectionPlane(id) => self.section_plane(id).map(|x| x.layer()),
            EntityId::GuidePoint(id) => self.guide_point(id).map(|x| x.layer()),
            EntityId::Polyline(id) => self.polyline(id).map(|x| x.layer()),
            EntityId::Guide(id) => self.guide(id).map(|x| x.layer()),
            EntityId::Text(id) => self.text(id).map(|x| x.layer()),
            EntityId::Dimension(id) => self.dimension(id).map(|x| x.layer()),
            EntityId::RadialDimension(id) => self.radial_dimension(id).map(|x| x.layer()),
        }
    }

    /// That `path` leads from the model's own entities to the container of
    /// `entity`.
    fn check_path(&self, entity: EntityId, path: &[InstanceId]) -> Result<(), Error> {
        let missing = |what: &str| Error::no_such_entity(what.to_string());
        let end = self
            .entities_of(entity)
            .ok_or_else(|| missing("no such entity"))?;
        let not_a_path = || missing("not a placement path to the entity's container");
        let mut at = Entities::Root;
        for &id in path {
            if self.entities_of(id.into()) != Some(at) {
                return Err(not_a_path());
            }
            let definition = self.instance(id).and_then(|i| i.definition());
            at = Entities::Definition(definition.ok_or_else(not_a_path)?);
        }
        if at == end {
            Ok(())
        } else {
            Err(not_a_path())
        }
    }
}
