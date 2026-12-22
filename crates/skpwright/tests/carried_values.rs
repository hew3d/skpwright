//! What a 2026-container file holds beyond the model's public content is
//! written back while the thing that owns it is as read: the camera byte
//! `0x34ce` (§16.9), the paint-tool flag `0x7382` (§16.10), the meta
//! strings `0x6a`, `0x6b`, `0x6c` and `0x6e` (§16.1), the line-style color
//! `0x407b` (§16.14) and the number of a save-history entry (§16.27).
//! Everything here is read from written bytes.
//!
//! Witnesses: `third-party/theater-2026.skp` holds `0x34ce` = 1 on 31 of
//! its definitions' cameras; `2021/SpacerConnector.skp`,
//! `2022/Camera_holder_Magician.skp` and `2023/test_axes.skp` hold
//! `0x7382` = 1 on the view, `2026/two-scenes.skp` on its scenes;
//! `2024/startup_seed.skp` holds `0x6a` and `0x6b`;
//! `2021/SpacerConnector.skp` holds a line-style color of `00000000` and
//! `2021/tool_holder_4.skp` one of `000000ff`. What no committed file holds
//! is added to one through `Document`.

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;
mod written;

use common::{corpus_bytes, model};
use conformance::evidence as history;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{
    ArchiveDocument as Document, ArchiveTarget, Build, Record, Revision, StreamDocument,
};
use skpwright::Release;
use written::*;

const THEATER: &str = "third-party/theater-2026.skp";
const SPACER: &str = "2021/SpacerConnector.skp";
const HOLDER: &str = "2022/Camera_holder_Magician.skp";
const AXES: &str = "2023/test_axes.skp";
const SCENES: &str = "2026/two-scenes.skp";
const SEED: &str = "2024/startup_seed.skp";
const TOOL_HOLDER: &str = "2021/tool_holder_4.skp";
const BOX: &str = "2026/box.skp";

const RELEASES: [Release; 7] = [
    Release::R2021,
    Release::R2022,
    Release::R2023,
    Release::R2024,
    Release::R2025,
    Release::R2026,
    Release::R2027,
];

fn to(m: &Model, target: ArchiveTarget) -> Vec<u8> {
    m.to_archive_with(target, env())
        .unwrap_or_else(|e| panic!("{target:?}: {e}"))
        .0
}

fn release(m: &Model, r: Release) -> Vec<u8> {
    to(m, ArchiveTarget::Release(r))
}

fn own_row(m: &Model) -> ArchiveTarget {
    ArchiveTarget::Build(Build::of_model(m).expect("a row"))
}

/// `m` written as the desktop build `label`, which no release need name.
fn written_at(m: &Model, label: &str) -> Vec<u8> {
    Build::rows()
        .iter()
        .find_map(|&b| {
            let (bytes, _) = m.to_archive_with(ArchiveTarget::Build(b), env()).ok()?;
            let back = Model::parse(&bytes).ok()?;
            let web = back.save_history().last()?.app == "SketchUp Web";
            (!web && back.version == label).then_some(bytes)
        })
        .unwrap_or_else(|| panic!("a desktop row {label}"))
}

// ---------------------------------------------------------------- reading

fn child(r: &Record, tag: u16) -> Option<&Record> {
    kids(r).iter().find(|k| k.tag == tag)
}

fn byte(r: &Record, tag: u16) -> Option<u8> {
    child(r, tag).map(|k| leaf(k)[0])
}

/// The `0x34ce` of the camera under `r`, `None` where the record is absent.
fn camera_byte(r: &Record) -> Option<u8> {
    byte(only(r, 0x34BC, "camera"), 0x34CE)
}

fn view_camera(bytes: &[u8]) -> Option<u8> {
    camera_byte(only(&root(bytes), 0x01FA, "view"))
}

fn scene_cameras(bytes: &[u8]) -> Vec<Option<u8>> {
    all_below(&root(bytes), 0x714A)
        .into_iter()
        .map(camera_byte)
        .collect()
}

