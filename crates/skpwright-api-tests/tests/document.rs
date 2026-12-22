//! The one `Document` (design D6) over both containers: parse and read,
//! verify, repack, the four setters, `from_model` and the notes.

use std::collections::HashMap;
use std::path::PathBuf;

use skpwright::{
    repack, Container, Document, ErrorKind, GeometryRun, Material, Model, Release, WriteEnv,
    WriteOptions,
};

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

// parse and read

#[test]
fn parse_reports_the_container_of_each_file() {
    assert_eq!(
        Document::parse(&corpus(STREAM)).unwrap().container(),
        Container::Stream
    );
    assert_eq!(
        Document::parse(&corpus(ARCHIVE)).unwrap().container(),
        Container::Archive
    );
}

#[test]
fn parse_reports_version_release_and_revision() {
    let s = Document::parse(&corpus(STREAM)).unwrap();
    assert_eq!(s.version(), "{17.3.116}");
    assert_eq!(s.release(), Some(Release::R2017));
    assert_eq!(s.revision(), None);

    let a = Document::parse(&corpus(ARCHIVE)).unwrap();
    assert_eq!(a.version(), "{26.2.0}");
    assert_eq!(a.release(), Some(Release::R2026));
    assert_eq!(a.revision(), Some(17));

    let a27 = Document::parse(&corpus("2027/attr-nested.skp")).unwrap();
    assert_eq!(a27.release(), Some(Release::R2027));
    assert_eq!(a27.revision(), Some(18));
}

#[test]
fn a_stream_file_of_release_3_and_of_2020_name_their_release() {
    assert_eq!(
        Document::parse(&corpus("3/annotation-order.skp"))
            .unwrap()
            .release(),
        Some(Release::R3)
    );
    assert_eq!(
        Document::parse(&corpus("2020/annotation-order.skp"))
            .unwrap()
            .release(),
        Some(Release::R2020)
    );
}

#[test]
fn read_equals_parse() {
    for rel in BOTH {
        let by_path = Document::read(corpus_path(rel)).unwrap();
        let by_bytes = Document::parse(&corpus(rel)).unwrap();
        assert_eq!(by_path.container(), by_bytes.container(), "{rel}");
        assert_eq!(by_path.version(), by_bytes.version(), "{rel}");
        assert_eq!(
            by_path.to_bytes().unwrap(),
            by_bytes.to_bytes().unwrap(),
            "{rel}"
        );
    }
}

#[test]
fn parse_refuses_a_file_of_neither_container() {
    let err = Document::parse(&corpus("README.md")).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotSketchUp);
}

#[test]
fn read_reports_a_missing_path_as_io() {
    let err = Document::read(corpus_path("2017/no-such-file.skp")).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Io);
    assert_eq!(err.io_kind(), Some(std::io::ErrorKind::NotFound));
}

#[test]
fn parse_of_a_cut_archive_is_damaged() {
    let d = corpus("third-party/theater-2026.skp");
    assert_eq!(
        Document::parse(&d[..4096]).unwrap_err().kind(),
        ErrorKind::Damaged
    );
}

#[test]
fn model_of_the_document_is_the_model_of_the_bytes() {
    for rel in BOTH {
        let d = corpus(rel);
        let from_doc = Document::parse(&d).unwrap().model().unwrap();
        let direct = Model::parse(&d).unwrap();
        assert_eq!(from_doc.to_json(), direct.to_json(), "{rel}");
    }
}

// to_bytes and write

#[test]
fn an_unedited_document_writes_the_bytes_it_was_parsed_from() {
    for rel in BOTH {
        let d = corpus(rel);
        assert_eq!(Document::parse(&d).unwrap().to_bytes().unwrap(), d, "{rel}");
    }
}

