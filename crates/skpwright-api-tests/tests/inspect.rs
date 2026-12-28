//! `detect_container`, `inspect` and `FileInfo` (design D4).

use std::path::PathBuf;

use skpwright::{detect_container, inspect, Container, ErrorKind, Release};

fn corpus(rel: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus")
            .join(rel),
    )
    .unwrap()
}

#[test]
fn detect_container_names_the_three_cases() {
    assert_eq!(detect_container(&corpus("2017/box.skp")), Container::Stream);
    assert_eq!(
        detect_container(&corpus("2026/box.skp")),
        Container::Archive
    );
    assert_eq!(detect_container(&corpus("README.md")), Container::Unknown);
    assert_eq!(detect_container(&[]), Container::Unknown);
}

#[test]
fn a_stream_file_reports_version_release_and_guid() {
    let info = inspect(&corpus("2017/box.skp")).unwrap();
    assert_eq!(info.container, Container::Stream);
    assert_eq!(info.version, "{17.3.116}");
    assert_eq!(info.release, Some(Release::R2017));
    assert_eq!(info.revision, None);
    assert_eq!(
        info.guid.as_deref(),
        Some("c5777fc7ec484b2d920f2d386586e98a")
    );
}

#[test]
fn stream_files_of_other_releases_name_their_release() {
    let info = inspect(&corpus("3/annotation-order.skp")).unwrap();
    assert_eq!(info.container, Container::Stream);
    assert_eq!(info.version, "{3.0.1}");
    assert_eq!(info.release, Some(Release::R3));
    let info = inspect(&corpus("2020/annotation-order.skp")).unwrap();
    assert_eq!(info.version, "{20.0.1}");
    assert_eq!(info.release, Some(Release::R2020));
    assert!(info.guid.is_some());
}

#[test]
fn an_archive_file_reports_version_release_and_revision() {
    let info = inspect(&corpus("2026/box.skp")).unwrap();
    assert_eq!(info.container, Container::Archive);
    assert_eq!(info.version, "{26.2.0}");
    assert_eq!(info.release, Some(Release::R2026));
    assert_eq!(info.revision, Some(17));
    assert_eq!(info.guid, None);
}

#[test]
fn a_2027_file_reports_revision_18() {
    let info = inspect(&corpus("2027/attr-nested.skp")).unwrap();
    assert_eq!(info.container, Container::Archive);
    assert_eq!(info.release, Some(Release::R2027));
    assert_eq!(info.revision, Some(18));
}

#[test]
fn an_older_archive_file_names_its_release() {
    let info = inspect(&corpus("2021/Bloc_parebaignoire_TO_STL.skp")).unwrap();
    assert_eq!(info.container, Container::Archive);
    assert_eq!(info.version, "{21.0.392}");
    assert_eq!(info.release, Some(Release::R2021));
    assert!(info.revision.is_some());
}

#[test]
fn the_container_is_never_unknown() {
    for rel in [
        "2017/box.skp",
        "2026/box.skp",
        "3/annotation-order.skp",
        "2027/attr-nested.skp",
    ] {
        assert_ne!(inspect(&corpus(rel)).unwrap().container, Container::Unknown);
    }
}

#[test]
fn a_text_file_is_not_sketchup() {
    let err = inspect(&corpus("README.md")).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotSketchUp);
}

#[test]
fn empty_input_is_not_sketchup() {
    assert_eq!(inspect(&[]).unwrap_err().kind(), ErrorKind::NotSketchUp);
}

#[test]
fn an_archive_file_cut_short_returns_the_open_error() {
    let d = corpus("third-party/theater-2026.skp");
    let err = inspect(&d[..4096]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Damaged);
}

#[test]
fn a_cut_header_is_not_a_sketchup_file() {
    // A header cut after eight bytes is not detected as either container.
    let d = corpus("2017/box.skp");
    let err = inspect(&d[..8]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotSketchUp, "{err}");
}

#[test]
fn file_info_is_comparable_and_clonable() {
    let a = inspect(&corpus("2017/box.skp")).unwrap();
    let b = a.clone();
    assert_eq!(a, b);
    assert!(!format!("{a:?}").is_empty());
    let other = inspect(&corpus("2026/box.skp")).unwrap();
    assert_ne!(a, other);
}

#[test]
fn container_is_non_exhaustive() {
    let label = match detect_container(&corpus("2017/box.skp")) {
        Container::Stream => "stream",
        Container::Archive => "archive",
        _ => "other",
    };
    assert_eq!(label, "stream");
}

/// The finding of a loop that does not close is one a caller can name.
#[test]
fn a_loop_that_does_not_close_has_a_finding_kind() {
    use skpwright::FindingKind;
    assert!(FindingKind::ALL.contains(&FindingKind::OpenLoop));
    assert_eq!(FindingKind::OpenLoop.describe(), "loops that do not close");
}
