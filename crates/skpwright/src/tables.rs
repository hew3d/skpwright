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

use std::collections::{HashMap, HashSet};

use crate::budget::Budget;
use crate::handles::Container;
use crate::weld::Weld;
use crate::{
    Definition, DefinitionId, Diagnostic, Entities, Error, GeometryRun, ImageId, Instance,
    InstanceId, LayerFolder, MeshEdge, MeshFace, PlacedInstance, RawModel, Topology, Transform,
};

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
        let owners = RunOwners::of(m, &self.definitions);
        self.root_run = owners.root;
        self.definition_runs = owners.definitions;
        self.run_owner = owners.runs;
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

/// Which container owns each geometry run, by the rules of
/// [`Tables::index_runs`].
struct RunOwners {
    /// The run of the model root.
    root: Option<usize>,
    /// By definition handle number, the definition's run.
    definitions: Vec<Option<usize>>,
    /// By run, its owner.
    runs: Vec<Option<Entities>>,
}

impl RunOwners {
    fn of(m: &RawModel, ids: &Table) -> RunOwners {
        let mut root = None;
        let mut first_run = HashMap::new();
        for (i, run) in m.geometry.iter().enumerate() {
            match run.def_index {
                None => {
                    root.get_or_insert(i);
                }
                Some(key) => {
                    first_run.entry(key).or_insert(i);
                }
            }
        }
        let mut definitions = vec![None; ids.at.len()];
        let mut runs = vec![None; m.geometry.len()];
        if let Some(owner) = root.and_then(|r| runs.get_mut(r)) {
            *owner = Some(Entities::Root);
        }
        let mapped = m.definitions.iter().enumerate();
        let mapped = mapped.filter_map(|(k, d)| Some((d.map_index?, k)));
        let linked = m.definition_links.iter().filter_map(|&(key, k)| {
            let unmapped = m.definitions.get(k)?.map_index.is_none();
            unmapped.then_some((key as usize, k))
        });
        for (key, position) in mapped.chain(linked) {
            let (Some(id), Some(&r)) = (ids.id(position), first_run.get(&key)) else {
                continue;
            };
            let run = definitions.get_mut(id as usize);
            let (Some(run), Some(owner)) = (run, runs.get_mut(r)) else {
                continue;
            };
            if run.is_none() && owner.is_none() {
                *run = Some(r);
                *owner = Some(Entities::Definition(DefinitionId(id)));
            }
        }
        RunOwners {
            root,
            definitions,
            runs,
        }
    }
}

/// The kind of the diagnostic of [`place_unowned`].
pub(crate) const PLACED_BY_READER: &str = "geometry with no owner, placed by the reader";

/// The last step of a byte-scan read into a [`Model`](crate::Model): give every run that holds vertices,
/// edges or faces an owner, and record one `Skipped` for those runs, placed
/// at the first of them and as long as all of them. A run without a key
/// joins the model's own run. A keyed run gets a definition, with its key
/// where that is free, placed once in the model at identity unless the file
/// already names the key.
pub(crate) fn place_unowned(m: &mut RawModel, budget: &Budget) -> Result<(), Error> {
    let entries = m.geometry.len().saturating_add(m.definitions.len());
    budget.charge(entries)?;
    // The owners, the definition table and the map of first runs.
    budget.reserve_of::<[usize; 8]>(entries)?;
    let owners = RunOwners::of(m, &Table::new(m.definitions.len()));
    let mut keyless = Vec::new();
    let mut keyed = Vec::new();
    let mut total: Option<(usize, usize)> = None;
    for (i, (run, owner)) in m.geometry.iter().zip(&owners.runs).enumerate() {
        let mesh = &run.mesh;
        let empty = mesh.vertices.is_empty() && mesh.edges.is_empty() && mesh.faces.is_empty();
        if owner.is_some() || empty {
            continue;
        }
        match run.def_index {
            None => keyless.push(i),
            Some(key) => keyed.push((i, key)),
        }
        let (at, bytes) = total.unwrap_or((run.start, 0));
        total = Some((at, bytes.saturating_add(run.end.saturating_sub(run.start))));
    }
    let Some((at, bytes)) = total else {
        return Ok(());
    };
    if let Some(root) = owners.root {
        for i in keyless {
            join_run(m, root, i, budget)?;
        }
    }
    if !keyed.is_empty() {
        define_runs(m, owners.root, &keyed, budget)?;
    }
    budget.reserve(size_of::<Diagnostic>().saturating_add(PLACED_BY_READER.len()))?;
    m.diagnostics.push(Diagnostic::Skipped {
        class: PLACED_BY_READER.into(),
        at,
        bytes,
    });
    Ok(())
}

