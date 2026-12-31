//! A container's entity list in the order read, and the first and last edge
//! each curve names: state both containers hold that the model has no field
//! for. The stream's `entities` list and the 2021+ container's `0x138e` are
//! the same list; the curve ends are `0x4a3b` and `0x4a3c` (§16.4).
//!
//! Both are keyed by places in the model's lists, never by persistent id, so
//! they survive an id change and follow a removal. Neither has a
//! fingerprint or a note: a writer lists the entities read in the order
//! read, then the others in its own order, and names a curve's stored ends
//! while both are its members.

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

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use crate::pack::{pack_arc, pack_enum, pack_struct};
use crate::remove::Removal;
use crate::{Owner, RawModel};

/// An entity of a container's list, by its place in the model's lists: the
/// run's own lists, or the model's for guides, texts, dimensions and snaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Listed {
    Edge(usize),
    Face(usize),
    /// Into the run's `placed`: components and groups.
    Instance(usize),
    Image(usize),
    Guide(usize),
    GuidePoint(usize),
    Polyline(usize),
    Section(usize),
    Text(usize),
    Dimension(usize),
    Radial(usize),
    /// Into `features.snaps`.
    Snap(usize),
}

impl Listed {
    /// The entity `owner` names, when it is one a list of the run at `run`
    /// can hold.
    pub(crate) fn of(owner: Owner, run: usize) -> Option<Listed> {
        let here = |r: usize, l: Listed| (r == run).then_some(l);
        match owner {
            Owner::Edge(r, i) => here(r, Listed::Edge(i)),
            Owner::Face(r, i) => here(r, Listed::Face(i)),
            Owner::Instance(r, i) => here(r, Listed::Instance(i)),
            Owner::Image(r, i) => here(r, Listed::Image(i)),
            Owner::GuidePoint(r, i) => here(r, Listed::GuidePoint(i)),
            Owner::Polyline(r, i) => here(r, Listed::Polyline(i)),
            Owner::SectionPlane(r, i) => here(r, Listed::Section(i)),
            Owner::Guide(i) => Some(Listed::Guide(i)),
            Owner::Text(i) => Some(Listed::Text(i)),
            Owner::Dimension(i) => Some(Listed::Dimension(i)),
            Owner::RadialDimension(i) => Some(Listed::Radial(i)),
            _ => None,
        }
    }

    /// The owner this names in a list of the run at `run`; `None` for a
    /// snap, which no owner names.
    fn owner(self, run: usize) -> Option<Owner> {
        Some(match self {
            Listed::Edge(i) => Owner::Edge(run, i),
            Listed::Face(i) => Owner::Face(run, i),
            Listed::Instance(i) => Owner::Instance(run, i),
            Listed::Image(i) => Owner::Image(run, i),
            Listed::GuidePoint(i) => Owner::GuidePoint(run, i),
            Listed::Polyline(i) => Owner::Polyline(run, i),
            Listed::Section(i) => Owner::SectionPlane(run, i),
            Listed::Guide(i) => Owner::Guide(i),
            Listed::Text(i) => Owner::Text(i),
            Listed::Dimension(i) => Owner::Dimension(i),
            Listed::Radial(i) => Owner::RadialDimension(i),
            Listed::Snap(_) => return None,
        })
    }

    /// Whether the model holds the entity, in the run at `run`.
    fn held(self, model: &RawModel, run: &crate::GeometryRun) -> bool {
        let within = |i: usize, len: usize| i < len;
        match self {
            Listed::Edge(i) => within(i, run.mesh.edges.len()),
            Listed::Face(i) => within(i, run.mesh.faces.len()),
            Listed::Instance(i) => within(i, run.placed.len()),
            Listed::Image(i) => within(i, run.images.len()),
            Listed::GuidePoint(i) => within(i, run.guide_points.len()),
            Listed::Polyline(i) => within(i, run.polylines.len()),
            Listed::Section(i) => within(i, run.sections.len()),
            Listed::Guide(i) => within(i, model.guides.len()),
            Listed::Text(i) => within(i, model.texts.len()),
            Listed::Dimension(i) => within(i, model.dimensions.len()),
            Listed::Radial(i) => within(i, model.radial_dimensions.len()),
            Listed::Snap(i) => within(i, model.features.snaps.len()),
        }
    }
}