#[test]
fn write_stores_what_to_bytes_returns() {
    let dir = std::env::temp_dir().join(format!("skpwright-api-doc-write-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for rel in BOTH {
        let doc = Document::parse(&corpus(rel)).unwrap();
        let out = dir.join(rel.replace('/', "-"));
        doc.write(&out).unwrap();
        assert_eq!(
            std::fs::read(&out).unwrap(),
            doc.to_bytes().unwrap(),
            "{rel}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn write_to_an_unwritable_path_is_io() {
    for rel in BOTH {
        let doc = Document::parse(&corpus(rel)).unwrap();
        let path = std::env::temp_dir().join("skpwright-api-no-such-dir/nested/out.skp");
        let err = doc.write(path).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Io, "{rel}");
        assert!(err.io_kind().is_some(), "{rel}");
    }
}

// verify and repack

#[test]
fn a_parsed_document_verifies_against_its_bytes() {
    for rel in BOTH {
        let d = corpus(rel);
        Document::parse(&d).unwrap().verify(&d).unwrap();
    }
}

#[test]
fn a_stream_document_verified_against_other_bytes_is_damaged_with_the_offset() {
    let d = corpus(STREAM);
    let doc = Document::parse(&d).unwrap();
    let mut other = d.clone();
    let last = other.len() - 1;
    other[last] ^= 1;
    let err = doc.verify(&other).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Damaged);
    assert!(
        err.to_string()
            .starts_with("the document does not equal the given bytes: first difference at 0x"),
        "{err}"
    );
}

#[test]
fn an_archive_document_verified_against_other_bytes_is_damaged() {
    let d = corpus(ARCHIVE);
    let doc = Document::parse(&d).unwrap();
    let mut other = d.clone();
    let at = other.len() / 2;
    other[at] ^= 1;
    assert_eq!(doc.verify(&other).unwrap_err().kind(), ErrorKind::Damaged);
}

#[test]
fn repack_of_a_file_sketchup_saved_changes_no_byte() {
    for rel in BOTH {
        let d = corpus(rel);
        let mut doc = Document::parse(&d).unwrap();
        doc.repack().unwrap();
        doc.verify(&d).unwrap();
        assert_eq!(doc.to_bytes().unwrap(), d, "{rel}");
    }
}

#[test]
fn repack_gives_what_the_free_function_gives() {
    for rel in BOTH {
        let d = corpus(rel);
        let mut doc = Document::parse(&d).unwrap();
        doc.repack().unwrap();
        assert_eq!(doc.to_bytes().unwrap(), repack(&d).unwrap(), "{rel}");
    }
}

// the four setters, in each container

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
fn a_failed_setter_leaves_the_document_unchanged() {
    for rel in BOTH {
        let (mut doc, d, _) = open(rel);
        assert!(doc.set_vertex(4_000_000_000, [0.0; 3]).is_err());
        doc.verify(&d).unwrap();
        assert_eq!(doc.to_bytes().unwrap(), d, "{rel}");
    }
}

// error kinds of the setters

#[test]
fn an_unknown_id_is_no_such_entity_in_each_container() {
    for rel in BOTH {
        let (mut doc, _, _) = open(rel);
        let ghost = 4_000_000_000;
        assert_eq!(
            doc.set_vertex(ghost, [0.0; 3]).unwrap_err().kind(),
            ErrorKind::NoSuchEntity,
            "{rel}"
        );
        assert_eq!(
            doc.set_transform(ghost, [0.0; 13]).unwrap_err().kind(),
            ErrorKind::NoSuchEntity,
            "{rel}"
        );
        assert_eq!(
            doc.set_hidden(ghost, true).unwrap_err().kind(),
            ErrorKind::NoSuchEntity,
            "{rel}"
        );
    }
}

#[test]
fn an_unknown_material_is_no_such_entity_in_each_container() {
    for rel in ["2017/box-two-materials.skp", "2026/box-two-materials.skp"] {
        let (mut doc, _, _) = open(rel);
        let err = doc
            .set_material_color("no such material", [0; 3], 1.0)
            .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NoSuchEntity, "{rel}");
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

// from_model and notes

#[test]
fn from_model_makes_a_document_at_the_release_asked() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    for release in Release::ALL {
        let opts = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(1_700_000_000, 7));
        let doc = Document::from_model(&model, &opts).unwrap();
        assert_eq!(doc.container(), release.container(), "{release}");
        assert_eq!(doc.release(), Some(release), "{release}");
        let expect_revision = release.container() == Container::Archive;
        assert_eq!(doc.revision().is_some(), expect_revision, "{release}");
        let bytes = doc.to_bytes().unwrap();
        Document::parse(&bytes).unwrap().verify(&bytes).unwrap();
    }
}

#[test]
fn from_model_with_default_options_is_a_2027_archive_document() {
    let model = Model::read(corpus_path("2017/box.skp")).unwrap();
    let doc = Document::from_model(&model, &WriteOptions::default()).unwrap();
    assert_eq!(doc.container(), Container::Archive);
    assert_eq!(doc.release(), Some(Release::R2027));
    assert_eq!(doc.revision(), Some(18));
}

