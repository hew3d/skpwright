//! The values the public getters give against the values SketchUp holds for
//! the same file, dumped by Make 2017 into `corpus/truth`. The shape of a
//! dump is the docstring of `tools/truth_check.py`.
//!
//! `SKPWRIGHT_TRUTH_REPORT=<path>` writes every mismatch to a file, one
//! tab-separated line each: file, container, entity list, entity key,
//! property, dump value, Skpwright value. `SKPWRIGHT_TRUTH_ONLY=<dir/name,..>`
//! restricts the files. `SKPWRIGHT_TRUTH_DIR` holds the pinned dumps.
//!
//! # How to add a kind
//!
//! Each group of kinds is one module under `read_truth/` with a `MODULE`
//! constant, already listed in `MODULES`, so a group is added by editing
//! its own file only. A module has four hooks:
//!
//! - `keys`: the `<kind>.<key>` names it checks. The rows of a
//!   [`table::Table`] give theirs; a key checked by hand-written code is
//!   added beside them.
//! - `index`: puts the handle of each entity it can be referred to by into
//!   `Check::refs`, as `check::reference(kind, within, key)`.
//! - `ref_key`: the key of a dump's reference to one of those kinds.
//! - `compare`: pairs the dump's entities with Skpwright's by content
//!   (`check::pair`) and compares each pair with `table::compare`.
//!
//! A row is a dump key, a comparison class, the major release that first
//! stores the field (0 for every release) and a getter. A getter answering
//! `None` against a value is a mismatch, unless the file is older than that
//! release or the row says the value is not stored. A key the dump holds and
//! no module names goes in `read_truth_gaps.txt`. Every name in `keys` has a
//! `checked` line in `read_truth_coverage.txt`, and the other way round; a
//! scene's settings share the model's lines, and a radial dimension's arc a
//! curve's (`covered_as`). A key that no dump holds a value for is listed in
//! `ABSENCE_ONLY` and its line says so.
//!
//! A full run fails on a key that compared no value, so hand-written code
//! calls `Check::note` with each value it compares.

// The classes and helpers that only later kinds use.
#![allow(dead_code)]

#[path = "read_truth/annotations.rs"]
mod annotations;
#[path = "read_truth/attributes.rs"]
mod attributes;
#[path = "read_truth/check.rs"]
mod check;
#[path = "read_truth/conversions.rs"]
mod conversions;
#[path = "read_truth/geometry.rs"]
mod geometry;
#[path = "read_truth/library.rs"]
mod library;
#[path = "read_truth/load.rs"]
mod load;
#[path = "common/pinned.rs"]
mod pinned;
#[path = "read_truth/scenes.rs"]
mod scenes;
#[path = "read_truth/table.rs"]
mod table;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use skpwright::{Effect, FindingKind, Model};

use check::{Check, Mismatch, Module};
use table::{row, Class, Table};

/// The kinds that are compared, one module each.
const MODULES: &[&Module] = &[
    &library::MODULE,
    &geometry::MODULE,
    &scenes::MODULE,
    &annotations::MODULE,
    &attributes::MODULE,
];

/// Keys a guard looks at without checking a getter in full, so they have no
/// `checked` line: only an empty text override against a default text, a
/// setting that no file in scope turns on, a dash pattern that no dumped
/// file stores, and a scene time that no dumped file sets.
const GUARDED: &[&str] = &[
    "guide.stipple",
    "dimension.text",
    "radial_dimension.text",
    "rendering.DrawProfilesOnly",
    "scene_rendering.DrawProfilesOnly",
    "scene.transition_s",
    "scene.delay_s",
];

