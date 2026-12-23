//! §16.14: the modified flag (`0x697c`) follows an edit to the active
//! style's own settings. While the rendering settings are as read, the
//! flag is 1 when a scalar setting of the active style differs from what
//! was read for that style, else the stored value. Neither the `_1`
//! document nor the current view takes part.

mod common;
mod written;

use common::model;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build};
use skpwright::{Release, RenderingOptions};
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

/// The comparison is with the style's own settings as read: an edit that
/// makes the style equal to the current view still raises the flag.
#[test]
fn an_edit_towards_the_view_raises_the_flag() {
    let mut m = model("2025/genuine_scenes_2025.skp");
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
    let read = u8::from(
        m.features
            .current_style
            .as_ref()
            .is_some_and(|c| c.modified),
    );
    assert_eq!(stored, read);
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

/// The current settings of a model made through the API differ from the
/// active style in a setting the style holds, so the written flag is 1.
#[ignore = "open: the modified flag of a model built in code follows the current settings only once the reader takes them from the current-settings document"]
#[test]
fn an_api_model_whose_settings_differ_from_the_active_style_raises_the_flag() {
    let mut own = RenderingOptions::sketchup_default();
    own.edges = false;
    let mut current = RenderingOptions::sketchup_default();
    current.edges = true;
    let mut m = skpwright::Model::new();
    let style = m.add_style("A", own).unwrap();
    m.set_active_style(Some(style)).unwrap();
    m.set_rendering(Some(current)).unwrap();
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

/// The record read from the file is set as modified. A rename of the active
/// style renames that record too, which is no word of the caller's: with the
/// current settings set to the style's own values the flag is clear.
#[test]
fn a_renamed_style_leaves_a_record_as_read_to_the_settings() {
    for rename in [None, Some("Renamed")] {
        let mut m =
            skpwright::Model::parse(&common::corpus_bytes("2027/j-sec-fillcolor.skp")).unwrap();
        assert!(m.current_style().expect("a record").modified);
        let active = m.active_style().expect("an active style");
        if let Some(name) = rename {
            m.style_mut(active).unwrap().set_name(name).unwrap();
            let record = &m.current_style().expect("a record").name;
            assert_eq!(record, &format!("{name}_1"));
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
