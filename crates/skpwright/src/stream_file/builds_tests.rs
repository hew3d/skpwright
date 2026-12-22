//! Synthetic files for the rules that read a build's own layout from its
//! class-version table (§14): a
//! committed file is parsed to a `File17`, its structure changed, written,
//! and read back. `StreamDocument`'s setters are same-length only and
//! cannot build these. Each test names the rule it holds out.
//!
//! The changes that a `File17` field cannot hold (a group block absent,
//! a run of six bytes, a display-settings block of 179 bytes, a final byte
//! absent, an active-layer pointer absent) are made on the written bytes
//! and located by structure: the block's own 16-byte shape, a sentinel
//! the display settings were written with, the first byte a changed
//! pointer differs at.
use super::*;
use std::path::PathBuf;

#[path = "../../tests/common/pinned.rs"]
mod pinned_file;

fn corpus(rel: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
}

fn positions(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    (0..=hay.len().saturating_sub(needle.len()))
        .filter(|&i| hay[i..].starts_with(needle))
        .collect()
}

/// The bytes of a class's entry in the version map (`ff fe ff`, length,
/// name, `u32` version): where it starts, and its length. The tables are
/// edited on the written bytes, so that what a file holds does not depend
/// on what the writer does with a table.
fn entry(bytes: &[u8], class: &str) -> (usize, usize) {
    let mut needle = vec![0xff, 0xfe, 0xff, class.len() as u8];
    needle.extend(utf16(class));
    let at = positions(bytes, &needle);
    assert_eq!(at.len(), 1, "{class} is named once in the file");
    assert!(at[0] < 0x1000, "{class} is named in the version map");
    (at[0], needle.len() + 4)
}

fn version_of(bytes: &[u8], class: &str) -> u32 {
    let (at, len) = entry(bytes, class);
    u32::from_le_bytes(bytes[at + len - 4..at + len].try_into().unwrap())
}

fn set_version(bytes: &mut [u8], class: &str, version: u32) {
    let (at, len) = entry(bytes, class);
    bytes[at + len - 4..at + len].copy_from_slice(&version.to_le_bytes());
}

/// Take a class out of the table.
fn drop_class(bytes: &mut Vec<u8>, class: &str) {
    let (at, len) = entry(bytes, class);
    bytes.drain(at..at + len);
}