/// Move what the run at `from` holds into the run at `into`, which comes
/// before it. The emptied run keeps its place and its span. A run that would
/// pass the last vertex index is left as it is.
fn join_run(m: &mut RawModel, into: usize, from: usize, budget: &Budget) -> Result<(), Error> {
    let Some((head, tail)) = m.geometry.split_at_mut_checked(from) else {
        return Ok(());
    };
    let (Some(into), Some(from)) = (head.get_mut(into), tail.first_mut()) else {
        return Ok(());
    };
    let (held, mesh) = (&mut into.mesh, &from.mesh);
    let vertices = held.vertices.len().saturating_add(mesh.vertices.len());
    let Ok(offset) = u32::try_from(held.vertices.len()) else {
        return Ok(());
    };
    if u32::try_from(vertices).is_err() {
        return Ok(());
    }
    let (edges, faces) = (mesh.edges.len(), mesh.faces.len());
    let placed = from.placed.len();
    budget.charge(
        (mesh.vertices.len())
            .saturating_add(edges)
            .saturating_add(faces)
            .saturating_add(placed),
    )?;
    budget.reserve_of::<([f64; 3], [f64; 3], u32)>(mesh.vertices.len())?;
    budget.reserve_of::<MeshEdge>(edges)?;
    budget.reserve_of::<MeshFace>(faces)?;
    budget.reserve_of::<PlacedInstance>(placed)?;

    let mut mesh = std::mem::take(&mut from.mesh);
    held.vertex_pids.append(&mut mesh.vertex_pids);
    held.vertices_in.append(&mut mesh.vertices_in);
    held.vertices.append(&mut mesh.vertices);
    let moved = |v: &mut u32| *v = v.saturating_add(offset);
    held.edges.extend(mesh.edges.into_iter().map(|mut e| {
        moved(&mut e.v0);
        moved(&mut e.v1);
        // The byte scan keeps no curves.
        e.curve = None;
        e
    }));
    held.faces.extend(mesh.faces.into_iter().map(|mut f| {
        f.outer.iter_mut().for_each(moved);
        f.holes.iter_mut().flatten().for_each(moved);
        f
    }));
    into.placed.append(&mut from.placed);
    add_counts(&mut into.topology, std::mem::take(&mut from.topology));
    Ok(())
}

/// Add the counts of `more` to those of `t`.
fn add_counts(t: &mut Topology, more: Topology) {
    // Every field by name, so that a new count is not left out.
    let Topology {
        vertices,
        edges,
        faces,
        loops,
        edge_uses,
        curves,
        dimensions,
        texts,
        section_planes,
        images_placed,
        construction_points,
        radial_dimensions,
        polylines,
    } = more;
    for (sum, n) in [
        (&mut t.vertices, vertices),
        (&mut t.edges, edges),
        (&mut t.faces, faces),
        (&mut t.loops, loops),
        (&mut t.edge_uses, edge_uses),
        (&mut t.curves, curves),
        (&mut t.dimensions, dimensions),
        (&mut t.texts, texts),
        (&mut t.section_planes, section_planes),
        (&mut t.images_placed, images_placed),
        (&mut t.construction_points, construction_points),
        (&mut t.radial_dimensions, radial_dimensions),
        (&mut t.polylines, polylines),
    ] {
        *sum = sum.saturating_add(n);
    }
}

