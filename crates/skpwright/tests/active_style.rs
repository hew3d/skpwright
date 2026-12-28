//! §16.14: a saved style keeps its own settings in its style document,
//! and the current settings, which may differ, sit in `model.dat` and in
//! the `<name>_1` document. A model read from the 2026 container and
//! written anew keeps the two apart.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget, Build};
use skpwright::{Release, WriteEnv};

fn corpus(name: &str) -> Vec<u8> {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("../../corpus");
    path.push(name);
    std::fs::read(path).unwrap()
}

fn row(release: Release) -> ArchiveTarget {
    ArchiveTarget::Build(Build::of_release(release).unwrap())
}

fn write(m: &Model, target: ArchiveTarget) -> Vec<u8> {
    let env = WriteEnv::new(1_700_000_000, 7);
    m.to_archive_with(target, env).unwrap().0
}

/// The settings of the active style's document and of its `_1` document,
/// item id to value text.
fn documents(file: &[u8]) -> [BTreeMap<u32, String>; 2] {
    let m = Model::parse(file).unwrap();
    let name = m.styles[m.active_style.unwrap()].name.clone();
    let doc = Document::open(file).unwrap();
    [name.clone(), format!("{name}_1")].map(|folder| {
        let xml = doc.entry(&format!("styles/{folder}/style.xml")).unwrap();
        std::str::from_utf8(xml)
            .unwrap()
            .split("<sty:item id=\"")
            .skip(1)
            .map(|item| {
                let id = item[..item.find('"').unwrap()].parse().unwrap();
                let value = &item[item.find("<t:variant").unwrap()..];
                let value = &value[value.find('>').unwrap() + 1..];
                (id, value[..value.find('<').unwrap()].to_string())
            })
            .collect()
    })
}

/// Where the current settings equal the active style, the written bytes are
/// held: a change to them is a change of the writer's output.
#[test]
fn equal_settings_write_the_same_bytes() {
    for (name, release, hash) in [
        (
            "2026/box.skp",
            Release::R2026,
            "2c5dbbec4c7aa10dd5a28d6e224b48e8a4ab21ed2c39d429a217fb38a04f8fc0",
        ),
        (
            "2026/box.skp",
            Release::R2027,
            "9fcea430a683eefde14b4228c34c505899b9d2673f40171ac4a0219dcb601679",
        ),
        (
            "2027/n-base.skp",
            Release::R2026,
            "5b39612f80ec9337f1dace6e4c7468b030f56478411a15303be8ad7d2bb4decc",
        ),
        (
            "2027/n-base.skp",
            Release::R2027,
            "4a34c1217a05ec54b02dbd49ec9e4f42afee5a7e98dc888684195b2d855a8ba3",
        ),
    ] {
        let m = Model::parse(&corpus(name)).unwrap();
        let got = common::sha256(&write(&m, row(release)));
        assert_eq!(got, hash, "{name} at {release:?}");
    }
}

/// SketchUp's own save of an edited, not updated style holds the two
/// documents apart (edge color mode, item 1002). Written anew, each
/// document keeps its values.
#[test]
fn an_edited_style_stays_apart_from_the_current_settings() {
    let data = corpus("2027/n-style-edge-colour.skp");
    let [style, current] = documents(&data);
    assert_ne!(style[&1002], current[&1002]);

    let m = Model::parse(&data).unwrap();
    for target in [row(Release::R2027), ArchiveTarget::ByContent] {
        let [s, c] = documents(&write(&m, target));
        assert_eq!(s[&1002], style[&1002], "style, {target:?}");
        assert_eq!(c[&1002], current[&1002], "current, {target:?}");
    }
}

/// A file whose current section fill color (item 7016 of the `_1`
/// document) is not the one its active style stores: the style keeps all
/// of its stored settings, and the current color goes to the current
/// settings only.
#[test]
fn the_active_style_keeps_its_stored_settings() {
    let data = corpus("2025/genuine_scenes_2025.skp");
    let name = active_name(&data);
    let data = with_style_xml(&data, &format!("{name}_1"), |x| {
        with_item(x, 7016, "-11111111")
    });
    let [style, _] = documents(&data);
    let m = Model::parse(&data).unwrap();
    let active = m.active_style.unwrap();
    let current = m.rendering.as_ref().unwrap().section_fill_color;
    assert_ne!(current, m.styles[active].settings.section_fill_color);

    let own = ArchiveTarget::Build(Build::of_model(&m).unwrap());
    for target in [
        own,
        row(Release::R2026),
        row(Release::R2027),
        ArchiveTarget::ByContent,
    ] {
        let written = write(&m, target);
        let [s, _] = documents(&written);
        for (id, value) in &style {
            if let Some(got) = s.get(id) {
                assert_eq!(got, value, "item {id}, {target:?}");
            }
        }
        assert_eq!(s[&7016], style[&7016], "{target:?}");
        let back = Model::parse(&written).unwrap();
        assert_eq!(back.rendering.unwrap().section_fill_color, current);
    }
    // At the file's own build the style holds the same items as read.
    assert_eq!(documents(&write(&m, own))[0], style);
}

