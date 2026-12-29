//! The releases of the ZIP archive container as [`Release`] values: what
//! they are named, which container they belong to, which model reports
//! them, and that no stream-container layout answers for them.

mod common;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::StreamDocument;
use skpwright::{Container, Release};

/// Year, release and the label a file of it is written with.
const ARCHIVE: [(u32, Release, &str); 7] = [
    (2021, Release::R2021, "{21.1.332}"),
    (2022, Release::R2022, "{22.0.354}"),
    (2023, Release::R2023, "{23.1.315}"),
    (2024, Release::R2024, "{24.0.594}"),
    (2025, Release::R2025, "{25.0.634}"),
    (2026, Release::R2026, "{26.2.0}"),
    (2027, Release::R2027, "{27.0.267}"),
];

/// The `.skp` files of a corpus directory, as corpus-relative names.
fn files(dir: &str) -> Vec<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(dir);
    let mut v: Vec<String> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("{dir}: {e}"))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .map(|p| format!("{dir}/{}", p.file_name().unwrap().to_string_lossy()))
        .collect();
    v.sort();
    assert!(!v.is_empty(), "{dir}");
    v
}

#[test]
fn the_archive_releases_are_listed_apart_from_the_stream_ones() {
    assert_eq!(Release::ARCHIVE, ARCHIVE.map(|(_, r, _)| r));
    assert_eq!(Release::STREAM.len(), 14);
    assert!(Release::STREAM.iter().all(|r| r.number() <= 20));
    for (year, r, _) in ARCHIVE {
        assert_eq!(u32::from(r.number()), year - 2000);
        assert_eq!(r.container(), Container::Archive, "{year}");
        assert!(!r.grammar(), "{year}");
        assert!(!Release::STREAM.contains(&r), "{year}");
    }
    for r in Release::STREAM {
        assert_eq!(r.container(), Container::Stream, "{}", r.number());
    }
    assert!(Release::R2020 < Release::R2021);
    assert!(ARCHIVE.windows(2).all(|w| w[0].1 < w[1].1));
}

#[test]
fn a_year_names_an_archive_release_and_a_bare_number_does_not() {
    for (year, r, _) in ARCHIVE {
        assert_eq!(Release::of_name(year), Some(r), "{year}");
        assert_eq!(Release::of_name(year - 2000), None, "{}", year - 2000);
    }
    for other in [0, 2, 9, 12, 28, 2003, 2008, 2012, 2028] {
        assert_eq!(Release::of_name(other), None, "{other}");
    }
    assert_eq!(Release::of_name(2020), Some(Release::R2020));
}

#[test]
fn of_name_takes_exactly_the_21_names() {
    let names: Vec<u32> = (3..=8).chain(2013..=2027).collect();
    assert_eq!(names.len(), 21);
    for n in &names {
        let r = Release::of_name(*n).unwrap_or_else(|| panic!("{n}"));
        let want = if *n < 100 { *n } else { n - 2000 };
        assert_eq!(u32::from(r.number()), want, "{n}");
    }
    for n in 0..=2100u32 {
        if !names.contains(&n) {
            assert_eq!(Release::of_name(n), None, "{n}");
        }
    }
    for n in (13..=20).chain(21..=27) {
        assert_eq!(Release::of_name(n), None, "{n}");
    }
    for n in [9, 12, 28, 99, 2012, 2028, u32::MAX] {
        assert_eq!(Release::of_name(n), None, "{n}");
    }
}

#[test]
fn a_label_of_major_21_to_27_names_the_archive_release() {
    for (_, r, label) in ARCHIVE {
        assert_eq!(r.version_string(), label);
        assert_eq!(Release::of_version(label), Some(r), "{label}");
    }
    for (label, r) in [
        ("{21.0.1}", Release::R2021),
        ("{21.3.116}", Release::R2021),
        ("{25.0.000}", Release::R2025),
        ("{26.1.189}", Release::R2026),
        ("{27.1.0}", Release::R2027),
    ] {
        assert_eq!(Release::of_version(label), Some(r), "{label}");
    }
    for other in ["{28.0.1}", "{2021.0.0}", "21.0", ""] {
        assert_eq!(Release::of_version(other), None, "{other}");
    }
}

