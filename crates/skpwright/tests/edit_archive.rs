//! Surgical edits (`docs/WRITING.md`): each setter changes exactly the
//! record or document attribute that holds the value, every other byte
//! of the file stays, and the reader sees the new value.

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, Body, Record};

fn corpus(rel: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus")
            .join(rel),
    )
    .unwrap()
}

/// Leaves of the tree as (path, bytes), for a record-level diff.
fn leaves(r: &Record, path: &mut Vec<u16>, out: &mut Vec<(Vec<u16>, Vec<u8>)>) {
    path.push(r.tag);
    match &r.body {
        Body::Leaf(b) => out.push((path.clone(), b.clone())),
        Body::Kids(k) => {
            for c in k {
                leaves(c, path, out);
            }
        }
    }
    path.pop();
}

/// The leaves that differ between two `model.dat`s, paired in order.
fn changed_leaves(a: &[u8], b: &[u8]) -> Vec<(Vec<u16>, Vec<u8>, Vec<u8>)> {
    let mut notes = Vec::new();
    let (ra, rb) = (
        Record::parse_model_dat(a, &mut notes).unwrap(),
        Record::parse_model_dat(b, &mut notes).unwrap(),
    );
    let (mut la, mut lb) = (Vec::new(), Vec::new());
    leaves(&ra, &mut Vec::new(), &mut la);
    leaves(&rb, &mut Vec::new(), &mut lb);
    assert_eq!(la.len(), lb.len(), "an edit changed the record count");
    la.into_iter()
        .zip(lb)
        .filter(|(x, y)| x != y)
        .map(|((p, x), (_, y))| (p, x, y))
        .collect()
}

/// Every entry other than `except` is byte-identical between two documents.
fn other_entries_identical(a: &Document, b: &Document, except: &str) {
    assert_eq!(a.entry_names(), b.entry_names());
    for n in a.entry_names() {
        if n != except {
            assert!(a.entry(n) == b.entry(n), "{n} changed");
        }
    }
}

#[test]
fn moving_a_vertex_changes_one_record() {
    let bytes = corpus("2026/box.skp");
    let before = Document::open(&bytes).unwrap();
    let model = Model::parse(&bytes).unwrap();
    let root = model
        .geometry
        .iter()
        .find(|r| r.def_index.is_none())
        .unwrap();
    let pid = root.mesh.vertex_pids[0];
    let mut doc = Document::open(&bytes).unwrap();
    doc.set_vertex(pid, [1.5, 2.5, 3.5]).unwrap();
    other_entries_identical(&before, &doc, "model.dat");
    let diff = changed_leaves(
        before.entry("model.dat").unwrap(),
        doc.entry("model.dat").unwrap(),
    );
    assert_eq!(diff.len(), 1, "{diff:?}");
    assert_eq!(diff[0].0.last(), Some(&0x09C5));
    let again = Model::parse(&doc.write().unwrap()).unwrap();
    let root = again
        .geometry
        .iter()
        .find(|r| r.def_index.is_none())
        .unwrap();
    let v = root.mesh.vertices[0];
    assert!((v[0] - 1.5).abs() < 1e-9 && (v[1] - 2.5).abs() < 1e-9 && (v[2] - 3.5).abs() < 1e-9);
    assert_eq!(again.diagnostics, Vec::new());
}

#[test]
fn hiding_an_edge_changes_its_flags_only() {
    let bytes = corpus("2026/box.skp");
    let before = Document::open(&bytes).unwrap();
    let model = Model::parse(&bytes).unwrap();
    let root = model
        .geometry
        .iter()
        .find(|r| r.def_index.is_none())
        .unwrap();
    let pid = root.mesh.edges[0].pid;
    let mut doc = Document::open(&bytes).unwrap();
    doc.set_hidden(pid, true).unwrap();
    other_entries_identical(&before, &doc, "model.dat");
    let diff = changed_leaves(
        before.entry("model.dat").unwrap(),
        doc.entry("model.dat").unwrap(),
    );
    assert_eq!(diff.len(), 1, "{diff:?}");
    assert_eq!(diff[0].0.last(), Some(&0x07D3));
    let again = Model::parse(&doc.write().unwrap()).unwrap();
    let root = again
        .geometry
        .iter()
        .find(|r| r.def_index.is_none())
        .unwrap();
    assert!(
        root.mesh
            .edges
            .iter()
            .find(|e| e.pid == pid)
            .unwrap()
            .hidden
    );
}

#[test]
fn moving_an_instance_changes_its_transform_only() {
    let bytes = corpus("2026/box-component.skp");
    let before = Document::open(&bytes).unwrap();
    let model = Model::parse(&bytes).unwrap();
    let inst = &model.instances[0];
    let mut t = inst.transform;
    t[9] += 100.0;
    let mut doc = Document::open(&bytes).unwrap();
    doc.set_transform(inst.pid, t).unwrap();
    other_entries_identical(&before, &doc, "model.dat");
    let diff = changed_leaves(
        before.entry("model.dat").unwrap(),
        doc.entry("model.dat").unwrap(),
    );
    assert_eq!(diff.len(), 1, "{diff:?}");
    assert_eq!(diff[0].0.last(), Some(&0x1966));
    let again = Model::parse(&doc.write().unwrap()).unwrap();
    let moved = again.instances.iter().find(|i| i.pid == inst.pid).unwrap();
    assert!((moved.transform[9] - t[9]).abs() < 1e-9);
}

