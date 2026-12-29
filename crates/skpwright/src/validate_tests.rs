//! `gate_findings`: the rows of the state matrix, with effects given. And
//! what the check of a model charges.

use super::{gate_findings, Effect, Finding, FindingKind, Subject};
use crate::budget::Budget;
use crate::{Entities, ErrorKind, Model, Note, ReadOptions, Release, WriteOptions};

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
        if matches!(kind, FindingKind::Unwritable | FindingKind::Unchecked) {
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

#[test]
fn a_check_that_stopped_is_a_limit_whatever_it_found() {
    let stopped = finding(FindingKind::Unchecked, NotObserved, NotObserved, "stopped.");
    for before in [Kept, Altered, Refused] {
        let all = [
            finding(FindingKind::NonFiniteValue, before, before, "a."),
            stopped.clone(),
        ];
        for release in RELEASES {
            let e = gate_findings(&all, release, false).unwrap_err();
            assert_eq!(e.kind(), ErrorKind::Limit);
            assert_eq!(e.to_string(), "stopped.");
            assert!(gate_findings(&all, release, true).unwrap().is_empty());
        }
    }
}

/// A face whose long edges all run side by side at a slant, so that each
/// overlaps every other on both axes and none crosses.
fn slanted_comb(teeth: usize) -> Model {
    let long = 1.0e5;
    let mut points = Vec::new();
    for k in 0..teeth {
        points.push([k as f64, 0.0, 0.0]);
        points.push([long + k as f64, long, 0.0]);
    }
    points.push([long + 2.0 * teeth as f64, -10.0, 0.0]);
    points.push([-10.0, -10.0, 0.0]);
    let mut m = Model::new();
    m.add_face(Entities::Root, &points, &[]).unwrap();
    m
}

#[test]
fn edges_that_all_overlap_are_charged_for_each_pair() {
    let mut m = slanted_comb(4000);
    let budget = Budget::unlimited();
    assert_eq!(m.validate_within(&budget), []);
    let work = budget.used().0;
    assert!(work > 8000 * 8000 / 2, "{work}");

    let least = ReadOptions::new().work(work);
    m.set_limits(&least);
    assert_eq!(m.validate(), []);
    m.set_limits(&least.work(work - 1));
    assert_eq!(m.validate().len(), 1);
    m.set_limits(&ReadOptions::new().work(1 << 24));
    let found = m.validate();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, FindingKind::Unchecked);
    assert_eq!(found[0].subject, Subject::Model);
    assert_eq!(found[0].in_stream, NotObserved);
    assert_eq!(found[0].in_archive, NotObserved);
    assert!(found[0].message.contains("work limit of 16777216 units"));
    let e = m.to_bytes(&WriteOptions::new()).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Limit);
    m.to_bytes(&WriteOptions::new().unchecked()).unwrap();
}

#[test]
fn a_hole_is_charged_for_each_of_its_vertices_and_edges_of_its_face() {
    let circle = |n: usize, r: f64| -> Vec<[f64; 3]> {
        let angle = |k: usize| std::f64::consts::TAU * k as f64 / n as f64;
        (0..n)
            .map(|k| [r * angle(k).cos(), r * angle(k).sin(), 0.0])
            .collect()
    };
    let mut m = Model::new();
    let (outer, hole) = (circle(1000, 1000.0), circle(800, 500.0));
    m.add_face(Entities::Root, &outer, &[&hole]).unwrap();
    let budget = Budget::unlimited();
    assert_eq!(m.validate_within(&budget), []);
    assert!(budget.used().0 > 1000 * 800, "{:?}", budget.used());
}

#[test]
fn a_model_that_cannot_be_written_is_that_under_any_limit() {
    let mut m = slanted_comb(3);
    m.raw.geometry[0].mesh.faces[0].normal = [0.0; 3];
    m.set_limits(&ReadOptions::new().work(0));
    let kinds: Vec<FindingKind> = m.validate().iter().map(|f| f.kind).collect();
    assert_eq!(kinds, [FindingKind::Unwritable]);
}

#[test]
fn what_was_found_before_the_stop_is_kept() {
    let mut m = slanted_comb(3);
    m.raw.geometry[0].mesh.vertices[0][0] = f64::NAN;
    let whole = m.validate();
    assert!(!whole.is_empty());
    let mut seen = 0;
    for work in 0..2000 {
        m.set_limits(&ReadOptions::new().work(work));
        let found = m.validate();
        let Some((last, before)) = found.split_last() else {
            panic!("no finding at {work}");
        };
        if last.kind != FindingKind::Unchecked {
            assert_eq!(found, whole);
            assert!(seen > 0);
            return;
        }
        assert_eq!(before, &whole[..before.len()]);
        seen += before.len();
    }
    panic!("never whole");
}
