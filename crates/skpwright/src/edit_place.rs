//! Adding and changing definitions, component instances and groups.

use std::collections::HashSet;

use crate::edit::{gone, Named};
use crate::twin::Length;
use crate::{
    Behavior, Camera, Definition, DefinitionId, DefinitionKind, Entities, EntityId, Error,
    GeometryRun, HatchPatternId, Instance, InstanceId, LayerId, MaterialId, Model, PlacedInstance,
    Transform, INCH,
};

impl Model {
    /// The key the placements of a definition carry.
    pub(crate) fn defref_of(&self, id: DefinitionId) -> Result<u32, Error> {
        let at = (self.tables.definitions.position(id.0)).ok_or_else(|| gone("definition"))?;
        let map = self.raw.definitions[at].map_index;
        let links = &self.raw.definition_links;
        let own = map.and_then(|m| u32::try_from(m).ok()).and_then(|key| {
            let i = links.binary_search_by_key(&key, |l| l.0).ok()?;
            (links[i].1 == at).then_some(key)
        });
        if let Some(key) = own {
            return Ok(key);
        }
        let mut links = links.iter().filter(|l| l.1 == at);
        let first = links.clone().next();
        links
            .find(|l| Some(l.0 as usize) == map)
            .or(first)
            .map(|l| l.0)
            .ok_or_else(|| Error::invalid_model("the definition has no link".into()))
    }

    /// The run of a container, made if the container has none yet.
    pub(crate) fn ensure_run(&mut self, within: Entities) -> Result<usize, Error> {
        let def_index = match within {
            Entities::Root => None,
            Entities::Definition(d) => {
                let at =
                    (self.tables.definitions.position(d.0)).ok_or_else(|| gone("definition"))?;
                if let Some(run) = self.tables.run(within) {
                    return Ok(run);
                }
                Some(self.raw.definitions[at].map_index.ok_or_else(|| {
                    Error::invalid_model("the definition has no map index".into())
                })?)
            }
        };
        if let Some(run) = self.tables.run(within) {
            return Ok(run);
        }
        self.changed = true;
        Ok(self.push_run(GeometryRun {
            def_index,
            ..Default::default()
        }))
    }

    /// A map index that nothing in the model names.
    fn next_map_index(&mut self) -> Result<u32, Error> {
        let none_left = || Error::limit("no definition key is left".into());
        let greatest = match self.tables.greatest_key {
            Some(key) => key,
            None => u32::try_from(self.greatest_map_index()).map_err(|_| none_left())?,
        };
        self.tables.greatest_key = Some(greatest);
        greatest.checked_add(1).ok_or_else(none_left)
    }

    /// The greatest map index that anything in the model names.
    fn greatest_map_index(&self) -> usize {
        let raw = &self.raw;
        let runs = raw.geometry.iter();
        (raw.definitions.iter().filter_map(|d| d.map_index))
            .chain(raw.definition_links.iter().map(|l| l.0 as usize))
            .chain(runs.clone().filter_map(|r| r.def_index))
            .chain(
                runs.flat_map(|r| {
                    let placed = r.placed.iter().map(|p| p.defref);
                    placed.chain(r.images.iter().map(|i| i.defref))
                })
                .map(|d| d as usize),
            )
            .chain(raw.guides.iter().filter_map(|x| x.def_index))
            .chain(raw.texts.iter().filter_map(|x| x.def_index))
            .chain(raw.dimensions.iter().filter_map(|x| x.def_index))
            .chain(raw.radial_dimensions.iter().filter_map(|x| x.def_index))
            .max()
            .unwrap_or(0)
    }

    /// Add a definition of any kind, with its run, link and map index.
    pub(crate) fn push_definition(
        &mut self,
        name: &str,
        kind: DefinitionKind,
    ) -> Result<DefinitionId, Error> {
        let word = match kind {
            DefinitionKind::Component => "Component",
            DefinitionKind::Group => "Group",
            DefinitionKind::Image => "Image",
        };
        let name = self.names(Named::Definition).unique(name, word);
        let key = self.next_map_index()?;
        self.note_added(Named::Definition, &name);
        self.tables.greatest_key = Some(key);
        let at = self.raw.definitions.len();
        let definition = Definition {
            name,
            kind,
            map_index: Some(key as usize),
            ..Default::default()
        };
        self.carry(|m| m.raw.definitions.push(definition));
        let link = self.raw.definition_links.partition_point(|l| l.0 < key);
        self.raw.definition_links.insert(link, (key, at));
        let id = DefinitionId(self.tables.definitions.insert(at));
        let run = GeometryRun {
            def_index: Some(key as usize),
            ..Default::default()
        };
        self.push_run_of(id, run);
        self.changed = true;
        Ok(id)
    }

