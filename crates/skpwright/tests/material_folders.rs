//! The folder of each material document, `materials/<folder>/`, whose name
//! the material record holds as `0x32cc` (spec §16.6).
//!
//! `corpus/2025/material_folder_names_2025.skp` holds, by material name:
//! `a/b` in `a_b`, `a_b` in `a_b_1`, `a:b` in `b_1`, `a*b` in `a_b_2`,
//! `a?b` in `a_b_3`, `.` in `.` and 200 `x` in 58; the layer documents of
//! the same layer names lie in `Layer_a_b`, `Layer_a_b_1` to `Layer_a_b_4`.
//! A folder is written as read while its owner's name is as read; any other
//! is derived from the name, after every folder held. What reading keeps of
//! a whole file is the oracle of `material_losses.rs`.
#![cfg(feature = "unstable")]

mod common;

use std::collections::BTreeMap;

use common::corpus_bytes;
use skpwright::unstable::raw::{Material, RawModel};
use skpwright::unstable::{ArchiveDocument, Body, Record};
use skpwright::{Color, Model, Release, WriteEnv, WriteOptions};

const FILE: &str = "2025/material_folder_names_2025.skp";

fn options() -> WriteOptions {
    WriteOptions::new()
        .release(Release::R2025)
        .env(WriteEnv::new(0, 0))
}

/// The folders of the material documents, by the material name each holds.
fn folders(bytes: &[u8]) -> BTreeMap<String, Vec<String>> {
    let doc = ArchiveDocument::open(bytes).unwrap();
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in doc.entry_names() {
        let Some(folder) = entry
            .strip_prefix("materials/")
            .and_then(|p| p.strip_suffix("/material.xml"))
        else {
            continue;
        };
        let xml = std::str::from_utf8(doc.entry(entry).unwrap()).unwrap();
        let tag = &xml[xml.find("<mat:material ").unwrap()..];
        let tag = &tag[..tag.find('>').unwrap()];
        let name = tag.split_once(" name=\"").unwrap().1;
        let name = name[..name.find('"').unwrap()]
            .replace("&quot;", "\"")
            .replace("&amp;", "&");
        out.entry(name).or_default().push(folder.to_string());
    }
    for list in out.values_mut() {
        list.sort();
    }
    out
}

/// The file as written, which reads back with no diagnostic.
fn written(m: &Model) -> Vec<u8> {
    let bytes = m.to_bytes(&options()).unwrap().bytes;
    let back = RawModel::parse(&bytes).unwrap();
    assert!(back.diagnostics.is_empty(), "{:?}", back.diagnostics);
    bytes
}

fn source() -> (Vec<u8>, Model) {
    let bytes = corpus_bytes(FILE);
    let model = Model::parse(&bytes).unwrap();
    (bytes, model)
}

fn rename_material(m: &mut Model, old: &str, new: &str) {
    let id = m
        .materials()
        .find(|&id| m.material(id).unwrap().name() == old)
        .unwrap_or_else(|| panic!("no material {old}"));
    m.material_mut(id).unwrap().set_name(new).unwrap();
}

fn rename_layer(m: &mut Model, old: &str, new: &str) {
    let id = m
        .layers()
        .find(|&id| m.layer(id).unwrap().name() == old)
        .unwrap_or_else(|| panic!("no layer {old}"));
    m.layer_mut(id).unwrap().set_name(new).unwrap();
}

/// `read` with the documents of `old` under `new` in place of `held`.
fn renamed(
    mut read: BTreeMap<String, Vec<String>>,
    old: &str,
    new: &str,
    folder: &str,
) -> BTreeMap<String, Vec<String>> {
    read.remove(old).unwrap();
    read.insert(new.into(), vec![folder.into()]);
    read
}

#[test]
fn a_renamed_material_has_its_folder_derived_again() {
    let (bytes, mut m) = source();
    rename_material(&mut m, "a:b", "c:d");
    assert_eq!(
        folders(&written(&m)),
        renamed(folders(&bytes), "a:b", "c:d", "c_d")
    );
}

#[test]
fn a_renamed_layer_has_its_folder_derived_again() {
    let (bytes, mut m) = source();
    rename_layer(&mut m, "a:b", "c:d");
    assert_eq!(
        folders(&written(&m)),
        renamed(folders(&bytes), "Layer_a:b", "Layer_c:d", "Layer_c_d")
    );
}

#[test]
fn a_built_material_takes_no_held_folder() {
    let (bytes, mut m) = source();
    // Each name is the folder that a material, or a layer's, is held in.
    // Materials are placed before layers, so the second would be taken
    // first without the held names.
    for name in ["b_1", "Layer_a_b_1", "A_B_2"] {
        m.add_material(name, Color::new(1, 2, 3, 255)).unwrap();
    }
    let mut want = folders(&bytes);
    want.insert("b_1".into(), vec!["b_1_1".into()]);
    want.insert("Layer_a_b_1".into(), vec!["Layer_a_b_1_1".into()]);
    // Folders are compared without case.
    want.insert("A_B_2".into(), vec!["A_B_2_1".into()]);
    assert_eq!(folders(&written(&m)), want);
}

