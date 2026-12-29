//! The entity an anchor names, looked for in the runs placed below one.
//!
//! An anchor that stores no path means the first entity with its persistent
//! id that a depth first search of the placements meets. The search is not
//! made for each anchor: one walk of the model's placements numbers the
//! runs, and the numbers tell which placements lead to a run that holds the
//! id. What is kept grows with the placements and the runs that hold an id,
//! not with the runs searched from.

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

use std::collections::{BTreeSet, HashMap};

use crate::RawModel;

/// The most placements a search follows in a row, less one.
const DEPTH: usize = 64;

#[cfg(test)]
thread_local! {
    /// The placements and runs looked at, for the tests of the cost.
    static TURNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Count one placement or run looked at.
#[inline]
fn turn() {
    #[cfg(test)]
    TURNS.with(|t| t.set(t.get() + 1));
}

/// A placement, by its place in its run's list.
#[derive(Debug, Clone, Copy)]
struct Placement {
    at: usize,
    pid: u32,
}

/// The numbers from `low` to `high`; none when `low` is the greater.
#[derive(Debug, Clone, Copy)]
struct Span {
    low: usize,
    high: usize,
}

impl Span {
    const NONE: Span = Span {
        low: usize::MAX,
        high: 0,
    };

    fn with(self, other: Span) -> Span {
        Span {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }
}

/// A run in the walk. Runs are numbered as they are left, so what a run
/// leads to has lower numbers than the run.
#[derive(Debug, Clone)]
struct Run {
    /// The placements that lead to a run, in order, but those of the run in
    /// itself.
    placed: Vec<(Placement, usize)>,
    /// The first placement of the run in itself.
    own: Option<Placement>,
    /// A tree over `placed`: the numbers of the runs each leads to lie in
    /// its leaf, and those of two neighbors in the node above them.
    spans: Vec<Span>,
    /// The numbers of the runs first met below this one start here and end
    /// below its own.
    first: usize,
    /// All the numbers of the runs it leads to and its own.
    span: Span,
    /// The run and the placement it was first met through.
    from: Option<(usize, Placement)>,
}

impl Run {
    fn number(&self) -> usize {
        self.span.high
    }

    /// The first of `placed` from `start` on whose span passes `may`.
    fn next(&self, start: usize, may: &dyn Fn(Span) -> bool) -> Option<usize> {
        fn seek(
            spans: &[Span],
            (node, low, len): (usize, usize, usize),
            start: usize,
            may: &dyn Fn(Span) -> bool,
        ) -> Option<usize> {
            if low.saturating_add(len) <= start {
                return None;
            }
            turn();
            if !spans.get(node).is_some_and(|&s| may(s)) {
                return None;
            }
            if len == 1 {
                return Some(low);
            }
            let half = len / 2;
            let (left, high) = (node.saturating_mul(2), low.saturating_add(half));
            seek(spans, (left, low, half), start, may)
                .or_else(|| seek(spans, (left.saturating_add(1), high, half), start, may))
        }
        seek(&self.spans, (1, 0, self.spans.len() / 2), start, may)
    }
}

/// The holders of a persistent id, by their numbers.
#[derive(Debug, Default)]
struct Holders {
    /// How many of the list are in `numbers`.
    read: usize,
    numbers: BTreeSet<usize>,
}

impl Holders {
    fn any(&self, low: usize, high: usize) -> bool {
        low <= high && self.numbers.range(low..=high).next().is_some()
    }
}

/// Where a search starts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Start {
    pub(crate) run: usize,
    /// The placements that led to it, which count toward the limit.
    pub(crate) depth: usize,
    /// Whether a placement of the run in itself is gone through when it
    /// comes before the one that leads on.
    pub(crate) own: bool,
}

/// A run found, and the placements leading to it: the run that holds each
/// and its persistent id.
pub(crate) type Found = (usize, Vec<(usize, u32)>);

/// The runs of a model by what they place.
#[derive(Debug)]
pub(crate) struct Below {
    runs: Vec<Run>,
    /// The run of each number.
    numbered: Vec<usize>,
    holders: HashMap<u32, Holders>,
}

impl Below {
    /// `run_of_ref` gives the run of the definition a placement names. No
    /// two runs place each other: [`definition_order`] refuses that.
    ///
    /// [`definition_order`]: crate::stream_build::definition_order
    // bound: `runs` and `met` have one entry for each run, `run_of_ref`
    // gives a run of the model, and `spans` has `2 * leaves` nodes for the
    // tree of `leaves` leaves.
    #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
    pub(crate) fn new(model: &RawModel, run_of_ref: impl Fn(u32) -> Option<usize>) -> Below {
        let mut runs: Vec<Run> = (model.geometry.iter().enumerate())
            .map(|(r, run)| {
                let (mut placed, mut own) = (Vec::new(), None);
                for (at, p) in run.placed.iter().enumerate() {
                    turn();
                    let placement = Placement { at, pid: p.pid };
                    match run_of_ref(p.defref).filter(|_| p.pid != 0) {
                        Some(child) if child == r => own = own.or(Some(placement)),
                        Some(child) => placed.push((placement, child)),
                        None => {}
                    }
                }
                Run {
                    placed,
                    own,
                    spans: Vec::new(),
                    first: 0,
                    span: Span::NONE,
                    from: None,
                }
            })
            .collect();
        let mut numbered = Vec::with_capacity(runs.len());
        let mut met = vec![false; runs.len()];
        // The model's own entities first: most of what a search starts from
        // is then met below what it is placed by.
        let root = model.geometry.iter().position(|r| r.def_index.is_none());
        for start in root.into_iter().chain(0..runs.len()) {
            if std::mem::replace(&mut met[start], true) {
                continue;
            }
            runs[start].first = numbered.len();
            let mut open = vec![(start, 0)];
            while let Some((r, next)) = open.pop() {
                if let Some(&(placement, child)) = runs[r].placed.get(next) {
                    open.push((r, next + 1));
                    if !std::mem::replace(&mut met[child], true) {
                        runs[child].first = numbered.len();
                        runs[child].from = Some((r, placement));
                        open.push((child, 0));
                    }
                    continue;
                }
                let own = Span {
                    low: numbered.len(),
                    high: numbered.len(),
                };
                let leaves = runs[r].placed.len().next_power_of_two();
                let mut spans = vec![Span::NONE; 2 * leaves];
                for (leaf, &(_, child)) in spans[leaves..].iter_mut().zip(&runs[r].placed) {
                    *leaf = runs[child].span;
                }
                for node in (1..leaves).rev() {
                    spans[node] = spans[2 * node].with(spans[2 * node + 1]);
                }
                runs[r].span = own.with(spans[1]);
                runs[r].spans = spans;
                numbered.push(r);
            }
        }
        Below {
            runs,
            numbered,
            holders: HashMap::new(),
        }
    }

    /// The run below `start` that a depth first search meets first of those
    /// in `list`, the runs that hold `pid`. The list may have grown since
    /// the last call, at its end. `start` does not hold it.
    pub(crate) fn find(&mut self, start: Start, pid: u32, list: &[usize]) -> Option<Found> {
        let holders = self.holders.entry(pid).or_default();
        for &r in list.get(holders.read..).unwrap_or_default() {
            holders.numbers.extend(self.runs.get(r).map(Run::number));
        }
        holders.read = list.len();
        let holders = self.holders.get(&pid)?;
        let may = |s: Span| holders.any(s.low, s.high);
        let mut path: Vec<(usize, Placement)> = Vec::new();
        // The least number of placements each run was searched at.
        let mut depths: HashMap<usize, usize> = HashMap::new();
        let mut open = vec![(start.run, 0)];
        let mut found = None;
        while let Some((r, next)) = open.pop() {
            let depth = start.depth.saturating_add(path.len());
            let Some(run) = self.runs.get(r) else {
                path.pop();
                continue;
            };
            if next == 0 {
                turn();
                let before = depths.get(&r).is_some_and(|&d| d <= depth);
                if depth > DEPTH || before || !may(run.span) {
                    path.pop();
                    continue;
                }
                depths.insert(r, depth);
                if let Some((run, more)) = self.first_met(r, depth, holders) {
                    path.extend(more);
                    found = Some(run);
                    break;
                }
            }
            let Some(at) = run.next(next, &may) else {
                path.pop();
                continue;
            };
            let Some(&(placement, child)) = run.placed.get(at) else {
                path.pop();
                continue;
            };
            path.push((r, placement));
            let number = self.runs.get(child).map(Run::number);
            if number.is_some_and(|n| may(Span { low: n, high: n })) {
                found = Some(child);
                break;
            }
            open.push((r, at.saturating_add(1)));
            open.push((child, 0));
        }
        let run = found?;
        let own = self.runs.get(start.run).and_then(|s| s.own);
        let own = own.filter(|_| start.own);
        if let Some(own) = own.filter(|own| path.first().is_some_and(|p| own.at < p.1.at)) {
            if start.depth.saturating_add(path.len()) <= DEPTH {
                path.insert(0, (start.run, own));
            }
        }
        Some((run, path.iter().map(|p| (p.0, p.1.pid)).collect()))
    }

    /// The search from `r` where the numbers alone give what it meets: every
    /// holder it leads to was first met below it. `None` where they do not,
    /// or the way is too long.
    fn first_met(
        &self,
        r: usize,
        depth: usize,
        holders: &Holders,
    ) -> Option<(usize, Vec<(usize, Placement)>)> {
        let run = self.runs.get(r)?;
        let numbers = &holders.numbers;
        if numbers.range(run.span.low..run.first).next().is_some() {
            return None;
        }
        let lowest = *numbers.range(run.first..run.number()).next()?;
        // A holder met before the one with the lowest number is on the way
        // to it.
        let mut at = *self.numbered.get(lowest)?;
        let (mut found, mut keep) = (at, 0);
        let mut path = Vec::new();
        while at != r {
            turn();
            let met = self.runs.get(at)?;
            if numbers.contains(&met.number()) {
                (found, keep) = (at, path.len());
            }
            let from = met.from?;
            path.push(from);
            if depth.saturating_add(path.len()) > DEPTH.saturating_add(1) {
                return None;
            }
            at = from.0;
        }
        path.drain(..keep);
        path.reverse();
        Some((found, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Text;
    use crate::{DefinitionKind, Entities, Model, Release, Transform, WriteOptions};

    /// `n` definitions that each place one hub, which places `n` more, each
    /// holding an edge. Each of the first holds a text on an edge below the
    /// hub, without a path. `before` places what the hub places in the
    /// model's own entities first.
    fn hub(n: usize, before: bool, edge_of: impl Fn(usize) -> usize) -> Model {
        let mut m = Model::new();
        let define = |m: &mut Model, name: String| {
            let d = m.add_definition(&name, DefinitionKind::Component);
            d.expect("a definition")
        };
        let place = |m: &mut Model, within, d| {
            let placed = m.add_instance(within, d, Transform::IDENTITY);
            placed.expect("a placement");
        };
        let mut pids = Vec::new();
        let held: Vec<_> = (0..n)
            .map(|k| {
                let d = define(&mut m, format!("held {k}"));
                let within = Entities::Definition(d);
                let edge = m.add_edge(within, [0.0; 3], [1.0, 0.0, 0.0]);
                let edge = m.edge(edge.expect("an edge")).expect("the edge");
                pids.push(edge.persistent_id());
                if before {
                    place(&mut m, Entities::Root, d);
                }
                d
            })
            .collect();
        let hub = define(&mut m, "hub".into());
        for d in held {
            place(&mut m, Entities::Definition(hub), d);
        }
        let owners: Vec<_> = (0..n)
            .map(|k| {
                let d = define(&mut m, format!("owner {k}"));
                place(&mut m, Entities::Definition(d), hub);
                place(&mut m, Entities::Root, d);
                m.raw.definitions.last().expect("it").map_index
            })
            .collect();
        let mut raw = m.into_raw();
        for (k, def_index) in owners.into_iter().enumerate() {
            let mut text = Text {
                pid: 9_000_000 + k as u32,
                def_index,
                content: "t".into(),
                ..Default::default()
            };
            text.anchor.kind = 4;
            text.anchor.entity = Some(pids[edge_of(k)]);
            raw.texts.push(text);
        }
        Model::from_raw(raw)
    }

    /// What the search keeps and does grows with the model, not with the
    /// owners times what is below them.
    #[test]
    fn many_owners_above_one_large_definition() {
        const N: usize = 400;
        let cases = [
            ("one edge", hub(N, false, |_| N - 1)),
            ("an edge each", hub(N, false, |k| k)),
            ("met elsewhere first", hub(N, true, |k| N - 1 - k)),
        ];
        for (case, m) in cases {
            for release in [Release::R2017, Release::LATEST] {
                TURNS.with(|t| t.set(0));
                let options = WriteOptions::new().release(release).unchecked();
                let bytes = m.to_bytes(&options).expect("writing").bytes;
                let turns = TURNS.with(std::cell::Cell::get);
                assert!(turns > 0, "{case}: nothing was searched");
                assert!(turns < 100 * N, "{case}, {release:?}: {turns} turns");
                let read = Model::parse(&bytes).expect("reads");
                let texts = &read.raw.texts;
                assert_eq!(texts.len(), N);
                assert!(texts.iter().all(|t| t.anchor.path.len() == 2), "{case}");
            }
        }
    }

    /// A chain of runs, each placing the next, the last too deep to be
    /// found from the first; `to` is one more run the first places.
    fn chain(length: usize, to: Option<usize>) -> Below {
        let placed = |r: usize| {
            let next = (r + 1 < length).then_some(r + 1);
            let more = to.filter(|_| r == 0);
            let place = |(at, child): (usize, usize)| crate::PlacedInstance {
                pid: (1 + 100 * at + child) as u32,
                defref: child as u32,
                ..Default::default()
            };
            (next.into_iter().chain(more).enumerate())
                .map(place)
                .collect()
        };
        let geometry = (0..length)
            .map(|r| crate::GeometryRun {
                def_index: Some(r),
                placed: placed(r),
                ..Default::default()
            })
            .collect();
        let model = RawModel {
            geometry,
            ..Default::default()
        };
        Below::new(&model, |defref| Some(defref as usize))
    }

    #[test]
    fn a_run_too_deep_one_way_is_found_by_a_shorter_one() {
        let start = Start {
            run: 0,
            depth: 0,
            own: false,
        };
        let found = |mut below: Below, r: usize| {
            let found = below.find(start, 7, &[r]);
            found.map(|(run, path)| {
                assert_eq!(run, r);
                path.len()
            })
        };
        assert_eq!(found(chain(80, None), DEPTH + 1), Some(DEPTH + 1));
        assert_eq!(found(chain(80, None), DEPTH + 2), None);
        assert_eq!(found(chain(80, Some(60)), DEPTH + 1), Some(DEPTH + 1));
        assert_eq!(found(chain(80, Some(60)), 70), Some(11));
    }
}
