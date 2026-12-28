//! The files outside the corpus that hold a value a rewrite at their own
//! release is to keep, and two whose rewrite is ruled to differ. Each is found by the start of its hash, with
//! `SKPWRIGHT_CENSUS_DIR` naming the collection root; unset, the tests pass
//! without running.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use std::path::PathBuf;

use census::{Class, Skip};
use skpwright::{Diagnostic, Model};

/// The bytes of the collection file whose hash starts with `prefix`; `None`
/// without the collection.
fn collected(prefix: &str) -> Option<Vec<u8>> {
    let root = PathBuf::from(std::env::var_os("SKPWRIGHT_CENSUS_DIR")?);
    let manifest = common::read_manifest(&root).expect("a manifest");
    let (hash, _) = (manifest.iter())
        .find(|(h, _)| h.starts_with(prefix))
        .unwrap_or_else(|| panic!("{prefix}: not in the manifest"));
    Some(common::pinned_file(&root, hash, prefix))
}

/// The losses of a write of the file at its own release, on the paths of
/// `wanted`; none without the collection.
#[track_caller]
fn losses(prefix: &str, wanted: impl Fn(&str) -> bool) -> Vec<String> {
    let Some(bytes) = collected(prefix) else {
        return Vec::new();
    };
    let census = census::census(&bytes, false, prefix)
        .unwrap_or_else(|skip| panic!("{prefix}: not compared: {skip:?}"));
    (census.diffs.iter())
        .filter(|d| d.class == Class::Loss && wanted(&d.path))
        .map(|d| {
            let (a, b) = (census::show(&d.source), census::show(&d.written));
            format!("{prefix}: {} {}: {a} -> {b}", d.kind(), d.path)
        })
        .collect()
}

/// No loss of the files on the paths that start with one of `of`.
#[track_caller]
fn none_lost(prefixes: &[&str], of: &[&str]) {
    let lost: Vec<Vec<String>> = (prefixes.iter())
        .map(|p| losses(p, |path| of.iter().any(|o| path.starts_with(o))))
        .filter(|lost| !lost.is_empty())
        .collect();
    let firsts: Vec<_> = lost.iter().map(|l| (l.len(), &l[0])).collect();
    assert!(firsts.is_empty(), "{firsts:#?}");
}

/// Neither a difference nor a diagnostic of `row` for the file whose hash
/// starts with `prefix`, at the leaf paths that contain `path`.
#[track_caller]
fn kept(prefix: &str, row: &str, path: &str) {
    let Some(bytes) = collected(prefix) else {
        return;
    };
    let m = Model::parse(&bytes).expect("reads");
    let reported: Vec<_> = (m.diagnostics().iter())
        .filter(|d| {
            matches!(d, Diagnostic::Skipped { class, .. }
                if *class == format!("{row} holds another value"))
        })
        .collect();
    let census = census::census(&bytes, false, prefix)
        .unwrap_or_else(|skip| panic!("{prefix}: not compared: {skip:?}"));
    let differ: Vec<_> = (census.diffs.iter())
        .filter(|d| matches!(d.class, Class::Loss | Class::Noted | Class::Allowed))
        .filter(|d| d.path.contains(path))
        .collect();
    assert!(
        reported.is_empty() && differ.is_empty(),
        "{prefix}: {reported:?}; {} differences, the first {:?}",
        differ.len(),
        differ.first()
    );
}

#[test]
fn a_text_tail_byte() {
    kept("00f13e00", "constant Text17.tail[1]", "Text17.tail");
}

#[test]
fn a_space_that_casts_no_shadows() {
    let row = "constant Space.drawbase";
    kept("4b4ca886", row, "space.drawbase.casts_shadows");
}

#[test]
fn a_locked_space() {
    let row = "constant Space.drawbase";
    kept("4da04196", row, "space.drawbase.locked");
}

#[test]
fn a_tail_count() {
    kept(
        "0672dc28",
        "constant File17.tail_count",
        "File17.tail_count",
    );
}

#[test]
fn a_material_jpeg_quality() {
    kept("4776c89d", "constant material Dib.quality", "Dib.quality");
}

#[test]
fn a_texture_byte() {
    kept("03d2b9c7", "constant Texture17.c", "texture.c");
}

#[test]
fn a_layer_internal_name() {
    kept("4da04196", "constant Layer17.internal", "Layer17.internal");
}

#[test]
fn a_null_view_photo() {
    kept(
        "28014243",
        "constant File17.view_photo",
        "File17.view_photo",
    );
}

#[test]
fn a_space_material() {
    let row = "constant Space.drawbase";
    kept("c8b3205e", row, "space.drawbase.material");
}

// ---------------------------------------------------------- definitions

const PREVIEW: &[&str] = &["Thumbnail.", "Camera17.", "Def17.thumbnail"];
const LAYER: &[&str] = &["Def17.space.layers", "Def17.space.active_layer", "Layer17."];
/// Files whose definitions stand inside the entity lists of others.
const NESTED: &[&str] = &["7f641393", "d16d04ed", "563b7b47"];