/// The ends a record names for a curve, and the number of edges it had.
type StoredEnds = ([usize; 2], usize);

/// The entity lists and curve ends as read, shared by the copies a writer
/// takes.
#[derive(Debug, Clone, Default)]
pub(crate) struct EntityOrder {
    /// Each run's list, by the run's place in `geometry`.
    lists: Arc<BTreeMap<usize, Vec<Listed>>>,
    /// The first and last edge of each curve, as places in its run's
    /// edges, by the run's place and the curve's, and the number of edges
    /// the curve had when read.
    curve_ends: Arc<BTreeMap<(usize, usize), StoredEnds>>,
    /// The two edges each curve of a release before 4 points to, keyed as
    /// `curve_ends`. The order a getter gives follows them, and the 2021+
    /// writer names them, where the first can start the curve.
    pointer_ends: Arc<BTreeMap<(usize, usize), [usize; 2]>>,
    /// The curves an edit made in a run with a list, by the run's place and
    /// the curve's: the list names their members in an order of the file
    /// read, not of the curve.
    made: Arc<std::collections::BTreeSet<(usize, usize)>>,
}

impl EntityOrder {
    /// The list of the run at `run`, as read.
    pub(crate) fn read_list(&mut self, run: usize, list: Vec<Listed>) {
        if !list.is_empty() {
            Arc::make_mut(&mut self.lists).insert(run, list);
        }
    }

    /// The first and last edge of the curve at `curve` of the run at `run`,
    /// as read, a curve of `members` edges.
    pub(crate) fn read_curve_ends(
        &mut self,
        run: usize,
        curve: usize,
        ends: [usize; 2],
        members: usize,
    ) {
        Arc::make_mut(&mut self.curve_ends).insert((run, curve), (ends, members));
    }

    /// The two edges the curve at `curve` of the run at `run` points to,
    /// as read from a release before 4.
    pub(crate) fn read_pointer_ends(&mut self, run: usize, curve: usize, ends: [usize; 2]) {
        Arc::make_mut(&mut self.pointer_ends).insert((run, curve), ends);
    }

    /// An edit made the curve at `curve` of the run at `run`.
    pub(crate) fn make_curve(&mut self, run: usize, curve: usize) {
        if self.lists.contains_key(&run) {
            Arc::make_mut(&mut self.made).insert((run, curve));
        }
    }

    /// Whether an edit made the curve at `curve` of the run at `run` in a
    /// run with a list.
    pub(crate) fn made(&self, run: usize, curve: usize) -> bool {
        self.made.contains(&(run, curve))
    }

    /// The list of the run at `run`; empty for none.
    pub(crate) fn list(&self, run: Option<usize>) -> &[Listed] {
        run.and_then(|r| self.lists.get(&r))
            .map_or(&[], Vec::as_slice)
    }

    /// The stored first and last edge of the curve at `curve` of `run`,
    /// while both are its members.
    pub(crate) fn curve_ends(
        &self,
        run: Option<usize>,
        curve: usize,
        edges: &[crate::MeshEdge],
    ) -> Option<[usize; 2]> {
        let (ends, _) = *self.curve_ends.get(&(run?, curve))?;
        let curve = u32::try_from(curve).ok();
        let member = |k: usize| {
            edges
                .get(k)
                .is_some_and(|e| e.curve.is_some() && e.curve == curve)
        };
        ends.iter().all(|&k| member(k)).then_some(ends)
    }

