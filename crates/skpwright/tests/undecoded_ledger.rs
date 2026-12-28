//! The undecoded ledger (WP16): the standing list of every value Skpwright
//! carries or drops without understanding it.
//!
//! These tests drive `census undecoded` and read `docs/UNDECODED.md`; they
//! name nothing inside the library that the command does not print. The
//! expected numbers are read here, apart from the command: from the model,
//! from the record tree of each archive file, and from evidence cited in the
//! source.
//!
//! # The command
//!
//! `census undecoded`, with no further argument, reads every `.skp` under
//! `corpus/` and prints the whole document to standard output, which is
//! `docs/UNDECODED.md` byte for byte:
//!
//! ```text
//! # Undecoded ledger
//!
//! | Row | Files | Occurrences | Distinct values | Examples | Remark |
//! |---|---|---|---|---|---|
//! | opaque DefinitionLayer | 90 | 3096 | ... | 2013/a.skp, 2013/b.skp | ... |
//! ```
//!
//! That is one heading line, a header of prose and one table: a blank line
//! between each, a newline at the end, nothing else. (The prose is not shown
//! above.) Numbers are plain digits. A row whose
//! value is nowhere in the corpus is listed with `0`, `0`, `0` and `-`.
//! Cells hold no `|`.
//!
//! - **Files**: files of the corpus with a non-default value.
//! - **Occurrences**: owners holding a non-default value, over those files.
//! - **Distinct values**: different non-default values among them.
//! - **Examples**: the first two of those files by path (the order of
//!   `skp_files`), relative to `corpus/`, joined by `, `; one if there is
//!   one, `-` if none.
//! - **Remark**: free text, `-` or empty where there is nothing to say.
//!
//! # Row names
//!
//! | Name | What it counts; non-default |
//! |---|---|
//! | `opaque <OpaqueField>` | each variant: `DefinitionLayer`, `DefinitionMiddle`, `EdgeWithoutVertices`, `GuideTail`, `LoopConvex`, `LoopUses`, `SpaceMaterial`, `StyleItems`, `UnlistedEdges`; a value the stream reader carries |
//! | `carried <CarriedFamily>` | each family that holds undecoded bytes, at least `CameraByte` (`0x34ce` other than 0), `MetaString` (meta `0x6a`, `0x6b`, `0x6c`, `0x6e` not empty), `FileLevelRecord` and `ArchiveEntry` (content the catalogue does not hold, D8), `DisplayRecord` (records `0x7384`, `0x7387` with a byte other than 0). The implementer may add families; the fields under `UndecodedField` have rows of their own |
//! | `skipped <class>` | each class of `Diagnostic::Skipped` met; no row for a class never met |
//! | `field Definition::flag` | definitions with the flag clear (a new one takes it set) |
//! | `field GuidePoint::flag` | guide points whose byte is not 1 |
//! | `field Dimension::undecoded` | linear dimensions whose f64 is not 0 (bits of the value) |
//! | `field PageEnvironment::flags` | scenes with `flag_a` or `flag_b` set |
//! | `face bit 0x40` | archive faces (`0x0dac`) whose flags `0x07d3` hold `0x40` |
//! | `record 0x55fe` | archive texts (`0x55f0`) whose `0x55fe` is not the value `0x55fc` implies (1 when the leader is hidden, else 0); an absent record is not counted |
//! | `record 0x55ff` | archive texts without the empty record `0x55ff` |
//! | `record 0x5fc5` | files whose dimension-defaults word `0x5fc5` is not `00 00 00 FF` |
//! | `stream option pair` | pairs of a stream file's option sets other than the page, slideshow and units sets |
//! | `early display block` | stream files of the early build of release 7, which hold 179-byte display blocks |
//! | `camera up as read` | cameras of stream files whose up vector the writers would turn upright |
//! | `stream scene word` | scenes of stream files of 2018 to 2020 whose saved word is not the one the writer derives |
//! | `current style identity` | stream files whose current style has a name, GUID or strokes of its own |
//! | `shared definition id` | definitions of stream files whose persistent id an entity or an earlier object holds too |
//! | `active section place` | entity lists of stream files whose active section plane has the persistent id 0 |
//! | `meta 0x70` | 2021+ files whose meta `0x70` is not the one the build table gives for their build |
//! | `style item set` | style documents of 2021+ files, the current settings' included, that lack an item the build table requires of their build or hold one it rules out |
//! | `option set order` | files whose option sets, by name and order, are not those the writer gives a new file of the release or build |
//! | `scene thumbnail flag` | scenes whose thumbnail flag (`0x7157`; the first thumbnail byte of a stream scene) is not 1 |
//! | `unread value` | each `Diagnostic::UnreadValue`: an attribute value dropped unread |
//! | `field Camera::undecoded` | cameras whose two f64 are not 1 and 1000; a definition thumbnail camera's may be 0 and 0 too |
//! | `field Behavior::extra` | definitions whose word is not 0 |
//! | `field Definition::point_m` | definitions whose point is not zero |
//! | `field Dictionary::flag` | dictionaries, at any level, whose flag is not 0 |
//! | `field SaveEntry::build` | history entries with a number `0xcd`, in files read from a desktop build with a row, which keeps them as read |
//! | `fixed-length record lengths` | the standing item that records of fixed length are read with no check of their length (the catalogue holds pairs, not lengths); its number cells are free, and may be `-` |
//!
//! | `constant <tag>/…/<tag>` | each record the archive writer writes as a constant (`CONSTANTS`), named by the whole of its entry: files and occurrences of the record, different values among them |
//! | `constant <element>@<attribute>`, `constant <Struct>.<field>`, `flag bits on <kind>` and the other names of `REPORTED_CONSTANTS` and `CARRIED_CONSTANTS` | the XML, stream-field and flag-bit sites: the row is listed; its remark says how another value is handled |
//!
//! | `constant stream rendering +<offset>` | the bytes at `<offset>` of the 2017 rendering block (§10.7; `+206` is the tail after the view's block) that no setting replaces, in the stream files whose release holds them: occurrences are blocks (the view's and each scene's; one tail a file), a value is the bytes of the field |
//!
//! A constant row's remark says `kept while its owner is as read`
//! for a value that is carried, or `another value is reported as lost`; a row
//! no committed file holds says `no committed file; synthetic test only`.
//!
//! The remark of `opaque DefinitionLayer` holds the words `known content,
//! unused by SketchUp, dropped by its own conversion`.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use census::{corpus_root, skp_files};
use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::{Camera, RawModel};
use skpwright::unstable::undecoded::Ledger;
use skpwright::unstable::{ArchiveDocument, Body, Record};
use skpwright::{
    CarriedFamily, Container, Diagnostic, Dictionary, Model, NoteKind, Release, WriteEnv,
    WriteOptions,
};
use written::{doc, kids};

const HEADER: &str = "| Row | Files | Occurrences | Distinct values | Examples | Remark |";
const HEADING: &str = "# Undecoded ledger";

fn ledger_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/UNDECODED.md")
}

/// Build the `census` example, once per process, and return the binary.
fn census_binary() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        let out = Command::new(env!("CARGO"))
            .args(["build", "--release", "-p", "skpwright", "--features"])
            .args(["unstable", "--example", "census", "--message-format"])
            .arg("json-render-diagnostics")
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("run cargo");
        assert!(
            out.status.success(),
            "building census failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter(|m| m["target"]["name"] == "census")
            .find_map(|m| m["executable"].as_str().map(PathBuf::from))
            .expect("the census binary")
    })
}

/// What `census undecoded` prints, run once per process.
fn generated() -> &'static str {
    static OUT: OnceLock<String> = OnceLock::new();
    OUT.get_or_init(|| {
        let out = Command::new(census_binary())
            .arg("undecoded")
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("run census");
        assert!(
            out.status.success(),
            "census undecoded failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("UTF-8")
    })
}

#[derive(Debug, Clone, PartialEq)]
struct Row {
    files: String,
    occurrences: String,
    distinct: String,
    examples: String,
    remark: String,
}

fn rows(document: &str) -> BTreeMap<String, Row> {
    let mut out = BTreeMap::new();
    let body = document.lines().skip_while(|l| *l != HEADER).skip(2);
    for line in body.filter(|l| l.starts_with('|')) {
        let cells: Vec<&str> = line
            .trim_start_matches('|')
            .trim_end_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        assert_eq!(cells.len(), 6, "six cells: {line}");
        let row = Row {
            files: cells[1].into(),
            occurrences: cells[2].into(),
            distinct: cells[3].into(),
            examples: cells[4].into(),
            remark: cells[5].into(),
        };
        assert!(
            out.insert(cells[0].to_string(), row).is_none(),
            "one row per name: {line}"
        );
    }
    out
}

fn row(name: &str) -> Row {
    rows(generated())
        .remove(name)
        .unwrap_or_else(|| panic!("no row `{name}`"))
}

/// What the corpus holds of one row, read by these tests.
#[derive(Debug, Default)]
struct Expected {
    files: Vec<String>,
    occurrences: usize,
    values: BTreeSet<String>,
}

impl Expected {
    fn add(&mut self, file: &str, value: String) {
        if self.files.last().map(String::as_str) != Some(file) {
            self.files.push(file.to_string());
        }
        self.occurrences += 1;
        self.values.insert(value);
    }

    fn check(&self, name: &str) {
        let got = row(name);
        let examples = if self.files.is_empty() {
            "-".to_string()
        } else {
            self.files[..self.files.len().min(2)].join(", ")
        };
        assert_eq!(
            (got.files, got.occurrences, got.distinct, got.examples),
            (
                self.files.len().to_string(),
                self.occurrences.to_string(),
                self.values.len().to_string(),
                examples
            ),
            "{name}"
        );
    }
}

fn walk<'a>(rec: &'a Record, out: &mut Vec<&'a Record>) {
    out.push(rec);
    if let Body::Kids(kids) = &rec.body {
        for k in kids {
            walk(k, out);
        }
    }
}