/// Every archive file of the corpus reports the release of its label's
/// major number, whatever the rest of the label or the revision says.
#[test]
fn an_archive_model_reports_the_release_of_its_label() {
    for dir in ["2021", "2022", "2023", "2024", "2025", "2026", "2027"] {
        for rel in files(dir) {
            let m = common::model(&rel);
            let major: u8 = m.version[1..]
                .split('.')
                .next()
                .unwrap()
                .parse()
                .unwrap_or_else(|e| panic!("{rel}: {} {e}", m.version));
            let r = m.release().unwrap_or_else(|| panic!("{rel}: no release"));
            assert_eq!(r.number(), major, "{rel}");
            assert!(Release::ARCHIVE.contains(&r), "{rel}");
        }
    }
    for (file, r) in [
        ("2021/battery_door.skp", Release::R2021),
        ("2022/paraspigoli.skp", Release::R2022),
        ("2023/Mesa.skp", Release::R2023),
        ("2024/formulas.skp", Release::R2024),
        ("2025/SU_File.skp", Release::R2025),
        ("2026/box.skp", Release::R2026),
        ("2027/rev-ver-25.skp", Release::R2025),
    ] {
        assert_eq!(common::model(file).release(), Some(r), "{file}");
    }
}

/// A stream-container file labeled 21 or later has no release and is
/// refused by the grammar as before.
#[test]
fn a_stream_file_labelled_21_or_later_has_no_release() {
    for version in ["{21.3.116}", "{25.0.634}", "{27.0.267}"] {
        let d = common::relabel(&common::corpus_bytes("2017/box.skp"), version);
        assert_eq!(skpwright::detect_container(&d), Container::Stream);
        let m = Model::parse(&d).unwrap_or_else(|e| panic!("{version}: {e}"));
        assert_eq!(m.release(), None, "{version}");
        assert_eq!(m.version, version);
        let e = skpwright::verify(&d).unwrap_err().to_string();
        assert!(e.contains(version), "{version}: {e}");
    }
}

#[test]
fn the_grammar_does_not_write_an_archive_release() {
    let m = common::model("2017/box.skp");
    for r in Release::ARCHIVE {
        let e = StreamDocument::from_model(&m, r)
            .map(drop)
            .expect_err("a stream document of an archive release");
        assert!(e.to_string().contains("is not written"), "{}", e);
    }
}

/// A stream layout is a question about the stream container: asked of an
/// archive release it panics instead of answering with a stream value. The
/// check is a `debug_assert!`, so only debug builds panic.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "the check is a debug_assert; run `cargo test -p skpwright --features unstable --test archive_releases`"
)]
fn no_stream_layout_answers_for_an_archive_release() {
    macro_rules! layouts {
        ($($name:ident),* $(,)?) => {
            [$((stringify!($name), (|r: Release| { let _ = r.$name(); }) as fn(Release))),*]
        };
    }
    let asked = layouts![
        has_pids,
        root_words,
        texture_has_byte,
        instance_has_guid,
        has_schema_list,
        rendering_parts,
        rendering_len,
        rendering_tail_len,
        scene_has_thumbnail,
        photo_tail_len,
        thumbnail_run_len,
        has_option_sets,
        option_sets_after_axes,
        options_tail_len,
        attribute_has_tail,
        definition_has_extra,
        has_view_watermarks,
        photo_has_size,
        camera_tail_len,
        font_tail_len,
        has_screen_text,
        has_styles,
        texture_image_object,
        dib_has_quality,
        dimension_has_font,
        dimension_has_text_position,
        scene_has_photo,
        drawbase_has_locked,
        instance_has_name,
        camera_is_object,
        has_attributes,
        space_run_len,
        layer_has_words,
        definition_has_bits,
        has_selected_scene,
        dimension_defaults_range,
        scene_has_pair,
        guide_has_tail,
        stores_dynamic_attributes,
        camera_stores_aspect,
        has_tail_count,
        section_has_names,
        layer_has_style,
        has_line_styles,
        space_has_groups,
        curve_has_ends,
        keeps_own_version,
        line_style_has_second_id,
        group_run_len,
        early_build,
        empty_layers_have_active,
        view_has_aa_byte,
    ];
    // Under the mutation feature every predicate is named by a rule: none
    // is left out of the list above.
    #[cfg(feature = "mutation")]
    for rule in skpwright::unstable::mutation::Rule::ALL {
        let name = rule.name();
        assert!(
            name == "run_len" || asked.iter().any(|(n, _)| *n == name),
            "{name} is not asked"
        );
    }
    let run_len: fn(Release) = |r| {
        r.run_len(15);
    };
    let mut answered = Vec::new();
    for r in Release::ARCHIVE {
        for (name, ask) in asked.into_iter().chain([("run_len", run_len)]) {
            if catch_unwind(AssertUnwindSafe(|| ask(r))).is_ok() {
                answered.push(format!("{name} of {}", r.number()));
            }
        }
    }
    assert!(answered.is_empty(), "{answered:?}");
}
