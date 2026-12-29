//! Back-reference graph resolution by modal-base voting.
//!
//! Component-definition geometry numbers its entities with *local* map indices;
//! top-level geometry uses the *global* archive map. Each (back-ref,
//! expected-type) pair votes for every base that would land it on an object of
//! that type; the modal base wins (robust to resync-perturbed constraints, and
//! recovers whichever base a run actually uses). Real geometry is
//! over-constrained, so the base is unique.
//!
//! Port of `_resolve_refs` in `tools/skpwalk.py`.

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

use crate::budget::Budget;
use crate::carchive::{Child, Slot};
use crate::entity::Entity;

/// The outcome of back-reference resolution for one run.
pub struct Resolution {
    pub satisfied: usize,
    pub constraints: usize,
    /// The winning base offset: a back-ref `r` targets `map[r - base + 1]`
    /// (the resolver's 0-based pool slice is `map[1..]`). `None` when the
    /// run had nothing to vote with.
    pub base: Option<i64>,
}

/// Back-reference constraints for a run.
///
/// `map` is the archive store map (index 0 = sentinel; objects at `1..`);
/// `objs` are the top-level objects. Constraints are collected by traversing the
/// object tree from those roots (edge endpoints → `CVertex`, edge-use → `CEdge`,
/// edge-use parent → `CLoop`) — crucially *not* descending into an edge-use's
/// edge, so edges reachable only via a back-ref contribute no constraints
/// (matching the Python reference).
///
/// A unit is charged for each object and child visited, and for each turn of
/// the vote; where the budget is spent nothing is resolved.
pub(crate) fn resolve(map: &[Slot], objs: &[Child], budget: &Budget) -> Resolution {
    vote(map, objs, budget).unwrap_or(Resolution {
        satisfied: 0,
        constraints: 0,
        base: None,
    })
}

