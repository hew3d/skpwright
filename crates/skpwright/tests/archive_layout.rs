//! The order of archive members and the empty watermark list, as real saves
//! write them.

mod common;
mod written;

use common::{corpus_bytes, model};
use skpwright::Release;
use written::*;

fn names(bytes: &[u8]) -> Vec<String> {
    doc(bytes)
        .entry_names()
        .iter()
        .map(|n| n.to_string())
        .collect()
}

fn places(names: &[String], dir: &str) -> Vec<usize> {
    let out: Vec<usize> = (0..names.len())
        .filter(|&i| names[i].starts_with(dir))
        .collect();
    assert!(!out.is_empty(), "no {dir} in {names:?}");
    out
}

/// Every member of `dir` stands after those of `before` and ahead of those
/// of `after`.
fn assert_between(names: &[String], before: &str, dir: &str, after: &str) {
    let d = places(names, dir);
    assert!(
        places(names, before).iter().all(|i| *i < d[0]),
        "{dir} before {before}: {names:?}"
    );
    assert!(
        places(names, after).iter().all(|i| i > d.last().unwrap()),
        "{dir} after {after}: {names:?}"
    );
}

#[test]
fn environments_stand_between_styles_and_classifications() {
    let file = "2027/g-env.skp";
    let source = names(&corpus_bytes(file));
    let (bytes, _) = write(&model(file), Release::R2027);
    let w = names(&bytes);
    assert_between(&w, "styles/", "environments/", "classifications/");
    let of = |n: &[String]| -> Vec<String> {
        places(n, "environments/")
            .iter()
            .map(|&i| n[i].clone())
            .collect()
    };
    assert_eq!(of(&w), of(&source));
}

#[test]
fn matched_photos_stand_between_materials_and_watermarks() {
    let m = model("2026/match-photo.skp");
    for release in [Release::R2026, Release::R2027] {
        let (bytes, _) = write(&m, release);
        assert_between(
            &names(&bytes),
            "materials/",
            "matched_photos/",
            "watermarks/",
        );
    }
}

#[test]
fn a_style_without_a_watermark_holds_an_empty_list_at_26_and_27() {
    let m = model("2017/box.skp");
    for release in [Release::R2025, Release::R2026, Release::R2027] {
        let (bytes, _) = write(&m, release);
        for (folder, xml) in styles(&bytes) {
            let list = item(&xml, 5001).expect("5001");
            assert!(
                list.contains("<n0:wmlist count=\"0\"/>"),
                "{release:?} {folder}: {list}"
            );
        }
    }
}
