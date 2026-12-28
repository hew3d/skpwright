//! The preview of a material (`0x32c8 > 0x32ce` and
//! `materials/<folder>/thumbnail.jpg`, §16.6) and of a layer's color
//! material is written again while the material or layer at its index is as
//! read: a material's at releases from 2024 on, a layer's only at rows whose
//! own saves hold layer previews, web rows and desktop ones of 26. No save of a
//! desktop row of 24, 25 or 27 holds one. Everything here is read from
//! written bytes.
//!
//! Witnesses: `pairs/webapp/box-mat-alu.skp` holds a preview on every
//! material and layer; `pairs/webapp/box-tag-red.skp` also has a material
//! named `*` and a layer without one. What no committed file holds (a
//! preview beside material dictionaries, a texture file called
//! `thumbnail.jpg`) is added to a file through `Document`.
//!
//! With `SKPWRIGHT_THUMBNAIL_FIXTURE_DIR` naming a directory,
//! `the_synthetic_fixture_keeps_its_previews_at_2024_and_2027` also writes
//! the fixture and its two outputs there.

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;
mod thumbs;
mod written;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::{Attributes, Material, RawModel as Model};
use skpwright::unstable::{
    ArchiveDocument as Document, ArchiveTarget, Build, Revision, StreamDocument,
};
use skpwright::{Dictionary, HatchPattern, HatchTexture, Owner, PbrMaterial, Release, Value};
use thumbs::*;
use written::{all_below, env, kids, root, written_at_24_web};

const ALU: &str = "pairs/webapp/box-mat-alu.skp";
const TAG_RED: &str = "pairs/webapp/box-tag-red.skp";
/// Materials with attribute dictionaries, and no preview of its own.
const TORCH: &str = "2022/minecraft_torch.skp";

const WITH: [Release; 4] = [
    Release::R2024,
    Release::R2025,
    Release::R2026,
    Release::R2027,
];
const WITHOUT: [Release; 3] = [Release::R2021, Release::R2022, Release::R2023];

const ALUMINUM: &str = "[Aluminum]";
const IMAGE: &str = "materials/[Aluminum]/Aluminum.jpg";
const XML: &str = "materials/[Aluminum]/material.xml";

fn parse(file: &[u8]) -> Model {
    Model::parse(file).unwrap()
}

fn to(m: &Model, target: ArchiveTarget) -> Vec<u8> {
    m.to_archive_with(target, env())
        .unwrap_or_else(|e| panic!("{target:?}: {e}"))
        .0
}

fn release(m: &Model, r: Release) -> Vec<u8> {
    to(m, ArchiveTarget::Release(r))
}

fn torch() -> Vec<u8> {
    with_previews(&corpus_bytes(TORCH))
}

fn name(m: &Material) -> &str {
    let (Material::Solid { name, .. } | Material::Textured { name, .. }) = m;
    name
}

fn index_of(m: &Model, wanted: &str) -> usize {
    m.materials
        .iter()
        .position(|x| name(x) == wanted)
        .unwrap_or_else(|| panic!("no material {wanted}"))
}

/// `want` without the previews of the layers: what a desktop row writes.
fn desktop(mut want: Previews) -> Previews {
    want.layers.iter_mut().for_each(|p| *p = None);
    want
}

/// What `release` writes of `want`: 2026 is the one release whose row is a
/// web build.
fn at(want: &Previews, release: Release) -> Previews {
    if release == Release::R2026 {
        want.clone()
    } else {
        desktop(want.clone())
    }
}

fn conforms(input: &Model, bytes: &[u8], what: &str) {
    let back = parse(bytes);
    let row = conformance::row_of(&back).unwrap_or_else(|| panic!("{what}: no row"));
    let found = conformance::violations(bytes, row, conformance::Mode::Written { input });
    assert!(found.is_empty(), "{what}: {found:?}");
}

/// `got` holds the previews of `want`, and no other preview member.
fn assert_previews(got: &[u8], want: &Previews, what: &str) {
    assert_eq!(&previews(got), want, "{what}");
    assert_eq!(preview_members(got).len(), want.count(), "{what}: members");
}

// ------------------------------------------------------------ the witnesses

/// Passes before the change.
#[test]
fn the_witnesses_hold_previews() {
    let alu = previews(&corpus_bytes(ALU));
    assert_eq!((alu.materials.len(), alu.layers.len()), (2, 2));
    assert_eq!(alu.count(), 4);
    let tag = previews(&corpus_bytes(TAG_RED));
    assert_eq!((tag.materials.len(), tag.layers.len()), (3, 2));
    assert!(tag.layers[0].is_some() && tag.layers[1].is_none());
    assert_eq!(tag.count(), 4);
    let added = previews(&torch());
    assert_eq!(added.count(), added.materials.len() + added.layers.len());
    assert!(added.materials.len() > 10);
    for f in [ALU, TAG_RED] {
        let file = corpus_bytes(f);
        conforms(&parse(&file), &file, f);
    }
}

// ------------------------------------------------------------------ kept

