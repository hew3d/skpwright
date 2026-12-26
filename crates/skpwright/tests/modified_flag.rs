//! §16.14: the modified flag (`0x697c`) follows an edit to the active
//! style's own settings. While the rendering settings are as read, the
//! flag is 1 when a scalar setting of the active style differs from what
//! was read for that style, else the stored value. Neither the `_1`
//! document nor the current view takes part.

mod common;
mod written;

use common::model;
use skpwright::unstable::census::LeafValue;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build, StreamDocument};
use skpwright::{Feature, NoteKind, Release, RenderingOptions};
use written::*;

/// The byte of `0x697c` in a written file.
fn flag(bytes: &[u8]) -> u8 {
    let w = root(bytes);
    let found = all_below(&w, 0x697C);
    assert_eq!(found.len(), 1);
    leaf(found[0])[0]
}

/// The flag of `m` written at its own row, 2026, 2027 and by content.
fn flags(m: &Model) -> [(&'static str, u8); 4] {
    let own = ArchiveTarget::Build(Build::of_model(m).expect("a row"));
    [
        ("own row", own),
        ("2026", ArchiveTarget::Release(Release::R2026)),
        ("2027", ArchiveTarget::Release(Release::R2027)),
        ("by content", ArchiveTarget::ByContent),
    ]
    .map(|(what, t)| (what, flag(&m.to_archive_with(t, env()).unwrap().0)))
}

fn assert_flags(m: &Model, want: u8, what: &str) {
    for (target, got) in flags(m) {
        assert_eq!(got, want, "{what}, {target}");
    }
}

fn active(m: &mut Model) -> &mut RenderingOptions {
    let i = m.active_style.expect("an active style");
    &mut m.styles[i].settings
}

type Edit = (&'static str, fn(&mut RenderingOptions));

/// One setting of each kind a style holds: a switch, a number, a color.
const EDITS: [Edit; 4] = [
    ("edges", |r| r.edges = !r.edges),
    ("edge colour mode", |r| {
        r.edge_color_mode = u32::from(r.edge_color_mode == 0)
    }),
    ("ground colour", |r| r.ground_color = [1, 2, 3, 255]),
    ("section fill color", |r| {
        r.section_fill_color = Some([4, 5, 6, 255])
    }),
];

#[test]
fn an_edit_to_the_active_style_raises_the_flag() {
    for file in [
        "2027/n-base.skp",
        "2026/box.skp",
        "2025/genuine_scenes_2025.skp",
    ] {
        for (what, edit) in EDITS {
            let mut m = model(file);
            assert_flags(&m, 0, &format!("{file} unedited"));
            edit(active(&mut m));
            assert_flags(&m, 1, &format!("{file} {what}"));
        }
    }
}

#[test]
fn an_edit_back_returns_the_flag_to_the_stored_value() {
    let mut m = model("2027/n-base.skp");
    let read = active(&mut m).clone();
    active(&mut m).edges = !read.edges;
    assert_flags(&m, 1, "edited");
    active(&mut m).edges = read.edges;
    assert_flags(&m, 0, "edited back");
}

/// Passes before the change in part: a stored 1 stays through an edit and
/// its reverse.
#[test]
fn a_stored_flag_is_not_cleared_by_an_edit_back() {
    let mut m = model("2027/n-style-edge-colour.skp");
    assert_flags(&m, 1, "unedited");
    let edges = active(&mut m).edges;
    active(&mut m).edges = !edges;
    assert_flags(&m, 1, "edited");
    active(&mut m).edges = edges;
    assert_flags(&m, 1, "edited back");
}

/// `file` with its current section fill color (item 7016 of the `_1`
/// document) changed, so that it is not the active style's.
fn view_apart_from_the_style(file: &str) -> Model {
    let mut d = doc(&common::corpus_bytes(file));
    let name = d
        .entry_names()
        .into_iter()
        .find(|n| n.ends_with("_1/style.xml"))
        .expect("a _1 document")
        .to_string();
    let xml = String::from_utf8(d.entry(&name).unwrap().to_vec()).unwrap();
    let old = item(&xml, 7016).expect("7016").to_string();
    let (_, was) = value(&xml, 7016).unwrap();
    let new = old.replace(&format!(">{was}</"), ">-11111111</");
    assert_ne!(new, old);
    d.set_entry(&name, xml.replace(&old, &new).into_bytes());
    Model::parse(&d.write().expect("writes")).expect("parses")
}

/// The comparison is with the style's own settings as read: an edit that
/// makes the style equal to the current view still raises the flag.
#[test]
fn an_edit_towards_the_view_raises_the_flag() {
    let mut m = view_apart_from_the_style("2025/genuine_scenes_2025.skp");
    let view = m.rendering.as_ref().unwrap().section_fill_color;
    assert_ne!(view, active(&mut m).section_fill_color);
    assert_flags(&m, 0, "unedited, the style apart from the view");
    active(&mut m).section_fill_color = view;
    assert_flags(&m, 1, "the view's colour");
}

/// Passes before the change.
#[test]
fn a_watermark_edit_leaves_the_flag() {
    let mut m = model("2026/box.skp");
    let i = m.active_style.unwrap();
    assert!(!m.styles[i].watermarks.is_empty());
    let w = &mut m.styles[i].watermarks[0];
    w.blend = 0.125;
    w.tiled = !w.tiled;
    assert_flags(&m, 0, "watermark");
}

/// Passes before the change.
#[test]
fn a_stroke_edit_leaves_the_flag() {
    let mut m = model("2026/style-sketchy.skp");
    let i = m.active_style.unwrap();
    let before = flags(&m);
    let strokes = m.styles[i].strokes.as_mut().expect("strokes");
    strokes.halo_length += 13;
    assert_eq!(flags(&m), before);
}

/// Passes before the change.
#[test]
fn an_edit_to_another_style_leaves_the_flag() {
    let mut m = model("2026/style-sketchy.skp");
    let i = m.active_style.unwrap();
    let other = (0..m.styles.len()).find(|&j| j != i).expect("two styles");
    let before = flags(&m);
    m.styles[other].settings.edges = !m.styles[other].settings.edges;
    assert_eq!(flags(&m), before);
}

/// Passes before the change: the hatch of the display settings is no
/// setting of the style.
#[test]
fn a_hatch_edit_leaves_the_flag() {
    let mut m = model("2027/g-render-hatch.skp");
    let at_27 = ArchiveTarget::Release(Release::R2027);
    let stored = flag(&m.to_archive_with(at_27, env()).unwrap().0);
    assert_eq!(stored, u8::from(m.style_modified));
    let hatch = m.features.render_hatch.as_mut().expect("a hatch");
    hatch.x_scale += 1.0;
    hatch.rotation += 1.0;
    let written = m.to_archive_with(at_27, env()).unwrap().0;
    assert_eq!(flag(&written), stored);
}

/// Passes before the change: the settings as read belong to the style at
/// that index with that guid. Another one there is compared with nothing,
/// and the stored value is written.
#[test]
fn a_style_that_is_not_the_one_read_keeps_the_stored_value() {
    let mut m = model("2027/n-base.skp");
    let i = m.active_style.unwrap();
    m.styles[i].guid = "00112233445566778899aabbccddeeff".to_string();
    m.styles[i].settings.edges = !m.styles[i].settings.edges;
    assert_flags(&m, 0, "another guid");

    let mut m = model("2026/style-sketchy.skp");
    let i = m.active_style.unwrap();
    let j = (0..m.styles.len()).find(|&j| j != i).expect("two styles");
    m.styles.swap(i, j);
    m.active_style = Some(j);
    m.styles[j].settings.edges = !m.styles[j].settings.edges;
    assert_flags(&m, 0, "moved in the list");
}

/// A named style's document holds the default section fill style off,
/// whatever the style says (`corpus/2027/n-base.skp`), so the style's own
/// value is never written and takes no part in the flag: with the view as
/// read, and with the view's value off and on.
#[test]
fn the_styles_default_section_fill_style_takes_no_part() {
    for view_fill in [None, Some(false), Some(true)] {
        let base = || {
            let mut m = model("2027/n-base.skp");
            if let Some(on) = view_fill {
                m.rendering.as_mut().unwrap().default_section_fill_style = Some(on);
            }
            m
        };
        let want = flags(&base());
        if view_fill.is_none() {
            assert_flags(&base(), 0, "unedited");
        }
        for style_fill in [None, Some(false), Some(true)] {
            let mut m = base();
            active(&mut m).default_section_fill_style = style_fill;
            assert_eq!(flags(&m), want, "view {view_fill:?}, style {style_fill:?}");
        }
    }
}

/// The flag is a value the model holds: neither writer works it out from the
/// settings of a model that was not read from a file.
#[test]
fn a_model_built_in_code_writes_the_flag_it_is_given() {
    let mut own = RenderingOptions::sketchup_default();
    own.edges = false;
    let mut current = RenderingOptions::sketchup_default();
    current.edges = true;
    let mut m = skpwright::Model::new();
    let style = m.add_style("A", own).unwrap();
    m.set_active_style(Some(style)).unwrap();
    m.set_rendering(Some(current)).unwrap();

    assert!(!m.style_modified());
    assert_eq!(both_flags(&m), [0, 0], "never set, settings apart");
    m.set_style_modified(true);
    assert!(m.style_modified());
    assert_eq!(both_flags(&m), [1, 1], "set");
    m.set_style_modified(false);
    assert_eq!(both_flags(&m), [0, 0], "cleared");
}

/// The modified flag of `m` written for the latest release and for 2017.
fn both_flags(m: &skpwright::Model) -> [u32; 2] {
    let bytes = |release| {
        let options = skpwright::WriteOptions::new().release(release).env(env());
        m.to_bytes(&options).unwrap().bytes
    };
    [
        u32::from(flag(&bytes(Release::LATEST))),
        stream_flag(&bytes(Release::R2017)).expect("a stream file with styles"),
    ]
}

/// The word `style_changed` of a stream file; `None` for one without styles.
fn stream_flag(bytes: &[u8]) -> Option<u32> {
    let leaves = skpwright::unstable::census::leaves(bytes).expect("leaves");
    let found = leaves.iter().find(|l| l.path == "File17.style_changed")?;
    match found.value {
        LeafValue::Int(v) => Some(v as u32),
        ref other => panic!("{other:?}"),
    }
}

/// The stored flag of a file of either container; `None` where it has none.
fn stored_flag(bytes: &[u8]) -> Option<u32> {
    if skpwright::unstable::raw::RawModel::parse(bytes)
        .expect("parses")
        .container
        == skpwright::Container::Stream
    {
        return stream_flag(bytes);
    }
    let w = root(bytes);
    let found = all_below(&w, 0x697C);
    found.first().map(|r| u32::from(leaf(r)[0]))
}

fn corpus_files() -> Vec<std::path::PathBuf> {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "skp") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus"),
        &mut out,
    );
    out.sort();
    out
}

