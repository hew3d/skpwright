//! The census over a directory of files (design D16): how each child run is
//! classed, the exceptions file, what fails, and how a child is started.
//! `tests/census_collection.rs` uses the same module over the collection.
//!
//! # Interfaces `tests/common/census_directory.rs` provides
//!
//! ```ignore
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
//! pub enum Outcome { Clean, Loss, InPart, Named, NotWritten, NotSketchUp, Refused, OverLimit }
//!
//! /// The exceptions file: `<64 hex digits> <outcome> <reason>` per line,
//! /// `#` lines and blank lines skipped. The outcome is `in-part`,
//! /// `named`, `not-written`, `over-limit` or `refused`. A line without all three, with another
//! /// outcome or with another first word is an error.
//! pub struct Exception { pub outcome: Outcome, pub reason: String }
//! pub fn parse_exceptions(text: &str) -> Result<BTreeMap<String, Exception>, String>;
//! /// The outcome of one child run of the census example: its exit code
//! /// (`None` when a signal ended it) and what it printed.
//! pub fn classify(code: Option<i32>, stdout: &str) -> Outcome;
//! /// One message per failing file, each holding its hash. `results` is
//! /// (SHA-256, outcome) per file.
//! pub fn failures(results: &[(String, Outcome)],
//!     exceptions: &BTreeMap<String, Exception>) -> Vec<String>;
//! /// The files of each outcome, every outcome a key, 0 included.
//! pub fn totals(results: &[(String, Outcome)]) -> BTreeMap<Outcome, usize>;
//! /// The census example: `named` (`SKPWRIGHT_CENSUS_BIN`) if given, else
//! /// `target/release/examples/census` under `workspace`. An error that says
//! /// so when the file is not there.
//! pub fn census_bin(named: Option<&Path>, workspace: &Path) -> Result<PathBuf, String>;
//! /// The child's command line. With `systemd`: `systemd-run --user --scope
//! /// -q -p MemoryMax=<memory> timeout <seconds> <bin> ... <file>`; without,
//! /// no memory limit (how the time limit is applied is free).
//! /// Every `.skp` under `root`, sorted. A directory or an entry that
//! /// cannot be read, the root included, is an error.
//! pub fn skp_files(root: &Path) -> Result<Vec<PathBuf>, String>;
//! /// Run one child and give its exit code (`None` when a signal ended it)
//! /// and output, killed after about `seconds`. The child gets a new
//! /// directory of its own under `scratch_root` as
//! /// `SKPWRIGHT_CENSUS_SCRATCH`, removed however the child ends.
//! pub fn run_child(line: &[OsString], scratch_root: &Path, seconds: u64)
//!     -> (Option<i32>, String);
//! pub fn command_line(bin: &Path, file: &Path, memory: &str, seconds: u64,
//!     systemd: bool) -> Vec<OsString>;
//! ```
//!
//! The lines of the census example that `classify` reads are those it prints
//! now, `# N compared, M skipped, K losses` and
//! `# skipped\t<name>\t<why>`, with `<why>` one of `read in part`,
//! `named differences`, `not written: ...`, `refused: ...` and
//! `not SketchUp`.
//!
//! A loss fails whether or not the file is listed. A refused file fails
//! unless it is listed as `refused`. A listed file whose outcome is not the
//! one its line names fails.
//!
//! `tests/census_exceptions.txt` is committed. `tests/census_collection.rs`
//! walks and runs through `skp_files` and `run_child`.
#![cfg(feature = "unstable")]

#[path = "common/census_directory.rs"]
mod directory;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;

use directory::*;

fn hash(c: char) -> String {
    c.to_string().repeat(64)
}

fn results(v: &[(char, Outcome)]) -> Vec<(String, Outcome)> {
    v.iter().map(|&(c, o)| (hash(c), o)).collect()
}

fn listed(v: &[(char, Outcome)]) -> BTreeMap<String, Exception> {
    v.iter()
        .map(|&(c, outcome)| {
            let reason = "why".to_string();
            (hash(c), Exception { outcome, reason })
        })
        .collect()
}