/// The unsigned value of the leaf at `path` under `rec`.
fn leaf_u64(rec: &Record, path: &[u16]) -> Option<u64> {
    rec.path(path).and_then(Record::uint)
}

/// The numbers `0xcd` of the save history of `meta`, in order.
fn history_numbers(meta: &[u8]) -> Vec<u64> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(head) = meta.get(at..at + 6) {
        let tag = u16::from_le_bytes([head[0], head[1]]);
        let len = u32::from_le_bytes([head[2], head[3], head[4], head[5]]) as usize;
        let body = &meta[at + 6..at + 6 + len];
        match tag {
            0x64 | 0x65 | 0x78 | 0xc8 | 0xc9 | 0xca => out.extend(history_numbers(body)),
            0xcd => out.push(u64::from_le_bytes(body.try_into().expect("a u64"))),
            _ => {}
        }
        at += 6 + len;
    }
    out
}

/// The dictionaries of `all` and below whose flag is set.
fn flagged(all: &[Dictionary], out: &mut Vec<u32>) {
    for d in all {
        if d.flag != 0 {
            out.push(d.flag);
        }
        flagged(&d.children, out);
    }
}

/// The values of the public fields of undecoded meaning that are not the
/// ones a new owner takes.
fn public_fields(model: &RawModel, add: &mut dyn FnMut(&str, String)) {
    let shown = |c: &Camera| format!("{:?}", c.undecoded);
    let held = (model.camera.iter()).chain(model.scenes.iter().filter_map(|s| s.camera.as_ref()));
    for c in held.filter(|c| c.undecoded != [1.0, 1000.0]) {
        add("field Camera::undecoded", shown(c));
    }
    for d in &model.definitions {
        if let Some(c) = d.thumbnail_camera.as_ref() {
            if c.undecoded != [0.0; 2] && c.undecoded != [1.0, 1000.0] {
                add("field Camera::undecoded", shown(c));
            }
        }
        if d.behavior.extra != 0 {
            add("field Behavior::extra", d.behavior.extra.to_string());
        }
        if d.point_m != [0.0; 3] {
            add("field Definition::point_m", format!("{:?}", d.point_m));
        }
    }
    let mut flags = Vec::new();
    for a in &model.dictionaries {
        flagged(&a.dictionaries, &mut flags);
    }
    for flag in flags {
        add("field Dictionary::flag", flag.to_string());
    }
}

/// The first thumbnail byte of each scene of a stream file that stores one
/// and no thumbnail.
fn stream_thumb_flags(bytes: &[u8]) -> Vec<i128> {
    let flags: Vec<i128> = leaves(bytes)
        .expect("leaves")
        .into_iter()
        .filter(|l| l.path.starts_with("Scene17.thumb_flags["))
        .map(|l| match l.value {
            LeafValue::Int(v) => v,
            v => panic!("{}: {v:?}", l.path),
        })
        .collect();
    flags
        .chunks(2)
        .filter(|c| c != &[1, 1])
        .map(|c| c[0])
        .collect()
}