/// Every committed file written back at its own release (an archive file at
/// its build row) holds the source's flag.
#[test]
fn every_committed_file_keeps_its_flag_at_its_own_release() {
    let (mut wrong, mut seen) = (Vec::new(), [0_usize; 2]);
    for path in corpus_files() {
        let bytes = std::fs::read(&path).unwrap();
        let m = Model::parse(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        if m.read_in_part() {
            continue;
        }
        let Some(want) = stored_flag(&bytes) else {
            continue;
        };
        let written = if m.container == skpwright::Container::Archive {
            let target = match Build::of_model(&m) {
                Some(b) => ArchiveTarget::Build(b),
                None => ArchiveTarget::Release(m.release().expect("a release")),
            };
            m.to_archive_with(target, env()).unwrap().0
        } else {
            StreamDocument::from_model(&m, m.release().expect("a release"))
                .unwrap_or_else(|e| panic!("{path:?}: {e}"))
                .write()
        };
        seen[usize::from(want != 0)] += 1;
        let got = stored_flag(&written);
        if got != Some(want) {
            wrong.push(format!("{path:?}: {want} written as {got:?}"));
        }
    }
    assert!(seen[0] > 0 && seen[1] > 0, "both values are seen: {seen:?}");
    assert!(
        wrong.is_empty(),
        "{} files: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(20)]
    );
}

/// A stream file's flag goes into an archive file as held, whatever the
/// settings say.
#[test]
fn a_stream_files_flag_is_written_to_an_archive_file() {
    let mut seen = 0;
    for path in corpus_files() {
        let bytes = std::fs::read(&path).unwrap();
        let m = Model::parse(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        if m.read_in_part() || m.container != skpwright::Container::Stream {
            continue;
        }
        let Some(want) = stream_flag(&bytes) else {
            continue;
        };
        let written = m
            .to_archive_with(ArchiveTarget::Release(Release::LATEST), env())
            .unwrap_or_else(|e| panic!("{path:?}: {e}"))
            .0;
        assert_eq!(u32::from(flag(&written)), want, "{path:?}");
        seen += 1;
    }
    assert!(seen > 0);
}

/// The model's flag and the flag of its current-settings record are one
/// value. A file's record that is not the plain copy is what a caller sets
/// here; the plain copy of `n-style-edge-colour` makes none, and its flag is
/// read through `style_modified()`.
#[test]
fn the_flag_and_the_records_flag_are_one_value() {
    let read = |file: &str| skpwright::Model::parse(&common::corpus_bytes(file)).unwrap();
    assert!(!read("2027/n-base.skp").style_modified());
    let mut m = read("2027/n-style-edge-colour.skp");
    assert!(m.style_modified());
    assert!(m.current_style().is_none());

    m.set_current_style(Some(apart_record(&m, true))).unwrap();
    let options = skpwright::WriteOptions::new()
        .release(Release::LATEST)
        .env(env());
    let mut m = skpwright::Model::parse(&m.to_bytes(&options).unwrap().bytes).unwrap();
    assert!(m.style_modified());
    assert!(m.current_style().expect("a record").modified);

    m.set_style_modified(false);
    assert!(!m.current_style().expect("a record").modified);

    let mut record = m.current_style().unwrap().clone();
    record.modified = true;
    m.set_current_style(Some(record)).unwrap();
    assert!(m.style_modified());
}

/// A record for the active style of `m` that is not the plain copy: it has
/// a description of its own.
fn apart_record(m: &skpwright::Model, modified: bool) -> skpwright::CurrentStyle {
    let active = m.active_style().expect("an active style");
    skpwright::CurrentStyle {
        name: format!("{}_1", m.style(active).unwrap().name()),
        description: "of its own".into(),
        modified,
    }
}

/// The reader makes no current-settings record for the plain `<active>_1`
/// copy, its flag set or not; the flag has its own place.
#[test]
fn a_plain_copy_makes_no_current_settings_record() {
    for file in [
        "2027/n-style-edge-colour.skp",
        "2027/g-render-hatch.skp",
        "2027/j-sec-fillcolor.skp",
        "2023/test_axes.skp",
        "2021/Bloc_parebaignoire_TO_STL.skp",
    ] {
        let m = skpwright::Model::parse(&common::corpus_bytes(file)).unwrap();
        assert!(m.style_modified(), "{file}");
        assert_eq!(m.current_style(), None, "{file}");
    }
}

/// A stream file's set flag, written to an archive file and read back, is
/// still the flag alone: no record appears, so a write for a stream release
/// from there reports nothing left out.
#[test]
fn a_stream_flag_through_an_archive_file_makes_no_record() {
    let m = skpwright::Model::parse(&common::corpus_bytes("2017/match-photo.skp")).unwrap();
    assert!(m.style_modified());
    assert_eq!(m.current_style(), None);
    let at = |release| {
        skpwright::WriteOptions::new()
            .release(release)
            .env(env())
            .unchecked()
    };
    let archive = m.to_bytes(&at(Release::LATEST)).unwrap().bytes;
    let back = skpwright::Model::parse(&archive).unwrap();
    assert!(back.style_modified());
    assert_eq!(back.current_style(), None);
    let stream = back.to_bytes(&at(Release::R2017)).unwrap();
    assert_eq!(stream_flag(&stream.bytes), Some(1));
    let lost: Vec<_> = stream
        .notes
        .iter()
        .filter(|n| {
            n.kind() == NoteKind::ReleaseLacksFeature(Feature::CurrentStyle)
                || n.kind() == NoteKind::ReleaseLacksFeature(Feature::ModifiedStyle)
        })
        .collect();
    assert!(lost.is_empty(), "{lost:?}");
}

/// `Feature::ModifiedStyle` is the model's flag, with a record or without.
#[test]
fn the_modified_style_feature_is_the_models_flag() {
    let used = |m: &skpwright::Model| m.features_used().contains(&Feature::ModifiedStyle);
    let mut m = skpwright::Model::new();
    assert!(!used(&m));
    m.set_style_modified(true);
    assert!(used(&m), "the flag alone");
    m.set_style_modified(false);
    assert!(!used(&m));
    for (file, want) in [
        ("2017/match-photo.skp", true),
        ("2027/n-style-edge-colour.skp", true),
        ("2027/n-base.skp", false),
    ] {
        let m = skpwright::Model::parse(&common::corpus_bytes(file)).unwrap();
        assert_eq!(used(&m), want, "{file}");
    }
}

/// A release holds the flag when a file written for it reads back with it:
/// every release with styles, the stream ones included.
#[test]
fn a_release_holds_the_modified_flag_where_its_file_stores_it() {
    let mut m = skpwright::Model::new();
    m.set_style_modified(true);
    for release in Release::ALL {
        let options = skpwright::WriteOptions::new()
            .release(release)
            .env(env())
            .unchecked();
        let written = m
            .to_bytes(&options)
            .unwrap_or_else(|e| panic!("{release:?}: {e}"));
        let back = skpwright::Model::parse(&written.bytes).unwrap();
        let want = release >= Release::R6;
        assert_eq!(back.style_modified(), want, "{release:?}: read back");
        assert_eq!(
            back.features_used().contains(&Feature::ModifiedStyle),
            want,
            "{release:?}: used"
        );
        assert_eq!(
            release.holds_feature(Feature::ModifiedStyle),
            want,
            "{release:?}: holds_feature"
        );
    }
}

/// A release without styles stores no modified flag. A set flag written for
/// one is noted; a release with styles, or a clear flag, is not.
#[test]
fn a_set_modified_flag_is_noted_where_the_release_lacks_styles() {
    let lacking = |m: &skpwright::Model, release: Release| {
        let options = skpwright::WriteOptions::new()
            .release(release)
            .env(env())
            .unchecked();
        let written = m
            .to_bytes(&options)
            .unwrap_or_else(|e| panic!("{release:?}: {e}"));
        written
            .notes
            .iter()
            .filter(|n| n.kind() == NoteKind::ReleaseLacksFeature(Feature::ModifiedStyle))
            .count()
    };
    let mut m = skpwright::Model::new();
    m.set_style_modified(true);
    for release in Release::ALL {
        let want = usize::from(release < Release::R6);
        assert_eq!(lacking(&m, release), want, "{release:?}: set");
    }
    m.set_style_modified(false);
    for release in Release::ALL {
        assert_eq!(lacking(&m, release), 0, "{release:?}: clear");
    }
}

/// The reader takes the flag from `0x697c` also where it makes no
/// current-settings record.
#[test]
fn the_flag_is_read_without_a_current_settings_record() {
    let mut d = doc(&common::corpus_bytes("2027/n-base.skp"));
    let mut tree = d.tree().unwrap();
    fn set(r: &mut skpwright::unstable::Record) {
        if let Some(kids) = r.children_mut() {
            if r_has(kids, 0x697C) {
                kids.retain(|k| k.tag != 0x697B);
            }
            for k in kids.iter_mut() {
                if k.tag == 0x697C {
                    *k = skpwright::unstable::Record::leaf(0x697C, vec![1]);
                } else {
                    set(k);
                }
            }
        }
    }
    fn r_has(kids: &[skpwright::unstable::Record], tag: u16) -> bool {
        kids.iter().any(|k| k.tag == tag)
    }
    set(&mut tree);
    d.set_tree(&tree);
    let m = skpwright::Model::parse(&d.write().unwrap()).unwrap();
    assert!(m.current_style().is_none());
    assert!(m.style_modified());
}

/// A stored 1 can be cleared by hand: the value held is the one written, in
/// either container.
#[test]
fn a_stored_flag_can_be_cleared() {
    let mut m =
        skpwright::Model::parse(&common::corpus_bytes("2027/n-style-edge-colour.skp")).unwrap();
    assert_eq!(both_flags(&m), [1, 1], "as read");
    m.set_style_modified(false);
    assert_eq!(both_flags(&m), [0, 0], "cleared");
}

/// Passes before the change: the held value replaces only what the caller
/// gave; a style edited away from the one read still raises the flag.
#[test]
fn a_cleared_flag_does_not_hide_an_edit_to_the_active_style() {
    let mut m = model("2027/n-base.skp");
    active(&mut m).edges = !active(&mut m).edges;
    let mut m = skpwright::Model::from_raw(m);
    m.set_style_modified(false);
    let options = skpwright::WriteOptions::new()
        .release(Release::LATEST)
        .env(env());
    assert_eq!(flag(&m.to_bytes(&options).unwrap().bytes), 1);
}

/// `2026/box.skp` with an edit to a setting of the view only, so that no
/// style setting differs, and `record` set as its current-settings record,
/// written and read back.
fn box_with_record(record: impl FnOnce(&str) -> skpwright::CurrentStyle) -> skpwright::Written {
    let mut m = skpwright::Model::parse(&common::corpus_bytes("2026/box.skp")).unwrap();
    let active = m.active_style().expect("an active style");
    let name = m.style(active).unwrap().name().to_string();
    let mut rendering = m.rendering().cloned().expect("settings");
    rendering.component_axes = !rendering.component_axes;
    m.set_rendering(Some(rendering)).unwrap();
    m.set_current_style(Some(record(&name))).unwrap();
    let options = skpwright::WriteOptions::new()
        .release(Release::LATEST)
        .env(env());
    m.to_bytes(&options).unwrap()
}

/// `set_current_style` stores the record as given.
#[test]
fn a_record_set_as_modified_is_written_as_modified() {
    let written = box_with_record(|name| skpwright::CurrentStyle {
        name: format!("{name}_1"),
        description: "as given".into(),
        modified: true,
    });
    assert_eq!(flag(&written.bytes), 1);
}

/// The record read back from `written` is named `name` with the
/// description given, and the write says once that it renamed `held`.
#[track_caller]
fn assert_renamed(written: &skpwright::Written, held: &str, name: &str) {
    let back = skpwright::Model::parse(&written.bytes).unwrap();
    let record = back.current_style().expect("a record");
    assert_eq!(record.name, name);
    assert_eq!(record.description, "as given");
    let want = format!(
        "the current-settings record is written as {name}: its name {held} is a folder \
         of the archive already, or holds a character a folder name cannot"
    );
    let notes: Vec<&str> = written.notes.iter().map(|n| n.message()).collect();
    assert_eq!(
        notes.iter().filter(|&&n| n == want).count(),
        1,
        "no note {want:?} in {notes:?}"
    );
}

/// The record's name is its folder's in the archive, and the active style
/// has the folder of that name: the record is written under another one,
/// with a note.
#[test]
fn a_record_named_as_the_active_style_is_renamed_with_a_note() {
    let mut given = String::new();
    let written = box_with_record(|name| {
        given = name.to_string();
        skpwright::CurrentStyle {
            name: given.clone(),
            description: "as given".into(),
            modified: true,
        }
    });
    assert_renamed(&written, &given, &format!("{given}1"));
}

/// A folder name cannot hold `/`.
#[test]
fn a_record_name_no_folder_can_have_is_changed_with_a_note() {
    let written = box_with_record(|_| skpwright::CurrentStyle {
        name: "walls/roof".into(),
        description: "as given".into(),
        modified: true,
    });
    assert_renamed(&written, "walls/roof", "walls_roof");
}

/// The file is read with its flag set and no record (the plain copy). That
/// is no word of the caller's, renamed style or not: with the current
/// settings set to the style's own values the flag is clear.
#[test]
fn a_renamed_style_leaves_a_record_as_read_to_the_settings() {
    for rename in [None, Some("Renamed")] {
        let mut m =
            skpwright::Model::parse(&common::corpus_bytes("2027/j-sec-fillcolor.skp")).unwrap();
        assert!(m.style_modified());
        assert_eq!(m.current_style(), None);
        let active = m.active_style().expect("an active style");
        if let Some(name) = rename {
            m.style_mut(active).unwrap().set_name(name).unwrap();
        }
        let own = m.style(active).unwrap().settings().clone();
        assert_ne!(m.rendering(), Some(&own));
        m.set_rendering(Some(own)).unwrap();
        let options = skpwright::WriteOptions::new()
            .release(Release::LATEST)
            .env(env());
        let written = m.to_bytes(&options).unwrap();
        assert_eq!(flag(&written.bytes), 0, "renamed to {rename:?}");
    }
}