    /// Whether the curve at `curve` of the run at `run`, now of `members`
    /// edges, has the members it was read with and stored ends. An edit
    /// gives a curve read no new member, so their number tells.
    pub(crate) fn as_read(&self, run: usize, curve: usize, members: usize) -> bool {
        let read = self.curve_ends.get(&(run, curve));
        read.is_some_and(|&(_, n)| n == members)
    }

    /// The first and last edge the file names for a curve, by a 2021+
    /// record or the pointers of a release before 4, while both are its
    /// members.
    pub(crate) fn curve_first_ends(
        &self,
        run: usize,
        curve: usize,
        edges: &[crate::MeshEdge],
    ) -> Option<[usize; 2]> {
        self.curve_ends(Some(run), curve, edges)
            .or_else(|| self.pointer_ends(run, curve, edges))
    }

    /// The two edges the pointers of a release before 4 name for a curve,
    /// while both are its members.
    pub(crate) fn pointer_ends(
        &self,
        run: usize,
        curve: usize,
        edges: &[crate::MeshEdge],
    ) -> Option<[usize; 2]> {
        let ends = *self.pointer_ends.get(&(run, curve))?;
        let curve = u32::try_from(curve).ok();
        let member = |k: usize| {
            edges
                .get(k)
                .is_some_and(|e| e.curve.is_some() && e.curve == curve)
        };
        ends.iter().all(|&k| member(k)).then_some(ends)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lists.is_empty()
            && self.curve_ends.is_empty()
            && self.pointer_ends.is_empty()
            && self.made.is_empty()
    }

    /// Follow a removal: each run, entity and edge goes where `taken` puts
    /// it, and what it takes leaves the lists. A curve whose stored ends
    /// lose one keeps neither.
    pub(crate) fn cut(&mut self, taken: &Removal) {
        if self.is_empty() {
            return;
        }
        self.follow(
            |r| taken.lists_change(r),
            |r| taken.run(r),
            |owner| taken.owner(owner),
            |i| taken.snap(i),
        );
    }

    /// Give the entities the owners `to` says, within the runs they are in;
    /// one `to` puts in another run, or drops, leaves its list.
    pub(crate) fn move_owners(&mut self, to: impl Fn(Owner) -> Option<Owner>) {
        if self.is_empty() {
            return;
        }
        self.follow(|_| true, Some, to, Some);
    }

    /// Give the snaps the places `to` says in `features.snaps`; one `to`
    /// drops leaves its list.
    pub(crate) fn move_snaps(&mut self, to: impl Fn(usize) -> Option<usize>) {
        if self.is_empty() {
            return;
        }
        self.follow(|_| true, Some, Some, to);
    }

    fn follow(
        &mut self,
        changes: impl Fn(usize) -> bool,
        run: impl Fn(usize) -> Option<usize>,
        to: impl Fn(Owner) -> Option<Owner>,
        snap: impl Fn(usize) -> Option<usize>,
    ) {
        if self.lists.keys().any(|&r| changes(r)) {
            let held = std::mem::take(Arc::make_mut(&mut self.lists));
            let lists = Arc::make_mut(&mut self.lists);
            for (r, list) in held {
                if !changes(r) {
                    lists.insert(r, list);
                    continue;
                }
                let Some(now) = run(r) else { continue };
                let list: Vec<Listed> = (list.into_iter())
                    .filter_map(|l| match l {
                        Listed::Snap(i) => snap(i).map(Listed::Snap),
                        _ => Listed::of(to(l.owner(r)?)?, now),
                    })
                    .collect();
                if !list.is_empty() {
                    lists.insert(now, list);
                }
            }
        }
        follow_ends(&mut self.curve_ends, &changes, &to, |v| &mut v.0);
        follow_ends(&mut self.pointer_ends, &changes, &to, |v| v);
        if self.made.iter().any(|&(r, _)| changes(r)) {
            let held = std::mem::take(Arc::make_mut(&mut self.made));
            let made = Arc::make_mut(&mut self.made);
            for (r, c) in held {
                if !changes(r) {
                    made.insert((r, c));
                } else if let Some(Owner::Curve(r, c)) = to(Owner::Curve(r, c)) {
                    made.insert((r, c));
                }
            }
        }
    }

