//! The checkpoint sets tell every release rule from a wrong one
//! (`docs/DEVELOPMENT.md`, "The mutation test").
//!
//! Each layout rule of [`Release`] (`Rule`) is made wrong at one release
//! at a time: a presence negated, a length one byte longer, the display
//! settings of a neighboring release. A cell (rule, release) is killed
//! when some committed file of that release (`corpus/<release>/*.skp`)
//! fails the checks the reader is held to, each kill tagged with the
//! criterion that fired: `grammar` (the grammar refuses the file or does
//! not write it back to its bytes), `model` (not read whole, or unequal
//! to the model under the right rules, itself held equal to its
//! `corpus/2017` twin by `tests/years.rs`), `write-back` (the model does
//! not write back as that release and as 2017, verify and read back to
//! itself), `twin` (the file's 2017 twin, written as that release, does
//! not write, verify or read back to the same model) or `twin-notes`
//! (the twin's downgrade notes differ).
//!
//! A cell is reachable when the grammar's round trip, the reader or the
//! model build asks the rule at that release while handling the
//! release's committed files; reachability is measured by a pass without
//! a mutation, never listed by hand, and stops before the write phases.
//! Every reachable cell must be killed by a criterion other than
//! `twin-notes`: the notes come from the same release predicates they
//! are compared against, so a kill by them alone shows no committed file
//! telling the rule from a wrong one. Such cells are listed apart, as are
//! the cells asked only in writing (they are run and reported, but not
//! required, since another rule can shadow them).
//! The comparisons themselves run under the right rules, so a kill is
//! always the library's handling of a committed file.
//!
//! Needs the `mutation` feature:
//! `cargo test --release -p skpwright --features mutation --test mutation`.
#![cfg(feature = "mutation")]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use skpwright::unstable::mutation::{self, Rule};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::StreamDocument;
use skpwright::{Diagnostic, Note, Release, WriteEnv};

/// The cells no committed file can kill, by rule, release and reason.
/// Each is checked to be asked and to survive (below), so an entry cannot
/// go stale: a committed file that comes to kill it, or a rule that stops
/// asking it, fails the test until the entry is removed.
const UNKILLABLE: &[(&str, u8, &str)] = &[(
    "early_build",
    6,
    "the early build of release 7 is told by its class versions, and a \
     file of release 6 holds release 6's display settings whichever way \
     the answer is taken (spec §14); the cells for the releases around \
     it are killed",
)];

/// The rules no committed file asks at any release, with the reason.
/// Each is checked to be asked nowhere, and every rule asked nowhere must
/// be listed, so a new rule cannot pass the matrix as a row of `-`; an
/// entry goes stale when a committed file comes to ask it. What stands
/// in for the matrix is named in the reason.
const NEVER_ASKED: &[(&str, &str)] = &[
    (
        "stores_dynamic_attributes",
        "a rule of content, not layout: neither reading nor writing a file \
         asks it, only the test that converts a model to an older release \
         (`stream_file.rs`, `a_model_writes_alike_as_every_grammar_release`)",
    ),
    (
        "camera_stores_aspect",
        "a rule of content, not layout: asked only by the same conversion \
         test as `stores_dynamic_attributes`",
    ),
    (
        "empty_layers_have_active",
        "only a space whose layer list is empty asks it, and no committed file \
         holds one at any release; release 3 is witnessed by the synthetic test \
         `a_release_3_space_with_an_empty_layer_list_stores_no_active_layer_pointer` and every other \
         release by `other_releases_keep_the_active_layer_pointer_after_an_empty_layer_list`, \
         both in `stream_file/builds_tests.rs` and the second an assumption (spec §14)",
    ),
];

/// The save time and seed `tests/years.rs` writes a file back with.
const ENV: WriteEnv = WriteEnv::new(1_500_000_000, 7);

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// The directory a release's files are kept in: `2016` for 2016, `8`
/// for 8.
fn release_dir(r: Release) -> String {
    if r.number() >= 13 {
        format!("20{}", r.number())
    } else {
        r.number().to_string()
    }
}

/// The release of a version number: 3 to 8 as they are, 13 to 20 by the
/// year `Release::of_name` takes.
fn release_of(n: u8) -> Release {
    let name = if n >= 13 {
        u32::from(n) + 2000
    } else {
        u32::from(n)
    };
    Release::of_name(name).unwrap_or_else(|| panic!("no release {n}"))
}

/// The releases other than 2017 that the grammar holds: 3 to 8, 2013 to
/// 2016 and 2018 to 2020 (2017 is the base the others are told from).
fn older() -> Vec<Release> {
    Release::STREAM
        .into_iter()
        .filter(|r| r.grammar() && *r != Release::R2017)
        .collect()
}

