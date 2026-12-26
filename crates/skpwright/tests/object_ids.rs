//! The persistent ids of the objects that are not entities (spec §5.1,
//! §16) are kept through a write in either container, an edit of their
//! owner and the removal of a sibling.
//!
//! `corpus/2018/annotation-order.skp` holds thirteen materials at
//! `0x4a17` to `0x4a23`, one layer at `0x4ac8` whose second id (its color
//! material's) is `0x4ac9`, one saved style at `0x4abb` and two scenes at
//! `0x4ab8` and `0x4ab9`; its web-app twin `corpus/2026/annotation-order.skp`
//! holds the layer, its material and the scenes at the same ids.
#![cfg(feature = "unstable")]

mod common;

use std::collections::BTreeSet;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue, SYNTHETIC};
use skpwright::{Model, Release, WriteEnv, WriteOptions};

const FILE: &str = "2018/annotation-order.skp";

fn materials() -> std::ops::RangeInclusive<u32> {
    0x4a17..=0x4a23
}
const LAYER: u32 = 0x4ac8;
const LAYER_MATERIAL: u32 = 0x4ac9;
const STYLE: u32 = 0x4abb;
const SCENES: [u32; 2] = [0x4ab8, 0x4ab9];

fn write(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    m.to_bytes(&options).unwrap().bytes
}

/// The ids at the leaves whose path ends with `suffix`.
fn ids_at(leaves: &[Leaf], suffix: &str) -> Vec<u32> {
    leaves
        .iter()
        .filter(|l| l.path.ends_with(suffix))
        .flat_map(|l| match &l.value {
            LeafValue::Ids(v) => v.clone(),
            LeafValue::Int(i) => vec![*i as u32],
            _ => Vec::new(),
        })
        .collect()
}

fn set(v: Vec<u32>) -> BTreeSet<u32> {
    v.into_iter().collect()
}

/// What a stream file holds as the four owners' ids.
struct Stream {
    materials: BTreeSet<u32>,
    layers: BTreeSet<u32>,
    layer_materials: BTreeSet<u32>,
    styles: BTreeSet<u32>,
    scenes: BTreeSet<u32>,
}

fn stream(bytes: &[u8]) -> Stream {
    let l = leaves(bytes).unwrap();
    Stream {
        materials: set(ids_at(&l, "Material17.pre.pid")),
        layers: set(ids_at(&l, "Layer17.pre.pid")),
        layer_materials: set(ids_at(&l, "Layer17.pid2")),
        styles: set(ids_at(&l, "Style17.pre.pid")),
        scenes: set(ids_at(&l, "Scene17.pre.pid")),
    }
}

/// What an archive file holds as the four owners' ids.
fn archive(bytes: &[u8]) -> Stream {
    let l = leaves(bytes).unwrap();
    Stream {
        materials: set(ids_at(&l, "/30d5/32c8/05dc/05de")),
        layers: set(ids_at(&l, "/3a99/3c8c/05dc/05de")),
        layer_materials: set(ids_at(&l, "/3c8c/3c8f/32c8/05dc/05de")),
        styles: set(ids_at(&l, "/6979/6b6c/05dc/05de")),
        scenes: set(ids_at(&l, "/7148/6f54/05dc/05de")),
    }
}

#[track_caller]
fn holds_the_source_ids(s: &Stream, what: &str) {
    assert!(
        materials().all(|id| s.materials.contains(&id)),
        "{what}: materials {:x?}",
        s.materials
    );
    assert!(s.layers.contains(&LAYER), "{what}: layers {:x?}", s.layers);
    assert!(
        s.layer_materials.contains(&LAYER_MATERIAL),
        "{what}: layer materials {:x?}",
        s.layer_materials
    );
    assert!(s.styles.contains(&STYLE), "{what}: styles {:x?}", s.styles);
    assert!(
        SCENES.iter().all(|id| s.scenes.contains(id)),
        "{what}: scenes {:x?}",
        s.scenes
    );
}

#[test]
fn the_source_holds_the_ids_the_spec_names() {
    holds_the_source_ids(&stream(&corpus_bytes(FILE)), "source");
}

#[test]
fn a_stream_write_keeps_them() {
    let m = Model::parse(&corpus_bytes(FILE)).unwrap();
    holds_the_source_ids(&stream(&write(&m, Release::R2018)), "2018");
    holds_the_source_ids(&stream(&write(&m, Release::R2020)), "2020");
}

