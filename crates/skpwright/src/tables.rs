//! The tables between the handles of a model and the positions in its raw
//! lists.
//!
//! A list of the model keeps a [`Table`] from the start. A list in a
//! container has none until something is removed from it: up to then a
//! handle's number is the position. A call that changes a raw list changes
//! its table with it.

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

use std::collections::HashMap;

use crate::handles::Container;
use crate::weld::Weld;
use crate::{DefinitionId, Entities, ImageId, InstanceId, LayerFolder, PlacedInstance, RawModel};

/// Position to handle number and back, for one list.
#[derive(Debug, Clone, Default)]
pub(crate) struct Table {
    /// The handle at each position.
    ids: Vec<u32>,
    /// By handle number, one more than the position; 0 for a removed one.
    /// Its length is the next handle number to issue.
    at: Vec<u32>,
}

impl Table {
    /// The table of a list of `len` entries none of which was removed.
    pub(crate) fn new(len: usize) -> Table {
        let len = number(len);
        Table {
            ids: (0..len).collect(),
            at: (1..=len).collect(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }

    /// The handle at `position`.
    pub(crate) fn id(&self, position: usize) -> Option<u32> {
        self.ids.get(position).copied()
    }

    /// The position of a handle; `None` for one removed or never issued.
    pub(crate) fn position(&self, id: u32) -> Option<usize> {
        (*self.at.get(id as usize)? as usize).checked_sub(1)
    }

    /// The number of handles issued so far.
    pub(crate) fn issued(&self) -> usize {
        self.at.len()
    }

    /// The handles in the order of the list.
    pub(crate) fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.ids.iter().copied()
    }

    /// An entry was put at `position` (at most `len`): its new handle.
    pub(crate) fn insert(&mut self, position: usize) -> u32 {
        let id = number(self.at.len());
        self.ids.insert(position, id);
        self.at.push(0);
        self.renumber(position);
        id
    }

    /// The entry at `position` was removed.
    pub(crate) fn remove(&mut self, position: usize) {
        let id = self.ids.remove(position);
        set(&mut self.at, id, 0);
        self.renumber(position);
    }

    /// The entries for whose position `keep` is false were removed, all at
    /// once and in one pass.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(usize) -> bool) {
        let (mut position, at) = (0usize, &mut self.at);
        self.ids.retain(|&id| {
            let kept = keep(position);
            position = position.saturating_add(1);
            if !kept {
                set(at, id, 0);
            }
            kept
        });
        self.renumber(0);
    }

    /// The entry at `from` was moved; `to` is its position afterwards. It
    /// keeps its handle.
    pub(crate) fn relocate(&mut self, from: usize, to: usize) {
        let id = self.ids.remove(from);
        self.ids.insert(to, id);
        self.renumber(from.min(to));
    }

    /// Entries changed places: the one now at `places[k]` was at `from[k]`.
    /// Each keeps its handle.
    // bound: `from` and `places` are positions of the list.
    #[allow(clippy::indexing_slicing)]
    pub(crate) fn rearrange(&mut self, places: &[usize], from: &[usize]) {
        let ids: Vec<u32> = from.iter().map(|&at| self.ids[at]).collect();
        for (&place, id) in places.iter().zip(ids) {
            self.ids[place] = id;
            set(&mut self.at, id, number(place).saturating_add(1));
        }
    }

    fn renumber(&mut self, from: usize) {
        for (position, &id) in self.ids.iter().enumerate().skip(from) {
            set(&mut self.at, id, number(position).saturating_add(1));
        }
    }
}

/// A position or a length of a list as a handle number.
// bound: a practical limit, not one the code enforces: a list of a model
// with 2^32 entries would need tens of gigabytes.
#[allow(clippy::cast_possible_truncation)]
fn number(n: usize) -> u32 {
    n as u32
}

/// Set the entry of a handle in [`Table::at`].
// bound: every handle of a table was issued by it, so is below the length
// of `at`.
#[allow(clippy::indexing_slicing)]
fn set(at: &mut [u32], id: u32, n: u32) {
    at[id as usize] = n;
}

