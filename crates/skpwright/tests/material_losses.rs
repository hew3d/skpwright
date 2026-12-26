//! What a material document and its record hold (spec §16.6) is written
//! back as read at the file's own release.
//!
//! - A layer color's material holds `useTrans="0"` with a `trans` of 0, 0.5
//!   or 1: `corpus/2022/Outlet_Lock.skp` (`materials/Layer_Layer0/`, 1) and
//!   `corpus/2026/house.skp` (`Layer_Layer0` 0 at 0x1e5288,
//!   `Layer_Exterior Walls` 0.5 at 0x1e5484, `Layer_Doors and Windows` 0.5
//!   at 0x1e5692). The same three layers of the stream twin
//!   `2017/house.skp` store the transparencies 0, 0.5 and 0.5, unused.
//! - `[Translucent Glass Tinted]` of `2026/house.skp` (0x1271b) holds
//!   `trans="0.52000001072883606" useTrans="1"`.
//! - `[Wood Floor Light]` of `2026/house.skp` (0x17429) holds the color
//!   204,176,127 and an image whose `avgColor` is 203,176,126;
//!   `[Carpet Loop Pattern]` (0x1b94d) and `[Wallpaper Dog Bone]` (0x28355)
//!   differ the same way. The stream twin `2017/house.skp` holds both
//!   colors, and writes them back.
//! - `corpus/2025/material_folder_names_2025.skp` holds folder names
//!   (`0x32cc`) that do not follow from the material names as the writer
//!   derives them: `a_b_1`, `b_1`, `.`.
//!
//! The offsets are those of each ZIP member's local header in the file.
#![cfg(feature = "unstable")]

mod common;

use std::collections::BTreeMap;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::{Model, Release, WriteEnv, WriteOptions};

/// The file as read and as written back at `release`.
fn pair(file: &str, release: Release) -> (Vec<u8>, Vec<u8>) {
    let source = corpus_bytes(file);
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0));
    let written = Model::parse(&source)
        .unwrap()
        .to_bytes(&options)
        .unwrap()
        .bytes;
    (source, written)
}

/// The values at the paths that end with `suffix`, by the owner's
/// persistent id.
fn by_owner(bytes: &[u8], suffix: &str) -> BTreeMap<u32, LeafValue> {
    leaves(bytes)
        .unwrap()
        .into_iter()
        .filter(|l| l.path.ends_with(suffix))
        .filter_map(|l| Some((l.owner?, l.value)))
        .collect()
}

/// The values of `suffix` that the written file holds otherwise, as
/// (owner, read, written).
fn changed(
    source: &[u8],
    written: &[u8],
    suffix: &str,
) -> Vec<(u32, LeafValue, Option<LeafValue>)> {
    let read = by_owner(source, suffix);
    assert!(!read.is_empty(), "no leaf ends with {suffix}");
    let written = by_owner(written, suffix);
    read.into_iter()
        .filter(|(owner, v)| written.get(owner) != Some(v))
        .map(|(owner, v)| (owner, v, written.get(&owner).cloned()))
        .collect()
}

const TRANS: &str = "materialDocument/material@trans";

/// The `trans` changes of the layer color materials (`layers`) or of the
/// other materials, by whether the record lies under a layer's.
fn trans_changes(file: &str, release: Release, layers: bool) -> Vec<String> {
    let (source, written) = pair(file, release);
    let layer_materials = by_owner(&source, "/3c8c/3c8f/32c8/32cc");
    changed(&source, &written, TRANS)
        .into_iter()
        .filter(|(owner, ..)| layer_materials.contains_key(owner) == layers)
        .map(|(owner, read, got)| format!("{owner:#x}: {read:?} -> {got:?}"))
        .collect()
}

#[test]
fn layer_color_material_keeps_its_unused_trans() {
    let mut lost = trans_changes("2022/Outlet_Lock.skp", Release::R2022, true);
    lost.extend(trans_changes("2026/house.skp", Release::R2026, true));
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn translucent_material_keeps_its_trans() {
    let lost = trans_changes("2026/house.skp", Release::R2026, false);
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn textured_material_keeps_its_color() {
    let (source, written) = pair("2026/house.skp", Release::R2026);
    // `avgColor` with them: the image's average is a value of its own.
    let lost: Vec<_> = [
        "material@colorRed",
        "material@colorGreen",
        "material@colorBlue",
        "material/texture@avgColor",
    ]
    .iter()
    .flat_map(|s| changed(&source, &written, &format!("materialDocument/{s}")))
    .collect();
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn material_records_keep_their_folder_names() {
    let (source, written) = pair("2025/material_folder_names_2025.skp", Release::R2025);
    let lost = changed(&source, &written, "/32c8/32cc");
    assert!(lost.is_empty(), "{lost:#?}");
}
