//! What the checked writing calls do with the findings (design D6 and the
//! state matrix), on probe models.
#![cfg(feature = "unstable")]

use skpwright::unstable::raw::RawModel;
use skpwright::{
    DefinitionKind, Document, Effect, Entities, ErrorKind, Finding, FindingKind, GuideData, Model,
    Release, Transform, WriteEnv, WriteOptions,
};

const L: f64 = 39.37;
const ROOT: Entities = Entities::Root;
const REFUSED: &str = "SketchUp does not open a file with this: ";
const RELEASES: [Release; 2] = [Release::R2017, Release::LATEST];

fn options(release: Release) -> WriteOptions {
    WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
}

fn square(x: f64) -> [[f64; 3]; 4] {
    [
        [x, 0.0, 0.0],
        [x + L, 0.0, 0.0],
        [x + L, L, 0.0],
        [x, L, 0.0],
    ]
}

fn raw_edit(m: Model, edit: impl FnOnce(&mut RawModel)) -> Model {
    let mut raw = m.into_raw();
    edit(&mut raw);
    Model::from_raw(raw)
}

/// `squares` squares apart, each with a NaN in one corner.
fn nan_vertices(squares: usize) -> Model {
    let mut m = Model::new();
    for k in 0..squares {
        m.add_face(ROOT, &square(100.0 * k as f64), &[]).unwrap();
    }
    raw_edit(m, |raw| {
        let mesh = &mut raw.geometry[0].mesh;
        for k in 0..squares {
            mesh.vertices[4 * k + 2][2] = f64::NAN;
            mesh.vertices_in[4 * k + 2][2] = f64::NAN;
        }
    })
}

fn lifted() -> Model {
    let mut m = Model::new();
    let mut q = square(0.0);
    q[2][2] = 1e-2;
    m.add_face(ROOT, &q, &[]).unwrap();
    m
}

fn bowtie() -> Model {
    let mut m = Model::new();
    let q = [
        [0.0, 0.0, 0.0],
        [L, L, 0.0],
        [L, 0.0, 0.0],
        [0.0, 20.0, 0.0],
    ];
    m.add_face(ROOT, &q, &[]).unwrap();
    m
}

fn self_placement() -> Model {
    let mut m = Model::new();
    let d = m
        .add_definition("Probe", DefinitionKind::Component)
        .unwrap();
    m.add_face(Entities::Definition(d), &square(0.0), &[])
        .unwrap();
    m.add_instance(ROOT, d, Transform::IDENTITY).unwrap();
    m.add_instance(
        Entities::Definition(d),
        d,
        Transform::translation([80.0, 0.0, 0.0]),
    )
    .unwrap();
    m
}

fn refused(m: &Model, release: Release) -> Vec<Finding> {
    m.validate()
        .into_iter()
        .filter(|f| f.effect(release) == Effect::Refused)
        .collect()
}

fn altered_note(m: &Model, release: Release, kind: FindingKind) -> String {
    let n = m
        .validate()
        .iter()
        .filter(|f| f.kind == kind && f.effect(release) == Effect::Altered)
        .count();
    assert!(n > 0, "{kind:?}");
    format!(
        "{n} {}: SketchUp changes or drops these when it opens the file",
        kind.describe()
    )
}

fn messages(notes: &[skpwright::Note]) -> Vec<String> {
    notes.iter().map(|n| n.message().to_string()).collect()
}

fn temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("skpwright-validate-{}-{name}", std::process::id()))
}

#[test]
fn a_nan_vertex_is_refused_by_every_checked_call() {
    let m = nan_vertices(1);
    for release in RELEASES {
        let first = refused(&m, release)[0].message.clone();
        let e = m.to_bytes(&options(release)).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidModel);
        assert_eq!(e.to_string(), format!("{REFUSED}{first}"));

        let path = temp(&format!("refused-{}.skp", release.name()));
        let e = m.write(&path, &options(release)).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidModel);
        assert!(!path.exists(), "something was written");

        let e = Document::from_model(&m, &options(release)).unwrap_err();
        assert_eq!(e.to_string(), format!("{REFUSED}{first}"));
    }
}

#[test]
fn a_refusal_counts_the_findings_after_the_first() {
    let m = nan_vertices(2);
    for release in RELEASES {
        let all = refused(&m, release);
        assert!(all.len() >= 2);
        let e = m.to_bytes(&options(release)).unwrap_err();
        assert_eq!(
            e.to_string(),
            format!("{REFUSED}{} (and {} more)", all[0].message, all.len() - 1)
        );
    }
}