/// The `0x34ce` of each definition's camera, in file order.
fn definition_cameras(bytes: &[u8]) -> Vec<Option<u8>> {
    all_below(&root(bytes), 0x251D)
        .into_iter()
        .map(camera_byte)
        .collect()
}

/// Every camera of a file: the view's, the scenes', the definitions'.
fn cameras(bytes: &[u8]) -> (Option<u8>, Vec<Option<u8>>, Vec<Option<u8>>) {
    (
        view_camera(bytes),
        scene_cameras(bytes),
        definition_cameras(bytes),
    )
}

fn view_paint(bytes: &[u8]) -> Option<u8> {
    byte(view_rendering(&root(bytes)), 0x7382)
}

fn scene_paints(bytes: &[u8]) -> Vec<Option<u8>> {
    all_below(&root(bytes), 0x714D)
        .into_iter()
        .map(|s| byte(only(s, 0x733C, "scene"), 0x7382))
        .collect()
}

/// The color `0x407b` of each line style.
fn line_colours(bytes: &[u8]) -> Vec<Vec<u8>> {
    all_below(&root(bytes), 0x4076)
        .into_iter()
        .map(|s| leaf(only(s, 0x407B, "line style")).to_vec())
        .collect()
}

fn twelve(colour: [u8; 4]) -> Vec<Vec<u8>> {
    vec![colour.to_vec(); 12]
}

const CLEAR: [u8; 4] = [0, 0, 0, 0];
const OPAQUE: [u8; 4] = [0, 0, 0, 255];

const META_STRINGS: [u16; 4] = [0x6A, 0x6B, 0x6C, 0x6E];

fn meta_strings(bytes: &[u8]) -> [String; 4] {
    META_STRINGS.map(|t| String::from_utf8(meta_field(bytes, t)).expect("UTF-8"))
}

/// `u16 tag | u32 length | payload` records.
fn split(mut d: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut out = Vec::new();
    while d.len() >= 6 {
        let tag = u16::from_le_bytes([d[0], d[1]]);
        let n = u32::from_le_bytes([d[2], d[3], d[4], d[5]]) as usize;
        out.push((tag, d[6..6 + n].to_vec()));
        d = &d[6 + n..];
    }
    out
}

fn join(records: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (tag, data) in records {
        out.extend(tag.to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    }
    out
}

/// The history entries: application, time and `0xcd` if the entry has one.
fn history(bytes: &[u8]) -> Vec<(String, Vec<u8>, Option<Vec<u8>>)> {
    let find = |records: &[u8], tag| split(records).into_iter().find(|r| r.0 == tag).unwrap().1;
    let list = find(&find(&meta_field(bytes, 0x78), 0xC8), 0xC9);
    split(&list)
        .into_iter()
        .map(|(_, entry)| {
            let f = split(&entry);
            let get = |t| f.iter().find(|r| r.0 == t).map(|r| r.1.clone());
            (
                String::from_utf8(get(0xCB).unwrap()).unwrap(),
                get(0xCC).unwrap(),
                get(0xCD),
            )
        })
        .collect()
}

// --------------------------------------------------------------- fixtures

/// `file` with its record tree changed by `f`.
fn with_tree(file: &[u8], f: impl FnOnce(&mut Record)) -> Vec<u8> {
    let mut d = Document::open(file).unwrap();
    let mut tree = d.tree().unwrap();
    f(&mut tree);
    d.set_tree(&tree);
    d.write().unwrap()
}

/// Every record of `tag` below `r`, in file order.
fn each(r: &mut Record, tag: u16, f: &mut dyn FnMut(&mut Record)) {
    let Some(children) = r.children_mut() else {
        return;
    };
    for k in children {
        if k.tag == tag {
            f(k);
        }
        each(k, tag, f);
    }
}

/// The `n`th record of `tag` below `r`.
fn nth<'a>(r: &'a mut Record, tag: u16, n: usize, f: impl FnOnce(&mut Record) + 'a) {
    let mut f = Some(f);
    let mut i = 0;
    each(r, tag, &mut |k| {
        if i == n {
            (f.take().expect("once"))(k);
        }
        i += 1;
    });
    assert!(f.is_none(), "no record {tag:#06x} number {n}");
}

