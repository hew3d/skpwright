//! What a rewrite at the file's own release loses without a diagnostic or a
//! note, and a loss the census counts that is none.
//!
//! - Two image objects that hold the same JPEG at two qualities (§8.2) are
//!   written as one, at the quality of the first.
//! - An image's subtype is derived from its first bytes. A GIF, which stream
//!   files store as subtype 5 (candidate: one file outside the corpus), is
//!   written as a JPEG, with a quality after it that the source does not
//!   hold; so is an image of any other format the table of signatures lacks.
//! - In a release that stores no persistent ids the census names a preview by
//!   its slot, which no id map renames. Where a written preview takes the
//!   slot another one had in the source, their cameras are exchanged in the
//!   comparison though each definition keeps its own.
//!
//! The files are made here: images of equal length are written and then
//! replaced in the bytes, which moves nothing. The files outside the corpus
//! are found by hash with `SKPWRIGHT_CENSUS_DIR` naming the collection root;
//! unset, those tests pass without running.
#![cfg(feature = "unstable")]

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use std::path::PathBuf;

use census::{compare, Class, Difference};
use common::corpus_bytes;
use skpwright::unstable::census::{leaves, leaves_into, IdMap, Leaf, LeafValue};
use skpwright::unstable::raw::{Camera, Material, RawModel};
use skpwright::unstable::ArchiveDocument;
use skpwright::{verify, Model, Release, WriteOptions};
use written::env;

/// Bytes of a JPEG's signature, `n` telling two of them apart.
fn jpeg(n: u8) -> Vec<u8> {
    let mut b = vec![0xff, 0xd8, 0xff, 0xe0];
    b.extend((0..60).map(|i| i ^ n));
    b.extend([0xff, 0xd9]);
    b
}

/// Bytes of a PNG's signature, `len` of them.
fn png(len: usize) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    b.extend((0..len - 8).map(|i| i as u8));
    b
}

fn textured(name: &str, image: Vec<u8>, quality: Option<u32>) -> Material {
    Material::Textured {
        name: name.into(),
        texture: Some(format!("{name}.img")),
        applied_size_in: Some((10.0, 10.0)),
        jpeg_quality: quality,
        image_bytes: Some(image),
        avg_rgba: Some([10, 20, 30, 255]),
        colorized: false,
        texture_avg_rgba: Some([10, 20, 30, 255]),
        colorize_type: 0,
        opacity: 1.0,
    }
}

fn own(m: &RawModel, release: Release) -> Vec<u8> {
    m.to_stream_with_ids(release, env())
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .0
}

/// A file of `release` that holds `materials`.
fn file(release: Release, materials: Vec<Material>) -> Vec<u8> {
    let mut m = RawModel::parse(&corpus_bytes("2017/box.skp")).expect("parse");
    m.materials = materials;
    own(&m, release)
}

/// `file` written back at its own release.
fn rewritten(file: &[u8]) -> Vec<u8> {
    let m = RawModel::parse(file).expect("parse");
    own(&m, m.release().expect("a release"))
}

/// The one place of `from` in `file` replaced by `to`, of equal length.
fn patched(mut file: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let at: Vec<usize> = (0..file.len() - from.len())
        .filter(|&i| file[i..].starts_with(from))
        .collect();
    assert_eq!(at.len(), 1, "places of the bytes to replace");
    file[at[0]..at[0] + to.len()].copy_from_slice(to);
    verify(&file).expect("the file made here reads whole and reproduces");
    file
}

fn text<'a>(all: &'a [Leaf], path: &'a str) -> impl Iterator<Item = (u32, &'a str)> + 'a {
    all.iter()
        .filter(move |l| l.path == path)
        .map(|l| match &l.value {
            LeafValue::Str(s) => (l.owner.expect("an owner"), s.as_str()),
            other => panic!("{}: {other:?}", l.path),
        })
}

fn number(all: &[Leaf], path: &str, owner: u32) -> i128 {
    let held = all
        .iter()
        .find(|l| l.path == path && l.owner == Some(owner))
        .unwrap_or_else(|| panic!("no {path} of {owner:#x}"));
    match held.value {
        LeafValue::Int(v) => v,
        ref other => panic!("{path}: {other:?}"),
    }
}

