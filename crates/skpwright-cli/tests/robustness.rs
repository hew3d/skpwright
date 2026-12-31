//! Hostile inputs (design D15): every command on every file of the hostile
//! set and five corpus files, each with 200 mutations from a fixed generator.
//! A process that ends by a panic (status 101) or by a signal fails the test.
//! The cases of one input run in parallel; a failure names each input, case
//! and command, and leaves the case's file behind.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The commands run on each input; `copy` and `build` also write their output.
/// `build` reads the input as JSON, so it gets the mutated bytes as a
/// damaged document: a parse failure is the expected outcome, a panic is not.
const COMMANDS: &[&[&str]] = &[
    &["id"],
    &["verify"],
    &["verify", "--records"],
    &["model"],
    &["json"],
    &["mesh"],
    &["copy"],
    &["build"],
];

/// The most resident memory one command takes: `verify` of the shared-stream
/// input, about 0.4 GiB, with room to spare.
const RESIDENT_PER_CASE: u64 = 1 << 30;

/// The resident memory the workers may hold together: half of a 16 GiB
/// machine.
const RESIDENT_ALLOWED: u64 = 8 << 30;

/// The base inputs: the hostile set, then five corpus files.
fn inputs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths: Vec<_> = std::fs::read_dir(root.join("../skpwright/tests/data/hostile"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    for f in [
        "2017/box.skp",
        "2017/curve.skp",
        "2017/instance-scaled.skp",
        "2026/box.skp",
        "2026/curve.skp",
    ] {
        paths.push(root.join("../../corpus").join(f));
    }
    paths
}

/// A xorshift generator; a fixed seed per input keeps every run the same.
struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

/// A copy of `base` with one to four bytes replaced.
fn mutate(base: &[u8], rng: &mut Xorshift) -> Vec<u8> {
    let mut data = base.to_vec();
    if !data.is_empty() {
        for _ in 0..1 + rng.next() % 4 {
            let at = (rng.next() % data.len() as u64) as usize;
            data[at] = rng.next() as u8;
        }
    }
    data
}

/// Runs every command on the file of one case. The failures, in command
/// order; the file is removed when there are none.
fn run_case(input: &Path, data: &[u8]) -> Vec<String> {
    let output = input.with_extension("out.skp");
    std::fs::write(input, data).unwrap();
    let mut failures = Vec::new();
    for command in COMMANDS {
        let mut run = Command::new(env!("CARGO_BIN_EXE_skpwright"));
        run.args(*command).arg(input);
        if matches!(command[0], "copy" | "build") {
            let _ = std::fs::remove_file(&output);
            run.arg(&output);
        }
        let status = run.output().unwrap().status;
        if status.code().is_none_or(|c| c == 101) {
            failures.push(format!("{command:?} {}: {status}", input.display()));
        }
    }
    let _ = std::fs::remove_file(&output);
    if failures.is_empty() {
        std::fs::remove_file(input).unwrap();
    }
    failures
}

#[test]
fn hostile_inputs_do_not_panic_the_commands() {
    let dir = std::env::temp_dir().join(format!("skpwright-cli-robustness-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min((RESIDENT_ALLOWED / RESIDENT_PER_CASE) as usize);
    for (index, path) in inputs().iter().enumerate() {
        let base = std::fs::read(path).unwrap();
        let mut rng = Xorshift(0x9E37_79B9_7F4A_7C15 ^ (index as u64 + 1));
        let mut cases = vec![base.clone()];
        cases.extend((0..200).map(|_| mutate(&base, &mut rng)));
        let next = AtomicUsize::new(0);
        let work = || {
            let mut failed = Vec::new();
            loop {
                let case = next.fetch_add(1, Ordering::Relaxed);
                let Some(data) = cases.get(case) else {
                    return failed;
                };
                let input = dir.join(format!("input-{index}-case-{case}.skp"));
                let failures = run_case(&input, data);
                failed.extend(failures.into_iter().map(|f| (case, f)));
            }
        };
        let mut failed: Vec<(usize, String)> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap())
                .collect()
        });
        // Stable, so the commands of one case keep their order.
        failed.sort_by_key(|f| f.0);
        let report: Vec<String> = failed
            .iter()
            .map(|(case, f)| format!("input {index} ({}), case {case}, {f}", path.display()))
            .collect();
        assert!(report.is_empty(), "{}", report.join("\n"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