/// The kinds of list a container holds whose entries never leave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Elem {
    Vertex,
    Edge,
    Face,
    Curve,
    SectionPlane,
    GuidePoint,
    Polyline,
}

/// The tables of the lists in containers that had a removal.
#[derive(Debug, Clone, Default)]
pub(crate) struct Elements(HashMap<(Container, Elem), Table>);

impl Elements {
    /// The handle number at `position` of a list that holds it.
    pub(crate) fn id(&self, within: Container, kind: Elem, position: usize) -> u32 {
        let table = self.0.get(&(within, kind));
        table
            .and_then(|t| t.id(position))
            .unwrap_or_else(|| number(position))
    }

    /// The position of handle number `n` in a list of `len` entries.
    pub(crate) fn position(
        &self,
        within: Container,
        kind: Elem,
        n: u32,
        len: usize,
    ) -> Option<usize> {
        match self.0.get(&(within, kind)) {
            Some(table) => table.position(n),
            None => Some(n as usize).filter(|&p| p < len),
        }
    }

    /// An entry was appended to a list; its handle number. `len` is the
    /// length of the list before.
    pub(crate) fn push(&mut self, within: Container, kind: Elem, len: usize) -> u32 {
        match self.0.get_mut(&(within, kind)) {
            Some(table) => table.insert(table.len()),
            None => number(len),
        }
    }

    /// A container is gone, and its lists with it.
    pub(crate) fn forget(&mut self, within: Container) {
        self.0.retain(|key, _| key.0 != within);
    }

    /// The table of a list of `len` entries, made for its first removal.
    /// The caller removes from it what it removes from the list.
    pub(crate) fn table(&mut self, within: Container, kind: Elem, len: usize) -> &mut Table {
        self.0
            .entry((within, kind))
            .or_insert_with(|| Table::new(len))
    }
}

/// The number of placements, or of images, in each run, as a Fenwick tree:
/// the place where a run starts, and a change to one run's number, cost the
/// logarithm of the number of runs, however many runs follow.
#[derive(Debug, Clone, Default)]
pub(crate) struct RunStarts {
    /// Entry `i - 1` is the sum over the runs from `i - (i & -i)` up to
    /// `i`, that one left out.
    tree: Vec<usize>,
}

impl RunStarts {
    // bound: a Fenwick walk stays from 1 to the length of the tree, and the
    // sums are of placements the model holds.
    #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
    pub(crate) fn new(counts: impl IntoIterator<Item = usize>) -> RunStarts {
        let mut tree: Vec<usize> = counts.into_iter().collect();
        for i in 1..=tree.len() {
            let up = i + i.isolate_lowest_one();
            if up <= tree.len() {
                tree[up - 1] += tree[i - 1];
            }
        }
        RunStarts { tree }
    }

    /// The number of placements in the runs before `run`, which may be the
    /// number of runs.
    // bound: a Fenwick walk stays from 1 to the length of the tree, and the
    // sums are of placements the model holds.
    #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
    fn before(&self, run: usize) -> usize {
        let (mut i, mut sum) = (run, 0);
        while i > 0 {
            sum += self.tree[i - 1];
            i &= i - 1;
        }
        sum
    }

    /// Where the run at `run` starts.
    pub(crate) fn first(&self, run: usize) -> usize {
        debug_assert!(run < self.tree.len());
        self.before(run)
    }

    /// As [`first`](Self::first); `None` for no run.
    pub(crate) fn get(&self, run: usize) -> Option<usize> {
        (run < self.tree.len()).then(|| self.before(run))
    }

    /// A placement was added to the run at `run`.
    // bound: a Fenwick walk stays from 1 to the length of the tree, and the
    // sums are of placements the model holds.
    #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
    pub(crate) fn add_one(&mut self, run: usize) {
        let mut i = run + 1;
        while i <= self.tree.len() {
            self.tree[i - 1] += 1;
            i += i.isolate_lowest_one();
        }
    }

    /// A placement was removed from the run at `run`.
    // bound: a Fenwick walk stays from 1 to the length of the tree, and the
    // sums are of placements the model holds.
    #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
    pub(crate) fn remove_one(&mut self, run: usize) {
        let mut i = run + 1;
        while i <= self.tree.len() {
            self.tree[i - 1] -= 1;
            i += i.isolate_lowest_one();
        }
    }

