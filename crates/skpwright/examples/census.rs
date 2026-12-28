//! The census (`docs/DEVELOPMENT.md`): each file compared with what
//! Skpwright writes back from it, leaf by leaf.
//!
//! ```text
//! cargo run --release -p skpwright --features unstable --example census -- [--via] [--summary] PATH...
//! ```
//!
//! A `PATH` is a file or a directory, every `.skp` under which is read.
//! Each file is written at its own release (an archive file at its build
//! row) and compared with the source. With `--via` it is first written
//! through the other container (a stream file at the latest release, an
//! archive file at 2017) and read again; that mode reports and is not a
//! test. One line per difference: file, class, kind, path, owner, source
//! value and written value. Then an aggregate by class, path and kind:
//! files, occurrences, a sample and two example files, then the kinds of
//! the notes the writes returned with the number of files and an example,
//! then one `# unusual <class>` line per class of unusual value read (files,
//! values and two example files) and one `# constant skipped <class>` line
//! per class of constant read as lost, both over skipped files too.
//! A file read in part is compared too: `# skipped` names it, for what the
//! read skipped, and it counts as compared. A file whose differences
//! `tests/census_differences.txt` names is held to that list: the named ones
//! are allowed, and a line of the list that no longer applies is a loss.
//! Where `tests/census_exceptions.txt` lists the file as `named`,
//! `# skipped` says `named differences`.
//! `--summary` prints the aggregate, the notes and those two only, and the
//! number of files of each outcome.
//!
//! Each file's leaves are kept under `SKPWRIGHT_CENSUS_SCRATCH` (default:
//! the system's temporary directory) while it is compared.
//! `SKPWRIGHT_CENSUS_TRACE=1` prints the memory used after each pass.
//!
//! ```text
//! cargo run --release -p skpwright --features unstable --example census -- catalogue PATH...
//! ```
//!
//! `catalogue` prints the tables of `archive_catalogue.rs` (design D8):
//! every (parent, tag) pair of `model.dat` and of `meta/meta.dat`, and every
//! entry-name pattern, that an archive file under the paths holds or that
//! the archive writer writes from any file under them at any build row.

#[path = "../tests/common/census.rs"]
mod census;
#[path = "../tests/common/census_directory.rs"]
mod directory;
#[path = "../tests/common/pinned.rs"]
mod pinned;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

use census::{
    census, corpus_root, excuse_listed, show, skp_files, Class, Reported, Skip, Tally, NOT_SKETCHUP,
};
use directory::Outcome;

/// The tables of `archive_catalogue.rs` from `files` and their writes. The
/// pair (0x7158, 0x2135) of `MODEL_PAIRS` is added there by hand and is not
/// printed here: keep it when pasting.
fn catalogue(files: &[PathBuf]) {
    use skpwright::unstable::census::catalogue;
    use skpwright::unstable::raw::RawModel;
    use skpwright::unstable::{ArchiveTarget, Build};
    let mut tables: [std::collections::BTreeSet<String>; 3] = Default::default();
    let mut add = |bytes: &[u8]| {
        if let Ok(found) = catalogue(bytes) {
            for (table, lines) in tables.iter_mut().zip(found) {
                table.extend(lines);
            }
        }
    };
    let env = skpwright::WriteEnv::new(census::CLOCK, 0);
    let (mut read, mut written) = (0, 0);
    for f in files {
        let Ok(bytes) = std::fs::read(f) else {
            continue;
        };
        add(&bytes);
        read += 1;
        let Ok(Ok(raw)) = catch_unwind(|| RawModel::parse(&bytes)) else {
            continue;
        };
        let targets = std::iter::once(ArchiveTarget::ByContent)
            .chain(Build::rows().iter().map(|b| ArchiveTarget::Build(*b)));
        for target in targets {
            let got = catch_unwind(AssertUnwindSafe(|| raw.to_archive_with(target, env)));
            if let Ok(Ok((w, _))) = got {
                add(&w);
                written += 1;
            }
        }
    }
    let [model, meta, entries] = tables;
    println!("// {read} files read, {written} written");
    for (name, ty, lines) in [
        ("MODEL_PAIRS", "(u16, u16)", model),
        ("META_PAIRS", "(u16, u16)", meta),
        ("ENTRY_PATTERNS", "&str", entries),
    ] {
        println!("pub(crate) const {name}: &[{ty}] = &[");
        for l in lines {
            println!("    {l},");
        }
        println!("];");
    }
}