#[test]
fn previews_are_kept_from_2024_on() {
    for (what, file) in [
        (ALU, corpus_bytes(ALU)),
        (TAG_RED, corpus_bytes(TAG_RED)),
        (TORCH, torch()),
    ] {
        let m = parse(&file);
        let want = previews(&file);
        for r in WITH {
            let out = release(&m, r);
            assert_previews(&out, &at(&want, r), &format!("{what} at {r:?}"));
            conforms(&m, &out, &format!("{what} at {r:?}"));
        }
        // By content these files are written as the web build of 26, and
        // at revision 18 as a desktop build.
        for (target, want) in [
            (ArchiveTarget::ByContent, want.clone()),
            (
                ArchiveTarget::Revision(Revision::R18),
                desktop(want.clone()),
            ),
        ] {
            assert_previews(&to(&m, target), &want, &format!("{what} {target:?}"));
        }
        let web = written_at_24_web(&m);
        assert_previews(&web, &want, &format!("{what} at 24.0.0 web"));
        conforms(&m, &web, &format!("{what} at 24.0.0 web"));
    }
    let file = corpus_bytes(ALU);
    let m = parse(&file);
    let own = ArchiveTarget::Build(Build::of_model(&m).expect("a row"));
    assert_previews(&to(&m, own), &previews(&file), "own row");
}

/// The record is the last child of its material record, and the member the
/// last of its folder, after the images and `material.xml`.
#[test]
fn a_written_preview_stands_last_in_its_record_and_folder() {
    let out = release(&parse(&corpus_bytes(ALU)), Release::R2026);
    let tree = root(&out);
    let records = all_below(&tree, 0x32C8);
    assert_eq!(records.len(), 4);
    for r in records {
        let tags: Vec<u16> = kids(r).iter().map(|k| k.tag).collect();
        assert_eq!(tags.last(), Some(&0x32CE), "{}: {tags:04x?}", folder(r));
    }
    let doc = Document::open(&out).unwrap();
    let names = doc.entry_names();
    let of = |f: &str| -> Vec<&str> {
        let prefix = format!("materials/{f}/");
        names
            .iter()
            .filter_map(|n| n.strip_prefix(prefix.as_str()))
            .collect()
    };
    assert_eq!(
        of(ALUMINUM),
        ["Aluminum.jpg", "material.xml", "thumbnail.jpg"]
    );
    assert_eq!(of("Layer_Layer0"), ["material.xml", "thumbnail.jpg"]);
}

#[test]
fn a_clone_carries_the_previews() {
    let file = corpus_bytes(ALU);
    let m = parse(&file);
    let out = release(&m.clone(), Release::R2026);
    assert_previews(&out, &previews(&file), "clone");
    assert_eq!(out, release(&m, Release::R2026));
}

/// Passes before the change.
#[test]
fn releases_before_2024_write_no_preview() {
    for (what, file) in [(ALU, corpus_bytes(ALU)), (TORCH, torch())] {
        let m = parse(&file);
        for r in WITHOUT {
            let out = release(&m, r);
            let what = format!("{what} at {r:?}");
            assert_eq!(previews(&out).count(), 0, "{what}");
            assert!(preview_members(&out).is_empty(), "{what}");
            assert!(all_below(&root(&out), 0x32CE).is_empty(), "{what}");
            conforms(&m, &out, &what);
        }
    }
}

// --------------------------------------------------------------- dropped

/// `file` edited by `edit` and written for 2027 keeps every material
/// preview but the ones at `materials`, whose members are not written
/// either.
fn assert_dropped(file: &[u8], edit: impl FnOnce(&mut Model), materials: &[usize], what: &str) {
    assert_dropped_at(Release::R2027, file, edit, materials, &[], what);
}

/// As [`assert_dropped`] at `target`; at the web row of 2026 the previews of
/// the layers are kept too, but the ones at `layers`.
fn assert_dropped_at(
    target: Release,
    file: &[u8],
    edit: impl FnOnce(&mut Model),
    materials: &[usize],
    layers: &[usize],
    what: &str,
) {
    let mut m = parse(file);
    edit(&mut m);
    let mut want = previews(file);
    for &i in materials {
        assert!(want.materials[i].take().is_some(), "{what}: material {i}");
    }
    for &i in layers {
        assert!(want.layers[i].take().is_some(), "{what}: layer {i}");
    }
    let out = release(&m, target);
    assert_previews(&out, &at(&want, target), what);
    conforms(&m, &out, what);
}

#[test]
fn an_edited_textured_material_loses_only_its_own_preview() {
    let file = corpus_bytes(ALU);
    let i = index_of(&parse(&file), ALUMINUM);
    type Edit = fn(&mut Material);
    let edits: [(&str, Edit); 6] = [
        ("name", |m| match m {
            Material::Textured { name, .. } => name.push('2'),
            _ => panic!("textured"),
        }),
        ("colour", |m| match m {
            Material::Textured { avg_rgba, .. } => *avg_rgba = Some([1, 2, 3, 255]),
            _ => panic!("textured"),
        }),
        ("opacity", |m| match m {
            Material::Textured { opacity, .. } => *opacity = 0.25,
            _ => panic!("textured"),
        }),
        ("texture name", |m| match m {
            Material::Textured { texture, .. } => *texture = Some("other.jpg".into()),
            _ => panic!("textured"),
        }),
        ("texture size", |m| match m {
            Material::Textured {
                applied_size_in, ..
            } => *applied_size_in = Some((61.0, 60.0)),
            _ => panic!("textured"),
        }),
        // The same length: the bytes tell them apart, not the count.
        ("image", |m| match m {
            Material::Textured { image_bytes, .. } => {
                *image_bytes.as_mut().unwrap().last_mut().unwrap() ^= 1;
            }
            _ => panic!("textured"),
        }),
    ];
    for (what, edit) in edits {
        assert_dropped(&file, |m| edit(&mut m.materials[i]), &[i], what);
    }
}

