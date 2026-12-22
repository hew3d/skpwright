//! Tests of the document setters that read or write a raw field, moved
//! from `skpwright-api-tests` (R1.4). They read the models through the
//! unstable `RawModel` (aliased `Model` here); the assertions are the
//! stable tier's, unchanged. Stable coverage of the same behavior is in
//! the stable specs.

use std::collections::HashMap;
use std::path::PathBuf;

use skpwright::unstable::raw::{GeometryRun, Material, RawModel as Model};
use skpwright::{Container, Document, ErrorKind, Release, WriteOptions};

/// The two containers, each with a file that holds one box.
const STREAM: &str = "2017/box.skp";
const ARCHIVE: &str = "2026/box.skp";
const BOTH: [&str; 2] = [STREAM, ARCHIVE];

fn corpus_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

fn corpus(rel: &str) -> Vec<u8> {
    std::fs::read(corpus_path(rel)).unwrap()
}

fn root_run(m: &Model) -> &GeometryRun {
    m.geometry.iter().find(|r| r.def_index.is_none()).unwrap()
}

fn solid_name(m: &Model) -> String {
    m.materials
        .iter()
        .find_map(|x| match x {
            Material::Solid { name, .. } if name != "Default" => Some(name.clone()),
            _ => None,
        })
        .expect("the file holds a solid material")
}

/// A document of `rel`, the bytes it came from and its model.
fn open(rel: &str) -> (Document, Vec<u8>, Model) {
    let d = corpus(rel);
    (
        Document::parse(&d).unwrap(),
        d.clone(),
        Model::parse(&d).unwrap(),
    )
}

/// An edit changed the document: it no longer verifies against the
/// original, and what it writes reads back.
fn assert_edit_took(doc: &Document, original: &[u8]) -> Model {
    assert_eq!(doc.verify(original).unwrap_err().kind(), ErrorKind::Damaged);
    let out = doc.to_bytes().unwrap();
    assert_ne!(out, original);
    Model::parse(&out).unwrap()
}

#[test]
fn set_vertex_moves_a_vertex_in_each_container() {
    for rel in BOTH {
        let (mut doc, d, m) = open(rel);
        let pid = root_run(&m).mesh.vertex_pids[0];
        doc.set_vertex(pid, [1.5, 2.5, 3.5]).unwrap();
        let again = assert_edit_took(&doc, &d);
        assert!(
            root_run(&again)
                .mesh
                .vertices
                .iter()
                .any(|v| (v[0] - 1.5).abs() < 1e-6
                    && (v[1] - 2.5).abs() < 1e-6
                    && (v[2] - 3.5).abs() < 1e-6),
            "{rel}"
        );
        assert!(again.diagnostics.iter().all(|x| !x.is_desync()), "{rel}");
    }
}

#[test]
fn set_hidden_hides_an_edge_in_each_container() {
    for rel in BOTH {
        let (mut doc, d, m) = open(rel);
        let pid = root_run(&m).mesh.edges[0].pid;
        doc.set_hidden(pid, true).unwrap();
        let again = assert_edit_took(&doc, &d);
        let edge = root_run(&again)
            .mesh
            .edges
            .iter()
            .find(|e| e.pid == pid)
            .unwrap();
        assert!(edge.hidden, "{rel}");
    }
}

#[test]
fn set_hidden_shows_it_again() {
    for rel in BOTH {
        let (mut doc, _, m) = open(rel);
        let pid = root_run(&m).mesh.edges[0].pid;
        doc.set_hidden(pid, true).unwrap();
        doc.set_hidden(pid, false).unwrap();
        let again = Model::parse(&doc.to_bytes().unwrap()).unwrap();
        let edge = root_run(&again)
            .mesh
            .edges
            .iter()
            .find(|e| e.pid == pid)
            .unwrap();
        assert!(!edge.hidden, "{rel}");
    }
}

#[test]
fn set_transform_moves_an_instance_in_each_container() {
    for rel in ["2017/box-component.skp", "2026/box-component.skp"] {
        let (mut doc, d, m) = open(rel);
        let inst = &m.instances[0];
        let mut t = inst.transform;
        t[9] += 100.0;
        doc.set_transform(inst.pid, t).unwrap();
        let again = assert_edit_took(&doc, &d);
        let moved = again.instances.iter().find(|i| i.pid == inst.pid).unwrap();
        assert!((moved.transform[9] - t[9]).abs() < 1e-9, "{rel}");
    }
}

