//! Which definition places which, kept from one placement to the next so
//! that the check for a definition that would contain itself does not walk
//! everything below.
//!
//! The definitions are kept in an order in which each comes before those it
//! places. A placement that agrees with the order closes no cycle, which one
//! comparison tells. One that does not is searched for from both its ends,
//! only among the definitions between the two in the order, and these are
//! then moved so that it agrees: the two-way compatible search of Haeupler,
//! Kavitha, Mathew, Sen and Tarjan ("Incremental Cycle Detection,
//! Topological Ordering, and Strong Component Maintenance"), whose searches
//! over any series of `m` additions take `O(m^1.5)` steps together, and one
//! or two each when a model is built from its ends up or its top down.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashSet};
use std::ops::Bound;

/// The labels are below this.
const SPACE_BITS: u32 = 63;

/// A list in which an entry is put after any other in logarithmic time,
/// amortized: each has a label, and the labels rise along the list.
#[derive(Debug, Clone, Default)]
struct Order {
    /// By entry; that of one not in the list means nothing.
    label: Vec<u64>,
    at: BTreeMap<u64, u32>,
}

impl Order {
    /// The list of `len` entries from the last to the first.
    fn descending(len: usize) -> Order {
        let step = (1 << SPACE_BITS) / (len as u64 + 1);
        let label: Vec<u64> = (0..len as u64).map(|k| (len as u64 - k) * step).collect();
        let at = label.iter().zip(0..).map(|(&l, k)| (l, k)).collect();
        Order { label, at }
    }

    fn take(&mut self, entry: u32) {
        self.at.remove(&self.label[entry as usize]);
    }

    /// The entry before a label.
    fn before(&self, label: u64) -> Option<u32> {
        self.at.range(..label).next_back().map(|x| *x.1)
    }

    /// Put an entry that is not in the list right after another, or first.
    fn put(&mut self, entry: u32, after: Option<u32>) {
        loop {
            // The labels free for it are those from `low` up to `high`.
            let low = after.map_or(0, |a| self.label[a as usize] + 1);
            let next = self.at.range((Bound::Included(low), Bound::Unbounded));
            let high = next.map(|x| *x.0).next().unwrap_or(1 << SPACE_BITS);
            if low < high {
                let label = low + (high - low) / 2;
                self.label[entry as usize] = label;
                self.at.insert(label, entry);
                return;
            }
            self.spread(high.min((1 << SPACE_BITS) - 1));
        }
    }

    /// Put an entry the list has not had yet at the end.
    fn push(&mut self) {
        let last = self.before(1 << SPACE_BITS);
        self.label.push(0);
        self.put(self.label.len() as u32 - 1, last);
    }

    /// Make room around a label: space the entries evenly over the smallest
    /// block of labels around it that is sparse enough. The larger a block,
    /// the sparser it has to be, so that many entries are put into one that
    /// was spread before a larger one is.
    fn spread(&mut self, near: u64) {
        let mut allowed = 1.0;
        for bits in 1..=SPACE_BITS {
            allowed *= 1.5;
            let size = 1u64 << bits;
            let start = near & !(size - 1);
            let held = self.at.range(start..start + size);
            let count = held.clone().count() as u64;
            // Four labels to an entry leave one free on either side.
            if bits < SPACE_BITS && (count as f64 > allowed || count * 4 > size) {
                continue;
            }
            let held: Vec<(u64, u32)> = held.map(|x| (*x.0, *x.1)).collect();
            for (label, _) in &held {
                self.at.remove(label);
            }
            let step = size / count.max(1);
            for ((_, entry), k) in held.into_iter().zip(0..) {
                let label = start + k * step + step / 2;
                self.label[entry as usize] = label;
                self.at.insert(label, entry);
            }
            return;
        }
    }
}

