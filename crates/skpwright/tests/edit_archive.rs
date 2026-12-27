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

/// The setter stores the inches the camera holds, as the model writer
/// does, also where they differ from the stored ones in the last bits.
#[test]
fn setting_the_camera_stores_the_inches_it_holds() {
    let bytes = corpus("2026/box.skp");
    // Neither length comes back from its meters.
    let x = 5.67_f64;
    let y = f64::from_bits(x.to_bits() + 1);
    let mut doc = Document::open(&bytes).unwrap();
    let mut cam = Model::parse(&bytes).unwrap().camera.unwrap();
    for inches in [x, y] {
        cam.set_eye_in([inches, 1.0, 2.0]);
        cam.set_target_in([0.0, inches, 0.0]);
        cam.set_parallel_height_in(inches);
        doc.set_camera(&cam).unwrap();
        let data = doc.entry("model.dat").unwrap();
        let count = |v: [f64; 1]| {
            let want = v[0].to_le_bytes();
            data.windows(8).filter(|w| *w == want).count()
        };
        assert_eq!(count([inches]), 3, "{inches:?}");
    }
}

/// A material whose document states no color takes the one set.
#[test]
fn a_material_without_color_attributes_takes_a_color() {
    let bytes = corpus("2026/box.skp");
    let mut doc = Document::open(&bytes).unwrap();
    let entry = doc
        .entry_names()
        .into_iter()
        .find(|n| n.starts_with("materials/") && n.ends_with("/material.xml"))
        .unwrap()
        .to_string();
    let mut xml = String::from_utf8(doc.entry(&entry).unwrap().to_vec()).unwrap();
    let held = xml.split(" name=\"").nth(1).unwrap();
    let name = held[..held.find('"').unwrap()].to_string();
    for attr in ["colorRed", "colorGreen", "colorBlue", "trans", "useTrans"] {
        let key = format!(" {attr}=\"");
        let start = xml.find(&key).unwrap();
        let end = start + key.len() + xml[start + key.len()..].find('"').unwrap() + 1;
        xml.replace_range(start..end, "");
    }
    doc.set_entry(&entry, xml.into_bytes());
    doc.set_material_color(&name, [1, 2, 3], 0.25).unwrap();
    // The document written finds its material again, open and reopened.
    doc.set_material_color(&name, [4, 5, 6], 0.75).unwrap();
    let mut doc = Document::open(&doc.write().unwrap()).unwrap();
    doc.set_material_color(&name, [10, 20, 30], 0.5).unwrap();
    let again = Model::parse(&doc.write().unwrap()).unwrap();
    let got = again.materials.iter().find_map(|m| match m {
        skpwright::unstable::raw::Material::Solid {
            name: n,
            rgba,
            opacity,
            ..
        } if *n == name => Some(([rgba[0], rgba[1], rgba[2]], *opacity)),
        _ => None,
    });
    let (rgb, opacity) = got.expect("the solid material");
    assert_eq!(rgb, [10, 20, 30]);
    assert!((opacity - 0.5).abs() < 1e-9, "{opacity}");
}

/// Where the value of the one record `tag` of `dat` naming one of `ids`
/// is.
fn one_naming(dat: &[u8], tag: u16, ids: &[u32]) -> std::ops::Range<usize> {
    let mut at = dat.windows(2).enumerate().filter_map(|(i, w)| {
        let len = u32::from_le_bytes(dat.get(i + 2..i + 6)?.try_into().ok()?) as usize;
        let at =
            (w == tag.to_le_bytes() && (1..=4).contains(&len)).then_some(i + 6..i + 6 + len)?;
        ids.contains(&id_of(dat.get(at.clone())?)).then_some(at)
    });
    let found = at.next().expect("the record");
    assert!(at.next().is_none(), "{tag:#06x} twice");
    found
}

/// A record's value as an id.
fn id_of(value: &[u8]) -> u32 {
    let mut id = [0; 4];
    id[..value.len()].copy_from_slice(value);
    u32::from_le_bytes(id)
}

/// The ends a 2021+ file names for a curve are written back as read while
/// the curve is as read, those the getter would reject too.
#[test]
fn the_ends_of_an_unedited_curve_are_written_as_read() {
    let bytes = corpus("2026/arc.skp");
    let model = Model::parse(&bytes).unwrap();
    let root = (model.geometry.iter()).find(|r| r.def_index.is_none());
    let edges: Vec<_> = (root.unwrap().mesh.edges.iter())
        .filter(|e| e.curve.is_some())
        .collect();
    let ids: Vec<u32> = edges.iter().map(|e| e.pid).collect();
    let shared = |v: u32| edges.iter().filter(|e| e.v0 == v || e.v1 == v).count() > 1;
    let inner = |v0, v1| shared(v0) && shared(v1);
    let mut ends = edges.iter().filter(|e| !inner(e.v0, e.v1)).map(|e| e.pid);
    let (a, z) = (ends.next().unwrap(), ends.next().unwrap());
    let mid = edges.iter().find(|e| inner(e.v0, e.v1)).unwrap().pid;
    let named = |dat: &[u8]| [0x4A3B, 0x4A3C].map(|tag| id_of(&dat[one_naming(dat, tag, &ids)]));
    // A first edge inside the open chain, a last one there, and one edge
    // named twice.
    for pair in [[mid, z], [a, mid], [a, a]] {
        let mut doc = Document::open(&bytes).unwrap();
        let mut dat = doc.entry("model.dat").unwrap().to_vec();
        for (tag, pid) in [0x4A3B, 0x4A3C].into_iter().zip(pair) {
            let at = one_naming(&dat, tag, &ids);
            let width = at.len();
            dat[at].copy_from_slice(&pid.to_le_bytes()[..width]);
        }
        doc.set_entry("model.dat", dat);
        let written = skpwright::Model::parse(&doc.write().unwrap())
            .unwrap()
            .to_bytes(&skpwright::WriteOptions::new())
            .unwrap()
            .bytes;
        let written = Document::open(&written).unwrap();
        assert_eq!(named(written.entry("model.dat").unwrap()), pair);
    }
}