    /// Whether every run and entity a list names is one the model holds.
    pub(crate) fn check(&self, model: &RawModel) -> Result<(), String> {
        for (&r, list) in self.lists.iter() {
            let run = model
                .geometry
                .get(r)
                .ok_or_else(|| format!("carried entity list of run {r}, past the runs"))?;
            if let Some(l) = list.iter().find(|l| !l.held(model, run)) {
                return Err(format!(
                    "carried entity list of run {r} names {l:?}, not held"
                ));
            }
        }
        let stored = self.curve_ends.iter().map(|(k, v)| (k, &v.0));
        for (&(r, c), ends) in stored.chain(self.pointer_ends.iter()) {
            let run = model.geometry.get(r);
            let held = run.is_some_and(|run| {
                c < run.curves.len() && ends.iter().all(|&e| e < run.mesh.edges.len())
            });
            if !held {
                return Err(format!("carried ends of curve {c} of run {r}, not held"));
            }
        }
        for &(r, c) in self.made.iter() {
            if model
                .geometry
                .get(r)
                .is_none_or(|run| c >= run.curves.len())
            {
                return Err(format!("carried made curve {c} of run {r}, not held"));
            }
        }
        Ok(())
    }
}

/// [`EntityOrder::follow`] for one map of curve ends.
fn follow_ends<V: Copy>(
    map: &mut Arc<BTreeMap<(usize, usize), V>>,
    changes: &impl Fn(usize) -> bool,
    to: &impl Fn(Owner) -> Option<Owner>,
    ends_of: impl Fn(&mut V) -> &mut [usize; 2],
) {
    if !map.keys().any(|&(r, _)| changes(r)) {
        return;
    }
    let held = std::mem::take(Arc::make_mut(map));
    let ends = Arc::make_mut(map);
    for ((r, c), mut value) in held {
        if !changes(r) {
            ends.insert((r, c), value);
            continue;
        }
        let [a, b] = *ends_of(&mut value);
        let (Some(Owner::Curve(cr, c)), Some(Owner::Edge(ar, a)), Some(Owner::Edge(br, b))) = (
            to(Owner::Curve(r, c)),
            to(Owner::Edge(r, a)),
            to(Owner::Edge(r, b)),
        ) else {
            continue;
        };
        if cr == ar && cr == br {
            *ends_of(&mut value) = [a, b];
            ends.insert((cr, c), value);
        }
    }
}

/// The items a writer made for a run, each beside the entity it is, in the
/// writer's own order, put in the order `listed` gives: the entities it
/// names first, as it names them, then the others in the writer's order.
/// The second value says whether that moved any.
pub(crate) fn arrange<T>(items: Vec<(Listed, T)>, listed: &[Listed]) -> (Vec<T>, bool) {
    if listed.is_empty() {
        return (items.into_iter().map(|(_, t)| t).collect(), false);
    }
    let mut rank: HashMap<Listed, usize> = HashMap::with_capacity(listed.len());
    for (k, &l) in listed.iter().enumerate() {
        rank.entry(l).or_insert(k);
    }
    let after = listed.len();
    let mut keyed: Vec<(usize, T)> = (items.into_iter().enumerate())
        .map(|(w, (l, t))| (rank.remove(&l).unwrap_or(after.saturating_add(w)), t))
        .collect();
    let moved = !keyed.is_sorted_by_key(|x| x.0);
    if moved {
        keyed.sort_by_key(|x| x.0);
    }
    (keyed.into_iter().map(|x| x.1).collect(), moved)
}

