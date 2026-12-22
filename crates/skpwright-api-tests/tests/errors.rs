//! Error kinds (design D2): one input per kind that outside code can
//! reach, and the shape of `Error` and `ErrorKind`.

use std::collections::HashSet;
use std::path::PathBuf;

use skpwright::{verify, Document, Error, ErrorKind, Model, Release};

fn corpus_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

fn corpus(rel: &str) -> Vec<u8> {
    std::fs::read(corpus_path(rel)).unwrap()
}

/// A model read from `corpus/2017/house.skp` with one face's outer ring
/// changed to name a vertex pair that has no edge.
fn model_with_ring_off_the_edges() -> Model {
    let mut model = Model::parse(&corpus("2017/house.skp")).unwrap();
    for run in &mut model.geometry {
        let mesh = &mut run.mesh;
        let has_edge = |a: u32, b: u32| {
            mesh.edges
                .iter()
                .any(|e| (e.v0 == a && e.v1 == b) || (e.v0 == b && e.v1 == a))
        };
        let n = mesh.vertices.len() as u32;
        let pair = (0..n)
            .flat_map(|a| (a + 1..n).map(move |b| (a, b)))
            .find(|&(a, b)| !has_edge(a, b));
        let (Some((a, b)), Some(face)) = (pair, mesh.faces.first_mut()) else {
            continue;
        };
        assert!(face.outer.len() >= 3);
        face.outer[0] = a;
        face.outer[1] = b;
        return model;
    }
    panic!("house.skp has no run with a face and a vertex pair without an edge");
}

fn kind_of<T: std::fmt::Debug>(r: Result<T, Error>) -> ErrorKind {
    r.unwrap_err().kind()
}

#[test]
fn not_sketchup_for_a_text_file() {
    let err = Model::parse(&corpus("README.md")).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotSketchUp);
    assert_eq!(err.io_kind(), None);
}

#[test]
fn not_sketchup_message_text_is_unchanged() {
    let err = verify(b"plain text, not a model").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotSketchUp);
    assert_eq!(err.to_string(), "not a SketchUp .skp file");
}

#[test]
fn unsupported_release_for_a_name_that_is_not_one() {
    let err = "17".parse::<Release>().unwrap_err();
    assert_eq!(err.kind(), ErrorKind::UnsupportedRelease);
    assert_eq!(err.to_string(), "unknown release \"17\"");
}

#[test]
fn truncated_for_a_stream_file_cut_short() {
    let d = corpus("2017/house.skp");
    assert_eq!(kind_of(verify(&d[..4096])), ErrorKind::Truncated);
}

#[test]
fn damaged_for_an_archive_file_cut_short() {
    let d = corpus("third-party/theater-2026.skp");
    assert_eq!(kind_of(Model::parse(&d[..4096])), ErrorKind::Damaged);
}

#[test]
fn invalid_model_for_a_ring_without_edges() {
    // Design defect candidate if this yields another kind: the table of
    // section 6 names this input.
    let model = model_with_ring_off_the_edges();
    let err = model.to_bytes(&skpwright::WriteOptions::new()).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidModel);
}

#[test]
fn no_such_entity_for_an_unknown_id_in_a_stream_document() {
    let mut doc = Document::parse(&corpus("2017/box.skp")).unwrap();
    let err = doc.set_vertex(4_000_000_000, [0.0; 3]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NoSuchEntity);
}

#[test]
fn no_such_entity_for_an_unknown_id_in_an_archive_document() {
    let mut doc = Document::parse(&corpus("2026/box.skp")).unwrap();
    let err = doc.set_vertex(4_000_000_000, [0.0; 3]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NoSuchEntity);
}

fn solid_material_name(rel: &str) -> String {
    Model::parse(&corpus(rel))
        .unwrap()
        .materials
        .iter()
        .find_map(|m| match m {
            skpwright::Material::Solid { name, .. } if name != "Default" => Some(name.clone()),
            _ => None,
        })
        .expect("the file holds a solid material")
}

#[test]
fn invalid_input_for_a_nan_opacity_in_a_stream_document() {
    let name = solid_material_name("2017/box-two-materials.skp");
    let mut doc = Document::parse(&corpus("2017/box-two-materials.skp")).unwrap();
    let err = doc
        .set_material_color(&name, [1, 2, 3], f64::NAN)
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
}

#[test]
fn invalid_input_for_a_nan_opacity_in_an_archive_document() {
    let name = solid_material_name("2026/box-two-materials.skp");
    let mut doc = Document::parse(&corpus("2026/box-two-materials.skp")).unwrap();
    let err = doc
        .set_material_color(&name, [1, 2, 3], f64::NAN)
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
}

#[test]
fn io_for_a_path_that_does_not_exist() {
    let err = Model::read(corpus_path("2017/no-such-file.skp")).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Io);
    assert_eq!(err.io_kind(), Some(std::io::ErrorKind::NotFound));
}

#[test]
fn io_kind_is_none_for_every_other_kind() {
    let errors = [
        Model::parse(&corpus("README.md")).unwrap_err(),
        "17".parse::<Release>().unwrap_err(),
        verify(&corpus("2017/house.skp")[..4096]).unwrap_err(),
    ];
    for e in errors {
        assert_ne!(e.kind(), ErrorKind::Io);
        assert_eq!(e.io_kind(), None, "{e}");
    }
}

#[test]
fn an_error_displays_a_message_and_is_a_std_error() {
    let err = "17".parse::<Release>().unwrap_err();
    let as_std: &dyn std::error::Error = &err;
    assert!(!as_std.to_string().is_empty());
    assert_eq!(as_std.to_string(), err.to_string());
    let copy = err.clone();
    assert_eq!(copy.kind(), err.kind());
    assert_eq!(copy.to_string(), err.to_string());
    assert!(!format!("{err:?}").is_empty());
}

#[test]
fn an_error_converts_with_the_question_mark_operator() {
    fn run() -> Result<(), Box<dyn std::error::Error>> {
        Model::parse(b"not a model")?;
        Ok(())
    }
    assert!(run().is_err());
}

#[test]
fn error_kind_is_copy_eq_and_hash() {
    let a = ErrorKind::Damaged;
    let b = a;
    assert_eq!(a, b);
    assert_ne!(a, ErrorKind::Truncated);
    let set: HashSet<ErrorKind> = [
        ErrorKind::NotSketchUp,
        ErrorKind::UnsupportedRelease,
        ErrorKind::Truncated,
        ErrorKind::Damaged,
        ErrorKind::Limit,
        ErrorKind::InvalidModel,
        ErrorKind::NoSuchEntity,
        ErrorKind::InvalidInput,
        ErrorKind::Io,
        ErrorKind::Internal,
    ]
    .into_iter()
    .collect();
    assert_eq!(set.len(), 10);
}

#[test]
fn error_kind_is_non_exhaustive() {
    // A match outside the crate needs a wildcard arm.
    let label = match ErrorKind::Limit {
        ErrorKind::Limit => "limit",
        _ => "other",
    };
    assert_eq!(label, "limit");
}
