//! The committed saves of 2021 to 2027 tell every row of the build table
//! from a wrong one (design decision 21).
//!
//! One value of one row of the writer's table is made wrong at a time: a
//! rule the other way round, a label, revision, line or meta value changed,
//! a required member of a set left out or one outside the union added. The
//! cell (rule, row) is killed when a committed file of that row, or of a row
//! with identical rule values of the same or a later release, fails the
//! rebuild check of
//! `rebuild_years.rs` as that row: it conforms, reads back to the content it
//! was written from and keeps the rule values it started with. A cell no
//! committed file can catch is listed below with its reason, and the list is
//! held to what survives.
//!
//! Needs the `mutation` feature:
//! `cargo test --release -p skpwright --features mutation --test mutation_builds`.
#![cfg(feature = "mutation")]

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;
mod thumbs;

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

use conformance::{identical, is_web, row, row_of, rule_values, Mode, Row, ROWS};
use skpwright::unstable::build_mutation::{set_mutation, Change, Xml, FLAGS};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Body, Build, Record};
use skpwright::WriteEnv;

const ENV: WriteEnv = WriteEnv::new(1_800_000_000, 11);

/// An item id and nothing a save holds.
const NO_ITEM: u32 = 9999;

struct Case {
    name: String,
    bytes: Vec<u8>,
    model: Model,
    own: &'static Row,
    rules: BTreeMap<String, Option<bool>>,
    /// The material previews, which a rebuild keeps where the row has them.
    previews: thumbs::Previews,
    /// Its faces with bit `0x40`, which a rebuild keeps.
    face_bits: usize,
}

/// How many faces of `bytes` hold the undecoded bit `0x40` of `0x07d3`.
fn face_bits(bytes: &[u8]) -> usize {
    fn below(r: &Record) -> usize {
        let held = r.tag == 0x0DAC
            && (r.path(&[0x07D0, 0x07D3]).and_then(Record::uint)).is_some_and(|v| v & 0x40 != 0);
        let kids = match &r.body {
            Body::Kids(kids) => kids.iter().map(below).sum(),
            Body::Leaf(_) => 0,
        };
        usize::from(held) + kids
    }
    let tree = ArchiveDocument::open(bytes).unwrap().tree().unwrap();
    below(&tree)
}

/// The committed files outside the year directories that stand in the
/// matrix: none inside them holds a material preview, and the second is one
/// of the two web saves of `{27.0.0}`.
const OUTSIDE_CASES: [&str; 2] = [
    "pairs/webapp/box-mat-alu.skp",
    "pairs/webapp/box-from-2013.skp",
];

fn cases() -> Vec<Case> {
    let mut all = Vec::new();
    for year in 2021..=2027 {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../corpus/{year}"));
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".skp") && !n.contains('~'))
            .collect();
        names.sort();
        all.extend(names.into_iter().map(|n| format!("{year}/{n}")));
    }
    all.extend(OUTSIDE_CASES.map(str::to_string));
    let mut out = Vec::new();
    for name in all {
        let bytes = common::corpus_bytes(&name);
        let Ok(model) = Model::parse(&bytes) else {
            continue;
        };
        let Some(own) = row_of(&model) else { continue };
        // A file the reader does not read whole (two of
        // `corpus/2027`) cannot be compared with its rebuild.
        if model.diagnostics.iter().any(|d| d.is_desync()) {
            continue;
        }
        out.push(Case {
            rules: rule_values(&bytes),
            previews: thumbs::previews(&bytes),
            face_bits: face_bits(&bytes),
            name,
            bytes,
            model,
            own,
        });
    }
    out
}

/// The writer's row for each row of the table.
fn writer_rows() -> Vec<(&'static Row, Build)> {
    let probe = common::model("2017/box.skp");
    Build::rows()
        .iter()
        .map(|&b| {
            let (bytes, _) = probe.to_archive_with(ArchiveTarget::Build(b), ENV).unwrap();
            let m = Model::parse(&bytes).unwrap();
            let r = row(&m.version, m.revision().unwrap(), is_web(&m)).unwrap();
            (r, b)
        })
        .collect()
}

/// The rebuild check of `case` written as `b`, held to the row `r`: why it
/// fails, if it does.
fn rebuild(case: &Case, r: &Row, b: Build) -> Result<(), String> {
    catch_unwind(AssertUnwindSafe(|| {
        let (bytes, _) = case
            .model
            .to_archive_with(ArchiveTarget::Build(b), ENV)
            .map_err(|e| e.to_string())?;
        let input = &case.model;
        let source = &case.bytes;
        let mode = Mode::Rebuilt { input, source };
        if let Some(v) = conformance::violations(&bytes, r, mode).first() {
            return Err(v.clone());
        }
        let back = conformance::assert_rebuilt(input, source, &bytes, r, &case.name);
        if back.features_used() != input.features_used() {
            return Err("the features differ".into());
        }
        if r.rules.material_thumbnail && thumbs::previews(&bytes) != case.previews {
            return Err("the material previews differ".into());
        }
        if face_bits(&bytes) != case.face_bits {
            return Err("the face bits differ".into());
        }
        let after = rule_values(&bytes);
        for (rule, value) in &case.rules {
            if value.is_some() && after.get(rule) != Some(value) {
                return Err(format!("{rule} is not the original's"));
            }
        }
        Ok(())
    }))
    .unwrap_or_else(|p| {
        let text = p.downcast_ref::<String>().cloned();
        let text = text.or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
        Err(format!("panic: {}", text.unwrap_or_default()))
    })
}