    /// Add an empty component or group definition. A name in use gets a
    /// suffix, and an empty one is `Component` or `Group`. An image's
    /// definition is made with its image:
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind) for that kind.
    pub fn add_definition(
        &mut self,
        name: &str,
        kind: DefinitionKind,
    ) -> Result<DefinitionId, Error> {
        if kind == DefinitionKind::Image {
            return Err(Error::invalid_input(
                "an image definition is made with its image".into(),
            ));
        }
        self.push_definition(name, kind)
    }

    /// The definition of a handle, to change it.
    pub fn definition_mut(&mut self, id: DefinitionId) -> Option<DefinitionMut<'_>> {
        let position = self.tables.definitions.position(id.0)?;
        (position < self.raw.definitions.len()).then_some(DefinitionMut {
            model: self,
            position,
        })
    }

    /// Whether `target` is placed by `from`, or by a definition it places:
    /// by a placement, an image or a procedure's result, as the writers
    /// order definitions.
    pub(crate) fn contains(&mut self, from: DefinitionId, target: DefinitionId) -> bool {
        self.procedures_held();
        let procedures = self.tables.lookups.procedures.as_ref();
        let mut open = vec![from];
        let mut seen = HashSet::new();
        while let Some(d) = open.pop() {
            let run = self.run(Entities::Definition(d));
            let placed = run.map_or(&[][..], |r| &r.placed).iter();
            let images = run.map_or(&[][..], |r| &r.images).iter();
            let defrefs = placed.map(|p| p.defref).chain(images.map(|i| i.defref));
            let position = self.tables.definitions.position(d.0);
            let own = position.and_then(|at| procedures?.get(&at));
            let results = (own.into_iter().flatten())
                .filter_map(|&at| self.raw.features.procedures.get(at))
                .flat_map(|p| &p.results)
                .filter_map(|r| self.tables.definitions.id(r.definition))
                .map(DefinitionId);
            let children = defrefs.filter_map(|r| self.definition_of_ref(r));
            for child in children.chain(results) {
                if child == target {
                    return true;
                }
                if seen.insert(child) {
                    open.push(child);
                }
            }
        }
        false
    }

    /// Whether anything may place a definition: false only if nothing does.
    fn may_be_placed(&mut self, id: DefinitionId) -> bool {
        if self.tables.lookups.placed.is_none() {
            let m = &*self.raw;
            let runs = m.geometry.iter().flat_map(|run| {
                let placed = run.placed.iter().map(|p| p.defref);
                placed.chain(run.images.iter().map(|i| i.defref))
            });
            let results = m.features.procedures.iter().flat_map(|p| &p.results);
            let results = results.filter_map(|r| self.tables.definitions.id(r.definition));
            let placed = runs
                .filter_map(|r| self.definition_of_ref(r))
                .chain(results.map(DefinitionId))
                .collect();
            self.tables.lookups.placed = Some(placed);
        }
        let held = self.tables.lookups.placed.as_ref();
        held.is_none_or(|h| h.contains(&id))
    }

    /// The definition with this key is being placed.
    pub(crate) fn note_placed(&mut self, defref: u32) {
        if self.tables.lookups.placed.is_none() {
            return;
        }
        let id = self.definition_of_ref(defref);
        if let Some(placed) = &mut self.tables.lookups.placed {
            placed.extend(id);
        }
    }

    /// `InvalidInput` for a container that is an image's definition: its
    /// one face is made with the image.
    pub(crate) fn check_container(&self, within: Entities) -> Result<(), Error> {
        let Entities::Definition(d) = within else {
            return Ok(());
        };
        let held = self.definition(d).ok_or_else(|| gone("definition"))?;
        if held.kind() == DefinitionKind::Image {
            return Err(Error::invalid_input(
                "nothing is added to an image's definition".into(),
            ));
        }
        Ok(())
    }

    /// Whether `definition` may be placed in `within`: the kind of the
    /// definition, after the cycle rule.
    pub(crate) fn placeable(
        &mut self,
        within: Entities,
        definition: DefinitionId,
    ) -> Result<DefinitionKind, Error> {
        let kind = self
            .definition(definition)
            .ok_or_else(|| gone("definition"))?
            .kind();
        if kind == DefinitionKind::Image {
            return Err(Error::invalid_input(
                "an image definition is placed by images".into(),
            ));
        }
        self.check_container(within)?;
        if let Entities::Definition(holder) = within {
            // Placed directly in itself is accepted, as the writers do.
            if holder != definition
                && self.may_be_placed(holder)
                && self.contains(definition, holder)
            {
                return Err(Error::invalid_model(
                    "the definition would contain itself".into(),
                ));
            }
        }
        Ok(kind)
    }

    /// Place a component or group definition in a container. A placement
    /// that would make a definition contain itself through others is
    /// [`ErrorKind::InvalidModel`](crate::ErrorKind).
    ///
    /// Adding to a container that is not the last one that holds placements
    /// moves the later rows: building the definitions in creation order and
    /// the model's own entities last appends.
    ///
    /// The placement has no GUID. A write for a release that holds one
    /// fills it from the write's seed, so the two containers give the same
    /// placement different identifiers.
    pub fn add_instance(
        &mut self,
        within: Entities,
        definition: DefinitionId,
        transform: Transform,
    ) -> Result<InstanceId, Error> {
        let kind = self.placeable(within, definition)?;
        let defref = self.defref_of(definition)?;
        let run = self.ensure_run(within)?;
        let pid = self.next_pid()?;
        self.changed = true;
        Ok(self.push_placement(
            run,
            PlacedInstance {
                pid,
                defref,
                transform: transform.0,
                is_group: kind == DefinitionKind::Group,
                ..Default::default()
            },
        ))
    }

    /// Add a group to a container: a group definition named `Group#n` with
    /// the first free `n`, and one instance of it named `name`.
    pub fn add_group(
        &mut self,
        within: Entities,
        name: &str,
        transform: Transform,
    ) -> Result<(DefinitionId, InstanceId), Error> {
        self.run_of_container(within)?;
        self.check_pids(1)?;
        let own = self.names(Named::Definition).numbered("Group");
        let definition = self.push_definition(&own, DefinitionKind::Group)?;
        let instance = self.add_instance(within, definition, transform)?;
        if !name.is_empty() {
            if let Some(row) = self.placement_row(instance) {
                self.raw.instances[row].name = Some(name.into());
            }
        }
        Ok((definition, instance))
    }

    /// The placement of a handle, to change it.
    pub fn instance_mut(&mut self, id: InstanceId) -> Option<InstanceMut<'_>> {
        self.instance(id)?;
        Some(InstanceMut { model: self, id })
    }
}

