//! Error kinds of the raw-field reads and writes, moved from
//! `skpwright-api-tests` (R1.4). The models are read through the unstable
//! `RawModel` (aliased `Model` here); the assertions are unchanged.

use std::path::PathBuf;

use skpwright::unstable::raw::{Material, RawModel as Model};
use skpwright::{Document, ErrorKind};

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

#[test]
fn invalid_model_for_a_ring_without_edges() {
    // Design defect candidate if this yields another kind: the table of
    // section 6 names this input.
    let model = model_with_ring_off_the_edges();
    let err = model.to_bytes(&skpwright::WriteOptions::new()).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidModel);
}

fn solid_material_name(rel: &str) -> String {
    Model::parse(&corpus(rel))
        .unwrap()
        .materials
        .iter()
        .find_map(|m| match m {
            Material::Solid { name, .. } if name != "Default" => Some(name.clone()),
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