#[test]
fn set_material_color_recolours_a_solid_material_in_each_container() {
    for rel in ["2017/box-two-materials.skp", "2026/box-two-materials.skp"] {
        let (mut doc, d, m) = open(rel);
        let name = solid_name(&m);
        doc.set_material_color(&name, [10, 20, 30], 0.2).unwrap();
        let again = assert_edit_took(&doc, &d);
        let found = again.materials.iter().find_map(|x| match x {
            Material::Solid {
                name: n,
                rgba,
                opacity,
                ..
            } if *n == name => Some((*rgba, *opacity)),
            _ => None,
        });
        let (rgba, opacity) = found.unwrap_or_else(|| panic!("{rel}: material gone"));
        assert_eq!(&rgba[..3], &[10, 20, 30], "{rel}");
        assert!((opacity - 0.2).abs() < 0.01, "{rel}: {opacity}");
    }
}

#[test]
fn a_stream_edit_keeps_the_file_length() {
    let (mut doc, d, m) = open(STREAM);
    let pid = root_run(&m).mesh.vertex_pids[0];
    doc.set_vertex(pid, [9.0, 9.0, 9.0]).unwrap();
    assert_eq!(doc.to_bytes().unwrap().len(), d.len());
}

#[test]
fn an_edited_document_can_be_edited_again() {
    for rel in BOTH {
        let (mut doc, _, m) = open(rel);
        let run = root_run(&m);
        doc.set_vertex(run.mesh.vertex_pids[0], [1.0, 1.0, 1.0])
            .unwrap();
        doc.set_vertex(run.mesh.vertex_pids[1], [2.0, 2.0, 2.0])
            .unwrap();
        let again = Model::parse(&doc.to_bytes().unwrap()).unwrap();
        let vs = &root_run(&again).mesh.vertices;
        for p in [[1.0, 1.0, 1.0], [2.0, 2.0, 2.0]] {
            assert!(
                vs.iter()
                    .any(|v| (0..3).all(|i| (v[i] - p[i]).abs() < 1e-6)),
                "{rel}"
            );
        }
    }
}

#[test]
fn a_nan_opacity_is_invalid_input_in_each_container() {
    for rel in ["2017/box-two-materials.skp", "2026/box-two-materials.skp"] {
        let (mut doc, _, m) = open(rel);
        let name = solid_name(&m);
        for bad in [f64::NAN, f64::INFINITY] {
            let err = doc.set_material_color(&name, [1, 2, 3], bad).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidInput, "{rel}");
        }
    }
}

