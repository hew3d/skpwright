//! Compare the models of two files: exit 0 and `match` when the second
//! holds the content of the first, else a panic naming the difference.
//!
//! ```text
//! cargo run --release -p skpwright --example compare -- [--saved] ORIGINAL OTHER
//! ```
//!
//! `--saved`: `OTHER` is SketchUp's own save of `ORIGINAL` (a web-app
//! download). What SketchUp changes on every save is left out: the
//! `SU_DefinitionSet`, `SU_InstanceSet` and `IsLive` additions that
//! `ORIGINAL` lacks, the contributor key, preview images, the order of styles
//! and definition flags it sets.
//!
//! Two values the web app changes on any save are left out as well:
//!
//! - the snap length: the download of the untouched `battery_door.skp`
//!   turns 0.0000000394 in into 0.03937 in;
//! - bit `0x200` of a scene's saved flags: the download of the untouched
//!   `Mesa.skp` turns the 1 of a scene into 513. The other bits of the
//!   flags are compared.

#[path = "../tests/common/mod.rs"]
mod common;

use std::sync::atomic::Ordering::Relaxed;

use skpwright::{Container, Model, Owner};

/// Take out of `saved` what SketchUp adds that `original` does not hold.
fn without_additions(original: &Model, saved: &mut Model) {
    let held = |name: &str| {
        original
            .dictionaries
            .iter()
            .flat_map(|a| &a.dictionaries)
            .any(|d| d.name == name)
    };
    let is_live = original
        .dictionaries
        .iter()
        .filter(|a| a.owner == Owner::Model)
        .flat_map(|a| &a.dictionaries)
        .any(|d| d.name == "ModelProperties" && d.entries.iter().any(|(k, _)| k == "IsLive"));
    for a in &mut saved.dictionaries {
        a.dictionaries
            .retain(|d| !(d.name.starts_with("SU_") && d.name.ends_with("Set")) || held(&d.name));
        for d in &mut a.dictionaries {
            if d.name == "ModelProperties" && !is_live {
                d.entries.retain(|(k, _)| k != "IsLive");
            }
        }
    }
    saved.dictionaries.retain(|a| !a.dictionaries.is_empty());
}

/// Preview images reduced to whether they are held, and the contributor key
/// and definition flags SketchUp sets on a save made equal.
fn as_saved(m: &mut Model) {
    let mark = |b: &mut Option<Vec<u8>>| {
        if let Some(b) = b {
            *b = vec![0];
        }
    };
    mark(&mut m.thumbnail);
    mark(&mut m.preview);
    for d in &mut m.definitions {
        mark(&mut d.thumbnail);
        d.flag = true;
    }
    for s in &mut m.scenes {
        mark(&mut s.thumbnail);
        s.saved.0 &= !0x200;
    }
    for x in &mut m.dictionaries {
        for d in x
            .dictionaries
            .iter_mut()
            .filter(|d| d.name == "GSU_ContributorsInfo")
        {
            d.entries.retain(|(k, _)| k != "LastModifiedByKey");
        }
    }
}

fn read(path: &str) -> Model {
    Model::read(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    })
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let saved = args.first().is_some_and(|a| a == "--saved");
    if saved {
        args.remove(0);
    }
    let [a, b] = &args[..] else {
        eprintln!("usage: compare [--saved] ORIGINAL OTHER");
        std::process::exit(2);
    };
    let what = format!("{a} vs {b}");
    let (mut x, mut y) = (read(a), read(b));
    common::SAME_GUID_ALLOWED.store(true, Relaxed);
    if saved {
        common::SAVED_BY_SKETCHUP.store(true, Relaxed);
        common::SAVED_BY_2027.store(true, Relaxed);
        without_additions(&x, &mut y);
        as_saved(&mut x);
        as_saved(&mut y);
        y.units.length_snap_length = x.units.length_snap_length;
    }
    let stream = x.container == Container::Stream;
    common::assert_equivalent_geometry(&x, &y, &what, stream);
    common::assert_equivalent_settings(&x, &y, &what, stream);
    common::assert_equivalent_curves(&x, &y, &what, stream);
    assert_eq!(x.features_used(), y.features_used(), "{what}: features");
    println!("match");
}
