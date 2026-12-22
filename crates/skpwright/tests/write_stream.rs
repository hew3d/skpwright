//! The 2017 document, tier 1 (`docs/WRITING.md`): a copy is identical,
//! and each in-place setter changes exactly the bytes of its field, reads
//! back on the continuous walk with zero desync, and shows the new value.

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::StreamDocument;

fn corpus(rel: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus")
            .join(rel),
    )
    .unwrap()
}

fn root_run(m: &Model) -> &skpwright::unstable::raw::GeometryRun {
    m.geometry.iter().find(|r| r.def_index.is_none()).unwrap()
}

/// The byte ranges that differ between two equal-length files.
fn changed_ranges(a: &[u8], b: &[u8]) -> Vec<(usize, usize)> {
    assert_eq!(a.len(), b.len(), "an edit changed the file length");
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if x != y {
            match out.last_mut() {
                Some((_, end)) if *end == i => *end = i + 1,
                _ => out.push((i, i + 1)),
            }
        }
    }
    out
}

fn clean(m: &Model) {
    assert!(
        m.diagnostics.iter().all(|d| !d.is_desync()),
        "desync after an edit: {:?}",
        m.diagnostics
    );
    assert!(
        m.diagnostics
            .iter()
            .any(|d| matches!(d, skpwright::Diagnostic::ContinuousWalk { .. })),
        "the edited file left the continuous walk"
    );
}

#[test]
fn every_2017_corpus_file_copies_identically() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("2017"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("skp"))
        .filter(|p| !p.to_string_lossy().contains('~'))
        .collect();
    files.push(root.join("third-party/theater-2017.skp"));
    files.sort();
    for p in files {
        let d = std::fs::read(&p).unwrap();
        let doc = StreamDocument::open(&d).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        assert!(doc.write() == d, "{}: copy differs", p.display());
    }
}

#[test]
fn moving_a_vertex_changes_24_bytes() {
    let d = corpus("2017/box.skp");
    let m = Model::parse(&d).unwrap();
    let pid = root_run(&m).mesh.vertex_pids[0];
    let mut doc = StreamDocument::open(&d).unwrap();
    doc.set_vertex(pid, [1.5, 2.5, 3.5]).unwrap();
    let out = doc.write();
    let ranges = changed_ranges(&d, &out);
    assert!(
        ranges.len() <= 3 && ranges.iter().all(|(s, e)| e - s <= 24),
        "{ranges:?}"
    );
    let span = ranges.last().unwrap().1 - ranges.first().unwrap().0;
    assert!(span <= 24, "{ranges:?}");
    let again = Model::parse(&out).unwrap();
    clean(&again);
    let r = root_run(&again);
    let i = r.mesh.vertex_pids.iter().position(|&p| p == pid).unwrap();
    let v = r.mesh.vertices[i];
    assert!((v[0] - 1.5).abs() < 1e-9 && (v[1] - 2.5).abs() < 1e-9 && (v[2] - 3.5).abs() < 1e-9);
}

#[test]
fn hiding_an_edge_changes_one_byte() {
    let d = corpus("2017/box.skp");
    let m = Model::parse(&d).unwrap();
    let pid = root_run(&m).mesh.edges[0].pid;
    let mut doc = StreamDocument::open(&d).unwrap();
    doc.set_hidden(pid, true).unwrap();
    let out = doc.write();
    assert_eq!(changed_ranges(&d, &out).len(), 1);
    assert_eq!(
        changed_ranges(&d, &out)[0].1 - changed_ranges(&d, &out)[0].0,
        1
    );
    let again = Model::parse(&out).unwrap();
    clean(&again);
    assert!(
        root_run(&again)
            .mesh
            .edges
            .iter()
            .find(|e| e.pid == pid)
            .unwrap()
            .hidden
    );
}