fn id(all: &[Leaf], path: &str, owner: u32) -> u32 {
    let held = all
        .iter()
        .find(|l| l.path == path && l.owner == Some(owner))
        .unwrap_or_else(|| panic!("no {path} of {owner:#x}"));
    match &held.value {
        LeafValue::Ids(v) => v[0],
        other => panic!("{path}: {other:?}"),
    }
}

/// The subtype and the quality of the image each textured material points at,
/// by the material's name.
fn images(file: &[u8]) -> Vec<(String, i128, i128)> {
    let all = leaves(file).expect("leaves");
    let mut out: Vec<_> = text(&all, "Material17.name")
        .filter(|&(m, _)| {
            all.iter()
                .any(|l| l.path == "Material17.texture.image" && l.owner == Some(m))
        })
        .map(|(m, name)| {
            let image = id(&all, "Material17.texture.image", m);
            (
                name.to_string(),
                number(&all, "Dib.subtype", image),
                number(&all, "Dib.quality", image),
            )
        })
        .collect();
    out.sort();
    out
}

fn image(name: &str, subtype: i128, quality: i128) -> (String, i128, i128) {
    (name.to_string(), subtype, quality)
}

// ------------------------------------------------- one JPEG, two qualities

/// Two materials, each with its own image object, that hold one JPEG at the
/// qualities 75 and 70, and, with `shared`, a third that refers to the image
/// of the material it names.
fn two_qualities(release: Release, shared: Option<&str>) -> Vec<u8> {
    let (a, b) = (jpeg(1), jpeg(2));
    let mut materials = vec![
        textured("A", a.clone(), Some(75)),
        textured("B", b.clone(), Some(70)),
    ];
    if let Some(of) = shared {
        let image = if of == "A" { &a } else { &b };
        materials.push(textured("C", image.clone(), None));
    }
    patched(file(release, materials), &b, &a)
}

#[track_caller]
fn keeps_images(source: &[u8], expected: &[(String, i128, i128)], what: &str) {
    assert_eq!(images(source), expected, "{what}: the source");
    assert_eq!(images(&rewritten(source)), expected, "{what}: rewritten");
}

#[test]
fn one_jpeg_at_two_qualities_keeps_both() {
    for release in [Release::R8, Release::R2015, Release::R2017, Release::R2020] {
        let expected = [image("A", 1, 75), image("B", 1, 70)];
        keeps_images(
            &two_qualities(release, None),
            &expected,
            &format!("{release:?}"),
        );
    }
}

/// The third material has no quality in the model (it refers back), so the
/// image it shares is to be told some other way.
#[test]
fn a_material_that_shares_an_image_keeps_that_image() {
    for (of, quality) in [("A", 75), ("B", 70)] {
        let expected = [image("A", 1, 75), image("B", 1, 70), image("C", 1, quality)];
        keeps_images(
            &two_qualities(Release::R2017, Some(of)),
            &expected,
            &format!("C shares the image of {of}"),
        );
    }
}

/// Near miss: one JPEG at one quality stays one object.
#[test]
fn one_jpeg_at_one_quality_is_one_object() {
    let source = file(
        Release::R2017,
        vec![
            textured("A", jpeg(1), Some(75)),
            textured("B", jpeg(1), Some(75)),
        ],
    );
    for bytes in [&source, &rewritten(&source)] {
        let all = leaves(bytes).expect("leaves");
        let held: Vec<u32> = text(&all, "Material17.name")
            .map(|(m, _)| id(&all, "Material17.texture.image", m))
            .collect();
        assert_eq!(held.len(), 2);
        assert_eq!(held[0], held[1]);
    }
}

// ----------------------------------------------------- an image's subtype

/// A file of `release` whose one image object holds `data` as `subtype`.
fn with_image(release: Release, subtype: u32, data: &[u8]) -> Vec<u8> {
    let stand_in = png(data.len());
    let head = |subtype: u32, data: &[u8]| {
        let mut b = subtype.to_le_bytes().to_vec();
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    };
    patched(
        file(release, vec![textured("A", stand_in.clone(), None)]),
        &head(4, &stand_in),
        &head(subtype, data),
    )
}