/// The public model gives a name in use a suffix, so the second material of
/// a name is added to the raw model.
#[test]
fn a_second_material_of_a_read_name_is_numbered_after_the_held_folders() {
    let bytes = corpus_bytes(FILE);
    let mut raw = RawModel::parse(&bytes).unwrap();
    for name in ["1/2\" plywood", "a:b"] {
        raw.materials.push(Material::Solid {
            name: name.into(),
            rgba: [1, 2, 3, 255],
            opacity: 1.0,
            colorize_type: 0,
        });
    }
    let got = folders(&raw.to_bytes(&options()).unwrap().bytes);
    assert_eq!(got["1/2\" plywood"], ["1_2_ plywood", "1_2_ plywood_1"]);
    // `a_b` to `a_b_3` are held by others, `b_1` by the read `a:b`.
    assert_eq!(got["a:b"], ["a_b_4", "b_1"]);
}

/// Replace the payload `old` of the records `tag` in `b`, which tiles as
/// `tag | u32 length | payload` records; `None` where it does not, or holds
/// no such record.
fn patch_payload(b: &[u8], tag: u16, old: &[u8], new: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut at, mut found) = (Vec::new(), 0, false);
    while at < b.len() {
        let head = b.get(at..at + 6)?;
        let len = u32::from_le_bytes(head[2..6].try_into().unwrap()) as usize;
        let payload = b.get(at + 6..at + 6 + len)?;
        let inner = if head[..2] == tag.to_le_bytes() && payload == old {
            Some(new.to_vec())
        } else {
            patch_payload(payload, tag, old, new)
        };
        found |= inner.is_some();
        let payload = inner.as_deref().unwrap_or(payload);
        out.extend_from_slice(&head[..2]);
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(payload);
        at += 6 + len;
    }
    found.then_some(out)
}

fn patch(r: &mut Record, tag: u16, old: &[u8], new: &[u8]) -> bool {
    let is_it = r.tag == tag;
    match &mut r.body {
        Body::Kids(kids) => kids
            .iter_mut()
            .fold(false, |done, k| patch(k, tag, old, new) | done),
        Body::Leaf(b) => {
            let inner = if is_it && b.as_slice() == old {
                Some(new.to_vec())
            } else {
                patch_payload(b, tag, old, new)
            };
            inner.map(|x| r.set_bytes(x)).is_some()
        }
    }
}

/// The file with the folder `old` renamed to `new`, record and entry.
fn with_folder(old: &str, new: &str) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(&corpus_bytes(FILE)).unwrap();
    let mut tree = doc.tree().unwrap();
    assert!(patch(&mut tree, 0x32CC, old.as_bytes(), new.as_bytes()));
    doc.set_tree(&tree);
    let from = format!("materials/{old}/material.xml");
    let xml = doc.entry(&from).unwrap().to_vec();
    assert!(doc.remove_entry(&from));
    doc.set_entry(&format!("materials/{new}/material.xml"), xml);
    doc.write().unwrap()
}

/// A held folder with a path separator, or `..`, is not written: the folder
/// is derived from the name.
#[test]
fn a_held_folder_that_leaves_its_place_is_not_written() {
    for (old, new, material) in [
        ("a_b", "a/b", "a/b"),
        ("a_b", "a\\b", "a/b"),
        ("b_1", "..", "a:b"),
    ] {
        let file = with_folder(old, new);
        assert_eq!(folders(&file)[material], [new], "the patched file");
        let got = folders(&written(&Model::parse(&file).unwrap()));
        let [folder] = got[material].as_slice() else {
            panic!("{new}: {got:?}");
        };
        // `a_b`, or a numbered one where another owner has it.
        assert!(folder.starts_with("a_b"), "{new}: {folder}");
        assert!(!folder.contains(['/', '\\']), "{new}: {folder}");
    }
}

#[test]
fn a_dot_folder_is_written_as_held() {
    let (_, m) = source();
    assert_eq!(folders(&written(&m))["."], ["."]);
}

/// A material with no held folder: a number after `_`, and at most 58
/// characters of the name.
#[test]
fn a_built_material_folder_is_numbered_and_cut() {
    let mut m = Model::new();
    let long = "x".repeat(200);
    for name in ["Wall", "wall", "WALL", &long] {
        m.add_material(name, Color::new(1, 2, 3, 255)).unwrap();
    }
    let got = folders(&written(&m));
    assert_eq!(got["Wall"], ["Wall"]);
    assert_eq!(got["wall"], ["wall_1"]);
    assert_eq!(got["WALL"], ["WALL_2"]);
    assert_eq!(got[&long], ["x".repeat(58)]);
}

/// A layer color material with no held folder: at most 60 characters of
/// `Layer_` and the name together. A candidate: one length is observed, and
/// its unit is not.
#[test]
fn a_built_layer_folder_is_cut() {
    let mut m = Model::new();
    let long = "x".repeat(200);
    m.add_layer(&long).unwrap();
    let got = folders(&written(&m));
    assert_eq!(
        got[&format!("Layer_{long}")],
        [format!("Layer_{}", "x".repeat(54))]
    );
}