fn set_leaf(r: &mut Record, tag: u16, value: &[u8]) {
    let mut found = 0;
    each(r, tag, &mut |k| {
        *k = Record::leaf(tag, value);
        found += 1;
    });
    assert_eq!(found, 1, "one {tag:#06x}");
}

/// `two-scenes.skp` with `0x34ce` = 1 on the view camera and on the second
/// scene's. No committed file holds either.
fn scene_camera_fixture() -> Vec<u8> {
    let file = with_tree(&corpus_bytes(SCENES), |root| {
        nth(root, 0x01FA, 0, |v| set_leaf(v, 0x34CE, &[1]));
        nth(root, 0x714A, 1, |c| set_leaf(c, 0x34CE, &[1]));
    });
    let m = Model::parse(&file).unwrap();
    assert_eq!(m.scenes.len(), 2);
    assert_ne!(m.scenes[0].camera, m.scenes[1].camera, "cameras differ");
    assert_eq!(cameras(&file).0, Some(1));
    assert_eq!(scene_cameras(&file), [Some(0), Some(1)]);
    file
}

/// `two-scenes.skp` with `0x7382` = 0 on the first scene and 1 on the
/// second, whose rendering settings are made to differ.
fn scene_paint_fixture() -> Vec<u8> {
    let file = with_tree(&corpus_bytes(SCENES), |root| {
        nth(root, 0x714D, 0, |s| {
            set_leaf(s, 0x7382, &[0]);
            set_leaf(s, 0x7357, &[1, 2, 3, 255]);
        });
    });
    let m = Model::parse(&file).unwrap();
    assert_ne!(m.scenes[0].rendering, m.scenes[1].rendering);
    assert_eq!(scene_paints(&file), [Some(0), Some(1)]);
    assert_eq!(view_paint(&file), Some(0));
    file
}

const STRINGS: [&str; 4] = ["Plan View", "A description.", "third", "fourth é"];

/// `box.skp` with all four meta strings set. No committed file holds
/// `0x6c` or `0x6e`.
fn meta_fixture() -> Vec<u8> {
    let data = corpus_bytes(BOX);
    let mut d = Document::open(&data).unwrap();
    let mut top = split(d.entry("meta/meta.dat").unwrap());
    let mut fields = split(&top[0].1);
    for (tag, text) in META_STRINGS.iter().zip(STRINGS) {
        fields.iter_mut().find(|r| r.0 == *tag).unwrap().1 = text.as_bytes().to_vec();
    }
    top[0].1 = join(&fields);
    d.set_entry("meta/meta.dat", join(&top));
    let file = d.write().unwrap();
    assert_eq!(meta_strings(&file), STRINGS);
    file
}

const COLOUR: [u8; 4] = [0x11, 0x22, 0x33, 0x44];

/// `box.skp` with a line-style color no writer's default is.
fn colour_fixture() -> Vec<u8> {
    let file = with_tree(&corpus_bytes(BOX), |root| {
        each(root, 0x4076, &mut |s| set_leaf(s, 0x407B, &COLOUR));
    });
    assert_eq!(line_colours(&file), twelve(COLOUR));
    file
}

// ---------------------------------------------------------- camera 0x34ce

/// The positions, in file order, of the definitions whose camera holds 1.
fn ones(cameras: &[Option<u8>]) -> Vec<usize> {
    (0..cameras.len())
        .filter(|&i| cameras[i] == Some(1))
        .collect()
}

#[test]
fn a_definition_camera_keeps_its_byte() {
    let data = corpus_bytes(THEATER);
    let source = definition_cameras(&data);
    assert_eq!(ones(&source).len(), 31);
    assert_eq!(view_camera(&data), Some(0));
    let m = Model::parse(&data).unwrap();
    for target in [
        own_row(&m),
        ArchiveTarget::ByContent,
        ArchiveTarget::Revision(Revision::R18),
        ArchiveTarget::Release(Release::R2022),
        ArchiveTarget::Release(Release::R2025),
        ArchiveTarget::Release(Release::R2027),
    ] {
        let bytes = to(&m, target);
        assert_eq!(definition_cameras(&bytes), source, "{target:?}");
        assert_eq!(view_camera(&bytes), Some(0), "{target:?}");
    }
}

