//! Objects that share one persistent id, each mapped to the occurrence the
//! written file holds for its entity, so that equal ones are not paired at
//! random.
//!
//! # Interface `skpwright::unstable::census` provides
//!
//! ```ignore
//! /// As `per_occurrence`, with the written file's `occurrences`: a source
//! /// occurrence whose entity is a written occurrence maps to that one's
//! /// owner; the others as `per_occurrence` maps them.
//! pub fn per_occurrence_written(ids: &WriteIds, source: &[Occurrence],
//!     written: &[Occurrence]) -> IdMap;
//! ```
//!
//! `census` uses it with the occurrences of the file it wrote.
#![cfg(feature = "unstable")]

mod common;

use std::collections::BTreeMap;

use common::corpus_bytes;
use skpwright::unstable::census::{
    occurrences, per_occurrence_written, Occurrence, Replaced, WriteIds, LOCAL,
};
use skpwright::Owner;

fn occ(definition: usize, owner: u32, pid: u32) -> Occurrence {
    Occurrence {
        entity: Owner::Definition(definition),
        owner: LOCAL + owner,
        pid,
    }
}

#[test]
fn holders_that_both_keep_an_id_map_to_their_own_occurrence() {
    let source = [occ(0, 1, 5), occ(1, 2, 5)];
    let written = [occ(1, 9, 5), occ(0, 7, 5)];
    let got = per_occurrence_written(&WriteIds::default(), &source, &written);
    let want = BTreeMap::from([(LOCAL + 1, LOCAL + 7), (LOCAL + 2, LOCAL + 9)]);
    assert_eq!(got, want);
}

#[test]
fn an_entity_the_written_file_does_not_hold_stays_unmapped() {
    let source = [occ(0, 1, 5), occ(1, 2, 5)];
    let written = [occ(0, 7, 5)];
    let got = per_occurrence_written(&WriteIds::default(), &source, &written);
    assert_eq!(got.get(&(LOCAL + 1)), Some(&(LOCAL + 7)));
    assert_eq!(got.get(&(LOCAL + 2)), None, "its loss must show");
}

#[test]
fn an_entity_given_a_fresh_id_maps_to_it_and_a_sole_keeper_to_the_old() {
    let source = [occ(0, 1, 5), occ(1, 2, 5)];
    let ids = WriteIds {
        map: BTreeMap::new(),
        replaced: vec![Replaced {
            entity: Owner::Definition(1),
            from: 5,
            to: 900,
        }],
    };
    let got = per_occurrence_written(&ids, &source, &[]);
    let want = BTreeMap::from([(LOCAL + 1, 5), (LOCAL + 2, 900)]);
    assert_eq!(got, want);
}

/// A definition without a persistent id has a stand-in made of its name, the
/// same in both files. The place it is read at is not its identity: a file
/// that holds one definition inside another's entity list is written with
/// the inner one first, and the two change places.
#[test]
fn a_definition_read_at_another_place_is_still_itself() {
    let bytes = corpus_bytes("2017/nested-component.skp");
    let source: Vec<Occurrence> = (occurrences(&bytes).expect("read").into_iter())
        .filter(|o| o.pid == 0 && matches!(o.entity, Owner::Definition(_)))
        .collect();
    let last = source.len() - 1;
    assert!(last >= 1, "{source:?}");
    let mut written = source.clone();
    for o in &mut written {
        if let Owner::Definition(i) = o.entity {
            o.entity = Owner::Definition(last - i);
        }
    }
    let map = per_occurrence_written(&WriteIds::default(), &source, &written);
    let moved: Vec<_> = map.iter().filter(|(s, w)| s != w).collect();
    assert!(moved.is_empty(), "{moved:x?}");
}
