//! Changing the placements of a model: the placement lists of the runs,
//! their rows in `RawModel::instances`, the rows' hatch patterns and the
//! instance handles, changed together.
//!
//! Every call keeps row `k` the row of the `k`-th placement in run order,
//! rows joined to no placement following. Dictionaries and carried values,
//! which name a placement by its run and position, are the caller's.
//!
//! The images of the runs and their handles, which have no rows, are
//! changed here too.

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

use std::mem;

use crate::remove::Cut;
use crate::tables::RunStarts;
use crate::{
    DefinitionId, GeometryRun, ImageId, ImagePlacement, Instance, InstanceId, Model,
    PlacedInstance, RawModel, INCH,
};

/// A placement taken out of its run, with what goes with it.
struct Taken {
    placed: PlacedInstance,
    row: Instance,
    /// The hatch patterns of the row.
    hatch: Vec<usize>,
}

/// The name a row gives the definition of `defref`.
pub(crate) fn definition_of(raw: &RawModel, defref: u32) -> Option<&str> {
    let links = &raw.definition_links;
    links
        .binary_search_by_key(&defref, |l| l.0)
        .ok()
        .and_then(|at| links.get(at))
        .and_then(|link| raw.definitions.get(link.1))
        .map(|d| d.name.as_str())
}

/// The row of a placement that has none. It has no name, so no writer
/// takes anything from it.
fn row_of(raw: &RawModel, p: &PlacedInstance) -> Instance {
    let [_, _, _, _, _, _, _, _, _, x, y, z, _] = p.transform;
    Instance {
        pid: p.pid,
        definition: definition_of(raw, p.defref).map(str::to_owned),
        defref: p.defref,
        offset: 0,
        translation_m: [x, y, z].map(|t| t / INCH),
        transform: p.transform,
        material: Some(p.material),
        name: None,
        is_group: Some(p.is_group),
        hidden: Some(p.hidden),
        layer: Some(p.layer),
        slot: p.slot,
        guid: p.guid.clone(),
        casts_shadows: Some(p.casts_shadows),
        receives_shadows: Some(p.receives_shadows),
        locked: Some(p.locked),
    }
}

/// The translation a file's reader gives the row of a placement, rounded.
pub(crate) fn translation_as_read(transform: &[f64; 13]) -> [f64; 3] {
    let [_, _, _, _, _, _, _, _, _, x, y, z, _] = *transform;
    [x, y, z].map(|t| (t / INCH * 1e5).round() / 1e5)
}

/// The row a file's reader makes of a placement; a row read from JSON is this
/// one unless the document says otherwise.
pub(crate) fn row_as_read(raw: &RawModel, p: &PlacedInstance, name: Option<String>) -> Instance {
    Instance {
        translation_m: translation_as_read(&p.transform),
        name,
        ..row_of(raw, p)
    }
}

/// Whether `row` is [`row_as_read`] of the placement and its own name, but
/// for `offset`, which is no state. Nothing is copied: many rows can share
/// one long name.
pub(crate) fn is_as_read(raw: &RawModel, p: &PlacedInstance, row: &Instance) -> bool {
    let Instance {
        pid,
        definition,
        defref,
        offset: _,
        translation_m,
        transform,
        material,
        name: _,
        is_group,
        hidden,
        layer,
        slot,
        guid,
        casts_shadows,
        receives_shadows,
        locked,
    } = row;
    let read = translation_as_read(&p.transform);
    transform.map(f64::to_bits) == p.transform.map(f64::to_bits)
        && translation_m.map(f64::to_bits) == read.map(f64::to_bits)
        && (*pid, *defref, *slot) == (p.pid, p.defref, p.slot)
        && (*material, *layer) == (Some(p.material), Some(p.layer))
        && (*is_group, *hidden, *locked) == (Some(p.is_group), Some(p.hidden), Some(p.locked))
        && *casts_shadows == Some(p.casts_shadows)
        && *receives_shadows == Some(p.receives_shadows)
        && *guid == p.guid
        && definition.as_deref() == definition_of(raw, p.defref)
}

