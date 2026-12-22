//! Scene records are found by structure — the CViewPage tag and
//! preamble, name, description, properties-saved flags, then the first
//! saved property (SKP_FORMAT §10.10) — not by a fixed flags value.
//! scene-properties.skp holds a scene with a description and its
//! hidden-geometry property cleared (flags 0x0FEF); scene-no-camera.skp
//! a scene that saves no camera (flags 0x7E).

mod written;

use std::path::PathBuf;

use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget, Build};
use skpwright::Release;
use written::{all_below, env, root};

fn model(rel: &str) -> skpwright::unstable::raw::RawModel {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../../corpus");
    p.push(rel);
    skpwright::unstable::raw::RawModel::parse(&std::fs::read(p).unwrap()).unwrap()
}

/// `2017/<name>` and, when the corpus holds it, the file's 2026 twin.
fn twins(name: &str) -> Vec<String> {
    let mut out = vec![format!("2017/{name}")];
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../../corpus/2026");
    p.push(name);
    if p.exists() {
        out.push(format!("2026/{name}"));
    }
    out
}

fn names(m: &skpwright::unstable::raw::RawModel) -> Vec<String> {
    m.scenes.iter().map(|s| s.name.clone()).collect()
}

#[test]
fn a_scene_with_a_description_and_cleared_properties_is_found() {
    for rel in twins("scene-properties.skp") {
        assert_eq!(names(&model(&rel)), ["Scene 1"], "{rel}");
    }
}

#[test]
fn a_scene_without_a_saved_camera_is_found() {
    // flags 0x7E: the record goes straight from the flags to the
    // rendering options, with no CCamera (SKP_FORMAT §10.10).
    for rel in twins("scene-no-camera.skp") {
        assert_eq!(names(&model(&rel)), ["Scene 1"], "{rel}");
    }
}

#[test]
fn every_scene_of_a_multi_scene_file_is_found() {
    for name in ["two-scenes.skp", "feature-pack.skp", "house-plus.skp"] {
        for rel in twins(name) {
            assert_eq!(names(&model(&rel)), ["Scene 1", "Scene 2"], "{rel}");
        }
    }
}

#[test]
fn files_without_scenes_report_none() {
    for rel in [
        "2017/box.skp",
        "2026/box.skp",
        "2017/house.skp",
        "2026/house.skp",
        "third-party/theater-2017.skp",
        "third-party/theater-2026.skp",
    ] {
        assert!(model(rel).scenes.is_empty(), "{rel}");
    }
}

#[test]
fn a_scene_behind_an_escalated_class_reference_is_found() {
    // Past slot 0x7FFF a class reference becomes `7F FF` + u32 with the
    // high bit set (§11). Rewrite Scene 2's plain reference that way.
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../../corpus/2017/two-scenes.skp");
    let d = std::fs::read(p).unwrap();
    let name: Vec<u8> = "Scene 2"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut pat = vec![0, 0, 0, 0xff, 0xfe, 0xff, 7];
    pat.extend(name);
    let at = d.windows(pat.len()).position(|w| w == pat).unwrap();
    let tag = u16::from_le_bytes([d[at - 2], d[at - 1]]);
    assert_ne!(tag & 0x8000, 0);
    let mut big = d[..at - 2].to_vec();
    big.extend([0xff, 0x7f]);
    big.extend((0x8000_0000 | u32::from(tag & 0x7fff)).to_le_bytes());
    big.extend(&d[at..]);
    let m = skpwright::unstable::raw::RawModel::parse(&big).unwrap();
    assert_eq!(names(&m), ["Scene 1", "Scene 2"]);
}

#[test]
fn a_section_plane_reads_to_its_exact_extent() {
    // section-plane.skp: the plane is the last root element; with the exact
    // extent (no trailing u32) the root list still closes and the plane is
    // the authored horizontal cut at 0.5 m, in the root's frame.
    for rel in twins("section-plane.skp") {
        let m = model(&rel);
        let root = m.geometry.iter().find(|r| r.def_index.is_none()).unwrap();
        assert_eq!(root.sections.len(), 1, "{rel}");
        let [a, b, c, d] = root.sections[0].plane;
        assert!(a.abs() < 1e-12 && b.abs() < 1e-12 && (c.abs() - 1.0).abs() < 1e-12);
        assert!(
            (d.abs() - 0.5 * skpwright::unstable::INCH).abs() < 1e-6,
            "{rel}: offset {d}"
        );
        assert!(
            !m.diagnostics.iter().any(|d| d.is_desync()),
            "{rel}: clean read"
        );
    }
}

