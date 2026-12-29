//! Production-scale models and crawled collections that cannot ship in
//! the corpus (third-party files without redistribution rights).
//!
//! `SKPWRIGHT_EXTERNAL_MODELS=<dir>` reads every `.skp` file under the
//! directory (every name ending `.skp`, `~.skp` excepted) once and
//! classifies it.
//! Unset, the run is skipped and the test passes. Files over 100 MiB are
//! skipped and counted unless `SKPWRIGHT_EXTERNAL_LARGE=1`.
//!
//! The run accepts
//! - a file that is not a SketchUp file (no known container,
//!   `Model::parse` refuses it, and it does not begin with the
//!   `SketchUp Model` string record);
//! - a refused file (a known container that `verify` rejects, or a file
//!   that begins with that record and has no known container) whose
//!   SHA-256 is in `tests/external_exceptions.txt`;
//! - a file that reads: `verify` passes, and a stream file reads whole by
//!   the grammar with no desync, some definition or geometry, a camera,
//!   and an edge or an arc on every radial dimension, or an archive file
//!   parses with some definition or geometry;
//! - a stream file that reads in part (a `Skipped` or other desync
//!   diagnostic; a kept `UnusualValue` is not one) and misses nothing
//!   else, whose SHA-256 is listed `in-part` in
//!   `tests/census_exceptions.txt`.
//!
//! Every file that reads is also measured with `unstable::costs`: the work
//! and memory of its read, the work of `validate`, and the work and memory
//! of `mesh_json`. Each must be at most a quarter of the matching default
//! of `ReadOptions`, and the run prints the largest of each.
//!
//! It fails on a panic, a file that takes over 120 seconds, a file whose
//! `verify` passes and that misses any condition above, a refused file
//! that is not on the exceptions list, a listed file whose `verify`
//! passes (the list would be stale), and fewer than 20 files read. Every
//! file is examined before the run fails; it prints the count of each
//! outcome and then each failing file with its SHA-256, path and message.
//!
//! The exceptions list holds one SHA-256 per line and no names, after
//! comment lines starting `#`. A listed file that is not in the directory
//! is ignored.
//!
//! The other tests here run without the variable: the classifier on
//! made-up inputs, and a check that the committed lists of pinned hashes
//! name no file.

mod common;
#[path = "common/census_directory.rs"]
mod directory;

use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

use common::sha256;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{costs, Costs};
use skpwright::{Container, Diagnostic, ReadOptions};

/// Files read, below which the directory is taken to be the wrong one.
const MINIMUM_READ: usize = 20;
/// Files larger than this are skipped unless asked for.
const SIZE_LIMIT: u64 = 100 * 1024 * 1024;
/// The wall-clock time allowed for one file.
const TIME_LIMIT: Duration = Duration::from_secs(120);
/// The stack of the thread that reads one file, above the 2 MiB a thread
/// has by default: an overflow would end the run.
const STACK: usize = 8 << 20;
/// Files read at once.
const WORKERS: usize = 4;

/// The `SketchUp Model` string record a file begins with (spec §2), in
/// UTF-16LE and in 8-bit. Spelled out here so that the check shares no
/// code with the reader's header parsing or container detection.
const HEADER_UTF16: &[u8] = b"\xff\xfe\xff\x0eS\0k\0e\0t\0c\0h\0U\0p\0 \0M\0o\0d\0e\0l\0";
const HEADER_8BIT: &[u8] = b"\x0eSketchUp Model";

/// What the content checks need of a parsed model.
struct Content {
    /// Read whole by the grammar.
    whole: bool,
    /// The first desync diagnostic.
    desync: Option<String>,
    /// Some definition or geometry.
    drawn: bool,
    camera: bool,
    /// The first radial dimension with neither an edge nor an arc.
    bare_radial: Option<u32>,
}

/// What reading one file gave.
struct Facts {
    /// The file begins with the `SketchUp Model` string record.
    header: bool,
    container: Container,
    parse: Result<Content, String>,
    verify: Result<(), String>,
}

#[derive(Debug, PartialEq)]
enum Outcome {
    NotSketchUp,
    Refused(String),
    ReadStream,
    ReadArchive,
    /// A stream file that reads with a desync diagnostic, which is held.
    InPart(String),
    Failure(String),
}