/// The local name of a member name of the table (`ns:name`).
fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap().to_string()
}

fn drop_member(x: Xml, member: &str) -> Change {
    match member.split_once('@') {
        Some((e, a)) => Change::DropAttribute(x, local(e), local(a)),
        None => Change::DropElement(x, local(member)),
    }
}

/// Every cell of a row, as (rule, the wrong value).
fn cells(r: &Row) -> Vec<(String, Change)> {
    let mut out: Vec<(String, Change)> = FLAGS
        .iter()
        .map(|(n, _)| (n.to_string(), Change::Flag(n)))
        .collect();
    out.extend([
        ("label".into(), Change::Label),
        ("revision".into(), Change::Revision),
        ("line".into(), Change::Line),
        ("m76".into(), Change::M76),
        ("m77".into(), Change::M77),
        ("m70".into(), Change::M70),
    ]);
    if !r.new_cd.is_empty() {
        out.push(("build-word".into(), Change::BuildWord));
    }
    for (file, x, required) in [
        ("material.xml", Xml::Material, r.material_required),
        ("style.xml", Xml::Style, r.style_required),
    ] {
        for m in required {
            out.push((format!("{file} without {m}"), drop_member(x, m)));
        }
        out.push((
            format!("{file} with an element more"),
            Change::AddElement(x),
        ));
    }
    for &id in r.items_required {
        out.push((format!("style item without {id}"), Change::DropItem(id)));
    }
    out.push(("style item more".into(), Change::AddItem(NO_ITEM)));
    out
}

fn version(r: &Row) -> Vec<u32> {
    r.label.split('.').map(|n| n.parse().unwrap()).collect()
}

fn name_of(r: &Row) -> String {
    format!("{}{}", r.label, if r.web { " web" } else { "" })
}

#[test]
fn every_row_value_is_killed_by_a_committed_file() {
    let start = std::time::Instant::now();
    let cases = cases();
    let writers = writer_rows();
    assert_eq!(writers.len(), ROWS.len());
    for x in ["2025/", "2026/", "2027/"] {
        assert!(cases.iter().any(|c| c.name.starts_with(x)), "{x}");
    }

    // The default hook would print every caught panic.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        for _ in 0..threads {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(r, b)) = writers.get(i) else { break };
                // The files that pass as this row with every value right.
                let (mut files, mut failing) = (Vec::new(), Vec::new());
                for c in cases.iter().filter(|c| identical(c.own, r)) {
                    match rebuild(c, r, b) {
                        Ok(()) => files.push(c),
                        // A later build of the other line saves more than
                        // the row holds, though their rule values are the
                        // same: a desktop 27.0.267 save rebuilt as the web
                        // 27.0.0. Within one line a failure is a defect.
                        Err(_) if c.own.web != r.web && version(c.own) > version(r) => {}
                        Err(why) => failing.push(format!("{} as {}: {why}", c.name, name_of(r))),
                    }
                }
                let mut killed = Vec::new();
                let mut survived = Vec::new();
                for (rule, change) in cells(r) {
                    set_mutation(Some((b, change)));
                    let by = files
                        .iter()
                        .find_map(|c| rebuild(c, r, b).err().map(|why| (c.name.clone(), why)));
                    set_mutation(None);
                    match by {
                        Some(by) => killed.push((rule, by)),
                        None => survived.push(rule),
                    }
                }
                results
                    .lock()
                    .unwrap()
                    .push((name_of(r), files.len(), failing, killed, survived));
            });
        }
    });
    std::panic::set_hook(hook);
    let mut results = results.into_inner().unwrap();
    results.sort_by(|a, b| a.0.cmp(&b.0));

    let (mut n_killed, mut n_survived, mut bad) = (0, 0, Vec::new());
    let mut without_files = BTreeSet::new();
    let mut listed = BTreeSet::new();
    for (row, files, failing, killed, survived) in &results {
        bad.extend(failing.iter().cloned());
        n_killed += killed.len();
        n_survived += survived.len();
        eprintln!(
            "{row}: {files} files, {} killed, {} surviving",
            killed.len(),
            survived.len()
        );
        if *files == 0 {
            assert!(killed.is_empty());
            without_files.insert(row.as_str());
        } else {
            for rule in survived {
                eprintln!("    survives: {rule}");
                listed.insert((row.as_str(), rule.as_str()));
            }
        }
    }
    let n_rows_unreached: usize = results.iter().filter(|r| r.1 == 0).map(|r| r.4.len()).sum();
    eprintln!(
        "{} cells: {n_killed} killed, {} listed ({n_rows_unreached} of {} rows no committed \
         file stands for, {} of other rows); {} cases, {:.1?}",
        n_killed + n_survived,
        n_survived,
        without_files.len(),
        listed.len(),
        cases.len(),
        start.elapsed()
    );
    eprintln!("rows without a file: {without_files:?}");
    for (rows, rules, why) in UNREACHABLE {
        eprintln!("listed: {rules:?} at {rows:?}: {why}");
    }
    eprintln!(
        "listed: layer-preview at every row whose saves hold none: no committed \
         save of those rules holds one, so a rebuild has none to write"
    );
    eprintln!(
        "listed: face-bits at every row before 27 a committed file stands for: no \
         committed save of those rules holds one, so a rebuild has none to write"
    );
    assert!(bad.is_empty(), "rebuilds fail:\n{}", bad.join("\n"));

    let expected_rows: BTreeSet<&str> = ROWS_WITHOUT_A_FILE.iter().copied().collect();
    assert_eq!(
        without_files, expected_rows,
        "rows without a committed file"
    );
    // Layer previews: turned on at a row that writes none, nothing writes
    // one, as no committed save of its rules holds any.
    let no_layer_previews: Vec<String> = ROWS
        .iter()
        .filter(|r| !r.rules.layer_preview)
        .map(name_of)
        .filter(|n| !ROWS_WITHOUT_A_FILE.contains(&n.as_str()))
        .collect();
    // Face bits: the same. The rows that hold them stand on saves of 27.
    let no_face_bits: Vec<String> = ROWS
        .iter()
        .filter(|r| version(r)[0] < 27)
        .map(name_of)
        .filter(|n| !ROWS_WITHOUT_A_FILE.contains(&n.as_str()))
        .collect();
    let expected: BTreeSet<(&str, &str)> = UNREACHABLE
        .iter()
        .flat_map(|(rows, rules, _)| {
            rows.iter()
                .flat_map(move |r| rules.iter().map(move |x| (*r, *x)))
        })
        .chain(
            no_layer_previews
                .iter()
                .map(|r| (r.as_str(), "layer-preview")),
        )
        .chain(no_face_bits.iter().map(|r| (r.as_str(), "face-bits")))
        .collect();
    let survivors: Vec<_> = listed.difference(&expected).collect();
    let stale: Vec<_> = expected.difference(&listed).collect();
    assert!(
        survivors.is_empty(),
        "no committed file kills {survivors:?}"
    );
    assert!(stale.is_empty(), "listed, but killed or no cell: {stale:?}");
}

