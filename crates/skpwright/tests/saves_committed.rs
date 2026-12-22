//! The committed saves of releases 2021 to 2025 (`corpus/2021` to
//! `corpus/2025`): each is the file its directory's README describes,
//! verifies, repacks and rewrites to its own bytes and reads with no
//! unknown record.

mod common;

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::{Container, Diagnostic, Release};

const YEARS: [&str; 5] = ["2021", "2022", "2023", "2024", "2025"];

/// A row of the first table of a year's README.
struct Row {
    name: String,
    rel: String,
    sha256: String,
    label: String,
    revision: u16,
    line: String,
}

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// The files the README of `year` lists, held against the directory: the
/// two name the same `.skp` files.
fn rows(year: &str) -> Vec<Row> {
    let dir = corpus().join(year);
    let readme = std::fs::read_to_string(dir.join("README.md"))
        .unwrap_or_else(|e| panic!("{year}/README.md: {e}"));
    let rows: Vec<Row> = readme
        .lines()
        .filter_map(|line| {
            // file, origin, author, license, sha256, label, revision, line
            let cells: Vec<&str> = line.trim().trim_matches('|').split('|').collect();
            if cells.len() != 8 {
                return None;
            }
            let cell = |i: usize| cells[i].trim().trim_matches('`').to_string();
            let name = cell(0);
            if !name.ends_with(".skp") {
                return None;
            }
            Some(Row {
                rel: format!("{year}/{name}"),
                sha256: cell(4),
                label: cell(5),
                revision: cell(6)
                    .parse()
                    .unwrap_or_else(|e| panic!("{year}/{name}: revision: {e}")),
                line: cell(7),
                name,
            })
        })
        .collect();

    let mut listed: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
    listed.sort();
    let mut present: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{year}: {e}"))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    present.sort();
    assert_eq!(listed, present, "corpus/{year} and its README");
    assert!(present.len() >= 3, "corpus/{year}: {present:?}");
    rows
}

fn all_rows() -> Vec<Row> {
    YEARS.iter().flat_map(|y| rows(y)).collect()
}

#[test]
fn every_committed_save_is_what_its_readme_says() {
    for row in all_rows() {
        let d = common::corpus_bytes(&row.rel);
        let rel = &row.rel;
        assert_eq!(common::sha256(&d), row.sha256, "{rel}");
        assert_eq!(skpwright::detect_container(&d), Container::Archive, "{rel}");
        let (version, guid) =
            skpwright::unstable::header_info(&d).unwrap_or_else(|| panic!("{rel}"));
        assert_eq!(version, row.label, "{rel}");
        assert_eq!(guid, None, "{rel}");
        let m = Model::parse(&d).unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert_eq!(m.version, row.label, "{rel}");
        assert_eq!(m.revision(), Some(row.revision), "{rel}");
        let app = &m
            .save_history()
            .last()
            .unwrap_or_else(|| panic!("{rel}"))
            .app;
        let label = row.label.trim_start_matches('{').trim_end_matches('}');
        match row.line.as_str() {
            "desktop" => assert!(
                app.starts_with("SketchUp Client (") && app.ends_with(&format!(") {label}")),
                "{rel}: {app}"
            ),
            "web" => assert_eq!(app, "SketchUp Web", "{rel}"),
            other => panic!("{rel}: line {other}"),
        }
    }
}

#[test]
fn every_committed_save_verifies_and_repacks_to_itself() {
    for row in all_rows() {
        let rel = &row.rel;
        let d = common::corpus_bytes(rel);
        skpwright::verify(&d).unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert!(skpwright::repack(&d).unwrap() == d, "{rel}");
        let mut doc = Document::open(&d).unwrap_or_else(|e| panic!("{rel}: {e}"));
        doc.verify(&d).unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert!(doc.foreign_streams().is_empty(), "{rel}");
        assert!(doc.write().unwrap() == d, "{rel}: copy differs");
        doc.repack();
        assert!(doc.write().unwrap() == d, "{rel}: repack differs");
    }
}

/// The record tree read and put back writes the file it came from.
#[test]
fn every_committed_save_rewrites_to_itself() {
    for row in all_rows() {
        let rel = &row.rel;
        let d = common::corpus_bytes(rel);
        let mut doc = Document::open(&d).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let tree = doc.tree().unwrap_or_else(|e| panic!("{rel}: {e}"));
        doc.set_tree(&tree);
        let out = doc.write().unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert!(out == d, "{rel}: re-serialized tree differs");
        assert!(doc.notes().is_empty(), "{rel}: {:?}", doc.notes());
    }
}

#[test]
fn every_committed_save_reads_with_no_unknown_record() {
    for row in all_rows() {
        let m = common::model(&row.rel);
        let unknown: Vec<&Diagnostic> = m
            .diagnostics
            .iter()
            .filter(
                |d| matches!(d, Diagnostic::Skipped { class, .. } if class.starts_with("unknown ")),
            )
            .collect();
        assert!(unknown.is_empty(), "{}: {unknown:?}", row.rel);
        assert!(!m.geometry.is_empty(), "{}", row.rel);
    }
}

/// An archive model holds persistent ids: a stream release without them
/// says so, one with them does not.
#[test]
fn a_committed_save_converts_to_a_stream_release() {
    let mut with_ids = 0;
    for row in all_rows() {
        let rel = &row.rel;
        let m = common::model(rel);
        // A seed model may hold no entity at all, and so no id to lose.
        let ids = m.geometry.iter().any(|g| {
            g.mesh.vertex_pids.iter().any(|&p| p > 0) || g.placed.iter().any(|p| p.pid > 0)
        });
        with_ids += usize::from(ids);
        for (release, loses) in [(Release::R2017, false), (Release::R2016, true)] {
            let written = m
                .to_bytes(&skpwright::WriteOptions::new().release(release))
                .unwrap_or_else(|e| panic!("{rel}: {e}"));
            let (bytes, notes) = (
                written.bytes,
                written
                    .notes
                    .iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>(),
            );
            if ids || !loses {
                assert_eq!(
                    notes.iter().any(|n| n.contains("persistent ids")),
                    loses,
                    "{rel}: {notes:?}"
                );
            }
            let back = Model::parse(&bytes).unwrap_or_else(|e| panic!("{rel}: {e}"));
            assert_eq!(back.release(), Some(release), "{rel}");
        }
    }
    assert!(with_ids > 15, "{with_ids} files hold persistent ids");
}