#[test]
fn unchecked_writes_a_refused_model_and_adds_no_note() {
    let m = nan_vertices(1);
    for release in RELEASES {
        let unchecked = options(release).unchecked();
        let written = m.to_bytes(&unchecked).unwrap();
        // The writer alone gives the same file and notes.
        let raw = m.as_raw().to_bytes(&options(release)).unwrap();
        assert_eq!(written.bytes, raw.bytes);
        assert_eq!(written.notes, raw.notes);

        let path = temp(&format!("unchecked-{}.skp", release.name()));
        let notes = m.write(&path, &unchecked).unwrap();
        assert_eq!(notes, written.notes);
        assert_eq!(std::fs::read(&path).unwrap(), written.bytes);
        let _ = std::fs::remove_file(path);

        assert!(Document::from_model(&m, &unchecked).is_ok());
    }
}

#[test]
fn an_altered_finding_is_written_with_one_note_after_the_writers() {
    let m = lifted();
    for release in RELEASES {
        let note = altered_note(&m, release, FindingKind::NonPlanarFace);
        assert!(note.starts_with("1 "), "{note}");
        let checked = m.to_bytes(&options(release)).unwrap();
        let unchecked = m.to_bytes(&options(release).unchecked()).unwrap();
        assert_eq!(checked.bytes, unchecked.bytes);
        let mut want = messages(&unchecked.notes);
        want.push(note.clone());
        assert_eq!(messages(&checked.notes), want);

        let path = temp(&format!("altered-{}.skp", release.name()));
        assert_eq!(messages(&m.write(&path, &options(release)).unwrap()), want);
        let _ = std::fs::remove_file(path);

        let document = Document::from_model(&m, &options(release)).unwrap();
        assert_eq!(messages(&document.notes()), want);
    }
}

#[test]
fn each_altered_kind_has_its_note_in_the_order_of_all() {
    let mut m = lifted();
    m.add_edge(ROOT, [200.0, 0.0, 0.0], [200.001, 0.0, 0.0])
        .unwrap();
    m.add_guide(
        ROOT,
        [f64::NAN, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        GuideData::default(),
    )
    .unwrap();
    for release in RELEASES {
        // The short edge is altered in the stream container alone.
        let mut kinds = vec![FindingKind::NonPlanarFace, FindingKind::NonFiniteValue];
        if release == Release::R2017 {
            kinds.push(FindingKind::ShortEdge);
        }
        kinds.sort_by_key(|k| FindingKind::ALL.iter().position(|x| x == k));
        let checked = m.to_bytes(&options(release)).unwrap();
        let unchecked = m.to_bytes(&options(release).unchecked()).unwrap();
        let mut want = messages(&unchecked.notes);
        want.extend(kinds.iter().map(|&k| altered_note(&m, release, k)));
        assert_eq!(messages(&checked.notes), want, "{}", release.name());
    }
}

#[test]
fn a_kept_finding_adds_nothing() {
    let m = bowtie();
    assert!(!m.validate().is_empty());
    for release in RELEASES {
        let checked = m.to_bytes(&options(release)).unwrap();
        let unchecked = m.to_bytes(&options(release).unchecked()).unwrap();
        assert_eq!(checked.notes, unchecked.notes);
        assert_eq!(checked.bytes, unchecked.bytes);
    }
}

#[test]
fn a_self_placement_is_refused_in_both_and_unchecked_writes_it() {
    let m = self_placement();
    for release in RELEASES {
        let e = m.to_bytes(&options(release)).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidModel);
        assert!(e.to_string().starts_with(REFUSED), "{e}");

        let written = m.to_bytes(&options(release).unchecked()).unwrap();
        let back = Model::parse(&written.bytes).unwrap();
        let held = back.definitions().next().unwrap();
        assert_eq!(back.definition(held).unwrap().instances().len(), 2);
    }
}

#[test]
fn a_model_read_from_a_file_is_checked_too() {
    let written = self_placement()
        .to_bytes(&options(Release::LATEST).unchecked())
        .unwrap();
    let read = Model::parse(&written.bytes).unwrap();
    let e = read.to_bytes(&options(Release::LATEST)).unwrap_err();
    assert!(e.to_string().starts_with(REFUSED), "{e}");
}

#[test]
fn an_unwritable_model_fails_with_the_writers_message() {
    let mut m = Model::new();
    m.add_face(ROOT, &square(0.0), &[]).unwrap();
    let m = raw_edit(m, |raw| {
        raw.geometry[0].mesh.faces[0].normal = [0.0, 0.0, 2.0]
    });
    for release in RELEASES {
        let writer = m.as_raw().to_bytes(&options(release)).unwrap_err();
        for o in [options(release), options(release).unchecked()] {
            let e = m.to_bytes(&o).unwrap_err();
            assert_eq!(e.kind(), writer.kind());
            assert_eq!(e.to_string(), writer.to_string());
        }
    }
}

#[test]
fn the_raw_write_and_the_json_are_not_checked() {
    let m = self_placement();
    let raw = m.as_raw().to_bytes(&options(Release::LATEST)).unwrap();
    // The JSON of a changed model is that of the file it gives.
    let read = Model::parse(&raw.bytes).unwrap();
    assert_eq!(
        skpwright::unstable::oracle_json(&m),
        skpwright::unstable::oracle_json(&read)
    );
}