#[test]
fn an_archive_write_keeps_them_and_reads_them_back() {
    let m = Model::parse(&corpus_bytes(FILE)).unwrap();
    let bytes = write(&m, Release::R2026);
    holds_the_source_ids(&archive(&bytes), "archive");
    // Back to the stream container from the archive read.
    let again = Model::parse(&bytes).unwrap();
    holds_the_source_ids(
        &stream(&write(&again, Release::R2018)),
        "archive, then 2018",
    );
}

#[test]
fn the_archive_twin_keeps_its_own() {
    let bytes = corpus_bytes("2026/annotation-order.skp");
    let source = archive(&bytes);
    assert!(source.layers.contains(&LAYER) && source.layer_materials.contains(&LAYER_MATERIAL));
    assert!(SCENES.iter().all(|id| source.scenes.contains(id)));
    let m = Model::parse(&bytes).unwrap();
    let out = archive(&write(&m, Release::R2026));
    assert_eq!(out.materials, source.materials);
    assert_eq!(out.layers, source.layers);
    assert_eq!(out.layer_materials, source.layer_materials);
    assert_eq!(out.styles, source.styles);
    assert_eq!(out.scenes, source.scenes);
}

#[test]
fn an_edit_of_the_owner_keeps_its_id() {
    let mut m = Model::parse(&corpus_bytes(FILE)).unwrap();
    let material = m.materials().next().unwrap();
    m.material_mut(material)
        .unwrap()
        .set_name("Renamed")
        .unwrap();
    let layer = m.layers().next().unwrap();
    m.layer_mut(layer)
        .unwrap()
        .set_name("Renamed layer")
        .unwrap();
    let scene = m.scenes().next().unwrap();
    m.scene_mut(scene)
        .unwrap()
        .set_name("Renamed scene")
        .unwrap();
    let style = m.styles().next().unwrap();
    m.style_mut(style)
        .unwrap()
        .set_name("Renamed style")
        .unwrap();
    holds_the_source_ids(&stream(&write(&m, Release::R2018)), "edited, 2018");
    holds_the_source_ids(&archive(&write(&m, Release::R2026)), "edited, archive");
}

#[test]
fn the_removal_of_a_sibling_keeps_the_others() {
    let mut m = Model::parse(&corpus_bytes(FILE)).unwrap();
    let first = m.materials().next().unwrap();
    m.remove_material(first).unwrap();
    let scene = m.scenes().next().unwrap();
    m.remove_scene(scene).unwrap();
    for (s, what) in [
        (stream(&write(&m, Release::R2018)), "2018"),
        (archive(&write(&m, Release::R2026)), "archive"),
    ] {
        let rest: BTreeSet<u32> = materials().skip(1).collect();
        assert_eq!(s.materials, rest, "{what}: materials");
        assert_eq!(s.scenes, BTreeSet::from([SCENES[1]]), "{what}: scenes");
        assert!(s.layers.contains(&LAYER), "{what}");
        assert!(s.styles.contains(&STYLE), "{what}");
    }
}

/// A new entity takes an id no material, layer, style or scene holds.
#[test]
fn a_new_entity_takes_an_id_above_them() {
    let mut m = Model::parse(&corpus_bytes(FILE)).unwrap();
    let held: BTreeSet<u32> = {
        let s = stream(&corpus_bytes(FILE));
        [s.materials, s.layers, s.layer_materials, s.styles, s.scenes]
            .into_iter()
            .flatten()
            .collect()
    };
    let added = m
        .add_guide_point(skpwright::Entities::Root, [10.0, 10.0, 10.0])
        .expect("a guide point");
    let pid = m.guide_point(added).unwrap().persistent_id();
    assert!(!held.contains(&pid), "{pid:#x}");
    assert!(pid > *held.iter().max().unwrap(), "{pid:#x}");
}

// The other owners: component definitions, fonts, layer folders, line
// styles, matched photos, watermark images, environments and hatch
// patterns. The ids are those the file named holds.

const DEFS: [&str; 2] = ["Def17.space.pre.pid", "/157c/1388/07d0/05dc/05de"];
const FONTS: [&str; 2] = ["Font17.pre.pid", "/5014/05dc/05de"];
const FOLDERS: [&str; 2] = ["LayerGroup17.pre.pid", "/3e80/05dc/05de"];
const LINES: [&str; 2] = ["LineStyle17.pre.pid", "/4076/05dc/05de"];
const PHOTOS: [&str; 2] = ["BackgroundImage17.pre.pid", "/2904/05dc/05de"];
const WATERMARKS: [&str; 2] = ["Watermark17.pre.pid", "/2ee0/05dc/05de"];
const ENVIRONMENTS: &str = "/7b0c/05dc/05de";
const HATCHES: &str = "/7d0a/05dc/05de";