#[test]
fn the_exceptions_file_holds_a_hash_an_outcome_and_a_reason_per_line() {
    let text = format!(
        "# comment\n\n{}  in-part  unknown archive entry\n{} over-limit 9 GiB\n\
         {} refused Damaged\n{}  named  edited\n{}  not-written  no release\n",
        hash('a'),
        hash('b'),
        hash('c'),
        hash('d'),
        hash('e')
    );
    let e = parse_exceptions(&text).unwrap();
    assert_eq!(e.len(), 5);
    for (c, outcome, reason) in [
        ('a', Outcome::InPart, "unknown archive entry"),
        ('b', Outcome::OverLimit, "9 GiB"),
        ('c', Outcome::Refused, "Damaged"),
        ('d', Outcome::Named, "edited"),
        ('e', Outcome::NotWritten, "no release"),
    ] {
        assert_eq!(e[&hash(c)].outcome, outcome);
        assert_eq!(e[&hash(c)].reason, reason);
    }
    let a = hash('a');
    for bad in [
        format!("{a}\n"),
        format!("{a}  in-part\n"),
        format!("{a}  read in part, without an outcome\n"),
        format!("{a}  loss  a loss is never excused\n"),
        format!("{a}  clean  nothing to excuse\n"),
        "abc  in-part  too short\n".to_string(),
        format!("{}  in-part  not hex\n", hash('z')),
        "corpus/some-file.skp  in-part  a name\n".to_string(),
        format!("{a}  in-part  once\n{a}  in-part  twice\n"),
        format!("{a}  in-part  once\n{}  refused  twice\n", a.to_uppercase()),
    ] {
        assert!(parse_exceptions(&bad).is_err(), "{bad}");
    }
}

#[test]
fn the_committed_exceptions_file_parses() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/census_exceptions.txt");
    let text = std::fs::read_to_string(path).expect("tests/census_exceptions.txt");
    parse_exceptions(&text).unwrap();
}

#[test]
fn a_child_run_is_classed_by_its_exit_and_summary() {
    let done = |losses: u32| format!("# aggregate: x\n# 1 compared, 0 skipped, {losses} losses\n");
    let skipped =
        |why: &str| format!("# skipped\t/d/x.skp\t{why}\n# 0 compared, 1 skipped, 0 losses\n");
    assert_eq!(classify(Some(0), &done(0)), Outcome::Clean);
    assert_eq!(classify(Some(0), &done(3)), Outcome::Loss);
    assert_eq!(classify(Some(0), &skipped("read in part")), Outcome::InPart);
    let in_part = |losses: u32| {
        format!("# skipped\t/d/x.skp\tread in part\n# 1 compared, 0 skipped, {losses} losses\n")
    };
    assert_eq!(classify(Some(0), &in_part(0)), Outcome::InPart);
    assert_eq!(classify(Some(0), &in_part(1)), Outcome::Loss);
    assert_eq!(
        classify(Some(0), &skipped("refused: damaged")),
        Outcome::Refused
    );
    assert_eq!(
        classify(Some(0), &skipped("not SketchUp")),
        Outcome::NotSketchUp
    );
    assert_eq!(
        classify(Some(0), &skipped("not written: no release for {21.0.0}")),
        Outcome::NotWritten
    );
    assert_eq!(
        classify(
            Some(0),
            &skipped("read in part, not written: no release for {21.0.0}")
        ),
        Outcome::Loss,
        "listed for a file read whole only"
    );
    let named = |losses: u32| {
        format!(
            "# skipped\t/d/x.skp\tnamed differences\n\
             # 1 compared, 0 skipped, {losses} losses\n"
        )
    };
    assert_eq!(classify(Some(0), &named(0)), Outcome::Named);
    assert_eq!(classify(Some(0), &named(1)), Outcome::Loss);
    for code in [Some(124), Some(137), None] {
        assert_eq!(classify(code, ""), Outcome::OverLimit, "{code:?}");
    }
    assert_ne!(classify(Some(101), ""), Outcome::Clean, "a panic");
    assert_ne!(classify(Some(0), ""), Outcome::Clean, "no summary");
}