/// What the runs of a model hold outside their own lists, by run: the places
/// in the model's lists, each in order.
pub(crate) struct Beside {
    /// By the definition index the entity carries.
    guides: Places,
    texts: Places,
    dimensions: Places,
    radials: Places,
    /// By the place of the definition.
    snaps: Places,
    /// The first definition of each map index.
    definitions: HashMap<usize, usize>,
    /// The first run without a definition.
    root: Option<usize>,
    /// The anchors' paths of the texts and dimensions of each definition
    /// index, in ids.
    paths: HashMap<Option<usize>, usize>,
}

type Places = HashMap<Option<usize>, Vec<usize>>;

impl Beside {
    pub(crate) fn of(model: &RawModel) -> Beside {
        fn places(of: impl Iterator<Item = Option<usize>>) -> Places {
            let mut out = Places::new();
            for (i, d) in of.enumerate() {
                out.entry(d).or_default().push(i);
            }
            out
        }
        let of_anchor =
            |a: &crate::settings::Anchor| a.path.len().saturating_add(a.second_path.len());
        let mut paths: HashMap<_, usize> = HashMap::new();
        for x in &model.texts {
            let n = paths.entry(x.def_index).or_default();
            *n = n.saturating_add(of_anchor(&x.anchor));
        }
        for x in &model.dimensions {
            let n = paths.entry(x.def_index).or_default();
            *n = n.saturating_add(of_anchor(&x.start).saturating_add(of_anchor(&x.end)));
        }
        let mut definitions = HashMap::new();
        for (i, d) in model.definitions.iter().enumerate() {
            if let Some(m) = d.map_index {
                definitions.entry(m).or_insert(i);
            }
        }
        Beside {
            guides: places(model.guides.iter().map(|x| x.def_index)),
            texts: places(model.texts.iter().map(|x| x.def_index)),
            dimensions: places(model.dimensions.iter().map(|x| x.def_index)),
            radials: places(model.radial_dimensions.iter().map(|x| x.def_index)),
            snaps: places(model.features.snaps.iter().map(|x| x.definition)),
            definitions,
            root: model.geometry.iter().position(|g| g.def_index.is_none()),
            paths,
        }
    }

