//! `skpwright validate` and `convert --unchecked` (design D7).

use std::path::{Path, PathBuf};

use skpwright::{
    DefinitionKind, Entities, FindingKind, GuideData, Model, Release, Transform, WriteEnv,
    WriteOptions,
};
use skpwright_cli::{run, FAILED, OK, USAGE};

/// The status of `validate` when SketchUp refuses or changes something.
const FOUND: i32 = 3;
const REFUSED: &str = "SketchUp does not open a file with this";

struct Ran {
    code: i32,
    out: String,
    err: String,
}

fn skpwright(args: &[&str]) -> Ran {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &mut out, &mut err);
    Ran {
        code,
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
    }
}

/// A directory of this test's own, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn join(&self, name: impl AsRef<Path>) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!(
        "skpwright-cli-validate-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn path(p: impl AsRef<Path>) -> String {
    p.as_ref().to_string_lossy().into_owned()
}

fn square() -> [[f64; 3]; 4] {
    let l = 39.37;
    [[0.0, 0.0, 0.0], [l, 0.0, 0.0], [l, l, 0.0], [0.0, l, 0.0]]
}

fn save(m: &Model, to: &Path) {
    let options = WriteOptions::new()
        .release(Release::LATEST)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    m.write(to, &options).unwrap();
}

fn plain() -> Model {
    let mut m = Model::new();
    m.add_face(Entities::Root, &square(), &[]).unwrap();
    m
}

/// Kept in both containers.
fn singular() -> Model {
    let mut m = Model::new();
    let d = m
        .add_definition("Probe", DefinitionKind::Component)
        .unwrap();
    m.add_face(Entities::Definition(d), &square(), &[]).unwrap();
    let mut t = Transform::translation([80.0, 0.0, 0.0]);
    t.0[8] = 0.0;
    m.add_instance(Entities::Root, d, t).unwrap();
    m
}