const LISTABLE: [Outcome; 5] = [
    Outcome::InPart,
    Outcome::Named,
    Outcome::NotWritten,
    Outcome::OverLimit,
    Outcome::Refused,
];

#[track_caller]
fn fails_once(r: &[(String, Outcome)], e: &BTreeMap<String, Exception>) {
    let f = failures(r, e);
    assert_eq!(f.len(), 1, "{r:?}: {f:?}");
    assert!(f[0].contains(&hash('a')), "{f:?}");
}

#[test]
fn a_file_with_an_outcome_a_line_can_name_fails_unless_listed() {
    for o in LISTABLE {
        let r = results(&[('a', o), ('b', Outcome::Clean)]);
        fails_once(&r, &BTreeMap::new());
        let e = listed(&[('a', o)]);
        assert_eq!(failures(&r, &e), Vec::<String>::new(), "{o:?}");
    }
}

#[test]
fn a_listed_file_with_another_outcome_than_its_line_fails() {
    for line in LISTABLE {
        for now in LISTABLE.into_iter().chain([Outcome::NotSketchUp]) {
            if now != line {
                fails_once(&results(&[('a', now)]), &listed(&[('a', line)]));
            }
        }
    }
}

#[test]
fn a_loss_fails_whatever_the_file_is_listed_as() {
    let r = results(&[('a', Outcome::Loss)]);
    fails_once(&r, &BTreeMap::new());
    for line in LISTABLE {
        fails_once(&r, &listed(&[('a', line)]));
    }
}

#[test]
fn a_clean_file_and_one_that_is_not_a_model_fail_nothing() {
    let r = results(&[('a', Outcome::Clean), ('b', Outcome::NotSketchUp)]);
    assert_eq!(failures(&r, &BTreeMap::new()), Vec::<String>::new());
}

#[test]
fn a_listed_file_that_now_passes_fails_and_one_not_there_is_ignored() {
    let r = results(&[('a', Outcome::Clean), ('b', Outcome::InPart)]);
    let e = listed(&[
        ('a', Outcome::InPart),
        ('b', Outcome::InPart),
        ('d', Outcome::Refused),
    ]);
    fails_once(&r, &e);
}

#[test]
fn the_totals_name_every_outcome() {
    let t = totals(&results(&[
        ('a', Outcome::Clean),
        ('b', Outcome::Clean),
        ('c', Outcome::Loss),
    ]));
    let want = [
        (Outcome::Clean, 2),
        (Outcome::Loss, 1),
        (Outcome::InPart, 0),
        (Outcome::Named, 0),
        (Outcome::NotWritten, 0),
        (Outcome::NotSketchUp, 0),
        (Outcome::Refused, 0),
        (Outcome::OverLimit, 0),
    ];
    assert_eq!(t, BTreeMap::from(want));
}

