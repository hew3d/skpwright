//! Releases 3 and 4 hold no endpoints part in the display settings, and
//! releases before 6 hold no arrow word for a dimension (§14). A file of
//! those releases reads the endpoints length as SketchUp does (5), not as
//! the default document's (7), and a dimension's arrow as 1, the value a new
//! dimension starts with, not 0.

use std::path::{Path, PathBuf};

use skpwright::{Entities, Model};

fn corpus(release: &str) -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(release);
    let mut out: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .collect();
    out.sort();
    out
}

/// The root and every definition, where a dimension can sit.
fn containers(m: &Model) -> Vec<Entities> {
    std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .collect()
}

#[test]
fn releases_without_the_parts_read_the_sketchup_values() {
    let mut dimensions = 0;
    for release in ["3", "4", "5"] {
        for path in corpus(release) {
            let m = Model::read(&path).unwrap();
            let ro = m.rendering().expect("display settings");
            if release != "5" {
                assert_eq!(
                    ro.endpoints_length,
                    5,
                    "{}: endpoints length",
                    path.display()
                );
            }
            for c in containers(&m) {
                for d in m.dimensions(c) {
                    dimensions += 1;
                    assert_eq!(
                        m.dimension(d).unwrap().arrow(),
                        1,
                        "{}: dimension arrow",
                        path.display()
                    );
                }
                for d in m.radial_dimensions(c) {
                    dimensions += 1;
                    assert_eq!(
                        m.radial_dimension(d).unwrap().arrow(),
                        1,
                        "{}: radial dimension arrow",
                        path.display()
                    );
                }
            }
        }
    }
    assert!(dimensions > 0, "the release 3 to 5 corpus holds dimensions");
}