fn gif(signature: &[u8; 6]) -> Vec<u8> {
    let mut b = signature.to_vec();
    // One pixel, no color table, the trailer.
    b.extend([1, 0, 1, 0, 0, 0, 0]);
    b.extend([0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0, 0x3b]);
    b
}

#[test]
fn a_gif_keeps_its_subtype_and_gains_no_quality() {
    for release in [Release::R8, Release::R2016, Release::R2017, Release::R2020] {
        for signature in [b"GIF87a", b"GIF89a"] {
            let source = with_image(release, 5, &gif(signature));
            keeps_images(&source, &[image("A", 5, 0)], &format!("{release:?}"));
        }
    }
}

/// The same cause with bytes no signature tells: a TGA with an image
/// identifier, which the table of signatures does not take for one.
#[test]
fn an_image_of_no_known_signature_keeps_its_subtype() {
    let mut tga = vec![4, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 24, 0];
    tga.extend(b"name");
    tga.extend([1, 2, 3]);
    let source = with_image(Release::R2017, 7, &tga);
    keeps_images(&source, &[image("A", 7, 0)], "a TGA with an identifier");
}

// ------------------------------------------- which images are one object

/// The image object each textured material points at, in file order.
fn objects(file: &[u8]) -> Vec<u32> {
    let all = leaves(file).expect("leaves");
    text(&all, "Material17.name")
        .map(|(m, _)| id(&all, "Material17.texture.image", m))
        .collect()
}

/// Two image objects with the same bytes, of the subtypes `a` and `b`.
fn two_subtypes(a: u32, b: u32, data: &[u8]) -> Vec<u8> {
    let stand_a = png(data.len());
    let mut stand_b = png(data.len());
    *stand_b.last_mut().unwrap() ^= 1;
    let head = |subtype: u32, data: &[u8]| {
        let mut h = subtype.to_le_bytes().to_vec();
        h.extend((data.len() as u32).to_le_bytes());
        h.extend(data);
        h
    };
    let source = file(
        Release::R2017,
        vec![
            textured("A", stand_a.clone(), None),
            textured("B", stand_b.clone(), None),
        ],
    );
    let source = patched(source, &head(4, &stand_b), &head(b, data));
    patched(source, &head(4, &stand_a), &head(a, data))
}

#[test]
fn equal_bytes_of_two_subtypes_are_two_objects() {
    let source = two_subtypes(5, 7, &gif(b"GIF89a"));
    let expected = [image("A", 5, 0), image("B", 7, 0)];
    keeps_images(&source, &expected, "one GIF as two subtypes");
    let held = objects(&rewritten(&source));
    assert_ne!(held[0], held[1]);
}

/// Near miss: equal bytes and subtype stay one object.
#[test]
fn equal_gifs_are_one_object() {
    let source = file(
        Release::R2017,
        vec![
            textured("A", gif(b"GIF89a"), None),
            textured("B", gif(b"GIF89a"), None),
        ],
    );
    let held = objects(&source);
    assert_eq!(held[0], held[1]);
    let expected = [image("A", 5, 0), image("B", 5, 0)];
    keeps_images(&source, &expected, "one GIF twice");
}

// --------------------------------------- a subtype through the public API

fn written_model(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    m.to_bytes(&options).expect("written").bytes
}

fn material(m: &Model, name: &str) -> skpwright::MaterialId {
    m.materials()
        .find(|&id| m.material(id).unwrap().name() == name)
        .expect("a material")
}

/// The stored subtype is the read bytes': another edit of the material keeps
/// it, another image does not.
#[test]
fn a_stored_subtype_is_kept_while_the_image_is_as_read() {
    let mut data = vec![9u8; 40];
    data[0] = 0;
    let source = with_image(Release::R2017, 6, &data);
    let mut m = Model::parse(&source).expect("reads");
    let id = self::material(&m, "A");
    m.material_mut(id).unwrap().set_opacity(0.375).unwrap();
    let out = written_model(&m, Release::R2017);
    assert_eq!(images(&out), [image("A", 6, 0)], "the image as read");
    m.material_mut(id)
        .unwrap()
        .set_texture(Some((png(40), [10.0, 10.0])))
        .unwrap();
    let out = written_model(&m, Release::R2017);
    assert_eq!(images(&out), [image("A", 4, 0)], "another image");
}