/// A style whose archive holds no style document has no stored settings
/// to keep: the active one takes the current settings.
#[test]
fn an_active_style_without_a_document_takes_the_current_settings() {
    let data = corpus("2026/box.skp");
    let m = Model::parse(&data).unwrap();
    let name = m.styles[m.active_style.unwrap()].name.clone();
    let [_, current] = documents(&data);
    let mut doc = Document::open(&data).unwrap();
    assert!(doc.remove_entry(&format!("styles/{name}/style.xml")));
    let m = Model::parse(&doc.write().unwrap()).unwrap();
    assert!(m.styles[m.active_style.unwrap()].items.is_empty());

    for target in [row(Release::R2027), ArchiveTarget::ByContent] {
        let [s, mut c] = documents(&write(&m, target));
        for (id, value) in &s {
            assert_eq!(c.get(id), Some(value), "item {id}, {target:?}");
        }
        // Every document of 27 holds 7019 and 7020; the 2026 source holds
        // neither.
        if matches!(target, ArchiveTarget::Build(_)) {
            assert!(c.remove(&7019).is_some() && c.remove(&7020).is_some());
        }
        assert_eq!(c, current, "{target:?}");
    }
}

/// The `<name>_1` document is not a print of the current settings in
/// `model.dat`: the two may differ, and the file's scenes follow the
/// document when the web app saves it (item 7016). Written anew, it keeps
/// the source's stored values.
#[test]
fn the_current_document_keeps_its_stored_values() {
    for name in ["2025/genuine_scenes_2025.skp", "2023/test_axes.skp"] {
        let data = corpus(name);
        let [_, current] = documents(&data);
        let m = Model::parse(&data).unwrap();
        for target in [
            ArchiveTarget::Build(Build::of_model(&m).unwrap()),
            row(Release::R2026),
            row(Release::R2027),
            ArchiveTarget::ByContent,
        ] {
            let [_, got] = documents(&write(&m, target));
            let differing: Vec<_> = current
                .iter()
                .filter_map(|(id, value)| {
                    let written = got.get(id)?;
                    (written != value).then_some((*id, value.clone(), written.clone()))
                })
                .collect();
            assert!(
                differing.is_empty(),
                "{name}, {target:?}: (item, stored, written) {differing:?}"
            );
            assert_eq!(got[&7016], current[&7016], "{name}, {target:?}");
        }
    }
}

fn modified(m: &Model) -> bool {
    m.style_modified
}

/// Editing the display settings of a model read from the 2026 container
/// writes the `<name>_1` document from the edited settings, leaves the
/// named style as stored and raises the modified flag. Unedited, the
/// flag is the source's.
#[test]
fn edited_settings_go_to_the_current_document() {
    let data = corpus("2025/genuine_scenes_2025.skp");
    let [style, _] = documents(&data);
    let mut m = Model::parse(&data).unwrap();
    assert!(!modified(&m));
    let own = ArchiveTarget::Build(Build::of_model(&m).unwrap());
    let targets = [
        own,
        row(Release::R2026),
        row(Release::R2027),
        ArchiveTarget::ByContent,
    ];
    for target in targets {
        let back = Model::parse(&write(&m, target)).unwrap();
        assert!(!modified(&back), "unedited, {target:?}");
    }

    let edit = [10, 20, 30, 255];
    let text = i32::from_le_bytes(edit).to_string();
    assert_ne!(style[&7016], text);
    m.rendering.as_mut().unwrap().section_fill_color = Some(edit);
    for target in targets {
        let written = write(&m, target);
        let [s, current] = documents(&written);
        assert_eq!(current[&7016], text, "{target:?}");
        for (id, value) in &s {
            if let Some(stored) = style.get(id) {
                assert_eq!(value, stored, "style item {id}, {target:?}");
            }
        }
        let back = Model::parse(&written).unwrap();
        assert_eq!(
            back.rendering.as_ref().unwrap().section_fill_color,
            Some(edit)
        );
        assert!(modified(&back), "edited, {target:?}");
    }
}

/// A setting no style holds, edited, changes no style item, so the flag
/// stays clear where the current settings equal the style.
#[test]
fn an_edit_outside_the_style_leaves_the_flag() {
    let data = corpus("2027/n-base.skp");
    let mut m = Model::parse(&data).unwrap();
    let r = m.rendering.as_mut().unwrap();
    r.display_text = Some(!r.display_text.unwrap_or(true));
    let edited = r.display_text;
    for target in [row(Release::R2026), row(Release::R2027)] {
        let back = Model::parse(&write(&m, target)).unwrap();
        assert!(!modified(&back), "{target:?}");
        let written = back.rendering.as_ref().unwrap().display_text;
        assert_eq!(written, edited, "{target:?}");
    }
}

