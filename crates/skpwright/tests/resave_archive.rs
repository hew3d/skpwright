//! Opt-in acceptance check against SketchUp itself (`docs/WRITING.md`):
//! a file Skpwright wrote, opened and re-saved by SketchUp, must read back
//! equivalent to the file Skpwright wrote. Point `SKPWRIGHT_RESAVE_PAIRS` at
//! a directory holding `<name>.skp` (written by Skpwright) next to
//! `<name>-resaved.skp` (SketchUp's save of it); unset, the test passes
//! vacuously. The re-saves are not committed: SketchUp adds its own
//! watermark and thumbnails, and they are large.

mod common;

use skpwright::unstable::raw::RawModel as Model;

#[test]
fn sketchup_resaves_read_equivalent_to_what_skpwright_wrote() {
    let Some(dir) = std::env::var_os("SKPWRIGHT_RESAVE_PAIRS") else {
        return;
    };
    common::SAVED_BY_SKETCHUP.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut pairs = Vec::new();
    for e in std::fs::read_dir(&dir).expect("SKPWRIGHT_RESAVE_PAIRS directory") {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if let Some(stem) = name.strip_suffix("-resaved.skp") {
            let ours = p.with_file_name(format!("{stem}.skp"));
            if ours.exists() {
                pairs.push((ours, p.clone()));
            }
        }
    }
    assert!(
        !pairs.is_empty(),
        "no <name>.skp / <name>-resaved.skp pairs in {dir:?}"
    );
    for (ours, theirs) in pairs {
        let what = theirs.file_name().unwrap().to_string_lossy().into_owned();
        let a = Model::read(&ours).unwrap_or_else(|e| panic!("{what}: {e}"));
        let b = Model::read(&theirs).unwrap_or_else(|e| panic!("{what}: {e}"));
        common::assert_equivalent_geometry(&a, &b, &what, false);
        common::assert_equivalent_settings(&a, &b, &what, false);
        common::assert_equivalent_curves(&a, &b, &what, false);
    }
}
