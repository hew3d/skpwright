//! A build with no row and no confirmed save (design "After W1", D): what
//! the writer set from the row it chose is identity, by build label; a lost
//! value or record never is.
//!
//! # Interface `tests/common/census.rs` provides
//!
//! ```ignore
//! /// Class `Identity` the losses that a build `label` (`Model::version`,
//! /// `{21.0.0}`) with no row explains: the meta values `0074`, `0077`,
//! /// `0079` changed or added, and the records listed for that label,
//! /// added only. The labels are the six of the design; no pattern.
//! /// `census` classes through it.
//! pub fn unlisted_build(label: &str, diffs: &mut [Difference]);
//! ```
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;

use census::*;
use common::corpus_bytes;
use skpwright::unstable::census::LeafValue;
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::ArchiveDocument;

const RECORD: &str = "model.dat/01f4/01fb/733c/7382";

fn class(label: &str, path: &str, source: Option<i128>, written: Option<i128>) -> Class {
    let mut d = [Difference {
        path: path.to_string(),
        owner: None,
        source: source.map(LeafValue::Int),
        written: written.map(LeafValue::Int),
        class: Class::Loss,
    }];
    unlisted_build(label, &mut d);
    d[0].class
}

#[test]
fn the_meta_values_the_writer_chose_are_identity() {
    for label in ["{21.0.0}", "{21.0.394}", "{26.0.433}"] {
        for tag in ["0074", "0077", "0079"] {
            let path = format!("meta/meta.dat/0064/{tag}");
            let got = class(label, &path, Some(1), Some(2));
            assert_eq!(got, Class::Identity, "{label} {tag} changed");
            let got = class(label, &path, None, Some(2));
            assert_eq!(got, Class::Identity, "{label} {tag} added");
            let got = class(label, &path, Some(1), None);
            assert_eq!(got, Class::Loss, "{label} {tag} lost");
        }
    }
}

#[test]
fn a_listed_record_added_is_identity_and_a_lost_or_changed_one_is_not() {
    assert_eq!(class("{21.0.0}", RECORD, None, Some(0)), Class::Identity);
    assert_eq!(class("{21.0.0}", RECORD, Some(0), None), Class::Loss);
    assert_eq!(class("{21.0.0}", RECORD, Some(1), Some(0)), Class::Loss);
}

#[test]
fn a_build_with_a_row_or_not_among_the_six_keeps_its_losses() {
    for label in ["{26.2.0}", "{21.1.0}", "{21.1.332}", "{27.0.267}", ""] {
        let meta = "meta/meta.dat/0064/0074";
        assert_eq!(class(label, meta, Some(1), Some(2)), Class::Loss, "{label}");
        assert_eq!(class(label, RECORD, None, Some(0)), Class::Loss, "{label}");
    }
}

#[test]
fn an_unlisted_record_or_another_value_is_not_identity() {
    for path in [
        "model.dat/01f4/01fb/733c/7399",
        "model.dat/01f4/01f9/1770/1771/157c/157e",
        "meta/meta.dat/0064/006a",
        "Edge17.drawbase.soft",
    ] {
        assert_eq!(
            class("{21.0.0}", path, None, Some(1)),
            Class::Loss,
            "{path}"
        );
        assert_eq!(
            class("{21.0.0}", path, Some(0), Some(1)),
            Class::Loss,
            "{path} changed"
        );
    }
}

/// `{21.1.0}` names a web build of revision 11, which has a row, and desktop
/// saves of revision 10, which have none.
#[test]
fn a_build_is_its_label_and_revision() {
    let class = |revision, path: &str, source: Option<i128>| {
        let mut d = [Difference {
            path: path.to_string(),
            owner: None,
            source: source.map(LeafValue::Int),
            written: Some(LeafValue::Int(11)),
            class: Class::Loss,
        }];
        unlisted_build_at("{21.1.0}", Some(revision), &mut d);
        d[0].class
    };
    let meta = "meta/meta.dat/0064/0074";
    let marker = "model.dat/01f4/01f6/1388/139e";
    assert_eq!(class(10, meta, Some(10)), Class::Identity);
    assert_eq!(class(10, marker, None), Class::Identity);
    assert_eq!(class(11, meta, Some(10)), Class::Loss);
    assert_eq!(class(11, marker, None), Class::Loss);
}

/// Label `{21.1.0}` has a row, a web build of revision 11. A file with that
/// label at revision 10 has none, and is written at the row of its release,
/// whose revision is not a value the write lost.
#[test]
fn a_revision_no_row_has_is_not_lost() {
    let mut d = ArchiveDocument::open(&corpus_bytes("2021/tool_holder_4.skp")).expect("opens");
    let mut meta = d.entry("meta/meta.dat").expect("meta.dat").to_vec();
    // The record 0x0074, of two bytes, holding 11.
    let stored = [0x74, 0, 2, 0, 0, 0, 11, 0];
    let found: Vec<usize> = (meta.windows(stored.len()).enumerate())
        .filter(|(_, w)| *w == stored)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(found.len(), 1, "the revision record");
    meta[found[0] + 6] = 10;
    d.set_entry("meta/meta.dat", meta);
    let bytes = d.write().expect("written");
    let m = RawModel::parse(&bytes).expect("reads");
    assert_eq!((m.version.as_str(), m.revision()), ("{21.1.0}", Some(10)));
    let census = census(&bytes, false, "revision 10")
        .unwrap_or_else(|skip| panic!("not compared: {skip:?}"));
    let lost: Vec<_> = (census.diffs.iter())
        .filter(|d| d.class == Class::Loss && d.path.starts_with("meta/meta.dat/0064/0074"))
        .collect();
    assert!(lost.is_empty(), "{lost:#x?}");
}
