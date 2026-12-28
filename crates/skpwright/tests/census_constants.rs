//! A constant the read reported excuses that constant's own values and no
//! other difference (design D14), in a comparison through the other
//! container. A write at the file's own release excuses none
//! (`census_lost_values.rs`).
//!
//! # Interface `tests/common/census.rs` provides
//!
//! ```ignore
//! /// Class `Noted` the losses the `constant ...` classes of `lost` (class
//! /// to the number of diagnostics the read gave) explain: of each class at
//! /// most that number, only a changed value (not one removed or added),
//! /// only where the constant applies. `census` classes through it.
//! pub fn note_constants(diffs: &mut [Difference], lost: &BTreeMap<String, usize>);
//! ```
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;

use std::collections::BTreeMap;

use census::*;
use skpwright::unstable::census::LeafValue;

fn diff(path: &str, source: Option<i128>, written: Option<i128>) -> Difference {
    Difference {
        path: path.to_string(),
        owner: Some(7),
        source: source.map(LeafValue::Int),
        written: written.map(LeafValue::Int),
        class: Class::Loss,
    }
}

/// How many of `diffs` the read's `count` diagnostics of `constant <name>`
/// excuse.
fn noted(name: &str, count: usize, mut diffs: Vec<Difference>) -> usize {
    let lost = BTreeMap::from([(format!("constant {name} holds another value"), count)]);
    note_constants(&mut diffs, &lost);
    assert!(diffs
        .iter()
        .all(|d| matches!(d.class, Class::Loss | Class::Noted)));
    diffs.iter().filter(|d| d.class == Class::Noted).count()
}

#[track_caller]
fn covers(name: &str, path: &str) {
    assert_eq!(
        noted(name, 1, vec![diff(path, Some(1), Some(0))]),
        1,
        "{name} on {path}"
    );
}

#[track_caller]
fn does_not_cover(name: &str, path: &str) {
    assert_eq!(
        noted(name, 9, vec![diff(path, Some(1), Some(0))]),
        0,
        "{name} on {path}"
    );
}

#[test]
fn a_drawbase_constant_does_not_reach_an_owner_the_model_holds() {
    for field in ["soft", "smooth", "locked"] {
        let name = format!("Drawbase.{field}");
        covers(&name, &format!("Face17.drawbase.{field}"));
        does_not_cover(&name, &format!("Edge17.drawbase.{field}"));
    }
    does_not_cover("Drawbase.locked", "Instance17.drawbase.locked");
}

#[test]
fn the_group_constant_does_not_cover_the_layer_folder_list() {
    covers("Space.groups", "File17.space.groups.3[0]");
    does_not_cover("Space.groups", "File17.space.groups.2");
}

#[test]
fn an_image_quality_constant_does_not_cover_a_materials() {
    covers("Dib.quality", "Dib.quality");
    does_not_cover("Dib.quality", "Material17.texture.embedded.quality");
    covers(
        "material Dib.quality",
        "Material17.texture.embedded.quality",
    );
    // From release 6 on a material's image is an object of its own.
    covers("material Dib.quality", "Dib.quality");
}

#[test]
fn no_more_differences_are_excused_than_the_read_reported() {
    for path in ["Text17.tail[1]", "Loop17.c[0]"] {
        let name = path;
        let three = vec![diff(path, Some(1), Some(0)); 3];
        assert_eq!(noted(name, 1, three.clone()), 1, "{path}");
        assert_eq!(noted(name, 2, three), 2, "{path}");
    }
}

#[test]
fn a_value_removed_or_added_is_not_a_constant_written_over() {
    let path = "Text17.tail[1]";
    let removed = vec![diff(path, Some(1), None)];
    assert_eq!(noted(path, 1, removed), 0, "removed");
    let added = vec![diff(path, None, Some(1))];
    assert_eq!(noted(path, 1, added), 0, "added");
}