    /// An empty run was added at the end.
    // bound: a Fenwick walk stays from 1 to the length of the tree, and the
    // sums are of placements the model holds.
    #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
    pub(crate) fn push_empty(&mut self) {
        let i = self.tree.len() + 1;
        let sum = self.before(i - 1) - self.before(i & (i - 1));
        self.tree.push(sum);
    }

    /// The last run that starts at or before the place `at`: the empty ones
    /// share their start with the next. There is at least one run.
    // bound: a Fenwick walk stays from 1 to the length of the tree, and the
    // sums are of placements the model holds.
    #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
    pub(crate) fn run_at(&self, at: usize) -> usize {
        let (mut run, mut left) = (0, at);
        let mut step = self.tree.len().checked_ilog2().map_or(0, |b| 1 << b);
        while step > 0 {
            if run + step <= self.tree.len() && self.tree[run + step - 1] <= left {
                run += step;
                left -= self.tree[run - 1];
            }
            step >>= 1;
        }
        run.min(self.tree.len().saturating_sub(1))
    }
}

/// Every table of a model.
///
/// Placements are numbered over the runs in order: that number is a
/// placement's place, and `instances` maps it to the handle. Images are
/// numbered the same way, in `images`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tables {
    pub(crate) materials: Table,
    /// One entry for a model with no layer: its default layer.
    pub(crate) layers: Table,
    /// In the pre-order of the folder tree.
    pub(crate) folders: Table,
    pub(crate) definitions: Table,
    pub(crate) guides: Table,
    pub(crate) texts: Table,
    pub(crate) dimensions: Table,
    pub(crate) radial_dimensions: Table,
    pub(crate) scenes: Table,
    pub(crate) styles: Table,
    pub(crate) fonts: Table,
    pub(crate) watermarks: Table,
    pub(crate) classifications: Table,
    pub(crate) hatch_patterns: Table,
    pub(crate) environments: Table,
    pub(crate) snaps: Table,
    pub(crate) procedures: Table,
    pub(crate) elements: Elements,
    /// The persistent ids in use, counted when first needed; see `ids.rs`.
    pub(crate) pids: Option<crate::ids::Pids>,
    /// The slots named without a link, collected when a slot is first
    /// needed; see `edit.rs`.
    pub(crate) unlinked: Option<[std::collections::HashSet<u16>; 2]>,
    /// What the edit calls look up; see `edit.rs`.
    pub(crate) lookups: crate::edit::Lookups,
    /// The greatest definition key anything names, found when a definition
    /// is first added; `None` again once anything that names one goes.
    pub(crate) greatest_key: Option<u32>,
    /// By container, where the vertices and edges of its mesh are, once a
    /// call needed that; see `weld.rs`.
    pub(crate) welds: HashMap<Container, Weld>,
    /// The handles of the placements of every run, in run order.
    pub(crate) instances: Table,
    /// The handles of the images of every run, in run order.
    pub(crate) images: Table,
    /// By raw run position, the container that owns the run.
    run_owner: Vec<Option<Entities>>,
    /// The position in `RawModel::geometry` of the model's own run.
    root_run: Option<usize>,
    /// By definition handle number, the position of its run.
    definition_runs: Vec<Option<usize>>,
    /// By raw run position, the number of placements in the runs before it.
    pub(crate) run_first: RunStarts,
    /// As `run_first`, for the images.
    pub(crate) image_first: RunStarts,
    /// `None` once row `k` of `RawModel::instances` is the row of placement
    /// `k`, for every placement, rows of none following; a new or a changed
    /// list of placements requires that. Else, by placement, the position
    /// of its row.
    pub(crate) rows: Option<Vec<Option<usize>>>,
    /// A change is under way after which carried values are given new
    /// fingerprints; see `Model::carry`.
    pub(crate) carrying: bool,
    /// A change is under way after which the uses kept for loops are given
    /// the new ids; see `Model::carry_loops`.
    pub(crate) holding_loops: bool,
}