/// The nonzero ids at the leaves ending in `suffix`.
fn held(bytes: &[u8], suffix: &str) -> BTreeSet<u32> {
    let mut s = set(ids_at(&leaves(bytes).unwrap(), suffix));
    s.remove(&0);
    s
}

/// The path of the two that the file's container uses.
fn of(bytes: &[u8], suffixes: [&str; 2]) -> BTreeSet<u32> {
    let archive = leaves(bytes)
        .unwrap()
        .iter()
        .any(|l| l.path.starts_with("model.dat"));
    held(bytes, suffixes[usize::from(archive)])
}

/// Write `file` at `release` and compare the owner's ids with its own.
/// `suffixes` are the stream path and the archive path.
#[track_caller]
fn keeps(file: &str, suffixes: [&str; 2], release: Release) {
    let source = corpus_bytes(file);
    let want = of(&source, suffixes);
    assert!(!want.is_empty(), "{file}: no witness");
    let out = write(&Model::parse(&source).unwrap(), release);
    assert_eq!(of(&out, suffixes), want, "{file} written at {release:?}");
}

#[test]
fn definitions_keep_their_ids() {
    keeps("2018/annotation-order.skp", DEFS, Release::R2018);
    keeps("2018/annotation-order.skp", DEFS, Release::R2026);
    keeps("2026/annotation-order.skp", DEFS, Release::R2026);
    keeps("2026/annotation-order.skp", DEFS, Release::R2018);
}

#[test]
fn fonts_keep_their_ids() {
    keeps("2018/annotation-order.skp", FONTS, Release::R2018);
    keeps("2018/annotation-order.skp", FONTS, Release::R2026);
    keeps("2026/annotation-order.skp", FONTS, Release::R2026);
}

#[test]
fn layer_folders_keep_their_ids() {
    keeps("2020/layer-folder.skp", FOLDERS, Release::R2020);
    keeps("2020/layer-folder.skp", FOLDERS, Release::R2026);
    keeps("2027/f-layer-folder.skp", FOLDERS, Release::R2027);
}

#[test]
fn line_styles_keep_their_ids() {
    keeps("2019/annotation-order.skp", LINES, Release::R2019);
    keeps("2019/annotation-order.skp", LINES, Release::R2026);
    keeps("2026/annotation-order.skp", LINES, Release::R2026);
}

#[test]
fn matched_photos_keep_their_ids() {
    keeps("2018/match-photo.skp", PHOTOS, Release::R2018);
    keeps("2018/match-photo.skp", PHOTOS, Release::R2026);
    keeps("2026/match-photo.skp", PHOTOS, Release::R2026);
}

#[test]
fn watermark_images_keep_their_ids() {
    keeps("2021/tool_holder_4.skp", WATERMARKS, Release::R2026);
    keeps("2021/tool_holder_4.skp", WATERMARKS, Release::R2018);
}

#[test]
fn environments_and_hatch_patterns_keep_their_ids() {
    keeps("2027/g-env.skp", [ENVIRONMENTS; 2], Release::R2027);
    keeps("2027/f-material-hatch.skp", [HATCHES; 2], Release::R2027);
}

#[test]
fn the_removal_of_a_definition_keeps_the_others() {
    let source = corpus_bytes("2018/annotation-order.skp");
    let mut want = held(&source, DEFS[0]);
    let mut m = Model::parse(&source).unwrap();
    let first = m.definitions().next().unwrap();
    m.remove_definition(first).unwrap();
    want.remove(&0x4a24);
    assert_eq!(held(&write(&m, Release::R2018), DEFS[0]), want);
    assert_eq!(held(&write(&m, Release::R2026), DEFS[1]), want);
}

