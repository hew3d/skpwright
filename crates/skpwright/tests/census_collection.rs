//! The census over a directory of files that cannot be committed (design
//! D16). `SKPWRIGHT_CENSUS_DIR=<root>` runs the census example once per
//! `.skp` file under the root, as its own process; unset, the run is skipped
//! and the test passes. Build the example first:
//!
//! ```text
//! cargo build --release -p skpwright --features unstable --example census
//! ```
//!
//! - `SKPWRIGHT_CENSUS_BIN`: the example, else the one under `target/`.
//! - `SKPWRIGHT_CENSUS_MEMORY` (default `8G`) and
//!   `SKPWRIGHT_CENSUS_TIMEOUT` (default 1200 seconds): the limits of a
//!   child. The memory limit needs `systemd-run`.
//! - `SKPWRIGHT_CENSUS_SCRATCH` (default: the system's temporary directory):
//!   where each child gets a directory for its leaves, removed after it. Not
//!   a tmpfs: its pages count against the child's memory limit.
//! - `SKPWRIGHT_CENSUS_JOBS` (default 1): children at once. Each may use
//!   the whole memory limit.
//!
//! It fails on a loss, and on a partial read, a refusal or an over-limit file
//! that `tests/census_exceptions.txt` does not list by SHA-256 with that
//! outcome; a listed file with another outcome fails too.
#![cfg(feature = "unstable")]

#[path = "common/census_directory.rs"]
mod directory;
#[path = "common/pinned.rs"]
mod pinned;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use directory::*;

/// Loss lines printed for a failing file.
const LINES: usize = 5;

fn has_systemd_run() -> bool {
    cfg!(target_os = "linux")
        && Command::new("systemd-run")
            .args(["--user", "--scope", "-q", "true"])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
}

#[test]
fn the_files_under_the_census_directory_write_back_without_loss() {
    let Some(root) = std::env::var_os("SKPWRIGHT_CENSUS_DIR") else {
        println!("SKPWRIGHT_CENSUS_DIR is unset: skipped");
        return;
    };
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let named = std::env::var_os("SKPWRIGHT_CENSUS_BIN").map(PathBuf::from);
    let bin = census_bin(named.as_deref(), &workspace).unwrap_or_else(|e| panic!("{e}"));
    let var = |k: &str| std::env::var(k).ok();
    let memory = var("SKPWRIGHT_CENSUS_MEMORY").unwrap_or_else(|| "8G".into());
    let seconds: u64 = var("SKPWRIGHT_CENSUS_TIMEOUT")
        .map_or(1200, |s| s.parse().expect("SKPWRIGHT_CENSUS_TIMEOUT"));
    let jobs: usize =
        var("SKPWRIGHT_CENSUS_JOBS").map_or(1, |s| s.parse().expect("SKPWRIGHT_CENSUS_JOBS"));
    let systemd = has_systemd_run();
    if !systemd {
        println!("no systemd-run: no memory limit applies, the time limit only");
    }
    let exceptions = parse_exceptions(include_str!("census_exceptions.txt")).expect("exceptions");

    let scratch =
        std::env::var_os("SKPWRIGHT_CENSUS_SCRATCH").map_or_else(std::env::temp_dir, PathBuf::from);

    let files = skp_files(Path::new(&root)).unwrap_or_else(|e| panic!("{e}"));
    assert!(!files.is_empty(), "no .skp file under the directory");
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(String, Outcome, Vec<String>)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| {
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let hash = pinned::sha256(&std::fs::read(file).expect("read a file"));
                    let line = command_line(&bin, file, &memory, seconds, systemd);
                    let (code, out) = run_child(&line, &scratch, seconds);
                    let outcome = classify(code, &out);
                    let first = out
                        .lines()
                        .filter(|l| l.starts_with("Loss\t"))
                        .take(LINES)
                        // Without the examples, which name files.
                        .map(|l| l.rsplit_once('\t').map_or(l, |x| x.0).to_string())
                        .collect();
                    done.lock().unwrap().push((hash, outcome, first));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort();
    let results: Vec<(String, Outcome)> = done.iter().map(|(h, o, _)| (h.clone(), *o)).collect();
    for (outcome, n) in totals(&results) {
        println!("{}: {n}", outcome.name());
    }
    let failed = failures(&results, &exceptions);
    for f in &failed {
        println!("{f}");
        for (_, _, lines) in done.iter().filter(|d| f.starts_with(&d.0)) {
            lines.iter().for_each(|l| println!("    {l}"));
        }
    }
    assert!(failed.is_empty(), "{} files fail", failed.len());
}