/// What follows the active layer of a space from 2020: three zero bytes, an
/// empty string, an empty list and a run of zero bytes.
const GROUP_BLOCK: [u8; 16] = [0, 0, 0, 0xff, 0xfe, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// Where the group blocks of a 2020 file written as read start: the
/// model's and one per definition.
fn blocks(bytes: &[u8]) -> Vec<usize> {
    // The count is the pristine file's: `bytes` may be one the grammar
    // refuses.
    let f = File17::read(&corpus("2020/box.skp")).unwrap();
    let at = positions(bytes, &GROUP_BLOCK);
    let defs = f
        .space
        .definitions
        .iter()
        .filter(|d| matches!(d.obj().map(|o| &o.body), Some(Body::Def(_))))
        .count();
    assert_eq!(
        at.len(),
        1 + defs,
        "the model and each of its {defs} definitions hold one group block"
    );
    at
}

/// A 2020 file as the grammar writes it, in the form of the regular table
/// (`CLayerGroup` 2, a block of five bytes at every space).
fn regular_2020() -> Vec<u8> {
    let bytes = corpus("2020/box.skp");
    assert_eq!(version_of(&bytes, "CLayerGroup"), 2);
    assert_eq!(File17::read(&bytes).unwrap().write().unwrap(), bytes);
    bytes
}

/// The file with the model's and every definition's block cut out.
fn without_blocks(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    for &at in blocks(bytes).iter().rev() {
        out.drain(at..at + 16);
    }
    out
}

/// The file with a sixth byte (`last`) after every block's five.
fn with_six_byte_runs(bytes: &[u8], last: u8) -> Vec<u8> {
    let mut out = bytes.to_vec();
    for &at in blocks(bytes).iter().rev() {
        out.insert(at + 16, last);
    }
    out
}

/// Read, write and compare: the file reads whole and writes back its own
/// bytes.
fn read_back(bytes: &[u8]) -> File17 {
    let f = File17::read(bytes).unwrap_or_else(|e| panic!("{}", e.message()));
    assert_eq!(
        f.write().unwrap(),
        bytes,
        "does not write back byte for byte"
    );
    f
}

fn refused(bytes: &[u8], why: &str) {
    assert!(File17::read(bytes).is_err(), "{why}");
}

/// An intermediate build labeled 2020: a file whose map
/// names no `CLayerGroup` holds no group block, at the model or at any
/// definition, whatever its label says.
#[test]
fn a_2020_file_whose_map_has_no_layer_group_holds_no_group_block() {
    let mut bytes = without_blocks(&regular_2020());
    drop_class(&mut bytes, "CLayerGroup");
    let f = read_back(&bytes);
    assert!(positions(&bytes, &GROUP_BLOCK).is_empty());
    assert_eq!(f.version.text(), "{20.0.1}");
}

/// The other way: a file that keeps the block but names no
/// `CLayerGroup` is not read as one that holds it (the class is renamed
/// in the map, to a name of the same length).
#[test]
fn a_block_the_map_does_not_announce_is_refused() {
    let mut bytes = regular_2020();
    let (at, len) = entry(&bytes, "CLayerGroup");
    bytes[at + len - 6] = b'x';
    refused(
        &bytes,
        "a block was read in a file whose map has no CLayerGroup",
    );
}

/// The block's run is six bytes when `CLayerGroup` is version 3
/// or later, at the model and at every definition.
#[test]
fn a_layer_group_of_version_3_ends_its_block_in_six_zero_bytes() {
    let mut bytes = regular_2020();
    set_version(&mut bytes, "CLayerGroup", 3);
    let bytes = with_six_byte_runs(&bytes, 0);
    let f = read_back(&bytes);
    assert_eq!(f.version.text(), "{20.0.1}");
}

/// The sixth byte is kept as read (candidate: always zero in
/// the one file that has it), so the file writes back byte for byte.
#[test]
fn a_sixth_byte_of_a_group_block_that_is_not_zero_is_kept() {
    let mut bytes = regular_2020();
    set_version(&mut bytes, "CLayerGroup", 3);
    read_back(&with_six_byte_runs(&bytes, 0x5a));
}

/// The length is keyed on the version, not found by looking at
/// the bytes: five bytes at version 3 and six at version 2 are both
/// misread, and refused.
#[test]
fn the_run_length_follows_the_layer_group_version() {
    let mut bytes = regular_2020();
    let six_at_2 = with_six_byte_runs(&bytes, 0);
    set_version(&mut bytes, "CLayerGroup", 3);
    refused(&bytes, "five bytes read at CLayerGroup 3");
    refused(&six_at_2, "six bytes read at CLayerGroup 2");
}

/// Set the label of a 2020 file to `{21.0.1}`: the same length, the digit
/// of the release.
fn labelled_21(bytes: &mut [u8]) {
    let label = utf16("{20.0.1}");
    let at = positions(bytes, &label);
    assert_eq!(at.len(), 1);
    bytes[at[0] + 4] = b'1';
}

/// A stream-container file labeled 21 whose map is release
/// 2020's with `CLayerGroup` 3 and `CViewPage` 14 reads whole by the 2020
/// layouts and writes back; its label is kept and it has no release.
#[test]
fn a_stream_file_labelled_21_with_the_stream_21_map_reads_whole() {
    let mut bytes = regular_2020();
    assert_eq!(version_of(&bytes, "CViewPage"), 13);
    set_version(&mut bytes, "CLayerGroup", 3);
    set_version(&mut bytes, "CViewPage", 14);
    labelled_21(&mut bytes);
    let bytes = with_six_byte_runs(&bytes, 0);
    let f = read_back(&bytes);
    assert_eq!(f.version.text(), "{21.0.1}");
    let m = crate::RawModel::parse(&bytes).unwrap();
    assert_eq!(m.version, "{21.0.1}");
    assert_eq!(m.release(), None);
    assert!(
        matches!(m.diagnostics.first(), Some(crate::Diagnostic::WholeFile)),
        "{:?}",
        m.diagnostics
    );
    assert!(m.diagnostics.iter().all(|d| !d.is_desync()));
    crate::StreamDocument::open(&bytes)
        .unwrap()
        .verify()
        .unwrap();
}

/// Only that map. The same body labeled 21 with 2020's own
/// map (`CLayerGroup` 2), or with `CViewPage` 13, is refused, as every
/// other stream body labeled 21 or later.
#[test]
fn a_stream_file_labelled_21_with_another_map_is_refused() {
    for (layer_group, view_page) in [(2, 14), (3, 13), (2, 13)] {
        let mut bytes = regular_2020();
        set_version(&mut bytes, "CLayerGroup", layer_group);
        set_version(&mut bytes, "CViewPage", view_page);
        labelled_21(&mut bytes);
        if layer_group == 3 {
            bytes = with_six_byte_runs(&bytes, 0);
        }
        refused(
            &bytes,
            &format!("CLayerGroup {layer_group}, CViewPage {view_page} read as release 21"),
        );
        // The model is still served, by the walk, and says that the
        // grammar did not read the file.
        let m = crate::RawModel::parse(&bytes).expect("served by the walk");
        assert!(
            matches!(
                m.diagnostics.first(),
                Some(crate::Diagnostic::WholeFileRefused { .. })
            ),
            "{:?}",
            m.diagnostics
        );
    }
}

/// The 187-byte display settings of release 7, each byte told apart.
fn sentinel() -> Vec<u8> {
    (0..187u32)
        .map(|i| (i.wrapping_mul(37).wrapping_add(11) % 251) as u8 | 1)
        .collect()
}

/// A release 7 file as the grammar writes it, with its display settings
/// the sentinel.
fn regular_7() -> (File17, Vec<u8>) {
    let mut f = File17::read(&corpus("7/box.skp")).unwrap();
    assert!(
        f.scenes.is_empty(),
        "a scene holds a display settings block of its own"
    );
    f.rendering.fields = Blob(sentinel());
    let bytes = f.write().unwrap();
    for (class, version) in [
        ("CRenderingOptions", 35),
        ("CBackgroundImage", 9),
        ("CSketchUpModel", 22),
    ] {
        assert_eq!(version_of(&bytes, class), version, "{class}");
    }
    (f, bytes)
}

/// The file with its display settings cut to release 6's 179 bytes, and
/// without its final byte unless `last_byte`.
fn display_179(f: &File17, bytes: &[u8], last_byte: bool) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let at = positions(&out, &sentinel());
    assert_eq!(at.len(), 1, "the display settings are written once");
    out.drain(at[0] + 179..at[0] + 187);
    if !last_byte {
        assert_eq!(out.pop(), Some(f.anti_aliased_textures));
    }
    out
}