/// Reading the ids of the watermark images adds no diagnostic: a file
/// whose list is elsewhere, or holds a record without an id, reads as
/// before, and the records after that one keep theirs.
#[test]
fn a_watermark_list_the_ids_cannot_be_read_from_adds_no_diagnostic() {
    use skpwright::unstable::{ArchiveDocument, Record};

    let source = corpus_bytes("2021/tool_holder_4.skp");
    let clean = Model::parse(&source).unwrap().diagnostics().to_vec();
    assert!(clean.is_empty(), "{clean:?}");
    let edited = |edit: &dyn Fn(&mut Record)| {
        let mut doc = ArchiveDocument::open(&source).unwrap();
        let mut top = doc.tree().unwrap();
        edit(top.path_mut(&[0x0203]).unwrap());
        doc.set_tree(&top);
        doc.write().unwrap()
    };

    let without_list = edited(&|section| {
        assert_eq!(section.remove(0x2CEC), 1);
    });
    let m = Model::parse(&without_list).unwrap();
    assert_eq!(m.diagnostics(), []);

    let without_id = edited(&|section| {
        let list = section.path_mut(&[0x2CEC, 0x2CED]).unwrap();
        let kids = list.children_mut().unwrap();
        let mut bare = kids[0].clone();
        assert_eq!(bare.remove(0x05DC), 1);
        kids.insert(0, bare);
    });
    let m = Model::parse(&without_id).unwrap();
    assert_eq!(m.diagnostics(), []);
    assert_eq!(
        held(&write(&m, Release::R2026), WATERMARKS[1]),
        held(&source, WATERMARKS[1])
    );
}

// Each id with its owner, by the name the file gives the owner. The paths
// are the stream and the archive one.

const DEF_NAMES: [&str; 2] = ["Def17.name", "/157c/157e"];
const FONT_NAMES: [&str; 2] = ["Font17.name", "/5014/5015"];
const FOLDER_NAMES: [&str; 2] = ["LayerGroup17.name", "/3e80/3e81"];
const LINE_NAMES: [&str; 2] = ["LineStyle17.name", "/4076/4077"];
const PHOTO_NAMES: [&str; 2] = ["BackgroundImage17.path", "/2904/2905/2af8/2af9"];
const WATERMARK_NAMES: [&str; 2] = ["Watermark17.name", "/2ee0/2ee4"];
const ENVIRONMENT_NAMES: [&str; 2] = ["/7b0c/7b0d"; 2];
const HATCH_NAMES: [&str; 2] = ["/7d0a/7d15"; 2];

