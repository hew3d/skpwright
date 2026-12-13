//! Real files of releases 2021 to 2025 that are pinned but not committed.
//! With `SKPWRIGHT_SAVES21_DIR` naming the collection that holds them,
//! every file `corpus/saves-2021-2025.sha256` lists
//! (`<sha256>`, two spaces, the path relative to the collection;
//! `tools/saves_facts.py` writes it) must be there with that hash, verify
//! with no foreign stream, repack to its own bytes and read with no
//! unknown record. Files the list does not name are ignored. Unset, the
//! test passes without running.
mod common;
mod thumbs;

use std::path::{Path, PathBuf};

use skpwright::{ArchiveTarget, Body, Build, Diagnostic, Document, Model, Record};

/// The first thing wrong with a listed file.
fn check(path: &Path, hash: &str) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    if common::sha256(&data) != hash {
        return Err("hash differs from the list".into());
    }
    let mut doc = Document::open(&data).map_err(|e| e.to_string())?;
    doc.verify(&data).map_err(|e| e.to_string())?;
    if let Some(name) = doc.foreign_streams().first() {
        return Err(format!("foreign stream {name}"));
    }
    doc.repack();
    if doc.write().map_err(|e| e.to_string())? != data {
        return Err("repack differs from the file".into());
    }
    let model = Model::parse(&data).map_err(|e| e.to_string())?;
    let unknown = model
        .diagnostics
        .iter()
        .find(|d| matches!(d, Diagnostic::Skipped { class, .. } if class.starts_with("unknown ")));
    match unknown {
        Some(d) => Err(format!("{d:?}")),
        None => Ok(()),
    }
}