/// A key that only agreement on "none" checks: every dump holds null or an
/// empty list for it. Its coverage line says `(absence only)` and names a
/// file that would close it. An entry fails once a dump holds a value.
const ABSENCE_ONLY: &[(&str, &str)] = &[
    ("curve.attributes", "every dump holds an empty list"),
    ("dimension.attributes", "every dump holds an empty list"),
    ("edge.attributes", "every dump holds an empty list"),
    ("edge.vertex_attributes", "every dump holds an empty list"),
    ("guide.attributes", "every dump holds an empty list"),
    ("guide.end", "every guide is unbounded"),
    ("guide.material", "none is painted"),
    ("guide.start", "every guide is unbounded"),
    ("guide_point.attributes", "every dump holds an empty list"),
    ("guide_point.material", "none is painted"),
    ("image.attributes", "every dump holds an empty list"),
    ("image.material", "none is painted"),
    ("layer.attributes", "every dump holds an empty list"),
    ("owner_attributes.axes", "every dump holds an empty list"),
    (
        "owner_attributes.definitions",
        "every dump holds an empty list",
    ),
    ("owner_attributes.layers", "every dump holds an empty list"),
    (
        "owner_attributes.materials",
        "every dump holds an empty list",
    ),
    (
        "owner_attributes.rendering_options",
        "every dump holds an empty list",
    ),
    ("owner_attributes.scenes", "every dump holds an empty list"),
    (
        "owner_attributes.shadow_info",
        "every dump holds an empty list",
    ),
    ("owner_attributes.styles", "every dump holds an empty list"),
    ("polyline.attributes", "every dump holds an empty list"),
    ("polyline.material", "none is painted"),
    (
        "radial_dimension.attributes",
        "every dump holds an empty list",
    ),
    ("scene.attributes", "every dump holds an empty list"),
    (
        "scene_camera.parallel_height",
        "every scene camera is perspective",
    ),
    (
        "scene_owner_attributes.axes",
        "every dump holds an empty list",
    ),
    (
        "scene_owner_attributes.rendering_options",
        "every dump holds an empty list",
    ),
    (
        "scene_owner_attributes.shadow_info",
        "every dump holds an empty list",
    ),
    ("section_plane.attributes", "every dump holds an empty list"),
    ("section_plane.material", "none is painted"),
    ("style.attributes", "every dump holds an empty list"),
    ("text.attributes", "every dump holds an empty list"),
];

/// Rows that wait for dumps of a newer script, as `<kind>.<key>`.
const PENDING_RERUN: &[&str] = &[];

/// Files that hold one persistent id twice, where ids are not compared.
const DUPLICATE_IDS: &[&str] = &[];

/// A mismatch that is known and set aside. An entry that no longer removes
/// one fails.
struct Listed {
    file: &'static str,
    property: &'static str,
    key: &'static str,
    /// Skpwright's value, as a mismatch writes it.
    got: &'static str,
}

const fn listed(
    file: &'static str,
    property: &'static str,
    key: &'static str,
    got: &'static str,
) -> Listed {
    Listed {
        file,
        property,
        key,
        got,
    }
}

const THEATER: &str = "third-party/theater-2017";

/// Mismatches not yet explained. Empty when the work merges.
const UNEXPLAINED: &[Listed] = &[];

/// Unexplained mismatches that share one cause, so they are counted instead
/// of listed: part of `UNEXPLAINED`. A full run fails when the count differs.
struct Group {
    cause: &'static str,
    property: &'static str,
    dump: &'static str,
    got: &'static str,
    count: usize,
}

const GROUPS: &[Group] = &[];

/// Mismatches seen exactly on too few objects to prove the rule behind them.
/// An entry takes out only the values it was seen with, and a full run fails
/// when the count differs. The file that would settle it is named.
struct Candidate {
    cause: &'static str,
    matches: fn(&Mismatch) -> bool,
    /// The rows of the dumped files and of the converted ones.
    rows: usize,
    converted: usize,
    settled_by: &'static str,
}

/// The release directory of a dumped file.
fn of_release(m: &Mismatch, release: &str) -> bool {
    m.file.split_once('/').is_some_and(|f| f.0 == release)
}

/// The x coordinates of the two ends of a first edge, in inches.
fn first_edge_at(value: &str, x: [f64; 2]) -> bool {
    let list = value.trim_start_matches("Nums(").trim_end_matches(')');
    let n: Vec<f64> = list
        .split(',')
        .filter_map(|v| v.trim_matches([' ', '[', ']']).parse().ok())
        .collect();
    n.len() == 6 && (n[0] - x[0]).abs() < 1e-6 && (n[3] - x[1]).abs() < 1e-6
}

/// The dump's angle is one turn more than the getter's on a closed arc.
fn a_turn_more(m: &Mismatch) -> bool {
    let got = m.got.strip_suffix(geometry::CLOSED);
    let got = got.and_then(|g| g.strip_prefix("Num(")?.strip_suffix(')'));
    let both = (m.dump.parse::<f64>(), got.map(str::parse::<f64>));
    let within = if load::converted(&m.file) {
        4.5e-15
    } else {
        // Two units in the last place of a number below 16.
        2.0 * 1.8e-15
    };
    matches!(both, (Ok(a), Some(Ok(b))) if (a - b - std::f64::consts::TAU).abs() <= within)
}

