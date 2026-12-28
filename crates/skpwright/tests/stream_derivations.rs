//! Values a stream file holds that the stream writer derives, written as
//! the file of that release holds them (spec §3.3, §8.1, §10.8).
#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::census::leaves;
use skpwright::{Model, Release, WriteEnv, WriteOptions};

fn write(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    m.to_bytes(&options).unwrap().bytes
}

/// The leaves whose path starts with `prefix`, sorted, as text.
fn under(bytes: &[u8], prefix: &str) -> Vec<String> {
    let mut v: Vec<String> = leaves(bytes)
        .unwrap()
        .iter()
        .filter(|l| l.path.starts_with(prefix))
        .map(|l| format!("{} {:?}", l.path, l.value))
        .collect();
    v.sort();
    v
}

/// Read `file` of the corpus and write it at `release`.
fn rewritten(file: &str, release: Release) -> (Vec<u8>, Vec<u8>) {
    let source = corpus_bytes(file);
    let written = write(&Model::parse(&source).unwrap(), release);
    (source, written)
}

#[track_caller]
fn same(file: &str, release: Release, prefix: &str) {
    let (source, written) = rewritten(file, release);
    assert_eq!(
        under(&written, prefix),
        under(&source, prefix),
        "{file}: {prefix}"
    );
}

#[test]
fn an_opaque_material_stores_the_transparency_the_file_holds() {
    same("2017/box.skp", Release::R2017, "Material17.opacity");
    same("2013/box.skp", Release::R2013, "Material17.opacity");
}

#[test]
fn a_style_holds_the_items_of_its_release() {
    for (file, release) in [
        ("2018/box.skp", Release::R2018),
        ("2019/box.skp", Release::R2019),
        ("2020/box.skp", Release::R2020),
    ] {
        for item in ["7017", "7018", "4007"] {
            same(file, release, &format!("Style17.items[{item}]"));
        }
    }
    for (file, release) in [
        ("2013/box.skp", Release::R2013),
        ("2016/box.skp", Release::R2016),
        ("2017/box.skp", Release::R2017),
    ] {
        same(file, release, "Style17.items[4007]");
        same(file, release, "Style17.items[7017]");
    }
}

/// A set colour is written at any release that holds styles, which
/// releases 3 to 5 do not, and an unset one only from 2018 (spec §10.8).
#[test]
fn a_horizon_colour_that_is_set_is_kept_before_2018() {
    let mut model = Model::parse(&corpus_bytes("2017/box.skp")).unwrap();
    let unset = write(&model, Release::R2017);
    assert_eq!(under(&unset, "Style17.items[4007]"), [""; 0]);
    let colour = [10, 20, 30, 40];
    let mut settings = model.rendering().unwrap().clone();
    settings.horizon_color = Some(colour);
    model.set_rendering(Some(settings)).unwrap();
    // The view's settings are the current style's, one of the styles.
    let held = format!(
        "Style17.items[4007].u32 Int({})",
        u32::from_le_bytes(colour)
    );
    for release in [Release::R2016, Release::R2017] {
        let items = under(&write(&model, release), "Style17.items[4007].u32");
        assert_eq!(items, std::slice::from_ref(&held), "{release:?}");
    }
}

/// Every style of 2018 to 2020 holds items 4007, 7015 and 7016, and no
/// style of an earlier release holds them unset (spec §10.8).
#[test]
fn a_style_without_the_settings_holds_the_unset_items_from_2018() {
    let model = Model::parse(&corpus_bytes("2017/box.skp")).unwrap();
    let earlier = write(&model, Release::R2017);
    for (file, release) in [
        ("2018/box.skp", Release::R2018),
        ("2019/box.skp", Release::R2019),
        ("2020/box.skp", Release::R2020),
    ] {
        let written = write(&model, release);
        let native = corpus_bytes(file);
        for item in ["4007", "7015", "7016"] {
            let path = format!("Style17.items[{item}]");
            assert_eq!(
                under(&written, &path),
                under(&native, &path),
                "{release:?}: {item}"
            );
            assert_eq!(under(&earlier, &path), [""; 0], "{item}");
        }
    }
}

