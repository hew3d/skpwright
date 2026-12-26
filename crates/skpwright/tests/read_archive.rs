//! Post-2017 acceptance: every SketchUp 2026 save in the corpus reads to a
//! model EQUIVALENT to its decoded 2017 original, through the public API
//! alone. corpus/2026/X.skp is the SketchUp web app's conversion of
//! corpus/2017/X.skp (theater likewise), so the 2017 reader — itself
//! validated against COLLADA — is the oracle for every value.
//!
//! Persistent ids mostly survive the conversion but are renumbered where a
//! 2017 file held duplicates, and a few definition GUIDs are regenerated, so
//! comparisons are by content: vertex rings, endpoints, names, matrices.

mod common;

use std::collections::BTreeMap;

use common::*;
use skpwright::unstable::raw::{Material, RawModel as Model};

#[test]
fn every_2026_file_reads_equivalent_to_its_2017_original() {
    for (old, new) in common::pairs() {
        common::assert_equivalent_geometry(&common::model(&old), &common::model(&new), &new, true);
    }
}

/// A textured material's image bytes are the 2017 file's embedded bytes,
/// byte for byte (the conversion stores them as ordinary archive files).
#[test]
fn texture_images_are_byte_identical() {
    for (old, new) in pairs() {
        let (old, new) = (old.as_str(), new.as_str());
        let (a, b) = (model(old), model(new));
        let imgs = |m: &Model| -> BTreeMap<String, Vec<u8>> {
            m.materials
                .iter()
                .filter_map(|x| match x {
                    Material::Textured {
                        name,
                        image_bytes: Some(b),
                        ..
                    } => Some((name.clone(), b.clone())),
                    _ => None,
                })
                .collect()
        };
        let (ia, ib) = (imgs(&a), imgs(&b));
        assert_eq!(
            ia.keys().collect::<Vec<_>>(),
            ib.keys().collect::<Vec<_>>(),
            "{new}"
        );
        for (k, v) in &ia {
            assert!(ib[k] == *v, "{new}: {k} image bytes differ");
        }
    }
}

/// The feature-pack's annotations surface as counts in the root run, like
/// the 2017 reader's.
#[test]
fn feature_pack_annotations() {
    let m = model("2026/feature-pack.skp");
    let t = &m.geometry.last().unwrap().topology;
    assert_eq!(
        (
            t.construction_points,
            t.section_planes,
            t.texts,
            t.dimensions,
            t.images_placed
        ),
        (1, 1, 2, 1, 1)
    );
    assert_eq!(m.guides.len(), 1);
    assert_eq!(m.guides[0].direction, [1.0, 0.0, 0.0]);
}

#[test]
fn every_2026_file_reads_the_same_settings_as_its_2017_original() {
    common::CONVERTED_BY_SKETCHUP.store(true, std::sync::atomic::Ordering::Relaxed);
    for (old, new) in common::pairs() {
        common::assert_equivalent_settings(&common::model(&old), &common::model(&new), &new, true);
    }
}

/// The container-level active section plane: a 2026 file names the plane
/// cutting each entity list (§16.4 `0x1394`); a 2017 file names the root
/// list's in the root tail (§4l). section-plane-deactivated.skp is the
/// minimal pair for the 2017 marker: two planes whose records are
/// identical, the second active.
#[test]
fn the_active_section_plane_is_read_from_both_containers() {
    for stem in ["section-plane", "feature-pack", "house-plus"] {
        for (dir, m) in [
            ("2017", model(&format!("2017/{stem}.skp"))),
            ("2026", model(&format!("2026/{stem}.skp"))),
        ] {
            let root = m
                .geometry
                .iter()
                .find(|r| r.def_index.is_none())
                .unwrap_or_else(|| panic!("{dir}/{stem}: a root run"));
            assert_eq!(
                root.sections.len(),
                1,
                "{dir}/{stem}: one plane at the root"
            );
            assert_eq!(
                root.active_section,
                Some(root.sections[0].pid),
                "{dir}/{stem}: the root's active plane is its one plane"
            );
        }
    }
    let m = model("2017/section-plane-deactivated.skp");
    let root = m.geometry.iter().find(|r| r.def_index.is_none()).unwrap();
    assert_eq!(root.sections.len(), 2, "two planes at the root");
    assert_eq!(
        root.sections[0].pid, 4795,
        "the original plane keeps its id"
    );
    assert_eq!(
        root.active_section,
        Some(root.sections[1].pid),
        "the newer plane is the active one"
    );
    assert!(
        !root.sections[0].hidden && !root.sections[1].hidden,
        "deactivated is not hidden"
    );
    for stem in ["2026/box", "2017/box", "2017/two-scenes"] {
        let m = model(&format!("{stem}.skp"));
        assert!(
            m.geometry.iter().all(|r| r.active_section.is_none()),
            "{stem}: no plane"
        );
    }
}

/// Curves, guide points and definition kinds read the same on both
/// containers: every arc's frame (center, normal, axes, radius, angles),
/// every plain curve's member count, which edges belong to which curve,
/// every guide point, and every definition's kind.
#[test]
fn curves_guide_points_and_kinds_read_equivalent() {
    for (old, new) in common::pairs() {
        common::assert_equivalent_curves(&common::model(&old), &common::model(&new), &new, true);
    }
}

/// A style of older origin holds its colors as variant type 5 (§16.14).
#[test]
fn type_5_colours_of_a_style_are_read() {
    let m = skpwright::unstable::raw::RawModel::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../corpus/2021/Clip2040_v1.skp"
    ))
    .unwrap();
    let settings = &m.styles[m.active_style.unwrap()].settings;
    // Item 2003, `-4476252`.
    assert_eq!(settings.back_color, [164, 178, 187, 255]);
}