/// What the early build of release 7 states in its table, which release 6
/// shares (`CRenderingOptions`) or which sits between the two.
const EARLY_7: [(&str, u32); 3] = [
    ("CRenderingOptions", 32),
    ("CBackgroundImage", 6),
    ("CSketchUpModel", 21),
];

/// A release 7 file with `CRenderingOptions` below 35 holds
/// release 6's 179 bytes of display settings, and no final byte.
#[test]
fn an_early_release_7_file_holds_release_6_display_settings_and_no_final_byte() {
    let (f, regular) = regular_7();
    let mut bytes = display_179(&f, &regular, false);
    for (class, version) in EARLY_7 {
        set_version(&mut bytes, class, version);
    }
    let g = read_back(&bytes);
    assert_eq!(g.rendering.fields.0[..179], sentinel()[..179]);
}

/// The display-settings length follows `CRenderingOptions`
/// alone. The final byte goes with whichever class the rule for it is
/// keyed on (`CRenderingOptions`, `CBackgroundImage` and `CSketchUpModel`
/// tell the 331 files of releases 6 and 7 outside the early build the same
/// way, so the evidence cannot choose), so with only that class changed
/// exactly one of the two forms, with and without the byte, is read.
#[test]
fn the_display_settings_length_follows_the_rendering_options_version() {
    let (f, regular) = regular_7();
    let mut readable = Vec::new();
    for last_byte in [true, false] {
        let mut bytes = display_179(&f, &regular, last_byte);
        set_version(&mut bytes, "CRenderingOptions", 32);
        if File17::read(&bytes).is_ok() {
            readable.push(bytes);
        }
    }
    assert_eq!(readable.len(), 1, "forms of the early layout that read");
    let g = read_back(&readable[0]);
    assert_eq!(g.rendering.fields.0[..179], sentinel()[..179]);
}