#[test]
fn an_edited_solid_material_loses_only_its_own_preview() {
    let file = corpus_bytes(TAG_RED);
    let i = index_of(&parse(&file), "*");
    type Edit = fn(&mut Material);
    let edits: [(&str, Edit); 3] = [
        ("name", |m| match m {
            Material::Solid { name, .. } => *name = "Painted".into(),
            _ => panic!("solid"),
        }),
        ("colour", |m| match m {
            Material::Solid { rgba, .. } => rgba[0] ^= 1,
            _ => panic!("solid"),
        }),
        ("opacity", |m| match m {
            Material::Solid { opacity, .. } => *opacity = 0.75,
            _ => panic!("solid"),
        }),
    ];
    for (what, edit) in edits {
        assert_dropped(&file, |m| edit(&mut m.materials[i]), &[i], what);
    }
}

#[test]
fn a_material_with_edited_dictionaries_loses_its_preview() {
    let file = torch();
    let m = parse(&file);
    let with = m
        .dictionaries
        .iter()
        .find_map(|a| match a.owner {
            Owner::Material(i) => Some(i),
            _ => None,
        })
        .expect("a material with dictionaries");
    let without = (0..m.materials.len())
        .find(|&i| m.dictionaries.iter().all(|a| a.owner != Owner::Material(i)))
        .expect("a material without");
    let added = || Dictionary {
        name: "added".into(),
        entries: vec![("k".into(), Value::Int(1))],
        ..Default::default()
    };
    assert_dropped(
        &file,
        |m| {
            let own = m
                .dictionaries
                .iter_mut()
                .find(|a| a.owner == Owner::Material(with))
                .unwrap();
            own.dictionaries.push(added());
        },
        &[with],
        "a dictionary added to a material that has one",
    );
    assert_dropped(
        &file,
        |m| m.dictionaries.retain(|a| a.owner != Owner::Material(with)),
        &[with],
        "dictionaries removed",
    );
    assert_dropped(
        &file,
        |m| {
            m.dictionaries.push(Attributes {
                owner: Owner::Material(without),
                dictionaries: vec![added()],
            })
        },
        &[without],
        "a first dictionary",
    );
}

#[test]
fn an_edited_layer_loses_only_its_own_preview() {
    let file = corpus_bytes(ALU);
    let web = Release::R2026;
    assert_dropped_at(
        web,
        &file,
        |m| m.layers[1].name.push('2'),
        &[],
        &[1],
        "name",
    );
    assert_dropped_at(
        web,
        &file,
        |m| m.layers[1].rgba[2] ^= 1,
        &[],
        &[1],
        "colour",
    );
    let first = |m: &mut Model| m.layers[0].rgba[0] ^= 1;
    assert_dropped_at(web, &file, first, &[], &[0], "the first");
}

/// Keys are places in the lists: a material or layer that changes places is
/// not the one read there.
#[test]
fn reordered_materials_and_layers_lose_their_previews() {
    let file = corpus_bytes(TAG_RED);
    let want = previews(&file);
    let mut m = parse(&file);
    m.materials.swap(0, 1);
    let out = release(&m, Release::R2026);
    let mut materials = want.materials.clone();
    materials[0] = None;
    materials[1] = None;
    assert_previews(
        &out,
        &Previews {
            materials,
            layers: want.layers.clone(),
        },
        "materials swapped",
    );

    let mut m = parse(&file);
    m.layers.swap(0, 1);
    let out = release(&m, Release::R2026);
    assert_previews(
        &out,
        &Previews {
            materials: want.materials.clone(),
            layers: vec![None, None],
        },
        "layers swapped",
    );
}

#[test]
fn an_unrelated_edit_keeps_every_preview() {
    let file = corpus_bytes(ALU);
    assert_dropped_at(
        Release::R2026,
        &file,
        |m| {
            m.layers[1].visible = !m.layers[1].visible;
            m.camera.as_mut().expect("a camera").eye_m[0] += 1.0;
        },
        &[],
        &[],
        "layer visibility and camera",
    );
}

// ------------------------------------------- a texture called thumbnail.jpg

/// `box-mat-alu.skp` with the texture of its textured material named
/// `texture`; the preview it holds stays.
fn renamed_texture(texture: &str) -> Vec<u8> {
    let mut doc = Document::open(&corpus_bytes(ALU)).unwrap();
    let xml = String::from_utf8(doc.entry(XML).unwrap().to_vec()).unwrap();
    let from = "textureFilename=\"Aluminum.jpg\"";
    assert!(xml.contains(from));
    let xml = xml.replace(from, &format!("textureFilename=\"{texture}\""));
    doc.set_entry(XML, xml.into_bytes());
    doc.write().unwrap()
}