#[test]
fn renaming_a_definition_and_hiding_a_layer() {
    let bytes = corpus("2026/layers.skp");
    let before = Document::open(&bytes).unwrap();
    let mut doc = Document::open(&bytes).unwrap();
    doc.set_layer_visible("BigLayer", false).unwrap();
    let diff = changed_leaves(
        before.entry("model.dat").unwrap(),
        doc.entry("model.dat").unwrap(),
    );
    assert_eq!(diff.len(), 1, "{diff:?}");
    assert_eq!(diff[0].0.last(), Some(&0x3C8E));
    let again = Model::parse(&doc.write().unwrap()).unwrap();
    assert!(
        !again
            .layers
            .iter()
            .find(|l| l.name == "BigLayer")
            .unwrap()
            .visible
    );

    let bytes = corpus("2026/box-component.skp");
    let before = Document::open(&bytes).unwrap();
    let name = Model::parse(&bytes).unwrap().definitions[0].name.clone();
    let mut doc = Document::open(&bytes).unwrap();
    doc.rename_definition(&name, "Renamed").unwrap();
    let diff = changed_leaves(
        before.entry("model.dat").unwrap(),
        doc.entry("model.dat").unwrap(),
    );
    assert_eq!(diff.len(), 1, "{diff:?}");
    assert_eq!(diff[0].0.last(), Some(&0x157E));
    let again = Model::parse(&doc.write().unwrap()).unwrap();
    assert!(again.definitions.iter().any(|d| d.name == "Renamed"));
}

#[test]
fn recolouring_a_material_touches_its_document_only() {
    let bytes = corpus("2026/box-two-materials.skp");
    let before = Document::open(&bytes).unwrap();
    let model = Model::parse(&bytes).unwrap();
    let name = model
        .materials
        .iter()
        .find_map(|m| match m {
            skpwright::unstable::raw::Material::Solid { name, .. } if name != "Default" => {
                Some(name.clone())
            }
            _ => None,
        })
        .unwrap();
    let mut doc = Document::open(&bytes).unwrap();
    doc.set_material_color(&name, [10, 20, 30], 0.2).unwrap();
    assert!(before.entry("model.dat") == doc.entry("model.dat"));
    let changed: Vec<&str> = before
        .entry_names()
        .into_iter()
        .filter(|n| before.entry(n) != doc.entry(n))
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert!(changed[0].ends_with("/material.xml"));
    // §16.6: `trans` is the transparency, so 20% opacity writes 0.8.
    let xml = String::from_utf8_lossy(doc.entry(changed[0]).unwrap()).into_owned();
    assert!(
        xml.contains("trans=\"0.80000000000000004\" useTrans=\"1\""),
        "{xml}"
    );
    let again = Model::parse(&doc.write().unwrap()).unwrap();
    let m = again
        .materials
        .iter()
        .find(|m| matches!(m, skpwright::unstable::raw::Material::Solid { name: n, .. } if *n == name))
        .unwrap();
    match m {
        skpwright::unstable::raw::Material::Solid { rgba, opacity, .. } => {
            assert_eq!(&rgba[..3], &[10, 20, 30]);
            assert!((opacity - 0.2).abs() < 1e-9, "{opacity}");
        }
        _ => panic!(),
    }
}

#[test]
fn setting_the_camera() {
    let bytes = corpus("2026/box.skp");
    let mut doc = Document::open(&bytes).unwrap();
    let mut cam = Model::parse(&bytes).unwrap().camera.unwrap();
    cam.eye_m = [1.0, 2.0, 3.0];
    cam.fov_deg = 50.0;
    doc.set_camera(&cam).unwrap();
    let again = Model::parse(&doc.write().unwrap()).unwrap().camera.unwrap();
    assert!((again.eye_m[0] - 1.0).abs() < 1e-9 && (again.fov_deg - 50.0).abs() < 1e-9);
}

/// A camera read from the document and set back changes nothing: the
/// setter rewrites only the fields whose value differs.
#[test]
fn setting_the_camera_back_is_identity() {
    let bytes = corpus("2026/box.skp");
    let mut doc = Document::open(&bytes).unwrap();
    let cam = Model::parse(&bytes).unwrap().camera.unwrap();
    doc.set_camera(&cam).unwrap();
    assert!(doc.write().unwrap() == bytes);
    let mut cam2 = cam.clone();
    cam2.fov_deg += 1.0;
    doc.set_camera(&cam2).unwrap();
    let before = Document::open(&bytes).unwrap();
    let diff = changed_leaves(
        before.entry("model.dat").unwrap(),
        doc.entry("model.dat").unwrap(),
    );
    assert_eq!(diff.len(), 1, "{diff:?}");
    assert_eq!(diff[0].0.last(), Some(&0x34C4));
}