/// By class: files, values and two example files.
type Classes = std::collections::BTreeMap<String, (usize, usize, Vec<String>)>;

/// Add the classes of one file, `name`.
fn count(into: &mut Classes, found: &std::collections::BTreeMap<String, usize>, name: &str) {
    for (class, values) in found {
        let e = into.entry(class.clone()).or_default();
        e.0 += 1;
        e.1 += values;
        if e.2.len() < 2 {
            e.2.push(name.to_string());
        }
    }
}

/// `docs/UNDECODED.md`, over the corpus.
fn undecoded() {
    let root = corpus_root();
    let mut ledger = skpwright::unstable::undecoded::Ledger::default();
    for f in skp_files(&root) {
        let name = f.strip_prefix(&root).unwrap_or(&f).display().to_string();
        let Ok(bytes) = std::fs::read(&f) else {
            eprintln!("{name}: unreadable");
            std::process::exit(1);
        };
        if let Err(e) = ledger.add(&name, &bytes) {
            eprintln!("{name}: {e}");
            std::process::exit(1);
        }
    }
    print!("{}{}", ledger.document(), reported_not_read());
}

/// The keys of SketchUp's content dumps that no getter gives, as the
/// section that follows the ledger's table.
fn reported_not_read() -> String {
    let mut out = String::from(
        "\n## Reported by SketchUp, not read\n\n\
         Keys that SketchUp's content dumps report and no public getter gives, \
         from `crates/skpwright/tests/read_truth_gaps.txt`.\n\n",
    );
    for line in include_str!("../tests/read_truth_gaps.txt").lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, what) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        out.push_str(&format!("- `{key}`: {}\n", what.trim()));
    }
    out
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("undecoded") {
        undecoded();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("catalogue") {
        let files: Vec<PathBuf> = std::env::args()
            .skip(2)
            .map(PathBuf::from)
            .flat_map(|p| if p.is_dir() { skp_files(&p) } else { vec![p] })
            .collect();
        catalogue(&files);
        return;
    }
    let mut via = false;
    let mut summary = false;
    let mut paths = Vec::new();
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--via" => via = true,
            "--summary" => summary = true,
            _ => paths.push(PathBuf::from(a)),
        }
    }
    if paths.is_empty() {
        eprintln!("usage: census [--via] [--summary] PATH...");
        std::process::exit(2);
    }
    let files: Vec<PathBuf> = paths
        .iter()
        .flat_map(|p| {
            if p.is_dir() {
                skp_files(p)
            } else {
                vec![p.clone()]
            }
        })
        .collect();
    let mut tally = Tally::default();
    let mut compared = 0;
    let mut losses = 0;
    let mut skipped: Vec<String> = Vec::new();
    let mut in_part: Vec<String> = Vec::new();
    let mut named: Vec<String> = Vec::new();
    let mut stale: Vec<String> = Vec::new();
    let exceptions = directory::parse_exceptions(include_str!("../tests/census_exceptions.txt"))
        .unwrap_or_else(|e| panic!("{e}"));
    let mut outcomes: Vec<(String, Outcome)> = Vec::new();
    let mut notes: std::collections::BTreeMap<String, (usize, String)> = Default::default();
    let (mut unusual, mut lost) = (Classes::new(), Classes::new());
    let mut report = |r: &Reported, name: &str| {
        count(&mut unusual, &r.unusual, name);
        count(&mut lost, &r.lost, name);
    };
    for f in &files {
        let name = f.display().to_string();
        let bytes = match std::fs::read(f) {
            Ok(b) => b,
            Err(e) => {
                skipped.push(format!("{name}\tunreadable: {e}"));
                continue;
            }
        };
        let got = catch_unwind(AssertUnwindSafe(|| census(&bytes, via, &name)));
        let mut c = match got {
            Ok(Ok(c)) => c,
            Ok(Err(s)) => {
                if let Some(r) = s.reported() {
                    report(r, &name);
                }
                outcomes.push((
                    name.clone(),
                    match &s {
                        Skip::Refused(why) if why == NOT_SKETCHUP => Outcome::NotSketchUp,
                        Skip::Refused(_) => Outcome::Refused,
                        Skip::NotWritten(_, r) if !r.in_part => Outcome::NotWritten,
                        _ => Outcome::Loss,
                    },
                ));
                skipped.push(match s {
                    Skip::Refused(why) if why == NOT_SKETCHUP => format!("{name}\t{why}"),
                    Skip::Refused(why) => format!("{name}\trefused: {why}"),
                    Skip::NotWritten(why, r) if r.in_part => {
                        format!("{name}\tread in part, not written: {why}")
                    }
                    Skip::NotWritten(why, _) => format!("{name}\tnot written: {why}"),
                    Skip::NoLeaves(why, _) => format!("{name}\tno leaves: {why}"),
                });
                continue;
            }
            Err(_) => {
                outcomes.push((name.clone(), Outcome::Loss));
                skipped.push(format!("{name}\tpanicked"));
                continue;
            }
        };
        compared += 1;
        report(&c.reported, &name);
        let hash = pinned::sha256(&bytes);
        let mut unmet = excuse_listed(&hash, c.in_part, &mut c.diffs);
        if via {
            // The list is of a write at the file's own release.
            unmet.clear();
        }
        let listed = (exceptions.get(&hash)).is_some_and(|e| e.outcome == Outcome::Named);
        if listed {
            named.push(name.clone());
        } else if c.in_part {
            in_part.push(name.clone());
        }
        let mut kinds: Vec<String> = c.notes.iter().map(|k| format!("{k:?}")).collect();
        kinds.sort();
        kinds.dedup();
        for k in kinds {
            let e = notes.entry(k).or_insert((0, name.clone()));
            e.0 += 1;
        }
        if !summary {
            for d in &c.diffs {
                println!(
                    "{name}\t{:?}\t{}\t{}\t{}\t{} -> {}",
                    d.class,
                    d.kind(),
                    d.path,
                    d.owner.map_or("-".to_string(), |o| format!("{o:#x}")),
                    show(&d.source),
                    show(&d.written)
                );
            }
        }
        let lost_here = c.diffs.iter().filter(|d| d.class == Class::Loss).count() + unmet.len();
        stale.extend(unmet.iter().map(|why| format!("{why}\t{name}")));
        losses += lost_here;
        let outcome = match lost_here {
            0 if listed => Outcome::Named,
            0 if c.in_part => Outcome::InPart,
            0 => Outcome::Clean,
            _ => Outcome::Loss,
        };
        outcomes.push((name.clone(), outcome));
        tally.add(&name, &c.diffs);
    }
    println!("# aggregate: class, files, occurrences, kind, path, sample, examples");
    for l in tally.lines() {
        println!("{l}");
    }
    for s in &stale {
        println!("Loss\tcensus_differences.txt\t{s}");
    }
    for (k, (n, example)) in &notes {
        println!("# note\t{k}\t{n} files\t{example}");
    }
    for (kind, classes) in [("unusual", &unusual), ("constant skipped", &lost)] {
        for (class, (files, values, examples)) in classes {
            let examples = examples.join("\t");
            println!("# {kind} {class}: {files} files, {values} values\t{examples}");
        }
    }
    for s in &skipped {
        println!("# skipped\t{s}");
    }
    for name in &in_part {
        println!("# skipped\t{name}\tread in part");
    }
    for name in &named {
        println!("# skipped\t{name}\tnamed differences");
    }
    if summary {
        for (outcome, n) in directory::totals(&outcomes) {
            println!("# outcome\t{}\t{n}", outcome.name());
        }
    }
    println!(
        "# {compared} compared, {} skipped, {losses} losses",
        skipped.len()
    );
}
