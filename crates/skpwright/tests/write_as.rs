//! `Model::write` / `to_bytes` / `release`: a model written as a
//! release before 2017 names it, reports what the release cannot hold,
//! and reads back; 2017 -> 2016 -> 2015 -> 2017 describes one model.

mod common;

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::Release;

fn corpus(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

fn round(m: &Model, r: Release, what: &str) -> Model {
    let bytes = m
        .to_bytes(&skpwright::WriteOptions::new().release(r))
        .unwrap_or_else(|e| panic!("{what}: {e}"))
        .bytes;
    let b = Model::parse(&bytes).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(b.release(), Some(r), "{what}");
    b
}

#[test]
fn a_model_knows_its_release() {
    let m = Model::read(corpus("2017/box.skp")).unwrap();
    assert_eq!(m.release(), Some(Release::R2017));
    let m = Model::read(corpus("2016/box.skp")).unwrap();
    assert_eq!(m.release(), Some(Release::R2016));
    let m = Model::read(corpus("2026/box.skp")).unwrap();
    assert_eq!(m.release(), Some(Release::R2026));
    assert_eq!(Model::default().release(), None);
}

#[test]
fn a_model_steps_down_and_back_up() {
    for name in ["box.skp", "layers.skp", "instance-scaled.skp", "arc.skp"] {
        let a = Model::read(corpus("2017").join(name)).unwrap();
        let b = round(&a, Release::R2016, name);
        let c = round(&b, Release::R2015, name);
        let d = round(&c, Release::R2017, name);
        for (x, y, what) in [(&a, &b, "2016"), (&b, &c, "2015"), (&c, &d, "2017")] {
            let what = format!("{name} -> {what}");
            common::assert_equivalent_geometry(x, y, &what, true);
            common::assert_equivalent_settings(x, y, &what, true);
        }
        common::assert_equivalent_geometry(&a, &d, name, true);
    }
}

#[test]
fn the_notes_say_what_a_release_cannot_hold() {
    let m = Model::read(corpus("2017/box.skp")).unwrap();
    let notes = m
        .to_bytes(&skpwright::WriteOptions::new().release(Release::R2016))
        .unwrap()
        .notes
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>();
    assert!(
        notes.iter().any(|n| n.contains("persistent ids")),
        "{notes:?}"
    );
    // Its own ids are slots, not ids anyone saved: nothing to report.
    let m16 = Model::read(corpus("2016/box.skp")).unwrap();
    let notes = m16
        .to_bytes(&skpwright::WriteOptions::new().release(Release::R2015))
        .unwrap()
        .notes
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>();
    assert!(notes.is_empty(), "{notes:?}");
    // A release with ids loses none.
    let notes = m
        .to_bytes(&skpwright::WriteOptions::new().release(Release::R2017))
        .unwrap()
        .notes
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>();
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn write_writes_the_file_and_returns_the_notes() {
    let m = Model::read(corpus("2017/box.skp")).unwrap();
    let path = std::env::temp_dir().join(format!("skpwright-write-as-{}.skp", std::process::id()));
    let notes = m
        .write(
            &path,
            &skpwright::WriteOptions::new().release(Release::R2015),
        )
        .unwrap();
    let b = Model::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(b.release(), Some(Release::R2015));
    assert!(!notes.is_empty());
}