#[test]
fn a_gif_set_through_the_api_is_subtype_5() {
    let mut m = Model::parse(&corpus_bytes("2017/box.skp")).expect("reads");
    m.add_textured_material("added", gif(b"GIF89a"), [10.0, 10.0])
        .expect("a GIF is an image");
    let id = m
        .add_textured_material("set", png(40), [10.0, 10.0])
        .unwrap();
    m.material_mut(id)
        .unwrap()
        .set_texture(Some((gif(b"GIF87a"), [10.0, 10.0])))
        .expect("a GIF is an image");
    let out = written_model(&m, Release::R2017);
    assert_eq!(images(&out), [image("added", 5, 0), image("set", 5, 0)]);
}

#[test]
fn a_raw_gif_is_written_as_subtype_5() {
    let source = file(Release::R2017, vec![textured("A", gif(b"GIF89a"), None)]);
    assert_eq!(images(&source), [image("A", 5, 0)]);
}

/// Bytes of no known signature are still written as a JPEG, and said so.
#[test]
fn an_unknown_signature_is_written_as_a_jpeg_with_a_note() {
    let written = |materials: Vec<Material>| {
        let mut m = RawModel::parse(&corpus_bytes("2017/box.skp")).expect("parse");
        m.materials = materials;
        let (out, notes, _) = m
            .to_stream_with_ids(Release::R2017, env())
            .expect("written");
        (out, notes)
    };
    let known = vec![textured("A", jpeg(1), None), textured("B", jpeg(2), None)];
    let unknown = vec![
        textured("A", vec![1; 30], None),
        textured("B", vec![2; 30], None),
    ];
    let (_, base) = written(known);
    let (out, notes) = written(unknown);
    assert_eq!(images(&out), [image("A", 1, 70), image("B", 1, 70)]);
    let new: Vec<_> = notes.iter().filter(|n| !base.contains(n)).collect();
    assert_eq!(new.len(), 1, "one note: {notes:?}");
    assert_eq!(new[0].count(), Some(2), "it counts the images: {new:?}");
}

// --------------------------------------------- a GIF in the 2021+ container

#[test]
fn a_gif_in_a_2021_file_is_an_entry_like_a_jpeg() {
    let written = |data: Vec<u8>| {
        // A texture name without an extension, so the entry takes the
        // image's.
        let mut material = textured("A", data, None);
        if let Material::Textured { texture, .. } = &mut material {
            *texture = Some("A".into());
        }
        let source = file(Release::R2017, vec![material]);
        let m = Model::parse(&source).expect("reads");
        written_model(&m, Release::R2027)
    };
    let data = gif(b"GIF89a");
    let out = written(data.clone());
    let doc = ArchiveDocument::open(&out).expect("opens");
    let names: Vec<&str> = (doc.entry_names().into_iter())
        .filter(|n| doc.entry(n) == Some(&data[..]))
        .collect();
    assert_eq!(names.len(), 1, "one entry holds the GIF");
    assert_eq!(names, ["materials/A/A.jpg"]);
    // The records are those of a JPEG, the quality of one that states none
    // included.
    let records = |bytes: &[u8]| -> Vec<(String, LeafValue)> {
        (leaves(bytes).expect("leaves").into_iter())
            .filter(|l| l.path.ends_with("/32c8/32cd"))
            .map(|l| (l.path, l.value))
            .collect()
    };
    let paths = |bytes: &[u8]| -> Vec<String> {
        let all = leaves(bytes).expect("leaves");
        all.into_iter().map(|l| l.path).collect()
    };
    let quality = records(&out);
    assert_eq!(quality.len(), 1, "{quality:?}");
    assert_eq!(quality[0].1, LeafValue::Int(70));
    assert_eq!(paths(&out), paths(&written(jpeg(1))));

    let back = written_model(&Model::parse(&out).expect("reads"), Release::R2017);
    assert_eq!(images(&back), [image("A", 5, 0)], "converted back");
}

