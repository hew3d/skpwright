//! A layer's colour alpha is stored by the stream container only: the 2026
//! container holds none (SKP_FORMAT §16.6), so a layer of alpha 0 is written
//! opaque there and compares equal to its source apart from the alpha.

mod common;

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::{Release, WriteOptions};

fn source() -> Model {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017/layers.skp");
    let mut m = Model::read(p).unwrap();
    assert!(m.layers.len() > 1);
    m.layers[1].rgba[3] = 0;
    m
}

#[test]
fn alpha_zero_survives_2017_only() {
    let a = source();
    let bytes = a
        .to_bytes(&WriteOptions::new().release(Release::R2017))
        .unwrap()
        .bytes;
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(back.layers[1].rgba[3], 0);
    common::assert_equivalent_geometry(&a, &back, "2017", true);

    let bytes = a
        .to_bytes(&WriteOptions::new().release(Release::R2026))
        .unwrap()
        .bytes;
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(back.layers[1].rgba[3], 255);
    common::assert_equivalent_geometry(&a, &back, "2026", true);
}