#[test]
fn view_and_scene_cameras_keep_their_byte() {
    let m = Model::parse(&scene_camera_fixture()).unwrap();
    for target in [
        own_row(&m),
        ArchiveTarget::ByContent,
        ArchiveTarget::Release(Release::R2027),
    ] {
        let bytes = to(&m, target);
        assert_eq!(view_camera(&bytes), Some(1), "{target:?}");
        assert_eq!(scene_cameras(&bytes), [Some(0), Some(1)], "{target:?}");
    }
}

/// The definitions of `m` that have a camera, in the order they are
/// written.
fn with_camera(m: &Model) -> Vec<usize> {
    (0..m.definitions.len())
        .filter(|&i| m.definitions[i].thumbnail_camera.is_some())
        .collect()
}

#[test]
fn an_edited_definition_camera_loses_only_its_own_byte() {
    let data = corpus_bytes(THEATER);
    let mut want = definition_cameras(&data);
    let mut m = Model::parse(&data).unwrap();
    let owners = with_camera(&m);
    assert_eq!(owners.len(), want.len());
    let at = ones(&want)[3];
    m.definitions[owners[at]]
        .thumbnail_camera
        .as_mut()
        .unwrap()
        .fov_deg += 1.0;
    want[at] = Some(0);
    assert_eq!(definition_cameras(&release(&m, Release::R2027)), want);
}

/// Keys are indexes: two definitions of one name keep their own bytes.
#[test]
fn definitions_of_one_name_keep_their_own_bytes() {
    let data = corpus_bytes(THEATER);
    let want = definition_cameras(&data);
    let mut m = Model::parse(&data).unwrap();
    let owners = with_camera(&m);
    let one = ones(&want)[0];
    let zero = want.iter().position(|c| *c == Some(0)).unwrap();
    let name = m.definitions[owners[one]].name.clone();
    m.definitions[owners[zero]].name = name;
    assert_eq!(definition_cameras(&release(&m, Release::R2027)), want);
}

#[test]
fn an_edited_scene_or_view_camera_takes_the_default() {
    let data = scene_camera_fixture();
    let mut m = Model::parse(&data).unwrap();
    m.scenes[1].camera.as_mut().unwrap().fov_deg += 1.0;
    let bytes = release(&m, Release::R2027);
    assert_eq!(scene_cameras(&bytes), [Some(0), Some(0)]);
    assert_eq!(view_camera(&bytes), Some(1), "the view is as read");

    let mut m = Model::parse(&data).unwrap();
    m.camera.as_mut().unwrap().eye_m[0] += 1.0;
    let bytes = release(&m, Release::R2027);
    assert_eq!(view_camera(&bytes), Some(0));
    assert_eq!(scene_cameras(&bytes), [Some(0), Some(1)]);
}

/// A scene that moved to another index is not the owner the value was
/// read from.
#[test]
fn reordered_or_removed_scenes_take_the_default_camera_byte() {
    let data = scene_camera_fixture();
    let mut m = Model::parse(&data).unwrap();
    m.scenes.swap(0, 1);
    m.selected_scene = None;
    assert_eq!(
        scene_cameras(&release(&m, Release::R2027)),
        [Some(0), Some(0)]
    );

    let mut m = Model::parse(&data).unwrap();
    m.scenes.remove(0);
    m.selected_scene = None;
    assert_eq!(scene_cameras(&release(&m, Release::R2027)), [Some(0)]);
}

/// Passes before the change: rows without the record write none.
#[test]
fn a_row_without_the_camera_byte_writes_none() {
    let m = Model::parse(&scene_camera_fixture()).unwrap();
    let bytes = release(&m, Release::R2021);
    assert_eq!(view_camera(&bytes), None);
    assert_eq!(scene_cameras(&bytes), [None, None]);
    assert!(definition_cameras(&bytes).iter().all(Option::is_none));
}

// ------------------------------------------------------ paint flag 0x7382