/// `file` with every f64 record `tag` of `model.dat` set to `value`.
fn with_f64(file: &[u8], tag: u16, value: f64) -> Vec<u8> {
    let mut doc = Document::open(file).unwrap();
    let mut dat = doc.entry("model.dat").unwrap().to_vec();
    let mut head = tag.to_le_bytes().to_vec();
    head.extend(8u32.to_le_bytes());
    let at: Vec<usize> = (0..dat.len() - 14)
        .filter(|&i| dat[i..].starts_with(&head))
        .collect();
    assert!(!at.is_empty(), "record {tag:#06x}");
    for i in at {
        dat[i + 6..i + 14].copy_from_slice(&value.to_le_bytes());
    }
    doc.set_entry("model.dat", dat);
    doc.write().unwrap()
}

/// `file` with one style document rewritten.
fn with_style_xml(file: &[u8], folder: &str, edit: impl Fn(&str) -> String) -> Vec<u8> {
    let mut doc = Document::open(file).unwrap();
    let path = format!("styles/{folder}/style.xml");
    let xml = String::from_utf8(doc.entry(&path).unwrap().to_vec()).unwrap();
    let new = edit(&xml);
    assert_ne!(new, xml);
    doc.set_entry(&path, new.into_bytes());
    doc.write().unwrap()
}

/// `xml` with the value of style item `id` replaced.
fn with_item(xml: &str, id: u32, value: &str) -> String {
    let item = xml.find(&format!("<sty:item id=\"{id}\"")).unwrap();
    let variant = item + xml[item..].find("<t:variant").unwrap();
    let start = variant + xml[variant..].find('>').unwrap() + 1;
    let end = start + xml[start..].find('<').unwrap();
    format!("{}{value}{}", &xml[..start], &xml[end..])
}

fn active_name(file: &[u8]) -> String {
    let m = Model::parse(file).unwrap();
    m.styles[m.active_style.unwrap()].name.clone()
}

/// A NaN in the current settings is not an edit: the same bits read and
/// written are the same setting.
#[test]
fn a_nan_setting_is_not_an_edit() {
    let data = corpus("2025/genuine_scenes_2025.skp");
    let name = active_name(&data);
    let data = with_style_xml(&data, &format!("{name}_1"), |x| {
        with_item(x, 7016, "-11111111")
    });
    let data = with_f64(&data, 0x7362, f64::NAN);
    let m = Model::parse(&data).unwrap();
    assert!(m.rendering.as_ref().unwrap().fog_start_m.is_nan());

    for target in [row(Release::R2027), ArchiveTarget::ByContent] {
        let written = write(&m, target);
        assert_eq!(documents(&written)[1][&7016], "-11111111", "{target:?}");
        assert!(!modified(&Model::parse(&written).unwrap()), "{target:?}");
    }
}

/// An edit that makes the current settings equal to the active style
/// clears the modified flag (§16.14).
#[test]
fn an_edit_back_to_the_style_clears_the_flag() {
    let data = corpus("2027/n-style-edge-colour.skp");
    let mut m = Model::parse(&data).unwrap();
    assert!(modified(&m));
    let style = m.styles[m.active_style.unwrap()].settings.edge_color_mode;
    let r = m.rendering.as_mut().unwrap();
    assert_ne!(r.edge_color_mode, style);
    r.edge_color_mode = style;

    for target in [row(Release::R2027), ArchiveTarget::ByContent] {
        let written = write(&m, target);
        let [s, c] = documents(&written);
        assert_eq!(s[&1002], c[&1002], "{target:?}");
        assert!(!modified(&Model::parse(&written).unwrap()), "{target:?}");
    }
}

/// The `_1` document is kept where `model.dat` holds no rendering record.
#[test]
fn the_current_document_is_kept_without_a_rendering_record() {
    let data = corpus("2025/genuine_scenes_2025.skp");
    let name = active_name(&data);
    let data = with_style_xml(&data, &format!("{name}_1"), |x| {
        with_item(x, 7016, "-11111111")
    });
    let mut doc = Document::open(&data).unwrap();
    let mut tree = doc.tree().unwrap();
    let record = tree
        .children_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r.tag == 0x01FB)
        .unwrap();
    record.tag = 0x7FFF;
    doc.set_tree(&tree);
    let m = Model::parse(&doc.write().unwrap()).unwrap();
    assert!(m.rendering.is_none());

    for target in [row(Release::R2027), ArchiveTarget::ByContent] {
        let written = write(&m, target);
        assert_eq!(documents(&written)[1][&7016], "-11111111", "{target:?}");
    }
}