impl Tables {
    /// The number of rows [`of`](Self::of) tables.
    pub(crate) fn rows_of(m: &RawModel) -> usize {
        let f = &m.features;
        let lists = [
            m.materials.len(),
            m.layers.len(),
            folders(&f.layer_folders).len(),
            m.definitions.len(),
            m.definition_links.len(),
            m.guides.len(),
            m.texts.len(),
            m.dimensions.len(),
            m.radial_dimensions.len(),
            m.scenes.len(),
            m.styles.len(),
            m.fonts.len(),
            m.watermarks.len(),
            m.classifications.len(),
            f.hatch_patterns.len(),
            f.environments.len(),
            f.snaps.len(),
            f.procedures.len(),
            m.geometry.len(),
            m.instances.len(),
        ];
        let placed = m.geometry.iter().map(|r| r.placed.len());
        lists
            .into_iter()
            .chain(placed)
            .fold(0, usize::saturating_add)
    }

    pub(crate) fn of(m: &RawModel) -> Tables {
        let f = &m.features;
        let mut tables = Tables {
            unlinked: None,
            materials: Table::new(m.materials.len()),
            layers: Table::new(m.layers.len().max(1)),
            folders: Table::new(folders(&f.layer_folders).len()),
            definitions: Table::new(m.definitions.len()),
            guides: Table::new(m.guides.len()),
            texts: Table::new(m.texts.len()),
            dimensions: Table::new(m.dimensions.len()),
            radial_dimensions: Table::new(m.radial_dimensions.len()),
            scenes: Table::new(m.scenes.len()),
            styles: Table::new(m.styles.len()),
            fonts: Table::new(m.fonts.len()),
            watermarks: Table::new(m.watermarks.len()),
            classifications: Table::new(m.classifications.len()),
            hatch_patterns: Table::new(f.hatch_patterns.len()),
            environments: Table::new(f.environments.len()),
            snaps: Table::new(f.snaps.len()),
            procedures: Table::new(f.procedures.len()),
            elements: Elements::default(),
            pids: None,
            lookups: Default::default(),
            greatest_key: None,
            welds: HashMap::new(),
            instances: Table::default(),
            images: Table::new(m.geometry.iter().map(|r| r.images.len()).sum()),
            root_run: None,
            definition_runs: Vec::new(),
            run_owner: Vec::new(),
            run_first: RunStarts::default(),
            image_first: RunStarts::new(m.geometry.iter().map(|r| r.images.len())),
            rows: None,
            carrying: false,
            holding_loops: false,
        };
        tables.index_runs(m);
        tables.run_first = RunStarts::new(m.geometry.iter().map(|r| r.placed.len()));
        let placed = m.geometry.iter().map(|r| r.placed.len()).sum();
        tables.instances = Table::new(placed);
        tables.join_rows(m);
        tables
    }

    /// Find each container's run again, after a change to the run list or
    /// the definition list. A definition with a map index owns the run of
    /// that index; one without owns the run a definition link keys to it.
    /// A run that names no definition and a second run for one container
    /// are left out. The rows and `run_first` are not touched.
    pub(crate) fn index_runs(&mut self, m: &RawModel) {
        let mut first_run = HashMap::new();
        self.root_run = None;
        for (i, run) in m.geometry.iter().enumerate() {
            match run.def_index {
                None => {
                    self.root_run.get_or_insert(i);
                }
                Some(key) => {
                    first_run.entry(key).or_insert(i);
                }
            }
        }
        self.definition_runs = vec![None; self.definitions.at.len()];
        self.run_owner = vec![None; m.geometry.len()];
        if let Some(owner) = self.root_run.and_then(|r| self.run_owner.get_mut(r)) {
            *owner = Some(Entities::Root);
        }
        let mapped = m.definitions.iter().enumerate();
        let mapped = mapped.filter_map(|(k, d)| Some((d.map_index?, k)));
        let linked = m.definition_links.iter().filter_map(|&(key, k)| {
            let unmapped = m.definitions.get(k)?.map_index.is_none();
            unmapped.then_some((key as usize, k))
        });
        for (key, position) in mapped.chain(linked) {
            let (Some(id), Some(&r)) = (self.definitions.id(position), first_run.get(&key)) else {
                continue;
            };
            let run = self.definition_runs.get_mut(id as usize);
            let (Some(run), Some(owner)) = (run, self.run_owner.get_mut(r)) else {
                continue;
            };
            if run.is_none() && owner.is_none() {
                *run = Some(r);
                *owner = Some(Entities::Definition(DefinitionId(id)));
            }
        }
    }

