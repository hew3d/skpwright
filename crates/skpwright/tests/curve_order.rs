//! `CurveRef::edges` reads one model one way: a 2017 file and its 2026
//! twin give each curve's members in the same order, and a write of
//! either keeps it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use skpwright::{Entities, Model, Release, WriteOptions};

type Point = [i64; 3];
type Edge = [Point; 2];
/// The orders of the curves that hold one set of member edges.
type Orders = BTreeMap<Vec<Edge>, Vec<Vec<Edge>>>;

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// The files of a corpus directory.
fn skps(dir: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(corpus().join(dir))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .collect();
    out.sort();
    out
}

/// Each 2017 file that has a 2026 twin, with the twin.
fn twins() -> Vec<(PathBuf, PathBuf)> {
    let mut pairs: Vec<_> = skps("2026")
        .into_iter()
        .map(|twin| {
            (
                corpus().join("2017").join(twin.file_name().unwrap()),
                twin.clone(),
            )
        })
        .filter(|(original, _)| original.exists())
        .collect();
    // The web app's conversion kept beside the 2027 files.
    pairs.push((
        corpus().join("2017/attr-nested.skp"),
        corpus().join("2027/attr-nested.skp"),
    ));
    pairs.push((
        corpus().join("third-party/theater-2017.skp"),
        corpus().join("third-party/theater-2026.skp"),
    ));
    pairs
}

/// Every curve's members as `edges()` lists them, each edge by where its
/// ends are, to a millionth of an inch.
fn orders(model: &Model) -> Orders {
    let containers = std::iter::once(Entities::Root).chain(
        model
            .definitions()
            .map(|d| model.definition(d).unwrap().entities()),
    );
    let mut out = Orders::new();
    for within in containers {
        for curve in model.curves(within) {
            let sequence: Vec<Edge> = (model.curve(curve).unwrap().edges())
                .into_iter()
                .map(|e| {
                    let mut ends = model
                        .edge(e)
                        .unwrap()
                        .ends()
                        .map(|v| model.point(v).unwrap().map(|x| (x * 1e6).round() as i64));
                    ends.sort_unstable();
                    ends
                })
                .collect();
            let mut members = sequence.clone();
            members.sort_unstable();
            out.entry(members).or_default().push(sequence);
        }
    }
    out.values_mut().for_each(|v| v.sort_unstable());
    out
}

fn written(model: &Model, release: Release) -> Model {
    let bytes = model
        .to_bytes(&WriteOptions::new().release(release))
        .unwrap()
        .bytes;
    Model::parse(&bytes).unwrap()
}

/// The curves of `want` whose order `got` does not give, as the number
/// of members of each, and the number of curves compared.
fn differences(want: &Orders, got: &Orders) -> (Vec<usize>, usize) {
    let mut wrong = Vec::new();
    let mut compared = 0;
    for (members, sequences) in want {
        compared += sequences.len();
        if got.get(members) != Some(sequences) {
            wrong.extend(sequences.iter().map(|s| s.len()));
        }
    }
    (wrong, compared)
}

/// Compare each file of `pairs`, and fail with the counts per file.
fn assert_same_order(pairs: impl IntoIterator<Item = (String, Orders, Orders)>) {
    let (mut curves, mut total, mut report) = (0, 0, Vec::new());
    for (what, want, got) in pairs {
        let (wrong, compared) = differences(&want, &got);
        curves += compared;
        total += wrong.len();
        assert_eq!(got.len(), want.len(), "{what}");
        if !wrong.is_empty() {
            report.push(format!("{what}: members of each {wrong:?}"));
        }
    }
    assert!(curves > 0);
    assert!(
        report.is_empty(),
        "{total} of {curves} curves differ\n{}",
        report.join("\n")
    );
}

#[test]
fn a_2017_file_and_its_2026_twin_list_a_curve_in_one_order() {
    assert_same_order(twins().into_iter().map(|(original, twin)| {
        let read = |p: &Path| orders(&Model::read(p).unwrap());
        (twin.display().to_string(), read(&twin), read(&original))
    }));
}

#[test]
fn a_write_as_the_latest_release_keeps_the_order() {
    let mut files: Vec<PathBuf> = [
        "3", "4", "5", "6", "7", "8", "2013", "2014", "2015", "2016", "2017", "2018", "2019",
        "2020",
    ]
    .into_iter()
    .flat_map(skps)
    .collect();
    files.push(corpus().join("third-party/theater-2017.skp"));
    assert_same_order(files.into_iter().map(|p| {
        let model = Model::read(&p).unwrap();
        let back = written(&model, Release::LATEST);
        (p.display().to_string(), orders(&model), orders(&back))
    }));
}

#[test]
fn a_twin_written_as_a_stream_release_keeps_the_order() {
    let mut files: Vec<PathBuf> = skps("2026");
    files.push(corpus().join("third-party/theater-2026.skp"));
    assert_same_order(files.into_iter().flat_map(|p| {
        let model = Model::read(&p).unwrap();
        [Release::R2017, Release::R3].map(|release| {
            let back = written(&model, release);
            (
                format!("{} as {release}", p.display()),
                orders(&model),
                orders(&back),
            )
        })
    }));
}