fn vote(map: &[Slot], objs: &[Child], budget: &Budget) -> Option<Resolution> {
    let pool = map;
    budget.charge(objs.len()).ok()?;
    budget.reserve_of::<usize>(objs.len()).ok()?;
    let mut cons: Vec<(usize, &'static str)> = Vec::new();
    let mut seen: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut stack: Vec<usize> = objs
        .iter()
        .filter_map(|c| {
            if let Child::Obj(i) = c {
                Some(*i)
            } else {
                None
            }
        })
        .collect();
    while let Some(idx) = stack.pop() {
        if !seen.insert(idx) {
            continue;
        }
        let e = match map.get(idx) {
            Some(Slot::Object(e)) => e,
            _ => continue,
        };
        // What the object names, each a constraint or an object to visit.
        let names = match e {
            Entity::Edge { .. } => 3,
            Entity::Face { loops, .. } => loops.len(),
            Entity::Loop { edge_uses, .. } => edge_uses.len(),
            Entity::EdgeUse { .. } => 2,
            _ => 0,
        };
        budget.charge(names.saturating_add(1)).ok()?;
        budget.reserve_of::<usize>(1).ok()?;
        budget
            .reserve_of::<(usize, (usize, &'static str))>(names)
            .ok()?;
        match e {
            Entity::Edge { v0, v1, curve, .. } => {
                for c in [v0, v1] {
                    if let Child::Ref(i) = c {
                        cons.push((*i, "CVertex"));
                    }
                }
                // descend into inline endpoints/curve (dicts), but leave
                // edge.curve back-refs unconstrained (a curve groups many edges).
                for c in [v0, v1, curve] {
                    if let Child::Obj(i) = c {
                        stack.push(*i);
                    }
                }
            }
            Entity::Face { loops, .. } => {
                for c in loops {
                    if let Child::Obj(i) = c {
                        stack.push(*i);
                    }
                }
            }
            Entity::Loop { edge_uses, .. } => {
                for c in edge_uses {
                    if let Child::Obj(i) = c {
                        stack.push(*i);
                    }
                }
            }
            Entity::EdgeUse { edge, parent, .. } => {
                if let Child::Ref(i) = edge {
                    cons.push((*i, "CEdge"));
                }
                if let Child::Ref(i) = parent {
                    cons.push((*i, "CLoop"));
                }
            }
            _ => {}
        }
    }

    // pool positions by class (0-based over map[1..], matching the Python slice).
    let slice = pool.get(1..).unwrap_or(&[]);
    budget.charge(slice.len()).ok()?;
    budget.reserve_of::<usize>(slice.len()).ok()?;
    let mut pos_by_cls: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, slot) in slice.iter().enumerate() {
        if let Slot::Object(e) = slot {
            pos_by_cls.entry(e.class_name()).or_default().push(k);
        }
    }

    // Vote for the base offset. Counter.most_common(1) breaks ties by first
    // insertion; we replicate by tracking first-seen order.
    //
    // Voting is O(voters × pool positions of the voted class) — quadratic on
    // a ~70k-entity run (pid-stress: 138k constraints × 21k vertices ≈ 3
    // billion bumps, ~50 s). Cap the VOTERS at an evenly-spaced sample: the
    // base is decided by the mode, which a few thousand voters pin just as
    // hard (even spacing keeps voters from all sitting in one resync-damaged
    // stretch), while `satisfied` below still verifies EVERY constraint.
    // Runs at or under the cap — the whole corpus except pid-stress — vote
    // with all constraints in insertion order, bit-identical to before.
    const MAX_VOTERS: usize = 4096;
    let stride = cons.len().div_ceil(MAX_VOTERS).max(1);
    let voters: Vec<(usize, &'static str)> = cons.iter().step_by(stride).copied().collect();
    // Even a capped vote is O(voters × positions): a furnished room of 30k
    // runs with 10k–40k vertices each spends minutes in it. Past a budget
    // of bumps, the candidates are found without the cross product: one
    // sample voter's positions give every base it could mean, a handful of
    // other evenly-spaced sample voters check each by direct lookup, and
    // the bases most of them agree on are then tallied over all the voters,
    // exactly; the answer stands when it lands most of the voters. A run
    // within the budget votes as before, bit-identical.
    const FULL_VOTE_BUDGET: usize = 2_000_000;
    const SAMPLE_VOTERS: usize = 16;
    let work: usize = voters.iter().fold(0usize, |acc, (_, t)| {
        acc.saturating_add(pos_by_cls.get(t).map_or(0, |v| v.len()))
    });
    // Whether the slot `r` names under `base` is an object of class `t`.
    // A base that puts `r` before the pool, or past it, lands on nothing.
    let lands = |r: usize, t: &str, base: i64| -> bool {
        let Some(j) = (r as i64)
            .checked_sub(base)
            .and_then(|j| usize::try_from(j).ok())
        else {
            return false;
        };
        matches!(slice.get(j), Some(Slot::Object(e)) if e.class_name() == t)
    };
    let mut votes: HashMap<i64, usize> = HashMap::new();
    let mut order: Vec<i64> = Vec::new();
    let mut decided = false;
    if work > FULL_VOTE_BUDGET {
        let sample_stride = voters.len().div_ceil(SAMPLE_VOTERS).max(1);
        let sample: Vec<(usize, &'static str)> =
            voters.iter().step_by(sample_stride).copied().collect();
        // Seed with each sample voter in turn. A seed in a resync-damaged
        // stretch cannot name the true base (its back-ref lands on the
        // wrong class there), yet it can still pass a few wrong bases
        // through the checks by chance, so a seed's answer stands only
        // when the base it picks lands most of the voters; otherwise the
        // next seed is tried, and when none convinces, the full vote
        // decides as before.
        for (si, &(r, t)) in sample.iter().enumerate() {
            let Some(ks) = pos_by_cls.get(t) else {
                continue;
            };
            let checks: Vec<(usize, &'static str)> = sample
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != si)
                .map(|(_, &v)| v)
                .collect();
            budget
                .charge(ks.len().saturating_mul(checks.len().saturating_add(1)))
                .ok()?;
            let need = checks.len().div_ceil(2);
            let candidates: Vec<i64> = ks
                .iter()
                .filter_map(|&k| (r as i64).checked_sub(k as i64))
                .filter(|&b| checks.iter().filter(|(cr, ct)| lands(*cr, ct, b)).count() >= need)
                .collect();
            if candidates.is_empty() {
                continue;
            }
            // The candidates, the tally and the votes for them.
            budget
                .charge(candidates.len().saturating_mul(voters.len()))
                .ok()?;
            budget
                .reserve_of::<(i64, (i64, usize), (i64, usize), i64)>(candidates.len())
                .ok()?;
            let mut tally: Vec<(i64, usize)> = candidates
                .iter()
                .map(|&base| {
                    (
                        base,
                        voters.iter().filter(|(r, t)| lands(*r, t, base)).count(),
                    )
                })
                .collect();
            let best = tally.iter().map(|(_, n)| *n).max().unwrap_or(0);
            if best.saturating_mul(2) < voters.len() {
                continue;
            }
            for (base, n) in tally.drain(..) {
                votes.insert(base, n);
                order.push(base);
            }
            decided = true;
            break;
        }
    }
    if !decided {
        for (r, t) in &voters {
            if let Some(ks) = pos_by_cls.get(t) {
                budget.charge(ks.len()).ok()?;
                for &k in ks {
                    let Some(base) = (*r as i64).checked_sub(k as i64) else {
                        continue;
                    };
                    if let Some(n) = votes.get_mut(&base) {
                        *n = n.checked_add(1)?;
                        continue;
                    }
                    budget.reserve_of::<((i64, u32), i64)>(1).ok()?;
                    votes.insert(base, 1);
                    order.push(base);
                }
            }
        }
    }
    // pick max votes; ties resolve to the earliest-inserted base (Counter parity).
    let base = order.split_first().map(|(&first, rest)| {
        let mut best = first;
        for &b in rest {
            if let (Some(vb), Some(vbest)) = (votes.get(&b), votes.get(&best)) {
                if vb > vbest {
                    best = b;
                }
            }
        }
        best
    });

    let mut satisfied = 0usize;
    if let Some(base) = base {
        budget.charge(cons.len()).ok()?;
        satisfied = cons.iter().filter(|(r, t)| lands(*r, t, base)).count();
    }
    Some(Resolution {
        satisfied,
        constraints: cons.len(),
        base,
    })
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    /// Edges whose ends are references, and as many vertices: every
    /// reference votes for every vertex.
    #[test]
    fn a_vote_is_charged_for_each_turn() {
        let d = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017/house.skp"),
        )
        .unwrap();
        let open = Budget::unlimited();
        let runs = crate::walk::walk_definitions(&d, &open);
        let run = runs.iter().max_by_key(|r| r.count("CVertex")).unwrap();
        let whole = Budget::unlimited();
        let found = resolve(&run.map, &run.objs, &whole);
        assert!(found.base.is_some() && found.satisfied > 0);
        let (work, memory) = whole.used();
        assert!(work > (found.constraints * run.count("CVertex") / 4) as u64);
        for k in 0..32 {
            for o in [
                crate::ReadOptions::new().work(work / 32 * k),
                crate::ReadOptions::new().memory(memory / 32 * k),
            ] {
                let budget = o.budget();
                let stopped = resolve(&run.map, &run.objs, &budget);
                assert!(budget.spent().is_some());
                assert_eq!((stopped.base, stopped.constraints), (None, 0));
            }
        }
    }
}