const CANDIDATES: &[Candidate] = &[
    Candidate {
        cause: "release 3 takes the other end of a curve as its first",
        matches: |m| {
            of_release(m, "3")
                && m.property == "curve.first_edge"
                && first_edge_at(&m.dump, [6.295_263_357_843_616, 6.660_401_187_592_94])
                && first_edge_at(&m.got, [7.631_847_785_159_769, 7.625_631_904_373_257])
        },
        rows: 11,
        converted: 0,
        settled_by: "a release 3 save of four open curves, one for each combination \
                     of free vertex, with its dump",
    },
    // Of the 1931 open curves SketchUp kept in the release 3 dumps, none has
    // an end vertex at both free ends: the rule holds on every dump.
    Candidate {
        cause: "release 3 load drops a curve: its edges",
        matches: |m| {
            of_release(m, "3")
                && m.property == "edge.curve"
                && m.dump == "null"
                && m.got.starts_with("Ref(Some(")
        },
        rows: 253,
        converted: 0,
        settled_by: "the four-curve release 3 file",
    },
    // The kept-curve count above (0 of 1931) bears on this entry too.
    Candidate {
        cause: "release 3 load drops a curve: the curve",
        matches: |m| {
            of_release(m, "3")
                && m.property == "curve.(unpaired)"
                && m.dump == "absent"
                && m.got == "present"
        },
        rows: 22,
        converted: 0,
        settled_by: "the four-curve release 3 file",
    },
    Candidate {
        cause: "SketchUp gives a closed arc's end angle a turn more",
        matches: |m| m.property == "curve.end_rad" && a_turn_more(m),
        rows: 455,
        converted: 315,
        settled_by: "no file: how a file stores the arc is settled (spec §6.4), \
                     and only why SketchUp reports the turn is open",
    },
    Candidate {
        cause: "release 5 load sets the sun flag of the camera-facing figure",
        matches: |m| {
            of_release(m, "5")
                && m.property == "behavior.shadows_face_sun"
                && m.dump == "true"
                && m.got == "Bool(false)"
        },
        rows: 10,
        converted: 0,
        settled_by: "a camera-facing and a plain component, sun flag off, saved as \
                     release 5",
    },
    Candidate {
        cause: "an unset fog color, fog not using the background",
        matches: |m| {
            m.property.ends_with("rendering.FogColor")
                && m.dump == "[204,204,201,255]"
                && m.got == scenes::FOG_OWN_COLOR
        },
        rows: 1,
        converted: 0,
        settled_by: "fog not using a changed background with no fog color, and fog \
                     using the background with a chosen color",
    },
    Candidate {
        cause: "a dimension's text position, stored 3 and reported 2",
        matches: |m| {
            m.property == "dimension.aligned_text_position"
                && m.dump == "2"
                && m.got == "Str(\"stored 3\")"
        },
        rows: 16,
        converted: 10,
        settled_by: "dimensions set to Above and Centered",
    },
    Candidate {
        cause: "releases 3 to 5 store no dimension text position",
        matches: |m| {
            ["3", "4", "5"].iter().any(|r| of_release(m, r))
                && m.property == "dimension.aligned_text_position"
                && m.dump == "2"
                && m.got == "Str(\"stored 0\")"
        },
        rows: 3,
        converted: 0,
        settled_by: "dimensions set to Above and Centered",
    },
];

/// Print each candidate entry and report a count that differs in a full run.
fn candidates(found: &[usize], full: bool, converted: bool, problems: &mut Vec<String>) {
    for (entry, &n) in CANDIDATES.iter().zip(found) {
        let (cause, file) = (entry.cause, entry.settled_by);
        println!("{n} candidate: {cause}; settled by {file}");
        let listed = if converted {
            entry.converted
        } else {
            entry.rows
        };
        if full && n != listed {
            problems.push(format!(
                "{n} rows of candidate \"{cause}\", {listed} listed"
            ));
        }
    }
}

/// Content SketchUp repairs when it opens the file: the mismatch, and the
/// finding `Model::validate` has to give for it.
const REPAIRED: &[(Listed, FindingKind)] = &[];

/// What comparing one file found.
struct Outcome {
    found: Vec<Mismatch>,
    seen: BTreeSet<String>,
    /// The loops aligned, and those that agree only backward.
    loops: (usize, usize),
    /// How many mismatches each of `GROUPS` set aside.
    grouped: [usize; GROUPS.len()],
    /// How many each of `CANDIDATES` set aside.
    candidates: [usize; CANDIDATES.len()],
}

