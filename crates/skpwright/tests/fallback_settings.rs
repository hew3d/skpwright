//! The display settings of a stream file that the grammar refuses, so that
//! the fallback reads it (SKP_FORMAT §14.4). Every file is a corpus file
//! with bytes after its last record, which the grammar refuses and the
//! fallback passes over.
//!
//! The block of releases 3 to 5 lacks parts that release 2017 has, and the
//! fallback reads it by the offsets of 2017: below release 6 it gives no
//! display settings and says so. At releases 4 and 5 it reads whether the
//! document shows its shadows, and the document's camera, at the release's
//! own offsets. A release 3 file holds the camera in place, with no class
//! name to find it by: there the fallback gives no camera, and shadows that
//! are not displayed whatever the file says. From release 6 what it gives is
//! held in `tests/data/fallback-display.txt`; `SKPWRIGHT_BLESS=1`
//! writes it again.

#![cfg(feature = "unstable")]

use std::fmt::Write;
use std::path::PathBuf;

use skpwright::unstable::raw::RawModel;
use skpwright::{Diagnostic, Model, Release, WriteEnv, WriteOptions};

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The `.skp` files of a corpus directory, by name.
fn files(release: &str) -> Vec<(String, Vec<u8>)> {
    let dir = manifest().join("../../corpus").join(release);
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{release}: {e}"))
        .map(|e| e.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .map(|p| {
            let name = p.file_name().expect("a name").to_string_lossy();
            let bytes = std::fs::read(&p).expect("reading");
            (format!("{release}/{name}"), bytes)
        })
        .collect();
    out.sort();
    assert!(!out.is_empty(), "{release}: no files");
    out
}

/// Read `bytes` by the fallback.
fn forced(name: &str, mut bytes: Vec<u8>) -> RawModel {
    bytes.extend([0; 2048]);
    let m = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(
        m.diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::WholeFileRefused { .. })),
        "{name}: the grammar did not refuse the file: {:?}",
        m.diagnostics
    );
    m
}

/// A diagnostic, other than the grammar's refusal, that names the display
/// settings.
fn says_display_settings(m: &RawModel) -> bool {
    m.diagnostics
        .iter()
        .filter(|d| !matches!(d, Diagnostic::WholeFileRefused { .. }))
        .any(|d| {
            format!("{d:?}")
                .to_lowercase()
                .replace([' ', '_'], "")
                .contains("displaysettings")
        })
}

#[test]
fn no_display_settings_from_the_fallback_below_release_6() {
    let mut wrong = Vec::new();
    for release in ["3", "4", "5"] {
        for (name, bytes) in files(release) {
            let m = forced(&name, bytes);
            if m.rendering.is_some() {
                wrong.push(format!("{name}: the model has display settings"));
            }
            if m.scenes.iter().any(|s| s.rendering.is_some()) {
                wrong.push(format!("{name}: a scene has display settings"));
            }
            if !says_display_settings(&m) {
                wrong.push(format!("{name}: no diagnostic: {:?}", m.diagnostics));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// FNV-1a.
fn print(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

#[test]
fn the_fallback_from_release_6_reads_the_display_settings_as_before() {
    let mut now = String::new();
    for release in [
        "6", "7", "8", "2013", "2014", "2015", "2016", "2017", "2018", "2019", "2020",
    ] {
        for (name, bytes) in files(release) {
            let m = forced(&name, bytes);
            let scenes: Vec<_> = m.scenes.iter().map(|s| &s.rendering).collect();
            let of_model = format!("{:?}", m.rendering);
            let of_scenes = format!("{scenes:?}");
            writeln!(
                now,
                "{name} {} {:016x} {} {:016x}",
                if m.rendering.is_some() { "set" } else { "none" },
                print(&of_model),
                scenes.iter().filter(|r| r.is_some()).count(),
                print(&of_scenes),
            )
            .expect("writing to a string");
        }
    }
    let path = manifest().join("tests/data/fallback-display.txt");
    if std::env::var_os("SKPWRIGHT_BLESS").is_some() {
        std::fs::write(&path, &now).expect("writing");
    }
    let held = std::fs::read_to_string(&path).expect("the held prints");
    for (held, now) in held.lines().zip(now.lines()) {
        assert_eq!(now, held);
    }
    assert_eq!(now.lines().count(), held.lines().count());
}

/// What the grammar and the fallback read of one file differ in: the shadow
/// settings, of the model and of each scene the fallback reads, and the
/// document camera, where the fallback finds one.
fn differences(name: &str, bytes: Vec<u8>) -> Vec<String> {
    let g = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
    let f = forced(name, bytes);
    let mut out = Vec::new();
    // The fallback finds no shadow record in these, at releases 3 to 5.
    let no_record = f.shadows.is_none() && name.ends_with("annotation-order.skp");
    if f.shadows != g.shadows && !no_record {
        out.push(format!(
            "{name}: shadows, displayed {:?}, grammar {:?}",
            f.shadows.as_ref().map(|s| s.displayed),
            g.shadows.as_ref().map(|s| s.displayed),
        ));
    }
    for scene in &f.scenes {
        let of_grammar = g.scenes.iter().find(|s| s.name == scene.name);
        if of_grammar.map(|s| &s.shadows) != Some(&scene.shadows) {
            out.push(format!("{name}: scene {} shadows", scene.name));
        }
    }
    if f.camera.is_some() && f.camera != g.camera {
        out.push(format!("{name}: camera {:?}", f.camera));
    }
    out
}

#[test]
fn the_fallback_at_releases_4_and_5_reads_shadows_and_camera_as_the_grammar() {
    let mut wrong = Vec::new();
    // The files of release 3 agree because none shows its shadows; their
    // cameras are not compared, as the fallback finds none.
    for release in ["3", "4", "5"] {
        for (name, bytes) in files(release) {
            wrong.extend(differences(&name, bytes));
        }
    }
    // A document that shows its shadows: no corpus file of these releases
    // does.
    let source =
        std::fs::read(manifest().join("../../corpus/2017/two-scenes.skp")).expect("reading");
    let mut raw = RawModel::parse(&source).expect("parsing");
    raw.shadows.as_mut().expect("shadow settings").displayed = true;
    let model = Model::from_raw(raw);
    for release in [Release::R4, Release::R5] {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(1_700_000_000, 7))
            .unchecked();
        let bytes = model.to_bytes(&options).expect("writing").bytes;
        let name = format!("two-scenes as {release:?}");
        let g = RawModel::parse(&bytes).expect("parsing");
        assert_eq!(g.shadows.map(|s| s.displayed), Some(true), "{name}");
        wrong.extend(differences(&name, bytes));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