/// The `_1` document's strokes are its own, not the active style's.
#[test]
fn the_current_document_keeps_its_strokes() {
    let data = corpus("2026/style-sketchy.skp");
    let name = active_name(&data);
    let data = with_style_xml(&data, &format!("{name}_1"), |x| {
        x.replace("haloLength=\"4\"", "haloLength=\"17\"")
    });
    let m = Model::parse(&data).unwrap();

    for target in [row(Release::R2027), ArchiveTarget::ByContent] {
        let written = write(&m, target);
        let doc = Document::open(&written).unwrap();
        for (folder, halo) in [(format!("{name}_1"), "17"), (name.clone(), "4")] {
            let xml = doc.entry(&format!("styles/{folder}/style.xml")).unwrap();
            let xml = std::str::from_utf8(xml).unwrap();
            assert!(
                xml.contains(&format!("haloLength=\"{halo}\"")),
                "{folder}, {target:?}"
            );
        }
    }
}

/// A style document whose items are all zero is a document: its values are
/// not replaced by the current settings.
#[test]
fn a_document_of_zero_settings_is_not_a_missing_document() {
    let data = corpus("2026/box.skp");
    let name = active_name(&data);
    let data = with_style_xml(&data, &name, |x| {
        // Keep item 2004 (x-ray) alone, off.
        let x = with_item(x, 2004, "0");
        let mut out = String::new();
        let mut rest = x.as_str();
        while let Some(at) = rest.find("<sty:item ") {
            let end = at + rest[at..].find("</sty:item>").unwrap() + "</sty:item>".len();
            out.push_str(&rest[..at]);
            if rest[at..end].starts_with("<sty:item id=\"2004\"") {
                out.push_str(&rest[at..end]);
            }
            rest = &rest[end..];
        }
        out + rest
    });
    let m = Model::parse(&data).unwrap();
    let style = &m.styles[m.active_style.unwrap()];
    assert_eq!(style.settings, Default::default());
    assert!(style.items.is_empty() && style.strokes.is_none());
    assert_ne!(m.rendering.as_ref().unwrap().face_style, 0);

    for target in [row(Release::R2027), ArchiveTarget::ByContent] {
        let [s, _] = documents(&write(&m, target));
        // The file's own row, by content, keeps the items the document holds.
        let want = (target != ArchiveTarget::ByContent).then_some("0");
        assert_eq!(s.get(&2001).map(|v| v.as_str()), want, "{target:?}");
    }
}

/// A file of the stream container keeps the saved style and the current
/// settings apart (`2017/match-photo.skp`: the active style shows the sky,
/// the current settings do not). Written as an archive file, the style is
/// written as held and the current-settings document comes from the display
/// settings.
#[test]
fn a_stream_files_active_style_is_written_as_held() {
    let m = Model::parse(&corpus("2017/match-photo.skp")).unwrap();
    let active = m.active_style.unwrap();
    let style = &m.styles[active].settings;
    let current = m.rendering.as_ref().unwrap();
    assert!(style.sky && !current.sky, "the witness holds them apart");

    for target in [row(Release::R2027), ArchiveTarget::ByContent] {
        let written = write(&m, target);
        let [s, c] = documents(&written);
        assert!(
            s.iter()
                .any(|(id, value)| c.get(id).is_some_and(|v| v != value)),
            "the two documents differ, {target:?}"
        );
        let back = Model::parse(&written).unwrap();
        let held = &back.styles[back.active_style.unwrap()].settings;
        assert_eq!(held.sky, style.sky, "{target:?}");
        assert_eq!(
            back.rendering.as_ref().unwrap().sky,
            current.sky,
            "{target:?}"
        );
    }
}

/// An active style with no settings, items or strokes of its own takes the
/// display settings, whatever the origin of the model.
#[test]
fn a_stream_models_empty_active_style_takes_the_current_settings() {
    let mut m = Model::parse(&corpus("2017/match-photo.skp")).unwrap();
    let active = m.active_style.unwrap();
    let style = &mut m.styles[active];
    style.settings = Default::default();
    style.items.clear();
    style.strokes = None;
    let current = m.rendering.clone().unwrap();

    for target in [row(Release::R2027), ArchiveTarget::ByContent] {
        let back = Model::parse(&write(&m, target)).unwrap();
        let held = &back.styles[back.active_style.unwrap()].settings;
        assert_eq!(held.sky, current.sky, "{target:?}");
        assert_eq!(held.face_style, current.face_style, "{target:?}");
        assert_eq!(held.edges, current.edges, "{target:?}");
    }
}