/// Compare one model with one dump. `file` is `<dir>/<name>`.
fn check_model(file: &str, model: &Model, dump: &serde_json::Value) -> Outcome {
    check_with(MODULES, file, model, dump)
}

fn check_with(
    modules: &'static [&'static Module],
    file: &str,
    model: &Model,
    dump: &serde_json::Value,
) -> Outcome {
    let mut check = Check::new(file, model, dump, modules);
    check.pair_names();
    for module in modules {
        (module.index)(&mut check);
    }
    for module in modules {
        (module.compare)(&mut check);
    }
    check.guard();
    let mut out = check.out;
    let matches = |l: &Listed, m: &Mismatch| {
        l.file == file && l.property == m.property && l.key == m.key && l.got == m.got
    };
    let mut grouped = [0; GROUPS.len()];
    for (group, count) in GROUPS.iter().zip(&mut grouped) {
        let before = out.len();
        out.retain(|m| m.property != group.property || m.dump != group.dump || m.got != group.got);
        *count = before - out.len();
    }
    let mut candidates = [0; CANDIDATES.len()];
    for (entry, count) in CANDIDATES.iter().zip(&mut candidates) {
        let before = out.len();
        out.retain(|m| !(entry.matches)(m));
        *count = before - out.len();
    }
    let mut stale = Vec::new();
    let mut set_aside = |row: &Listed, out: &mut Vec<Mismatch>| {
        let before = out.len();
        out.retain(|m| !matches(row, m));
        if out.len() == before {
            stale.push(Mismatch {
                file: file.into(),
                container: "root".into(),
                key: row.key.into(),
                property: row.property.into(),
                dump: "a listed mismatch".into(),
                got: format!("no mismatch with {}: the entry is stale", row.got),
            });
        }
    };
    for row in UNEXPLAINED.iter().filter(|l| l.file == file) {
        set_aside(row, &mut out);
    }
    if REPAIRED.iter().any(|r| r.0.file == file) {
        let findings = model.validate();
        for (row, kind) in REPAIRED.iter().filter(|r| r.0.file == file) {
            let found = findings
                .iter()
                .any(|f| f.kind == *kind && f.in_stream == Effect::Altered);
            if found {
                set_aside(row, &mut out);
            } else {
                out.push(Mismatch {
                    file: file.into(),
                    container: "root".into(),
                    key: row.key.into(),
                    property: row.property.into(),
                    dump: format!("repaired: {kind:?}"),
                    got: "validate gives no such altering finding".into(),
                });
            }
        }
    }
    out.extend(stale);
    Outcome {
        found: out,
        seen: check.seen.into_inner(),
        loops: check.loops.get(),
        grouped,
        candidates,
    }
}

fn list_file(name: &str) -> Option<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name);
    std::fs::read_to_string(path).ok()
}

/// The lines of a list that hold something.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// The keys of the tables, as `<kind>.<key>`.
fn table_keys() -> BTreeSet<String> {
    MODULES.iter().flat_map(|m| (m.keys)()).collect()
}

/// The coverage line's name for a key: one getter line stands for the
/// model's and a scene's settings, and for an arc wherever it is held.
fn covered_as(key: &str) -> String {
    let (kind, name) = key.split_once('.').unwrap_or((key, ""));
    let kind = match kind {
        "scene_camera" => "camera",
        "scene_axes" => "axes",
        "scene_rendering" => "rendering",
        "scene_shadows" => "shadows",
        "radial_arc" => "curve",
        kind => kind,
    };
    format!("{kind}.{name}")
}

/// Whether the table holds a dump key. A radial dimension's arc is a curve
/// of its entity list, and is checked there.
fn mapped(keys: &BTreeSet<String>, key: &str) -> bool {
    let arc = key.strip_prefix("radial_arc.");
    keys.contains(key) || arc.is_some() && keys.contains(&covered_as(key))
}

/// The `ABSENCE_ONLY` entries that a dump has since given a value.
fn stale(seen: &BTreeSet<String>) -> Vec<&'static str> {
    let listed = ABSENCE_ONLY.iter().map(|k| k.0);
    listed.filter(|k| seen.contains(*k)).collect()
}

