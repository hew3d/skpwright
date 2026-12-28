//! In a release that stores no persistent ids the census names a preview by
//! its slot, which no id map renames. Where a written preview takes the slot
//! another one had in the source, their cameras are exchanged in the
//! comparison though each definition keeps its own.
//!
//! The files outside the corpus are found by hash with `SKPWRIGHT_CENSUS_DIR`
//! naming the collection root; unset, that test passes without running.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use std::path::PathBuf;

use census::{compare, Class, Difference};
use common::corpus_bytes;
use skpwright::unstable::census::{leaves, leaves_into, IdMap, Leaf, LeafValue};
use skpwright::unstable::raw::{Camera, Definition, Material, RawModel};
use skpwright::Release;
use written::env;

fn own(m: &RawModel, release: Release) -> Vec<u8> {
    m.to_stream_with_ids(release, env())
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .0
}

fn text<'a>(all: &'a [Leaf], path: &'a str) -> impl Iterator<Item = (u32, &'a str)> + 'a {
    all.iter()
        .filter(move |l| l.path == path)
        .map(|l| match &l.value {
            LeafValue::Str(s) => (l.owner.expect("an owner"), s.as_str()),
            other => panic!("{}: {other:?}", l.path),
        })
}

fn id(all: &[Leaf], path: &str, owner: u32) -> u32 {
    let held = all
        .iter()
        .find(|l| l.path == path && l.owner == Some(owner))
        .unwrap_or_else(|| panic!("no {path} of {owner:#x}"));
    match &held.value {
        LeafValue::Ids(v) => v[0],
        other => panic!("{path}: {other:?}"),
    }
}

// ------------------------------------- the cameras of previews, by slot

/// Each definition's preview, by the definition's name.
fn previews(all: &[Leaf]) -> Vec<(String, u32)> {
    text(all, "Def17.name")
        .map(|(d, name)| (name.to_string(), id(all, "Def17.thumbnail", d)))
        .collect()
}

/// The slot of each definition after the first with the name of the one before
/// it, in file order. A preview without an image and its camera are the last
/// two objects of a definition, so the preview's slot is two less.
fn after(all: &[Leaf]) -> Vec<(String, u32)> {
    let mut defs: Vec<(u32, &str)> = text(all, "Def17.name").collect();
    defs.sort();
    defs.windows(2)
        .map(|w| (w[0].1.to_string(), w[1].0))
        .collect()
}

/// The numbers of the camera of the preview `thumbnail`.
fn camera(all: &[Leaf], thumbnail: u32) -> Vec<u64> {
    let camera = id(all, "Thumbnail.camera", thumbnail);
    all.iter()
        .filter(|l| l.owner == Some(camera))
        .filter_map(|l| match l.value {
            LeafValue::Float(v) => Some(v.to_bits()),
            _ => None,
        })
        .collect()
}

fn on_cameras(d: &Difference) -> bool {
    d.class == Class::Loss && (d.path == "Thumbnail.camera" || d.path.starts_with("Camera17."))
}