#[test]
fn every_pinned_save_of_2021_to_2025_reads_whole() {
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return;
    };
    let list =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/saves-2021-2025.sha256");
    let text = std::fs::read_to_string(&list).unwrap_or_else(|e| panic!("{}: {e}", list.display()));
    assert!(!text.is_empty(), "{}: no files listed", list.display());
    let mut problems = Vec::new();
    for line in text.lines() {
        let (hash, rel) = line
            .split_once("  ")
            .unwrap_or_else(|| panic!("{}: malformed line {line:?}", list.display()));
        if let Err(e) = check(&root.join(rel), hash) {
            problems.push(format!("{rel}: {e}"));
        }
    }
    assert!(
        problems.is_empty(),
        "{} of the pinned files fail:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// A pinned {25.0.634} save with a JPEG model preview keeps those bytes when
/// it is rebuilt at its own row: the writer does not drop or replace them.
#[test]
fn a_pinned_25_0_634_save_keeps_its_jpeg_model_preview() {
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return;
    };
    let list =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/saves-2021-2025.sha256");
    let text = std::fs::read_to_string(&list).unwrap_or_else(|e| panic!("{}: {e}", list.display()));
    let mut checked = 0;
    let mut problems = Vec::new();
    for line in text.lines() {
        let Some((_, rel)) = line.split_once("  ") else {
            continue;
        };
        let Ok(data) = std::fs::read(root.join(rel)) else {
            continue;
        };
        let Ok(model) = Model::parse(&data) else {
            continue;
        };
        let Some(preview) = model.thumbnail.clone() else {
            continue;
        };
        // The version is kept with its braces: `{25.0.634}`.
        let version = model.version.trim_matches(|c| c == '{' || c == '}');
        if version != "25.0.634" || !preview.starts_with(&[0xFF, 0xD8, 0xFF]) {
            continue;
        }
        checked += 1;
        let Some(build) = Build::of_model(&model) else {
            problems.push(format!("{rel}: no build of its own row"));
            continue;
        };
        let (bytes, _) = model
            .to_archive(ArchiveTarget::Build(build))
            .unwrap_or_else(|e| panic!("{rel}: {e:?}"));
        let doc = Document::open(&bytes).unwrap_or_else(|e| panic!("{rel}: {e:?}"));
        if doc.entry("meta/model_thumbnail.png") != Some(preview.as_slice()) {
            problems.push(format!("{rel}: preview bytes differ after rebuild"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        checked > 0,
        "no pinned {{25.0.634}} save with a JPEG preview"
    );
}

/// The pairs of each option set (`0x61aa`), as the bytes of its `0x61ac`.
fn option_sets(data: &[u8]) -> Vec<(String, Vec<u8>)> {
    let tree = Document::open(data)
        .and_then(|mut d| d.tree())
        .expect("a tree");
    let mut list = &tree;
    for tag in [0x0200, 0x61A8, 0x61A9] {
        let Some(k) = kids(list).iter().find(|k| k.tag == tag) else {
            return Vec::new();
        };
        list = k;
    }
    kids(list)
        .iter()
        .filter(|s| s.tag == 0x61AA)
        .map(|s| {
            let child = |t| kids(s).iter().find(|k| k.tag == t).expect("a set");
            let mut pairs = Vec::new();
            child(0x61AC).write_into(&mut pairs);
            (child(0x61AB).text(), pairs)
        })
        .collect()
}

fn kids(r: &Record) -> &[Record] {
    match &r.body {
        Body::Kids(k) => k,
        Body::Leaf(_) => &[],
    }
}

/// A pinned save with `Print.*` pairs in `NamedOptions`, f32 values among
/// them, keeps what its sets hold when it is rebuilt at its own row. The row
/// decides which sets exist: only `PrintOptions` may come or go, empty when
/// it comes, and the order is kept when the names are the same.
#[test]
fn a_pinned_save_with_print_pairs_keeps_its_option_sets() {
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return;
    };
    let list =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/saves-2021-2025.sha256");
    let text = std::fs::read_to_string(&list).unwrap_or_else(|e| panic!("{}: {e}", list.display()));
    let mut checked = 0;
    let mut problems = Vec::new();
    for line in text.lines() {
        let Some((_, rel)) = line.split_once("  ") else {
            continue;
        };
        let Ok(data) = std::fs::read(root.join(rel)) else {
            continue;
        };
        let source = option_sets(&data);
        let print =
            |s: &(String, Vec<u8>)| s.0 == "NamedOptions" && s.1.windows(6).any(|w| w == b"Print.");
        if !source.iter().any(print) {
            continue;
        }
        checked += 1;
        let model = Model::parse(&data).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let Some(build) = Build::of_model(&model) else {
            problems.push(format!("{rel}: no build of its own row"));
            continue;
        };
        let (bytes, _) = model
            .to_archive(ArchiveTarget::Build(build))
            .unwrap_or_else(|e| panic!("{rel}: {e:?}"));
        let got = option_sets(&bytes);
        let same_names =
            got.len() == source.len() && got.iter().all(|g| source.iter().any(|s| s.0 == g.0));
        // The record of an empty list: a tag and a length of 0.
        let held = source
            .iter()
            .all(|s| got.contains(s) || (s.0 == "PrintOptions" && !same_names));
        let added = got
            .iter()
            .filter(|g| !source.iter().any(|s| s.0 == g.0))
            .all(|g| g.0 == "PrintOptions" && g.1.len() == 6);
        if !held || !added || (same_names && got != source) {
            let names = |s: &[(String, Vec<u8>)]| {
                s.iter()
                    .map(|s| (s.0.clone(), s.1.len()))
                    .collect::<Vec<_>>()
            };
            problems.push(format!(
                "{rel}: {:?} rebuilt as {:?}",
                names(&source),
                names(&got)
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(checked > 0, "no pinned save with Print pairs");
}

/// A pinned save with material previews keeps them when it is rebuilt at
/// its own row, on listed materials and layer materials alike.
#[test]
fn a_pinned_save_with_material_previews_keeps_them() {
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return;
    };
    let list =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/saves-2021-2025.sha256");
    let text = std::fs::read_to_string(&list).unwrap_or_else(|e| panic!("{}: {e}", list.display()));
    let mut checked = 0;
    let mut problems = Vec::new();
    for line in text.lines() {
        let Some((_, rel)) = line.split_once("  ") else {
            continue;
        };
        let Ok(data) = std::fs::read(root.join(rel)) else {
            continue;
        };
        if thumbs::preview_members(&data).is_empty() {
            continue;
        }
        let source = thumbs::previews(&data);
        if source.count() == 0 {
            continue;
        }
        checked += 1;
        let model = Model::parse(&data).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let Some(build) = Build::of_model(&model) else {
            problems.push(format!("{rel}: no build of its own row"));
            continue;
        };
        let (bytes, _) = model
            .to_archive(ArchiveTarget::Build(build))
            .unwrap_or_else(|e| panic!("{rel}: {e:?}"));
        let got = thumbs::previews(&bytes);
        if got != source {
            problems.push(format!(
                "{rel}: {} of {} previews after rebuild",
                got.count(),
                source.count()
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(checked > 0, "no pinned save with material previews");
}