/// The early layout is read only under the early table, and
/// the regular layout only under the regular one.
#[test]
fn the_early_layout_is_read_only_under_the_early_table() {
    let (f, regular) = regular_7();
    read_back(&regular);
    let early = display_179(&f, &regular, false);
    refused(&early, "the early layout under the regular table");
    let mut wrong = regular;
    for (class, version) in EARLY_7 {
        set_version(&mut wrong, class, version);
    }
    refused(&wrong, "the regular layout under the early table");
}

/// A file whose first definition lists no layer of its own: its layers
/// are moved to the model's and the definition lists them by reference.
/// Returns the bytes written with a null active layer, and the offset of
/// that pointer; the count and the one reference before it take six bytes.
fn with_empty_definition_layers(rel: &str) -> (Vec<u8>, usize) {
    let mut f = File17::read(&corpus(rel)).unwrap();
    let keep = f.space.active_layer.id().expect("the model's active layer");
    let at = f
        .space
        .definitions
        .iter()
        .position(|d| matches!(d.obj().map(|o| &o.body), Some(Body::Def(_))))
        .expect("a definition");
    let mut moved = Vec::new();
    if let Ptr::New(o) = &mut f.space.definitions[at] {
        if let Body::Def(def) = &mut o.body {
            moved.append(&mut def.space.layers);
            def.space.layers = moved
                .iter()
                .map(|p| Ptr::Ref(p.id().expect("a layer")))
                .collect();
        }
    }
    assert_eq!(moved.len(), 1, "the definition lists one layer");
    f.space.layers.extend(moved);
    let set = |f: &mut File17, p: Ptr| {
        if let Ptr::New(o) = &mut f.space.definitions[at] {
            if let Body::Def(def) = &mut o.body {
                def.space.active_layer = p;
            }
        }
    };
    // One layer listed, so what is written does not depend on the rule for
    // an empty list: the count, the reference, then the active layer.
    set(&mut f, Ptr::Null);
    let null = f.write().unwrap();
    set(&mut f, Ptr::Ref(keep));
    let by_ref = f.write().unwrap();
    assert_eq!(null.len(), by_ref.len());
    let q = null
        .iter()
        .zip(&by_ref)
        .position(|(a, b)| a != b)
        .expect("the pointers differ");
    assert_eq!(null[q..q + 2], [0, 0], "a null pointer is two zero bytes");
    assert_eq!(null[q - 6..q - 2], [1, 0, 0, 0]);
    (null, q)
}

/// Candidate, release 3: a space whose layer list is empty
/// stores no active-layer pointer. A definition's layers are moved to the
/// model's and the definition lists them by reference; the list and its
/// pointer are then cut out of the bytes.
#[test]
fn a_release_3_space_with_an_empty_layer_list_stores_no_active_layer_pointer() {
    let (null, q) = with_empty_definition_layers("3/instance-scaled.skp");
    // The count 0 in its place: no layer, and no pointer after it.
    let mut bytes = null[..q - 6].to_vec();
    bytes.extend([0, 0, 0, 0]);
    bytes.extend(&null[q + 2..]);
    read_back(&bytes);
    // With the pointer kept, release 3 does not read it as its own.
    let mut kept = null[..q - 6].to_vec();
    kept.extend([0, 0, 0, 0]);
    kept.extend(&null[q..]);
    assert!(File17::read(&kept).map_or(true, |f| f.write().unwrap() != kept));
}

/// Writing release 3 refuses a space with an empty layer list and an
/// active layer, which the release cannot store.
#[test]
fn a_release_3_write_refuses_an_active_layer_after_an_empty_layer_list() {
    let mut f = File17::read(&corpus("3/layers.skp")).unwrap();
    assert!(f.space.active_layer.id().is_some());
    f.space.layers.clear();
    let e = f.write().expect_err("refused");
    assert!(e.message().contains("no active layer"), "{}", e.message());
}