#[test]
fn the_view_keeps_the_paint_flag() {
    for file in [SPACER, HOLDER, AXES] {
        let data = corpus_bytes(file);
        assert_eq!(view_paint(&data), Some(1), "{file}");
        let m = Model::parse(&data).unwrap();
        for target in [
            own_row(&m),
            ArchiveTarget::ByContent,
            ArchiveTarget::Revision(Revision::R18),
            ArchiveTarget::Release(Release::R2021),
            ArchiveTarget::Release(Release::R2027),
        ] {
            assert_eq!(view_paint(&to(&m, target)), Some(1), "{file} {target:?}");
        }
    }
}

#[test]
fn each_scene_keeps_its_paint_flag() {
    for file in [corpus_bytes(SCENES), scene_paint_fixture()] {
        let want = scene_paints(&file);
        assert!(want.contains(&Some(1)));
        let m = Model::parse(&file).unwrap();
        for target in [
            own_row(&m),
            ArchiveTarget::ByContent,
            ArchiveTarget::Release(Release::R2021),
            ArchiveTarget::Release(Release::R2027),
        ] {
            let bytes = to(&m, target);
            assert_eq!(scene_paints(&bytes), want, "{target:?}");
            assert_eq!(view_paint(&bytes), Some(0), "{target:?}");
        }
    }
}

#[test]
fn edited_rendering_settings_take_the_default_paint_flag() {
    let mut m = model(SPACER);
    let ro = m.rendering.as_mut().unwrap();
    ro.background[0] ^= 0xFF;
    assert_eq!(view_paint(&release(&m, Release::R2027)), Some(0));

    let mut m = model(SCENES);
    let ro = m.scenes[0].rendering.as_mut().unwrap();
    ro.background[0] ^= 0xFF;
    assert_eq!(
        scene_paints(&release(&m, Release::R2027)),
        [Some(0), Some(1)],
        "only the edited scene"
    );
}

#[test]
fn reordered_or_removed_scenes_take_the_default_paint_flag() {
    let data = scene_paint_fixture();
    let mut m = Model::parse(&data).unwrap();
    m.scenes.swap(0, 1);
    m.selected_scene = None;
    assert_eq!(
        scene_paints(&release(&m, Release::R2027)),
        [Some(0), Some(0)]
    );

    let mut m = Model::parse(&data).unwrap();
    m.scenes.remove(0);
    m.selected_scene = None;
    assert_eq!(scene_paints(&release(&m, Release::R2027)), [Some(0)]);
}

#[test]
fn scenes_of_one_name_keep_their_own_paint_flags() {
    let data = scene_paint_fixture();
    let mut m = Model::parse(&data).unwrap();
    m.scenes[0].name = m.scenes[1].name.clone();
    assert_eq!(
        scene_paints(&release(&m, Release::R2027)),
        [Some(0), Some(1)]
    );
}

/// Passes before the change: rows without the record write none.
#[test]
fn a_row_without_the_paint_flag_writes_none() {
    let m = model(SPACER);
    assert_eq!(view_paint(&written_at(&m, "{21.0.339}")), None);
    let m = model(SCENES);
    let bytes = written_at(&m, "{21.0.339}");
    assert_eq!(view_paint(&bytes), None);
    assert_eq!(scene_paints(&bytes), [None, None]);
}

// --------------------------------------------- the owner's name, both bytes

/// `two-scenes.skp` with two scenes that differ in their name and in the two
/// session bytes only: the first holds 1 in both, the second 0.
fn twin_scene_fixture() -> Vec<u8> {
    let file = with_tree(&corpus_bytes(SCENES), |root| {
        for (tag, part) in [(0x714A, 0x34BC), (0x714D, 0x733C)] {
            let mut first = None;
            nth(root, tag, 0, |s| first = child(s, part).cloned());
            let first = first.expect("the first scene's part");
            nth(root, tag, 1, |s| {
                *s.children_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|k| k.tag == part)
                    .unwrap() = first;
            });
        }
        for (i, value) in [1, 0].into_iter().enumerate() {
            nth(root, 0x714A, i, |c| set_leaf(c, 0x34CE, &[value]));
            nth(root, 0x714D, i, |s| set_leaf(s, 0x7382, &[value]));
        }
    });
    let m = Model::parse(&file).unwrap();
    assert_eq!(m.scenes.len(), 2);
    assert_eq!(m.scenes[0].camera, m.scenes[1].camera);
    assert_eq!(m.scenes[0].rendering, m.scenes[1].rendering);
    assert_ne!(m.scenes[0].name, m.scenes[1].name);
    assert_eq!(scene_cameras(&file), [Some(1), Some(0)]);
    assert_eq!(scene_paints(&file), [Some(1), Some(0)]);
    file
}