/// A definition for each of the `keyed` runs, `(position, key)` in run
/// order, and its placement in the model where nothing names its key.
fn define_runs(
    m: &mut RawModel,
    root: Option<usize>,
    keyed: &[(usize, usize)],
    budget: &Budget,
) -> Result<(), Error> {
    let placements: usize = m.geometry.iter().map(|r| r.placed.len()).sum();
    let named_entries = placements.saturating_add(m.instances.len());
    let entries = named_entries
        .saturating_add(m.geometry.len())
        .saturating_add(m.definitions.len())
        .saturating_add(m.definition_links.len());
    budget.charge(entries)?;
    // The sets of keys and names, and the ids in use.
    budget.reserve_of::<[usize; 8]>(entries)?;
    // The keys that a placement or an instance row names.
    let named: HashSet<u32> = (m.geometry.iter().flat_map(|r| &r.placed))
        .map(|p| p.defref)
        .chain(m.instances.iter().map(|i| i.defref))
        .collect();
    let narrow = |key: usize| u32::try_from(key).ok();
    let mut linked: HashSet<u32> = (m.definition_links.iter().map(|l| l.0))
        .chain((m.definitions.iter()).filter_map(|d| narrow(d.map_index?)))
        .collect();
    let mut first_run = HashMap::new();
    for (i, run) in m.geometry.iter().enumerate() {
        if let Some(key) = run.def_index {
            first_run.entry(key).or_insert(i);
        }
    }
    let used: HashSet<u32> = (linked.iter().chain(&named).copied())
        .chain(first_run.keys().filter_map(|&key| narrow(key)))
        .collect();
    let mut fresh = used.iter().max().map_or(1, |&k| k.saturating_add(1)).max(1);
    let names: HashSet<String> = m.definitions.iter().map(|d| d.name.clone()).collect();
    let mut number = 1usize;
    // New persistent ids count on from the greatest. Where that leaves no
    // room, they are the free ones from the first.
    let greatest = m.max_pid();
    let room = (u32::try_from(keyed.len()).ok())
        .and_then(|n| greatest.checked_add(n))
        .is_some_and(|last| last < u32::MAX);
    let held: HashSet<u32> = if room {
        HashSet::new()
    } else {
        let ids = m.all_pids().count();
        budget.charge(ids)?;
        budget.reserve_of::<[u32; 4]>(ids)?;
        m.all_pids().collect()
    };
    let mut pid = if room { greatest } else { 0 };
    let root = root.unwrap_or_else(|| {
        m.geometry.push(GeometryRun::default());
        m.geometry.len().saturating_sub(1)
    });
    for &(i, own) in keyed {
        let free = narrow(own)
            .filter(|k| *k != 0 && !linked.contains(k) && first_run.get(&own) == Some(&i));
        let key = free.unwrap_or_else(|| {
            // Past the last key, the search goes on from the first.
            while used.contains(&fresh) || linked.contains(&fresh) {
                fresh = fresh.wrapping_add(1).max(1);
            }
            fresh
        });
        linked.insert(key);
        let mut name = format!("Component#{number}");
        while names.contains(&name) {
            number = number.saturating_add(1);
            name = format!("Component#{number}");
        }
        number = number.saturating_add(1);
        budget.copy(name.len().saturating_mul(2))?;
        budget.reserve_of::<(Definition, (u32, usize), PlacedInstance, Instance)>(1)?;
        if let Some(run) = m.geometry.get_mut(i) {
            run.def_index = Some(key as usize);
        }
        m.definition_links.push((key, m.definitions.len()));
        m.definitions.push(Definition {
            name: name.clone(),
            map_index: Some(key as usize),
            ..Default::default()
        });
        if named.contains(&key) {
            continue;
        }
        // Unlike every other id, so that no row of the scan joins it.
        pid = pid.saturating_add(1);
        while held.contains(&pid) {
            pid = pid.saturating_add(1);
        }
        let transform = Transform::IDENTITY.0;
        if let Some(run) = m.geometry.get_mut(root) {
            run.placed.push(PlacedInstance {
                pid,
                defref: key,
                transform,
                ..Default::default()
            });
        }
        // The row by which `scene` finds a top-level placement: no run's
        // span holds offset 0.
        m.instances.push(Instance {
            pid,
            definition: Some(name),
            defref: key,
            offset: 0,
            translation_m: [0.0; 3],
            transform,
            material: None,
            name: None,
            is_group: None,
            hidden: None,
            layer: None,
            slot: None,
            guid: String::new(),
            casts_shadows: None,
            receives_shadows: None,
            locked: None,
        });
    }
    // Once, so that the work of linking does not grow with the square.
    m.definition_links.sort_unstable();
    Ok(())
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
    use crate::Topology;

    /// A run of the byte scan of one vertex with the persistent id `pid`.
    fn run_of(def_index: Option<usize>, pid: u32) -> GeometryRun {
        let mut run = GeometryRun {
            def_index,
            ..Default::default()
        };
        run.mesh.vertices.push([0.0; 3]);
        run.mesh.vertex_pids.push(pid);
        run
    }

    fn scan_of(runs: Vec<GeometryRun>) -> RawModel {
        let mut m = crate::Model::new().into_raw();
        m.geometry = runs;
        m
    }

    /// The work of placing is linear in what there is to place.
    #[test]
    fn joining_many_runs_takes_linear_work() {
        const RUNS: usize = 2_000;
        let mut m = scan_of((0..=RUNS).map(|_| run_of(None, 0)).collect());
        let budget = Budget::unlimited();
        place_unowned(&mut m, &budget).unwrap();
        assert_eq!(m.geometry[0].mesh.vertices.len(), RUNS + 1);
        let work = budget.used().0;
        assert!(work <= 16 * RUNS as u64, "{work} units for {RUNS} runs");
    }

    /// A run that joins the model's brings its counts, of what the scan
    /// counts and does not decode too.
    #[test]
    fn a_run_that_joins_keeps_its_counts() {
        let counted = Topology {
            vertices: 1,
            edges: 2,
            faces: 3,
            loops: 4,
            edge_uses: 5,
            curves: 6,
            dimensions: 7,
            texts: 8,
            section_planes: 9,
            images_placed: 10,
            construction_points: 11,
            radial_dimensions: 12,
            polylines: 13,
        };
        let mut runs = vec![run_of(None, 0), run_of(None, 0)];
        runs[1].topology = counted.clone();
        let mut m = scan_of(runs);
        place_unowned(&mut m, &Budget::unlimited()).unwrap();
        let joined = format!("{:?}", m.geometry[0].topology);
        assert_eq!(joined, format!("{counted:?}"));
    }

    /// Three runs of keys no definition has, in a model that holds the
    /// persistent ids 1 and `greatest`: each gets a placement with an id no
    /// other entity has, and the links stay sorted by key.
    fn assert_made_pids_are_free(greatest: u32) {
        let mut m = scan_of(vec![
            run_of(None, greatest),
            run_of(Some(30), 1),
            run_of(Some(20), 0),
            run_of(Some(10), 0),
        ]);
        let held: HashSet<u32> = m.entity_pids().collect();
        place_unowned(&mut m, &Budget::unlimited()).unwrap();
        let made: Vec<u32> = m.geometry[0].placed.iter().map(|p| p.pid).collect();
        assert_eq!(made.len(), 3);
        let distinct: HashSet<u32> = made.iter().copied().collect();
        assert_eq!(distinct.len(), 3, "{made:?}");
        assert!(
            made.iter().all(|p| *p != 0 && !held.contains(p)),
            "{made:?} against {held:?}"
        );
        assert!(m.definition_links.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn a_made_pid_is_free_below_the_greatest() {
        assert_made_pids_are_free(u32::MAX - 1);
    }

    #[test]
    fn a_made_pid_is_free_at_the_greatest() {
        assert_made_pids_are_free(u32::MAX);
    }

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