/// The other half, an assumption (no file holds the case):
/// at release 4 and at 2017 a space whose layer list is empty still
/// stores its active-layer pointer, so the cut that release 3 makes is
/// not made there.
#[test]
fn other_releases_keep_the_active_layer_pointer_after_an_empty_layer_list() {
    for rel in ["4/instance-scaled.skp", "2017/instance-scaled.skp"] {
        let (null, q) = with_empty_definition_layers(rel);
        let mut kept = null[..q - 6].to_vec();
        kept.extend([0, 0, 0, 0]);
        kept.extend(&null[q..]);
        read_back(&kept);
        // And without it the file no longer reads as it was written.
        let mut cut = null[..q - 6].to_vec();
        cut.extend([0, 0, 0, 0]);
        cut.extend(&null[q + 2..]);
        assert!(
            File17::read(&cut).map_or(true, |f| f.write().unwrap() != cut),
            "{rel}"
        );
    }
}

/// The 8-bit string form (§2). A committed release 3 file written
/// with its strings as `<len:u8> bytes` reads whole and writes back its
/// own bytes, and the form is kept in the `File17`.
#[test]
fn a_file_in_the_8_bit_string_form_reads_whole_and_writes_back() {
    let mut f = File17::read(&corpus("3/layers.skp")).unwrap();
    assert!(!f.eight_bit);
    f.eight_bit = true;
    let bytes = f.write().unwrap();
    assert_eq!(&bytes[..15], b"\x0eSketchUp Model");
    assert_ne!(&bytes[..3], b"\xff\xfe\xff");
    assert!(crate::detect_container(&bytes) == crate::Container::Stream);
    let g = read_back(&bytes);
    assert!(g.eight_bit);
    assert_eq!(g.high_bytes, 0);
    assert_eq!(g.version.text(), f.version.text());
    let m = crate::RawModel::parse(&bytes).unwrap();
    assert!(m.diagnostics.contains(&crate::Diagnostic::WholeFile));
    assert!(!m
        .diagnostics
        .iter()
        .any(|d| matches!(d, crate::Diagnostic::Skipped { .. })));
}

/// A byte of 0x80 or above is kept as that code unit, noted
/// as an unknown code page, and written back as the same byte; a string
/// character that does not fit a byte cannot be written in this form.
#[test]
fn a_high_byte_in_the_8_bit_form_is_kept_and_noted() {
    let mut f = File17::read(&corpus("3/layers.skp")).unwrap();
    f.eight_bit = true;
    f.doc_name = S16(vec![0x61, 0xE9]);
    let bytes = f.write().unwrap();
    let g = read_back(&bytes);
    assert_eq!(g.doc_name.0, [0x61, 0xE9]);
    assert_eq!(g.high_bytes, 1);
    let m = crate::RawModel::parse(&bytes).unwrap();
    assert!(m.diagnostics.iter().any(|d| matches!(
        d,
        crate::Diagnostic::UnknownCodePage { bytes: 1, at } if *at > 0
    )));
    f.doc_name = S16(vec![0x20AC]);
    assert!(f.write().is_err());
}

/// The walker and the byte scans do not read the 8-bit form;
/// a file the grammar does not read is refused, naming the form.
#[test]
fn an_8_bit_file_the_grammar_does_not_read_is_refused_naming_the_form() {
    let mut f = File17::read(&corpus("3/layers.skp")).unwrap();
    f.eight_bit = true;
    let mut bytes = f.write().unwrap();
    bytes.truncate(bytes.len() - 100);
    let e = crate::RawModel::parse(&bytes).unwrap_err();
    assert!(e.message().contains("8-bit string form"), "{}", e.message());
    assert!(
        e.message().contains("the grammar did not read it"),
        "{}",
        e.message()
    );
    // The byte scan is not run on it either, and says so.
    let (runs, diags) = crate::geometry_runs_with_diagnostics(&bytes);
    assert!(runs.is_empty());
    assert!(
        matches!(diags.as_slice(), [crate::Diagnostic::WholeFileRefused { detail }]
            if detail.contains("8-bit string form")),
        "{diags:?}"
    );
}

/// A label that names no release of the grammar: the grammar was not
/// tried, and the message names the label and does not say it was.
#[test]
fn an_8_bit_file_with_a_label_of_no_release_is_refused_naming_the_label() {
    let mut f = File17::read(&corpus("3/layers.skp")).unwrap();
    f.eight_bit = true;
    f.version = S16::new("{9.0.1}");
    let bytes = f.write().unwrap();
    let e = crate::RawModel::parse(&bytes).unwrap_err();
    assert!(e.message().contains("8-bit string form"), "{}", e.message());
    assert!(e.message().contains("{9.0.1}"), "{}", e.message());
    assert!(!e.message().contains("did not read it"), "{}", e.message());
}