/// The name and the id of each owner that has an id.
fn pairs(bytes: &[u8], suffixes: [&str; 2]) -> BTreeSet<(String, u32)> {
    let l = leaves(bytes).unwrap();
    let archive = l.iter().any(|l| l.path.starts_with("model.dat"));
    let suffix = suffixes[usize::from(archive)];
    l.iter()
        .filter(|l| l.path.ends_with(suffix))
        .filter_map(|l| match (&l.value, l.owner) {
            (LeafValue::Str(name), Some(id)) if id != 0 && id < SYNTHETIC => {
                Some((name.clone(), id))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn each_id_stays_with_its_owner() {
    const R2018: Release = Release::R2018;
    const R2019: Release = Release::R2019;
    const R2020: Release = Release::R2020;
    const R2026: Release = Release::R2026;
    const R2027: Release = Release::R2027;
    let cases: [(&str, [&str; 2], &[Release]); 12] = [
        ("2018/annotation-order.skp", DEF_NAMES, &[R2018, R2026]),
        ("2026/annotation-order.skp", DEF_NAMES, &[R2018, R2026]),
        ("2018/annotation-order.skp", FONT_NAMES, &[R2018, R2026]),
        ("2020/layer-folder.skp", FOLDER_NAMES, &[R2020, R2026]),
        ("2020/layer-folders-two.skp", FOLDER_NAMES, &[R2020, R2026]),
        ("2027/f-layer-folder.skp", FOLDER_NAMES, &[R2020, R2027]),
        ("2019/annotation-order.skp", LINE_NAMES, &[R2019, R2026]),
        ("2026/annotation-order.skp", LINE_NAMES, &[R2019, R2026]),
        ("2018/match-photo.skp", PHOTO_NAMES, &[R2018, R2026]),
        ("2021/tool_holder_4.skp", WATERMARK_NAMES, &[R2018, R2026]),
        ("2027/k-env-two.skp", ENVIRONMENT_NAMES, &[R2027]),
        ("2027/i-hatch-two.skp", HATCH_NAMES, &[R2027]),
    ];
    for (file, names, releases) in cases {
        let source = corpus_bytes(file);
        let want = pairs(&source, names);
        assert!(!want.is_empty(), "{file}: no witness for {names:?}");
        let m = Model::parse(&source).unwrap();
        for &release in releases {
            let out = pairs(&write(&m, release), names);
            assert_eq!(out, want, "{file} written at {release:?}");
        }
    }
}

#[test]
fn a_renamed_definition_or_folder_keeps_its_id() {
    let mut m = Model::parse(&corpus_bytes("2020/layer-folders-two.skp")).unwrap();
    let source = corpus_bytes("2020/layer-folders-two.skp");
    let folder = m.layer_folders().next().unwrap();
    let was = m.layer_folder(folder).unwrap().name().to_string();
    m.layer_folder_mut(folder)
        .unwrap()
        .set_name("Renamed folder")
        .unwrap();
    let definition = m.definitions().next().unwrap();
    let was_definition = m.definition(definition).unwrap().name().to_string();
    m.definition_mut(definition)
        .unwrap()
        .set_name("Renamed definition")
        .unwrap();
    for release in [Release::R2020, Release::R2026] {
        let out = write(&m, release);
        for (names, old, new) in [
            (FOLDER_NAMES, &was, "Renamed folder"),
            (DEF_NAMES, &was_definition, "Renamed definition"),
        ] {
            let want: BTreeSet<(String, u32)> = pairs(&source, names)
                .into_iter()
                .map(|(n, id)| (if &n == old { new.into() } else { n }, id))
                .collect();
            assert_eq!(pairs(&out, names), want, "{release:?}");
        }
    }
}

/// A folder added inside the first of two comes before the second in the
/// pre-order; a removed one leaves those after it a place earlier.
#[test]
fn a_folder_that_moves_keeps_its_id() {
    for (file, releases) in [
        (
            "2020/layer-folders-two.skp",
            [Release::R2020, Release::R2027],
        ),
        ("2027/f-layer-folder.skp", [Release::R2020, Release::R2027]),
    ] {
        let source = corpus_bytes(file);
        let want = pairs(&source, FOLDER_NAMES);
        assert_eq!(want.len(), 2, "{file}");
        let mut m = Model::parse(&source).unwrap();
        let first = m.layer_folders().next().unwrap();
        let name = m.layer_folder(first).unwrap().name().to_string();

        if file.starts_with("2020") {
            let added = m.add_layer_folder("New", Some(first)).unwrap();
            for release in releases {
                let mut out = pairs(&write(&m, release), FOLDER_NAMES);
                out.retain(|x| x.0 != "New");
                assert_eq!(out, want, "{file}: added, {release:?}");
            }
            m.remove_layer_folder(added).unwrap();
        }

        m.remove_layer_folder(first).unwrap();
        let rest: BTreeSet<_> = want.iter().filter(|x| x.0 != name).cloned().collect();
        for release in releases {
            let out = pairs(&write(&m, release), FOLDER_NAMES);
            assert_eq!(out, rest, "{file}: removed, {release:?}");
        }
    }
}

#[test]
fn the_removal_of_an_environment_or_hatch_pattern_keeps_the_other() {
    for (file, names, environment) in [
        ("2027/k-env-two.skp", ENVIRONMENT_NAMES, true),
        ("2027/i-hatch-two.skp", HATCH_NAMES, false),
    ] {
        let source = corpus_bytes(file);
        let mut want = pairs(&source, names);
        assert_eq!(want.len(), 2, "{file}");
        let mut m = Model::parse(&source).unwrap();
        let name = if environment {
            let first = m.environments().next().unwrap();
            let name = m.environment(first).unwrap().name().to_string();
            m.remove_environment(first).unwrap();
            name
        } else {
            let first = m.hatch_patterns().next().unwrap();
            let name = m.hatch_pattern(first).unwrap().name().to_string();
            m.remove_hatch_pattern(first).unwrap();
            name
        };
        want.retain(|x| x.0 != name);
        assert_eq!(pairs(&write(&m, Release::R2027), names), want, "{file}");
    }
}

/// An owner added after the one that is removed takes its place in the
/// list and not its id.
#[test]
fn a_font_or_photo_that_takes_a_removed_place_takes_no_id() {
    let source = corpus_bytes("2018/match-photo.skp");
    let font_id = pairs(&source, FONT_NAMES).pop_first().unwrap().1;
    let photo_id = pairs(&source, PHOTO_NAMES).pop_first().unwrap().1;

    let mut m = Model::parse(&source).unwrap();
    let font = m.fonts().next().unwrap();
    let mut added = skpwright::FontData::default();
    added.family = "Added".into();
    m.add_font(added).unwrap();
    m.remove_font(font).unwrap();

    let scene = m.scenes().next().unwrap();
    let photo = m.scene(scene).unwrap().match_photo().cloned().unwrap();
    let second = m.add_scene("Second").unwrap();
    m.scene_mut(second)
        .unwrap()
        .set_match_photo(Some(photo))
        .unwrap();
    m.remove_scene(scene).unwrap();

    let out = write(&m, Release::R2018);
    assert!(held(&out, FONTS[0]).is_empty(), "not {font_id:#x}");
    assert!(held(&out, PHOTOS[0]).is_empty(), "not {photo_id:#x}");
}