impl Model {
    /// Put the rows in run order, giving each placement without a row one.
    /// The rows of no placement follow in their old order. Every call below
    /// does this first; it changes nothing the second time.
    pub(crate) fn order_rows(&mut self) {
        let Some(joined) = self.tables.rows.take() else {
            return;
        };
        let mut old: Vec<Option<Instance>> = mem::take(&mut self.raw.instances)
            .into_iter()
            .map(Some)
            .collect();
        let mut moved_to = vec![0; old.len()];
        let mut rows = Vec::with_capacity(joined.len());
        let placed = self.raw.geometry.iter().flat_map(|r| &r.placed);
        for (p, joined) in placed.zip(joined) {
            let row = joined.and_then(|i| {
                *moved_to.get_mut(i)? = rows.len();
                old.get_mut(i)?.take()
            });
            rows.push(row.unwrap_or_else(|| row_of(&self.raw, p)));
        }
        for (to, row) in moved_to.iter_mut().zip(old) {
            if let Some(row) = row {
                *to = rows.len();
                rows.push(row);
            }
        }
        self.raw.instances = rows;
        let hatch = &mut self.raw.features.instance_hatch;
        hatch.retain_mut(|(row, _)| moved_to.get(*row).map(|&at| *row = at).is_some());
        hatch.sort_by_key(|h| h.0);
    }

    /// The row of a placement, after [`order_rows`](Self::order_rows): the
    /// one `set_name` and `set_hatch` write, and `instance_hatch` names.
    pub(crate) fn placement_row(&mut self, id: InstanceId) -> Option<usize> {
        self.order_rows();
        let (run, position, _) = self.tables.placement(id)?;
        self.tables.row(run, position)
    }

    /// Put a placement at the end of the run at `run`; its place.
    // bound: the callers found `run` in the tables, which hold the model's
    // runs.
    #[allow(clippy::indexing_slicing)]
    fn put(&mut self, run: usize, taken: Taken) -> usize {
        self.note_placed(run, taken.placed.defref);
        let raw = self.raw.adding(Some(run));
        let placed = &mut raw.geometry[run].placed;
        let at = self
            .tables
            .run_first
            .first(run)
            .saturating_add(placed.len());
        placed.push(taken.placed);
        raw.instances.insert(at, taken.row);
        let hatch = &mut raw.features.instance_hatch;
        for (row, _) in hatch.iter_mut().filter(|h| h.0 >= at) {
            *row = row.saturating_add(1);
        }
        hatch.extend(taken.hatch.into_iter().map(|pattern| (at, pattern)));
        hatch.sort_by_key(|h| h.0);
        self.tables.run_first.add_one(run);
        at
    }

    /// Take the placement at `position` of the run at `run` out, its handle
    /// left to the caller.
    // bound: the callers found `run` and `position` of a placement the
    // tables hold.
    #[allow(clippy::indexing_slicing)]
    fn take(&mut self, run: usize, position: usize) -> Taken {
        let at = self.tables.run_first.first(run).saturating_add(position);
        let mut taken = Vec::new();
        let hatch = &mut self.raw.features.instance_hatch;
        hatch.retain_mut(|(row, pattern)| {
            if *row == at {
                taken.push(*pattern);
                return false;
            }
            *row = row.saturating_sub(usize::from(*row > at));
            true
        });
        self.tables.run_first.remove_one(run);
        self.note_unplaced(run, self.raw.geometry[run].placed[position].defref);
        Taken {
            placed: self.raw.geometry[run].placed.remove(position),
            row: self.raw.instances.remove(at),
            hatch: taken,
        }
    }

    /// Add a placement to the run at `run`, with its row and its handle.
    /// For `add_instance` and `add_group`.
    ///
    /// Adding to a run that is not the last one that holds placements moves
    /// the later rows; building the definitions in creation order and the
    /// model's own entities last appends.
    pub(crate) fn push_placement(&mut self, run: usize, placed: PlacedInstance) -> InstanceId {
        self.order_rows();
        let row = row_of(&self.raw, &placed);
        let new = Taken {
            placed,
            row,
            hatch: Vec::new(),
        };
        let at = self.carry(|m| m.put(run, new));
        if self.raw.carried.has_constants() && self.has_procedure(run) {
            self.edit_carried(|carried, model| carried.placement_added(model, run));
        }
        InstanceId(self.tables.instances.insert(at))
    }