/// A stream file can hold a GIF under the name of a JPEG: a rewrite keeps
/// that name for the entry and the file name.
#[test]
fn a_gif_named_as_a_jpeg_keeps_that_entry() {
    let mut material = textured("A", gif(b"GIF89a"), None);
    if let Material::Textured { texture, .. } = &mut material {
        *texture = Some("a.jpg".into());
    }
    let mut bytes = file(Release::R2017, vec![material]);
    for _ in 0..2 {
        let m = Model::parse(&bytes).expect("reads");
        bytes = written_model(&m, Release::R2027);
        let doc = ArchiveDocument::open(&bytes).expect("opens");
        let names: Vec<&str> = (doc.entry_names().into_iter())
            .filter(|n| doc.entry(n) == Some(&gif(b"GIF89a")[..]))
            .collect();
        assert_eq!(names, ["materials/A/a.jpg"]);
        let m = Model::parse(&bytes).expect("reads");
        let id = self::material(&m, "A");
        assert_eq!(
            m.material(id).unwrap().texture().unwrap().file_name(),
            "a.jpg"
        );
    }
}

/// Every GIF goes to an entry named `.jpg`, whatever its name says.
#[test]
fn a_gif_of_any_name_is_a_jpg_entry() {
    let cases = [
        ("a.gif", "a.jpg"),
        (r"C:\textures\a.GIF", "a.jpg"),
        ("a.jpeg", "a.jpg"),
        ("a.png", "a.png.jpg"),
        ("brick v1.2", "brick v1.2.jpg"),
        ("a.JPG", "a.JPG"),
    ];
    let data = gif(b"GIF89a");
    let entries = |out: &[u8]| -> Vec<String> {
        let doc = ArchiveDocument::open(out).expect("opens");
        (doc.entry_names().into_iter())
            .filter(|n| doc.entry(n) == Some(&data[..]))
            .map(str::to_string)
            .collect()
    };
    for (name, expected) in cases {
        let mut material = textured("A", data.clone(), None);
        if let Material::Textured { texture, .. } = &mut material {
            *texture = Some(name.into());
        }
        let source = file(Release::R2017, vec![material]);
        let m = Model::parse(&source).expect("reads");
        let out = written_model(&m, Release::R2027);
        assert_eq!(entries(&out), [format!("materials/A/{expected}")], "{name}");
    }

    let mut m = Model::parse(&corpus_bytes("2017/box.skp")).expect("reads");
    m.add_textured_material("added", data.clone(), [10.0, 10.0])
        .expect("a GIF is an image");
    let out = written_model(&m, Release::R2027);
    assert_eq!(entries(&out), ["materials/added/added.jpg"]);
}

/// The entry's bytes tell a GIF, so a `.gif` entry reads as a `.jpg` one.
#[test]
fn a_gif_entry_and_a_jpg_entry_of_gif_bytes_read_the_same() {
    let data = gif(b"GIF89a");
    let mut m = Model::parse(&corpus_bytes("2017/box.skp")).expect("reads");
    m.add_textured_material("added", data.clone(), [10.0, 10.0])
        .expect("a GIF is an image");
    let jpg = written_model(&m, Release::R2027);

    let mut doc = ArchiveDocument::open(&jpg).expect("opens");
    let xml = "materials/added/material.xml";
    let text = String::from_utf8(doc.entry(xml).expect("the XML").to_vec()).unwrap();
    assert!(text.contains("./added.jpg"), "{text}");
    doc.set_entry(xml, text.replace("./added.jpg", "./added.gif").into_bytes());
    assert!(doc.remove_entry("materials/added/added.jpg"));
    doc.set_entry("materials/added/added.gif", data.clone());
    let renamed = doc.write().expect("written");

    let read = |bytes: &[u8]| {
        let m = Model::parse(bytes).expect("reads");
        let mut raw = m.clone().into_raw();
        raw.carried = Default::default();
        (format!("{:?}", raw.materials), m.diagnostics().to_vec())
    };
    assert_eq!(read(&renamed), read(&jpg));

    // Written again, the image is back under a `.jpg` entry.
    let again = written_model(&Model::parse(&renamed).expect("reads"), Release::R2027);
    let doc = ArchiveDocument::open(&again).expect("opens");
    assert_eq!(doc.entry("materials/added/added.jpg"), Some(&data[..]));
    assert_eq!(doc.entry("materials/added/added.gif"), None);
}