/// The keys that nothing in the run compared against a value.
fn vacuous(keys: &BTreeSet<String>, seen: &BTreeSet<String>) -> Vec<String> {
    keys.difference(seen)
        .filter(|k| !PENDING_RERUN.contains(&k.as_str()))
        .filter(|k| !ABSENCE_ONLY.iter().any(|a| a.0 == k.as_str()))
        .cloned()
        .collect()
}

/// The first `limit` characters of a value.
fn clip(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((at, _)) => format!("{}...", &text[..at]),
        None => text.into(),
    }
}

/// The mismatches counted by property, each with one example.
fn summary(found: &[Mismatch]) -> String {
    let mut by: BTreeMap<&str, (usize, BTreeSet<&str>, &Mismatch)> = BTreeMap::new();
    for m in found {
        let entry = by.entry(&m.property).or_insert((0, BTreeSet::new(), m));
        entry.0 += 1;
        entry.1.insert(&m.file);
    }
    let mut out = String::new();
    for (property, (count, files, m)) in by {
        let _ = writeln!(
            out,
            "{property}: {count} in {} files; e.g. {} [{}] {}: dump {} Skpwright {}",
            files.len(),
            m.file,
            clip(&m.container, 40),
            clip(&m.key, 80),
            clip(&m.dump, 80),
            clip(&m.got, 80),
        );
    }
    out
}

#[test]
fn the_getters_give_what_sketchup_holds() {
    let scope = load::scope();
    let gaps_text = list_file("read_truth_gaps.txt").unwrap_or_default();
    let gaps: BTreeSet<&str> = lines(&gaps_text)
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    let keys = table_keys();
    let mut problems = scope.problems;
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    let (mut loops, mut backward) = (0, 0);
    let mut grouped = [0; GROUPS.len()];
    let mut set_aside = [0; CANDIDATES.len()];
    // A run of part of the files cannot tell that a row compares nothing.
    let mut full = std::env::var_os("SKPWRIGHT_TRUTH_ONLY").is_none();
    // Each key in neither list, with the first file that holds it.
    let mut unmapped: BTreeMap<String, String> = BTreeMap::new();
    for entry in &scope.entries {
        let dump = match load::dump(entry) {
            Ok(Some(dump)) => dump,
            Ok(None) => {
                println!("{}: pinned dump not read, skipped", entry.name);
                full = false;
                continue;
            }
            Err(why) => {
                problems.push(format!("{}: {why}", entry.name));
                continue;
            }
        };
        for key in load::dump_keys(&dump) {
            if !mapped(&keys, &key)
                && !GUARDED.contains(&key.as_str())
                && !gaps.contains(key.as_str())
            {
                unmapped.entry(key).or_insert_with(|| entry.name.clone());
            }
        }
        match Model::read(&entry.skp) {
            Ok(model) => {
                let outcome = check_model(&entry.name, &model, &dump);
                found.extend(outcome.found);
                seen.extend(outcome.seen);
                loops += outcome.loops.0;
                backward += outcome.loops.1;
                for (sum, n) in grouped.iter_mut().zip(outcome.grouped) {
                    *sum += n;
                }
                for (sum, n) in set_aside.iter_mut().zip(outcome.candidates) {
                    *sum += n;
                }
            }
            Err(why) => problems.push(format!("{}: not read: {why}", entry.name)),
        }
    }
    println!("{backward} of {loops} loops align only backward");
    for key in stale(&seen) {
        problems.push(format!("{key} holds a value: it is not absence only"));
    }
    for (group, n) in GROUPS.iter().zip(grouped) {
        println!("{n} {} set aside: {}", group.property, group.cause);
        if full && n != group.count {
            let (property, count) = (group.property, group.count);
            problems.push(format!("{n} {property} set aside, {count} listed"));
        }
    }
    candidates(&set_aside, full, false, &mut problems);
    let vacuous = if full {
        vacuous(&keys, &seen)
    } else {
        Vec::new()
    };
    if let Ok(path) = std::env::var("SKPWRIGHT_TRUTH_REPORT") {
        let mut report = String::new();
        for m in &found {
            report.push_str(&m.line());
        }
        for (key, file) in &unmapped {
            let _ = writeln!(report, "{file}\t\t\tUNMAPPED\t{key}\t\t");
        }
        for problem in &problems {
            let _ = writeln!(report, "\t\t\tPROBLEM\t{problem}\t\t");
        }
        for key in &vacuous {
            let _ = writeln!(report, "\t\t\tVACUOUS\t{key}\t\t");
        }
        let _ = writeln!(report, "\t\t\tBACKWARD\t{backward} of {loops} loops\t\t");
        std::fs::write(&path, report).unwrap_or_else(|e| panic!("{path}: {e}"));
    }
    let unmapped_list: Vec<&str> = unmapped.keys().map(String::as_str).collect();
    assert!(
        problems.is_empty() && found.is_empty() && unmapped.is_empty() && vacuous.is_empty(),
        "\n{} problems:\n{}\n{} mismatches:\n{}\n{} keys in neither the table nor \
         read_truth_gaps.txt:\n{}\n{} keys that compared no value:\n{}\n",
        problems.len(),
        problems.join("\n"),
        found.len(),
        summary(&found),
        unmapped.len(),
        unmapped_list.join(" "),
        vacuous.len(),
        vacuous.join(" "),
    );
}