/// A scene that takes the index of another one with equal settings does not
/// take its bytes: the name tells them apart.
#[test]
fn a_scene_never_takes_the_bytes_of_one_removed_before_it() {
    let data = twin_scene_fixture();
    let m = Model::parse(&data).unwrap();
    let bytes = release(&m, Release::R2027);
    assert_eq!(scene_paints(&bytes), [Some(1), Some(0)], "unedited");
    assert_eq!(scene_cameras(&bytes), [Some(1), Some(0)], "unedited");

    let mut m = Model::parse(&data).unwrap();
    m.scenes.remove(0);
    m.selected_scene = None;
    let bytes = release(&m, Release::R2027);
    assert_eq!(scene_paints(&bytes), [Some(0)], "paint");
    assert_eq!(scene_cameras(&bytes), [Some(0)], "camera");
}

#[test]
fn swapped_scenes_of_equal_settings_do_not_exchange_their_bytes() {
    let mut m = Model::parse(&twin_scene_fixture()).unwrap();
    m.scenes.swap(0, 1);
    m.selected_scene = None;
    let bytes = release(&m, Release::R2027);
    // The second scene, now first, holds 0; the first, now second, holds
    // its own 1 or the default.
    assert_eq!(scene_paints(&bytes)[0], Some(0), "paint");
    assert_eq!(scene_cameras(&bytes)[0], Some(0), "camera");
}

#[test]
fn a_renamed_scene_takes_the_default_bytes() {
    let mut m = Model::parse(&twin_scene_fixture()).unwrap();
    m.scenes[0].name.push('x');
    let bytes = release(&m, Release::R2027);
    assert_eq!(scene_paints(&bytes), [Some(0), Some(0)], "paint");
    assert_eq!(scene_cameras(&bytes), [Some(0), Some(0)], "camera");
    assert_eq!(view_paint(&bytes), Some(0));
}

#[test]
fn a_renamed_definition_loses_only_its_own_camera_byte() {
    let data = corpus_bytes(THEATER);
    let mut want = definition_cameras(&data);
    let mut m = Model::parse(&data).unwrap();
    let owners = with_camera(&m);
    let at = ones(&want)[3];
    m.definitions[owners[at]].name.push('x');
    want[at] = Some(0);
    assert_eq!(definition_cameras(&release(&m, Release::R2027)), want);
}

// ------------------------------------------------------------ meta strings

#[test]
fn the_meta_strings_of_a_save_are_kept() {
    let data = corpus_bytes(SEED);
    let want = meta_strings(&data);
    assert_eq!(want[0], "Plan View");
    assert!(want[1].starts_with("This template"));
    let m = Model::parse(&data).unwrap();
    for target in [own_row(&m), ArchiveTarget::ByContent] {
        assert_eq!(meta_strings(&to(&m, target)), want, "{target:?}");
    }
    for r in RELEASES {
        assert_eq!(meta_strings(&release(&m, r)), want, "{r:?}");
    }
}

/// They belong to the model: no edit drops them.
#[test]
fn all_four_meta_strings_are_kept_through_an_edit() {
    let mut m = Model::parse(&meta_fixture()).unwrap();
    m.layers[0].visible = !m.layers[0].visible;
    m.camera.as_mut().unwrap().fov_deg += 1.0;
    m.definitions.iter_mut().for_each(|d| d.name.push('x'));
    for r in RELEASES {
        assert_eq!(meta_strings(&release(&m, r)), STRINGS, "{r:?}");
    }
}