// ------------------------------------- the cameras of previews, by slot

/// Each definition's preview, by the definition's name.
fn previews(all: &[Leaf]) -> Vec<(String, u32)> {
    text(all, "Def17.name")
        .map(|(d, name)| (name.to_string(), id(all, "Def17.thumbnail", d)))
        .collect()
}

/// The slot of each definition after the first with the name of the one before
/// it, in file order. A preview without an image and its camera are the last
/// two objects of a definition, so the preview's slot is two less.
fn after(all: &[Leaf]) -> Vec<(String, u32)> {
    let mut defs: Vec<(u32, &str)> = text(all, "Def17.name").collect();
    defs.sort();
    defs.windows(2)
        .map(|w| (w[0].1.to_string(), w[1].0))
        .collect()
}

/// The numbers of the camera of the preview `thumbnail`.
fn camera(all: &[Leaf], thumbnail: u32) -> Vec<u64> {
    let camera = id(all, "Thumbnail.camera", thumbnail);
    all.iter()
        .filter(|l| l.owner == Some(camera))
        .filter_map(|l| match l.value {
            LeafValue::Float(v) => Some(v.to_bits()),
            _ => None,
        })
        .collect()
}

fn on_cameras(d: &Difference) -> bool {
    d.class == Class::Loss && (d.path == "Thumbnail.camera" || d.path.starts_with("Camera17."))
}

#[test]
fn a_preview_written_at_the_slot_of_another_keeps_its_own_camera() {
    let release = Release::R8;
    let mut m = RawModel::parse(&corpus_bytes("2017/house-plus.skp")).expect("parse");
    let names: Vec<String> = m.definitions.iter().map(|d| d.name.clone()).collect();
    assert!(names.len() >= 4, "{names:?}");
    // Two cameras, each of several definitions: the census pairs a camera no
    // other equals by its content, whatever its slot.
    for (i, d) in m.definitions.iter_mut().enumerate() {
        let i = i % 2;
        let camera = Camera {
            eye_m: [i as f64 + 1.0, 0.0, 0.0],
            target_m: [i as f64 + 1.0, 5.0, 0.0],
            ..Default::default()
        };
        d.thumbnail_camera = Some(camera);
        d.thumbnail = None;
    }
    // As many materials more as there are slots from one preview to the next,
    // which the write then leaves out.
    let base = leaves(&own(&m, release)).expect("leaves");
    let slots = after(&base);
    let apart = slots[1].1 - slots[0].1;
    let kept = m.materials.len();
    m.materials.extend((0..apart).map(|i| Material::Solid {
        name: format!("extra {i}"),
        rgba: [1, 2, 3, 255],
        opacity: 1.0,
        colorize_type: 0,
    }));
    let source = own(&m, release);

    let mut read = RawModel::parse(&source).expect("parse");
    read.materials.truncate(kept);
    let (written, _, ids) = read.to_stream_with_ids(release, env()).expect("written");
    let a = leaves(&source).expect("leaves");
    let plain = leaves(&written).expect("leaves");
    let (x, y) = (after(&a), after(&plain));
    assert!(
        y.iter()
            .any(|(n, slot)| x.iter().any(|(o, s)| s == slot && o != n)),
        "no written preview has the slot of another: {x:x?} {y:x?}"
    );
    let (x, y) = (previews(&a), previews(&plain));
    assert_eq!(x.len(), y.len());
    // Each definition holds the camera it held.
    for ((n, s), (o, w)) in x.iter().zip(&y) {
        assert_eq!(n, o);
        assert_eq!(camera(&a, *s), camera(&plain, *w), "{n}");
    }

    // So the census has nothing to say of them.
    let back: IdMap = ids.map.iter().map(|(&s, &w)| (w, s)).collect();
    let mut b = Vec::new();
    leaves_into(&written, &back, &mut |l| b.push(l)).expect("leaves");
    let lost: Vec<Difference> = compare(&a, &b, &ids.map, &[])
        .into_iter()
        .filter(on_cameras)
        .collect();
    assert!(lost.is_empty(), "{}: {lost:#x?}", lost.len());
}

// ------------------------------------------- files outside the corpus

