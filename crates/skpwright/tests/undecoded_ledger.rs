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
//! That is one heading line and one table: a blank line between them, a
//! newline at the end, nothing else. Numbers are plain digits. A row whose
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
//! | `opaque <OpaqueField>` | each variant: `DefinitionLayer`, `DefinitionMiddle`, `GuideTail`, `LoopConvex`, `StyleItems`; a value the stream reader carries |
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
//! | `scene thumbnail flag` | scenes without a thumbnail whose thumbnail flag (`0x7157`; the first thumbnail byte of a stream scene) is not 1 |
//! | `unread value` | each `Diagnostic::UnreadValue`: an attribute value dropped unread |
//! | `field Camera::undecoded` | cameras whose two f64 are not 1 and 1000; a definition thumbnail camera's may be 0 and 0 too |
//! | `field Behavior::extra` | definitions whose word is not 0 |
//! | `field Definition::point_m` | definitions whose point is not zero |
//! | `field Dictionary::flag` | dictionaries, at any level, whose flag is not 0 |
//! | `fixed-length record lengths` | the standing item that records of fixed length are read with no check of their length (the catalogue holds pairs, not lengths); its number cells are free, and may be `-` |
//!
//! | `constant <parent>/<tag>` | each record the archive writer writes as a constant (`CONSTANTS`): files and occurrences of the record, different values among them |
//! | `constant 0x733c rendering record` | the rendering records that hold any of `0x7364`, `0x7379`, `0x737a`, `0x737b`; a value is those four together |
//!
//! | `constant stream rendering +<offset>` | the bytes at `<offset>` of the 2017 rendering block (§10.7; `+206` is the tail after the view's block) that no setting replaces, in the stream files whose release holds them: occurrences are blocks (the view's and each scene's; one tail a file), a value is the bytes of the field |
//!
//! The writer takes the four constants of the rendering record from one field
//! list, and a reader compares them with it; the other constants are literals
//! where each record is built, and a file holding another value there loses it
//! with no note (rulings R22.3, a known limit).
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
    Container, Diagnostic, Dictionary, Model, NoteKind, Release, WriteEnv, WriteOptions,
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
            let tree = ArchiveDocument::open(&bytes)
                .and_then(|mut d| d.tree())
                .unwrap_or_else(|e| panic!("{file}: {e}"));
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
                    // A scene that names no thumbnail entry.
                    0x7148 => {
                        let image = r.path(&[0x7158, 0x2134]);
                        let none = !matches!(image, Some(Record { body: Body::Leaf(p), .. }) if !p.is_empty());
                        if let Some(flag) = leaf_u64(r, &[0x7157]).filter(|&f| none && f != 1) {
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
fn the_document_is_one_heading_and_one_table() {
    let document = generated();
    assert!(document.ends_with('\n') && !document.ends_with("\n\n"));
    let lines: Vec<&str> = document.lines().collect();
    assert_eq!(lines[..3], [HEADING, "", HEADER]);
    assert_eq!(lines[3], "|---|---|---|---|---|---|");
    assert!(lines[4..].iter().all(|l| l.starts_with("| ")));
    assert_eq!(rows(document).len(), lines.len() - 4);
}

#[test]
fn every_row_of_the_ledger_is_listed() {
    let rows = rows(generated());
    for name in [
        "opaque DefinitionLayer",
        "opaque DefinitionMiddle",
        "opaque GuideTail",
        "opaque LoopConvex",
        "opaque StyleItems",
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
        "field Camera::undecoded",
        "field Behavior::extra",
        "field Definition::point_m",
        "field Dictionary::flag",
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
        (
            "opaque DefinitionMiddle",
            3,
            3,
            "2017/house-plus.skp, 2017/house.skp",
        ),
        ("opaque GuideTail", 1, 1, "2018/annotation-order.skp"),
        (
            "opaque LoopConvex",
            17,
            406,
            "2013/annotation-order.skp, 2014/annotation-order.skp",
        ),
        (
            "opaque StyleItems",
            2,
            2,
            "2017/style-sketchy.skp, pairs/probe/style-f32-8.skp",
        ),
    ] {
        let got = row(name);
        assert_eq!(
            (got.files, got.occurrences, got.examples.as_str()),
            (files.to_string(), occurrences.to_string(), examples),
            "{name}"
        );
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
/// and the bytes written. No reader takes any of them.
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
    // `meta/meta.dat`.
    (&[0x0064, 0x0069], &[1]),
    (&[0x0064, 0x0071], &[0]),
    (&[0x0064, 0x0072], &[0]),
    (&[0x0064, 0x0073], &[1, 0]),
    (&[0x0064, 0x0079], &[0]),
    (&[0x0067, 0x2328, 0x232C], &[90, 0, 0, 0]),
    (&[0x0068, 0x2328, 0x232C], &[90, 0, 0, 0]),
];

/// The rendering-record (`0x733c`) entries of the writer's field list that
/// no setting and no carried value replaces: one grouped row.
const RENDERING_CONSTANTS: &[(u16, &[u8])] = &[
    (0x7364, &[1, 0, 0, 0]),
    (0x7379, &[1]),
    // 20 degrees as SketchUp stores it.
    (0x737A, &0x3FD6_5718_4AE7_4488u64.to_le_bytes()),
    (0x737B, &[1]),
];

const RENDERING_ROW: &str = "constant 0x733c rendering record";

/// `constant`, the parent's tag and the record's.
fn constant_row(path: &[u16]) -> String {
    format!(
        "constant {:#06x}/{:#06x}",
        path[path.len() - 2],
        path[path.len() - 1]
    )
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

/// The records of `meta/meta.dat` the constants lie in, as `(path, bytes)`.
/// The file's records carry no mark of which hold others, so the four that
/// lead to a constant are named.
fn meta_leaves(bytes: &[u8], path: &mut Vec<u16>, out: &mut Vec<(Vec<u16>, Vec<u8>)>) {
    let mut at = 0;
    while at + 6 <= bytes.len() {
        let tag = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let len = u32::from_le_bytes(bytes[at + 2..at + 6].try_into().unwrap()) as usize;
        let body = &bytes[at + 6..at + 6 + len];
        path.push(tag);
        if matches!(tag, 0x0064 | 0x0067 | 0x0068 | 0x2328) {
            meta_leaves(body, path, out);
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
    for (path, _) in CONSTANTS {
        out.entry(constant_row(path)).or_default();
    }
    out.entry(RENDERING_ROW.into()).or_default();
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
        meta_leaves(d.entry("meta/meta.dat").unwrap(), &mut Vec::new(), &mut met);
        walk_paths(&tree, &mut Vec::new(), &mut |at, rec| {
            if let Body::Leaf(b) = &rec.body {
                met.push((at.to_vec(), b.clone()));
            }
            if rec.tag == 0x733C {
                let value: Vec<String> = RENDERING_CONSTANTS
                    .iter()
                    .filter_map(|(t, _)| match rec.path(&[*t]).map(|r| &r.body) {
                        Some(Body::Leaf(b)) => Some(format!("{t:#06x} {}", hex(b))),
                        _ => None,
                    })
                    .collect();
                if !value.is_empty() {
                    out.get_mut(RENDERING_ROW)
                        .unwrap()
                        .add(&file, value.join(" "));
                }
            }
        });
        for (at, b) in &met {
            for (suffix, _) in CONSTANTS {
                if at.ends_with(suffix) {
                    out.get_mut(&constant_row(suffix))
                        .unwrap()
                        .add(&file, hex(b));
                }
            }
        }
    }
    out
}

/// A record written as a constant is an undecoded value that is the same in
/// every file seen: one row for each, named `constant <parent>/<tag>`, its
/// files those that hold the record, and its remark opening with the bytes
/// written, in hex between backticks (`empty` for a record of no bytes).
/// The four of the rendering record share a row, whose remark names each.
#[test]
fn the_constant_records_have_rows() {
    let held = constants_held();
    for (path, written) in CONSTANTS {
        let name = constant_row(path);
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
    }
    held[RENDERING_ROW].check(RENDERING_ROW);
    let remark = row(RENDERING_ROW).remark;
    for (tag, written) in RENDERING_CONSTANTS {
        let part = format!("{tag:#06x} `{}`", hex(written));
        assert!(remark.contains(&part), "no {part}: {remark}");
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

/// The writer takes these constants from its field list, so the reader
/// compares against it: a record holding another value is one `Skipped`, the
/// model is read in part and a write counts it in `UnreadRecords`.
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
        assert_eq!(
            skipped(&m),
            [format!("constant record {tag:#06x} holds another value")],
            "{what}"
        );
        assert!(m.read_in_part(), "{what}");
        for release in [Release::R2027, Release::R2017] {
            let options = WriteOptions::new()
                .release(release)
                .env(WriteEnv::new(1_700_000_000, 7))
                .unchecked();
            let notes = m.to_bytes(&options).expect("written").notes;
            let of = |kind| {
                notes
                    .iter()
                    .filter(|n| n.kind() == kind)
                    .collect::<Vec<_>>()
            };
            let unread = of(NoteKind::UnreadRecords);
            assert_eq!(unread.len(), 1, "{what} at {release:?}: {notes:?}");
            assert_eq!(unread[0].count(), Some(1), "{what} at {release:?}");
            assert_eq!(of(NoteKind::ReadInPart).len(), 1, "{what} at {release:?}");
        }
    }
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