#[test]
fn the_census_binary_is_the_named_one_or_the_release_example() {
    let dir = std::env::temp_dir().join(format!("skp-census-dir-{}", std::process::id()));
    let built = dir.join("target/release/examples/census");
    std::fs::create_dir_all(built.parent().unwrap()).unwrap();
    let missing = census_bin(None, &dir).unwrap_err();
    assert!(missing.contains("census"), "{missing}");
    std::fs::write(&built, b"").unwrap();
    assert_eq!(census_bin(None, &dir).unwrap(), built);
    let other = dir.join("other");
    assert!(
        census_bin(Some(&other), &dir).is_err(),
        "a named binary that is not there does not fall back"
    );
    std::fs::write(&other, b"").unwrap();
    assert_eq!(census_bin(Some(&other), &dir).unwrap(), other);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_child_has_a_memory_limit_only_where_systemd_runs_it() {
    let (bin, file) = (Path::new("/b/census"), Path::new("/d/x.skp"));
    let c = command_line(bin, file, "8G", 1200, true);
    let start: Vec<OsString> = [
        "systemd-run",
        "--user",
        "--scope",
        "-q",
        "-p",
        "MemoryMax=8G",
        "timeout",
        "1200",
        "/b/census",
    ]
    .map(OsString::from)
    .to_vec();
    assert_eq!(&c[..start.len()], &start[..]);
    assert_eq!(c.last(), Some(&OsString::from("/d/x.skp")));
    let c = command_line(bin, file, "8G", 1200, false);
    assert!(c.iter().all(|a| {
        let a = a.to_string_lossy();
        a != "systemd-run" && !a.starts_with("MemoryMax")
    }));
    assert!(c.iter().any(|a| a == "/b/census"));
}

/// A file no release can be written for is listed until a write of it
/// starts to succeed, with a loss or without.
#[test]
fn a_file_listed_as_not_written_fails_once_it_is_written() {
    let e = listed(&[('a', Outcome::NotWritten)]);
    let r = results(&[('a', Outcome::NotWritten)]);
    assert_eq!(failures(&r, &e), Vec::<String>::new());
    for now in [Outcome::Clean, Outcome::Loss, Outcome::InPart] {
        fails_once(&results(&[('a', now)]), &e);
    }
}

/// An empty directory of this test's own.
fn fresh(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("skp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_walk_finds_every_skp_and_refuses_a_missing_root() {
    let dir = fresh("walk");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for f in ["sub/b.SKP", "a.skp", "c.txt"] {
        std::fs::write(dir.join(f), b"").unwrap();
    }
    assert_eq!(
        skp_files(&dir).unwrap(),
        vec![dir.join("a.skp"), dir.join("sub/b.SKP")]
    );
    assert!(skp_files(&dir.join("absent")).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

/// A part of the collection that cannot be listed must not be left out in
/// silence.
#[cfg(unix)]
#[test]
fn the_walk_fails_on_a_directory_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fresh("unreadable");
    let shut = dir.join("shut");
    std::fs::create_dir_all(&shut).unwrap();
    std::fs::write(dir.join("a.skp"), b"").unwrap();
    let mode = |m| std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    // The superuser reads it all the same: nothing to show then.
    let denied = std::fs::read_dir(&shut).is_err();
    let got = skp_files(&dir);
    mode(0o755);
    std::fs::remove_dir_all(dir).unwrap();
    if denied {
        assert!(got.is_err(), "{got:?}");
    }
}

#[cfg(unix)]
fn shell(script: &str) -> Vec<OsString> {
    ["sh", "-c", script].map(OsString::from).to_vec()
}

#[cfg(unix)]
#[test]
fn a_child_has_its_own_scratch_and_none_is_left_when_it_is_killed() {
    let root = fresh("scratch");
    let left = || std::fs::read_dir(&root).unwrap().count();
    let write = "d=$SKPWRIGHT_CENSUS_SCRATCH; mkdir -p \"$d/run\"; \
                 echo x > \"$d/run/leaves\"; printf '%s' \"$d\"";
    let (code, first) = run_child(&shell(write), &root, 30);
    assert_eq!(code, Some(0));
    assert!(Path::new(&first).starts_with(&root), "{first}");
    assert_ne!(Path::new(&first), root, "its own directory");
    assert_eq!(left(), 0, "after a clean end");
    let (_, second) = run_child(&shell(write), &root, 30);
    assert_ne!(first, second);

    let killed = format!("{write}; kill -9 $$");
    let (code, out) = run_child(&shell(&killed), &root, 30);
    assert_eq!(code, None, "{out}");
    assert_eq!(left(), 0, "after a kill");

    // A crash is no limit reached.
    let (code, _) = run_child(&shell("kill -SEGV $$"), &root, 30);
    assert_eq!(code, Some(139));
    assert_eq!(classify(code, ""), Outcome::Loss);
    std::fs::remove_dir_all(root).unwrap();
}
