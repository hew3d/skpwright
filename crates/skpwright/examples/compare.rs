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
//! post-2017 content is not compared: the stream container holds none. The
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

use skpwright::unstable::raw::{Attribute, Features, RawModel as Model};
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::{Container, Dictionary, Owner, SaveEntry};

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

/// Report the elements of two lists that differ, a struct's by field.
fn list<T: PartialEq + std::fmt::Debug>(what: &str, name: &str, a: &[T], b: &[T]) {
    if a.len() != b.len() {
        common::report(format!(
            "{what}: {name}: {} vs {} entries",
            a.len(),
            b.len()
        ));
    }
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if x != y {
            item(what, &format!("{name}[{i}]"), x, y);
        }
    }
}

/// Report two unequal values, a struct's by field.
fn item<T: std::fmt::Debug>(what: &str, name: &str, x: &T, y: &T) {
    let short = |s: &str| s.chars().take(200).collect::<String>();
    let (x, y) = (format!("{x:?}"), format!("{y:?}"));
    let (fx, fy) = (common::fields(&x), common::fields(&y));
    if fx.len() != fy.len() {
        common::report(format!("{what}: {name}: {} vs {}", short(&x), short(&y)));
        return;
    }
    for (p, q) in fx.iter().zip(&fy).filter(|(p, q)| p != q) {
        common::report(format!("{what}: {name}: {} vs {}", short(p), short(q)));
    }
}

/// Features with each image reduced to its length, and no thumbnail.
fn by_length(f: &Features) -> Features {
    let length = |b: &mut Vec<u8>| *b = b.len().to_string().into_bytes();
    let mut f = f.clone();
    for (_, p) in &mut f.material_pbr {
        for t in [
            &mut p.metallic,
            &mut p.roughness,
            &mut p.normal,
            &mut p.occlusion,
        ]
        .into_iter()
        .flatten()
        {
            length(&mut t.png);
        }
    }
    for e in &mut f.environments {
        length(&mut e.hdr);
        e.thumbnail = None;
    }
    for h in &mut f.hatch_patterns {
        if let Some(t) = &mut h.texture {
            length(&mut t.png);
        }
        h.thumbnail = None;
    }
    f
}

fn features(a: &Features, b: &Features, what: &str) {
    // Destructured so that a new field is compared or the build fails.
    let Features {
        hatch_patterns,
        material_hatch,
        instance_hatch,
        render_hatch,
        layer_folders,
        current_style,
        layer_line_styles,
        layer_page_behavior,
        crs,
        material_pbr,
        environments,
        current_environment,
        scene_environment,
        scene_pages,
        snaps,
        procedures,
        procedure_kinds,
    } = by_length(a);
    let b = by_length(b);
    macro_rules! lists {
        ($($f:ident),*) => {
            $(list(what, concat!("features.", stringify!($f)), &$f, &b.$f);)*
        };
    }
    lists!(
        hatch_patterns,
        material_hatch,
        instance_hatch,
        layer_folders,
        layer_line_styles,
        layer_page_behavior,
        material_pbr,
        environments,
        scene_environment,
        scene_pages,
        snaps,
        procedures,
        procedure_kinds
    );
    macro_rules! values {
        ($($f:ident),*) => {
            $(if $f != b.$f {
                item(what, concat!("features.", stringify!($f)), &$f, &b.$f);
            })*
        };
    }
    values!(render_hatch, current_style, crs, current_environment);
}

