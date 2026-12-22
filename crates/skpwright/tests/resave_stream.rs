//! Opt-in acceptance check against SketchUp Make 2017 (`docs/WRITING.md`):
//! a 2017 file Skpwright wrote, opened and saved again by SketchUp, must
//! read back equivalent to the file Skpwright wrote, and the save must pass
//! the whole-file grammar. Point `SKPWRIGHT_RESAVE17_PAIRS` at a directory
//! holding `<name>.skp` (written by Skpwright) next to `<name>-resaved.skp`
//! (SketchUp's save of it); unset, the test passes vacuously.

mod common;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::StreamDocument;
use skpwright::{Container, Diagnostic};

#[test]
fn sketchup_2017_resaves_read_equivalent_to_what_skpwright_wrote() {
    let Some(dir) = std::env::var_os("SKPWRIGHT_RESAVE17_PAIRS") else {
        return;
    };
    common::SAVED_BY_SKETCHUP.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut pairs = Vec::new();
    for e in std::fs::read_dir(&dir).expect("SKPWRIGHT_RESAVE17_PAIRS directory") {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if let Some(stem) = name.strip_suffix("-resaved.skp") {
            let ours = p.with_file_name(format!("{stem}.skp"));
            if ours.exists() {
                pairs.push((ours, p.clone()));
            }
        }
    }
    pairs.sort();
    assert!(
        !pairs.is_empty(),
        "no <name>.skp / <name>-resaved.skp pairs in {dir:?}"
    );
    let mut failed = Vec::new();
    for (ours, theirs) in pairs {
        let what = theirs.file_name().unwrap().to_string_lossy().into_owned();
        let outcome = std::panic::catch_unwind(|| {
            let a = Model::read(&ours).unwrap_or_else(|e| panic!("{what}: {e}"));
            let b = Model::read(&theirs).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!(b.container, Container::Stream, "{what}");
            assert!(
                b.diagnostics
                    .iter()
                    .any(|d| matches!(d, Diagnostic::ContinuousWalk { .. })),
                "{what}: {:?}",
                b.diagnostics
            );
            StreamDocument::read(&theirs)
                .and_then(|d| d.verify())
                .unwrap_or_else(|e| panic!("{what}: {e}"));
            common::assert_equivalent_geometry(&a, &b, &what, true);
            common::assert_equivalent_settings(&a, &b, &what, true);
            common::assert_equivalent_curves(&a, &b, &what, true);
        });
        match outcome {
            Ok(()) => eprintln!("{what}: equivalent"),
            Err(_) => failed.push(what),
        }
    }
    assert!(failed.is_empty(), "re-saves that differ: {failed:?}");
}