// ------------------------------------------------------- line-style colour

#[test]
fn the_line_style_colour_is_kept() {
    for (file, colour) in [
        (corpus_bytes(SPACER), CLEAR),
        (corpus_bytes(SEED), CLEAR),
        (corpus_bytes(TOOL_HOLDER), OPAQUE),
        (corpus_bytes(BOX), OPAQUE),
        (colour_fixture(), COLOUR),
    ] {
        assert_eq!(line_colours(&file), twelve(colour));
        let m = Model::parse(&file).unwrap();
        for target in [own_row(&m), ArchiveTarget::ByContent] {
            let got = line_colours(&to(&m, target));
            assert_eq!(got, twelve(colour), "{} {target:?}", m.version);
        }
        for r in RELEASES {
            let got = line_colours(&release(&m, r));
            assert_eq!(got, twelve(colour), "{} {r:?}", m.version);
        }
    }
}

#[test]
fn the_line_style_colour_is_kept_through_an_edit() {
    let mut m = Model::parse(&colour_fixture()).unwrap();
    m.layers[0].rgba = [9, 8, 7, 255];
    assert_eq!(line_colours(&release(&m, Release::R2027)), twelve(COLOUR));
}

// ---------------------------------------------------------------- defaults

fn default_colour(r: Release) -> [u8; 4] {
    match r {
        Release::R2026 | Release::R2027 => OPAQUE,
        _ => CLEAR,
    }
}

/// Every value at its row's default in `m` written at each release.
fn assert_defaults(m: &Model, what: &str) {
    for r in RELEASES {
        let bytes = release(m, r);
        let (view, scenes, definitions) = cameras(&bytes);
        for c in scenes.iter().chain(&definitions).chain([&view]) {
            assert!(matches!(c, None | Some(0)), "{what} {r:?}: camera {c:?}");
        }
        for p in scene_paints(&bytes).into_iter().chain([view_paint(&bytes)]) {
            assert_eq!(p, Some(0), "{what} {r:?}: paint");
        }
        assert_eq!(meta_strings(&bytes), ["", "", "", ""], "{what} {r:?}");
        assert_eq!(
            line_colours(&bytes),
            twelve(default_colour(r)),
            "{what} {r:?}"
        );
    }
}

/// Passes before the change.
#[test]
fn a_model_built_in_code_takes_the_defaults() {
    assert_defaults(&Model::default(), "built");
}

/// Passes before the change.
#[test]
fn a_model_read_from_a_stream_file_takes_the_defaults() {
    assert_defaults(&model("2017/two-scenes.skp"), "stream source");
}

/// Passes before the change: the stream container holds none of the values,
/// so none comes back from it.
#[test]
fn a_stream_write_carries_nothing() {
    for file in [
        scene_camera_fixture(),
        scene_paint_fixture(),
        meta_fixture(),
        colour_fixture(),
    ] {
        let m = Model::parse(&file).unwrap();
        let stream = StreamDocument::from_model(&m, Release::R2017)
            .unwrap()
            .write();
        assert_defaults(&Model::parse(&stream).unwrap(), "through the stream");
    }
}

#[test]
fn a_clone_carries_the_same_values() {
    let m = Model::parse(&scene_camera_fixture()).unwrap();
    let bytes = release(&m.clone(), Release::R2027);
    assert_eq!(view_camera(&bytes), Some(1));
    assert_eq!(scene_cameras(&bytes), [Some(0), Some(1)]);
    assert_eq!(bytes, release(&m, Release::R2027));

    let m = Model::parse(&meta_fixture()).unwrap();
    assert_eq!(meta_strings(&release(&m.clone(), Release::R2027)), STRINGS);
    let m = model(SPACER);
    assert_eq!(view_paint(&release(&m.clone(), Release::R2027)), Some(1));
    let m = Model::parse(&colour_fixture()).unwrap();
    assert_eq!(
        line_colours(&release(&m.clone(), Release::R2027)),
        twelve(COLOUR)
    );
}

// ----------------------------------------------------------------- history

