//! The rebuild function of D9 builds with default features only, so it
//! uses no `unstable` item. One file of each of six corpus directories.

use std::path::PathBuf;

use skpwright::{Entities, Model, Release, WriteEnv, WriteOptions};

#[path = "support/rebuild.rs"]
mod rebuild;

/// The faces and edges of the model's own entities and of each definition,
/// sorted, and the number of instances among them.
fn shape(m: &Model) -> (Vec<(usize, usize)>, usize) {
    let all = std::iter::once(Entities::Root).chain(m.definitions().map(Entities::Definition));
    let mut sizes = Vec::new();
    let mut instances = 0;
    for within in all {
        sizes.push((m.faces(within).count(), m.edges(within).count()));
        instances += m.instances(within).count();
    }
    sizes.sort_unstable();
    (sizes, instances)
}

fn rebuilds(rel: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    let source = Model::read(&path).unwrap_or_else(|e| panic!("{rel}: {e}"));
    let rebuilt = rebuild::rebuild_through_api(&source).unwrap_or_else(|e| panic!("{rel}: {e}"));
    assert_eq!(shape(&source), shape(&rebuilt), "{rel}");
    for release in [Release::R2017, Release::LATEST] {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(0, 0))
            .unchecked();
        let written = rebuilt
            .to_bytes(&options)
            .unwrap_or_else(|e| panic!("{rel}: {e}"));
        let back = Model::parse(&written.bytes).unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert_eq!(shape(&source), shape(&back), "{rel}");
    }
}

#[test]
fn a_file_of_2017_is_rebuilt() {
    rebuilds("2017/box-component-two-instances.skp");
}

#[test]
fn a_file_of_2026_is_rebuilt() {
    rebuilds("2026/box-group.skp");
}

#[test]
fn a_file_of_2027_is_rebuilt() {
    rebuilds("2027/f-layer-folder.skp");
}

#[test]
fn a_file_of_release_3_is_rebuilt() {
    rebuilds("3/face-with-hole.skp");
}

#[test]
fn a_file_of_2020_is_rebuilt() {
    rebuilds("2020/layer-folders-nested.skp");
}

#[test]
fn a_file_of_2021_is_rebuilt() {
    rebuilds("2021/fanfoot.skp");
}