/// The definitions by handle number, and the placements of one by another.
///
/// A model read from a file may hold definitions that contain each other.
/// Those of one such knot are one node here: no call adds to a knot or makes
/// one, and one that takes from a knot has all of this made anew.
#[derive(Debug, Clone, Default)]
pub(crate) struct Nesting {
    /// By handle number.
    node: Vec<u32>,
    /// By node, the nodes it places, with how often.
    places: Vec<BTreeMap<u32, usize>>,
    /// By node, the nodes that place it, with how often.
    placed_by: Vec<BTreeMap<u32, usize>>,
    order: Order,
    /// A definition added to the model changes nothing here but by what is
    /// said of it. Not so where the model names a place past its list.
    pub(crate) settled: bool,
}

impl Nesting {
    /// Of `len` handle numbers and what the definitions they name place:
    /// pairs of the one that places and the one placed.
    pub(crate) fn new(len: usize, pairs: &[(u32, u32)]) -> Nesting {
        let node = knots(len, pairs);
        let nodes = node.iter().max().map_or(0, |&n| n as usize + 1);
        let mut out = Nesting {
            node,
            places: vec![BTreeMap::new(); nodes],
            placed_by: vec![BTreeMap::new(); nodes],
            // A knot is numbered after all it places.
            order: Order::descending(nodes),
            settled: true,
        };
        for &(a, b) in pairs {
            out.link(out.node[a as usize], out.node[b as usize]);
        }
        out
    }

    /// A definition with the next handle number was added.
    pub(crate) fn push(&mut self) {
        self.node.push(self.places.len() as u32);
        self.places.push(BTreeMap::new());
        self.placed_by.push(BTreeMap::new());
        self.order.push();
    }

    fn link(&mut self, a: u32, b: u32) {
        if a != b {
            *self.places[a as usize].entry(b).or_default() += 1;
            *self.placed_by[b as usize].entry(a).or_default() += 1;
        }
    }

    /// Whether the definition `to`, another than `from`, is placed by
    /// `from` or by one it places. Afterwards, if it is not, `to` comes
    /// before `from`.
    pub(crate) fn contains(&mut self, from: u32, to: u32) -> bool {
        let (from, to) = (self.node[from as usize], self.node[to as usize]);
        from == to || self.reaches(from, to)
    }

    /// `holder` places `placed` once more. False, with nothing changed, if
    /// that closes a cycle.
    pub(crate) fn add(&mut self, holder: u32, placed: u32) -> bool {
        // One in itself is accepted, and says nothing about any other.
        if holder == placed {
            return true;
        }
        let (a, b) = (self.node[holder as usize], self.node[placed as usize]);
        if a != b && self.reaches(b, a) {
            return false;
        }
        self.link(a, b);
        true
    }

    /// `holder` places `placed` once less. False if that may have undone a
    /// knot: this is then to be made anew.
    pub(crate) fn remove(&mut self, holder: u32, placed: u32) -> bool {
        if holder == placed {
            return true;
        }
        let (a, b) = (self.node[holder as usize], self.node[placed as usize]);
        let less = |held: &mut BTreeMap<u32, usize>, key: u32| match held.get_mut(&key) {
            Some(n) if *n > 1 => {
                *n -= 1;
                true
            }
            _ => held.remove(&key).is_some(),
        };
        a != b && less(&mut self.places[a as usize], b) && less(&mut self.placed_by[b as usize], a)
    }