#[test]
fn from_model_documents_take_the_setters_too() {
    let model = Model::read(corpus_path("2017/box.skp")).unwrap();
    for release in [Release::R2017, Release::R2027] {
        let mut doc = Document::from_model(&model, &WriteOptions::new().release(release)).unwrap();
        let m = doc.model().unwrap();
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

#[test]
fn a_stream_release_without_persistent_ids_notes_it_first() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    for release in [
        Release::R2013,
        Release::R2014,
        Release::R2015,
        Release::R2016,
    ] {
        let doc = Document::from_model(&model, &WriteOptions::new().release(release)).unwrap();
        let notes = doc.notes();
        let first = notes
            .first()
            .unwrap_or_else(|| panic!("{release}: no notes"));
        assert_eq!(
            first.message(),
            format!(
                "persistent ids are not stored by release {}; SketchUp assigns new ones",
                // the note prints the release number: 13 for 2013
                &release.name()[2..]
            ),
            "{release}"
        );
    }
}

#[test]
fn a_release_with_persistent_ids_makes_no_such_note() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    for release in [
        Release::R2017,
        Release::R2020,
        Release::R2021,
        Release::R2027,
    ] {
        let doc = Document::from_model(&model, &WriteOptions::new().release(release)).unwrap();
        assert!(
            doc.notes()
                .iter()
                .all(|n| !n.message().contains("persistent ids are not stored")),
            "{release}"
        );
    }
}

#[test]
fn a_parsed_document_has_no_persistent_id_note() {
    for rel in BOTH {
        let doc = Document::parse(&corpus(rel)).unwrap();
        assert!(
            doc.notes()
                .iter()
                .all(|n| !n.message().contains("persistent ids are not stored")),
            "{rel}"
        );
    }
}

#[test]
fn the_notes_of_a_document_are_those_of_to_bytes() {
    let model = Model::read(corpus_path("2017/attr-nested.skp")).unwrap();
    for release in [Release::R2013, Release::R2017, Release::R2027] {
        let opts = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(1_700_000_000, 7));
        let written = model.to_bytes(&opts).unwrap();
        let doc = Document::from_model(&model, &opts).unwrap();
        assert_eq!(doc.notes(), written.notes, "{release}");
        assert_eq!(doc.to_bytes().unwrap(), written.bytes, "{release}");
    }
}

#[test]
fn notes_are_returned_owned_and_repeatable() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    let doc = Document::from_model(&model, &WriteOptions::new().release(Release::R2015)).unwrap();
    assert_eq!(doc.notes(), doc.notes());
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

// notes and failed setters survive edits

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
    let doc = Document::from_model(&model, &WriteOptions::new().release(Release::R2013)).unwrap();
    assert!(!doc.notes().is_empty());
    assert_eq!(doc.container(), Container::Stream);
    assert_setters_keep_notes(doc, &model, "house @ 2013");
}

#[test]
fn a_failed_setter_leaves_the_notes_and_bytes_of_a_stream_document() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    let mut doc =
        Document::from_model(&model, &WriteOptions::new().release(Release::R2013)).unwrap();
    let (notes, bytes) = (doc.notes(), doc.to_bytes().unwrap());
    assert!(!notes.is_empty());
    assert_eq!(
        doc.set_vertex(4_000_000_000, [0.0; 3]).unwrap_err().kind(),
        ErrorKind::NoSuchEntity
    );
    assert_eq!(doc.notes(), notes);
    assert_eq!(doc.to_bytes().unwrap(), bytes);
    assert_eq!(doc.notes(), notes);
}

/// An archive document that carries notes: a 2027 file with a feature
/// the release asked for does not hold.
fn archive_document_with_notes() -> (Document, Model) {
    let model = Model::read(corpus_path("2027/m-metal.skp")).unwrap();
    let doc = Document::from_model(&model, &WriteOptions::new().release(Release::R2021)).unwrap();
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

/// A file in the 8-bit string form that the grammar does not read is
/// refused as `UnsupportedRelease` by every entry point, `parse` included.
/// No corpus file is in that form, so the file is the signature and
/// filler: the grammar refuses it and the walk cannot take it either.
#[test]
fn parse_of_an_unreadable_8bit_file_is_unsupported_release() {
    let mut d = b"\x0eSketchUp Model".to_vec();
    d.extend(b"\x07{3.0.0}\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
    d.extend(b"\x03doc\0\0\0\0\xff\xff");
    d.extend((0..4096u32).map(|i| (i * 7 % 251) as u8));
    let model = Model::parse(&d).unwrap_err();
    assert_eq!(model.kind(), ErrorKind::UnsupportedRelease, "{model}");
    let doc = Document::parse(&d).unwrap_err();
    assert_eq!(doc.kind(), ErrorKind::UnsupportedRelease, "{doc}");
}