/// The file the list `corpus/builds.sha256` pins under `tag`, found by its
/// hash in the manifest of the collection `SKPWRIGHT_BUILDS_DIR` names
/// (the file's hash is checked, as in `tests/builds_pinned.rs`); `None` when
/// it is unset.
fn pinned(tag: &str) -> Option<Vec<u8>> {
    let root = PathBuf::from(std::env::var_os("SKPWRIGHT_BUILDS_DIR")?);
    let list = std::fs::read_to_string(corpus_path("builds.sha256")).unwrap();
    let hash = list
        .lines()
        .filter_map(|l| l.split_once("  "))
        .find(|(_, t)| *t == tag)
        .unwrap_or_else(|| panic!("no {tag} in the list"))
        .0
        .to_string();
    Some(pinned_file::pinned_file(&root, &hash, tag))
}

fn corpus_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

/// Every space of the file: the model's, then each definition's.
fn spaces(f: &File17) -> Vec<&Space> {
    let mut out = vec![&f.space];
    for d in &f.space.definitions {
        if let Some(Body::Def(def)) = d.obj().map(|o| &o.body) {
            out.push(&def.space);
        }
    }
    out
}

/// The early build, the 8-bit form and the empty layer list, on the real files (opt-in, the collection is
/// not committed): the release 3 file is in the 8-bit form and holds a
/// space with an empty layer list and no active-layer pointer after it;
/// the early release 7 file holds the 179-byte display block of release 6.
#[test]
fn the_pinned_files_hold_the_state_their_rules_describe() {
    if let Some(d) = pinned("ansi-3") {
        let f = File17::read(&d).unwrap();
        assert!(f.eight_bit, "the 8-bit flag");
        assert_eq!(f.release, Release::R3);
        let empty: Vec<_> = spaces(&f)
            .into_iter()
            .filter(|s| s.layers.is_empty())
            .collect();
        assert!(!empty.is_empty(), "a space with an empty layer list");
        assert!(
            empty.iter().all(|s| s.active_layer.id().is_none()),
            "no active-layer pointer after an empty list"
        );
        assert_eq!(f.write().unwrap(), d);
    }
    if let Some(d) = pinned("early-7") {
        let f = File17::read(&d).unwrap();
        assert_eq!(f.release, Release::R7);
        assert_eq!(f.display_release(), Release::R6);
        assert_eq!(f.rendering.fields.0.len(), 179, "the display block");
        assert_eq!(f.release.rendering_len_in(f.classes), 179);
        assert_eq!(f.write().unwrap(), d);
    }
}

/// A string of 255 bytes or more in the 8-bit form takes `FF` and a WORD
/// below 0xFFFE, and `FF FF FF` and a DWORD from there (`FF FE` is the
/// UTF-16 marker): written and read back alike, never as `FF FE FF`.
#[test]
fn the_8_bit_form_escalates_its_length_without_the_utf16_marker() {
    for n in [254usize, 255, 300, 0xFFFD, 0xFFFE, 0xFFFF + 1] {
        let mut f = File17::read(&corpus("3/layers.skp")).unwrap();
        f.eight_bit = true;
        f.doc_name = S16(vec![0x61; n]);
        let bytes = f.write().unwrap();
        let prefix = if n < 0xFF {
            1
        } else if n < 0xFFFE {
            3
        } else {
            7
        };
        let at = positions(&bytes, &[0x61; 8])[0] - prefix;
        let head = &bytes[at..at + 7];
        match n {
            254 => assert_eq!(head[0], 254),
            255 | 300 | 0xFFFD => assert_eq!(head[..3], [0xFF, n as u8, (n >> 8) as u8]),
            _ => assert_eq!(head[..3], [0xFF, 0xFF, 0xFF]),
        }
        assert_ne!(head[..3], [0xFF, 0xFE, 0xFF]);
        let g = read_back(&bytes);
        assert_eq!(g.doc_name.0.len(), n);
    }
}