#[test]
fn a_texture_called_thumbnail_jpg_takes_the_place_of_the_preview() {
    for texture in ["thumbnail.jpg", "C:/textures/thumbnail.jpg"] {
        let file = renamed_texture(texture);
        let m = parse(&file);
        let i = index_of(&m, ALUMINUM);
        let out = release(&m, Release::R2026);
        let mut want = previews(&file);
        want.materials[i] = None;
        assert_eq!(previews(&out), want, "{texture}");
        let image = Document::open(&file)
            .unwrap()
            .entry(IMAGE)
            .unwrap()
            .to_vec();
        let doc = Document::open(&out).unwrap();
        assert_eq!(
            doc.entry("materials/[Aluminum]/thumbnail.jpg"),
            Some(image.as_slice()),
            "{texture}: the member is the texture"
        );
        assert_eq!(preview_members(&out).len(), want.count() + 1, "{texture}");
        conforms(&m, &out, texture);
    }
}

// --------------------------------------------------------- nothing carried

/// Passes before the change.
#[test]
fn a_model_without_a_read_preview_writes_none() {
    for (what, m) in [
        ("built", Model::default()),
        ("stream source", model("2017/box.skp")),
    ] {
        let out = release(&m, Release::R2027);
        assert_eq!(previews(&out).count(), 0, "{what}");
        assert!(preview_members(&out).is_empty(), "{what}");
    }
}

/// Passes before the change: the stream container holds no preview of a
/// material, so none is written to it or comes back from it.
#[test]
fn a_stream_write_carries_no_preview() {
    let file = torch();
    let stream = StreamDocument::from_model(&parse(&file), Release::R2017)
        .unwrap()
        .write();
    let marker = MARKER.as_bytes();
    assert!(
        !stream.windows(marker.len()).any(|w| w == marker),
        "the stream holds a preview"
    );
    let out = release(&parse(&stream), Release::R2027);
    assert_eq!(previews(&out).count(), 0);
    assert!(preview_members(&out).is_empty());
}

// ------------------------------------------------------------- the check

/// Passes before the change: the conformance check sees a record without
/// its member, a member without its record, and a preview at a release that
/// has none.
#[test]
fn the_conformance_check_sees_a_broken_preview() {
    let file = corpus_bytes(ALU);
    let m = parse(&file);
    let row = conformance::row_of(&m).expect("a row");
    let found = |bytes: &[u8], row: &conformance::Row| {
        conformance::violations(bytes, row, conformance::Mode::Original)
    };

    let mut doc = Document::open(&file).unwrap();
    assert!(doc.remove_entry("materials/[Aluminum]/thumbnail.jpg"));
    let lost = doc.write().unwrap();
    assert!(
        found(&lost, row).iter().any(|v| v.contains("preview of")),
        "a record without its member"
    );

    let mut doc = Document::open(&file).unwrap();
    let mut tree = doc.tree().unwrap();
    strip_first_preview(&mut tree);
    doc.set_tree(&tree);
    let orphan = doc.write().unwrap();
    assert!(
        found(&orphan, row)
            .iter()
            .any(|v| v.contains("no record names")),
        "a member without its record"
    );

    let older = conformance::row("23.1.315", 13, false).expect("a row of 23");
    assert!(
        found(&file, older)
            .iter()
            .any(|v| v.starts_with("material-thumbnail")),
        "a preview before 24"
    );
}

/// Take the first `0x32ce` out of the tree.
fn strip_first_preview(r: &mut skpwright::unstable::Record) -> bool {
    let Some(children) = r.children_mut() else {
        return false;
    };
    if let Some(i) = children.iter().position(|k| k.tag == 0x32CE) {
        children.remove(i);
        return true;
    }
    children.iter_mut().any(strip_first_preview)
}

// --------------------------------------- the material's entries in features

/// The torch written for 2027 with physically based properties and a hatch
/// on its first two materials, then given a preview on every material. No
/// committed file holds a preview beside either.
fn featured_torch() -> Vec<u8> {
    let mut m = parse(&corpus_bytes(TORCH));
    let pbr = model("2027/g-pbr-full.skp").features.material_pbr[0]
        .1
        .clone();
    assert!(pbr.metallic.is_some(), "a texture slot");
    let pattern = model("2027/f-material-hatch.skp").features.hatch_patterns[0].clone();
    let mut other = pattern.clone();
    other.name.push_str(" 2");
    m.features.material_pbr = vec![(0, pbr.clone()), (1, pbr)];
    m.features.hatch_patterns = vec![pattern, other];
    m.features.material_hatch = vec![(0, 0), (1, 0)];
    let file = with_previews(&release(&m, Release::R2027));
    let back = parse(&file);
    assert_eq!(back.features.material_pbr.len(), 2);
    assert!(back.features.material_pbr[0].1.metallic.is_some());
    assert_eq!(back.features.material_hatch, [(0, 0), (1, 0)]);
    file
}

/// Passes before the change.
#[test]
fn unedited_features_keep_every_preview() {
    assert_dropped(&featured_torch(), |_| {}, &[], "unedited");
}