/// Every row these tests read for themselves, over the corpus.
fn expected() -> &'static BTreeMap<String, Expected> {
    static EXPECTED: OnceLock<BTreeMap<String, Expected>> = OnceLock::new();
    EXPECTED.get_or_init(|| {
        let mut out: BTreeMap<String, Expected> = BTreeMap::new();
        for name in [
            "field Definition::flag",
            "field GuidePoint::flag",
            "field Dimension::undecoded",
            "field PageEnvironment::flags",
            "face bit 0x40",
            "record 0x55fe",
            "carried CameraByte",
            "carried FileLevelRecord",
            "carried ArchiveEntry",
            "record 0x55ff",
            "record 0x5fc5",
            "scene thumbnail flag",
            "unread value",
            "field Camera::undecoded",
            "field Behavior::extra",
            "field Definition::point_m",
            "field Dictionary::flag",
            "field SaveEntry::build",
        ] {
            out.entry(name.into()).or_default();
        }
        let root = corpus_root();
        for path in skp_files(&root) {
            let file = path.strip_prefix(&root).unwrap().display().to_string();
            let bytes = std::fs::read(&path).expect("read a corpus file");
            let model = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{file}: {e}"));
            let mut add = |name: &str, value: String| {
                out.entry(name.into()).or_default().add(&file, value);
            };
            for d in &model.definitions {
                if !d.flag {
                    add("field Definition::flag", "false".into());
                }
            }
            for run in &model.geometry {
                for g in &run.guide_points {
                    if g.flag != 1 {
                        add("field GuidePoint::flag", g.flag.to_string());
                    }
                }
            }
            for d in &model.dimensions {
                if d.undecoded.to_bits() != 0 {
                    add(
                        "field Dimension::undecoded",
                        d.undecoded.to_bits().to_string(),
                    );
                }
            }
            for (_, e) in &model.features.scene_environment {
                if e.flag_a || e.flag_b {
                    add(
                        "field PageEnvironment::flags",
                        format!("{} {}", e.flag_a, e.flag_b),
                    );
                }
            }
            for d in &model.diagnostics {
                match d {
                    Diagnostic::Skipped { class, .. } => {
                        add(&format!("skipped {class}"), String::new());
                    }
                    Diagnostic::UnreadValue { bytes, .. } => {
                        add("unread value", format!("{bytes:?}"));
                    }
                    _ => {}
                }
            }
            public_fields(&model, &mut add);
            if skpwright::detect_container(&bytes) != Container::Archive {
                // Releases 3 to 7 store no thumbnail flags (spec §14).
                let major = model.version.trim_start_matches('{').split('.').next();
                if !matches!(major, Some("3" | "4" | "5" | "6" | "7")) {
                    for flag in stream_thumb_flags(&bytes) {
                        if flag != 1 {
                            add("scene thumbnail flag", flag.to_string());
                        }
                    }
                }
                continue;
            }
            let mut document =
                ArchiveDocument::open(&bytes).unwrap_or_else(|e| panic!("{file}: {e}"));
            // A desktop build is one whose last history entry is of the
            // desktop application. The two edited files whose label and
            // revision are of no row have no build to be written back at.
            let no_row = ["2027/rev-ver-25.skp", "2027/rev-r74-19-refused.skp"];
            let last = model.save_history.last().map(|e| e.app.as_str());
            let desktop = last.is_some_and(|app| app.starts_with("SketchUp Client"));
            if desktop && !no_row.contains(&file.as_str()) {
                let meta = document.entry("meta/meta.dat").expect("meta.dat");
                for number in history_numbers(meta) {
                    add("field SaveEntry::build", number.to_string());
                }
            }
            let tree = document.tree().unwrap_or_else(|e| panic!("{file}: {e}"));
            let mut records = Vec::new();
            walk(&tree, &mut records);
            for r in records {
                match r.tag {
                    0x0dac => {
                        let flags = leaf_u64(r, &[0x07d0, 0x07d3]).unwrap_or(0);
                        if flags & 0x40 != 0 {
                            add("face bit 0x40", "0x40".into());
                        }
                    }
                    0x55f0 => {
                        let hidden = u64::from(leaf_u64(r, &[0x55fc]) == Some(0));
                        if let Some(word) = leaf_u64(r, &[0x55fe]) {
                            if word != hidden {
                                add("record 0x55fe", word.to_string());
                            }
                        }
                        if r.path(&[0x55ff]).is_none() {
                            add("record 0x55ff", "absent".into());
                        }
                    }
                    0x5fc5 => {
                        if let Body::Leaf(word) = &r.body {
                            if word[..] != [0, 0, 0, 0xff] {
                                add("record 0x5fc5", format!("{word:?}"));
                            }
                        }
                    }
                    0x7148 => {
                        if let Some(flag) = leaf_u64(r, &[0x7157]).filter(|&f| f != 1) {
                            add("scene thumbnail flag", flag.to_string());
                        }
                    }
                    0x34bc => {
                        if let Some(byte) = leaf_u64(r, &[0x34ce]) {
                            if byte != 0 {
                                add("carried CameraByte", byte.to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    })
}

#[test]
fn the_committed_ledger_is_the_generated_one() {
    let committed = std::fs::read_to_string(ledger_path()).expect("docs/UNDECODED.md");
    assert!(
        committed == generated(),
        "docs/UNDECODED.md differs from `census undecoded`; generate it anew:\n{}",
        generated()
    );
}

#[test]
fn the_document_is_one_heading_one_table_and_the_reported_keys() {
    let (document, reported) = generated()
        .split_once("\n## Reported by SketchUp, not read\n")
        .expect("the reported keys");
    let listed: Vec<&str> = reported.lines().filter(|l| l.starts_with("- `")).collect();
    let keys = include_str!("read_truth_gaps.txt")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'));
    assert_eq!(listed.len(), keys.count());
    assert!(reported.lines().all(|l| !l.starts_with(['|', '#'])));
    assert!(document.ends_with('\n') && !document.ends_with("\n\n"));
    let lines: Vec<&str> = document.lines().collect();
    assert_eq!(lines[..2], [HEADING, ""]);
    let table = lines.iter().position(|l| *l == HEADER).expect("the table");
    assert_eq!(lines[table - 1], "");
    assert!(lines[2..table].iter().all(|l| !l.starts_with('|')));
    assert_eq!(lines[table + 1], "|---|---|---|---|---|---|");
    assert!(lines[table + 2..].iter().all(|l| l.starts_with("| ")));
    assert_eq!(rows(document).len(), lines.len() - table - 2);
}

#[test]
fn every_row_of_the_ledger_is_listed() {
    let rows = rows(generated());
    for name in [
        "opaque DefinitionLayer",
        "opaque DefinitionMiddle",
        "opaque EdgeWithoutVertices",
        "opaque GuideTail",
        "opaque LoopConvex",
        "opaque LoopUses",
        "opaque SpaceDefinitions",
        "opaque SpaceMaterial",
        "8-bit strings",
        "container without 0x139e",
        "definition without 0x1585",
        "dimension without 0x59da",
        "constant 0x32c8/0x32ca",
        "opaque StyleItems",
        "opaque UnlistedEdges",
        "carried CameraByte",
        "carried MetaString",
        "carried FileLevelRecord",
        "carried ArchiveEntry",
        "field Definition::flag",
        "field GuidePoint::flag",
        "field Dimension::undecoded",
        "field PageEnvironment::flags",
        "face bit 0x40",
        "record 0x55fe",
        "record 0x55ff",
        "record 0x5fc5",
        "scene thumbnail flag",
        "unread value",
        "stream option pair",
        "early display block",
        "camera up as read",
        "stream scene word",
        "current style identity",
        "shared definition id",
        "active section place",
        "meta 0x70",
        "style item set",
        "option set order",
        "field Camera::undecoded",
        "field Behavior::extra",
        "field Definition::point_m",
        "field Dictionary::flag",
        "field SaveEntry::build",
        "fixed-length record lengths",
    ] {
        assert!(rows.contains_key(name), "no row `{name}`");
    }
    let root = corpus_root();
    for (name, row) in &rows {
        if name == "fixed-length record lengths" {
            continue;
        }
        let number = |cell: &str| -> usize {
            cell.parse()
                .unwrap_or_else(|_| panic!("{name}: a number, not `{cell}`"))
        };
        let (files, occurrences, distinct) = (
            number(&row.files),
            number(&row.occurrences),
            number(&row.distinct),
        );
        assert!(files <= occurrences && distinct <= occurrences, "{name}");
        assert_eq!(files == 0, occurrences == 0, "{name}");
        assert_eq!(occurrences == 0, distinct == 0, "{name}");
        if files == 0 {
            assert_eq!(row.examples, "-", "{name}");
            continue;
        }
        let examples: Vec<&str> = row.examples.split(", ").collect();
        assert_eq!(examples.len(), files.min(2), "{name}");
        for e in examples {
            assert!(root.join(e).is_file(), "{name}: no corpus file {e}");
        }
    }
}

#[test]
fn the_undecoded_model_fields_are_counted_over_the_corpus() {
    for name in [
        "field Definition::flag",
        "field GuidePoint::flag",
        "field Dimension::undecoded",
        "field PageEnvironment::flags",
    ] {
        let e = &expected()[name];
        assert!(!e.files.is_empty(), "the premise: {name}");
        e.check(name);
    }
}

#[test]
fn face_bit_0x40_is_counted_from_the_records() {
    let e = &expected()["face bit 0x40"];
    assert_eq!((e.files.len(), e.occurrences), (18, 36), "the premise");
    e.check("face bit 0x40");
}

#[test]
fn record_0x55fe_is_counted_from_the_records() {
    let e = &expected()["record 0x55fe"];
    // The ten files of the census (spec §16.13; `2024/formulas.skp` first).
    assert_eq!((e.files.len(), e.occurrences), (10, 13), "the premise");
    e.check("record 0x55fe");
}

#[test]
fn the_carried_families_are_counted_over_the_corpus() {
    // `0x34ce` is 1 in 31 cameras of one file (spec §16.9).
    let camera = &expected()["carried CameraByte"];
    assert_eq!(camera.files, ["third-party/theater-2026.skp"]);
    assert_eq!(camera.occurrences, 31);
    camera.check("carried CameraByte");
    // No committed file holds unrecognized content (design D8).
    expected()["carried FileLevelRecord"].check("carried FileLevelRecord");
    expected()["carried ArchiveEntry"].check("carried ArchiveEntry");
    // `0x6a` and `0x6b` are empty in every corpus file but one template,
    // and `0x6c` and `0x6e` in every one (spec §16.2).
    let strings = row("carried MetaString");
    assert_eq!(strings.files, "1");
    assert_eq!(strings.examples, "2024/startup_seed.skp");
}

#[test]
fn a_scene_thumbnail_flag_is_counted() {
    let e = &expected()["scene thumbnail flag"];
    // Ten archive files of the corpus hold such a scene.
    let archive = e
        .files
        .iter()
        .filter(|f| skpwright::detect_container(&corpus_bytes(f)) == Container::Archive);
    assert_eq!(archive.count(), 10, "the premise: {:?}", e.files);
    assert!(e.files.iter().any(|f| f == "2026/scene-no-camera.skp"));
    e.check("scene thumbnail flag");
}

#[test]
fn a_text_without_0x55ff_is_counted() {
    let e = &expected()["record 0x55ff"];
    assert_eq!(e.files, ["2024/formulas.skp"], "the premise");
    assert_eq!(e.occurrences, 4);
    e.check("record 0x55ff");
}

#[test]
fn a_dimension_word_other_than_the_writers_is_counted() {
    let e = &expected()["record 0x5fc5"];
    assert_eq!(e.files, ["2022/v_slot_RPI_mount.skp"], "the premise");
    assert_eq!(e.occurrences, 1);
    e.check("record 0x5fc5");
}

#[test]
fn the_public_fields_of_undecoded_meaning_are_counted() {
    let extra = &expected()["field Behavior::extra"];
    assert!(extra
        .files
        .iter()
        .any(|f| f == "third-party/theater-2017.skp"));
    assert!(extra.values.contains(&0x7a.to_string()));
    for name in [
        "field Camera::undecoded",
        "field Behavior::extra",
        "field Definition::point_m",
        "field Dictionary::flag",
        "field SaveEntry::build",
    ] {
        expected()[name].check(name);
    }
}

/// Give the first value record of the first dictionary pairs list `r`
/// holds a type no reader knows; true when one was found.
fn make_unknown(r: &mut Record) -> bool {
    if r.tag == 0x36B5 {
        let list = r.children_mut().expect("pairs");
        let at = list.iter().position(|k| k.tag == 0x38A4).expect("a value");
        list[at] = Record::kids(0x38A4, vec![Record::leaf(0x38FE, vec![1, 2, 3])]);
        return true;
    }
    r.children_mut()
        .is_some_and(|kids| kids.iter_mut().any(make_unknown))
}

/// The rows of the ledger of one file.
fn rows_of(bytes: &[u8]) -> BTreeMap<String, Row> {
    let mut ledger = Ledger::default();
    ledger.add("fixture.skp", bytes).expect("read");
    rows(&ledger.table())
}

/// No committed file holds an unread value, so one is made (as in
/// `typed_values.rs`).
#[test]
fn an_unread_value_has_a_row() {
    expected()["unread value"].check("unread value");
    let mut d = doc(&corpus_bytes("2025/attribute_bool_time_2025.skp"));
    let mut tree = d.tree().unwrap();
    assert!(make_unknown(&mut tree));
    d.set_tree(&tree);
    let got = rows_of(&d.write().unwrap());
    let row = &got["unread value"];
    assert_eq!((row.files.as_str(), row.occurrences.as_str()), ("1", "1"));
}

/// Set every byte of the records `0x7384` and `0x7387` to zero.
fn zero_display_records(r: &mut Record) {
    if matches!(r.tag, 0x7384 | 0x7387) {
        if let Body::Leaf(bytes) = &mut r.body {
            bytes.fill(0);
        }
    }
    if let Some(all) = r.children_mut() {
        all.iter_mut().for_each(zero_display_records);
    }
}

/// A display record whose bytes are all zero is no value to count.
#[test]
fn a_zero_display_record_is_not_counted() {
    let seed = corpus_bytes("2024/startup_seed.skp");
    assert_eq!(rows_of(&seed)["carried DisplayRecord"].occurrences, "2");
    let mut d = doc(&seed);
    let mut tree = d.tree().unwrap();
    assert!(!kids(&tree).is_empty());
    zero_display_records(&mut tree);
    d.set_tree(&tree);
    let got = rows_of(&d.write().unwrap());
    assert!(!got.contains_key("carried DisplayRecord"), "{got:?}");
}

/// The files, values and examples the stream reader keeps of each undecoded
/// field (`carried.rs` `OpaqueField`), counted in the crate over the
/// corpus when this test was written: one value per owner of
/// `Carried`'s undecoded fields, whether or not a write counts it.
#[test]
fn the_undecoded_stream_fields_are_counted_over_the_corpus() {
    for (name, files, occurrences, examples) in [
        (
            "opaque DefinitionLayer",
            30,
            2589,
            "2013/annotation-order.skp, 2014/annotation-order.skp",
        ),
        ("opaque DefinitionMiddle", 0, 0, "-"),
        ("opaque EdgeWithoutVertices", 0, 0, "-"),
        ("opaque GuideTail", 1, 1, "2018/annotation-order.skp"),
        (
            "opaque LoopConvex",
            17,
            406,
            "2013/annotation-order.skp, 2014/annotation-order.skp",
        ),
        ("opaque LoopUses", 0, 0, "-"),
        ("opaque SpaceDefinitions", 0, 0, "-"),
        ("opaque SpaceMaterial", 0, 0, "-"),
        ("8-bit strings", 0, 0, "-"),
        ("stream option pair", 1, 8, "2017/print-scale.skp"),
        ("early display block", 0, 0, "-"),
        ("camera up as read", 0, 0, "-"),
        ("stream scene word", 0, 0, "-"),
        ("current style identity", 0, 0, "-"),
        ("shared definition id", 0, 0, "-"),
        ("active section place", 0, 0, "-"),
        (
            "opaque StyleItems",
            2,
            2,
            "2017/style-sketchy.skp, pairs/probe/style-f32-8.skp",
        ),
        ("opaque UnlistedEdges", 0, 0, "-"),
    ] {
        let got = row(name);
        assert_eq!(
            (got.files, got.occurrences, got.examples.as_str()),
            (files.to_string(), occurrences.to_string(), examples),
            "{name}"
        );
    }
}

/// The committed files that hold them are as SketchUp and the build table
/// have them, but for the edited files of a build the table does not list,
/// whose `0x70` counts.
#[test]
fn the_values_a_build_decides_are_counted_where_a_file_holds_others() {
    for (name, files, examples) in [
        (
            "meta 0x70",
            "3",
            "2027/rev-r74-0-box.skp, 2027/rev-r74-17-hatch.skp",
        ),
        ("style item set", "0", "-"),
        ("option set order", "0", "-"),
    ] {
        let got = row(name);
        assert_eq!(
            (got.files.as_str(), got.examples.as_str()),
            (files, examples),
            "{name}"
        );
    }
}

/// A style document without an item, and a list of option sets in another
/// order, each have a row.
#[test]
fn another_style_item_set_and_another_option_set_order_are_counted() {
    let source = corpus_bytes("2026/box.skp");
    let rows = rows_of(&source);
    assert!(!rows.contains_key("style item set"), "premise");
    assert!(!rows.contains_key("option set order"), "premise");

    let mut doc = ArchiveDocument::open(&source).unwrap();
    let names = doc.entry_names();
    let style = (names.iter())
        .find(|n| n.starts_with("styles/") && n.ends_with("/style.xml"))
        .expect("a style document")
        .to_string();
    let text = String::from_utf8(doc.entry(&style).unwrap().to_vec()).unwrap();
    let start = text.find("<sty:item id=\"8100\">").expect("the item");
    let close = "</sty:item>";
    let end = start + text[start..].find(close).unwrap() + close.len();
    doc.set_entry(&style, [&text[..start], &text[end..]].concat().into_bytes());
    let mut tree = doc.tree().unwrap();
    tree.path_mut(&[0x0200, 0x61a8, 0x61a9])
        .and_then(Record::children_mut)
        .expect("the sets")
        .reverse();
    doc.set_tree(&tree);
    let rows = rows_of(&doc.write().unwrap());
    for name in ["style item set", "option set order"] {
        let got = rows.get(name).unwrap_or_else(|| panic!("no row `{name}`"));
        assert_eq!(got.occurrences, "1", "{name}");
    }
}

#[test]
fn a_definitions_own_layer_record_is_marked_as_unused() {
    let remark = row("opaque DefinitionLayer").remark;
    assert!(
        remark.contains("known content, unused by SketchUp, dropped by its own conversion"),
        "{remark}"
    );
}

#[test]
fn each_skipped_class_of_the_corpus_has_a_row() {
    let met: Vec<&String> = expected()
        .keys()
        .filter(|k| k.starts_with("skipped "))
        .collect();
    assert!(generated().contains(HEADER), "no table");
    let listed = rows(generated());
    let listed: Vec<&String> = listed
        .keys()
        .filter(|k| k.starts_with("skipped "))
        .collect();
    assert_eq!(listed, met);
    for name in met {
        let got = row(name);
        assert_eq!(
            got.files,
            expected()[name].files.len().to_string(),
            "{name}"
        );
        assert_eq!(
            got.occurrences,
            expected()[name].occurrences.to_string(),
            "{name}"
        );
    }
}

/// The records the archive writer writes as a constant, as the end of the
/// path that leads to each (the record's tag last, its parents before it)
/// and the bytes written.
const CONSTANTS: &[(&[u16], &[u8])] = &[
    // The top record and the definition lists.
    (&[0x01F4, 0x0063], &[0; 4]),
    (&[0x01F4, 0x020A], b"meta/meta.dat"),
    (&[0x01F4, 0x020F], &[0; 4]),
    (&[0x01F4, 0x0214], &[0]),
    (&[0x01F9, 0x0063], &[0; 4]),
    (&[0x1770, 0x0063], &[0; 4]),
    (&[0x1771, 0x0063], &[0; 4]),
    // Entity containers and procedure results.
    (&[0x1388, 0x139E], &[]),
    (&[0x01F6, 0x1388, 0x07D0, 0x07D3], &[0x06]),
    (&[0x13EC, 0x1388, 0x07D0, 0x07D3], &[0x06]),
    (&[0x13EC, 0x1388, 0x139F], &[1]),
    (&[0x4650, 0x07D0, 0x07D3], &[0x06]),
    // Cameras.
    (&[0x34BC, 0x34C6], &[1]),
    (&[0x34BC, 0x34C7], &[0]),
    (&[0x34BC, 0x34C8], &[]),
    // Texts, curves, line styles.
    (&[0x55F0, 0x55F6], &[1]),
    (&[0x55F0, 0x55F8], &[0]),
    (&[0x55F0, 0x55FB], &[1, 0, 0, 0]),
    (&[0x4A38, 0x4A3A], &[0]),
    (&[0x4076, 0x4079], &1.0f64.to_le_bytes()),
    (&[0x4076, 0x407A], &1.0f64.to_le_bytes()),
    (&[0x4076, 0x407C], &[0]),
    // Materials, layers and the root layer folder.
    // `0x32ca` of a layer's colour; a material's says whether it is an
    // image's own.
    (&[0x3C8F, 0x32C8, 0x32CA], &[1]),
    (&[0x32C8, 0x32CB], &[]),
    (&[0x3A9B, 0x3E80, 0x3E81], &[]),
    (&[0x3A9B, 0x3E80, 0x3E82], &[0]),
    (&[0x3A9B, 0x3E80, 0x3E84], &[]),
    (&[0x3A9B, 0x3E80, 0x3E85], &[0]),
    // Text and dimension defaults.
    (&[0x57E4, 0x57E8], &[1, 0, 0, 0]),
    (&[0x57E4, 0x57E9], &[0]),
    (&[0x57E4, 0x57EB], &[1]),
    (&[0x5FB4, 0x5FB7], &[1]),
    (&[0x5FB4, 0x5FB8], &[5, 0, 0, 0]),
    (&[0x5FB4, 0x5FB9], &[10, 0, 0, 0]),
    (&[0x5FB4, 0x5FBA], &[1, 0, 0, 0]),
    (&[0x5FB4, 0x5FBC], &[10, 0, 0, 0]),
    (&[0x5FB4, 0x5FBE], &[0xFF, 0, 0, 0xFF]),
    (&[0x5FB4, 0x5FC1], &0.6f64.to_le_bytes()),
    (&[0x5FB4, 0x5FC3], &10.0f64.to_le_bytes()),
    // Watermarks and matched photos.
    (&[0x2EE0, 0x2EE2], &[0]),
    (&[0x2AF8, 0x2AFA], &[0; 4]),
    (&[0x2AF8, 0x2AFE], &[0; 4]),
    (&[0x2904, 0x2906], &[1]),
    (&[0x2904, 0x2909], &[0; 24]),
    (&[0x2904, 0x290A], &[0; 8]),
    (&[0x2904, 0x290B], &[0; 4]),
    // Scenes.
    (&[0x715B, 0x7B11], &[0; 4]),
    (&[0x715B, 0x7B12], &1.0f32.to_le_bytes()),
    (&[0x715B, 0x7B13], &1.0f32.to_le_bytes()),
    (&[0x715B, 0x7B14], &[0]),
    (&[0x715B, 0x7B15], &[0; 4]),
    (&[0x715B, 0x7B16], &[0; 4]),
    (&[0x7148, 0x715C], &[]),
    // The list behind `0x0213`, and the behavior under `0x020e`.
    (&[0x7D64, 0x7D65], &[]),
    (&[0x020E, 0x1B58, 0x1B59], &[0; 4]),
    (&[0x020E, 0x1B58, 0x1B5A], &[0; 4]),
    (&[0x020E, 0x1B58, 0x1B5B], &[0]),
    (&[0x020E, 0x1B58, 0x1B5C], &[0]),
    (&[0x020E, 0x1B58, 0x1B5D], &[0]),
    (&[0x020E, 0x1B58, 0x1B5E], &[0]),
    // The headers of definition containers and snaps, the quality of a
    // definition's thumbnail, and a face's texture-placement marker.
    (&[0x157C, 0x1388, 0x07D0, 0x07D3], &[0x06]),
    (&[0x7530, 0x07D0, 0x07D3], &[0x06]),
    (&[0x251C, 0x251E, 0x2328, 0x232C], &[70, 0, 0, 0]),
    (&[0x2710, 0x36B0], &[]),
    // The rendering record.
    (&[0x733C, 0x7364], &[1, 0, 0, 0]),
    (&[0x733C, 0x7379], &[1]),
    // 20 degrees as SketchUp stores it.
    (&[0x733C, 0x737A], &0x3FD6_5718_4AE7_4488u64.to_le_bytes()),
    (&[0x733C, 0x737B], &[1]),
    // The payload of a text that SketchUp leaves empty.
    (&[0x55F0, 0x55FF], &[]),
    // `meta/meta.dat`.
    (&[0x0064, 0x0069], &[1]),
    (&[0x0064, 0x0071], &[0]),
    (&[0x0064, 0x0072], &[0]),
    (&[0x0064, 0x0073], &[1, 0]),
    (&[0x0064, 0x0079], &[0]),
    (&[0x0067, 0x2328, 0x232C], &[90, 0, 0, 0]),
    (&[0x0068, 0x2328, 0x232C], &[90, 0, 0, 0]),
];

/// Rows whose name is not the whole of the path that is searched: a scene's
/// hatch block, `0x7388`, the default with a black fill colour.
const NAMED_CONSTANTS: &[(&[u16], &str, &str)] = &[(
    &[0x714D, 0x733C, 0x7388],
    "constant 0x733c/0x7388",
    "0a7d3a0000000c7d04000000000000ff0d7d00000000127d000000000e7d040000000000803f0f7d040000000000803f147d0400000000000000137d00000000",
)];

/// The stock line styles, whose names and patterns differ by position.
const PER_ORDINAL: &[(&[u16], &[&str])] = &[
    (
        &[0x4076, 0x4077],
        &[
            "Solid Basic",
            "Short dash",
            "Dash",
            "Dot",
            "Dash dot",
            "Dash double-dot",
            "Dash triple-dot",
            "Double-dash dot",
            "Double-dash double-dot",
            "Double-dash triple-dot",
            "Long-dash dash",
            "Long-dash double-dash",
        ],
    ),
    (
        &[0x4076, 0x4078],
        &[
            "16.0",
            "6.0, -6.0",
            "12.0, -6.0",
            "1.0, -6.0",
            "12.0, -6.0, 1.0, -6.0",
            "12.0, -6.0, 1.0, -6.0, 1.0, -6.0",
            "12.0, -6.0, 1.0, -6.0, 1.0, -6.0, 1.0, -6.0",
            "12.0, -6.0, 12.0, -6.0, 1.0, -6.0",
            "12.0, -6.0, 12.0, -6.0, 1.0, -6.0, 1.0, -6.0",
            "12.0, -6.0, 12.0, -6.0, 1.0, -6.0, 1.0, -6.0, 1.0, -6.0",
            "36.0, -10.0, 12.0, -10.0",
            "36.0, -10.0, 12.0, -10.0, 12.0, -10.0",
        ],
    ),
];

/// Rows of records that no committed file holds.
const NO_FILE: &[&str] = &[
    "constant 0x0067/0x2328/0x232c",
    "constant 0x0068/0x2328/0x232c",
];

/// Rows whose other value is reported as lost: (name, what the writer writes,
/// where it is a literal).
const REPORTED_CONSTANTS: &[(&str, Option<&str>)] = &[
    ("constant 0x55f0/0x55ff", Some("empty")),
    ("constant 0x3a9b/0x3e80/0x3e84", Some("empty")),
    ("constant 0x3c8f/0x32c8/0x05dc/0x05dd", None),
    ("constant 0x3c8f/0x32c8/0x32cd", None),
    ("constant 0x3c8f/0x32c8/0x32cf", None),
    ("constant line style list length", None),
    ("constant line style list order", None),
    ("constant layer material@workflow", None),
    ("constant layer material pbrMR", None),
    ("constant nprEdge image@id", None),
    ("constant image@id", Some("1")),
    ("constant Texture17.attrs", None),
    ("constant Layer17.zero", Some("0000")),
    ("constant LineStyle17.zero", Some("0000")),
    ("constant LineStyle17.pid2", None),
    ("constant ArcCurve17.head[1..5]", None),
    ("constant Loop17.c[0]", None),
    ("constant Scene17.thumb_kind", None),
    ("constant Scene17.thumb_flags[1]", None),
    ("constant Space.groups", Some("00000000000000")),
    ("constant AttrNamed.four", Some("00000000")),
    ("constant scene Axes17.shown", None),
    ("constant File17.fonts_pre", Some("000000")),
];

/// Carried rows that are not archive records: (name, what the writer writes,
/// as hex, or `None` where it is text or differs by release or position).
const CARRIED_CONSTANTS: &[(&str, Option<&str>)] = &[
    ("constant screenimage@info_found", None),
    ("constant hatch_pattern_settings@hasTexture", None),
    ("constant style item 7019", None),
    ("constant material@type", None),
    ("constant layer material@type", None),
    ("constant layer material@hasTexture", None),
    ("constant layer material@colorizeType", None),
    ("layer material dictionaries", None),
    ("flag bits on edge", None),
    ("flag bits on instance", None),
    ("flag bits on image", None),
    ("flag bits on guide", None),
    ("flag bits on guide point", None),
    ("flag bits on polyline", None),
    ("flag bits on section plane", None),
    ("flag bits on text", None),
    ("flag bits on dimension", None),
    ("flag bits on radial dimension", None),
    ("constant Material17.solid_b", Some("00")),
    ("constant Material17.empty", None),
    ("constant Texture17.b", Some("00")),
    ("constant Layer17.two", Some("0001")),
    ("constant Layer17.empty", None),
    ("constant Layer17.kind", Some("00000000")),
    ("constant Layer17.colorize", Some("00000000")),
    ("constant LineStyle17.scales", None),
    ("constant LineStyle17.name", None),
    ("constant LineStyle17.pattern", None),
    ("constant Curve17.b", Some("00")),
    ("constant ArcCurve17.head[0]", Some("00")),
    ("constant Anchor17.four", Some("04000000")),
    ("constant Text17.one", Some("01000000")),
    ("constant Text17.a", Some("01")),
    ("constant Text17.b", Some("00")),
    ("constant Text17.tail", Some("00000000")),
    ("constant Ftc17.zero", Some("00000000")),
    ("constant Scene17.one", Some("01")),
    ("constant Style17.three", Some("03000000")),
    ("constant Style17.empty", None),
    ("constant Watermark17.zero", Some("00")),
    ("watermark background byte", None),
    ("constant BackgroundImage17.zero", Some("00000000")),
    ("constant BackgroundImage17.zero2", Some("00000000")),
    ("constant BackgroundImage17.one", Some("01")),
    ("constant BackgroundImage17.tail", None),
    ("constant Shadow17.tail[13]", Some("00")),
    ("constant Camera17.one", Some("0100")),
    (
        "constant Camera17.body[105..129]",
        Some("000000000000000000000000000000000000000000000000"),
    ),
    ("constant Drawbase.locked", Some("00")),
    ("constant Drawbase.soft", Some("00")),
    ("constant Drawbase.smooth", Some("00")),
    ("constant Space.groups.3[4..6]", Some("0000")),
    ("constant Texture17.c", None),
    ("constant Layer17.internal", None),
    ("constant Text17.tail[1]", None),
    ("constant Space.drawbase", None),
    ("constant material Dib.quality", None),
    ("constant File17.view_photo", None),
    ("constant File17.tail_count", None),
    ("constant Dib.subtype", None),
    ("constant Dib.quality", Some("46000000")),
    ("constant Axes17.shown", Some("00")),
    ("constant Axes17.drawbase", Some("000101000000")),
    ("constant File17.doc_type", None),
    (
        "constant File17.b15",
        Some("010000000000000000000000000000"),
    ),
    ("constant File17.options_name", None),
    ("constant File17.root[0]", Some("02000000")),
    ("constant File17.root[1]", Some("b0040000")),
    ("constant File17.root[4]", Some("00000000")),
    ("constant File17.z70", None),
    ("constant File17.zero", Some("00000000")),
    ("constant File17.dimension_defaults", None),
    ("constant File17.text_defaults", Some("010000000001")),
];

const CARRIED_REMARK: &str = "kept while its owner is as read";
const REPORTED_REMARK: &str = "another value is reported as lost";

/// `constant` and the tags of the entry.
fn constant_row(path: &[u16]) -> String {
    let tags: Vec<String> = path.iter().map(|t| format!("{t:#06x}")).collect();
    format!("constant {}", tags.join("/"))
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "empty".into();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn walk_paths<'a>(rec: &'a Record, path: &mut Vec<u16>, f: &mut dyn FnMut(&[u16], &'a Record)) {
    path.push(rec.tag);
    f(path, rec);
    if let Body::Kids(kids) = &rec.body {
        for k in kids {
            walk_paths(k, path, f);
        }
    }
    path.pop();
}

/// The records in bytes the record tree does not split, as `(path, bytes)`:
/// those of `meta/meta.dat` and of the matched photos (`0x0201`). They carry
/// no mark of which hold others, so those that lead to a constant are named.
fn byte_leaves(bytes: &[u8], path: &mut Vec<u16>, out: &mut Vec<(Vec<u16>, Vec<u8>)>) {
    let mut at = 0;
    while at + 6 <= bytes.len() {
        let tag = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let len = u32::from_le_bytes(bytes[at + 2..at + 6].try_into().unwrap()) as usize;
        let body = &bytes[at + 6..at + 6 + len];
        path.push(tag);
        if matches!(
            tag,
            0x0064 | 0x0067 | 0x0068 | 0x2328 | 0x2904 | 0x2905 | 0x2AF8
        ) {
            byte_leaves(body, path, out);
        } else {
            out.push((path.clone(), body.to_vec()));
        }
        path.pop();
        at += 6 + len;
    }
}

/// What the archive files of the corpus hold of each constant row.
fn constants_held() -> BTreeMap<String, Expected> {
    let mut out: BTreeMap<String, Expected> = BTreeMap::new();
    let searched: Vec<(&[u16], String)> = (CONSTANTS.iter())
        .map(|(path, _)| (*path, constant_row(path)))
        .chain((NAMED_CONSTANTS.iter()).map(|(path, name, _)| (*path, name.to_string())))
        .chain((PER_ORDINAL.iter()).map(|(path, _)| (*path, constant_row(path))))
        .collect();
    for (_, name) in &searched {
        out.entry(name.clone()).or_default();
    }
    let root = corpus_root();
    for path in skp_files(&root) {
        let file = path.strip_prefix(&root).unwrap().display().to_string();
        let bytes = std::fs::read(&path).expect("read a corpus file");
        if skpwright::detect_container(&bytes) != Container::Archive {
            continue;
        }
        let mut d = doc(&bytes);
        let tree = d.tree().unwrap_or_else(|e| panic!("{file}: {e}"));
        let mut met: Vec<(Vec<u16>, Vec<u8>)> = Vec::new();
        byte_leaves(d.entry("meta/meta.dat").unwrap(), &mut Vec::new(), &mut met);
        walk_paths(&tree, &mut Vec::new(), &mut |at, rec| {
            if let Body::Leaf(b) = &rec.body {
                match rec.tag {
                    0x0201 => byte_leaves(b, &mut at.to_vec(), &mut met),
                    _ => met.push((at.to_vec(), b.clone())),
                }
            }
        });
        for (at, b) in &met {
            for (suffix, name) in &searched {
                if at.ends_with(suffix) {
                    out.get_mut(name).unwrap().add(&file, hex(b));
                }
            }
        }
    }
    out
}

/// A record written as a constant is an undecoded value that is the same in
/// every file seen: one row for each, its files those that hold the record,
/// and its remark opening with the bytes written, in hex between backticks
/// (`empty` for a record of no bytes).
#[test]
fn the_constant_records_have_rows() {
    let held = constants_held();
    let single = (CONSTANTS.iter())
        .map(|(path, written)| (constant_row(path), hex(written)))
        .chain((NAMED_CONSTANTS.iter()).map(|(_, n, w)| (n.to_string(), w.to_string())));
    for (name, written) in single {
        let e = &held[&name];
        assert!(
            e.values.iter().all(|v| *v == written),
            "{name}: the premise, the corpus holds {:?}",
            e.values
        );
        e.check(&name);
        let remark = row(&name).remark;
        assert!(
            remark.starts_with(&format!("`{written}`")),
            "{name}: {remark}"
        );
        let reported = REPORTED_CONSTANTS.iter().any(|(n, _)| *n == name);
        let handled = if reported {
            REPORTED_REMARK
        } else {
            CARRIED_REMARK
        };
        assert!(remark.contains(handled), "{name}: {remark}");
        if NO_FILE.contains(&name.as_str()) {
            assert!(
                remark.contains("no committed file; synthetic test only"),
                "{name}: {remark}"
            );
        }
    }
    for (path, values) in PER_ORDINAL {
        let name = constant_row(path);
        let e = &held[&name];
        let written: BTreeSet<String> = values.iter().map(|v| hex(v.as_bytes())).collect();
        assert_eq!(e.values, written, "{name}: the premise");
        e.check(&name);
        let remark = row(&name).remark;
        assert!(remark.contains(CARRIED_REMARK), "{name}: {remark}");
    }
}

/// The sites that are not archive records each have a row, its remark saying
/// how another value is handled.
#[test]
fn the_other_constants_have_rows() {
    let listed = rows(generated());
    for (handled, sites) in [
        (CARRIED_REMARK, CARRIED_CONSTANTS),
        (REPORTED_REMARK, REPORTED_CONSTANTS),
    ] {
        for (name, written) in sites {
            let remark = &listed
                .get(*name)
                .unwrap_or_else(|| panic!("no row `{name}`"))
                .remark;
            assert!(remark.contains(handled), "{name}: {remark}");
            if let Some(written) = written {
                assert!(
                    remark.starts_with(&format!("`{written}`")),
                    "{name}: {remark}"
                );
            }
        }
    }
}

// ------------------- a constant of the rendering table holding another value

/// The paths to the rendering record of the view and of the scenes' first.
const VIEW_RECORD: [u16; 2] = [0x01FB, 0x733C];
const SCENE_RECORD: [u16; 6] = [0x0207, 0x6D60, 0x6D61, 0x7148, 0x714D, 0x733C];

/// `name` with the entry `tag` of the rendering record at `path` set to
/// `value`.
fn with_constant(name: &str, path: &[u16], tag: u16, value: &[u8]) -> Vec<u8> {
    let mut d = doc(&corpus_bytes(name));
    let mut tree = d.tree().expect("the record tree");
    let record = tree.path_mut(path).expect("a rendering record");
    let field = record.get_mut(tag).expect("the field");
    assert!(field.bytes() != Some(value), "the premise: {tag:#06x}");
    *field = Record::leaf(tag, value.to_vec());
    d.set_tree(&tree);
    d.write().expect("written")
}

fn skipped(m: &Model) -> Vec<String> {
    (m.diagnostics().iter())
        .filter_map(|d| match d {
            Diagnostic::Skipped { class, .. } => Some(class.clone()),
            _ => None,
        })
        .collect()
}

/// A rendering constant holding another value is reported as unusual and
/// kept: the model is not read in part, a write to the same container says
/// nothing, and one to the other counts it.
#[test]
fn another_value_in_a_rendering_constant_is_reported() {
    let other: [(u16, Vec<u8>); 4] = [
        (0x7364, vec![2, 0, 0, 0]),
        (0x7379, vec![0]),
        (0x737A, 0.5f64.to_le_bytes().to_vec()),
        (0x737B, vec![0]),
    ];
    let source = "2027/n-style-edge-colour-restored.skp";
    let cases = other
        .iter()
        .map(|(tag, value)| (source, &VIEW_RECORD[..], *tag, value))
        .chain([(
            "2027/g-page-folders.skp",
            &SCENE_RECORD[..],
            other[0].0,
            &other[0].1,
        )]);
    for (name, path, tag, value) in cases {
        let what = format!("{tag:#06x} of {name} at {path:04x?}");
        let file = with_constant(name, path, tag, value);
        let m = Model::parse(&file).expect("the file reads");
        let class = format!("constant 0x733c/{tag:#06x}");
        assert_eq!(skipped(&m), Vec::<String>::new(), "{what}");
        assert_eq!(unusual(&m), [(class, 1)], "{what}");
        assert!(!m.read_in_part(), "{what}");
        for (release, counted) in [(Release::R2027, 0), (Release::R2017, 1)] {
            let options = WriteOptions::new()
                .release(release)
                .env(WriteEnv::new(1_700_000_000, 7))
                .unchecked();
            let notes = m.to_bytes(&options).expect("written").notes;
            let replaced = NoteKind::CarriedValueReplaced(CarriedFamily::Constant);
            let count: usize = (notes.iter())
                .filter(|n| n.kind() == replaced)
                .filter_map(|n| n.count())
                .sum();
            assert_eq!(count, counted, "{what} at {release:?}: {notes:?}");
        }
    }
}

fn unusual(m: &Model) -> Vec<(String, usize)> {
    (m.diagnostics().iter())
        .filter_map(|d| match d {
            Diagnostic::UnusualValue { class, count, .. } => Some((class.clone(), *count)),
            _ => None,
        })
        .collect()
}

// --------- the undecoded bytes of the stream rendering block (rulings R22.7)

/// Offset in the 2017 block, the bytes written there, and the archive tag the
/// bytes pair with.
const STREAM_CONSTANTS: &[(usize, &[u8], Option<u16>)] = &[
    (55, &[0], None),
    (57, &[0; 4], None),
    (109, &[1, 0, 0, 0], Some(0x7364)),
    (164, &[1], Some(0x7379)),
    (165, &0x3FD6_5718_4AE7_4488u64.to_le_bytes(), Some(0x737A)),
    (173, &[1], Some(0x737B)),
];

/// The tail after the view's block, from release 6; before it, its first
/// four bytes.
const TAIL: [u8; 8] = [0, 0, 0, 0, 1, 0, 0, 0];

/// The spans of the 2017 block that the release numbered `major` holds, in
/// the order it holds them (§14; from 206 on, the bytes 2018 and later add).
fn block_parts(major: u32) -> &'static [(usize, usize)] {
    match major {
        3 => &[(0, 45), (56, 87), (121, 125), (129, 174)],
        4 => &[(0, 45), (56, 87), (121, 174)],
        5 => &[(0, 87), (121, 178)],
        6 => &[(0, 179)],
        7 => &[(0, 187)],
        18 => &[(0, 160), (206, 211), (160, 206)],
        19 => &[(0, 7), (211, 212), (7, 160), (206, 211), (160, 206)],
        20 => &[
            (0, 7),
            (211, 212),
            (7, 57),
            (212, 213),
            (57, 160),
            (206, 211),
            (160, 206),
        ],
        _ => &[(0, 206)],
    }
}

/// Where the block of release `major` holds the `len` bytes of 2017 offset
/// `at`, where it does.
fn held_at(major: u32, at: usize, len: usize) -> Option<usize> {
    let mut start = 0;
    for &(a, b) in block_parts(major) {
        if a <= at && at + len <= b {
            return Some(start + at - a);
        }
        start += b - a;
    }
    None
}

fn block_len(major: u32) -> usize {
    block_parts(major).iter().map(|(a, b)| b - a).sum()
}

fn major_of(model: &RawModel) -> u32 {
    let version = model.version.trim_start_matches('{');
    let major = version.split('.').next().unwrap();
    major.parse().expect("a version")
}

/// Where each rendering block of a stream file starts, the view's first, found
/// by the f64 at +165 that every block of the corpus holds.
fn stream_blocks(bytes: &[u8], major: u32) -> Vec<usize> {
    let sign = STREAM_CONSTANTS[4].1;
    let at = held_at(major, 165, 8).expect("every release holds +165");
    bytes
        .windows(sign.len())
        .enumerate()
        .filter(|(_, w)| *w == sign)
        .map(|(i, _)| i - at)
        .collect()
}

fn stream_row(offset: usize) -> String {
    format!("constant stream rendering +{offset}")
}

/// What the stream files of the corpus hold of each row.
fn stream_constants_held() -> BTreeMap<String, Expected> {
    let mut out: BTreeMap<String, Expected> = BTreeMap::new();
    let root = corpus_root();
    for path in skp_files(&root) {
        let file = path.strip_prefix(&root).unwrap().display().to_string();
        let bytes = std::fs::read(&path).expect("read a corpus file");
        if skpwright::detect_container(&bytes) != Container::Stream {
            continue;
        }
        let model = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{file}: {e}"));
        let major = major_of(&model);
        let blocks = stream_blocks(&bytes, major);
        let scenes = model.scenes.iter().filter(|s| s.rendering.is_some());
        assert!(
            blocks.len() > scenes.count(),
            "{file}: the premise, {} blocks",
            blocks.len()
        );
        for &base in &blocks {
            for &(offset, written, _) in STREAM_CONSTANTS {
                if let Some(at) = held_at(major, offset, written.len()) {
                    let value = hex(&bytes[base + at..][..written.len()]);
                    out.entry(stream_row(offset)).or_default().add(&file, value);
                }
            }
        }
        let len = if major >= 6 { 8 } else { 4 };
        let tail = hex(&bytes[blocks[0] + block_len(major)..][..len]);
        out.entry(stream_row(206)).or_default().add(&file, tail);
    }
    out
}

/// One row for each undecoded field of the stream rendering block, its remark
/// opening with the bytes written and naming the archive tag they pair with.
#[test]
fn the_stream_rendering_constants_have_rows() {
    let held = stream_constants_held();
    for &(offset, written, tag) in STREAM_CONSTANTS {
        let name = stream_row(offset);
        let e = &held[&name];
        assert!(
            e.values.iter().all(|v| *v == hex(written)),
            "{name}: the premise, the corpus holds {:?}",
            e.values
        );
        e.check(&name);
        let remark = row(&name).remark;
        assert!(
            remark.starts_with(&format!("`{}`", hex(written))),
            "{name}: {remark}"
        );
        if let Some(tag) = tag {
            assert!(remark.contains(&format!("{tag:#06x}")), "{name}: {remark}");
        }
    }
    let name = stream_row(206);
    let e = &held[&name];
    let whole = [hex(&TAIL[..4]), hex(&TAIL)];
    assert_eq!(e.values, whole.into_iter().collect(), "{name}: the premise");
    e.check(&name);
    let remark = row(&name).remark;
    assert!(
        remark.starts_with(&format!("`{}`", hex(&TAIL))),
        "{name}: {remark}"
    );
}

// ------------------- the other constant rows, counted apart from the ledger

/// The files and occurrences these tests find of each XML, stream-field,
/// flag-bit and absent-record row.
#[derive(Default)]
struct Counts(BTreeMap<String, Expected>);

impl Counts {
    fn add(&mut self, name: &str, file: &str) {
        self.0
            .entry(name.into())
            .or_default()
            .add(file, String::new());
    }
}

/// The release a stream field is first and last stored in (spec §14): a
/// major version from `.0` to below `.1`.
const EVERY: (u32, u32) = (0, 100);

/// The stream rows one object of the struct `name` holds, from the census
/// leaves of that object. `held` is each leaf of it by the rest of its path.
fn object_rows(
    name: &str,
    held: &BTreeMap<String, LeafValue>,
    major: u32,
    material_images: &BTreeSet<u32>,
    owner: u32,
) -> Vec<&'static str> {
    let int = |path: &str| match held.get(path) {
        Some(LeafValue::Int(v)) => *v,
        v => panic!("{name}.{path}: {v:?}"),
    };
    let textured = || int("texture?") == 1;
    let from = |first: u32| (first, EVERY.1);
    let mut out: Vec<(&'static str, (u32, u32))> = Vec::new();
    match name {
        "Material17" => {
            out.push(("constant Material17.empty", EVERY));
            if textured() {
                out.push(("constant Texture17.c", EVERY));
                out.push(("constant Texture17.attrs", from(6)));
                out.push(("constant Texture17.b", from(17)));
                if int("texture.embedded?") == 1 {
                    out.push(("constant Dib.subtype", EVERY));
                }
                if int("texture.embedded?") == 1 && int("texture.embedded.subtype") == 1 {
                    out.push(("constant material Dib.quality", from(6)));
                }
            } else {
                out.push(("constant Material17.solid_b", EVERY));
            }
        }
        "Dib" => {
            out.push(("constant Dib.subtype", EVERY));
            let row = if material_images.contains(&owner) {
                "constant material Dib.quality"
            } else {
                "constant Dib.quality"
            };
            if int("subtype") == 1 {
                out.push((row, from(6)));
            }
        }
        "Layer17" => {
            out.push(("constant Layer17.zero", from(4)));
            for row in [
                "constant Layer17.two",
                "constant Layer17.empty",
                "constant Layer17.kind",
                "constant Layer17.colorize",
                "constant Layer17.internal",
            ] {
                out.push((row, EVERY));
            }
        }
        "LineStyle17" => {
            out.push(("constant LineStyle17.zero", (0, 20)));
            out.push(("constant LineStyle17.pid2", (0, 20)));
            out.push(("constant LineStyle17.scales", EVERY));
            out.push(("constant LineStyle17.name", EVERY));
            out.push(("constant LineStyle17.pattern", EVERY));
        }
        "Curve17" => out.push(("constant Curve17.b", EVERY)),
        "ArcCurve17" => {
            out.push(("constant ArcCurve17.head[0]", EVERY));
            out.push(("constant ArcCurve17.head[1..5]", EVERY));
        }
        "Dimension17" => {
            out.push(("constant Anchor17.four", EVERY));
            out.push(("constant Anchor17.four", EVERY));
        }
        "Text17" => {
            for row in [
                "constant Anchor17.four",
                "constant Text17.one",
                "constant Text17.a",
                "constant Text17.b",
                "constant Text17.tail",
                "constant Text17.tail[1]",
            ] {
                out.push((row, EVERY));
            }
        }
        "Ftc17" => out.push(("constant Ftc17.zero", EVERY)),
        "Loop17" => out.push(("constant Loop17.c[0]", EVERY)),
        "Scene17" => {
            out.push(("constant Scene17.one", (0, 6)));
            let flags = int("flags");
            if flags & 4 != 0 {
                out.push(("constant Shadow17.tail[13]", EVERY));
            }
            if flags & 8 != 0 {
                out.push(("constant scene Axes17.shown", EVERY));
            }
            let thumbnail = int("thumb_flags[0]") == 1 && int("thumb_flags[1]") == 1;
            let row = if thumbnail {
                "constant Scene17.thumb_kind"
            } else {
                "constant Scene17.thumb_flags[1]"
            };
            out.push((row, from(8)));
        }
        "Style17" => {
            out.push(("constant Style17.three", EVERY));
            out.push(("constant Style17.empty", EVERY));
        }
        "Watermark17" => {
            out.push(("constant Watermark17.zero", EVERY));
            out.push(("watermark background byte", EVERY));
        }
        "BackgroundImage17" => {
            out.push(("constant BackgroundImage17.zero", from(7)));
            out.push(("constant BackgroundImage17.zero2", from(7)));
            out.push(("constant BackgroundImage17.one", EVERY));
            out.push(("constant BackgroundImage17.tail", from(7)));
        }
        "Camera17" => {
            out.push(("constant Camera17.one", from(4)));
            out.push(("constant Camera17.body[105..129]", EVERY));
        }
        "AttrNamed" => out.push(("constant AttrNamed.four", EVERY)),
        "Def17" => {
            out.push(("constant Space.drawbase", EVERY));
            out.push(("constant Space.groups", from(20)));
            out.push(("constant Space.groups.3[4..6]", from(20)));
        }
        _ => {}
    }
    let drawn = [
        "Edge17",
        "Face17",
        "Instance17",
        "Dimension17",
        "RadialDimension17",
        "Polyline17",
        "Text17",
        "SectionPlane17",
        "GuidePoint17",
        "GuideLine17",
    ];
    if drawn.contains(&name) {
        if name != "Instance17" {
            out.push(("constant Drawbase.locked", from(5)));
        }
        if name != "Edge17" {
            out.push(("constant Drawbase.soft", EVERY));
            out.push(("constant Drawbase.smooth", EVERY));
        }
    }
    out.into_iter()
        .filter(|(_, (first, end))| (*first..*end).contains(&major))
        .map(|(row, _)| row)
        .collect()
}

/// The stream rows of one file.
fn stream_counts(bytes: &[u8], file: &str, out: &mut Counts) {
    let all = leaves(bytes).unwrap_or_else(|e| panic!("{file}: {e}"));
    let mut objects: BTreeMap<u32, (String, BTreeMap<String, LeafValue>)> = BTreeMap::new();
    let mut own: BTreeMap<String, LeafValue> = BTreeMap::new();
    let mut material_images = BTreeSet::new();
    for leaf in all {
        let Some((name, rest)) = leaf.path.split_once('.') else {
            continue;
        };
        if leaf.path == "Material17.texture.image" {
            if let LeafValue::Ids(ids) = &leaf.value {
                material_images.extend(ids.iter().copied().filter(|&id| id != 0));
            }
        }
        match leaf.owner {
            Some(owner) => {
                let held = objects
                    .entry(owner)
                    .or_insert_with(|| (name.to_string(), BTreeMap::new()));
                held.1.insert(rest.to_string(), leaf.value);
            }
            None => {
                own.insert(rest.to_string(), leaf.value);
            }
        }
    }
    let version = match &own["version"] {
        LeafValue::Str(v) => v.clone(),
        v => panic!("{file}: version {v:?}"),
    };
    let major: u32 = (version.trim_start_matches('{').split('.').next())
        .and_then(|m| m.parse().ok())
        .unwrap_or_else(|| panic!("{file}: {version}"));

    for (owner, (name, held)) in &objects {
        for row in object_rows(name, held, major, &material_images, *owner) {
            out.add(row, file);
        }
    }

    // The fields between the objects.
    for (row, first) in [
        ("constant File17.doc_type", 0),
        ("constant File17.b15", 0),
        ("constant File17.options_name", 0),
        ("constant File17.root[0]", 0),
        ("constant File17.root[1]", 0),
        ("constant File17.root[4]", 17),
        ("constant File17.z70", 0),
        ("constant File17.fonts_pre", 4),
        ("constant File17.zero", 6),
        ("constant File17.dimension_defaults", 0),
        ("constant File17.text_defaults", 0),
        ("constant File17.view_photo", 6),
        ("constant File17.tail_count", 18),
        ("constant Axes17.shown", 0),
        ("constant Axes17.drawbase", 0),
        ("constant Space.drawbase", 0),
        ("constant Space.groups", 20),
        ("constant Space.groups.3[4..6]", 20),
    ] {
        if major >= first {
            out.add(row, file);
        }
    }
    // A scene's axes drawbase is one more of the row.
    for (name, held) in objects.values() {
        if name == "Scene17" && matches!(held["flags"], LeafValue::Int(f) if f & 8 != 0) {
            out.add("constant Axes17.drawbase", file);
        }
    }
    if matches!(&own.get("line_styles"), Some(LeafValue::Ids(ids)) if !ids.is_empty()) {
        out.add("constant line style list length", file);
        out.add("constant line style list order", file);
    }
}

/// The records in bytes the record tree keeps whole, by the frames of a
/// record: tag, length, body.
fn framed(mut bytes: &[u8], path: &mut Vec<u16>, f: &mut dyn FnMut(&[u16])) {
    while bytes.len() >= 6 {
        let tag = u16::from_le_bytes([bytes[0], bytes[1]]);
        let len = u32::from_le_bytes(bytes[2..6].try_into().unwrap()) as usize;
        let body = &bytes[6..6 + len];
        path.push(tag);
        f(path);
        if matches!(
            tag,
            0x1964 | 0x4268 | 0x4844 | 0x55F0 | 0x59D8 | 0x5BCC | 0x5DC0
        ) {
            framed(body, path, f);
        }
        path.pop();
        bytes = &bytes[6 + len..];
    }
}

/// The path of every record of `rec` and below.
fn record_paths(rec: &Record, path: &mut Vec<u16>, f: &mut dyn FnMut(&[u16])) {
    path.push(rec.tag);
    f(path);
    match &rec.body {
        Body::Kids(kids) => {
            for k in kids {
                record_paths(k, path, f);
            }
        }
        // Polylines and radial dimensions.
        Body::Leaf(b) if matches!(rec.tag, 0x1395 | 0x139A | 0x4844 | 0x5DC0) => framed(b, path, f),
        _ => {}
    }
    path.pop();
}

/// How the records of a flag-bit or absent-record row end: the entity's
/// drawing base, or the record that is not written.
const RECORD_ROWS: &[(&str, &[u16])] = &[
    ("flag bits on edge", &[0x138A, 0x0BB8, 0x07D0]),
    ("flag bits on instance", &[0x138C, 0x1964, 0x07D0]),
    ("flag bits on instance", &[0x138D, 0x1D4C, 0x1964, 0x07D0]),
    ("flag bits on image", &[0x1390, 0x1F40, 0x1964, 0x07D0]),
    ("flag bits on guide", &[0x1391, 0x4269, 0x4268, 0x07D0]),
    (
        "flag bits on guide point",
        &[0x1392, 0x426C, 0x4268, 0x07D0],
    ),
    ("flag bits on polyline", &[0x1395, 0x4844, 0x07D0]),
    ("flag bits on section plane", &[0x1393, 0x445C, 0x07D0]),
    ("flag bits on text", &[0x1398, 0x55F0, 0x07D0]),
    ("flag bits on dimension", &[0x1399, 0x5BCC, 0x59D8, 0x07D0]),
    (
        "flag bits on radial dimension",
        &[0x139A, 0x5DC0, 0x59D8, 0x07D0],
    ),
    (
        "constant 0x3c8f/0x32c8/0x05dc/0x05dd",
        &[0x3C8F, 0x32C8, 0x05DC, 0x05DD],
    ),
    ("constant 0x3c8f/0x32c8/0x32cd", &[0x3C8F, 0x32C8, 0x32CD]),
    ("constant 0x3c8f/0x32c8/0x32cf", &[0x3C8F, 0x32C8, 0x32CF]),
];

/// The start tags of `xml`: the element's local name, the tag, and the
/// names of the elements it lies in.
fn start_tags(xml: &str) -> Vec<(&str, &str, Vec<&str>)> {
    let mut out = Vec::new();
    let mut open: Vec<&str> = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        let mut quoted = false;
        let end = rest
            .char_indices()
            .find(|&(_, c)| {
                quoted ^= c == '"';
                c == '>' && !quoted
            })
            .map_or(rest.len() - 1, |(i, _)| i);
        let tag = &rest[..=end];
        rest = &rest[end + 1..];
        if tag.starts_with("<?") || tag.starts_with("<!") {
            continue;
        }
        if tag.starts_with("</") {
            open.pop();
            continue;
        }
        let full = tag[1..]
            .split(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .next()
            .unwrap_or_default();
        let name = full.rsplit(':').next().unwrap_or(full);
        out.push((name, tag, open.clone()));
        if !tag.ends_with("/>") {
            open.push(name);
        }
    }
    out
}

/// The XML rows of one archive file, whose current-settings style is in the
/// folder `current` and whose material list (`0x01f7`) names the folders
/// `materials`: a `material.xml` in another folder is a layer color's.
fn xml_counts(
    document: &ArchiveDocument,
    current: &str,
    materials: &BTreeSet<String>,
    file: &str,
    out: &mut Counts,
) {
    let names: Vec<String> = document
        .entry_names()
        .into_iter()
        .map(String::from)
        .collect();
    for entry in names {
        let style = (entry.strip_prefix("styles/")).and_then(|n| n.strip_suffix("/style.xml"));
        let material =
            (entry.strip_prefix("materials/")).and_then(|n| n.strip_suffix("/material.xml"));
        if style.is_none() && material.is_none() {
            continue;
        }
        let xml = std::str::from_utf8(document.entry(&entry).unwrap()).expect("UTF-8");
        let tags = start_tags(xml);
        let has = |tag: &str, attribute: &str| tag.contains(&format!(" {attribute}=\""));
        let textured = tags.iter().any(|(n, ..)| *n == "texture");
        for (name, tag, within) in &tags {
            let mut rows: Vec<&str> = Vec::new();
            if let Some(folder) = style {
                match *name {
                    "screenimage" if has(tag, "info_found") => {
                        rows.push("constant screenimage@info_found")
                    }
                    "hatch_pattern_settings" if folder == current && has(tag, "hasTexture") => {
                        rows.push("constant hatch_pattern_settings@hasTexture")
                    }
                    "item" if folder != current && tag.contains(" id=\"7019\"") => {
                        rows.push("constant style item 7019")
                    }
                    "image" if within.contains(&"nprEdge") && has(tag, "id") => {
                        rows.push("constant nprEdge image@id")
                    }
                    _ => {}
                }
            } else if material.is_some_and(|f| !materials.contains(f)) {
                match *name {
                    "material" => {
                        for (attribute, row) in [
                            ("type", "constant layer material@type"),
                            ("hasTexture", "constant layer material@hasTexture"),
                            ("colorizeType", "constant layer material@colorizeType"),
                            ("workflow", "constant layer material@workflow"),
                        ] {
                            if has(tag, attribute) {
                                rows.push(row);
                            }
                        }
                    }
                    "pbrMR" => rows.push("constant layer material pbrMR"),
                    "AttributeDictionaries" => rows.push("layer material dictionaries"),
                    _ => {}
                }
            } else {
                match *name {
                    "material" if !textured && has(tag, "type") => {
                        rows.push("constant material@type")
                    }
                    "image" if within.contains(&"texture") && has(tag, "id") => {
                        rows.push("constant image@id")
                    }
                    _ => {}
                }
            }
            for row in rows {
                out.add(row, file);
            }
        }
    }
}

/// Every XML, stream-field, flag-bit and absent-record row over the corpus.
fn counted() -> Counts {
    let mut out = Counts::default();
    let root = corpus_root();
    for path in skp_files(&root) {
        let file = path.strip_prefix(&root).unwrap().display().to_string();
        let bytes = std::fs::read(&path).expect("read a corpus file");
        if skpwright::detect_container(&bytes) == Container::Stream {
            stream_counts(&bytes, &file, &mut out);
            continue;
        }
        let mut d = doc(&bytes);
        let tree = d.tree().unwrap_or_else(|e| panic!("{file}: {e}"));
        record_paths(&tree, &mut Vec::new(), &mut |at| {
            for (row, end) in RECORD_ROWS {
                if at.ends_with(end) {
                    out.add(row, &file);
                }
            }
        });
        if tree
            .path(&[0x0208, 0x4074, 0x4075])
            .is_some_and(|l| !kids(l).is_empty())
        {
            out.add("constant line style list length", &file);
            out.add("constant line style list order", &file);
        }
        let current = tree
            .path(&[0x0206, 0x6978, 0x697B, 0x6B6C, 0x6B6F])
            .map(Record::text)
            .unwrap_or_default();
        let mut materials = BTreeSet::new();
        if let Some(list) = tree.path(&[0x01F7]) {
            let mut records = Vec::new();
            walk(list, &mut records);
            materials.extend((records.iter().filter(|r| r.tag == 0x32CC)).map(|r| Record::text(r)));
        }
        xml_counts(&d, &current, &materials, &file, &mut out);
    }
    out
}

/// The files, occurrences and examples of the rows whose sites are not a
/// record the writer writes, against a walk of the census leaves, the record
/// tree and the XML documents. The distinct values of these rows are not
/// checked.
#[test]
fn the_other_constant_rows_are_counted_over_the_corpus() {
    let counts = counted();
    let names: BTreeSet<&str> = (REPORTED_CONSTANTS.iter())
        .chain(CARRIED_CONSTANTS)
        .map(|(name, _)| *name)
        // Among the constant records, counted there.
        .filter(|n| !CONSTANTS.iter().any(|(p, _)| constant_row(p) == *n))
        .collect();
    let unknown: Vec<&String> = (counts.0.keys())
        .filter(|k| !names.contains(k.as_str()))
        .collect();
    assert!(unknown.is_empty(), "rows not listed: {unknown:?}");
    let listed = rows(generated());
    let mut wrong = Vec::new();
    let none = Expected::default();
    for name in names {
        let e = counts.0.get(name).unwrap_or(&none);
        let got = &listed[name];
        let examples = match &e.files[..e.files.len().min(2)] {
            [] => "-".to_string(),
            first => first.join(", "),
        };
        let want = (
            e.files.len().to_string(),
            e.occurrences.to_string(),
            examples,
        );
        let found = (&got.files, &got.occurrences, &got.examples);
        if found != (&want.0, &want.1, &want.2) {
            wrong.push(format!("{name}: ledger {found:?}, here {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