/// The losses the census counts for the file of `hash`, as path and count;
/// `None` when the collection is not named.
fn losses(hash: &str) -> Option<Vec<String>> {
    let root = PathBuf::from(std::env::var_os("SKPWRIGHT_CENSUS_DIR")?);
    let bytes = common::pinned_file(&root, hash, hash);
    let census = census::census(&bytes, false, hash)
        .unwrap_or_else(|skip| panic!("{hash}: not compared: {skip:?}"));
    Some(
        census
            .diffs
            .iter()
            .filter(|d| d.class == Class::Loss)
            .map(|d| d.path.clone())
            .collect(),
    )
}

#[track_caller]
fn no_losses(hashes: &[&str], of: &[&str]) {
    for hash in hashes {
        let Some(lost) = losses(hash) else { return };
        let lost: Vec<_> = lost
            .iter()
            .filter(|p| of.iter().any(|o| p.starts_with(o)))
            .collect();
        assert!(lost.is_empty(), "{hash}: {} losses: {lost:?}", lost.len());
    }
}

#[test]
fn witnesses_of_one_jpeg_at_two_qualities() {
    no_losses(
        &[
            "6cd3206ffdf997146baaa36033ff98aebf1d0da037d02ee8c40da116a6bbc6ce",
            "c1c314e0b804f63227474e47f8e472f6569c2c280bfbbf23f0f79d9308ca2e2c",
            "7e86eb87daf9570e9b5bd1eef57890a5d5adff5d0c7783a65403fc6f837c7bff",
        ],
        &["Dib.", "Material17.texture.image"],
    );
}

#[test]
fn witness_of_a_gif() {
    no_losses(
        &["19ee8676d60e015366742d5907963ab55c84c569086ed75603d15c1158797467"],
        &["Dib."],
    );
}

#[test]
fn witnesses_of_previews_at_the_slots_of_others() {
    no_losses(
        &[
            "7e86eb87daf9570e9b5bd1eef57890a5d5adff5d0c7783a65403fc6f837c7bff",
            "8ab97708cc90200b28ae71b641a6dfc64ff9fa34f3c4e667f9a83d0a0e1cde8e",
        ],
        &["Camera17.", "Thumbnail.camera"],
    );
}

#[test]
fn witness_of_a_gif_converted_and_back() {
    let Some(root) = std::env::var_os("SKPWRIGHT_CENSUS_DIR") else {
        return;
    };
    let hash = "19ee8676d60e015366742d5907963ab55c84c569086ed75603d15c1158797467";
    let source = common::pinned_file(&PathBuf::from(root), hash, "19ee8676");
    let gifs = |file: &[u8]| {
        let all = leaves(file).expect("leaves");
        all.iter()
            .filter(|l| l.path == "Dib.subtype" && l.value == LeafValue::Int(5))
            .count()
    };
    let held = gifs(&source);
    assert!(held > 0, "the premise: a GIF");
    let m = Model::parse(&source).expect("reads");
    let there = written_model(&m, Release::R2027);
    let m = Model::parse(&there).expect("reads");
    let back = written_model(&m, Release::R2017);
    assert_eq!(gifs(&back), held, "subtype 5 after the conversion and back");
}

/// The quality of a JPEG that two materials share is stored for each in the
/// 2021+ container: a model written there holds the qualities SketchUp's own
/// save of it holds.
#[test]
fn a_shared_jpeg_has_its_quality_in_every_material_as_sketchup_saves_it() {
    let qualities = |file: &[u8]| -> Vec<(String, Option<u32>)> {
        let m = RawModel::parse(file).expect("reads");
        (m.materials.iter())
            .filter_map(|m| match m {
                Material::Textured {
                    name, jpeg_quality, ..
                } => Some((name.clone(), *jpeg_quality)),
                _ => None,
            })
            .collect()
    };
    let stream = corpus_bytes("third-party/theater-2017.skp");
    assert!(
        qualities(&stream).iter().any(|q| q.1.is_none()),
        "the premise: a shared image"
    );
    let written = written_model(&Model::parse(&stream).expect("reads"), Release::R2026);
    let saved = corpus_bytes("third-party/theater-2026.skp");
    assert_eq!(qualities(&written), qualities(&saved));
}