/// A definition, to change it.
#[derive(Debug)]
pub struct DefinitionMut<'a> {
    model: &'a mut Model,
    position: usize,
}

impl DefinitionMut<'_> {
    fn raw(&mut self) -> &mut Definition {
        self.model.changed = true;
        &mut self.model.raw.definitions[self.position]
    }

    fn held(&self) -> &Definition {
        &self.model.raw.definitions[self.position]
    }

    /// Rename the definition; a name in use gets a suffix.
    pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
        if self.held().name == name {
            return Ok(());
        }
        let word = match self.held().kind {
            DefinitionKind::Component => "Component",
            DefinitionKind::Group => "Group",
            DefinitionKind::Image => "Image",
        };
        let at = self.position;
        let model = &mut *self.model;
        let new = model.unique_in(Named::Definition, name, word, Some(at));
        let old = model.raw.definitions[at].name.clone();
        model.note_renamed(Named::Definition, &old, &new);
        // The rows of its placements name it.
        let rows: Vec<usize> = (model.raw.placements_of(at).iter())
            .filter_map(|&(run, place)| model.tables.row(run, place))
            .collect();
        model.changed = true;
        let raw = model.raw.keeping_placements();
        for row in rows {
            let held = &mut raw.instances[row].definition;
            if held.is_some() {
                *held = Some(new.clone());
            }
        }
        raw.definitions[at].name = new;
        Ok(())
    }

    /// Set the description.
    pub fn set_description(&mut self, description: &str) -> Result<(), Error> {
        if self.held().description != description {
            self.raw().description = description.into();
        }
        Ok(())
    }

    /// Set the library path, empty for none.
    pub fn set_source_path(&mut self, source_path: &str) -> Result<(), Error> {
        if self.held().source_path != source_path {
            self.raw().source_path = source_path.into();
        }
        Ok(())
    }

    /// Set the point a stream-container file stores with a definition, in
    /// inches ([`DefinitionRef::point`](crate::DefinitionRef::point)). An
    /// archive-container file holds none, and it is left out there.
    pub fn set_point(&mut self, point: [f64; 3]) -> Result<(), Error> {
        if !self.held().point_in().same_bits(&point) {
            self.raw().set_point_in(point);
        }
        Ok(())
    }

    /// Set the component behavior.
    pub fn set_behavior(&mut self, behavior: Behavior) -> Result<(), Error> {
        if self.held().behavior != behavior {
            self.raw().behavior = behavior;
        }
        Ok(())
    }

    /// Set the Unix time of the last edit.
    pub fn set_timestamp(&mut self, timestamp: u32) -> Result<(), Error> {
        if self.held().timestamp != timestamp {
            self.raw().timestamp = timestamp;
        }
        Ok(())
    }

    /// Set or remove the preview image, a PNG or a JPEG.
    pub fn set_thumbnail(&mut self, thumbnail: Option<Vec<u8>>) -> Result<(), Error> {
        if self.held().thumbnail != thumbnail {
            self.raw().thumbnail = thumbnail;
        }
        Ok(())
    }

    /// Set or remove the camera the preview was rendered with.
    pub fn set_thumbnail_camera(&mut self, camera: Option<Camera>) -> Result<(), Error> {
        let prior = self.held().thumbnail_camera.as_ref();
        if prior.map(Camera::of) != camera {
            let new = camera.map(|c| c.to_raw(prior));
            self.raw().thumbnail_camera = new;
        }
        Ok(())
    }
}

