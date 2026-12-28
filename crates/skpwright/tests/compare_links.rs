//! The comparison of two models takes a layer or material link by what it
//! points to. Its slot is a number of the file's own store map, so two
//! files of one content can differ in it.
#![cfg(feature = "unstable")]

mod common;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering::Relaxed;

use skpwright::unstable::raw::{Material, RawModel};
use skpwright::{Color, Entities, Model, Release, WriteEnv, WriteOptions};

fn accepted(x: &RawModel, y: &RawModel, saved: bool) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        common::compare_models(x, y, "links", saved, [Vec::new(), Vec::new()])
    }))
    .is_ok()
}

#[test]
fn a_link_is_compared_by_its_target_and_not_by_its_slot() {
    common::SAME_GUID_ALLOWED.store(true, Relaxed);
    let mut m = Model::new();
    m.add_layer("walls").unwrap();
    let grey = Color {
        r: 128,
        g: 128,
        b: 128,
        a: 255,
    };
    m.add_material("grey", grey).unwrap();
    for release in [Release::R2017, Release::LATEST] {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(0, 0));
        let bytes = m.to_bytes(&options).unwrap().bytes;
        let x = RawModel::parse(&bytes).unwrap();

        // Every slot but that of the default layer moved, in link order too.
        let mut moved = RawModel::parse(&bytes).unwrap();
        for links in [&mut moved.layer_links, &mut moved.material_links] {
            for link in links.iter_mut().filter(|l| l.0 != 0) {
                link.0 = 1000 - link.0;
            }
            links.reverse();
        }
        assert_ne!(x.material_links[0].0, moved.material_links[0].0, "premise");
        assert!(accepted(&x, &moved, true), "{release:?}: moved slots");

        let mut lost = RawModel::parse(&bytes).unwrap();
        lost.layer_links.pop().unwrap();
        assert!(!accepted(&x, &lost, true), "{release:?}: a layer link lost");

        let mut dangling = RawModel::parse(&bytes).unwrap();
        dangling.material_links[0].1 = dangling.materials.len();
        assert!(!accepted(&x, &dangling, true), "{release:?}: no target");
    }
}

/// Two faces, one on each of two layers and two materials, all four of
/// their own look. The layers share a name, and so do the materials.
fn same_names() -> RawModel {
    let mut m = Model::new();
    let near = Color {
        r: 200,
        g: 0,
        b: 0,
        a: 255,
    };
    let far = Color { r: 0, ..near };
    m.add_layer("near").unwrap();
    m.add_layer("far").unwrap();
    m.add_material("near", near).unwrap();
    m.add_material("far", far).unwrap();
    for z in [0.0, 1.0] {
        let ring = [[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z]];
        m.add_face(Entities::Root, &ring, &[]).unwrap();
    }
    let options = WriteOptions::new().env(WriteEnv::new(0, 0));
    let mut raw = RawModel::parse(&m.to_bytes(&options).unwrap().bytes).unwrap();

    let slot = |links: &[(u16, usize)], i: usize| links.iter().find(|l| l.1 == i).unwrap().0;
    let listed = |n: usize| [n - 2, n - 1];
    let layers = listed(raw.layers.len()).map(|i| slot(&raw.layer_links, i));
    let materials = listed(raw.materials.len()).map(|i| slot(&raw.material_links, i));
    let mut n = 0;
    for face in raw.geometry.iter_mut().flat_map(|r| &mut r.mesh.faces) {
        face.layer = layers[n];
        face.front_material = Some(materials[n]);
        n += 1;
    }
    assert_eq!(n, 2, "premise");

    let hidden = raw.layers.len() - 1;
    raw.layers[hidden - 1].name = "twin".into();
    raw.layers[hidden].name = "twin".into();
    raw.layers[hidden].visible = false;
    for material in &mut raw.materials {
        if let Material::Solid { name, .. } = material {
            if name == "near" || name == "far" {
                *name = "twin".into();
            }
        }
    }
    raw
}

/// The slots of the last two entries of a list, exchanged.
fn exchanged(links: &mut [(u16, usize)], len: usize) {
    for link in links {
        if link.1 == len - 1 {
            link.1 = len - 2;
        } else if link.1 == len - 2 {
            link.1 = len - 1;
        }
    }
}

#[test]
fn links_to_targets_of_one_name_keep_their_pairing() {
    common::SAME_GUID_ALLOWED.store(true, Relaxed);
    let x = same_names();
    for saved in [false, true] {
        assert!(accepted(&x, &x.clone(), saved), "itself");

        let mut y = x.clone();
        let len = y.layers.len();
        exchanged(&mut y.layer_links, len);
        assert!(!accepted(&x, &y, saved), "layers exchanged, {saved}");

        let mut y = x.clone();
        let len = y.materials.len();
        exchanged(&mut y.material_links, len);
        assert!(!accepted(&x, &y, saved), "materials exchanged, {saved}");

        // The slots alone moved: the same content.
        let mut y = x.clone();
        for r in &mut y.geometry {
            for face in &mut r.mesh.faces {
                face.layer = 1000 - face.layer;
                face.front_material = face.front_material.map(|s| 1000 - s);
            }
        }
        for link in y.layer_links.iter_mut().chain(&mut y.material_links) {
            if link.0 != 0 {
                link.0 = 1000 - link.0;
            }
        }
        assert!(accepted(&x, &y, saved), "moved slots, {saved}");
    }
}