#[test]
fn an_edit_to_a_physically_based_property_loses_the_preview() {
    let file = featured_torch();
    assert_dropped(
        &file,
        |m| m.features.material_pbr[0].1.roughness_factor = 0.25,
        &[0],
        "roughness factor",
    );
    assert_dropped(
        &file,
        |m| {
            m.features.material_pbr.remove(1);
        },
        &[1],
        "properties removed",
    );
    let added = parse(&file).features.material_pbr[0].1.clone();
    assert_dropped(
        &file,
        |m| m.features.material_pbr.push((2, added)),
        &[2],
        "properties added",
    );
}

#[test]
fn an_edited_texture_slot_image_loses_the_preview() {
    assert_dropped(
        &featured_torch(),
        |m| {
            let slot = m.features.material_pbr[1].1.metallic.as_mut().unwrap();
            // The same length: the bytes tell them apart, not the count.
            *slot.png.last_mut().unwrap() ^= 1;
        },
        &[1],
        "metallic image",
    );
}

#[test]
fn an_edit_to_the_hatch_loses_the_preview() {
    let file = featured_torch();
    assert_dropped(
        &file,
        |m| m.features.material_hatch[0].1 = 1,
        &[0],
        "another pattern",
    );
    assert_dropped(
        &file,
        |m| {
            m.features.material_hatch.remove(1);
        },
        &[1],
        "hatch removed",
    );
    assert_dropped(
        &file,
        |m| m.features.material_hatch.push((2, 0)),
        &[2],
        "hatch added",
    );
}

#[test]
fn an_edited_jpeg_quality_loses_the_preview() {
    let file = corpus_bytes(ALU);
    let i = index_of(&parse(&file), ALUMINUM);
    assert_dropped(
        &file,
        |m| match &mut m.materials[i] {
            Material::Textured { jpeg_quality, .. } => {
                *jpeg_quality = Some(if *jpeg_quality == Some(50) { 60 } else { 50 });
            }
            _ => panic!("textured"),
        },
        &[i],
        "jpeg quality",
    );
}

// ---------------------------------------------------------------- fixture

/// The file the web app is given: previews on every material of a textured
/// model, written for 2024 and 2027, which keep those of the listed
/// materials.
#[test]
fn the_synthetic_fixture_keeps_its_previews_at_2024_and_2027() {
    let file = torch();
    let m = parse(&file);
    let want = previews(&file);
    let dir = std::env::var_os("SKPWRIGHT_THUMBNAIL_FIXTURE_DIR").map(std::path::PathBuf::from);
    let save = |name: &str, bytes: &[u8]| {
        if let Some(dir) = &dir {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(name), bytes).unwrap();
        }
    };
    save("thumbnail-fixture.skp", &file);
    let outputs = [(Release::R2024, "2024"), (Release::R2027, "2027")].map(|(r, year)| {
        let out = release(&m, r);
        save(&format!("thumbnail-fixture-{year}.skp"), &out);
        (out, year)
    });
    for (out, year) in outputs {
        assert_previews(&out, &desktop(want.clone()), year);
        conforms(&m, &out, year);
    }
}

// ------------------------------------------------- layer previews by row

/// `file` without the previews of its layers' color materials.
fn without_layer_previews(file: &[u8]) -> Vec<u8> {
    fn strip(r: &mut skpwright::unstable::Record, under: u16) -> usize {
        let tag = r.tag;
        let Some(children) = r.children_mut() else {
            return 0;
        };
        let before = children.len();
        if tag == 0x32C8 && under == 0x3C8F {
            children.retain(|k| k.tag != 0x32CE);
        }
        let mut n = before - children.len();
        for k in children {
            n += strip(k, tag);
        }
        n
    }
    let mut doc = Document::open(file).unwrap();
    let mut tree = doc.tree().unwrap();
    assert!(strip(&mut tree, 0) > 0, "a layer preview");
    let layers: Vec<String> = thumbs::material_records(&tree)
        .1
        .iter()
        .map(|r| folder(r))
        .collect();
    doc.set_tree(&tree);
    for f in layers {
        doc.remove_entry(&format!("materials/{f}/thumbnail.jpg"));
    }
    doc.write().unwrap()
}

/// Every row that has material previews writes the layers' too where the
/// table says its saves hold them, which web rows and four desktop builds
/// of 26 do, and none of them elsewhere.
#[test]
fn layer_previews_are_written_at_the_rows_whose_saves_hold_them() {
    let file = torch();
    let m = parse(&file);
    let want = previews(&file);
    assert!(want.layers.iter().any(Option::is_some));
    let (mut with, mut desktop_rows) = (Vec::new(), Vec::new());
    let mut wrong = Vec::new();
    for &b in Build::rows() {
        let out = to(&m, ArchiveTarget::Build(b));
        let back = parse(&out);
        let row = conformance::row_of(&back).expect("a row");
        if !row.rules.material_thumbnail {
            continue;
        }
        let name = format!("{} {}", row.label, if row.web { "web" } else { "desktop" });
        let got = previews(&out);
        assert_eq!(got.materials, want.materials, "{name}: materials");
        let expected = if row.rules.layer_preview {
            with.push(name.clone());
            want.clone()
        } else {
            desktop_rows.push(name.clone());
            desktop(want.clone())
        };
        if got != expected || preview_members(&out).len() != expected.count() {
            wrong.push(name);
        }
    }
    let want_with = [
        "24.0.0 web",
        "26.1.188 desktop",
        "26.1.189 desktop",
        "26.2.0 web",
        "26.2.242 desktop",
        "26.2.243 desktop",
    ];
    assert_eq!(with, want_with);
    assert!(desktop_rows.iter().any(|r| r == "24.0.595 desktop"));
    assert!(desktop_rows.iter().any(|r| r == "27.0.267 desktop"));
    assert!(wrong.is_empty(), "layer previews wrong at {wrong:?}");
}