#[test]
fn moving_an_edge_as_a_vertex_is_invalid_input_in_each_container() {
    for rel in BOTH {
        let (mut doc, _, m) = open(rel);
        let edge = root_run(&m).mesh.edges[0].pid;
        let err = doc.set_vertex(edge, [0.0; 3]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{rel}");
    }
}

#[test]
fn a_stream_id_that_names_two_entities_is_invalid_input() {
    let (mut doc, d, m) = open("2017/house.skp");
    let mut seen = HashMap::new();
    let mut dup = None;
    for (ri, r) in m.geometry.iter().enumerate() {
        for &pid in &r.mesh.vertex_pids {
            if let Some(&other) = seen.get(&pid) {
                if other != ri {
                    dup = Some(pid);
                }
            }
            seen.insert(pid, ri);
        }
    }
    let pid = dup.expect("house.skp reuses vertex ids across definitions");
    let err = doc.set_vertex(pid, [0.0; 3]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert!(err.to_string().contains("more than one entity"), "{err}");
    assert_eq!(doc.to_bytes().unwrap(), d);
}

#[test]
fn a_stream_document_refuses_to_hide_a_vertex() {
    let (mut doc, _, m) = open(STREAM);
    let vertex = root_run(&m).mesh.vertex_pids[0];
    assert!(doc.set_hidden(vertex, true).is_err());
}

#[test]
fn from_model_documents_take_the_setters_too() {
    let model = Model::read(corpus_path("2017/box.skp")).unwrap();
    for release in [Release::R2017, Release::R2027] {
        let mut doc = Document::from_model(
            &skpwright::Model::from_raw(model.clone()),
            &WriteOptions::new().release(release),
        )
        .unwrap();
        let m = doc.model().unwrap().into_raw();
        let pid = root_run(&m).mesh.vertex_pids[0];
        doc.set_vertex(pid, [4.0, 5.0, 6.0]).unwrap();
        let again = Model::parse(&doc.to_bytes().unwrap()).unwrap();
        assert!(
            root_run(&again)
                .mesh
                .vertices
                .iter()
                .any(|v| (v[0] - 4.0).abs() < 1e-6),
            "{release}"
        );
    }
}

/// Every setter, once on an id that does not exist and once on an id
/// that does, leaves `notes()` as it was; a refused one leaves the bytes.
fn assert_setters_keep_notes(mut doc: Document, _source: &Model, label: &str) {
    // ids of the document as written (a release without persistent ids
    // assigns new ones)
    let model = &Model::parse(&doc.to_bytes().unwrap()).unwrap();
    let run = root_run(model);
    let vertex = run.mesh.vertex_pids[0];
    let before = doc.notes();
    let bytes = doc.to_bytes().unwrap();
    let ghost = 4_000_000_000;

    // refused: the notes and the bytes are untouched
    assert!(doc.set_vertex(ghost, [0.0; 3]).is_err(), "{label}");
    assert_eq!(doc.notes(), before, "{label}: set_vertex Err");
    assert!(doc.set_transform(ghost, [0.0; 13]).is_err(), "{label}");
    assert_eq!(doc.notes(), before, "{label}: set_transform Err");
    assert!(doc.set_hidden(ghost, true).is_err(), "{label}");
    assert_eq!(doc.notes(), before, "{label}: set_hidden Err");
    assert!(
        doc.set_material_color("no such material", [0; 3], 1.0)
            .is_err(),
        "{label}"
    );
    assert_eq!(doc.notes(), before, "{label}: set_material_color Err");
    let err = doc
        .set_material_color("no such material", [0; 3], f64::NAN)
        .unwrap_err();
    assert!(
        matches!(
            err.kind(),
            ErrorKind::InvalidInput | ErrorKind::NoSuchEntity
        ),
        "{label}"
    );
    assert_eq!(doc.notes(), before, "{label}: set_material_color NaN");
    let edge = run.mesh.edges[0].pid;
    assert!(
        matches!(
            doc.set_vertex(edge, [0.0; 3]).unwrap_err().kind(),
            ErrorKind::InvalidInput | ErrorKind::NoSuchEntity
        ),
        "{label}"
    );
    assert_eq!(doc.notes(), before, "{label}: set_vertex on an edge id");
    assert_eq!(doc.to_bytes().unwrap(), bytes, "{label}: bytes after Err");

    // accepted: the notes are still the same
    doc.set_vertex(vertex, [1.5, 2.5, 3.5]).unwrap();
    assert_eq!(doc.notes(), before, "{label}: set_vertex Ok");
    let hide = doc.set_hidden(edge, true);
    if hide.is_ok() {
        assert_eq!(doc.notes(), before, "{label}: set_hidden Ok");
    }
    if let Some(name) = model.materials.iter().find_map(|x| match x {
        Material::Solid { name, .. } if name != "Default" => Some(name.clone()),
        _ => None,
    }) {
        doc.set_material_color(&name, [1, 2, 3], 1.0).unwrap();
        assert_eq!(doc.notes(), before, "{label}: set_material_color Ok");
    }
}

#[test]
fn the_setters_keep_the_notes_of_a_stream_document() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    let doc = Document::from_model(
        &skpwright::Model::from_raw(model.clone()),
        &WriteOptions::new().release(Release::R2013),
    )
    .unwrap();
    assert!(!doc.notes().is_empty());
    assert_eq!(doc.container(), Container::Stream);
    assert_setters_keep_notes(doc, &model, "house @ 2013");
}

/// An archive document that carries notes: a 2027 file with a feature
/// the release asked for does not hold.
fn archive_document_with_notes() -> (Document, Model) {
    let model = Model::read(corpus_path("2027/m-metal.skp")).unwrap();
    let doc = Document::from_model(
        &skpwright::Model::from_raw(model.clone()),
        &WriteOptions::new().release(Release::R2021),
    )
    .unwrap();
    assert_eq!(doc.container(), Container::Archive);
    assert!(!doc.notes().is_empty(), "the fixture carries notes");
    (doc, model)
}

#[test]
fn the_setters_keep_the_notes_of_an_archive_document() {
    let (doc, model) = archive_document_with_notes();
    assert_setters_keep_notes(doc, &model, "m-metal @ 2021");
}

#[test]
fn a_failed_setter_leaves_the_notes_and_bytes_of_an_archive_document() {
    let (mut doc, m) = archive_document_with_notes();
    let (notes, bytes) = (doc.notes(), doc.to_bytes().unwrap());
    assert!(doc.set_vertex(4_000_000_000, [0.0; 3]).is_err());
    assert_eq!(doc.notes(), notes);
    assert_eq!(doc.to_bytes().unwrap(), bytes);
    let edge = root_run(&m).mesh.edges[0].pid;
    assert_eq!(
        doc.set_vertex(edge, [0.0; 3]).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert_eq!(doc.notes(), notes);
    assert_eq!(doc.to_bytes().unwrap(), bytes);
}

#[test]
fn a_document_clones_and_the_copy_edits_alone() {
    for rel in BOTH {
        let (doc, d, m) = open(rel);
        let mut copy = doc.clone();
        copy.set_vertex(root_run(&m).mesh.vertex_pids[0], [7.0, 7.0, 7.0])
            .unwrap();
        assert_eq!(doc.to_bytes().unwrap(), d, "{rel}");
        assert_ne!(copy.to_bytes().unwrap(), d, "{rel}");
        assert!(!format!("{doc:?}").is_empty());
    }
}
