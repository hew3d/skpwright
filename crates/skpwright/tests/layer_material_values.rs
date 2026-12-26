//! The stored opacity, opacity flag and promo state of a layer color's
//! material (spec §9, §16.6) are kept, per layer, while the layer's name
//! and color are as read.
//!
//! The two containers hold one opacity: the stream container's layer record
//! (`opacity`, `use_opacity`) and the `trans` and `useTrans` of the layer's
//! material document. `corpus/2017/house.skp` and `corpus/2026/house.skp`
//! hold 0, 0.5 and 0.5 on their three layers, the flag clear;
//! `corpus/2018/layers.skp` and `corpus/2026/layers.skp` hold 0, 0.5, 0.5
//! and 0.5 on four. `corpus/2022/Outlet_Lock.skp` holds 1 on `Layer0`.
//! `pbrPromoState` is 2 on `TagA` and `TagB` of
//! `corpus/2025/genuine_scenes_2025.skp`, on layers of
//! `corpus/2025/material_folder_names_2025.skp` and of
//! `corpus/2027/f-layer-folder.skp`. The stream container has no promo
//! state, and neither has a material document of a release before 2025.
//!
//! Every list layer of a committed stream file holds what the writer also
//! derives (0 on `Layer0`, 0.5 on the others, the flag clear), so the cases
//! that need other stream values are synthetic: bytes of
//! `corpus/2018/layers.skp` changed in place.
#![cfg(feature = "unstable")]

mod common;

use std::collections::BTreeMap;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::ArchiveDocument;
use skpwright::{Color, LayerId, Model, Release, WriteEnv, WriteOptions};

fn write(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0));
    m.to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .bytes
}

fn parse(bytes: &[u8]) -> Model {
    Model::parse(bytes).unwrap()
}