    /// Move a placement to the end of the run at `to`. It keeps its handle,
    /// its row and its hatch pattern. `None`, with nothing moved, for a
    /// placement the model does not hold.
    pub(crate) fn move_placement(&mut self, id: InstanceId, to: usize) -> Option<()> {
        self.order_rows();
        let (run, position, _) = self.tables.placement(id)?;
        let from = self.tables.run_first.first(run).saturating_add(position);
        let taken = self.take(run, position);
        let at = self.put(to, taken);
        self.tables.instances.relocate(from, at);
        Some(())
    }

    /// Remove, in one pass, the placements for which `keep` is false, with
    /// their rows, hatch patterns and handles. `keep` is given the run, the
    /// position in it before any removal and the placement. For every
    /// removal of placements.
    pub(crate) fn retain_placements(
        &mut self,
        mut keep: impl FnMut(usize, usize, &PlacedInstance) -> bool,
    ) {
        self.order_rows();
        self.forget_pids();
        self.tables.lookups.nesting = None;
        let mut kept = Vec::new();
        for (r, run) in self.raw.geometry.iter_mut().enumerate() {
            let mut position = 0usize;
            run.placed.retain(|p| {
                let k = keep(r, position, p);
                position = position.saturating_add(1);
                kept.push(k);
                k
            });
        }
        // By old place, the number removed before it.
        let mut removed = vec![0];
        let mut gone = 0usize;
        for &k in &kept {
            gone = gone.saturating_add(usize::from(!k));
            removed.push(gone);
        }
        let mut at = 0usize;
        self.raw.instances.retain(|_| {
            let k = kept.get(at) != Some(&false);
            at = at.saturating_add(1);
            k
        });
        self.raw.features.instance_hatch.retain_mut(|(row, _)| {
            let k = kept.get(*row) != Some(&false);
            // `removed` ends in `gone`, for a row past the placements.
            *row = row.saturating_sub(removed.get(*row).copied().unwrap_or(gone));
            k
        });
        self.tables
            .instances
            .retain(|at| kept.get(at) != Some(&false));
        self.count_runs();
    }

    /// Add an image to the run at `run`; its handle. For `add_image`.
    pub(crate) fn push_image(&mut self, run: usize, image: ImagePlacement) -> ImageId {
        let at = self.carry(|m| m.put_image(run, image));
        self.changed = true;
        ImageId(self.tables.images.insert(at))
    }

    /// Put an image at the end of the run at `run`; its place.
    // bound: the callers found `run` in the tables, which hold the model's
    // runs.
    #[allow(clippy::indexing_slicing)]
    fn put_image(&mut self, run: usize, image: ImagePlacement) -> usize {
        self.note_placed(run, image.defref);
        let images = &mut self.raw.adding(Some(run)).geometry[run].images;
        let at = (self.tables.image_first.first(run)).saturating_add(images.len());
        images.push(image);
        self.tables.image_first.add_one(run);
        at
    }

    /// Move an image to the end of the run at `to`. It keeps its handle.
    /// `None`, with nothing moved, for an image the model does not hold.
    pub(crate) fn move_image_entry(&mut self, id: ImageId, to: usize) -> Option<()> {
        let (run, position, _) = self.tables.image(id)?;
        let from = (self.tables.image_first.first(run)).saturating_add(position);
        let placed = self.raw.geometry.get(run)?.images.get(position)?.defref;
        self.note_unplaced(run, placed);
        let image = self.raw.geometry.get_mut(run)?.images.remove(position);
        self.tables.image_first.remove_one(run);
        let at = self.put_image(to, image);
        self.tables.images.relocate(from, at);
        Some(())
    }

    /// Remove, in one pass, the images for which `keep` is false, with their
    /// handles. `keep` is given the run and the position in it before any
    /// removal. For every removal of images.
    pub(crate) fn retain_images(&mut self, mut keep: impl FnMut(usize, usize) -> bool) {
        self.tables.lookups.nesting = None;
        let mut kept = Vec::new();
        for (r, run) in self.raw.geometry.iter_mut().enumerate() {
            let mut position = 0usize;
            run.images.retain(|_| {
                let k = keep(r, position);
                position = position.saturating_add(1);
                kept.push(k);
                k
            });
        }
        self.tables.images.retain(|at| kept.get(at) != Some(&false));
        self.count_runs();
    }

