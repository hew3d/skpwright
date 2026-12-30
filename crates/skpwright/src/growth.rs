//! For tests: whether a pass is near linear in the size of its input, told
//! by the ratio of what two sizes cost and not by a time.

use std::time::{Duration, Instant};

/// The larger input is this many times the smaller. A linear pass costs
/// about as many times more there, a quadratic one the square of it.
const TIMES: usize = 8;

/// Between the two, past what an `n log n` pass and a cold cache add.
const MOST: f64 = 32.0;

/// Runs of each size that always happen, and the most that do while the
/// ratio of the least of each is not below [`MOST`].
const RUNS: std::ops::Range<usize> = 5..100;

/// Panics unless `run`, on what `make` gives for a size, costs less than
/// [`MOST`] times as much for `n * TIMES` as for `n`. The least of each
/// size's runs counts, so a busy machine takes more of them to show, and a
/// quadratic pass fails after all of them. The memory both sizes touch
/// should fit a cache alike: an input that leaves it only when large costs
/// more for each item there, whatever the pass.
#[track_caller]
pub(crate) fn assert_near_linear<T>(n: usize, make: impl Fn(usize) -> T, run: impl Fn(&mut T)) {
    let cost = |n: usize| {
        let mut input = make(n);
        let start = Instant::now();
        run(&mut input);
        start.elapsed()
    };
    let mut least = [Duration::MAX; 2];
    let mut ratio = f64::INFINITY;
    for done in 1..=RUNS.end {
        for (least, n) in least.iter_mut().zip([n, n * TIMES]) {
            *least = (*least).min(cost(n));
        }
        let [small, big] = least;
        ratio = big.as_secs_f64() / small.as_secs_f64().max(1e-9);
        if done >= RUNS.start && ratio < MOST {
            break;
        }
    }
    let [small, big] = least;
    println!("{small:?} at {n}, {TIMES} times it {big:?}: {ratio:.1}");
    assert!(ratio < MOST, "{small:?} at {n}, {TIMES} times it {big:?}");
}
