//! A watermark's stored time of zero is written as read; a watermark with
//! no time that was not read takes the time of writing.
#![cfg(feature = "unstable")]

mod common;

#[path = "common/census.rs"]
mod census;

use common::corpus_bytes;
use skpwright::unstable::raw::RawModel;
use skpwright::{Model, Release, Watermark, WriteEnv, WriteOptions};

const NOW: u32 = 1_700_000_000;
const RELEASES: [Release; 2] = [Release::R2017, Release::LATEST];

/// A file written at `release` with the clock at `now`.
fn write(m: &RawModel, release: Release, now: u32) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(now, 0))
        .unchecked();
    Model::from_raw(m.clone())
        .to_bytes(&options)
        .expect("written")
        .bytes
}

/// The times of the current view's watermarks, then of each style's.
fn times(m: &RawModel) -> (Vec<u32>, Vec<u32>) {
    let styles = m.styles.iter().flat_map(|s| &s.watermarks);
    (
        m.watermarks.iter().map(|w| w.time).collect(),
        styles.map(|w| w.time).collect(),
    )
}

/// A file of `release` whose watermarks, of a style and of the current
/// view, store the time 0.
fn stored_zero(release: Release) -> Vec<u8> {
    let mut m = RawModel::parse(&corpus_bytes("pairs/make2017/style-wm-pos-9.skp")).unwrap();
    assert!(!m.watermarks.is_empty() && !m.styles.is_empty());
    m.styles[0].watermarks = m.watermarks.clone();
    m.watermarks.iter_mut().for_each(|w| w.time = 0);
    for s in &mut m.styles {
        s.watermarks.iter_mut().for_each(|w| w.time = 0);
    }
    let bytes = write(&m, release, 0);
    let (current, styles) = times(&RawModel::parse(&bytes).unwrap());
    assert!(!current.is_empty() && !styles.is_empty());
    assert!(current.iter().chain(&styles).all(|&t| t == 0));
    bytes
}

#[test]
fn a_stored_time_of_zero_is_written_as_read() {
    for release in RELEASES {
        let mut m = RawModel::parse(&stored_zero(release)).unwrap();
        let was = times(&m);
        for _ in 0..2 {
            let again = RawModel::parse(&write(&m, release, NOW)).unwrap();
            assert_eq!(times(&again), was, "{release:?}");
            m = again;
        }
        // Another setting of the watermark changes; its time does not.
        m.watermarks[0].blend = 0.25;
        let again = RawModel::parse(&write(&m, release, NOW)).unwrap();
        assert_eq!(again.watermarks[0].time, 0, "{release:?}");
    }
}

#[test]
fn an_added_watermark_takes_the_time_of_writing() {
    for release in RELEASES {
        let read = RawModel::parse(&stored_zero(release)).unwrap();
        let held = read.watermarks.len();
        let mut new = read.watermarks[0].clone();
        new.name = "added".into();
        let mut m = Model::from_raw(read);
        m.add_watermark(new).unwrap();
        m.add_watermark(Watermark {
            name: "bare".into(),
            ..m.as_raw().watermarks[0].clone()
        })
        .unwrap();
        let again = RawModel::parse(&write(m.as_raw(), release, NOW)).unwrap();
        for (i, w) in again.watermarks.iter().enumerate() {
            let want = if w.name == "added" || w.name == "bare" {
                NOW
            } else {
                0
            };
            assert_eq!(w.time, want, "{release:?} watermark {i} of {held}");
        }
    }
}

#[test]
fn the_census_sees_a_stored_zero() {
    for release in RELEASES {
        let bytes = stored_zero(release);
        let found = census::census(&bytes, false, "watermark-time-zero.skp")
            .unwrap_or_else(|_| panic!("census of {release:?}"));
        let lost: Vec<_> = (found.diffs.iter())
            .filter(|d| d.class == census::Class::Loss)
            .collect();
        assert!(
            lost.is_empty(),
            "{release:?}: {:#?}",
            &lost[..lost.len().min(5)]
        );
    }
}