/// `box.skp` with the number of its first history entry removed: the
/// second keeps its own.
fn history_fixture() -> Vec<u8> {
    let data = corpus_bytes(BOX);
    let mut d = Document::open(&data).unwrap();
    let mut top = split(d.entry("meta/meta.dat").unwrap());
    let mut fields = split(&top[0].1);
    let at = fields.iter().position(|r| r.0 == 0x78).unwrap();
    let mut wrapper = split(&fields[at].1);
    let mut list = split(&wrapper[0].1);
    let mut entries = split(&list[0].1);
    let mut first = split(&entries[0].1);
    first.retain(|r| r.0 != 0xCD);
    entries[0].1 = join(&first);
    list[0].1 = join(&entries);
    wrapper[0].1 = join(&list);
    fields[at].1 = join(&wrapper);
    top[0].1 = join(&fields);
    d.set_entry("meta/meta.dat", join(&top));
    let file = d.write().unwrap();
    let h = history(&file);
    assert_eq!(h[0].2, None);
    assert!(h[1].2.is_some());
    file
}

/// Carried entries keep their application and time. Their number keeps its
/// first byte at the web row, and at a desktop row where a save of its
/// platform holds a value for the application; an entry read without one
/// takes the value of the row (`history_numbers.rs`).
#[test]
fn carried_history_entries_are_written_as_the_row_writes_them() {
    for file in [
        history_fixture(),
        corpus_bytes("2021/Clip2040_v1.skp"),
        corpus_bytes("2025/genuine_scenes_2025.skp"),
    ] {
        let source = history(&file);
        let m = Model::parse(&file).unwrap();
        for (r, major) in [
            (Release::R2025, Some(25)),
            (Release::R2026, None),
            (Release::R2027, Some(27)),
        ] {
            let got = history(&release(&m, r));
            assert!(got.len() >= source.len(), "{r:?}");
            for (i, (app, time, number)) in source.iter().enumerate() {
                assert_eq!(&got[i].0, app, "{r:?} entry {i}");
                // The time of the last entry is that of this save, when
                // it names the writing application.
                if i + 1 < source.len() {
                    assert_eq!(&got[i].1, time, "{r:?} entry {i}");
                }
                let number = number
                    .as_ref()
                    .map(|b| u64::from_le_bytes(b.as_slice().try_into().unwrap()));
                let want = match major {
                    Some(major) => history::desktop(app, number, major),
                    None => history::web(app, number),
                };
                let want = want.to_le_bytes().to_vec();
                assert_eq!(got[i].2.as_ref(), Some(&want), "{r:?} entry {i}");
            }
        }
        for entry in history(&release(&m, Release::R2021)) {
            assert_eq!(entry.2, None, "a row without numbers");
        }
    }
}

// ------------------------------------------------------------- conformance

/// Passes before the change: the rewrite of every witness and fixture
/// conforms to its row, the payloads of `0x34ce` and `0x7382` included.
#[test]
fn rewrites_of_the_witnesses_conform() {
    let files = [
        (THEATER, corpus_bytes(THEATER)),
        (SPACER, corpus_bytes(SPACER)),
        (HOLDER, corpus_bytes(HOLDER)),
        (AXES, corpus_bytes(AXES)),
        (SCENES, corpus_bytes(SCENES)),
        (SEED, corpus_bytes(SEED)),
        (TOOL_HOLDER, corpus_bytes(TOOL_HOLDER)),
        ("camera fixture", scene_camera_fixture()),
        ("paint fixture", scene_paint_fixture()),
        ("meta fixture", meta_fixture()),
        ("colour fixture", colour_fixture()),
    ];
    for (name, file) in files {
        let m = Model::parse(&file).unwrap();
        for target in [
            own_row(&m),
            ArchiveTarget::Release(Release::R2026),
            ArchiveTarget::Release(Release::R2027),
        ] {
            let bytes = to(&m, target);
            let back = Model::parse(&bytes).unwrap();
            let row = conformance::row_of(&back).expect("a row");
            let v = conformance::violations(&bytes, row, conformance::Mode::Written { input: &m });
            assert!(v.is_empty(), "{name} {target:?}: {v:#?}");
        }
    }
}