#[test]
fn moving_an_instance_changes_its_transform() {
    let d = corpus("2017/box-component.skp");
    let m = Model::parse(&d).unwrap();
    let inst = &m.instances[0];
    let mut t = inst.transform;
    t[9] += 100.0;
    let mut doc = StreamDocument::open(&d).unwrap();
    doc.set_transform(inst.pid, t).unwrap();
    let out = doc.write();
    let ranges = changed_ranges(&d, &out);
    let span = ranges.last().unwrap().1 - ranges.first().unwrap().0;
    assert!(span <= 104, "{ranges:?}");
    let again = Model::parse(&out).unwrap();
    clean(&again);
    let moved = again.instances.iter().find(|i| i.pid == inst.pid).unwrap();
    assert!((moved.transform[9] - t[9]).abs() < 1e-9);
}

#[test]
fn recolouring_a_material_changes_its_record() {
    let d = corpus("2017/box-two-materials.skp");
    let m = Model::parse(&d).unwrap();
    let name = m
        .materials
        .iter()
        .find_map(|x| match x {
            skpwright::unstable::raw::Material::Solid { name, .. } if name != "Default" => {
                Some(name.clone())
            }
            _ => None,
        })
        .unwrap();
    let mut doc = StreamDocument::open(&d).unwrap();
    doc.set_material_color(&name, [10, 20, 30], 0.2).unwrap();
    let out = doc.write();
    let ranges = changed_ranges(&d, &out);
    let span = ranges.last().unwrap().1 - ranges.first().unwrap().0;
    assert!(span <= 25, "{ranges:?}");
    // §8.1: the record stores the transparency, and the colour's alpha
    // byte the opacity: 20% opacity is 0.8 and 51.
    let at = ranges.first().unwrap().0;
    let site = &out[at..at + 25];
    assert!(site.starts_with(&[10, 20, 30, 51]), "{site:?}");
    assert_eq!(&site[16..24], &0.8f64.to_le_bytes());
    assert_eq!(site[24], 1);
    let again = Model::parse(&out).unwrap();
    clean(&again);
    let mat = again
        .materials
        .iter()
        .find(|x| matches!(x, skpwright::unstable::raw::Material::Solid { name: n, .. } if *n == name))
        .unwrap();
    match mat {
        skpwright::unstable::raw::Material::Solid { rgba, opacity, .. } => {
            assert_eq!(&rgba[..3], &[10, 20, 30]);
            assert!((opacity - 0.2).abs() < 1e-9, "{opacity}");
        }
        _ => panic!(),
    }
}

/// An edited 2017 file still converts: the 2026 file written from it
/// carries the edit.
#[test]
fn an_edited_2017_file_converts_to_2026() {
    let d = corpus("2017/box.skp");
    let m = Model::parse(&d).unwrap();
    let pid = root_run(&m).mesh.vertex_pids[0];
    let mut doc = StreamDocument::open(&d).unwrap();
    doc.set_vertex(pid, [9.0, 9.0, 9.0]).unwrap();
    let converted = skpwright::unstable::ArchiveDocument::from_model(&doc.model().unwrap())
        .unwrap()
        .write()
        .unwrap();
    let again = Model::parse(&converted).unwrap();
    assert_eq!(again.diagnostics, Vec::new());
    let r = root_run(&again);
    assert!(r
        .mesh
        .vertices
        .iter()
        .any(|v| (v[0] - 9.0).abs() < 1e-6 && (v[2] - 9.0).abs() < 1e-6));
}

/// A 2017 file can reuse a persistent id inside definitions; such an id
/// names more than one entity and is refused rather than guessed.
#[test]
fn a_reused_id_is_refused() {
    let d = corpus("2017/house.skp");
    let m = Model::parse(&d).unwrap();
    let mut seen = std::collections::HashMap::new();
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
    let mut doc = StreamDocument::open(&d).unwrap();
    let err = doc
        .set_vertex(pid, [0.0, 0.0, 0.0])
        .err()
        .unwrap()
        .to_string();
    assert!(err.contains("more than one entity"), "{err}");
    assert!(doc.write() == d);
}