/// The first diagnostic that says part of the file was lost.
fn desync_of(diagnostics: &[Diagnostic]) -> Option<String> {
    diagnostics
        .iter()
        .find(|d| d.is_desync())
        .map(|d| format!("{d:?}"))
}

fn facts(data: &[u8]) -> Facts {
    let parse = Model::parse(data)
        .map_err(|e| e.to_string())
        .map(|m| Content {
            whole: m
                .diagnostics
                .iter()
                .any(|d| matches!(d, Diagnostic::WholeFile)),
            desync: desync_of(&m.diagnostics),
            drawn: !m.definitions.is_empty() || !m.geometry.is_empty(),
            camera: m.camera.is_some(),
            // A radial dimension names an edge of the measured curve, or holds
            // an arc record (§10.12).
            bare_radial: m
                .radial_dimensions
                .iter()
                .find(|d| d.edge.is_none() && d.arc.is_none())
                .map(|d| d.pid),
        });
    Facts {
        header: has_header(data),
        container: skpwright::detect_container(data),
        parse,
        verify: skpwright::verify(data).map_err(|e| e.to_string()),
    }
}

fn has_header(data: &[u8]) -> bool {
    data.starts_with(HEADER_UTF16) || data.starts_with(HEADER_8BIT)
}

fn classify(f: &Facts) -> Outcome {
    let fail = |m: &str| Outcome::Failure(m.to_string());
    if f.container == Container::Unknown {
        if f.header {
            return Outcome::Refused(
                "begins as a SketchUp file, and no container is detected".to_string(),
            );
        }
        return match f.parse {
            Err(_) => Outcome::NotSketchUp,
            Ok(_) => fail("parsed, though no container is known"),
        };
    }
    if let Err(e) = &f.verify {
        return Outcome::Refused(e.clone());
    }
    let c = match &f.parse {
        Ok(c) => c,
        Err(e) => return fail(&format!("verify passes and parse fails: {e}")),
    };
    let stream = f.container == Container::Stream;
    if stream && !c.whole {
        return fail("not read whole by the grammar");
    }
    if !c.drawn {
        return fail("no definitions and no geometry");
    }
    if !stream {
        return Outcome::ReadArchive;
    }
    if !c.camera {
        return fail("no camera");
    }
    if let Some(pid) = c.bare_radial {
        return fail(&format!(
            "radial dimension {pid} has neither an edge nor an arc"
        ));
    }
    match &c.desync {
        Some(d) => Outcome::InPart(d.clone()),
        None => Outcome::ReadStream,
    }
}

/// Why `outcome` fails the run, if it does, for a file that is or is not
/// on the list of refusals (`listed`) and of partial reads (`in_part`).
fn complaint(outcome: &Outcome, listed: bool, in_part: bool) -> Option<String> {
    match outcome {
        Outcome::Failure(m) => Some(m.clone()),
        Outcome::InPart(d) if !in_part => Some(format!("desync: {d}")),
        Outcome::Refused(m) if !listed => {
            Some(format!("refused and not on the exceptions list: {m}"))
        }
        Outcome::ReadStream | Outcome::ReadArchive if listed => {
            Some("on the exceptions list, but verify passes".to_string())
        }
        _ => None,
    }
}

/// The names of the five costs, in the order of [`five`].
const COSTS: [&str; 5] = [
    "read work",
    "read memory",
    "validate work",
    "mesh work",
    "mesh memory",
];

fn five(c: &Costs) -> [u64; 5] {
    [c.read.0, c.read.1, c.validate, c.mesh.0, c.mesh.1]
}

/// The most each cost may be: a quarter of the default it is held to.
fn quarters() -> [u64; 5] {
    let work = ReadOptions::DEFAULT_WORK / 4;
    let memory = ReadOptions::DEFAULT_MEMORY / 4;
    [work, memory, work, work, memory]
}

/// The costs of a file that read, `None` for any other.
type Measured = Option<Result<[u64; 5], String>>;

fn measure(data: &[u8], outcome: &Outcome) -> Measured {
    match outcome {
        Outcome::ReadStream | Outcome::ReadArchive | Outcome::InPart(_) => {
            Some(costs(data).map(|c| five(&c)).map_err(|e| e.to_string()))
        }
        _ => None,
    }
}

