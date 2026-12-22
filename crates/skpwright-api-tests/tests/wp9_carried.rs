//! Values the model has no field for follow their owner. They have no
//! accessor, so the stable tier observes them in the written bytes: a
//! change that is undone leaves the file as the untouched model writes
//! it, and a removal elsewhere leaves every survivor as it was. The raw
//! specs compare the carried values themselves.

use std::collections::BTreeMap;
use std::path::PathBuf;

use skpwright::{
    Color, DefinitionKind, Entities, Model, Release, RenderingOptions, Transform, WriteEnv,
    WriteOptions,
};

const FILES: [&str; 8] = [
    "2017/feature-pack.skp",
    "2021/battery_door.skp",
    "2022/Outlet_Lock.skp",
    "2023/openskptestcube_1_2023.skp",
    "2024/test_export.skp",
    "2025/genuine_scenes_2025.skp",
    "2025/material_folder_names_2025.skp",
    "third-party/theater-2026.skp",
];

fn read(rel: &str) -> Model {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    Model::read(path).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn options(release: Release) -> WriteOptions {
    WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
}

/// The file at the model's own release.
fn write(m: &Model, release: Release, rel: &str) -> Vec<u8> {
    m.to_bytes(&options(release))
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
        .bytes
}

fn assert_unchanged_after(change: impl Fn(&mut Model)) {
    for rel in FILES {
        let original = read(rel);
        let release = original.release().unwrap();
        let want = write(&original, release, rel);
        let mut m = original.clone();
        change(&mut m);
        assert!(write(&m, release, rel) == want, "{rel}: the file changed");
    }
}

#[test]
fn a_material_added_and_removed_leaves_the_file_as_it_was() {
    assert_unchanged_after(|m| {
        let a = m
            .add_material("zz-temp-a", Color::new(1, 2, 3, 255))
            .unwrap();
        let b = m
            .add_material("zz-temp-b", Color::new(1, 2, 3, 255))
            .unwrap();
        m.remove_material(a).unwrap();
        m.remove_material(b).unwrap();
    });
}

#[test]
fn a_layer_added_and_removed_leaves_the_file_as_it_was() {
    assert_unchanged_after(|m| {
        let a = m.add_layer("zz-temp-a").unwrap();
        let b = m.add_layer("zz-temp-b").unwrap();
        m.remove_layer(a).unwrap();
        m.remove_layer(b).unwrap();
    });
}

#[test]
fn a_definition_added_and_removed_leaves_the_file_as_it_was() {
    assert_unchanged_after(|m| {
        let d = m
            .add_definition("zz-temp", DefinitionKind::Component)
            .unwrap();
        m.add_instance(Entities::Root, d, Transform::IDENTITY)
            .unwrap();
        m.remove_definition(d).unwrap();
    });
}

#[test]
fn a_scene_and_a_style_added_and_removed_leave_the_file_as_it_was() {
    assert_unchanged_after(|m| {
        let scene = m.add_scene("zz-temp").unwrap();
        let style = m
            .add_style("zz-temp", RenderingOptions::sketchup_default())
            .unwrap();
        m.scene_mut(scene).unwrap().set_style(Some(style)).unwrap();
        m.remove_scene(scene).unwrap();
        m.remove_style(style).unwrap();
    });
}

/// What the accessors say of every named entity, by name.
fn survivors(m: &Model) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for id in m.materials() {
        let r = m.material(id).unwrap();
        let texture = r
            .texture()
            .map(|t| (t.file_name().to_string(), t.size(), t.image().len()));
        out.insert(
            format!("material {}", r.name()),
            format!("{:?} {} {texture:?}", r.color(), r.opacity()),
        );
    }
    for id in m.layers() {
        let r = m.layer(id).unwrap();
        out.insert(
            format!("layer {}", r.name()),
            format!("{:?} {}", r.color(), r.visible()),
        );
    }
    for id in m.definitions() {
        let r = m.definition(id).unwrap();
        out.insert(
            format!("definition {}", r.name()),
            format!(
                "{} {:?} {:?}",
                r.guid(),
                r.thumbnail().map(<[u8]>::len),
                r.thumbnail_camera()
            ),
        );
    }
    for id in m.scenes() {
        let r = m.scene(id).unwrap();
        out.insert(
            format!("scene {}", r.name()),
            format!("{:?} {:?}", r.camera(), r.thumbnail().map(<[u8]>::len)),
        );
    }
    out
}

#[test]
fn survivors_of_removals_read_back_as_from_the_untouched_write() {
    for rel in FILES {
        let original = read(rel);
        let release = original.release().unwrap();
        let untouched = Model::parse(&write(&original, release, rel)).unwrap();
        let want = survivors(&untouched);

        let mut m = original.clone();
        let mut removed = Vec::new();
        // the first of each kind, so that later positions shift
        let first = m.materials().next();
        if let Some(id) = first {
            removed.push(format!("material {}", m.material(id).unwrap().name()));
            m.remove_material(id).unwrap();
        }
        let layer = m.layers().find(|&l| l != m.default_layer());
        if let Some(id) = layer {
            removed.push(format!("layer {}", m.layer(id).unwrap().name()));
            m.remove_layer(id).unwrap();
        }
        let definition = m.definitions().next();
        if let Some(id) = definition {
            removed.push(format!("definition {}", m.definition(id).unwrap().name()));
            m.remove_definition(id).unwrap();
        }
        let first = m.scenes().next();
        if let Some(id) = first {
            removed.push(format!("scene {}", m.scene(id).unwrap().name()));
            m.remove_scene(id).unwrap();
        }
        let got = survivors(&Model::parse(&write(&m, release, rel)).unwrap());
        for (name, value) in &got {
            assert_eq!(want.get(name), Some(value), "{rel}: {name}");
        }
        for name in want.keys().filter(|n| !got.contains_key(*n)) {
            // only what was asked for may be gone
            assert!(removed.contains(name), "{rel}: {name} is gone");
        }
    }
}
