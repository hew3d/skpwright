//! Values the archive writer derived where the file holds its own, written
//! as the file holds them (spec §16.4, §16.15). The census is the oracle.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;

use census::{census, show, Class};
use common::corpus_bytes;
use skpwright::unstable::raw::RawModel;
use skpwright::{Entities, Model, Release, WriteEnv, WriteOptions};

/// The losses of `file` whose path holds one of `paths`.
fn losses(file: &str, paths: &[&str]) -> Vec<String> {
    let c = census(&corpus_bytes(file), false, file).unwrap_or_else(|s| panic!("{file}: {s:?}"));
    c.diffs
        .iter()
        .filter(|d| matches!(d.class, Class::Loss) && paths.iter().any(|p| d.path.contains(p)))
        .map(|d| format!("{} {} -> {}", d.path, show(&d.source), show(&d.written)))
        .collect()
}

fn write(file: &str, release: Release) -> Vec<u8> {
    let m = Model::parse(&corpus_bytes(file)).unwrap();
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    m.to_bytes(&options).unwrap().bytes
}

fn sections(bytes: &[u8]) -> Vec<(String, String)> {
    let m = RawModel::parse(bytes).unwrap();
    m.geometry
        .iter()
        .flat_map(|r| &r.sections)
        .map(|s| (s.name.clone(), s.symbol.clone()))
        .collect()
}

#[test]
fn an_empty_section_plane_name_and_symbol_stay_empty() {
    let file = "pairs/webapp/box-sec-new.skp";
    let empty = (String::new(), String::new());
    assert_eq!(sections(&corpus_bytes(file)), [empty]);
    assert_eq!(losses(file, &["/445c/445e", "/445c/445f"]), [""; 0]);
}

/// A stream file before 2018 holds no name or symbol; the 2026 file
/// SketchUp saved from it (`corpus/2026/section-plane.skp`) holds the
/// numbered ones.
#[test]
fn a_section_plane_of_a_file_without_names_is_numbered() {
    let numbered = sections(&corpus_bytes("2026/section-plane.skp"));
    for release in [
        Release::R2018,
        Release::R2019,
        Release::R2020,
        Release::R2026,
    ] {
        let out = write("2017/section-plane.skp", release);
        assert_eq!(sections(&out), numbered, "{release:?}");
    }
}

#[test]
fn an_empty_page_display_name_stays_empty() {
    for file in ["2023/Mesa.skp", "2022/minecraft_torch.skp"] {
        assert_eq!(losses(file, &["/7148/7153"]), [""; 0], "{file}");
    }
}

#[test]
fn the_document_photo_of_a_stream_file_is_written() {
    for file in ["2013/match-photo.skp", "2018/match-photo.skp"] {
        assert_eq!(
            losses(file, &["File17.view_photo", "BackgroundImage17"]),
            [""; 0],
            "{file}"
        );
    }
}

/// The names and symbols of `m`'s planes as written at `release`.
fn written_sections(m: &Model, release: Release) -> Vec<(String, String)> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    sections(&m.to_bytes(&options).unwrap().bytes)
}

fn labels(planes: &[(&str, &str)]) -> Vec<(String, String)> {
    planes
        .iter()
        .map(|&(name, symbol)| (name.to_owned(), symbol.to_owned()))
        .collect()
}

/// SketchUp gives the plane it names `Section n` the symbol `n`
/// (`corpus/2018/section-plane.skp`, `corpus/2026/house-plus.skp`), so a
/// plane added to a model has both, in either container.
#[test]
fn an_added_section_plane_has_the_symbol_of_its_name() {
    let mut m = Model::new();
    m.add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -1.0])
        .unwrap();
    let one = labels(&[("Section 1", "1")]);
    assert_eq!(
        [Release::R2027, Release::R2018].map(|r| written_sections(&m, r)),
        [one.clone(), one]
    );
}

#[test]
fn added_section_planes_are_numbered_in_turn() {
    let mut m = Model::new();
    for offset in [-1.0, -2.0] {
        m.add_section_plane(Entities::Root, [0.0, 0.0, 1.0, offset])
            .unwrap();
    }
    let two = labels(&[("Section 1", "1"), ("Section 2", "2")]);
    assert_eq!(
        [Release::R2027, Release::R2018].map(|r| written_sections(&m, r)),
        [two.clone(), two]
    );
}

/// The plane of a stream file before 2018 has no name until it is written,
/// where it takes the number 1; an added plane follows it.
#[test]
fn a_section_plane_added_to_a_file_without_names_follows_its_planes() {
    let mut m = Model::parse(&corpus_bytes("2017/section-plane.skp")).unwrap();
    m.add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -1.0])
        .unwrap();
    assert_eq!(
        written_sections(&m, Release::R2027),
        labels(&[("Section 1", "1"), ("Section 2", "2")])
    );
}