/// The outcome of `data` and its costs, read on a thread of its own. A read
/// that overruns is left running and counts as a failure.
fn examine(data: Vec<u8>) -> (Outcome, Measured) {
    let (send, receive) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let examined = catch_unwind(AssertUnwindSafe(|| {
                let outcome = classify(&facts(&data));
                let measured = measure(&data, &outcome);
                (outcome, measured)
            }))
            .unwrap_or_else(|panic| {
                let message = panic
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| panic.downcast_ref::<&str>().copied())
                    .unwrap_or("no message");
                (Outcome::Failure(format!("panic: {message}")), None)
            });
            // The receiver is gone when the read overran.
            let _ = send.send(examined);
        });
    if let Err(e) = spawned {
        return (Outcome::Failure(format!("no thread to read on: {e}")), None);
    }
    receive.recv_timeout(TIME_LIMIT).unwrap_or_else(|e| {
        let m = format!("no result within {} s: {e}", TIME_LIMIT.as_secs());
        (Outcome::Failure(m), None)
    })
}

/// One walked file: skipped for size, or its hash and outcome.
enum Examined {
    Skipped,
    Done {
        hash: String,
        outcome: Outcome,
        measured: Measured,
    },
}

fn read_one(path: &Path, large: bool) -> Examined {
    let unread = |e: std::io::Error| Examined::Done {
        hash: "-".to_string(),
        outcome: Outcome::Failure(format!("not read from disk: {e}")),
        measured: None,
    };
    match std::fs::metadata(path) {
        Ok(m) if m.len() > SIZE_LIMIT && !large => return Examined::Skipped,
        Ok(_) => {}
        Err(e) => return unread(e),
    }
    match std::fs::read(path) {
        Ok(data) => {
            let hash = sha256(&data);
            let (outcome, measured) = examine(data);
            Examined::Done {
                hash,
                outcome,
                measured,
            }
        }
        Err(e) => unread(e),
    }
}

/// A file name ending `.skp`, a bare `.skp` (which has no extension)
/// included; `~.skp` is a working copy.
fn is_model(name: &str) -> bool {
    let name = name.to_lowercase();
    name.ends_with(".skp") && !name.ends_with("~.skp")
}

/// Every model file under `dir`, sorted, and what could not be listed:
/// folders, and directory entries that failed to read.
fn walk(dir: PathBuf) -> (Vec<PathBuf>, Vec<String>) {
    let (mut files, mut unlisted) = (Vec::new(), Vec::new());
    let mut todo = vec![dir];
    while let Some(d) = todo.pop() {
        let entries = match std::fs::read_dir(&d) {
            Ok(entries) => entries,
            Err(e) => {
                unlisted.push(format!("{}: {e}", d.display()));
                continue;
            }
        };
        for entry in entries {
            let p = match entry {
                Ok(entry) => entry.path(),
                Err(e) => {
                    unlisted.push(format!("an entry of {}: {e}", d.display()));
                    continue;
                }
            };
            if p.is_dir() {
                todo.push(p);
            } else if p
                .file_name()
                .is_some_and(|n| is_model(&n.to_string_lossy()))
            {
                files.push(p);
            }
        }
    }
    files.sort();
    (files, unlisted)
}

/// The hashes of the exceptions list.
fn exceptions() -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/external_exceptions.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// The hashes of the census exceptions listed as read in part.
fn in_part_exceptions() -> BTreeSet<String> {
    directory::parse_exceptions(include_str!("census_exceptions.txt"))
        .expect("tests/census_exceptions.txt")
        .into_iter()
        .filter(|(_, e)| e.outcome == directory::Outcome::InPart)
        .map(|(hash, _)| hash)
        .collect()
}