    /// Whether node `from` places `to`, directly or not. If it does not,
    /// `to` is before `from` in the order afterwards.
    fn reaches(&mut self, from: u32, to: u32) -> bool {
        let label = |n: u32| self.order.label[n as usize];
        let end = label(to);
        if end < label(from) {
            return false;
        }
        // What is below `from`, the first in the order first, and what is
        // above `to`, the last first, one step each in turn until the two
        // meet in the order. What was gone through whole leaves its heap.
        let (mut below, mut above) = (HashSet::from([from]), HashSet::from([to]));
        let mut down = BinaryHeap::from([(Reverse(label(from)), from)]);
        let mut up = BinaryHeap::from([(label(to), to)]);
        let mut open_down = BTreeMap::from([(from, self.places[from as usize].keys())]);
        let mut open_up = BTreeMap::from([(to, self.placed_by[to as usize].keys())]);
        loop {
            while let Some(&(_, n)) = down.peek() {
                if open_down.get(&n).is_some_and(|left| left.len() > 0) {
                    break;
                }
                down.pop();
            }
            while let Some(&(_, n)) = up.peek() {
                if open_up.get(&n).is_some_and(|left| left.len() > 0) {
                    break;
                }
                up.pop();
            }
            let (Some(&(Reverse(first), a)), Some(&(last, b))) = (down.peek(), up.peek()) else {
                break;
            };
            if first >= last {
                break;
            }
            if let Some(&n) = open_down.get_mut(&a).and_then(Iterator::next) {
                if above.contains(&n) {
                    return true;
                }
                if below.insert(n) {
                    down.push((Reverse(label(n)), n));
                    open_down.insert(n, self.places[n as usize].keys());
                }
            }
            if let Some(&n) = open_up.get_mut(&b).and_then(Iterator::next) {
                if below.contains(&n) {
                    return true;
                }
                if above.insert(n) {
                    up.push((label(n), n));
                    open_up.insert(n, self.placed_by[n as usize].keys());
                }
            }
        }
        // All of `below` that is before the first with steps left was gone
        // through whole, and so was all of `above` that is after it: the
        // ones above go right before it, then the ones below. With none
        // left, or none before `to`, those below go right after `to`.
        let first = down.peek().map(|x| x.0 .0).filter(|&l| l < end);
        let sorted = |held: HashSet<u32>, moves: &dyn Fn(u64) -> bool| {
            let mut out: Vec<u32> = held.into_iter().filter(|&n| moves(label(n))).collect();
            out.sort_unstable_by_key(|&n| label(n));
            out
        };
        let mut moved = first.map_or_else(Vec::new, |t| sorted(above, &|l| l > t));
        moved.extend(sorted(below, &|l| l < first.unwrap_or(end)));
        for &n in &moved {
            self.order.take(n);
        }
        let mut after = match first {
            Some(t) => self.order.before(t),
            None => Some(to),
        };
        for n in moved {
            self.order.put(n, after);
            after = Some(n);
        }
        false
    }
}

