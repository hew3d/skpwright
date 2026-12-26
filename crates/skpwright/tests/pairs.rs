//! The one-change pairs the specification cites (`corpus/pairs/README.md`):
//! every file reads whole, and every SketchUp Make 2017 pair reads
//! equivalent to its web-app conversion.

mod common;

use skpwright::Diagnostic;

fn files(dir: &str) -> Vec<String> {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/pairs");
    let mut out: Vec<String> = std::fs::read_dir(root.join(dir))
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".skp"))
        .map(|n| format!("pairs/{dir}/{n}"))
        .collect();
    out.sort();
    out
}

#[test]
fn every_pair_file_reads_whole() {
    let mut n = 0;
    for dir in [
        "make2017",
        "make2017-web",
        "webapp",
        "probe",
        "anchors",
        "save2020",
    ] {
        for f in files(dir) {
            let m = common::model(&f);
            assert!(
                !m.diagnostics
                    .iter()
                    .any(|d| d.is_desync() || matches!(d, Diagnostic::Skipped { .. })),
                "{f}: {:?}",
                m.diagnostics
            );
            if m.version.starts_with("{17.") {
                assert!(
                    m.diagnostics.contains(&Diagnostic::WholeFile),
                    "{f}: not read by the grammar"
                );
            }
            n += 1;
        }
    }
    assert!(n > 290, "{n} files");
}

/// The Make 2017 pairs without a web-app conversion (README).
const UNCONVERTED: [&str; 16] = [
    "cam-parallel",
    "cam-twopoint",
    "chris-facecam-off",
    "chris-glue-any-cut",
    "chris-glue-horiz",
    "chris-shadowsun",
    "fog-on",
    "fog-on-end",
    "fog-on-start",
    "fog-on-usebg-off",
    "fog-on-usebg-off-color",
    "hide-rest",
    "hide-similar",
    "new-style",
    "text-endpoint-closed",
    "update-style",
];

/// `make2017/style-X.skp` and its conversion `make2017-web/d17-X.skp`.
#[test]
fn every_make_2017_pair_reads_equivalent_to_its_conversion() {
    common::CONVERTED_BY_SKETCHUP.store(true, std::sync::atomic::Ordering::Relaxed);
    let web = files("make2017-web");
    let mut n = 0;
    for old in files("make2017") {
        let stem = old
            .trim_start_matches("pairs/make2017/style-")
            .trim_end_matches(".skp");
        let new = format!("pairs/make2017-web/d17-{stem}.skp");
        if UNCONVERTED.contains(&stem) {
            assert!(
                !web.contains(&new),
                "{new} exists: drop {stem} from UNCONVERTED"
            );
            continue;
        }
        let (a, b) = (common::model(&old), common::model(&new));
        common::assert_equivalent_geometry(&a, &b, &new, true);
        common::assert_equivalent_settings(&a, &b, &new, true);
        n += 1;
    }
    assert_eq!(n, web.len(), "a conversion without its Make 2017 pair");
}