#[test]
fn every_external_model_reads_or_is_refused_as_expected() {
    let Some(dir) = std::env::var_os("SKPWRIGHT_EXTERNAL_MODELS") else {
        eprintln!("SKPWRIGHT_EXTERNAL_MODELS unset: external models skipped");
        return;
    };
    let large = std::env::var_os("SKPWRIGHT_EXTERNAL_LARGE").is_some_and(|v| v == "1");
    let listed: BTreeSet<String> = exceptions().into_iter().collect();
    let partial = in_part_exceptions();
    let (files, unlisted) = walk(PathBuf::from(dir));

    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Examined)>> = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(WORKERS));
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(path) = files.get(i) else {
                    break;
                };
                let examined = read_one(path, large);
                results.lock().unwrap().push((i, examined));
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|r| r.0);

    let (mut skipped, mut not_sketchup, mut refused, mut refused_listed) = (0, 0, 0, 0);
    let (mut stream, mut archive, mut in_part) = (0, 0, 0);
    let mut failures: Vec<String> = unlisted;
    let mut largest = [0u64; 5];
    for (i, examined) in &results {
        let Examined::Done {
            hash,
            outcome,
            measured,
        } = examined
        else {
            skipped += 1;
            continue;
        };
        let on_list = listed.contains(hash);
        match outcome {
            Outcome::NotSketchUp => not_sketchup += 1,
            Outcome::Refused(_) => {
                refused += 1;
                refused_listed += usize::from(on_list);
            }
            Outcome::ReadStream => stream += 1,
            Outcome::ReadArchive => archive += 1,
            Outcome::InPart(_) if partial.contains(hash) => {
                stream += 1;
                in_part += 1;
            }
            Outcome::InPart(_) => {}
            Outcome::Failure(_) => {}
        }
        if let Some(message) = complaint(outcome, on_list, partial.contains(hash)) {
            failures.push(format!("{hash}  {}: {message}", files[*i].display()));
        }
        match measured {
            Some(Ok(used)) => {
                for ((name, most), (&n, limit)) in COSTS
                    .iter()
                    .zip(&mut largest)
                    .zip(used.iter().zip(quarters()))
                {
                    *most = n.max(*most);
                    if n > limit {
                        failures.push(format!(
                            "{hash}  {}: {name} of {n} is over {limit}",
                            files[*i].display()
                        ));
                    }
                }
            }
            Some(Err(e)) => {
                failures.push(format!("{hash}  {}: costs: {e}", files[*i].display()));
            }
            None => {}
        }
    }

    let read = stream + archive;
    if read < MINIMUM_READ {
        failures.push(format!(
            "{read} file(s) read, fewer than the minimum of {MINIMUM_READ}"
        ));
    }

    println!("files walked             {}", files.len());
    println!("skipped for size         {skipped}");
    println!("not SketchUp             {not_sketchup}");
    println!("refused                  {refused}");
    println!("  on the exceptions list {refused_listed}");
    println!("read                     {read}");
    println!("  stream                 {stream}");
    println!("  archive                {archive}");
    println!("  in part, listed        {in_part}");
    for ((name, most), limit) in COSTS.iter().zip(largest).zip(quarters()) {
        println!("largest {name:<17}{most} (at most {limit})");
    }
    println!("failures                 {}", failures.len());
    for f in &failures {
        println!("{f}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The facts of a file of `container` that passes every check.
fn sound(container: Container) -> Facts {
    Facts {
        header: false,
        container,
        parse: Ok(Content {
            whole: true,
            desync: None,
            drawn: true,
            camera: true,
            bare_radial: None,
        }),
        verify: Ok(()),
    }
}

#[test]
fn the_classifier_orders_its_outcomes() {
    let no = || "no".to_string();
    let unknown = Facts {
        header: false,
        container: Container::Unknown,
        parse: Err(no()),
        verify: Err(no()),
    };
    assert_eq!(classify(&unknown), Outcome::NotSketchUp);
    assert!(matches!(
        classify(&sound(Container::Unknown)),
        Outcome::Failure(_)
    ));

    for container in [Container::Stream, Container::Archive] {
        // A refusal by verify, whether or not the file parses.
        let mut f = sound(container);
        f.verify = Err(no());
        assert_eq!(classify(&f), Outcome::Refused(no()));
        f.parse = Err(no());
        assert_eq!(classify(&f), Outcome::Refused(no()));

        let mut f = sound(container);
        f.parse = Err(no());
        assert!(matches!(classify(&f), Outcome::Failure(_)));
    }
    assert_eq!(classify(&sound(Container::Stream)), Outcome::ReadStream);
    assert_eq!(classify(&sound(Container::Archive)), Outcome::ReadArchive);
}

#[test]
fn the_classifier_fails_a_verified_file_that_misses_a_check() {
    // Each check, and whether an archive file is held to it too.
    type Spoil = fn(&mut Content);
    let spoilers: [(Spoil, bool); 5] = [
        (|c| c.whole = false, false),
        (|c| c.desync = Some("Resync".to_string()), false),
        (|c| c.drawn = false, true),
        (|c| c.camera = false, false),
        (|c| c.bare_radial = Some(7), false),
    ];
    for (i, (spoil, archive_too)) in spoilers.iter().enumerate() {
        for container in [Container::Stream, Container::Archive] {
            let mut f = sound(container);
            spoil(f.parse.as_mut().unwrap());
            assert_eq!(
                matches!(classify(&f), Outcome::Failure(_) | Outcome::InPart(_)),
                container == Container::Stream || *archive_too,
                "check {i}, {container:?}"
            );
        }
    }
}

#[test]
fn the_exceptions_list_bounds_the_refusals_both_ways() {
    let refused = Outcome::Refused("no".to_string());
    assert!(complaint(&refused, false, false).is_some());
    assert!(complaint(&refused, true, false).is_none());
    for read in [Outcome::ReadStream, Outcome::ReadArchive] {
        assert!(complaint(&read, false, false).is_none());
        assert!(complaint(&read, true, false).is_some());
    }
    assert!(complaint(&Outcome::NotSketchUp, false, false).is_none());
    assert!(complaint(&Outcome::Failure("x".to_string()), true, false).is_some());
}

#[test]
fn only_an_unlisted_skip_fails_a_read() {
    let kept = Diagnostic::UnusualValue {
        class: "x".to_string(),
        at: 0,
        count: 1,
    };
    let skipped = Diagnostic::Skipped {
        class: "face".to_string(),
        at: 0,
        bytes: 0,
    };
    assert_eq!(desync_of(std::slice::from_ref(&kept)), None);

    let mut f = sound(Container::Stream);
    f.parse.as_mut().unwrap().desync = desync_of(&[kept, skipped]);
    let outcome = classify(&f);
    assert!(matches!(outcome, Outcome::InPart(_)), "{outcome:?}");
    assert!(complaint(&outcome, false, false).is_some());
    assert!(complaint(&outcome, false, true).is_none());
    // A file listed as refused is not excused a skip.
    assert!(complaint(&outcome, true, false).is_some());
}

#[test]
fn other_bytes_are_not_sketchup() {
    for data in [b"not a model".to_vec(), Vec::new()] {
        assert_eq!(examine(data).0, Outcome::NotSketchUp);
    }
}

#[test]
fn a_file_with_the_header_and_no_container_is_refused() {
    let utf16: Vec<u8> = [0xff, 0xfe, 0xff, 0x0e]
        .into_iter()
        .chain("SketchUp Model".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    let narrow = [&[0x0e][..], b"SketchUp Model"].concat();
    for data in [utf16, narrow] {
        assert!(has_header(&data));
        assert!(!has_header(&data[..data.len() - 1]));
        let outcome = examine(data).0;
        assert!(matches!(outcome, Outcome::Refused(_)), "{outcome:?}");
        assert!(complaint(&outcome, false, false).is_some());
        assert!(complaint(&outcome, true, false).is_none());
    }
    // Whether or not such a file parses.
    let mut f = sound(Container::Unknown);
    f.header = true;
    assert!(matches!(classify(&f), Outcome::Refused(_)));
}

#[test]
fn the_walk_takes_every_name_ending_skp() {
    for name in ["a.skp", "A.SKP", ".skp"] {
        assert!(is_model(name), "{name}");
    }
    for name in ["a~.skp", "a.skb", "skp"] {
        assert!(!is_model(name), "{name}");
    }
}

#[test]
fn the_exceptions_list_holds_hashes() {
    let list = exceptions();
    let unique: BTreeSet<&String> = list.iter().collect();
    assert_eq!(unique.len(), list.len(), "a hash is listed twice");
    for line in &list {
        assert!(
            line.len() == 64 && line.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "not a SHA-256: {line:?}"
        );
    }
}

/// The lists of pinned third-party files name no file: no line holds a
/// path or ends in a model's name.
#[test]
fn the_pinned_lists_name_no_file() {
    for list in ["saves-2021-2025.sha256", "builds.sha256"] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus")
            .join(list);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        for (i, line) in text.lines().enumerate() {
            assert!(
                !line.contains('/') && !line.trim_end().to_lowercase().ends_with(".skp"),
                "{list}, line {}: names a file",
                i + 1
            );
        }
    }
}
