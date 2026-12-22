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
