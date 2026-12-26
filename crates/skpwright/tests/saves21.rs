//! Real files of releases 2021 to 2025 that are pinned but not committed.
//! With `SKPWRIGHT_SAVES21_DIR` naming the collection that holds them,
//! every hash `corpus/saves-2021-2025.sha256` lists (one bare SHA-256 per
//! line, in the order `tools/saves_facts.py --list` writes them) must be
//! found in the collection's `MANIFEST.tsv` by its hash, with that hash on
//! the file, verify with no foreign stream, repack to its own bytes and
//! read with no unknown record, no constant read as lost (another value in
//! a constant that is kept is no failure) and no unrecognized record or
//! entry carried. A missing or changed file is one collected
//! problem, reported with its hash and the path the manifest gives. Files
//! the list does not name are ignored. Unset, the test passes without
//! running.
mod common;
mod thumbs;

use std::path::{Path, PathBuf};

use common::{locate, read_manifest};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget, Body, Build, Record};
use skpwright::{CarriedFamily, Diagnostic, NoteKind, Release, WriteEnv, WriteOptions};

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
    let unknown = model.diagnostics.iter().find(|d| {
        matches!(d, Diagnostic::Skipped { class, .. }
            if class.starts_with("unknown ") || class.starts_with("constant"))
    });
    if let Some(d) = unknown {
        return Err(format!("{d:?}"));
    }
    // A carried record or entry has no diagnostic; a stream file has no
    // place for one, so a write to 2017 counts it.
    let options = WriteOptions::new()
        .release(Release::R2017)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    let written = model.to_bytes(&options).map_err(|e| e.to_string())?;
    let carried = written.notes.iter().find(|n| {
        matches!(
            n.kind(),
            NoteKind::CarriedValueReplaced(
                CarriedFamily::FileLevelRecord | CarriedFamily::ArchiveEntry
            )
        )
    });
    match carried {
        Some(n) => Err(format!("carried unrecognized content: {}", n.message())),
        None => Ok(()),
    }
}

/// The file of the list, `corpus/saves-2021-2025.sha256`.
fn list_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/saves-2021-2025.sha256")
}

/// The hashes the list pins, in list order. Read once per test.
fn listed() -> Vec<String> {
    let list = list_path();
    let text = std::fs::read_to_string(&list).unwrap_or_else(|e| panic!("{}: {e}", list.display()));
    text.lines()
        .map(|line| {
            assert!(
                line.len() == 64 && line.bytes().all(|b| b.is_ascii_hexdigit()),
                "{}: malformed line {line:?}",
                list.display()
            );
            line.to_string()
        })
        .collect()
}

/// The collection root and its manifest: (hash, path) pairs.
type Collection = (PathBuf, Vec<(String, String)>);

/// The collection root and its manifest, or `None` when
/// `SKPWRIGHT_SAVES21_DIR` is unset. An unreadable manifest is an error,
/// which the caller reports: it names the manifest file.
fn collection() -> Result<Option<Collection>, String> {
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return Ok(None);
    };
    let manifest = read_manifest(&root)?;
    Ok(Some((root, manifest)))
}

#[test]
fn every_pinned_save_of_2021_to_2025_reads_whole() {
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return;
    };
    let hashes = listed();
    assert!(
        !hashes.is_empty(),
        "{}: no files listed",
        list_path().display()
    );
    let mut problems = Vec::new();
    let manifest = read_manifest(&root).unwrap_or_else(|e| {
        problems.push(format!("manifest: {e}"));
        Vec::new()
    });
    for hash in &hashes {
        let Some(path) = locate(&manifest, hash) else {
            problems.push(format!("{hash}: no file of that hash in the manifest"));
            continue;
        };
        if let Err(e) = check(&root.join(path), hash) {
            problems.push(format!("{hash} ({path}): {e}"));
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
    let Some((root, manifest)) = collection().unwrap_or_else(|e| panic!("{e}")) else {
        return;
    };
    let mut checked = 0;
    let mut problems = Vec::new();
    for hash in listed() {
        let Some(path) = locate(&manifest, &hash) else {
            continue;
        };
        let rel = format!("{hash} ({path})");
        let Ok(data) = std::fs::read(root.join(path)) else {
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
    let Some((root, manifest)) = collection().unwrap_or_else(|e| panic!("{e}")) else {
        return;
    };
    let mut checked = 0;
    let mut problems = Vec::new();
    for hash in listed() {
        let Some(path) = locate(&manifest, &hash) else {
            continue;
        };
        let rel = format!("{hash} ({path})");
        let Ok(data) = std::fs::read(root.join(path)) else {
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
    let Some((root, manifest)) = collection().unwrap_or_else(|e| panic!("{e}")) else {
        return;
    };
    let mut checked = 0;
    let mut problems = Vec::new();
    for hash in listed() {
        let Some(path) = locate(&manifest, &hash) else {
            continue;
        };
        let rel = format!("{hash} ({path})");
        let Ok(data) = std::fs::read(root.join(path)) else {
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
