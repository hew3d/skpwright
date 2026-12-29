//! Deterministic mutation-fuzz smoke test: damaged files may be refused but
//! must never panic any public entry point that takes bytes.

// The bodies the fuzz targets share, declared here so that the ordinary
// checks compile and lint them.
#[cfg(feature = "unstable")]
// The interpreter fills one field at a time, and the pinned lints would
// ask for newer std calls than the library's own toolchain floor has.
#[allow(clippy::field_reassign_with_default, clippy::manual_is_multiple_of)]
mod hostile;

// The generated inputs and what is expected of each.
#[cfg(feature = "unstable")]
#[path = "hostile/expect.rs"]
mod expect;
#[cfg(feature = "unstable")]
#[path = "hostile/generate.rs"]
mod generate;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn samples() -> Vec<(String, Vec<u8>)> {
    let root = corpus_dir();
    let mut names: Vec<String> = ["3", "4", "5", "6", "7", "8"]
        .iter()
        .chain(
            [
                "2013", "2014", "2015", "2016", "2017", "2018", "2019", "2020", "2026",
            ]
            .iter(),
        )
        .map(|d| format!("{d}/box.skp"))
        .collect();
    let mut small: Vec<(u64, String)> = std::fs::read_dir(root.join("2027"))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "skp"))
                .map(|e| {
                    let len = e.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
                    (len, format!("2027/{}", e.file_name().to_string_lossy()))
                })
                .collect()
        })
        .unwrap_or_default();
    small.sort();
    names.extend(small.into_iter().take(3).map(|(_, n)| n));
    // The smallest save of each year from 2021 to 2025: third-party
    // files under their own names.
    for year in ["2021", "2022", "2023", "2024", "2025"] {
        let smallest = std::fs::read_dir(root.join(year))
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "skp"))
            .min_by_key(|e| {
                let len = e.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
                (len, e.file_name())
            });
        names.extend(smallest.map(|e| format!("{year}/{}", e.file_name().to_string_lossy())));
    }
    names
        .into_iter()
        .filter_map(|n| std::fs::read(root.join(&n)).ok().map(|d| (n, d)))
        .collect()
}

/// Every public bytes entry point; a panic is reported with its name.
fn exercise(d: &[u8], with_records: bool) -> Result<(), String> {
    fn run<T>(name: &str, f: impl FnOnce() -> T) -> Result<(), String> {
        catch_unwind(AssertUnwindSafe(|| {
            let _ = f();
        }))
        .map_err(|_| format!("panic in {name}"))
    }
    run("Model::parse", || {
        if let Ok(m) = skpwright::unstable::raw::RawModel::parse(d) {
            let _ = m.to_json();
            let _ = m.mesh_json();
        }
    })?;
    run("verify", || skpwright::verify(d))?;
    // Rendering the record dump takes ~0.1 s per stream file, so it runs
    // on a subset of the mutations.
    if with_records {
        run("records", || skpwright::unstable::records(d))?;
    }
    run("header_info", || skpwright::unstable::header_info(d))?;
    run("StreamDocument::open", || {
        if let Ok(doc) = skpwright::unstable::StreamDocument::open(d) {
            let _ = doc.verify();
            let _ = doc.model();
        }
    })?;
    run("Document::open", || {
        if let Ok(mut doc) = skpwright::unstable::ArchiveDocument::open(d) {
            let _ = doc.verify(d);
            let _ = doc.model();
            let _ = doc.tree();
        }
    })
}

fn mutate(rng: &mut Rng, src: &[u8]) -> (String, Vec<u8>) {
    let mut d = src.to_vec();
    match rng.below(3) {
        0 => {
            let i = rng.below(d.len());
            let bit = 1u8 << rng.below(8);
            d[i] ^= bit;
            (format!("flip byte {i} bit {bit:#x}"), d)
        }
        1 => {
            let n = rng.below(d.len());
            d.truncate(n);
            (format!("truncate at {n}"), d)
        }
        _ => {
            let i = rng.below(d.len().saturating_sub(4).max(1));
            let v = rng.next().to_le_bytes();
            let n = 4.min(d.len() - i);
            d[i..i + n].copy_from_slice(&v[..n]);
            (format!("overwrite 4 bytes at {i} with {:02x?}", &v[..4]), d)
        }
    }
}

#[test]
fn mutated_corpus_files_never_panic() {
    let mut failures = Vec::new();
    let samples = samples();
    assert_eq!(samples.len(), 23, "corpus samples missing");
    for (name, src) in &samples {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ src.len() as u64);
        exercise(src, true).unwrap_or_else(|e| failures.push(format!("{name} unmutated: {e}")));
        for k in 0..300 {
            let (what, d) = mutate(&mut rng, src);
            if let Err(e) = exercise(&d, k % 25 == 0) {
                failures.push(format!("{name}: {what}: {e}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} panics:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