#[test]
fn a_preview_witness_without_persistent_ids() {
    none_lost(&["4d967e06"], PREVIEW);
}

#[test]
fn witnesses_of_definitions_inside_others_keep_their_previews() {
    none_lost(NESTED, PREVIEW);
}

#[test]
fn witnesses_of_definitions_inside_others_keep_their_layers() {
    none_lost(NESTED, LAYER);
}

/// A definition's own definition list, which refers to one of the model's.
#[test]
fn the_definition_list_of_a_definition() {
    none_lost(&["3d68b0af"], &["Def17.space.definitions"]);
}

// ------------------------------------------------------------ builds

const REVISION: &str = "meta/meta.dat/0064/0074";

#[test]
fn witnesses_of_history_numbers_of_windows_saves() {
    none_lost(
        &["032a939a", "701d5ee5", "883bdc3a", "49c0787a", "c3e8065f"],
        &["meta/meta.dat/0064/0078/00c8/00c9/00ca/00cd"],
    );
}

#[test]
fn witnesses_of_a_revision_no_row_has() {
    none_lost(&["928587de", "d99b8a0b"], &[REVISION]);
}

/// Desktop saves of `{21.1.0}` at revision 10, which no row lists: the
/// label names the row of the web app's build at revision 11.
#[test]
fn desktop_saves_of_a_build_whose_label_names_a_web_row() {
    for prefix in ["928587de", "d99b8a0b"] {
        let lost = losses(prefix, |p| p.contains(REVISION) || p.contains("1388/139e"));
        assert!(lost.is_empty(), "{lost:#?}");
    }
}

/// A web save of `{21.1.0}`, 4 of 5 of which hold the record.
#[test]
fn the_web_save_without_0x139e() {
    let lost = losses("1a406730", |p| p.contains("1388/139e"));
    assert!(lost.is_empty(), "{lost:#?}");
}

/// The file whose hash starts with `prefix` differs exactly where
/// `census_differences.txt` says.
#[track_caller]
fn differs_as_listed(prefix: &str) {
    let Some(bytes) = collected(prefix) else {
        return;
    };
    let mut census = census::census(&bytes, false, prefix)
        .unwrap_or_else(|skip| panic!("not compared: {skip:?}"));
    let hash = common::sha256(&bytes);
    assert!(census::named_files().contains_key(&hash), "listed");
    let unmet = census::excuse_listed(&hash, census.in_part, &mut census.diffs);
    assert!(unmet.is_empty(), "{unmet:#?}");
    let lost: Vec<_> = (census.diffs.iter())
        .filter(|d| d.class == Class::Loss)
        .collect();
    assert!(lost.is_empty(), "{lost:#x?}");
}

/// Labeled `{22.0.0}` with `{21.0.0}` in its meta data and revision 1000,
/// which no build writes: it is written at a row.
#[test]
fn a_file_of_revision_1000_with_two_labels() {
    differs_as_listed("640f5779");
}

/// The list of a space lacks the faces left out, by their number.
#[test]
fn a_file_with_faces_of_no_loop() {
    differs_as_listed("9e050bb3");
}

/// A stream file labeled 21 is read whole by release 2020's layouts and
/// names no release it can be written at.
#[test]
fn a_stream_file_labelled_21_is_read_whole_and_not_written() {
    let Some(bytes) = collected("abf40690") else {
        return;
    };
    match census::census(&bytes, false, "abf40690") {
        Err(Skip::NotWritten(why, read)) => {
            assert_eq!(why, "no release for {21.0.0}");
            assert!(!read.in_part, "read whole");
        }
        other => panic!("written or refused: {:?}", other.map(|c| c.diffs.len())),
    }
}

#[test]
fn the_file_in_the_8_bit_string_form() {
    none_lost(&["7b40dce3"], &["File17.eight_bit"]);
}

// -------------------------------------------------- attributes, watermarks

/// In the first and the last file two containers trade stand-ins, in the
/// other a chain of them. One census each: the files are large.
#[test]
fn dictionaries_whose_stand_ins_meet() {
    let mut all = Vec::new();
    for prefix in ["56d1195d", "a70c6eb2", "15ecbcde"] {
        let lost = losses(prefix, |p| {
            (p.starts_with("Attr") || p.contains("pre.attrs")) && !p.contains("Watermark17")
        });
        if let Some(first) = lost.first() {
            all.push(format!("{}, the first {first}", lost.len()));
        }
    }
    assert!(all.is_empty(), "{all:#?}");
}

/// The watermark records and what points at them.
const WATERMARK: &[&str] = &["Watermark17.", "Style17.items[", "File17.watermarks"];

#[test]
fn the_collections_equal_watermark_records_stay_apart() {
    none_lost(
        &[
            "1b0d27fd", "7e4446b4", "93ace6db", "9d125669", "9ff185ef", "bfcde203",
        ],
        WATERMARK,
    );
}

#[test]
fn the_collections_watermarks_keep_their_own_ids() {
    none_lost(
        &["1423ce4f", "4415ea4a", "98fc6c43", "b9f48466", "bc996625"],
        WATERMARK,
    );
}