/// The stored opacity and flag of each layer of a stream file, by name. A
/// definition's own copy of `Layer0` follows the list, so the first layer
/// of a name is the list's.
fn stream(bytes: &[u8]) -> BTreeMap<String, (f64, i128)> {
    let mut order = Vec::new();
    let mut layers: BTreeMap<u32, (String, f64, i128)> = BTreeMap::new();
    for leaf in leaves(bytes).unwrap() {
        let Some(field) = leaf.path.strip_prefix("Layer17.") else {
            continue;
        };
        let owner = leaf.owner.unwrap();
        if !layers.contains_key(&owner) {
            order.push(owner);
        }
        let layer = layers.entry(owner).or_default();
        match (field, leaf.value) {
            ("name", LeafValue::Str(s)) => layer.0 = s,
            ("opacity", LeafValue::Float(v)) => layer.1 = v,
            ("use_opacity", LeafValue::Int(v)) => layer.2 = v,
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    for owner in order {
        let (name, opacity, flag) = layers[&owner].clone();
        out.entry(name).or_insert((opacity, flag));
    }
    out
}

/// `trans`, `useTrans` and `pbrPromoState` of each layer color material of
/// an archive file, by layer name, as the XML writes them.
type Documents = BTreeMap<String, (String, String, Option<String>)>;

fn archive(bytes: &[u8]) -> Documents {
    let doc = ArchiveDocument::open(bytes).unwrap();
    let mut out = Documents::new();
    for entry in doc.entry_names() {
        if !(entry.starts_with("materials/") && entry.ends_with("/material.xml")) {
            continue;
        }
        let xml = String::from_utf8_lossy(doc.entry(entry).unwrap()).into_owned();
        let Some((_, tag)) = xml.split_once("<mat:material ") else {
            continue;
        };
        let tag = tag.split_once('>').unwrap().0;
        let tag = format!(" {tag}");
        let attr = |name: &str| {
            let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
            Some(rest.split_once('"')?.0.to_string())
        };
        let Some(layer) = attr("name").and_then(|n| Some(n.strip_prefix("Layer_")?.to_string()))
        else {
            continue;
        };
        out.insert(
            layer,
            (
                attr("trans").unwrap(),
                attr("useTrans").unwrap(),
                attr("pbrPromoState"),
            ),
        );
    }
    assert!(!out.is_empty(), "no layer color material");
    out
}

fn document(trans: &str, flag: &str, promo: Option<&str>) -> (String, String, Option<String>) {
    (trans.into(), flag.into(), promo.map(String::from))
}

fn named<T: Clone>(list: &[(&str, T)]) -> BTreeMap<String, T> {
    list.iter()
        .map(|(n, v)| (n.to_string(), v.clone()))
        .collect()
}

/// The stored values of `corpus/2018/layers.skp` after [`patched`].
const PATCHED: [(&str, (f64, i128)); 4] = [
    ("Layer0", (0.0, 0)),
    ("BigLayer", (0.25, 1)),
    ("MediumLayer", (1.0, 0)),
    ("LittleLayer", (0.75, 0)),
];

/// `corpus/2018/layers.skp` with other stored values on its three added
/// layers: each layer's opacity and flag are the first `0.5, 0` after its
/// internal name.
fn patched() -> Vec<u8> {
    let mut bytes = corpus_bytes("2018/layers.skp");
    for (name, (opacity, flag)) in &PATCHED[1..] {
        let internal: Vec<u8> = format!("Layer_{name}")
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let at = bytes
            .windows(internal.len())
            .position(|w| w == internal)
            .unwrap();
        let mut stored = 0.5f64.to_le_bytes().to_vec();
        stored.push(0);
        let at = at
            + bytes[at..]
                .windows(stored.len())
                .position(|w| w == stored)
                .unwrap();
        bytes[at..at + 8].copy_from_slice(&opacity.to_le_bytes());
        bytes[at + 8] = *flag as u8;
    }
    assert_eq!(stream(&bytes), named(&PATCHED), "the patched source");
    bytes
}

fn layer(m: &Model, name: &str) -> LayerId {
    m.layers()
        .find(|&id| m.layer(id).unwrap().name() == name)
        .unwrap_or_else(|| panic!("no layer {name}"))
}

/// Rename one layer, recolor a second, hide a third and add one.
fn edit(m: &mut Model, renamed: &str, recolored: &str, hidden: &str) {
    let id = layer(m, renamed);
    m.layer_mut(id).unwrap().set_name("Renamed").unwrap();
    let id = layer(m, recolored);
    let was = m.layer(id).unwrap().color();
    let color = Color {
        r: was.r ^ 0xff,
        ..was
    };
    m.layer_mut(id).unwrap().set_color(color).unwrap();
    let id = layer(m, hidden);
    m.layer_mut(id).unwrap().set_visible(false).unwrap();
    m.add_layer("Added").unwrap();
}

// ------------------------------------------------ a file's own container

#[test]
fn a_stream_rewrite_keeps_opacity_and_flag() {
    let m = parse(&patched());
    for release in [Release::R2017, Release::R2018, Release::R2020] {
        assert_eq!(stream(&write(&m, release)), named(&PATCHED), "{release:?}");
    }
}

#[test]
fn an_archive_rewrite_keeps_trans_flag_and_promo_state() {
    let mut lost = Vec::new();
    for (file, release) in [
        ("2022/Outlet_Lock.skp", Release::R2022),
        ("2026/layers.skp", Release::R2026),
        ("2025/genuine_scenes_2025.skp", Release::R2025),
        ("2025/material_folder_names_2025.skp", Release::R2025),
        ("2027/f-layer-folder.skp", Release::R2027),
    ] {
        let source = corpus_bytes(file);
        let written = archive(&write(&parse(&source), release));
        for (layer, read) in archive(&source) {
            let got = written.get(&layer);
            if got != Some(&read) {
                lost.push(format!("{file} {layer}: {read:?} -> {got:?}"));
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

// ------------------------------------------------------------- crossings

#[test]
fn a_stream_file_written_for_2026_keeps_opacity_and_flag() {
    let out = archive(&write(
        &parse(&corpus_bytes("2017/house.skp")),
        Release::R2026,
    ));
    let got: BTreeMap<_, _> = out
        .into_iter()
        .map(|(n, (trans, flag, _))| (n, (trans, flag)))
        .collect();
    let pair = |t: &str| (t.to_string(), "0".to_string());
    let want = named(&[
        ("Layer0", pair("0")),
        ("Exterior Walls", pair("0.5")),
        ("Doors and Windows", pair("0.5")),
    ]);
    assert_eq!(got, want, "2017/house.skp");

    let out = archive(&write(&parse(&patched()), Release::R2026));
    let got: BTreeMap<_, _> = out
        .into_iter()
        .map(|(n, (trans, flag, _))| (n, (trans, flag)))
        .collect();
    let want: BTreeMap<_, _> = named(&PATCHED)
        .into_iter()
        .map(|(n, (opacity, flag))| (n, (opacity.to_string(), flag.to_string())))
        .collect();
    assert_eq!(got, want, "patched 2018/layers.skp");
}

/// The values of this pair are the ones the writer derives, so this holds
/// without the stored values being kept.
#[test]
fn a_2026_file_written_for_2017_holds_the_stored_opacity() {
    let out = write(&parse(&corpus_bytes("2026/house.skp")), Release::R2017);
    let want = named(&[
        ("Layer0", (0.0, 0)),
        ("Exterior Walls", (0.5, 0)),
        ("Doors and Windows", (0.5, 0)),
    ]);
    assert_eq!(stream(&out), want);
}

#[test]
fn an_archive_file_written_as_a_stream_file_keeps_its_trans() {
    let m = parse(&corpus_bytes("2022/Outlet_Lock.skp"));
    for release in [Release::R2017, Release::R2020] {
        let out = stream(&write(&m, release));
        assert_eq!(out.get("Layer0"), Some(&(1.0, 0)), "{release:?}");
    }
}

#[test]
fn a_release_without_promo_state_keeps_trans_and_flag() {
    let source = corpus_bytes("2025/genuine_scenes_2025.skp");
    let want: Documents = archive(&source)
        .into_iter()
        .map(|(n, (trans, flag, _))| (n, (trans, flag, None)))
        .collect();
    let out = write(&parse(&source), Release::R2023);
    assert_eq!(archive(&out), want);
}

// ----------------------------------------------------------------- edits

/// The stream half of the derived opacity: a built model holds 0 on
/// `Layer0` and 0.5 on any other layer, the flag clear, as the archive
/// writer does.
#[test]
fn a_built_stream_layer_is_written_with_the_derived_opacity() {
    let mut m = Model::new();
    m.add_layer("Walls").expect("a layer");
    let out = stream(&write(&m, Release::R2017));
    assert_eq!(out["Layer0"], (0.0, 0));
    assert_eq!(out["Walls"], (0.5, 0));
}

#[test]
fn an_edited_stream_layer_is_derived_and_the_others_keep_theirs() {
    let mut m = parse(&patched());
    edit(&mut m, "BigLayer", "MediumLayer", "LittleLayer");
    let out = write(&m, Release::R2018);
    let want = named(&[
        ("Layer0", (0.0, 0)),
        ("Renamed", (0.5, 0)),
        ("MediumLayer", (0.5, 0)),
        ("LittleLayer", (0.75, 0)),
        ("Added", (0.5, 0)),
    ]);
    assert_eq!(stream(&out), want, "2018");

    let out = archive(&write(&m, Release::R2026));
    let trans: BTreeMap<_, _> = out
        .into_iter()
        .map(|(n, (trans, flag, _))| (n, (trans, flag)))
        .collect();
    let derived = ("0.5".to_string(), "0".to_string());
    let want = named(&[
        ("Layer0", ("0".to_string(), "0".to_string())),
        ("Renamed", derived.clone()),
        ("MediumLayer", derived.clone()),
        ("LittleLayer", ("0.75".to_string(), "0".to_string())),
        ("Added", derived),
    ]);
    assert_eq!(trans, want, "2026");
}

#[test]
fn an_edited_archive_layer_is_derived_and_the_others_keep_theirs() {
    let source = corpus_bytes("2025/genuine_scenes_2025.skp");
    let read = archive(&source);
    let derived = document("0.5", "0", Some("0"));
    for (renamed, recolored) in [("TagA", "TagB"), ("TagB", "TagA")] {
        let mut m = parse(&source);
        edit(&mut m, renamed, recolored, "Layer0");
        let want = named(&[
            ("Layer0", read["Layer0"].clone()),
            ("Renamed", derived.clone()),
            (recolored, derived.clone()),
            ("Added", derived.clone()),
        ]);
        assert_eq!(archive(&write(&m, Release::R2025)), want, "{renamed}");
    }
}

#[test]
fn a_removed_layer_leaves_the_others_their_values() {
    let mut m = parse(&patched());
    let id = layer(&m, "MediumLayer");
    m.remove_layer(id).unwrap();
    let want: BTreeMap<_, _> = named(&PATCHED)
        .into_iter()
        .filter(|(n, _)| n != "MediumLayer")
        .collect();
    assert_eq!(stream(&write(&m, Release::R2018)), want, "stream");

    let source = corpus_bytes("2025/genuine_scenes_2025.skp");
    let mut m = parse(&source);
    let id = layer(&m, "TagA");
    m.remove_layer(id).unwrap();
    let mut want = archive(&source);
    want.remove("TagA");
    let out = archive(&write(&m, Release::R2025));
    assert_eq!(out, want, "archive");
}