/// A desktop row leaves the layer previews out with no note.
#[test]
fn layer_previews_are_left_out_without_a_note() {
    let file = corpus_bytes(ALU);
    let plain = without_layer_previews(&file);
    assert_eq!(previews(&plain), desktop(previews(&file)), "the control");
    let (m, plain) = (parse(&file), parse(&plain));
    for r in [Release::R2024, Release::R2025, Release::R2027] {
        let (bytes, notes) = written::write(&m, r);
        assert_eq!(notes, written::write(&plain, r).1, "{r:?}: notes");
        assert_eq!(previews(&bytes), desktop(previews(&file)), "{r:?}");
    }
}

// ------------------------------------- previews of what a row leaves out

/// The torch written for 2027 after `add`, with a preview on every material.
fn torch_with(add: impl FnOnce(&mut Model)) -> Vec<u8> {
    let mut m = parse(&corpus_bytes(TORCH));
    add(&mut m);
    with_previews(&release(&m, Release::R2027))
}

/// The material previews of `file` after `edit`, written for `target`,
/// beside those of `file` with the ones at `lost` taken out.
fn assert_material_previews(
    file: &[u8],
    edit: impl FnOnce(&mut Model),
    target: Release,
    lost: &[usize],
    what: &str,
) {
    let mut m = parse(file);
    edit(&mut m);
    let mut want = previews(file).materials;
    for &i in lost {
        assert!(want[i].take().is_some(), "{what}: material {i}");
    }
    let out = release(&m, target);
    let got = previews(&out);
    for (i, (got, want)) in got.materials.iter().zip(&want).enumerate() {
        assert_eq!(got.is_some(), want.is_some(), "{what}: material {i}");
        assert_eq!(got, want, "{what}: material {i}");
    }
    assert_eq!(got.materials.len(), want.len(), "{what}");
    assert_eq!(preview_members(&out).len(), got.count(), "{what}: members");
}

/// A material written without its physically based properties is not the
/// one its preview shows.
#[test]
fn a_row_without_physically_based_materials_drops_their_previews() {
    let file = torch_with(|m| {
        let pbr = model("2027/g-pbr-full.skp").features.material_pbr[0]
            .1
            .clone();
        assert!(pbr.metallic.is_some(), "a physically based material");
        m.features.material_pbr = vec![(0, pbr)];
    });
    assert_eq!(parse(&file).features.material_pbr.len(), 1);
    assert_material_previews(&file, |_| {}, Release::R2027, &[], "the row holds them");
    assert_material_previews(&file, |_| {}, Release::R2024, &[0], "24.0.594");
}

#[test]
fn a_row_without_material_hatch_drops_the_previews_of_hatched_materials() {
    let file = torch_with(|m| {
        m.features.hatch_patterns = model("2027/f-material-hatch.skp").features.hatch_patterns;
        m.features.material_hatch = vec![(0, 0)];
    });
    assert_eq!(parse(&file).features.material_hatch, [(0, 0)]);
    assert_material_previews(&file, |_| {}, Release::R2027, &[], "the row holds it");
    for r in [Release::R2024, Release::R2025, Release::R2026] {
        assert_material_previews(&file, |_| {}, r, &[0], &format!("{r:?}"));
    }
}

// ------------------------------------------ the hatch pattern's content

/// Material 0 uses the second of two patterns; the first is used by none.
/// The second has lines and a texture.
fn hatched_torch() -> Vec<u8> {
    let mut used = model("2027/f-material-hatch.skp").features.hatch_patterns[0].clone();
    assert!(!used.lines.is_empty());
    used.texture = Some(HatchTexture {
        id: 1,
        path: "./tile.png".into(),
        file_name: "tile.png".into(),
        png: Document::open(&corpus_bytes(ALU))
            .unwrap()
            .entry("meta/model_thumbnail.png")
            .unwrap()
            .to_vec(),
    });
    let mut unused = used.clone();
    unused.name = "Unused".into();
    unused.rotation += 30.0;
    let file = torch_with(|m| {
        m.features.hatch_patterns = vec![unused, used];
        m.features.material_hatch = vec![(0, 1)];
    });
    let back = parse(&file);
    assert_eq!(back.features.material_hatch, [(0, 1)]);
    let held = &back.features.hatch_patterns[1];
    assert!(held.texture.is_some() && !held.lines.is_empty());
    file
}

