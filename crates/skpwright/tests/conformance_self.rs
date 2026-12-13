//! The conformance check (`common/conformance.rs`) against the committed
//! saves of 2021 to 2025: each passes at its own row, and flipping a rule
//! of that row makes some save fail, so the check is not vacuous.

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;

use conformance::{row, row_of, violations, Mode, Row, Rules, ROWS};

fn saves() -> Vec<String> {
    let mut out = Vec::new();
    for year in 2021..=2025 {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../corpus/{year}"));
        for e in std::fs::read_dir(&dir).unwrap() {
            let name = e.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".skp") {
                out.push(format!("{year}/{name}"));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn every_committed_save_conforms_to_its_own_row() {
    let files = saves();
    assert!(files.len() >= 22, "{files:?}");
    let mut bad = Vec::new();
    for f in files {
        let m = common::model(&f);
        let row = row_of(&m).unwrap_or_else(|| panic!("{f}: no row"));
        for v in violations(&common::corpus_bytes(&f), row, Mode::Original) {
            bad.push(format!("{f}: {v}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn every_flipped_rule_fails_some_committed_save() {
    type Flip = fn(&mut Rules);
    let flips: &[(&str, Flip)] = &[
        ("meta-79", |r| r.meta_79 = !r.meta_79),
        ("is-live", |r| r.is_live = !r.is_live),
        ("paint-flag", |r| r.paint_flag = !r.paint_flag),
        ("child-marker", |r| r.child_marker = !r.child_marker),
        ("zero-63", |r| r.zero_63 = !r.zero_63),
        ("box-flag", |r| r.box_flag = !r.box_flag),
        ("ambient-occlusion", |r| {
            r.ambient_occlusion = !r.ambient_occlusion
        }),
        ("container-flag", |r| r.container_flag = !r.container_flag),
        ("section-210", |r| r.section_210 = !r.section_210),
        ("history-build", |r| r.history_build = !r.history_build),
        ("section-213-0214", |r| {
            r.section_213_0214 = !r.section_213_0214
        }),
        ("section-213-0213", |r| {
            r.section_213_0213 = !r.section_213_0213
        }),
        ("page-715b", |r| r.page_715b = !r.page_715b),
        ("page-715c", |r| r.page_715c = !r.page_715c),
    ];
    let files = saves();
    for (name, flip) in flips {
        let caught = files.iter().any(|f| {
            let r = row_of(&common::model(f)).unwrap();
            let mut rules = r.rules;
            flip(&mut rules);
            let mutant = Row { rules, ..*r };
            !violations(&common::corpus_bytes(f), &mutant, Mode::Original).is_empty()
        });
        assert!(caught, "{name}: no committed save notices");
    }
}

/// Decision 21 covers the `{25.0.634}` row through the 2025 fixtures of the
/// other builds.
#[test]
fn a_committed_build_stands_for_25_0_634() {
    let r634 = row("25.0.634", 17, false).unwrap();
    assert!(saves()
        .iter()
        .filter_map(|f| row_of(&common::model(f)))
        .any(|r| conformance::identical(r, r634)));
    assert!(ROWS
        .iter()
        .all(|r| row(r.label, r.revision, r.web).is_some()));
}
