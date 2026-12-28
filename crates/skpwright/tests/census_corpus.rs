//! The census over the corpus (`docs/design` D2): every `.skp` under
//! `corpus/` is written at its own release (an archive file at its build
//! row) and compared with the source leaf by leaf. A difference that is not
//! identity, rounding, noted or allowed is a loss and fails the test. So
//! does a file read in part that `census_exceptions.txt` does not list.
//!
//! The whole corpus takes well under a minute in release mode, so every
//! file runs.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
#[path = "common/census_directory.rs"]
mod directory;
#[path = "common/pinned.rs"]
mod pinned;

use std::collections::BTreeMap;

use census::*;

#[test]
fn the_corpus_writes_back_at_its_own_release_without_loss() {
    let files = skp_files(&corpus_root());
    assert!(
        files.len() > 700,
        "the corpus is found: {} files",
        files.len()
    );
    let root = corpus_root();
    let mut tally = Tally::default();
    let mut per_class: BTreeMap<Class, usize> = BTreeMap::new();
    let mut compared = 0;
    let listed = directory::parse_exceptions(include_str!("census_exceptions.txt")).unwrap();
    let (mut in_part, mut unlisted) = (Vec::new(), Vec::new());
    let mut stale = Vec::new();
    let mut refused = Vec::new();
    // The version label is identity only for a file written at another
    // row than its own (IDENTITY, LABEL_PATHS): at its own row it compares
    // equal, and a difference is a loss.
    let mut label_at_own_row = Vec::new();
    for f in &files {
        let name = f.strip_prefix(&root).unwrap_or(f).display().to_string();
        let bytes = std::fs::read(f).expect("read a corpus file");
        match census(&bytes, false, &name) {
            Ok(mut c) => {
                compared += 1;
                let hash = pinned::sha256(&bytes);
                let unmet = excuse_listed(&hash, c.in_part, &mut c.diffs);
                stale.extend(unmet.into_iter().map(|why| format!("{name}: {why}")));
                if c.in_part {
                    let line = listed.get(&hash).map(|e| e.outcome);
                    if line != Some(directory::Outcome::InPart) {
                        unlisted.push(name.clone());
                    }
                    in_part.push(name.clone());
                }
                if c.own_row {
                    label_at_own_row.extend(
                        c.diffs
                            .iter()
                            .filter(|d| LABEL_PATHS.contains(&d.path.as_str()))
                            .map(|d| format!("{name}: {}", d.path)),
                    );
                }
                for d in &c.diffs {
                    *per_class.entry(d.class).or_default() += 1;
                }
                tally.add(&name, &c.diffs);
            }
            Err(s) => refused.push(format!("{name}: {s:?}")),
        }
    }
    println!("files compared: {compared}");
    println!("read in part: {} {in_part:?}", in_part.len());
    println!("skipped: {} {refused:?}", refused.len());
    println!("differences per class: {per_class:?}");
    println!(
        "constants: IDENTITY {}, ROUNDING {} paths, NOTED_PATHS {}, ALLOWED {}",
        IDENTITY.len(),
        ROUNDING.paths.len(),
        NOTED_PATHS.len(),
        ALLOWED.len()
    );
    let losses: Vec<String> = tally
        .lines()
        .into_iter()
        .filter(|l| l.starts_with("Loss\t"))
        .collect();
    println!("loss rows: class, files, occurrences, kind, path, sample, examples");
    for l in &losses {
        println!("{l}");
    }
    // At its own row such a difference is a loss, counted below.
    println!("label differences at the file's own row: {label_at_own_row:?}");
    assert!(
        refused.is_empty(),
        "every corpus file reads, is written and is compared: {refused:?}"
    );
    assert!(
        stale.is_empty(),
        "census_differences.txt no longer applies: {stale:?}"
    );
    assert!(
        unlisted.is_empty(),
        "read in part and not listed: {unlisted:?}"
    );
    assert_eq!(
        per_class.get(&Class::Loss).copied().unwrap_or(0),
        0,
        "{} loss rows above",
        losses.len()
    );
}