/// The `.skp` files of a directory, sorted.
fn skp_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("skp"))
        .collect();
    v.sort();
    v
}

/// A committed file of an older release, with what the library makes
/// of it under the right rules.
struct Case {
    release: Release,
    /// `<release dir>/<file name>`.
    name: String,
    bytes: Vec<u8>,
    /// The model of the file's `corpus/2017` twin.
    twin: Model,
    base: Outcome,
}

/// Why a file fails a check: the criterion and the first failure.
type Why = (&'static str, String);

/// What the library makes of a file of a release `r`: its model, that
/// model written as `r` and as 2017 and read back, and the file's 2017
/// twin written as `r` and read back.
struct Outcome {
    model: Model,
    notes: Vec<Note>,
    reread: Model,
    reread17: Model,
    twin_notes: Vec<Note>,
    twin_reread: Model,
}

/// The model of bytes the grammar reads whole, without a desync.
fn read_whole(d: &[u8]) -> Result<Model, String> {
    let m = Model::parse(d).map_err(|e| format!("not read: {e}"))?;
    if !matches!(m.diagnostics.first(), Some(Diagnostic::WholeFile)) {
        return Err("not read whole by the grammar".into());
    }
    if m.diagnostics.iter().any(|d| d.is_desync()) {
        return Err("read with a desync".into());
    }
    Ok(m)
}

/// A model written as `r`, verified, with its notes and bytes.
fn write_as(m: &Model, r: Release, what: &str) -> Result<(Vec<Note>, Vec<u8>), String> {
    let doc = StreamDocument::from_model_with(m, r, ENV)
        .map_err(|e| format!("{what} as {}: {e}", r.number()))?;
    doc.verify()
        .map_err(|e| format!("{what} as {} verify: {e}", r.number()))?;
    Ok((doc.notes().to_vec(), doc.write()))
}

/// What the library does with a file of `r`, under whatever mutation
/// is set: verify it (the grammar's byte-for-byte round trip) and read
/// it; the cells this asks are left in `reached`. Then the model is
/// written back as `r` and as 2017 and read (`tests/years.rs`), and the
/// file's 2017 twin is written as `r` and read back, with the notes of
/// what `r` cannot hold (`tests/years.rs` writes every 2017 model so);
/// the cells those ask are left in `writing`.
fn library(
    r: Release,
    d: &[u8],
    twin: &Model,
    reached: &mut Vec<(Rule, Release)>,
    writing: &mut Vec<(Rule, Release)>,
) -> Result<Outcome, Why> {
    mutation::reset_consulted();
    skpwright::verify(d).map_err(|e| ("grammar", format!("verify: {e}")))?;
    let model = read_whole(d).map_err(|e| ("model", e))?;
    *reached = mutation::consulted();
    mutation::reset_consulted();
    let wb = |e: String| ("write-back", e);
    let (notes, written) = write_as(&model, r, "write-back").map_err(wb)?;
    let reread = read_whole(&written).map_err(|e| wb(format!("write-back {e}")))?;
    let (_, written17) = write_as(&model, Release::R2017, "write-back").map_err(wb)?;
    let reread17 = read_whole(&written17).map_err(|e| wb(format!("write-back as 17 {e}")))?;
    let tw = |e: String| ("twin", e);
    let (twin_notes, twin_written) = write_as(twin, r, "2017 twin").map_err(tw)?;
    let twin_reread = read_whole(&twin_written).map_err(|e| tw(format!("2017 twin {e}")))?;
    *writing = mutation::consulted();
    Ok(Outcome {
        model,
        notes,
        reread,
        reread17,
        twin_notes,
        twin_reread,
    })
}

/// The equivalence `tests/years.rs` holds a file's model to.
fn equivalent(a: &Model, b: &Model, what: &str) -> Result<(), String> {
    catch_unwind(AssertUnwindSafe(|| {
        common::assert_equivalent_geometry(a, b, what, true);
        common::assert_equivalent_settings(a, b, what, true);
        common::assert_equivalent_curves(a, b, what, true);
    }))
    .map_err(|p| message(&*p))
}

fn message(p: &(dyn std::any::Any + Send)) -> String {
    let s = p
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_else(|| "a panic".into());
    s.lines().next().unwrap_or("").to_string()
}

/// Whether an outcome passes the checks a committed file is held to,
/// judged under the right rules against the outcome under the right
/// rules; the criterion and first failure if not.
fn judge(case: &Case, o: &Outcome) -> Result<(), Why> {
    let (r, base) = (case.release, &case.base);
    let eq = |crit, a: &Model, b: &Model, what| equivalent(a, b, what).map_err(|e| (crit, e));
    eq("model", &base.model, &o.model, "model")?;
    if !o.notes.is_empty() {
        return Err(("write-back", format!("write-back notes {:?}", o.notes)));
    }
    if o.reread.version != r.version_string() {
        return Err(("write-back", format!("write-back is {}", o.reread.version)));
    }
    eq("write-back", &o.model, &o.reread, "write-back")?;
    eq(
        "write-back",
        &base.reread17,
        &o.reread17,
        "write-back as 17",
    )?;
    eq("twin", &base.twin_reread, &o.twin_reread, "2017 twin")?;
    if o.twin_notes != base.twin_notes {
        let gone: Vec<_> = base
            .twin_notes
            .iter()
            .filter(|n| !o.twin_notes.contains(n))
            .collect();
        let new: Vec<_> = o
            .twin_notes
            .iter()
            .filter(|n| !base.twin_notes.contains(n))
            .collect();
        return Err((
            "twin-notes",
            format!("2017 twin notes: {gone:?} gone, {new:?} new"),
        ));
    }
    Ok(())
}

/// The cells a pass under the right rules asks: those the library asks
/// while verifying, reading and building the model of the committed
/// files themselves (`reachable`), and those it asks only while writing
/// (`writing`).
struct Asked {
    reachable: BTreeSet<(Rule, Release)>,
    writing: BTreeSet<(Rule, Release)>,
}

/// Every committed file of every older release, handled under the right
/// rules, with the cells asked.
fn baseline() -> (Vec<Case>, Asked) {
    mutation::set_mutation(None);
    let mut cases = Vec::new();
    let mut reachable = BTreeSet::new();
    let mut all = BTreeSet::new();
    for r in older() {
        let files = skp_files(&corpus().join(release_dir(r)));
        assert!(!files.is_empty(), "release {}: no files", r.number());
        for p in files {
            let file = p.file_name().unwrap().to_string_lossy().into_owned();
            let name = format!("{}/{file}", release_dir(r));
            let bytes = std::fs::read(&p).unwrap();
            // A file of a post-2017 feature has no 2017 original; it was
            // made from the box model, which serves as its twin.
            let twin_path = Some(corpus().join("2017").join(&file))
                .filter(|p| p.exists())
                .unwrap_or_else(|| corpus().join("2017").join("box.skp"));
            let twin_bytes =
                std::fs::read(&twin_path).unwrap_or_else(|e| panic!("{name}: no 2017 twin: {e}"));
            let twin = Model::parse(&twin_bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            let (mut reached, mut writing) = (Vec::new(), Vec::new());
            let base = library(r, &bytes, &twin, &mut reached, &mut writing)
                .unwrap_or_else(|(c, e)| panic!("{name}: {c}: {e}"));
            reachable.extend(reached.iter().copied().filter(|c| c.1 == r));
            all.extend(reached.into_iter().chain(writing).filter(|c| c.1 == r));
            let case = Case {
                release: r,
                base,
                name,
                bytes,
                twin,
            };
            judge(&case, &case.base).unwrap_or_else(|(c, e)| panic!("{}: {c}: {e}", case.name));
            cases.push(case);
        }
    }
    let writing = all.difference(&reachable).copied().collect();
    (cases, Asked { reachable, writing })
}

/// Why a file of the mutated cell's release fails, or `None` if it
/// passes every check with the cell wrong.
fn killed_by(case: &Case, cell: (Rule, Release)) -> Option<Why> {
    mutation::set_mutation(Some(cell));
    let o = catch_unwind(AssertUnwindSafe(|| {
        library(
            case.release,
            &case.bytes,
            &case.twin,
            &mut Vec::new(),
            &mut Vec::new(),
        )
    }));
    mutation::set_mutation(None);
    match o {
        Err(p) => Some(("panic", message(&*p))),
        Ok(Err(why)) => Some(why),
        Ok(Ok(o)) => judge(case, &o).err(),
    }
}

/// The kills of a cell, as (file, criterion, reason).
type Kills = Vec<(String, &'static str, String)>;

#[test]
fn every_reachable_release_rule_is_killed_by_a_committed_file() {
    let start = std::time::Instant::now();
    let (cases, asked) = baseline();
    let releases = older();

    // The default hook would print every caught panic.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    // Per cell asked, the files that kill it, with the criterion and reason.
    let mut kills: BTreeMap<(Rule, Release), Kills> = BTreeMap::new();
    for &cell in asked.reachable.iter().chain(&asked.writing) {
        let v = cases
            .iter()
            .filter(|c| c.release == cell.1)
            .filter_map(|c| killed_by(c, cell).map(|(crit, why)| (c.name.clone(), crit, why)))
            .collect();
        kills.insert(cell, v);
    }
    std::panic::set_hook(hook);

    // The matrix: per rule and release, the number of files that kill
    // the cell; in parentheses for a cell asked only in writing, in
    // braces for a reachable cell killed only by the twin's notes; `-`
    // for a cell never asked.
    let at = |rule: Rule, r: Release| format!("{} at {}", rule.name(), release_dir(r));
    let width = Rule::ALL.iter().map(|r| r.name().len()).max().unwrap();
    let mut out = format!("{:width$}", "rule");
    for r in &releases {
        out += &format!(" {:>4}", release_dir(*r));
    }
    out += "\n";
    let (mut never, mut writing, mut notes_only, mut survivors, mut single) =
        (vec![], vec![], vec![], vec![], vec![]);
    let mut killed = 0;
    for &rule in Rule::ALL {
        out += &format!("{:width$}", rule.name());
        for &r in &releases {
            let cell = (rule, r);
            let Some(v) = kills.get(&cell) else {
                out += &format!(" {:>4}", "-");
                never.push(at(rule, r));
                continue;
            };
            if asked.writing.contains(&cell) {
                out += &format!(" {:>4}", format!("({})", v.len()));
                writing.push(format!("{} (killed by {})", at(rule, r), v.len()));
                continue;
            }
            let real = v.iter().filter(|k| k.1 != "twin-notes").count();
            if real == 0 && !v.is_empty() {
                out += &format!(" {:>4}", format!("{{{}}}", v.len()));
                notes_only.push(format!("{} (killed by {})", at(rule, r), v.len()));
                continue;
            }
            out += &format!(" {:>4}", real);
            match v.as_slice() {
                [] => {
                    survivors.push(at(rule, r));
                    continue;
                }
                [(file, crit, why)] => {
                    single.push(format!("{}: {file} [{crit}] ({why})", at(rule, r)))
                }
                _ => {}
            }
            killed += 1;
        }
        out += "\n";
    }
    eprintln!("{out}");
    eprintln!(
        "{} cells: {} reachable, {} killed, {} surviving; {} unreachable by layout: {} asked only \
         in writing, {} killed only by the twin's downgrade notes, {} never asked; {} files, {:.1?}",
        Rule::ALL.len() * releases.len(),
        asked.reachable.len() - notes_only.len(),
        killed,
        survivors.len(),
        never.len() + writing.len() + notes_only.len(),
        writing.len(),
        notes_only.len(),
        never.len(),
        cases.len(),
        start.elapsed()
    );
    eprintln!("asked only in writing: {}", writing.join(", "));
    eprintln!(
        "killed only by the twin's downgrade notes (only the writer's notes consult them): {}",
        notes_only.join(", ")
    );
    eprintln!("never asked: {}", never.join(", "));
    eprintln!("killed by one file only:");
    for s in &single {
        eprintln!("  {s}");
    }
    let listed = |cell: &str| {
        UNKILLABLE
            .iter()
            .any(|(rule, r, _)| *cell == format!("{rule} at {}", release_dir(release_of(*r))))
    };
    let stale: Vec<_> = UNKILLABLE
        .iter()
        .filter(|(rule, r, _)| {
            let cell = format!("{rule} at {}", release_dir(release_of(*r)));
            !survivors.contains(&cell)
        })
        .map(|(rule, r, _)| format!("{rule} at {r}"))
        .collect();
    assert!(
        stale.is_empty(),
        "listed as unkillable, but asked and killed or not asked: {}",
        stale.join(", ")
    );
    let unlisted: Vec<_> = survivors.iter().filter(|c| !listed(c)).collect();
    assert!(unlisted.is_empty(), "no committed file kills {unlisted:?}");

    // A rule asked at no release at all must be listed by name.
    let asked_rule = |rule: Rule| kills.keys().any(|(r, _)| *r == rule);
    let silent: Vec<_> = Rule::ALL
        .iter()
        .filter(|r| !asked_rule(**r) && !NEVER_ASKED.iter().any(|(n, _)| *n == r.name()))
        .map(|r| r.name())
        .collect();
    assert!(
        silent.is_empty(),
        "no committed file asks {silent:?}: list it in NEVER_ASKED with its reason"
    );
    let asked_listed: Vec<_> = NEVER_ASKED
        .iter()
        .filter(|(n, _)| Rule::ALL.iter().any(|r| r.name() == *n && asked_rule(*r)))
        .map(|(n, _)| *n)
        .collect();
    assert!(
        asked_listed.is_empty(),
        "listed as never asked, but asked: {asked_listed:?}"
    );
    let unknown: Vec<_> = NEVER_ASKED
        .iter()
        .filter(|(n, _)| !Rule::ALL.iter().any(|r| r.name() == *n))
        .collect();
    assert!(unknown.is_empty(), "no such rule: {unknown:?}");
}