/// A placement of a component or group, to change it.
#[derive(Debug)]
pub struct InstanceMut<'a> {
    model: &'a mut Model,
    id: InstanceId,
}

impl InstanceMut<'_> {
    /// Change the placement and its row, which mirrors it.
    fn edit(
        &mut self,
        change: impl FnOnce(&mut PlacedInstance, &mut Instance),
    ) -> Result<(), Error> {
        let row = self.model.placement_row(self.id);
        let found = self.model.tables.placement(self.id);
        let (Some(row), Some((run, at, _))) = (row, found) else {
            return Err(gone("instance"));
        };
        let raw = self.model.raw.keeping_slots();
        change(&mut raw.geometry[run].placed[at], &mut raw.instances[row]);
        self.model.changed = true;
        Ok(())
    }

    /// Whether the placement as it is read differs.
    fn differs(&self, f: impl FnOnce(crate::InstanceRef<'_>) -> bool) -> bool {
        self.model.instance(self.id).is_some_and(f)
    }

    /// Set the placement's own name, empty for none; stored as given.
    pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
        if !self.differs(|i| i.name() != name) {
            return Ok(());
        }
        // Files name a placement by its persistent id.
        self.model.ensure_own_pid(EntityId::Instance(self.id))?;
        self.edit(|_, row| row.name = (!name.is_empty()).then(|| name.into()))
    }

    /// Place another definition here, under the cycle rule of
    /// [`Model::add_instance`]. The placement is a group when the
    /// definition is a group's.
    pub fn set_definition(&mut self, definition: DefinitionId) -> Result<(), Error> {
        let within = (self.model.entities_of(EntityId::Instance(self.id)))
            .ok_or_else(|| gone("instance"))?;
        self.model
            .definition(definition)
            .ok_or_else(|| gone("definition"))?;
        if !self.differs(|i| i.definition() != Some(definition)) {
            return Ok(());
        }
        let kind = self.model.placeable(within, definition)?;
        let defref = self.model.defref_of(definition)?;
        let name = self.model.definition(definition).map(|d| d.name().into());
        let group = kind == DefinitionKind::Group;
        let id = self.id;
        self.model.tables.greatest_key = None;
        self.model.note_placed(defref);
        self.model.carry(|m| m.detach_anchors_through(id));
        self.edit(|placed, row| {
            (placed.defref, row.defref) = (defref, defref);
            (placed.is_group, row.is_group) = (group, Some(group));
            row.definition = name;
        })
    }

    /// Put the definition's entities elsewhere in the container.
    pub fn set_transform(&mut self, transform: Transform) -> Result<(), Error> {
        let bits = |t: Transform| t.0.map(f64::to_bits);
        if !self.differs(|i| bits(i.transform()) != bits(transform)) {
            return Ok(());
        }
        self.edit(|placed, row| {
            (placed.transform, row.transform) = (transform.0, transform.0);
            row.translation_m = [9, 10, 11].map(|k| transform.0[k] / INCH);
        })
    }

    /// Paint the placement, or take the paint off.
    pub fn set_material(&mut self, material: Option<MaterialId>) -> Result<(), Error> {
        if let Some(m) = material {
            self.model.material(m).ok_or_else(|| gone("material"))?;
        }
        if !self.differs(|i| i.material() != material) {
            return Ok(());
        }
        let slot = match material {
            None => 0,
            Some(m) => self.model.material_slot(m)?,
        };
        self.edit(|placed, row| (placed.material, row.material) = (slot, Some(slot)))
    }

    /// Set the layer (tag).
    pub fn set_layer(&mut self, layer: LayerId) -> Result<(), Error> {
        self.model.layer(layer).ok_or_else(|| gone("layer"))?;
        if !self.differs(|i| i.layer() != layer) {
            return Ok(());
        }
        let slot = self.model.layer_slot(layer)?;
        self.edit(|placed, row| (placed.layer, row.layer) = (slot, Some(slot)))
    }

    /// Hide or show the placement.
    pub fn set_hidden(&mut self, hidden: bool) -> Result<(), Error> {
        if !self.differs(|i| i.hidden() != hidden) {
            return Ok(());
        }
        self.edit(|placed, row| (placed.hidden, row.hidden) = (hidden, Some(hidden)))
    }

    /// Set whether it casts shadows.
    pub fn set_casts_shadows(&mut self, casts: bool) -> Result<(), Error> {
        if !self.differs(|i| i.casts_shadows() != casts) {
            return Ok(());
        }
        self.edit(|placed, row| {
            (placed.casts_shadows, row.casts_shadows) = (casts, Some(casts));
        })
    }

    /// Set whether it receives shadows.
    pub fn set_receives_shadows(&mut self, receives: bool) -> Result<(), Error> {
        if !self.differs(|i| i.receives_shadows() != receives) {
            return Ok(());
        }
        self.edit(|placed, row| {
            (placed.receives_shadows, row.receives_shadows) = (receives, Some(receives));
        })
    }

    /// Lock or unlock the placement.
    pub fn set_locked(&mut self, locked: bool) -> Result<(), Error> {
        if !self.differs(|i| i.locked() != locked) {
            return Ok(());
        }
        self.edit(|placed, row| (placed.locked, row.locked) = (locked, Some(locked)))
    }

    /// Set or remove the placement's hatch pattern.
    pub fn set_hatch(&mut self, hatch: Option<HatchPatternId>) -> Result<(), Error> {
        let pattern = match hatch {
            None => None,
            Some(h) => Some(
                (self.model.tables.hatch_patterns.position(h.0))
                    .ok_or_else(|| gone("hatch pattern"))?,
            ),
        };
        if !self.differs(|i| i.hatch() != hatch) {
            return Ok(());
        }
        let row = (self.model.placement_row(self.id)).ok_or_else(|| gone("instance"))?;
        let list = &mut self.model.raw.features.instance_hatch;
        list.retain(|p| p.0 != row);
        if let Some(pattern) = pattern {
            let at = list.partition_point(|p| p.0 < row);
            list.insert(at, (row, pattern));
        }
        self.model.changed = true;
        Ok(())
    }
}