const NOT_HELD: &str = "no in-scope file holds it";

/// Why a getter may be unchecked.
const REASONS: &[&str] = &[
    "post-2017",
    "2018 to 2020 only",
    "not offered by the console",
    "not a stored value",
    "meaning not decoded",
    "non-active style",
    "derived",
    "binary",
    "container fact",
    "write or check API",
    NOT_HELD,
];

#[test]
fn the_table_and_the_coverage_list_agree() {
    let text = list_file("read_truth_coverage.txt")
        .unwrap_or_else(|| panic!("tests/read_truth_coverage.txt is missing"));
    let mut checked = BTreeSet::new();
    // The keys some line marks as absence only, and those some line does not.
    let (mut absent, mut valued) = (BTreeSet::new(), BTreeSet::new());
    let mut wrong = Vec::new();
    for line in lines(&text) {
        let mut words = line.split_whitespace().skip(1);
        let closing = match (words.next(), words.next()) {
            (Some("checked"), Some(key)) => {
                checked.insert(key.to_string());
                let marked = line.contains(" (absence only)");
                let list = if marked { &mut absent } else { &mut valued };
                list.insert(key.to_string());
                marked
            }
            (Some("unchecked"), Some(_)) => {
                let reason = line.split_once(" unchecked ").map_or("", |l| l.1);
                if !REASONS.iter().any(|r| reason.starts_with(r)) {
                    wrong.push(format!("not a reason: {line}"));
                }
                reason.starts_with(NOT_HELD)
            }
            _ => {
                wrong.push(format!("not a coverage line: {line}"));
                false
            }
        };
        if closing && !line.contains(", closed by ") {
            wrong.push(format!("names no file that would close it: {line}"));
        }
    }
    let listed: BTreeSet<String> = ABSENCE_ONLY.iter().map(|k| k.0.to_string()).collect();
    for key in listed.difference(&absent) {
        wrong.push(format!("{key} is absence only and no line says so"));
    }
    for key in absent.difference(&listed) {
        wrong.push(format!(
            "a line marks {key}, which ABSENCE_ONLY does not list"
        ));
    }
    for key in absent.intersection(&valued) {
        wrong.push(format!("{key} has lines with and without (absence only)"));
    }
    let keys: BTreeSet<String> = table_keys().iter().map(|k| covered_as(k)).collect();
    for key in keys.difference(&checked) {
        wrong.push(format!("table row {key} has no checked line"));
    }
    for key in checked.difference(&keys) {
        if !listed.contains(key) {
            wrong.push(format!("checked line names {key}, which no table row has"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn a_number_is_read_to_its_own_double() {
    // Dividing the digits by a power of ten gives ...524, one unit off.
    let text = "914.2670639541523";
    let read = load::parse(text.as_bytes()).unwrap();
    let want: f64 = text.parse().unwrap();
    assert_eq!(load::num(&read).unwrap().to_bits(), want.to_bits());
    let digits = 9_142_670_639_541_523_u64 as f64 / 1e13;
    assert_ne!(digits.to_bits(), want.to_bits(), "the case tests nothing");
}

/// A committed file with its dump, for the tests that alter the dump.
fn sample(name: &str) -> (Model, serde_json::Value) {
    let path = load::corpus().join("truth").join(format!("{name}.json.gz"));
    let bytes = std::fs::read(path).unwrap();
    let dump = load::parse(&load::gunzip(&bytes).unwrap()).unwrap();
    let model = Model::read(load::corpus().join(format!("{name}.skp"))).unwrap();
    (model, dump)
}

/// The properties of what comparing an altered dump adds.
fn added(name: &str, alter: impl FnOnce(&mut serde_json::Value)) -> BTreeSet<String> {
    let (model, mut dump) = sample(name);
    let lines = |d: &serde_json::Value| -> BTreeSet<String> {
        let found = check_model(name, &model, d).found;
        found.into_iter().map(|m| m.property).collect()
    };
    let before = lines(&dump);
    alter(&mut dump);
    lines(&dump).difference(&before).cloned().collect()
}

#[test]
fn a_transform_weight_is_compared() {
    let found = added("2017/box-component", |dump| {
        let entities = dump["entities"].as_array_mut().unwrap();
        let placed = entities.iter_mut().find(|e| e["kind"] == "instance");
        placed.unwrap()["transform"][15] = 2.0.into();
    });
    assert!(found.contains("instance.(unpaired)"), "{found:?}");
}

#[test]
fn a_nested_key_is_listed_under_its_owner() {
    let dump = serde_json::json!({
        "model": {"behavior": {"snap": 0}, "camera": {"eye": 0}, "novel": {"inner": 1}},
        "scenes": [{"camera": {"eye": 0}, "rendering": {"Texture": true}}],
        "definitions": [{"behavior": {"snap": 0}}],
        "entities": [{"kind": "radial_dimension", "arc": {"radius": 1}}],
    });
    let keys = load::dump_keys(&dump);
    for key in [
        "model_behavior.snap",
        "behavior.snap",
        "camera.eye",
        "scene_camera.eye",
        "scene_rendering.Texture",
        "radial_arc.radius",
        "model_novel.inner",
    ] {
        assert!(keys.contains(key), "{key}: {keys:?}");
    }
}

#[test]
fn a_row_with_no_value_to_compare_is_told() {
    let (model, mut dump) = sample("2017/box");
    let keys = BTreeSet::from(["edge.start".to_string(), "edge.soft".to_string()]);
    let strip = |list: &mut serde_json::Value| {
        for entity in list.as_array_mut().unwrap() {
            entity.as_object_mut().unwrap().remove("soft");
        }
    };
    strip(&mut dump["entities"]);
    for definition in dump["definitions"].as_array_mut().unwrap() {
        strip(&mut definition["entities"]);
    }
    let seen = check_model("2017/box", &model, &dump).seen;
    assert_eq!(vacuous(&keys, &seen), ["edge.soft"]);
}

#[test]
fn a_kind_that_is_not_paired_is_told() {
    let found = added("2017/box", |dump| {
        let entities = dump["entities"].as_array_mut().unwrap();
        entities.push(serde_json::json!({"kind": "widget"}));
    });
    assert!(found.contains("widget.(unhandled)"), "{found:?}");
    // A module that pairs none of its kinds.
    const SHORT: &[&Module] = &[&library::MODULE, &geometry::MODULE, &scenes::MODULE];
    let (model, dump) = sample("2017/construction-point");
    let found = check_with(SHORT, "2017/construction-point", &model, &dump).found;
    let told = found
        .iter()
        .any(|m| m.property == "guide_point.(unhandled)");
    assert!(told);
}

#[test]
fn a_loop_that_runs_the_other_way_is_told() {
    let found = added("2017/box", |dump| {
        let entities = dump["entities"].as_array_mut().unwrap();
        let face = entities.iter_mut().find(|e| e["kind"] == "face");
        let points = &mut face.unwrap()["outer"]["points"];
        points.as_array_mut().unwrap().reverse();
    });
    assert!(found.contains("loop.direction"), "{found:?}");
}

#[test]
fn a_value_no_dump_varies_still_tells_another() {
    let found = added("2017/two-scenes", |dump| {
        dump["scenes"][0]["transition_s"] = 2.0.into();
    });
    assert!(found.contains("scene.transition_s"), "{found:?}");
    let found = added("2017/dimension", |dump| {
        for entity in dump["entities"].as_array_mut().unwrap() {
            if let Some(v) = entity.get_mut("offset_vector") {
                for x in v.as_array_mut().unwrap() {
                    *x = (-x.as_f64().unwrap()).into();
                }
            }
        }
    });
    assert!(found.contains("dimension.offset_vector"), "{found:?}");
    // An override with a digit in it is no measurement, nor is another length.
    for text in ["2 doors", "2' 0\""] {
        let found = added("2017/dimension", |dump| {
            for entity in dump["entities"].as_array_mut().unwrap() {
                if entity["kind"] == "dimension" {
                    entity["text"] = text.into();
                }
            }
        });
        assert!(found.contains("dimension.text"), "{text}: {found:?}");
    }
}

#[test]
fn a_getter_with_no_value_is_told() {
    const SILENT: Table<()> = Table {
        kinds: &["model"],
        rows: &[row("guid", Class::Exact, |_, ()| None)],
    };
    let (model, dump) = sample("2017/box");
    let check = Check::new("2017/box", &model, &dump, MODULES);
    let told =
        |value: serde_json::Value| table::compare(&check, &SILENT, "model", &value, ()).len();
    assert_eq!(told(serde_json::json!({"guid": "x"})), 1);
    assert_eq!(told(serde_json::json!({"guid": null})), 0);
}

#[test]
fn a_guid_is_written_as_sketchup_prints_it() {
    let dashed = check::dashed_guid("7ebdf3560d8345fbace7b80f051d440e");
    assert_eq!(dashed, "56f3bd7e-830d-fb45-ace7-b80f051d440e");
    let short = check::short_guid("b318cd055d5d47bab695a0a74bf363b4");
    assert_eq!(short, "05pHYpNLswHxQLeATBysEq");
    assert_eq!(check::short_guid(""), "");
}

#[test]
fn a_stored_name_is_shown_as_sketchup_shows_it() {
    assert_eq!(check::shown_name("*12"), "Material12");
    for name in ["*", "*1a", "Material1", "a*1"] {
        assert_eq!(check::shown_name(name), name);
    }
}

#[test]
fn a_rule_that_converts_still_tells_another_value() {
    let other = serde_json::Value::from("another");
    let found = added("2017/box", |dump| dump["model"]["guid"] = other.clone());
    assert!(found.contains("model.guid"), "{found:?}");
    // Nothing stored, and the fog uses the background.
    let found = added("2017/box", |dump| {
        dump["model"]["rendering"]["FogColor"] = serde_json::json!([1, 2, 3, 255]);
    });
    assert!(found.contains("rendering.FogColor"), "{found:?}");
    let found = added("2017/guide", |dump| {
        let entities = dump["entities"].as_array_mut().unwrap();
        let guide = entities.iter_mut().find(|e| e["kind"] == "guide");
        guide.unwrap()["stipple"] = 1.into();
    });
    assert!(found.contains("guide.stipple"), "{found:?}");
    let found = added("2017/image", |dump| {
        let entities = dump["entities"].as_array_mut().unwrap();
        let image = entities.iter_mut().find(|e| e["kind"] == "image");
        image.unwrap()["size"][0] = 1.0.into();
    });
    assert!(found.contains("image.size"), "{found:?}");
    // Release 3 stores no camera target: another direction is told.
    let found = added("3/box", |dump| {
        dump["model"]["camera"]["target"][0] = 1234.0.into();
    });
    assert!(found.contains("camera.target"), "{found:?}");
}

#[test]
fn a_candidate_takes_only_the_values_it_was_seen_with() {
    let mismatch = |file: &str, property: &str, dump: &str, got: &str| Mismatch {
        file: file.into(),
        container: "root".into(),
        key: String::new(),
        property: property.into(),
        dump: dump.into(),
        got: got.into(),
    };
    let taken = |m: &Mismatch| CANDIDATES.iter().any(|c| (c.matches)(m));
    let turn = |got: &str| mismatch("2017/arc", "curve.end_rad", "12.566370614359172", got);
    assert!(taken(&turn("Num(6.283185307179586), closed")));
    assert!(!taken(&turn("Num(6.283185307179586)")));
    assert!(!taken(&turn("Num(6.2831853), closed")));
    let text = "dimension.aligned_text_position";
    assert!(taken(&mismatch("6/a", text, "2", "Str(\"stored 3\")")));
    assert!(!taken(&mismatch("6/a", text, "0", "Str(\"stored 0\")")));
    assert!(!taken(&mismatch("6/a", text, "2", "Str(\"stored 0\")")));
    let first = |dump: &str, got: &str| mismatch("3/box", "curve.first_edge", dump, got);
    let dump = "[[6.295263357843616,0.0,68.0],[6.6604011875929405,0.0,67.0]]";
    let got = "Nums([7.631847785159769, 0.0, 65.0, 7.625631904373257, 0.0, 64.0])";
    assert!(taken(&first(dump, got)));
    assert!(!taken(&first(got, dump)));
}
