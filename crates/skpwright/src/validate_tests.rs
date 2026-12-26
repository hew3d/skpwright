//! `gate_findings`: the rows of the state matrix, with effects given.

use super::{gate_findings, Effect, Finding, FindingKind, Subject};
use crate::{ErrorKind, Note, Release};

use Effect::{Altered, Kept, NotObserved, Refused};

const REFUSED: &str = "SketchUp does not open a file with this: ";
const RELEASES: [Release; 2] = [Release::R2017, Release::LATEST];

fn finding(kind: FindingKind, stream: Effect, archive: Effect, message: &str) -> Finding {
    Finding {
        kind,
        subject: Subject::Model,
        in_stream: stream,
        in_archive: archive,
        message: message.to_string(),
    }
}

fn texts(notes: &[Note]) -> Vec<&str> {
    notes.iter().map(Note::message).collect()
}

fn note(n: usize, kind: FindingKind) -> String {
    format!(
        "{n} {}: SketchUp changes or drops these when it opens the file",
        kind.describe()
    )
}

#[test]
fn no_finding_gives_no_note() {
    for release in RELEASES {
        assert!(gate_findings(&[], release, false).unwrap().is_empty());
    }
}

#[test]
fn a_refused_finding_fails_with_its_message() {
    let all = [
        finding(FindingKind::ShortEdge, Altered, Altered, "altered."),
        finding(FindingKind::NonFiniteValue, Refused, Refused, "the first."),
    ];
    for release in RELEASES {
        let e = gate_findings(&all, release, false).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidModel);
        assert_eq!(e.to_string(), format!("{REFUSED}the first."));
    }
}

#[test]
fn further_refused_findings_are_counted() {
    let all = [
        finding(FindingKind::NonFiniteValue, Refused, Refused, "the first."),
        finding(FindingKind::ShortEdge, Kept, Kept, "kept."),
        finding(FindingKind::SelfPlacement, Refused, Refused, "the second."),
        finding(FindingKind::NonFiniteValue, Refused, Refused, "the third."),
    ];
    let e = gate_findings(&all, Release::LATEST, false).unwrap_err();
    assert_eq!(e.to_string(), format!("{REFUSED}the first. (and 2 more)"));
}

#[test]
fn a_refusal_holds_for_its_container_alone() {
    let all = [finding(
        FindingKind::SelfPlacement,
        NotObserved,
        Refused,
        "it places itself.",
    )];
    for release in Release::ALL {
        let result = gate_findings(&all, release, false);
        if release.container() == crate::Container::Stream {
            assert!(result.unwrap().is_empty(), "{}", release.name());
        } else {
            assert!(result.is_err(), "{}", release.name());
        }
    }
}

#[test]
fn a_refusal_in_one_container_is_a_note_in_the_other_only_if_altered() {
    let all = [finding(FindingKind::ShortEdge, Refused, Altered, "x.")];
    assert!(gate_findings(&all, Release::R2017, false).is_err());
    let notes = gate_findings(&all, Release::LATEST, false).unwrap();
    assert_eq!(texts(&notes), [note(1, FindingKind::ShortEdge)]);
}

#[test]
fn altered_findings_give_one_note_per_kind_in_the_order_of_all() {
    let mut kinds = [
        FindingKind::ZeroDirection,
        FindingKind::NonPlanarFace,
        FindingKind::DuplicateName,
    ];
    kinds.sort_by_key(|k| FindingKind::ALL.iter().position(|x| x == k));
    // Given out of order, and one kind twice with others between.
    let all = [
        finding(kinds[2], Altered, Altered, "a."),
        finding(kinds[0], Altered, Altered, "b."),
        finding(kinds[1], Altered, Altered, "c."),
        finding(kinds[2], Altered, Altered, "d."),
        finding(kinds[2], Kept, Kept, "e."),
    ];
    for release in RELEASES {
        let notes = gate_findings(&all, release, false).unwrap();
        assert_eq!(
            texts(&notes),
            [note(1, kinds[0]), note(1, kinds[1]), note(2, kinds[2])]
        );
    }
}

#[test]
fn the_note_counts_the_findings_altered_for_the_target() {
    let all = [
        finding(FindingKind::DuplicateName, Altered, Kept, "a layer."),
        finding(FindingKind::DuplicateName, Kept, Altered, "a material."),
        finding(
            FindingKind::DuplicateName,
            Altered,
            Altered,
            "a definition.",
        ),
    ];
    for release in RELEASES {
        let notes = gate_findings(&all, release, false).unwrap();
        assert_eq!(texts(&notes), [note(2, FindingKind::DuplicateName)]);
    }
}

#[test]
fn kept_and_not_observed_add_nothing() {
    let all = [
        finding(FindingKind::DuplicateFace, Kept, Kept, "a."),
        finding(FindingKind::NonFiniteValue, NotObserved, NotObserved, "b."),
    ];
    for release in RELEASES {
        assert!(gate_findings(&all, release, false).unwrap().is_empty());
    }
}

#[test]
fn unchecked_returns_no_note_and_no_error() {
    let all = [
        finding(FindingKind::NonFiniteValue, Refused, Refused, "a."),
        finding(FindingKind::ShortEdge, Altered, Altered, "b."),
    ];
    for release in RELEASES {
        assert!(gate_findings(&all, release, true).unwrap().is_empty());
    }
}

#[test]
fn unwritable_is_left_to_the_writer() {
    let all = [finding(FindingKind::Unwritable, Refused, Refused, "a.")];
    for release in RELEASES {
        assert!(gate_findings(&all, release, false).unwrap().is_empty());
    }
}

/// Every finding kind the gate notes has its note kind and count; the
/// writers reach only the kinds some SketchUp was seen to change.
#[test]
fn every_finding_kind_has_its_note_kind() {
    for &kind in FindingKind::ALL {
        if kind == FindingKind::Unwritable {
            continue;
        }
        let two = [
            finding(kind, Altered, Altered, "one"),
            finding(kind, Altered, Altered, "two"),
        ];
        for release in RELEASES {
            let notes = gate_findings(&two, release, false).unwrap();
            assert_eq!(texts(&notes), [note(2, kind)], "{kind:?}");
            assert_eq!(notes[0].kind(), crate::NoteKind::SketchUpAlters(kind));
            assert_eq!(notes[0].count(), Some(2), "{kind:?}");
            assert_eq!(notes[0].subject(), None, "{kind:?}");
        }
    }
}