    /// The guides of the definition index `d`, and so on.
    pub(crate) fn guides(&self, d: Option<usize>) -> &[usize] {
        self.guides.get(&d).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn texts(&self, d: Option<usize>) -> &[usize] {
        self.texts.get(&d).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn dimensions(&self, d: Option<usize>) -> &[usize] {
        self.dimensions.get(&d).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn radials(&self, d: Option<usize>) -> &[usize] {
        self.radials.get(&d).map_or(&[], Vec::as_slice)
    }

    /// The snaps of the definition at `d`, `None` for the model's own.
    pub(crate) fn snaps(&self, d: Option<usize>) -> &[usize] {
        self.snaps.get(&d).map_or(&[], Vec::as_slice)
    }

    /// The work of going through what the run holds here once. Runs with one
    /// definition index hold the same.
    pub(crate) fn cost(&self, run: &crate::GeometryRun) -> usize {
        let d = run.def_index;
        let here = d.and_then(|m| self.definitions.get(&m).copied());
        let entities = (self.guides(d).len())
            .saturating_add(self.texts(d).len())
            .saturating_add(self.dimensions(d).len())
            .saturating_add(self.radials(d).len())
            .saturating_add(self.snaps.get(&here).map_or(0, Vec::len));
        // An entity is printed or looked up, an id of a path printed.
        let paths = self.paths.get(&d).copied().unwrap_or(0);
        entities.saturating_mul(16).saturating_add(paths)
    }
}

/// The list of the run at `run` of `model` that names the entities with the
/// persistent ids `ids`, in that order. An id two entities hold names them
/// in the writer's order, one per mention; one no entity holds is left out.
pub(crate) fn by_ids(model: &RawModel, beside: &Beside, run: usize, ids: &[u64]) -> Vec<Listed> {
    let Some(r) = model.geometry.get(run) else {
        return Vec::new();
    };
    let mut of: HashMap<u32, VecDeque<Listed>> = HashMap::new();
    let mut add = |pid: u32, l: Listed| of.entry(pid).or_default().push_back(l);
    for (i, e) in r.mesh.edges.iter().enumerate() {
        add(e.pid, Listed::Edge(i));
    }
    for (i, f) in r.mesh.faces.iter().enumerate() {
        add(f.pid, Listed::Face(i));
    }
    for (i, p) in r.placed.iter().enumerate() {
        add(p.pid, Listed::Instance(i));
    }
    for (i, p) in r.images.iter().enumerate() {
        add(p.pid, Listed::Image(i));
    }
    // Annotations belong to the run whose definition index they carry, as
    // the writers place them.
    let is_root = beside.root == Some(run);
    let own = |places: &Places| -> Vec<usize> {
        let held = (is_root || r.def_index.is_some()).then(|| places.get(&r.def_index));
        held.flatten().cloned().unwrap_or_default()
    };
    for i in own(&beside.guides) {
        if let Some(x) = model.guides.get(i) {
            add(x.pid, Listed::Guide(i));
        }
    }
    for (i, p) in r.guide_points.iter().enumerate() {
        add(p.pid, Listed::GuidePoint(i));
    }
    for (i, p) in r.polylines.iter().enumerate() {
        add(p.pid, Listed::Polyline(i));
    }
    for (i, s) in r.sections.iter().enumerate() {
        add(s.pid, Listed::Section(i));
    }
    for i in own(&beside.texts) {
        if let Some(x) = model.texts.get(i) {
            add(x.pid, Listed::Text(i));
        }
    }
    for i in own(&beside.dimensions) {
        if let Some(x) = model.dimensions.get(i) {
            add(x.pid, Listed::Dimension(i));
        }
    }
    for i in own(&beside.radials) {
        if let Some(x) = model.radial_dimensions.get(i) {
            add(x.pid, Listed::Radial(i));
        }
    }
    let here = (r.def_index).and_then(|m| beside.definitions.get(&m).copied());
    // A snap of no definition is the root's, and only that.
    if is_root || here.is_some() {
        let here = here.filter(|_| !is_root);
        for &i in beside.snaps.get(&here).into_iter().flatten() {
            if let Some(x) = model.features.snaps.get(i) {
                add(x.pid, Listed::Snap(i));
            }
        }
    }
    (ids.iter())
        .filter_map(|&id| of.get_mut(&u32::try_from(id).ok()?)?.pop_front())
        .collect()
}

pack_enum!(Listed {
    0 = Edge(at), 1 = Face(at), 2 = Instance(at), 3 = Image(at), 4 = Guide(at),
    5 = GuidePoint(at), 6 = Polyline(at), 7 = Section(at), 8 = Text(at), 9 = Dimension(at),
    10 = Radial(at), 11 = Snap(at),
});
pack_struct!(EntityOrder {
    lists,
    curve_ends,
    pointer_ends,
    made
});
pack_arc!(
    BTreeMap<usize, Vec<Listed>>,
    BTreeMap<(usize, usize), StoredEnds>,
    BTreeMap<(usize, usize), [usize; 2]>,
    std::collections::BTreeSet<(usize, usize)>,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrange_puts_the_listed_first_and_the_rest_after_in_order() {
        let items = vec![
            (Listed::Edge(0), 'a'),
            (Listed::Edge(1), 'b'),
            (Listed::Face(0), 'c'),
            (Listed::Edge(2), 'd'),
        ];
        let listed = [
            Listed::Face(0),
            Listed::Edge(1),
            Listed::Edge(9),
            Listed::Face(0),
        ];
        assert_eq!(arrange(items, &listed), (vec!['c', 'b', 'a', 'd'], true));
        let same = vec![(Listed::Edge(0), 'a'), (Listed::Edge(1), 'b')];
        assert_eq!(arrange(same, &[Listed::Edge(0)]), (vec!['a', 'b'], false));
    }
}
