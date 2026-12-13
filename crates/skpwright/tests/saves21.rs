//! Real files of releases 2021 to 2025 that are pinned but not committed.
//! With `SKPWRIGHT_SAVES21_DIR` naming the collection that holds them,
//! every file `corpus/saves-2021-2025.sha256` lists
//! (`<sha256>`, two spaces, the path relative to the collection;
//! `tools/saves_facts.py` writes it) must be there with that hash, verify
//! with no foreign stream, repack to its own bytes and read with no
//! unknown record. Files the list does not name are ignored. Unset, the
//! test passes without running.
mod common;

use std::path::{Path, PathBuf};

use skpwright::{ArchiveTarget, Build, Diagnostic, Document, Model};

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