#[test]
fn house_plus_scenes_name_hidden_entities_and_an_active_section_plane_by_pid() {
    for rel in twins("house-plus.skp") {
        let m = model(&rel);
        assert_eq!(m.scenes.len(), 2);
        let s1 = &m.scenes[0];
        assert_eq!(s1.hidden_entities.len(), 2);
        assert_eq!(
            s1.active_section_planes.len(),
            1,
            "Scene 1 has an active section cut"
        );
        // The active plane is one the geometry walk placed (root list or a
        // definition), found by persistent id, with a unit normal.
        let sp = m
            .geometry
            .iter()
            .flat_map(|r| r.sections.iter())
            .find(|p| p.pid == s1.active_section_planes[0])
            .expect("the scene's section plane is a walked CSectionPlane");
        let [a, b, c, _] = sp.plane;
        assert!(((a * a + b * b + c * c).sqrt() - 1.0).abs() < 1e-9);
        let s2 = &m.scenes[1];
        assert_eq!(s2.hidden_entities.len(), 2);
        assert!(s2.active_section_planes.is_empty());
        // Both scenes hide the same two entities, which are not placed
        // instances (hidden faces or annotations).
        assert_eq!(s1.hidden_entities, s2.hidden_entities);
        assert!(
            !m.instances
                .iter()
                .any(|i| s1.hidden_entities.contains(&i.pid)),
            "the hidden entities are not placed instances"
        );
    }
}

/// A file with scenes and no selected one is written to the stream
/// container with none selected; a selected scene stays selected.
#[test]
fn a_stream_write_selects_no_scene_where_none_is_selected() {
    let mut selected = Vec::new();
    for file in ["3/match-photo.skp", "3/annotation-order.skp"] {
        let m = model(file);
        assert!(!m.scenes.is_empty(), "{file}: scenes");
        assert_eq!(m.selected_scene, None, "{file}: none selected");
        for release in skpwright::Release::STREAM {
            let written = |m: &skpwright::unstable::raw::RawModel| {
                let bytes = skpwright::unstable::StreamDocument::from_model(m, release)
                    .unwrap_or_else(|e| panic!("{file}, {release:?}: {e}"))
                    .write();
                skpwright::unstable::raw::RawModel::parse(&bytes).unwrap()
            };
            let back = written(&m);
            assert_eq!(names(&back), names(&m), "{file}, {release:?}");
            if back.selected_scene.is_some() {
                selected.push(format!("{file} {release:?}: {:?}", back.selected_scene));
            }
            // Releases 4 on hold the selection: the first stays selected.
            if release >= skpwright::Release::R4 {
                let mut chosen = m.clone();
                chosen.selected_scene = Some(0);
                assert_eq!(
                    written(&chosen).selected_scene,
                    Some(0),
                    "{file}, {release:?}"
                );
            }
        }
    }
    assert!(selected.is_empty(), "a scene was selected: {selected:#?}");
}

/// The 2026 container leaves the selected-scene record (`0x6d62`) out of a
/// file with no selected scene, as a SketchUp web-app save of
/// `3/match-photo.skp` does; a selected scene is named by it.
#[test]
fn an_archive_write_selects_no_scene_where_none_is_selected() {
    let mut wrong = Vec::new();
    for file in [
        "3/match-photo.skp",
        "3/annotation-order.skp",
        "2017/two-scenes.skp",
    ] {
        let mut m = model(file);
        assert!(!m.scenes.is_empty(), "{file}: scenes");
        m.selected_scene = None;
        let mut targets = vec![ArchiveTarget::ByContent];
        targets.extend(
            [
                Release::R2021,
                Release::R2022,
                Release::R2023,
                Release::R2024,
                Release::R2025,
                Release::R2026,
                Release::R2027,
            ]
            .map(ArchiveTarget::Release),
        );
        let records = |bytes: &[u8]| all_below(&root(bytes), 0x6D62).len();
        let mut outputs = vec![(
            "Document::from_model".to_string(),
            Document::from_model(&m).unwrap().write().unwrap(),
        )];
        for target in targets {
            let (bytes, _) = m
                .to_archive_with(target, env())
                .unwrap_or_else(|e| panic!("{file}, {target:?}: {e}"));
            outputs.push((format!("{target:?}"), bytes));
        }
        for (what, bytes) in outputs {
            let back = skpwright::unstable::raw::RawModel::parse(&bytes).unwrap();
            assert_eq!(names(&back), names(&m), "{file}, {what}");
            if records(&bytes) != 0 || back.selected_scene.is_some() {
                wrong.push(format!(
                    "{file} {what}: {} records, {:?}",
                    records(&bytes),
                    back.selected_scene
                ));
            }
            // A rewrite of what was read selects none either.
            if let Some(build) = Build::of_model(&back) {
                if back.selected_scene.is_none() {
                    let (again, _) = back
                        .to_archive_with(ArchiveTarget::Build(build), env())
                        .unwrap();
                    assert_eq!(records(&again), 0, "{file}, {what}, again");
                }
            }
        }
        let mut chosen = m.clone();
        chosen.selected_scene = Some(0);
        let bytes = Document::from_model(&chosen).unwrap().write().unwrap();
        assert_eq!(records(&bytes), 1, "{file}: chosen");
        let back = skpwright::unstable::raw::RawModel::parse(&bytes).unwrap();
        assert_eq!(back.selected_scene, Some(0), "{file}: chosen");
    }
    assert!(wrong.is_empty(), "a scene was selected: {wrong:#?}");
}