#[test]
fn a_class_is_declared_with_the_number_the_release_declares() {
    for (file, release) in [
        ("3/annotation-order.skp", Release::R3),
        ("4/annotation-order.skp", Release::R4),
        ("5/annotation-order.skp", Release::R5),
        ("6/match-photo.skp", Release::R6),
        ("7/match-photo.skp", Release::R7),
        ("8/annotation-order.skp", Release::R8),
        ("2013/annotation-order.skp", Release::R2013),
        ("2014/annotation-order.skp", Release::R2014),
        ("2017/annotation-order.skp", Release::R2017),
        ("2018/annotation-order.skp", Release::R2018),
        ("2019/annotation-order.skp", Release::R2019),
        ("2020/annotation-order.skp", Release::R2020),
        ("2020/layer-folder.skp", Release::R2020),
    ] {
        same(file, release, "File17.declared");
    }
}

#[test]
fn the_third_root_word_is_the_release_s() {
    same("2018/box.skp", Release::R2018, "File17.root[2]");
    same("2019/box.skp", Release::R2019, "File17.root[2]");
    same("2020/box.skp", Release::R2020, "File17.root[2]");
    same("2017/box.skp", Release::R2017, "File17.root[2]");
}

#[test]
fn a_watermark_keeps_its_aspect_byte() {
    for file in [
        "pairs/make2017/style-wm-pos-1.skp",
        "pairs/make2017/style-wm-overlay-background.skp",
    ] {
        same(file, Release::R2017, "Watermark17.keep_aspect");
    }
    // The conversion clears it outside stretched mode (§10.8).
    let model = Model::parse(&corpus_bytes("pairs/make2017/style-wm-pos-1.skp")).unwrap();
    let back = Model::parse(&write(&model, Release::R2026)).unwrap();
    let l = back
        .watermarks()
        .map(|id| back.watermark(id).unwrap().data().keep_aspect_ratio)
        .collect::<Vec<_>>();
    assert!(!l.is_empty() && l.iter().all(|k| !k), "{l:?}");
}

#[test]
fn a_release_3_camera_keeps_its_direction() {
    for file in ["3/annotation-order.skp", "3/face-with-hole.skp"] {
        same(file, Release::R3, "Camera17.body.target");
    }
}

/// The photo of the current view as written, and the photo of each scene
/// that holds one, by the leaf's ids.
fn view_and_scene_photos(bytes: &[u8]) -> (String, Vec<String>) {
    let view = under(bytes, "File17.view_photo");
    let ids = |v: Vec<String>| {
        v.into_iter()
            .map(|s| s.split_once(' ').unwrap().1.to_string())
            .collect::<Vec<_>>()
    };
    // In the order of the scenes, which is the file's: a stand-in id says
    // nothing of place.
    let photos = leaves(bytes)
        .unwrap()
        .iter()
        .filter(|l| l.path == "Scene17.photo")
        .map(|l| format!("{:?}", l.value))
        .collect();
    (ids(view).remove(0), photos)
}

#[test]
fn the_view_photo_is_the_selected_scenes() {
    // `2017/match-photo.skp` with a second Match Photo scene added. A Make
    // 2017 save of such a model, the first scene selected, names the first
    // scene's photo (spec §4).
    let mut m = Model::parse(&corpus_bytes("2017/match-photo.skp")).unwrap();
    let first = m.selected_scene().unwrap();
    let photo = m.scene(first).unwrap().match_photo().cloned().unwrap();
    let second = m.add_scene("Photo two").unwrap();
    let mut scene = m.scene_mut(second).unwrap();
    scene.set_match_photo(Some(photo)).unwrap();

    m.set_selected_scene(Some(first)).unwrap();
    let (view, photos) = view_and_scene_photos(&write(&m, Release::R2017));
    assert_eq!(photos.len(), 2);
    assert_eq!(view, photos[0], "the first scene is selected");

    // Candidates: no save shows these.
    m.set_selected_scene(Some(second)).unwrap();
    let (view, photos) = view_and_scene_photos(&write(&m, Release::R2017));
    assert_eq!(view, photos[1], "the second scene is selected");
    m.set_selected_scene(None).unwrap();
    let (view, _) = view_and_scene_photos(&write(&m, Release::R2017));
    assert_eq!(view, "Ids([0])", "no scene is selected");
}
