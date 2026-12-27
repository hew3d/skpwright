//! The draw-profiles-only setting (`0x7355`) of the 2021+ rendering record
//! follows the model: a file that holds it set reads true, writes true,
//! and its record holds the bytes the source holds.

mod common;
mod written;

use common::corpus_bytes;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::Release;
use written::*;

const PROFILES_ONLY: u16 = 0x7355;

fn source_bytes() -> Vec<u8> {
    corpus_bytes("2027/j-ro-profiles-only.skp")
}

#[test]
fn profiles_only_rebuilt_from_its_content_stays_true() {
    let src = Model::parse(&source_bytes()).unwrap();
    assert_eq!(src.rendering.as_ref().unwrap().profiles_only, Some(true));

    let (bytes, _) = write(&src, Release::R2027);
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(back.rendering.as_ref().unwrap().profiles_only, Some(true));

    let source_file = source_bytes();
    let source = root(&source_file);
    let rebuilt = root(&bytes);
    let real = leaf(only(view_rendering(&source), PROFILES_ONLY, "source"));
    let made = leaf(only(view_rendering(&rebuilt), PROFILES_ONLY, "rebuilt"));
    assert_eq!(made, real, "0x7355 of the rebuilt record");
    assert_eq!(real, [1u8].as_slice());
}

#[test]
fn profiles_only_false_writes_zero() {
    let mut m = Model::parse(&source_bytes()).unwrap();
    m.rendering.as_mut().unwrap().profiles_only = Some(false);
    let (bytes, _) = write(&m, Release::R2027);
    let rebuilt = root(&bytes);
    let made = leaf(only(view_rendering(&rebuilt), PROFILES_ONLY, "rebuilt"));
    assert_eq!(made, [0u8].as_slice());
}

#[test]
fn profiles_only_set_on_a_box_writes_one_in_each_2026_container() {
    for release in [Release::R2026, Release::R2027] {
        let mut m = common::model("2017/box.skp");
        let ro = m.rendering.get_or_insert_with(Default::default);
        ro.profiles_only = Some(true);
        let (bytes, _) = write(&m, release);
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(
            back.rendering.unwrap().profiles_only,
            Some(true),
            "{release:?}"
        );
        let made = root(&bytes);
        let rec = leaf(only(view_rendering(&made), PROFILES_ONLY, "box"));
        assert_eq!(rec, [1u8].as_slice(), "{release:?}");
    }
}