#[test]
fn an_edit_to_the_pattern_a_material_uses_drops_its_preview() {
    let file = hatched_torch();
    type Edit = fn(&mut HatchPattern);
    let edits: [(&str, Edit); 7] = [
        ("name", |p| p.name.push('2')),
        ("lines", |p| p.lines[0].offset += 0.5),
        ("colour", |p| p.color[0] ^= 1),
        ("x scale", |p| p.x_scale += 1.0),
        ("y scale", |p| p.y_scale += 1.0),
        ("rotation", |p| p.rotation += 15.0),
        // The same length: the bytes tell them apart, not the count.
        ("texture", |p| {
            *p.texture.as_mut().unwrap().png.last_mut().unwrap() ^= 1;
        }),
    ];
    assert_material_previews(&file, |_| {}, Release::R2027, &[], "unedited");
    let mut kept = Vec::new();
    for (what, edit) in edits {
        let mut m = parse(&file);
        edit(&mut m.features.hatch_patterns[1]);
        assert_eq!(m.features.material_hatch, [(0, 1)]);
        if previews(&release(&m, Release::R2027)).materials[0].is_some() {
            kept.push(what);
        }
    }
    assert!(
        kept.is_empty(),
        "the preview is kept after editing {kept:?}"
    );
}

/// The pattern's place in the list says nothing about what a preview shows.
#[test]
fn deleting_an_unrelated_earlier_pattern_keeps_the_preview() {
    assert_material_previews(
        &hatched_torch(),
        |m| {
            m.features.hatch_patterns.remove(0);
            m.features.material_hatch[0].1 = 0;
        },
        Release::R2027,
        &[],
        "the unused pattern deleted",
    );
}

// ------------------------------------------- a material called thumbnail

/// `box-mat-alu.skp` with its textured material called `thumbnail`, in the
/// folder of that name, with no texture name and no image; the preview it
/// holds stays.
fn nameless_texture_called_thumbnail() -> Vec<u8> {
    let mut doc = Document::open(&corpus_bytes(ALU)).unwrap();
    let mut xml = String::from_utf8(doc.entry(XML).unwrap().to_vec()).unwrap();
    for (from, to) in [
        ("name=\"[Aluminum]\"", "name=\"thumbnail\""),
        (" textureFilename=\"Aluminum.jpg\"", ""),
        ("path=\"./Aluminum.jpg\"", "path=\"./absent.jpg\""),
    ] {
        assert!(xml.contains(from), "{from}: {xml}");
        xml = xml.replace(from, to);
    }
    assert!(doc.remove_entry(IMAGE));
    assert!(doc.remove_entry(XML));
    doc.set_entry("materials/thumbnail/material.xml", xml.into_bytes());
    let preview = format!("materials/{ALUMINUM}/thumbnail.jpg");
    let moved = "materials/thumbnail/thumbnail.jpg";
    let jpeg = doc.entry(&preview).expect("a preview").to_vec();
    assert!(doc.remove_entry(&preview));
    doc.set_entry(moved, jpeg);
    let mut tree = doc.tree().unwrap();
    assert!(repoint_preview(&mut tree, ALUMINUM, moved));
    assert!(move_record(&mut tree, ALUMINUM, "thumbnail"));
    doc.set_tree(&tree);
    doc.write().unwrap()
}

/// Name the folder `to` in the record of the material in `from`.
fn move_record(r: &mut skpwright::unstable::Record, from: &str, to: &str) -> bool {
    let is_it = r.tag == 0x32C8 && folder(r) == from;
    let Some(children) = r.children_mut() else {
        return false;
    };
    for k in children {
        if is_it && k.tag == 0x32CC {
            k.set_bytes(to.as_bytes().to_vec());
            return true;
        }
        if move_record(k, from, to) {
            return true;
        }
    }
    false
}

/// The image such a material names is `<folder>.jpg`, here the preview's own
/// path: no preview is written there.
#[test]
fn no_preview_is_written_where_a_material_names_its_texture() {
    let file = nameless_texture_called_thumbnail();
    let m = parse(&file);
    let i = index_of(&m, "thumbnail");
    assert!(matches!(
        &m.materials[i],
        Material::Textured {
            texture: None,
            image_bytes: None,
            ..
        }
    ));
    assert!(previews(&file).materials[i].is_some());
    for r in [Release::R2024, Release::R2027] {
        let out = release(&m, r);
        let doc = Document::open(&out).unwrap();
        let xml = String::from_utf8(
            doc.entry("materials/thumbnail/material.xml")
                .expect("the material's document")
                .to_vec(),
        )
        .unwrap();
        assert!(xml.contains("path=\"./thumbnail.jpg\""), "{r:?}: {xml}");
        assert!(
            doc.entry("materials/thumbnail/thumbnail.jpg").is_none(),
            "{r:?}: a preview stands where the texture is named"
        );
        let got = previews(&out);
        assert!(got.materials[i].is_none(), "{r:?}: a preview record");
    }
}

// ------------------------- physically based entries that hold nothing