/// Rows no committed file is a save of, nor of a row with identical rule
/// values: none of their cells can be caught. The desktop rows of 26 have
/// confirmed saves outside the corpus only. Of `26.0.248` and `26.0.428`
/// that is one save each, so every value of theirs is a candidate, the
/// absence of section `0x0213` among them.
const ROWS_WITHOUT_A_FILE: &[&str] = &[
    "24.0.0 web",
    "24.0.483",
    "26.0.248",
    "26.0.428",
    "26.1.185",
    "26.1.188",
    "26.1.189",
    "26.2.242",
    "26.2.243",
];

/// The other cells no committed file can catch: the rows, the rules, why.
const UNREACHABLE: &[(&[&str], &[&str], &str)] = &[
    (
        &[
            "21.0.339",
            "21.0.391",
            "21.0.392",
            "21.1.0 web",
            "21.1.298",
            "21.1.299",
            "21.1.331",
            "21.1.332",
            "22.0.353",
            "22.0.354",
            "22.1.0 web",
            "23.1.0 web",
            "23.1.315",
            "23.1.340",
            "23.2.0 web",
            "24.0.0",
            "24.0.484",
            "24.0.553",
            "24.0.594",
            "24.0.595",
            "25.0.575",
        ],
        &["page-715b", "page-715c"],
        "no committed save of these rules has a scene, so a rebuild writes no page",
    ),
    (
        &[
            "21.0.339",
            "21.0.391",
            "21.0.392",
            "21.1.0 web",
            "21.1.298",
            "21.1.299",
            "21.1.331",
            "21.1.332",
            "22.0.0 web",
            "22.0.315",
            "22.0.316",
            "22.0.353",
            "22.0.354",
            "22.1.0 web",
            "23.0.0 web",
            "23.0.366",
            "23.0.397",
            "23.0.419",
            "23.1.0 web",
            "23.1.315",
            "23.1.340",
            "23.2.0 web",
            "24.0.0",
            "24.0.484",
            "24.0.553",
            "24.0.594",
            "24.0.595",
            "25.0.571",
            "25.0.575",
            "25.0.634",
            "25.0.660",
            "27.0.0 web",
            "27.0.267",
        ],
        &["material-thumbnail"],
        "no committed save of these rules holds a material preview, so a \
         rebuild has none to leave out, and none to write where the rule is \
         wrongly on",
    ),
    // 27.0.267 is not among them: the web saves of 27.0.0, whose rules are
    // its own, stand for it and are not by its application.
    (
        &["25.0.571", "25.0.575", "26.2.0 web"],
        &["build-word"],
        "every committed save of these rules was last saved by the row's own \
         application, so a rebuild updates that history entry and appends none",
    ),
];