/// By handle number, the number of the knot it is in; one in no other is a
/// knot of its own. A knot has a higher number than all it places. (Tarjan's
/// strongly connected components, without recursion.)
fn knots(len: usize, pairs: &[(u32, u32)]) -> Vec<u32> {
    let mut places: Vec<Vec<u32>> = vec![Vec::new(); len];
    for &(a, b) in pairs {
        places[a as usize].push(b);
    }
    const NONE: u32 = u32::MAX;
    let mut knot = vec![NONE; len];
    // When each was first met, and the earliest met that it leads back to.
    let mut met = vec![NONE; len];
    let mut low = vec![NONE; len];
    let (mut meetings, mut knots) = (0, 0);
    let mut open: Vec<u32> = Vec::new();
    let mut path: Vec<(u32, usize)> = Vec::new();
    for start in 0..len as u32 {
        if met[start as usize] != NONE {
            continue;
        }
        path.push((start, 0));
        while let Some(&mut (n, ref mut next)) = path.last_mut() {
            let at = n as usize;
            if *next == 0 {
                met[at] = meetings;
                low[at] = meetings;
                meetings += 1;
                open.push(n);
            }
            if let Some(&child) = places[at].get(*next) {
                *next += 1;
                let child = child as usize;
                if met[child] == NONE {
                    path.push((child as u32, 0));
                } else if knot[child] == NONE {
                    low[at] = low[at].min(met[child]);
                }
                continue;
            }
            path.pop();
            if let Some(&(above, _)) = path.last() {
                low[above as usize] = low[above as usize].min(low[at]);
            }
            if low[at] == met[at] {
                while let Some(member) = open.pop() {
                    knot[member as usize] = knots;
                    if member == n {
                        break;
                    }
                }
                knots += 1;
            }
        }
    }
    knot
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sequence of numbers below what is asked.
    fn numbers(mut state: u64) -> impl FnMut(usize) -> usize {
        move |n| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as usize % n
        }
    }

    /// Whether `to` is met from `from`, by a plain walk.
    fn walks(pairs: &[(u32, u32)], from: u32, to: u32) -> bool {
        let (mut open, mut seen) = (vec![from], HashSet::new());
        while let Some(n) = open.pop() {
            for &(_, b) in pairs.iter().filter(|p| p.0 == n) {
                if b == to {
                    return true;
                }
                if seen.insert(b) {
                    open.push(b);
                }
            }
        }
        false
    }

    /// The order agrees with every pair, and the counts are the pairs'.
    fn sound(n: &Nesting, pairs: &[(u32, u32)]) {
        let mut links = 0;
        for &(a, b) in pairs {
            let (a, b) = (n.node[a as usize], n.node[b as usize]);
            assert!(a == b || n.order.label[a as usize] < n.order.label[b as usize]);
            links += usize::from(a != b);
        }
        let held = |lists: &[BTreeMap<u32, usize>]| -> usize {
            lists.iter().flat_map(BTreeMap::values).sum()
        };
        assert_eq!(held(&n.places), links);
        assert_eq!(held(&n.placed_by), links);
        assert_eq!(n.order.at.len(), n.places.len());
        for (label, &entry) in &n.order.at {
            assert_eq!(n.order.label[entry as usize], *label);
        }
    }

    /// Every answer is that of a walk over all of it, whatever is added and
    /// taken away, from models that hold cycles too.
    #[test]
    fn answers_are_those_of_a_walk() {
        for seed in 0..300 {
            let mut next = numbers(seed);
            let mut len = 2 + next(14);
            let mut pairs: Vec<(u32, u32)> = Vec::new();
            for _ in 0..next(2 * len) {
                let (a, b) = (next(len) as u32, next(len) as u32);
                // Half of the models start without a cycle.
                if seed % 2 == 0 || a < b {
                    pairs.push((a, b));
                }
            }
            let mut n = Nesting::new(len, &pairs);
            for _ in 0..120 {
                sound(&n, &pairs);
                match next(8) {
                    0 => {
                        n.push();
                        len += 1;
                    }
                    1 | 2 if !pairs.is_empty() => {
                        let (a, b) = pairs.swap_remove(next(pairs.len()));
                        if !n.remove(a, b) {
                            n = Nesting::new(len, &pairs);
                        }
                    }
                    _ => {
                        let (a, b) = (next(len) as u32, next(len) as u32);
                        if a == b {
                            continue;
                        }
                        let cycle = walks(&pairs, b, a);
                        assert_eq!(n.contains(b, a), cycle, "{seed}: {a} {b} in {pairs:?}");
                        sound(&n, &pairs);
                        // One in a knot already may be added again.
                        let knot = n.node[a as usize] == n.node[b as usize];
                        assert_eq!(n.add(a, b), !cycle || knot);
                        if !cycle || knot {
                            pairs.push((a, b));
                        }
                    }
                }
            }
        }
    }

    /// Entries put at one place over and over keep their order.
    #[test]
    fn an_order_with_entries_put_at_one_place() {
        for place in 0..3 {
            let mut order = Order::descending(3);
            let mut want = vec![2, 1, 0];
            for entry in 3..5_000u32 {
                order.label.push(0);
                let after = [None, Some(1), want.last().copied()][place];
                order.put(entry, after);
                let at = after.map_or(0, |a| 1 + want.iter().position(|&x| x == a).unwrap());
                want.insert(at, entry);
            }
            assert!(order.at.values().eq(&want));
        }
    }
}