    /// Count each run's placements and images again, after a change in bulk.
    fn count_runs(&mut self) {
        let runs = self.raw.geometry.iter();
        self.tables.image_first = RunStarts::new(runs.clone().map(|r| r.images.len()));
        self.tables.run_first = RunStarts::new(runs.map(|r| r.placed.len()));
    }

    /// Append an empty run; its position. The definition it belongs to is
    /// already in the list and the definition table.
    pub(crate) fn push_run(&mut self, run: GeometryRun) -> usize {
        let at = self.append_run(run);
        self.tables.index_runs(&self.raw);
        at
    }

    /// As [`push_run`](Self::push_run), for the definition `id` just added
    /// with a key that nothing else names.
    pub(crate) fn push_run_of(&mut self, id: DefinitionId, run: GeometryRun) {
        self.append_run(run);
        self.tables.own_last_run(id);
    }

    fn append_run(&mut self, run: GeometryRun) -> usize {
        debug_assert!(run.placed.is_empty() && run.images.is_empty());
        self.order_rows();
        self.tables.run_first.push_empty();
        self.tables.image_first.push_empty();
        self.raw.adding_definitions().geometry.push(run);
        self.raw.geometry.len().saturating_sub(1)
    }

    /// Remove runs whose placements and images were removed. For the removal of
    /// definitions, after they are out of the list, the links and the
    /// definition table.
    pub(crate) fn cut_runs(&mut self, runs: &Cut) {
        runs.list(&mut self.raw.geometry);
        self.count_runs();
        self.tables.index_runs(&self.raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Definition, Entities, HatchPattern, Transform};

    fn place(pid: u32) -> PlacedInstance {
        PlacedInstance {
            pid,
            defref: 1,
            transform: Transform::IDENTITY.0,
            ..Default::default()
        }
    }

    /// The run of D2 (which D1's placements name too), of D1, then the
    /// model's: one placement, two, one. Every row is named after its id,
    /// and the last has a hatch pattern.
    fn model() -> Model {
        let mut raw = RawModel::default();
        for (key, pids) in [(2, &[20][..]), (1, &[10, 11])] {
            raw.definitions.push(Definition {
                name: format!("D{key}"),
                map_index: Some(key),
                ..Default::default()
            });
            raw.geometry.push(GeometryRun {
                def_index: Some(key),
                placed: pids.iter().map(|&p| place(p)).collect(),
                ..Default::default()
            });
        }
        raw.definition_links = vec![(1, 1), (2, 0)];
        raw.geometry.push(GeometryRun {
            placed: vec![place(1)],
            ..Default::default()
        });
        let rows: Vec<Instance> = raw
            .geometry
            .iter()
            .flat_map(|r| &r.placed)
            .map(|p| Instance {
                name: Some(format!("n{}", p.pid)),
                ..row_of(&raw, p)
            })
            .collect();
        raw.instances = rows;
        raw.features.hatch_patterns = vec![HatchPattern::default()];
        raw.features.instance_hatch = vec![(3, 0)];
        Model::from_raw(raw)
    }

    /// Each container's placements: id, name, whether hatched.
    fn held(m: &Model) -> Vec<Vec<(u32, String, bool)>> {
        let definitions = m.definitions().map(Entities::Definition);
        std::iter::once(Entities::Root)
            .chain(definitions)
            .map(|within| {
                m.instances(within)
                    .map(|i| {
                        assert_eq!(m.entities_of(i.into()), Some(within));
                        let r = m.instance(i).unwrap();
                        (r.persistent_id(), r.name().into(), r.hatch().is_some())
                    })
                    .collect()
            })
            .collect()
    }

    fn entry(pid: u32, name: &str, hatched: bool) -> (u32, String, bool) {
        (pid, name.into(), hatched)
    }

    /// The model is coherent and a fresh wrap of it reads the same.
    #[track_caller]
    fn sound(m: &Model) {
        assert_eq!(m.raw.check_coherent(), Ok(()));
        assert_eq!(held(&Model::from_raw(m.as_raw().clone())), held(m));
    }

    fn all(m: &Model) -> Vec<InstanceId> {
        let definitions = m.definitions().map(Entities::Definition);
        std::iter::once(Entities::Root)
            .chain(definitions)
            .flat_map(|w| m.instances(w))
            .collect()
    }

    /// The run of a definition just added is found as a look at all runs
    /// finds it.
    #[test]
    fn the_run_of_a_new_definition_is_indexed_as_all_are() {
        let mut m = model();
        for name in ["A", "B"] {
            m.add_definition(name, crate::DefinitionKind::Group)
                .unwrap();
        }
        let first = m.definitions().next().unwrap();
        m.remove_definition(first).unwrap();
        m.add_definition("C", crate::DefinitionKind::Group).unwrap();
        let mut fresh = m.tables.clone();
        fresh.index_runs(&m.raw);
        assert_eq!(format!("{fresh:?}"), format!("{:?}", m.tables));
        sound(&m);
    }

    #[test]
    fn a_placement_added_before_others_leaves_them_their_rows() {
        let mut m = model();
        let before = all(&m);
        let id = m.push_placement(0, place(99));
        sound(&m);
        assert!(!before.contains(&id));
        assert_eq!(
            held(&m),
            [
                vec![entry(1, "n1", true)],
                vec![entry(20, "n20", false), entry(99, "", false)],
                vec![entry(10, "n10", false), entry(11, "n11", false)],
            ]
        );
        assert_eq!(all(&m), [before[0], before[1], id, before[2], before[3]]);
    }

    #[test]
    fn a_removed_placement_takes_its_row_and_handle() {
        let mut m = model();
        let before = all(&m);
        m.retain_placements(|_, _, p| p.pid != 10);
        sound(&m);
        assert!(m.instance(before[2]).is_none());
        assert_eq!(all(&m), [before[0], before[1], before[3]]);
        assert_eq!(m.raw.instances.len(), 3);
        assert_eq!(m.raw.features.instance_hatch, [(2, 0)]);
        m.retain_placements(|run, _, _| run != 2);
        sound(&m);
        assert!(m.raw.features.instance_hatch.is_empty());
    }

    fn remove_run(m: &mut Model, run: usize) {
        m.retain_placements(|r, _, _| r != run);
        m.cut_runs(&Cut::one(run));
    }

    #[test]
    fn a_moved_placement_keeps_its_handle_past_its_first_container() {
        let mut m = model();
        let moved = all(&m)[0];
        assert_eq!(m.entities_of(moved.into()), Some(Entities::Root));
        // Root to D2, then to D1, which is then removed with its run.
        for (to, pids) in [(0, [20, 1]), (1, [10, 11])] {
            assert_eq!(m.move_placement(moved, to), Some(()));
            sound(&m);
            assert_eq!(m.instance(moved).unwrap().name(), "n1");
            assert!(m.instance(moved).unwrap().hatch().is_some(), "{pids:?}");
        }
        assert_eq!(m.move_placement(moved, 2), Some(()));
        sound(&m);
        remove_run(&mut m, 1);
        assert_eq!(m.instance(moved).unwrap().name(), "n1");
        assert_eq!(m.entities_of(moved.into()), Some(Entities::Root));
        assert_eq!(all(&m).len(), 2);
        assert_eq!(m.walk(10).filter(|v| v.instance() == moved).count(), 1);
    }

    #[test]
    fn rows_out_of_run_order_are_put_in_it_once() {
        // A row for the second placement of D1 alone, by slot, with a
        // pattern, and a row of nothing.
        let mut raw = model().into_raw();
        raw.geometry[1].placed[1].slot = Some(7);
        let mut row = raw.instances[2].clone();
        row.slot = Some(7);
        let mut stray = raw.instances[0].clone();
        stray.pid = 555;
        raw.instances = vec![row, stray];
        raw.features.instance_hatch = vec![(0, 0), (9, 0)];
        let mut m = Model::from_raw(raw);
        let before = held(&m);
        m.order_rows();
        assert_eq!(held(&m), before);
        assert_eq!(m.raw.instances.len(), 5);
        assert_eq!(m.raw.instances[4].pid, 555);
        assert_eq!(m.raw.features.instance_hatch, [(2, 0)]);
        let first = all(&m)[0];
        assert_eq!(m.placement_row(first), Some(3));
        assert_eq!(held(&Model::from_raw(m.as_raw().clone())), before);
    }

    #[test]
    fn a_new_run_holds_placements_and_goes_with_them() {
        let mut m = model();
        let run = m.raw.geometry.len();
        m.raw.definitions.push(Definition {
            name: "D3".into(),
            map_index: Some(3),
            ..Default::default()
        });
        m.raw.definition_links.push((3, 2));
        m.tables.definitions.insert(2);
        let pushed = m.push_run(GeometryRun {
            def_index: Some(3),
            ..Default::default()
        });
        assert_eq!(pushed, run);
        let id = m.push_placement(run, place(30));
        sound(&m);
        let d3 = m.definitions().nth(2).unwrap();
        assert_eq!(m.entities_of(id.into()), Some(Entities::Definition(d3)));
        remove_run(&mut m, run);
        assert!(m.instance(id).is_none());
        assert_eq!(all(&m).len(), 4);
    }

    fn image(pid: u32) -> ImagePlacement {
        ImagePlacement {
            pid,
            defref: 9,
            transform: Transform::IDENTITY.0,
            hidden: false,
            layer: 0,
            casts_shadows: false,
            receives_shadows: true,
        }
    }

    /// The images of the model as the handles give them, by container.
    fn images(m: &Model) -> Vec<Vec<(ImageId, u32)>> {
        let definitions = m.definitions().map(Entities::Definition);
        std::iter::once(Entities::Root)
            .chain(definitions)
            .map(|within| {
                m.images(within)
                    .map(|i| {
                        assert_eq!(m.entities_of(i.into()), Some(within));
                        (i, m.image(i).unwrap().persistent_id())
                    })
                    .collect()
            })
            .collect()
    }

    /// Images added, moved and removed in several runs, one of which no
    /// container owns, against plain lists of the handles.
    #[test]
    fn an_image_keeps_its_handle_whatever_happens_to_the_others() {
        let mut raw = model().into_raw();
        raw.geometry.insert(
            1,
            GeometryRun {
                def_index: Some(77),
                images: vec![image(700), image(701)],
                ..Default::default()
            },
        );
        for (run, pids) in [(0, &[100, 101][..]), (2, &[102]), (3, &[103, 104, 105])] {
            raw.geometry[run].images = pids.iter().map(|&p| image(p)).collect();
        }
        let mut m = Model::from_raw(raw);
        // The runs of the model, of D2 and of D1.
        let runs = [3, 0, 2];
        let mut want = images(&m);
        assert_eq!(want.iter().map(Vec::len).collect::<Vec<_>>(), [3, 2, 1]);
        let mut gone = Vec::new();
        let mut state = 1u32;
        let mut next = |n: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as usize % n
        };
        for step in 0..600 {
            let (at, to) = (next(3), next(3));
            let held = want[at].len();
            match next(3) {
                0 => {
                    let pid = 1000 + step;
                    let id = m.push_image(runs[at], image(pid));
                    want[at].push((id, pid));
                }
                1 if held > 0 => {
                    let entry = want[at].remove(next(held));
                    assert_eq!(m.move_image_entry(entry.0, runs[to]), Some(()));
                    want[to].push(entry);
                }
                2 if held > 0 => {
                    let entry = want[at].remove(next(held));
                    m.remove_image(entry.0).unwrap();
                    gone.push(entry.0);
                }
                _ => {}
            }
            assert_eq!(images(&m), want, "step {step}");
        }
        assert!(gone.len() > 50);
        assert!(gone.iter().all(|&i| m.image(i).is_none()));
        assert_eq!(m.raw.geometry[1].images.len(), 2);

        // A definition goes with its images, and the others stay.
        for at in 0..3 {
            let id = m.push_image(runs[at], image(5000));
            want[at].push((id, 5000));
        }
        let first = m.definitions().next().unwrap();
        m.remove_definition(first).unwrap();
        let lost = want.remove(1);
        assert_eq!(images(&m), want);
        assert!(lost.iter().all(|&(i, _)| m.image(i).is_none()));
    }
}