/// Altered in both containers.
fn nan_guide() -> Model {
    let mut m = plain();
    m.add_guide(
        Entities::Root,
        [f64::NAN, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        GuideData::default(),
    )
    .unwrap();
    m
}

/// Refused in both containers.
fn self_placement() -> Model {
    let mut m = Model::new();
    let d = m
        .add_definition("Probe", DefinitionKind::Component)
        .unwrap();
    m.add_face(Entities::Definition(d), &square(), &[]).unwrap();
    m.add_instance(Entities::Root, d, Transform::IDENTITY)
        .unwrap();
    m.add_instance(
        Entities::Definition(d),
        d,
        Transform::translation([80.0, 0.0, 0.0]),
    )
    .unwrap();
    m
}

/// The lines `validate` prints for the file at `file`.
fn lines(file: &Path) -> Vec<String> {
    let findings = Model::read(file).unwrap().validate();
    let mut lines: Vec<String> = findings
        .iter()
        .map(|f| {
            format!(
                "{:?}\t{:?}\tstream={:?}\tarchive={:?}\t{}",
                f.kind, f.subject, f.in_stream, f.in_archive, f.message
            )
        })
        .collect();
    lines.push(format!("{} findings", findings.len()));
    lines
}

#[test]
fn validate_of_a_file_with_nothing_to_report_exits_0() {
    let dir = scratch("none");
    let file = dir.join("plain.skp");
    save(&plain(), &file);
    let r = skpwright(&["validate", &path(&file)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert_eq!(r.out, "0 findings\n");
}

#[test]
fn validate_prints_one_line_per_finding_and_their_count() {
    for (name, model, kind, code) in [
        ("kept", singular(), FindingKind::SingularTransform, OK),
        ("altered", nan_guide(), FindingKind::NonFiniteValue, FOUND),
        (
            "refused",
            self_placement(),
            FindingKind::SelfPlacement,
            FOUND,
        ),
    ] {
        let dir = scratch(name);
        let file = dir.join("probe.skp");
        save(&model, &file);
        let r = skpwright(&["validate", &path(&file)]);
        assert_eq!(r.code, code, "{name}: {}{}", r.out, r.err);
        assert_eq!(r.out.lines().collect::<Vec<_>>(), lines(&file), "{name}");
        assert_eq!(r.out.lines().count(), 2, "{name}: {}", r.out);
        assert!(r.out.starts_with(&format!("{kind:?}\t")), "{}", r.out);
    }
}

#[test]
fn validate_of_a_file_that_cannot_be_read_exits_1() {
    let dir = scratch("unreadable");
    let file = dir.join("not-a-model.skp");
    std::fs::write(&file, b"not a SketchUp file").unwrap();
    for file in [file, dir.join("missing.skp")] {
        let r = skpwright(&["validate", &path(&file)]);
        assert_eq!(r.code, FAILED);
        assert!(r.out.is_empty(), "{}", r.out);
        assert!(r.err.starts_with("skpwright: "), "{}", r.err);
    }
}

#[test]
fn validate_takes_one_file_and_has_a_help_page() {
    assert_eq!(skpwright(&["validate"]).code, USAGE);
    assert_eq!(skpwright(&["validate", "a.skp", "b.skp"]).code, USAGE);
    let r = skpwright(&["validate", "--help"]);
    assert_eq!(r.code, OK);
    assert!(r.out.starts_with("skpwright validate "), "{}", r.out);
    assert!(skpwright(&["--help"]).out.contains("validate"));
    let r = skpwright(&["convert", "--help"]);
    assert!(r.out.contains("--unchecked"), "{}", r.out);
}

#[test]
fn convert_refuses_and_unchecked_writes() {
    let dir = scratch("convert");
    let (input, output) = (dir.join("self.skp"), dir.join("out.skp"));
    save(&self_placement(), &input);

    let r = skpwright(&["convert", &path(&input), &path(&output)]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains(REFUSED), "{}", r.err);
    assert!(!output.exists());

    let r = skpwright(&["convert", "--unchecked", &path(&input), &path(&output)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(!r.err.contains(REFUSED), "{}", r.err);
    assert!(output.exists());
}

#[test]
fn convert_prints_the_note_of_an_altered_finding_unless_unchecked() {
    let dir = scratch("note");
    let input = dir.join("guide.skp");
    save(&nan_guide(), &input);
    let note = format!(
        "skpwright: note: 1 {}: SketchUp changes or drops these when it opens the file",
        FindingKind::NonFiniteValue.describe()
    );

    let r = skpwright(&["convert", &path(&input), &path(dir.join("a.skp"))]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert_eq!(r.err.matches(&note).count(), 1, "{}", r.err);

    let out = path(dir.join("b.skp"));
    let r = skpwright(&["convert", "--unchecked", &path(&input), &out]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(!r.err.contains(&note), "{}", r.err);
}

#[test]
fn convert_dry_run_refuses_unless_unchecked_and_writes_nothing() {
    let dir = scratch("dry-run");
    let (input, output) = (dir.join("self.skp"), dir.join("out.skp"));
    save(&self_placement(), &input);

    let r = skpwright(&["convert", "--dry-run", &path(&input), &path(&output)]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains(REFUSED), "{}", r.err);

    let r = skpwright(&[
        "convert",
        "--dry-run",
        "--unchecked",
        &path(&input),
        &path(&output),
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("would be written"), "{}", r.err);
    assert!(!output.exists());
}

#[test]
fn convert_of_a_directory_counts_a_refusal_as_that_files_failure() {
    let dir = scratch("directory");
    let input = dir.join("in");
    std::fs::create_dir(&input).unwrap();
    save(&plain(), &input.join("good.skp"));
    save(&self_placement(), &input.join("bad.skp"));

    let out = dir.join("checked");
    let r = skpwright(&["convert", &path(&input), &path(&out)]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains(REFUSED), "{}", r.err);
    assert!(r.err.contains("1 converted, 1 failed"), "{}", r.err);
    assert!(out.join("good.skp").exists() && !out.join("bad.skp").exists());

    let out = dir.join("unchecked");
    let r = skpwright(&["convert", "--unchecked", &path(&input), &path(&out)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("2 converted, 0 failed"), "{}", r.err);
    assert!(out.join("good.skp").exists() && out.join("bad.skp").exists());

    let none = dir.join("dry");
    let r = skpwright(&["convert", "--dry-run", &path(&input), &path(&none)]);
    assert_eq!(r.code, FAILED);
    assert!(
        r.err.contains("1 would be converted, 1 failed"),
        "{}",
        r.err
    );
    let r = skpwright(&[
        "convert",
        "--dry-run",
        "--unchecked",
        &path(&input),
        &path(&none),
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(
        r.err.contains("2 would be converted, 0 failed"),
        "{}",
        r.err
    );
    assert!(!none.exists());
}
