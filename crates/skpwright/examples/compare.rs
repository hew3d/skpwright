//! Compare the models of two files: exit 0 and `match` when the second
//! holds the content of the first, else a panic naming the difference.
//!
//! ```text
//! cargo run --release -p skpwright --features unstable --example compare -- [--saved] [--list] ORIGINAL OTHER
//! ```
//!
//! `--list`: every difference is printed, one to a line, then their number,
//! and the exit status is 1 when there is one.
//!
//! Between two files of the 2026 container, and with `--saved` between two
//! files of one container, everything the model holds is compared: all
//! display settings, the post-2017 features (image bytes by length), the
//! selected scene, the flat attributes, the fonts, the images of the
//! archive (names and sizes), the layer and material links, and the save
//! history (application and time of every entry but the last, the
//! application of the last; see below for `--saved`). Left out there:
//!
//! - the session count, the revision and the version label: they are the
//!   target's, not the content's;
//! - the carried state: not part of the model, and what it writes is
//!   compared where the model shows it;
//! - thumbnails and previews, between two files of the 2026 container: the
//!   application renders them anew, and a writer makes its own where the
//!   content holds none, so neither their bytes nor their presence is
//!   content.
//!
//! Between a file of the stream container and one of the 2026 container the
//! post-2017 content is not compared: the stream container holds none, nor
//! a layer's color alpha, which only the stream container stores. The
//! flat attributes, the entries of the option sets, are compared by content
//! less what SketchUp's conversion changes: the area and volume keys it
//! adds, and the engineering length format it turns into another.
//!
//! `--saved`: `OTHER` is SketchUp's own save of `ORIGINAL` (a web-app
//! download). What SketchUp changes on every save is left out: the
//! `SU_DefinitionSet`, `SU_InstanceSet` and `IsLive` additions that
//! `ORIGINAL` lacks, the contributor key, preview images, the order of styles
//! and definition flags it sets, and the history entry it appends. Also the
//! app's own watermark image among the images of the archive
//! (`watermarks/SketchUp.png`), and `LengthSnapLength` in the flat
//! attributes, which repeats a change left out elsewhere.
//!
//! The save history under `--saved`: the last entry of each file is
//! dropped, and where the rest then differ in length by one, the last of the
//! longer too. What remains is compared by application and time, its final
//! entry by application only.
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

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::{Container, Dictionary, Owner};

/// Every dictionary of `ds` and of its children, at any depth.
fn all_dictionaries<'a>(ds: &'a [Dictionary], out: &mut Vec<&'a Dictionary>) {
    for d in ds {
        out.push(d);
        all_dictionaries(&d.children, out);
    }
}

/// Take out of `saved` what SketchUp adds that `original` does not hold.
/// Applies at every level of nesting.
fn without_additions(original: &Model, saved: &mut Model) {
    let mut held_dicts = Vec::new();
    for a in &original.dictionaries {
        all_dictionaries(&a.dictionaries, &mut held_dicts);
    }
    let held = |name: &str| held_dicts.iter().any(|d| d.name == name);
    let mut model_dicts = Vec::new();
    for a in original
        .dictionaries
        .iter()
        .filter(|a| a.owner == Owner::Model)
    {
        all_dictionaries(&a.dictionaries, &mut model_dicts);
    }
    let is_live = model_dicts
        .iter()
        .any(|d| d.name == "ModelProperties" && d.entries.iter().any(|(k, _)| k == "IsLive"));
    fn prune(ds: &mut Vec<Dictionary>, held: &dyn Fn(&str) -> bool, is_live: bool) {
        ds.retain(|d| !(d.name.starts_with("SU_") && d.name.ends_with("Set")) || held(&d.name));
        for d in ds.iter_mut() {
            if d.name == "ModelProperties" && !is_live {
                d.entries.retain(|(k, _)| k != "IsLive");
            }
            prune(&mut d.children, held, is_live);
        }
    }
    for a in &mut saved.dictionaries {
        prune(&mut a.dictionaries, &held, is_live);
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
    fn contributors(ds: &mut [Dictionary]) {
        for d in ds {
            if d.name == "GSU_ContributorsInfo" {
                d.entries.retain(|(k, _)| k != "LastModifiedByKey");
            }
            contributors(&mut d.children);
        }
    }
    for x in &mut m.dictionaries {
        contributors(&mut x.dictionaries);
    }
}

/// The images of a file of the 2026 container; none of a stream file.
fn images(path: &str, model: &Model) -> Vec<(String, usize)> {
    if model.container != Container::Archive {
        return Vec::new();
    }
    let doc = Document::read(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    common::images(&doc)
}

fn read(path: &str) -> Model {
    Model::read(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    })
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut flag = |name: &str| {
        let n = args.len();
        args.retain(|a| a != name);
        args.len() != n
    };
    let (saved, listing) = (flag("--saved"), flag("--list"));
    let [a, b] = &args[..] else {
        eprintln!("usage: compare [--saved] [--list] ORIGINAL OTHER");
        std::process::exit(2);
    };
    let what = format!("{a} vs {b}");
    let (mut x, mut y) = (read(a), read(b));
    common::SAME_GUID_ALLOWED.store(true, Relaxed);
    common::UNUSUAL_VALUES_ALLOWED.store(true, Relaxed);
    if saved {
        common::SAVED_BY_SKETCHUP.store(true, Relaxed);
        common::SAVED_BY_2027.store(true, Relaxed);
        without_additions(&x, &mut y);
        as_saved(&mut x);
        as_saved(&mut y);
        y.units.length_snap_length = x.units.length_snap_length;
    }
    if listing {
        common::LISTING.store(true, Relaxed);
        std::panic::set_hook(Box::new(|_| {}));
    }
    let archives = [images(a, &x), images(b, &y)];
    common::compare_models(&x, &y, &what, saved, archives);
    let differences = common::DIFFERENCES.lock().unwrap();
    if differences.is_empty() {
        println!("match");
        return;
    }
    for d in differences.iter() {
        println!("{}", d.replace('\n', " "));
    }
    println!("{} differences", differences.len());
    std::process::exit(1);
}