/// A material made at 25 or later has a physically based entry that changes
/// nothing (only its `pbrPromoState`), which other rows leave out. That
/// changes nothing a preview shows.
#[test]
fn a_row_that_drops_content_free_entries_keeps_the_previews() {
    for source in [Release::R2025, Release::R2027] {
        let mut m = parse(&corpus_bytes(TORCH));
        m.features.material_pbr = (0..m.materials.len())
            .map(|i| {
                let entry = PbrMaterial {
                    promo_state: 2,
                    ..PbrMaterial::default()
                };
                (i, entry)
            })
            .collect();
        let file = with_previews(&release(&m, source));
        let want = previews(&file);
        assert!(want.materials.iter().all(Option::is_some));
        let m = parse(&file);
        assert_eq!(
            m.features.material_pbr.len(),
            want.materials.len(),
            "{source:?}: an entry for every material"
        );
        for r in [Release::R2024, Release::R2026] {
            let what = format!("{source:?} at {r:?}");
            assert_eq!(
                previews(&release(&m, r)).materials,
                want.materials,
                "{what}"
            );
        }
        let web = written_at_24_web(&m);
        assert_eq!(
            previews(&web).materials,
            want.materials,
            "{source:?} at 24 web"
        );
    }
}

/// A physically based slot names `./thumbnail.jpg` and its image was not
/// read: the place is the slot's, so the preview is not written there.
#[test]
fn no_preview_is_written_where_a_physically_based_slot_names_its_image() {
    assert_slot_keeps_its_place(|_| "./thumbnail.jpg".into());
}

/// The same where the slot gives the whole entry name.
#[test]
fn no_preview_is_written_where_a_slot_gives_the_whole_entry_name() {
    assert_slot_keeps_its_place(|folder| format!("materials/{folder}/thumbnail.jpg"));
}

/// Point a metallic slot of the torch's first material at the preview's
/// place with the path `named` gives for its folder, without an image, and
/// check that a write puts no preview there.
fn assert_slot_keeps_its_place(named: fn(&str) -> String) {
    let file = torch_with(|m| {
        let pbr = model("2027/g-pbr-full.skp").features.material_pbr[0]
            .1
            .clone();
        m.features.material_pbr = vec![(0, pbr)];
    });
    let path = parse(&file).features.material_pbr[0]
        .1
        .metallic
        .as_ref()
        .expect("a metallic slot")
        .path
        .clone();
    let mut doc = Document::open(&file).unwrap();
    let xml_name = doc
        .entry_names()
        .iter()
        .find(|n| {
            n.ends_with("/material.xml")
                && String::from_utf8_lossy(doc.entry(n).unwrap())
                    .contains(&format!("path=\"{path}\""))
        })
        .expect("the material's document")
        .to_string();
    let folder_name = xml_name
        .strip_prefix("materials/")
        .and_then(|n| n.strip_suffix("/material.xml"))
        .unwrap()
        .to_string();
    let xml = String::from_utf8(doc.entry(&xml_name).unwrap().to_vec())
        .unwrap()
        .replace(
            &format!("path=\"{path}\""),
            &format!("path=\"{}\"", named(&folder_name)),
        );
    doc.set_entry(&xml_name, xml.into_bytes());
    assert!(doc.remove_entry(&format!(
        "materials/{folder_name}/{}",
        path.trim_start_matches("./")
    )));
    // The preview moves to another member, so that the slot's place is free.
    let place = format!("materials/{folder_name}/thumbnail.jpg");
    let moved = format!("materials/{folder_name}/preview.jpg");
    let jpeg = doc.entry(&place).expect("a preview").to_vec();
    assert!(doc.remove_entry(&place));
    doc.set_entry(&moved, jpeg);
    let mut tree = doc.tree().unwrap();
    assert!(repoint_preview(&mut tree, &folder_name, &moved));
    doc.set_tree(&tree);
    let file = doc.write().unwrap();

    let m = parse(&file);
    let (index, pbr) = &m.features.material_pbr[0];
    let slot = pbr.metallic.as_ref().unwrap();
    assert_eq!(slot.path, named(&folder_name));
    assert!(slot.png.is_empty(), "the image is not read");
    let out = release(&m, Release::R2027);
    let doc = Document::open(&out).unwrap();
    assert!(
        doc.entry(&place).is_none(),
        "a preview stands where the slot names its image"
    );
    let tree = root(&out);
    let records = all_below(&tree, 0x32C8);
    let record = records
        .iter()
        .find(|r| folder(r) == folder_name)
        .unwrap_or_else(|| panic!("material {index}: no record"));
    assert!(
        kids(record).iter().all(|k| k.tag != 0x32CE),
        "material {index}: a preview record"
    );
}

/// Name `member` in the preview item of the material in `folder`.
fn repoint_preview(r: &mut skpwright::unstable::Record, wanted: &str, member: &str) -> bool {
    let is_it = r.tag == 0x32C8 && folder(r) == wanted;
    let Some(children) = r.children_mut() else {
        return false;
    };
    for k in children {
        if is_it && k.tag == 0x32CE {
            *k = skpwright::unstable::Record::kids(
                0x32CE,
                vec![skpwright::unstable::Record::leaf(
                    0x2134,
                    member.as_bytes().to_vec(),
                )],
            );
            return true;
        }
        if repoint_preview(k, wanted, member) {
            return true;
        }
    }
    false
}