#[test]
fn a_preview_written_at_the_slot_of_another_keeps_its_own_camera() {
    let release = Release::R8;
    let mut m = RawModel::parse(&corpus_bytes("2017/house-plus.skp")).expect("parse");
    let names: Vec<String> = m.definitions.iter().map(|d| d.name.clone()).collect();
    assert!(names.len() >= 4, "{names:?}");
    // Two cameras, each of several definitions: the census pairs a camera no
    // other equals by its content, whatever its slot.
    for (i, d) in m.definitions.iter_mut().enumerate() {
        let i = i % 2;
        let camera = Camera {
            eye_m: [i as f64 + 1.0, 0.0, 0.0],
            target_m: [i as f64 + 1.0, 5.0, 0.0],
            ..Default::default()
        };
        d.thumbnail_camera = Some(camera);
        d.thumbnail = None;
    }
    // As many materials more as there are slots from one preview to the next,
    // which the write then leaves out.
    let base = leaves(&own(&m, release)).expect("leaves");
    let slots = after(&base);
    let apart = slots[1].1 - slots[0].1;
    let kept = m.materials.len();
    m.materials.extend((0..apart).map(|i| Material::Solid {
        name: format!("extra {i}"),
        rgba: [1, 2, 3, 255],
        opacity: 1.0,
        colorize_type: 0,
    }));
    let source = own(&m, release);

    let mut read = RawModel::parse(&source).expect("parse");
    read.materials.truncate(kept);
    let (written, _, ids) = read.to_stream_with_ids(release, env()).expect("written");
    let a = leaves(&source).expect("leaves");
    let plain = leaves(&written).expect("leaves");
    let (x, y) = (after(&a), after(&plain));
    assert!(
        y.iter()
            .any(|(n, slot)| x.iter().any(|(o, s)| s == slot && o != n)),
        "no written preview has the slot of another: {x:x?} {y:x?}"
    );
    let (x, y) = (previews(&a), previews(&plain));
    assert_eq!(x.len(), y.len());
    // Each definition holds the camera it held.
    for ((n, s), (o, w)) in x.iter().zip(&y) {
        assert_eq!(n, o);
        assert_eq!(camera(&a, *s), camera(&plain, *w), "{n}");
    }

    // So the census has nothing to say of them.
    let back: IdMap = ids.map.iter().map(|(&s, &w)| (w, s)).collect();
    let mut b = Vec::new();
    leaves_into(&written, &back, &mut |l| b.push(l)).expect("leaves");
    let lost: Vec<Difference> = compare(&a, &b, &ids.map, &[])
        .into_iter()
        .filter(on_cameras)
        .collect();
    assert!(lost.is_empty(), "{}: {lost:#x?}", lost.len());
}

/// A preview's slot is in no id map, so in a release without persistent ids
/// every preview camera has another stand-in on the two sides. Among some
/// thousand cameras two stand-ins are equal by chance: that pair is taken
/// for one camera, and the camera it leaves over takes the next one's
/// partner, and so on down the file.
#[test]
fn the_previews_of_many_definitions_keep_their_cameras() {
    let mut m = common::model("2017/house-plus.skp");
    m.definitions.extend((0..8000).map(|i| Definition {
        name: format!("empty {i}"),
        guid: format!("{i:032x}"),
        ..Default::default()
    }));
    let source = own(&m, Release::R8);
    let census = census::census(&source, false, "many definitions")
        .unwrap_or_else(|skip| panic!("not compared: {skip:?}"));
    let lost: Vec<_> = (census.diffs.iter())
        .filter(|d| d.class == Class::Loss)
        .filter(|d| {
            ["Thumbnail.", "Camera17.", "Def17.thumbnail"]
                .iter()
                .any(|p| d.path.starts_with(p))
        })
        .collect();
    assert!(lost.is_empty(), "{}: {:#x?}", lost.len(), lost.first());
}

// ------------------------------------------- files outside the corpus

/// The losses the census counts for the file of `hash`, as path and count;
/// `None` when the collection is not named.
fn losses(hash: &str) -> Option<Vec<String>> {
    let root = PathBuf::from(std::env::var_os("SKPWRIGHT_CENSUS_DIR")?);
    let bytes = common::pinned_file(&root, hash, hash);
    let census = census::census(&bytes, false, hash)
        .unwrap_or_else(|skip| panic!("{hash}: not compared: {skip:?}"));
    Some(
        census
            .diffs
            .iter()
            .filter(|d| d.class == Class::Loss)
            .map(|d| d.path.clone())
            .collect(),
    )
}

#[track_caller]
fn no_losses(hashes: &[&str], of: &[&str]) {
    for hash in hashes {
        let Some(lost) = losses(hash) else { return };
        let lost: Vec<_> = lost
            .iter()
            .filter(|p| of.iter().any(|o| p.starts_with(o)))
            .collect();
        assert!(lost.is_empty(), "{hash}: {} losses: {lost:?}", lost.len());
    }
}

#[test]
fn witnesses_of_previews_at_the_slots_of_others() {
    no_losses(
        &[
            "7e86eb87daf9570e9b5bd1eef57890a5d5adff5d0c7783a65403fc6f837c7bff",
            "8ab97708cc90200b28ae71b641a6dfc64ff9fa34f3c4e667f9a83d0a0e1cde8e",
        ],
        &["Camera17.", "Thumbnail.camera"],
    );
}