/// The image members of an archive and their sizes, thumbnails and previews
/// left out.
fn images(path: &str) -> Vec<(String, usize)> {
    let doc = Document::read(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    let mut out: Vec<_> = doc
        .entry_names()
        .into_iter()
        .filter(|n| {
            let n = n.to_ascii_lowercase();
            (n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg"))
                && !n.contains("thumbnail")
        })
        .map(|n| (n.to_string(), doc.entry(n).map_or(0, <[u8]>::len)))
        .collect();
    out.sort();
    out
}

/// Every entry but the last by application and time, the last by
/// application. With `saved`, first the last entry of each is dropped, the
/// one SketchUp appends among them, and then the last of a list that is
/// longer than the other by one.
fn history(a: &[SaveEntry], b: &[SaveEntry], what: &str, saved: bool) {
    let (mut a, mut b) = (a, b);
    if saved {
        a = &a[..a.len().saturating_sub(1)];
        b = &b[..b.len().saturating_sub(1)];
        if a.len() == b.len() + 1 {
            a = &a[..b.len()];
        } else if b.len() == a.len() + 1 {
            b = &b[..a.len()];
        }
    }
    // The final entry both hold.
    let last = a.len().min(b.len()).saturating_sub(1);
    let entries = |h: &[SaveEntry]| -> Vec<(String, Option<u32>)> {
        h.iter()
            .enumerate()
            .map(|(i, e)| (e.app.clone(), (i != last).then_some(e.time)))
            .collect()
    };
    list(what, "save_history", &entries(a), &entries(b));
}

/// The entries of `a` that `b` lacks, counting repeats.
fn only<T: std::fmt::Debug>(a: &[T], b: &[T]) -> Vec<String> {
    let mut b: Vec<String> = b.iter().map(|x| format!("{x:?}")).collect();
    a.iter()
        .map(|x| format!("{x:?}"))
        .filter(|x| match b.iter().position(|y| y == x) {
            Some(i) => {
                b.swap_remove(i);
                false
            }
            None => true,
        })
        .collect()
}

/// What the shared checks do not look at.
fn everything_else(x: &Model, y: &Model, paths: [&str; 2], what: &str, saved: bool) {
    features(&x.features, &y.features, what);
    if x.selected_scene != y.selected_scene {
        common::report(format!(
            "{what}: selected scene: {:?} vs {:?}",
            x.selected_scene, y.selected_scene
        ));
    }
    // The entries of the option sets: by content.
    let attributes = |m: &Model| -> Vec<Attribute> {
        m.attributes
            .iter()
            .filter(|a| !saved || a.key != "LengthSnapLength")
            .cloned()
            .collect()
    };
    let (ax, ay) = (attributes(x), attributes(y));
    for a in only(&ax, &ay) {
        common::report(format!("{what}: attributes: only in the first: {a}"));
    }
    for a in only(&ay, &ax) {
        common::report(format!("{what}: attributes: only in the second: {a}"));
    }
    list(what, "fonts", &x.fonts, &y.fonts);
    if x.container == Container::Archive {
        let held = |path: &str| {
            let mut v = images(path);
            v.retain(|(name, _)| !saved || name != "watermarks/SketchUp.png");
            v
        };
        let (a, b) = (held(paths[0]), held(paths[1]));
        for i in only(&a, &b) {
            common::report(format!("{what}: images: only in the first: {i}"));
        }
        for i in only(&b, &a) {
            common::report(format!("{what}: images: only in the second: {i}"));
        }
    }
    list(what, "layer_links", &x.layer_links, &y.layer_links);
    list(what, "material_links", &x.material_links, &y.material_links);
    history(&x.save_history, &y.save_history, what, saved);
}

/// Run one group of shared checks. While listing, a check that cannot go
/// on past a difference ends its group and is listed too.
fn group(name: &str, check: impl FnOnce()) {
    if !common::listing() {
        return check();
    }
    if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)) {
        let text = e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        common::report(format!("{name}: stopped early: {text}"));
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
    if saved {
        common::SAVED_BY_SKETCHUP.store(true, Relaxed);
        common::SAVED_BY_2027.store(true, Relaxed);
        without_additions(&x, &mut y);
        as_saved(&mut x);
        as_saved(&mut y);
        y.units.length_snap_length = x.units.length_snap_length;
    }
    let every = x.container == y.container && (x.container == Container::Archive || saved);
    common::EVERY_SETTING.store(every, Relaxed);
    let archives = x.container == Container::Archive && y.container == Container::Archive;
    common::NO_PREVIEWS.store(archives, Relaxed);
    if listing {
        common::LISTING.store(true, Relaxed);
        std::panic::set_hook(Box::new(|_| {}));
    }
    let stream = x.container == Container::Stream;
    group("geometry", || {
        common::assert_equivalent_geometry(&x, &y, &what, stream)
    });
    group("settings", || {
        common::assert_equivalent_settings(&x, &y, &what, stream)
    });
    group("curves", || {
        common::assert_equivalent_curves(&x, &y, &what, stream)
    });
    if x.features_used() != y.features_used() {
        common::report(format!(
            "{what}: features: {:?} vs {:?}",
            x.features_used(),
            y.features_used()
        ));
    }
    if every {
        everything_else(&x, &y, [a, b], &what, saved);
    }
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