    /// The last run was added for a definition just added, whose key nothing
    /// else names: what [`index_runs`](Self::index_runs) would find.
    pub(crate) fn own_last_run(&mut self, id: DefinitionId) {
        let run = self.run_owner.len();
        self.run_owner.push(Some(Entities::Definition(id)));
        self.definition_runs.resize(self.definitions.at.len(), None);
        if let Some(own) = self.definition_runs.get_mut(id.0 as usize) {
            *own = Some(run);
        }
    }

    /// Join each row of `instances` to its placement, once, as the model is
    /// wrapped: by store-map slot where both have one, else by position in
    /// run order, and only when the persistent ids agree. A row or a
    /// placement left over stays unjoined.
    fn join_rows(&mut self, m: &RawModel) {
        let placed: Vec<&PlacedInstance> = m.geometry.iter().flat_map(|r| &r.placed).collect();
        let mut by_slot = HashMap::new();
        for (position, p) in placed.iter().enumerate() {
            if let Some(slot) = p.slot {
                by_slot.entry(slot).or_insert(position);
            }
        }
        let mut rows = vec![None; placed.len()];
        for (row, instance) in m.instances.iter().enumerate() {
            let position = instance
                .slot
                .and_then(|s| by_slot.get(&s).copied())
                .or_else(|| {
                    let p = placed.get(row)?;
                    (instance.slot.is_none() || p.slot.is_none()).then_some(row)
                });
            let agrees = |&j: &usize| placed.get(j).is_some_and(|p| p.pid == instance.pid);
            if let Some(joined) = position.filter(agrees).and_then(|j| rows.get_mut(j)) {
                joined.get_or_insert(row);
            }
        }
        let ordered = rows.iter().enumerate().all(|(j, &row)| row == Some(j));
        self.rows = (!ordered).then_some(rows);
    }

    /// The position in `RawModel::instances` of the row joined to the
    /// placement at `position` of the run at `run`.
    pub(crate) fn row(&self, run: usize, position: usize) -> Option<usize> {
        let at = self.run_first.get(run)?.checked_add(position)?;
        match &self.rows {
            None => Some(at),
            Some(rows) => *rows.get(at)?,
        }
    }

    /// The handle of the placement at `position` of the run at `run`, which
    /// holds it.
    pub(crate) fn instance_at(&self, run: usize, position: usize) -> InstanceId {
        let first = self.run_first.get(run).unwrap_or(0);
        InstanceId(
            self.instances
                .id(first.saturating_add(position))
                .unwrap_or(u32::MAX),
        )
    }

    /// Where the placement of a handle is: its run, its position in it and
    /// the container that owns the run. `None` for a removed placement and
    /// for one in a run no container owns.
    pub(crate) fn placement(&self, id: InstanceId) -> Option<(usize, usize, Entities)> {
        self.held(&self.run_first, self.instances.position(id.0)?)
    }

    /// The handle of the image at `position` of the run at `run`, which
    /// holds it.
    pub(crate) fn image_at(&self, run: usize, position: usize) -> ImageId {
        let first = self.image_first.get(run).unwrap_or(0);
        ImageId(
            self.images
                .id(first.saturating_add(position))
                .unwrap_or(u32::MAX),
        )
    }

    /// As [`placement`](Self::placement), for an image.
    pub(crate) fn image(&self, id: ImageId) -> Option<(usize, usize, Entities)> {
        self.held(&self.image_first, self.images.position(id.0)?)
    }

    /// The run of a place, the position in it and the container that owns
    /// the run, if one does.
    fn held(&self, starts: &RunStarts, at: usize) -> Option<(usize, usize, Entities)> {
        let run = starts.run_at(at);
        Some((run, at.checked_sub(starts.first(run))?, self.owner(run)?))
    }

