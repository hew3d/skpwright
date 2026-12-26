//! `skpwright verify --undecoded <file>` (WP16): the rows of the undecoded
//! ledger for one file.
//!
//! Standard output holds the header and separator of the table of
//! `docs/UNDECODED.md` and then one row for each value the file holds, and
//! no row for a value it does not hold (the standing row `fixed-length
//! record lengths` has no number and is left out):
//!
//! ```text
//! | Row | Files | Occurrences | Distinct values | Examples | Remark |
//! |---|---|---|---|---|---|
//! | field Definition::flag | 1 | 2 | 1 | ... | ... |
//! ```
//!
//! `Files` is 1. The examples and remark cells are not asserted, except the
//! remark of `opaque DefinitionLayer`. The command exits 0 for a file that
//! verifies. Row names are those of
//! `crates/skpwright/tests/undecoded_ledger.rs`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, Record};
use skpwright::Diagnostic;

const HEADER: &str = "| Row | Files | Occurrences | Distinct values | Examples | Remark |";

fn corpus(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

/// `bytes` in a file of this test's own, for as long as the result lives.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str, bytes: &[u8]) -> Scratch {
        let path = std::env::temp_dir().join(format!(
            "skpwright-undecoded-{}-{name}.skp",
            std::process::id()
        ));
        std::fs::write(&path, bytes).expect("write a probe");
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The rows printed for `file`: occurrences, distinct values and remark, by
/// name.
fn undecoded(file: &Path) -> BTreeMap<String, (String, String, String)> {
    let done = Command::new(env!("CARGO_BIN_EXE_skpwright"))
        .args(["verify", "--undecoded"])
        .arg(file)
        .output()
        .expect("run skpwright");
    let out = String::from_utf8(done.stdout).expect("UTF-8");
    assert!(
        done.status.success(),
        "{}: {}",
        file.display(),
        String::from_utf8_lossy(&done.stderr)
    );
    let mut lines = out.lines();
    assert_eq!(lines.next(), Some(HEADER), "{out}");
    assert_eq!(lines.next(), Some("|---|---|---|---|---|---|"), "{out}");
    lines
        .map(|line| {
            let cells: Vec<&str> = line
                .trim_start_matches('|')
                .trim_end_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            assert_eq!(cells.len(), 6, "{line}");
            assert_eq!(cells[1], "1", "one file: {line}");
            let cell = |i: usize| cells[i].to_string();
            (cell(0), (cell(2), cell(3), cell(5)))
        })
        .collect()
}

fn counts(rows: &BTreeMap<String, (String, String, String)>, name: &str) -> (String, String) {
    let (occurrences, distinct, _) = rows
        .get(name)
        .unwrap_or_else(|| panic!("no row `{name}`: {:?}", rows.keys()));
    (occurrences.clone(), distinct.clone())
}

fn pair(occurrences: usize, distinct: usize) -> (String, String) {
    (occurrences.to_string(), distinct.to_string())
}

#[test]
fn a_file_with_nothing_undecoded_prints_no_row() {
    // Release 3 stores no dictionary at all; the release 6 box holds some,
    // none with its flag set, as most later ones have.
    for file in ["3/box.skp", "6/box.skp"] {
        let mut rows = undecoded(&corpus(file));
        rows.retain(|name, _| !name.starts_with("constant "));
        assert_eq!(rows, BTreeMap::new(), "{file}");
    }
    // Of a file of the 2021+ container the rows of the constant tables are
    // always listed: the records and XML values the writer writes as
    // constants, and the flag bits it writes clear. There is no other row.
    let mut rows = undecoded(&corpus("2023/openskptestcube_1_2023.skp"));
    rows.retain(|name, _| !name.starts_with("constant ") && !name.starts_with("flag bits on "));
    assert_eq!(rows, BTreeMap::new());
}

#[test]
fn a_stream_file_lists_its_definitions_layer_record_as_unused() {
    let rows = undecoded(&corpus("2017/box-component.skp"));
    assert_eq!(counts(&rows, "opaque DefinitionLayer").0, "1");
    assert!(rows["opaque DefinitionLayer"]
        .2
        .contains("known content, unused by SketchUp, dropped by its own conversion"));
    assert!(!rows.contains_key("opaque LoopConvex"), "{:?}", rows.keys());
}

#[test]
fn an_archive_file_lists_its_camera_bytes() {
    // 31 cameras hold `0x34ce` = 1 (spec §16.9).
    let rows = undecoded(&corpus("third-party/theater-2026.skp"));
    assert_eq!(counts(&rows, "carried CameraByte"), pair(31, 1));
}

/// The file of the probes of D8, `corpus/2027`'s smallest, with an entry no
/// pattern names, a record no table holds under the top record, and one
/// inside the first face.
fn probe() -> Vec<u8> {
    let source = std::fs::read(corpus("2027/n-style-edge-colour-restored.skp")).unwrap();
    let mut doc = ArchiveDocument::open(&source).expect("an archive file");
    doc.set_entry("extra/unknown.bin", (0u8..16).collect());
    let mut top = doc.tree().expect("the record tree");
    let face = top
        .path_mut(&[0x01f6, 0x1388, 0x138b, 0x0dac])
        .expect("a face of the root");
    face.children_mut()
        .expect("a container")
        .push(Record::leaf(0x7ffe, vec![5, 6]));
    top.children_mut()
        .expect("a container")
        .push(Record::leaf(0x7fff, vec![1, 2, 3, 4]));
    doc.set_tree(&top);
    doc.write().expect("written")
}

#[test]
fn unrecognized_content_is_listed_as_carried_or_skipped() {
    let bytes = probe();
    let model = RawModel::parse(&bytes).expect("the probe reads");
    let skipped: Vec<&String> = model
        .diagnostics
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Skipped { class, .. } => Some(class),
            _ => None,
        })
        .collect();
    let [class] = skipped[..] else {
        panic!("the premise: one skipped record, {skipped:?}");
    };
    let file = Scratch::new("unrecognized", &bytes);
    assert!(
        Command::new(env!("CARGO_BIN_EXE_skpwright"))
            .arg("verify")
            .arg(&file.0)
            .status()
            .expect("run skpwright")
            .success(),
        "the premise: the probe verifies"
    );
    let rows = undecoded(&file.0);
    assert_eq!(counts(&rows, "carried FileLevelRecord"), pair(1, 1));
    assert_eq!(counts(&rows, "carried ArchiveEntry"), pair(1, 1));
    assert_eq!(counts(&rows, &format!("skipped {class}")), pair(1, 1));
}