    /// The container that owns the run at `run`.
    pub(crate) fn owner(&self, run: usize) -> Option<Entities> {
        *self.run_owner.get(run)?
    }

    /// The position in `RawModel::geometry` of a container's run.
    pub(crate) fn run(&self, within: Entities) -> Option<usize> {
        match within {
            Entities::Root => self.root_run,
            Entities::Definition(DefinitionId(d)) => *self.definition_runs.get(d as usize)?,
        }
    }
}

/// The folder tree in pre-order, each folder with the position of the
/// folder that holds it.
pub(crate) fn folders(top: &[LayerFolder]) -> Vec<(Option<usize>, &LayerFolder)> {
    let mut out = Vec::new();
    let mut open: Vec<(Option<usize>, &LayerFolder)> =
        top.iter().rev().map(|f| (None, f)).collect();
    while let Some((parent, folder)) = open.pop() {
        let at = out.len();
        out.push((parent, folder));
        open.extend(folder.folders.iter().rev().map(|f| (Some(at), f)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(t: &Table) -> Vec<u32> {
        t.ids().collect()
    }

    /// Every answer is that of a plain list of counts summed from the start.
    #[test]
    fn run_starts_answer_as_a_prefix_sum() {
        let mut state = 1u64;
        let mut next = |n: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as usize % n
        };
        for len in [0, 1, 2, 7, 8, 9, 33] {
            let mut counts: Vec<usize> = (0..len).map(|_| next(3)).collect();
            let mut starts = RunStarts::new(counts.iter().copied());
            for _ in 0..400 {
                match next(4) {
                    0 => {
                        counts.push(0);
                        starts.push_empty();
                    }
                    1 | 2 if !counts.is_empty() => {
                        let run = next(counts.len());
                        counts[run] += 1;
                        starts.add_one(run);
                    }
                    3 if !counts.is_empty() => {
                        let run = next(counts.len());
                        if counts[run] > 0 {
                            counts[run] -= 1;
                            starts.remove_one(run);
                        }
                    }
                    _ => {}
                }
                let firsts: Vec<usize> = (0..counts.len())
                    .map(|r| counts[..r].iter().sum())
                    .collect();
                for (run, &first) in firsts.iter().enumerate() {
                    assert_eq!(starts.first(run), first, "{counts:?}");
                    assert_eq!(starts.get(run), Some(first), "{counts:?}");
                }
                assert_eq!(starts.get(counts.len()), None);
                if !counts.is_empty() {
                    for at in 0..counts.iter().sum::<usize>() + 2 {
                        let want = firsts.partition_point(|&f| f <= at) - 1;
                        assert_eq!(starts.run_at(at), want, "{at} in {counts:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_removed_handle_is_not_issued_again() {
        let mut t = Table::new(3);
        t.remove(2);
        assert_eq!(t.insert(2), 3);
        assert_eq!(ids(&t), [0, 1, 3]);
        assert_eq!(t.position(2), None);
        assert_eq!(t.insert(1), 4);
        assert_eq!(ids(&t), [0, 4, 1, 3]);
        assert_eq!(t.position(1), Some(2));
        t.retain(|p| p % 2 == 1);
        assert_eq!(ids(&t), [4, 3]);
        assert_eq!((t.position(0), t.position(3)), (None, Some(1)));
        assert_eq!(t.position(99), None);
    }

    #[test]
    fn a_list_has_no_table_until_a_removal() {
        let (mut e, root) = (Elements::default(), Container::of(Entities::Root));
        assert_eq!(e.push(root, Elem::Face, 2), 2);
        assert_eq!(e.position(root, Elem::Face, 2, 3), Some(2));
        assert_eq!(e.position(root, Elem::Face, 3, 3), None);
        assert!(e.0.is_empty());
        e.table(root, Elem::Face, 3).remove(1);
        assert_eq!(e.position(root, Elem::Face, 2, 2), Some(1));
        assert_eq!(e.position(root, Elem::Face, 1, 2), None);
        assert_eq!(e.push(root, Elem::Face, 2), 3);
        assert_eq!(e.id(root, Elem::Face, 2), 3);
    }
}
