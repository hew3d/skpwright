//! What the public material accessors mean for a texture that is not
//! colorized (spec §8.1, §16.6).
//!
//! The archive container names its two values: `colorRed/Green/Blue` and
//! `avgColor`. A stream file holds `avgColor` in its first place and the
//! color attributes in its second. `[Wood Floor Light]` of `house.skp`
//! holds 203,176,126 in the first and 204,176,127 in the second, in both
//! containers, and SketchUp reports the first as the material's color.
//!
//! So `color()` and `texture_average()` of such a texture are the first
//! place, and the second is carried for a write. `set_color` and
//! `set_texture_average` store their three color channels in both places,
//! the second keeping its own alpha; `set_color_alpha` stores in the first
//! alone. A colorized texture and a material without a texture hold what
//! the accessors say already.
#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::raw::{Material, RawModel};
use skpwright::unstable::ArchiveDocument;
use skpwright::{Color, Document, MaterialId, Model, NoteKind, Release, WriteEnv, WriteOptions};

const WOOD: &str = "[Wood Floor Light]";
const HOUSES: [&str; 2] = ["2017/house.skp", "2026/house.skp"];

/// The second place: the color attributes of an archive file.
const SECOND: [u8; 4] = [204, 176, 127, 255];
/// The first place, `avgColor`.
const AVERAGE: [u8; 4] = [203, 176, 126, 255];
const NEW: [u8; 4] = [40, 50, 60, 255];

fn color([r, g, b, a]: [u8; 4]) -> Color {
    Color::new(r, g, b, a)
}

fn file(name: &str) -> Model {
    Model::parse(&corpus_bytes(name)).unwrap()
}

fn written(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    m.to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .bytes
}

fn id(m: &Model, name: &str) -> MaterialId {
    m.materials()
        .find(|&i| m.material(i).unwrap().name() == name)
        .unwrap_or_else(|| panic!("no material {name}"))
}

/// `color()` and `texture_average()` of the material `name`.
#[track_caller]
fn accessors(m: &Model, name: &str) -> (Color, Option<Color>) {
    let r = m.material(id(m, name)).unwrap();
    (r.color(), r.texture_average())
}

/// The two places of the textured material `name` of a written file, as
/// stored: the first and the second of a stream file's record.
fn places(bytes: &[u8], name: &str) -> (Option<[u8; 4]>, Option<[u8; 4]>) {
    RawModel::parse(bytes)
        .unwrap()
        .materials
        .iter()
        .find_map(|m| match m {
            Material::Textured {
                name: n,
                avg_rgba,
                texture_avg_rgba,
                ..
            } if n == name => Some((*avg_rgba, *texture_avg_rgba)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no textured material {name}"))
}

/// The attributes of the `material.xml` of `name` in an archive file:
/// `type`, the color attributes and `avgColor` as RGBA.
fn attributes(bytes: &[u8], name: &str) -> (String, [u8; 3], [u8; 4]) {
    let doc = ArchiveDocument::open(bytes).unwrap();
    let xml = doc
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with("materials/") && n.ends_with("/material.xml"))
        .map(|n| String::from_utf8_lossy(doc.entry(n).unwrap()).into_owned())
        .find(|x| x.contains(&format!("<mat:material name=\"{name}\"")))
        .unwrap_or_else(|| panic!("no document for {name}"));
    let attr = |key: &str| {
        let key = format!(" {key}=\"");
        let start = xml.find(&key).unwrap_or_else(|| panic!("no{key}")) + key.len();
        let len = xml[start..].find('"').unwrap();
        xml[start..start + len].to_string()
    };
    let channel = |key: &str| attr(key).parse::<u8>().unwrap();
    (
        attr("type"),
        [
            channel("colorRed"),
            channel("colorGreen"),
            channel("colorBlue"),
        ],
        attr("avgColor").parse::<u32>().unwrap().to_le_bytes(),
    )
}

fn rgb([r, g, b, _]: [u8; 4]) -> [u8; 3] {
    [r, g, b]
}

fn edited(source: &str, edit: impl FnOnce(&mut skpwright::MaterialMut<'_>)) -> Model {
    let mut m = file(source);
    let wood = id(&m, WOOD);
    edit(&mut m.material_mut(wood).unwrap());
    m
}

// ----------------------------------------------------------------- reading

#[test]
fn an_uncolorized_texture_reads_the_first_place_as_its_color() {
    for source in HOUSES {
        let bytes = corpus_bytes(source);
        assert_eq!(
            places(&bytes, WOOD),
            (Some(AVERAGE), Some(SECOND)),
            "{source}"
        );
        assert_eq!(
            accessors(&file(source), WOOD),
            (color(AVERAGE), Some(color(AVERAGE))),
            "{source}"
        );
    }
}

/// The alpha is the first place's, which SketchUp reports.
#[test]
fn the_color_of_an_uncolorized_texture_has_the_alpha_of_the_first_place() {
    let bytes = corpus_bytes("2017/png-texture.skp");
    let (first, second) = places(&bytes, "TextureWithAlpha");
    assert_eq!(
        (first, second.map(|c| c[3])),
        (Some([112, 112, 112, 136]), Some(255))
    );
    let held = color([112, 112, 112, 136]);
    assert_eq!(
        accessors(&file("2017/png-texture.skp"), "TextureWithAlpha"),
        (held, Some(held))
    );
}

/// The accessors agree with what the archive file names.
#[test]
fn the_accessors_agree_with_the_attributes_of_every_uncolorized_texture() {
    let bytes = corpus_bytes("2026/house.skp");
    let m = file("2026/house.skp");
    let mut seen = 0;
    for i in m.materials() {
        let r = m.material(i).unwrap();
        if r.texture().is_none() || r.colorized() {
            continue;
        }
        let (_, _, average) = attributes(&bytes, r.name());
        assert_eq!(r.color(), color(average), "{}", r.name());
        assert_eq!(r.texture_average(), Some(color(average)), "{}", r.name());
        seen += 1;
    }
    assert!(seen > 0);
}

// ----------------------------------------------------------------- setting

#[test]
fn a_color_set_reaches_the_color_attributes_and_avg_color() {
    for source in HOUSES {
        let m = edited(source, |x| x.set_color(color(NEW)).unwrap());
        let want = (color(NEW), Some(color(NEW)));
        assert_eq!(accessors(&m, WOOD), want, "{source}");
        let bytes = written(&m, Release::LATEST);
        let (_, attrs, average) = attributes(&bytes, WOOD);
        assert_eq!((attrs, average), (rgb(NEW), NEW), "{source}");
        assert_eq!(
            accessors(&Model::parse(&bytes).unwrap(), WOOD),
            want,
            "{source}"
        );
    }
}

#[test]
fn a_color_set_reaches_both_places_of_a_stream_file() {
    for source in HOUSES {
        let m = edited(source, |x| x.set_color(color(NEW)).unwrap());
        let bytes = written(&m, Release::R2017);
        assert_eq!(places(&bytes, WOOD), (Some(NEW), Some(NEW)), "{source}");
        assert_eq!(
            accessors(&Model::parse(&bytes).unwrap(), WOOD),
            (color(NEW), Some(color(NEW))),
            "{source}"
        );
    }
}

/// Setting the color a material reads moves neither place; the value of the
/// second place is a change.
#[test]
fn only_a_change_of_the_color_moves_the_places() {
    for source in HOUSES {
        for (set, want) in [(AVERAGE, (AVERAGE, SECOND)), (SECOND, (SECOND, SECOND))] {
            let m = edited(source, |x| x.set_color(color(set)).unwrap());
            let bytes = written(&m, Release::R2017);
            assert_eq!(
                places(&bytes, WOOD),
                (Some(want.0), Some(want.1)),
                "{source}"
            );
        }
    }
}

#[test]
fn an_average_set_is_the_color_and_the_second_place() {
    for source in HOUSES {
        let m = edited(source, |x| x.set_texture_average(color(NEW)).unwrap());
        let want = (color(NEW), Some(color(NEW)));
        assert_eq!(accessors(&m, WOOD), want, "{source}");

        let bytes = written(&m, Release::LATEST);
        let (_, attrs, average) = attributes(&bytes, WOOD);
        assert_eq!((attrs, average), (rgb(NEW), NEW), "{source}");
        assert_eq!(
            accessors(&Model::parse(&bytes).unwrap(), WOOD),
            want,
            "{source}"
        );

        let bytes = written(&m, Release::R2017);
        assert_eq!(places(&bytes, WOOD), (Some(NEW), Some(NEW)), "{source}");
    }
}

/// The model's setter and the document's editor change the same values.
#[test]
fn set_color_and_set_material_color_write_the_same_attributes() {
    let mut document = Document::parse(&corpus_bytes("2026/house.skp")).unwrap();
    document.set_material_color(WOOD, rgb(NEW), 1.0).unwrap();
    let by_document = document.to_bytes().unwrap();
    let by_model = written(
        &edited("2026/house.skp", |x| x.set_color(color(NEW)).unwrap()),
        Release::LATEST,
    );
    assert_eq!(attributes(&by_document, WOOD), attributes(&by_model, WOOD));
    assert_eq!(
        accessors(&Model::parse(&by_document).unwrap(), WOOD),
        (color(NEW), Some(color(NEW)))
    );
}

/// A color the material already reads changes no color attribute through
/// either editor.
#[test]
fn the_color_the_material_reads_moves_no_attribute_through_either_editor() {
    let bytes = corpus_bytes("2026/house.skp");
    let mut document = Document::parse(&bytes).unwrap();
    document
        .set_material_color(WOOD, rgb(AVERAGE), 1.0)
        .unwrap();
    let by_document = document.to_bytes().unwrap();
    assert_eq!(attributes(&by_document, WOOD), attributes(&bytes, WOOD));
    let by_model = written(
        &edited("2026/house.skp", |x| x.set_color(color(AVERAGE)).unwrap()),
        Release::LATEST,
    );
    assert_eq!(attributes(&by_document, WOOD), attributes(&by_model, WOOD));
}

// ---------------------------------------------------------------- colorized

#[test]
fn a_toggle_to_colorized_takes_the_color_as_the_tint() {
    for source in HOUSES {
        let m = edited(source, |x| x.set_colorized(true).unwrap());
        let bytes = written(&m, Release::LATEST);
        assert_eq!(
            attributes(&bytes, WOOD),
            ("2".to_string(), rgb(AVERAGE), AVERAGE),
            "{source}"
        );
    }
}

/// What the accessors report stays through a toggle on and off again; the
/// second place then holds the color they report.
#[test]
fn a_toggle_and_back_writes_what_the_accessors_report() {
    for source in HOUSES {
        let before = accessors(&file(source), WOOD);
        let mut m = edited(source, |x| x.set_colorized(true).unwrap());
        assert_eq!(accessors(&m, WOOD), before, "{source}");
        let wood = id(&m, WOOD);
        m.material_mut(wood).unwrap().set_colorized(false).unwrap();
        assert_eq!(accessors(&m, WOOD), before, "{source}");

        let bytes = written(&m, Release::LATEST);
        assert_eq!(
            attributes(&bytes, WOOD),
            ("1".to_string(), rgb(AVERAGE), AVERAGE),
            "{source}"
        );
        let bytes = written(&m, Release::R2017);
        assert_eq!(
            places(&bytes, WOOD),
            (Some(AVERAGE), Some(AVERAGE)),
            "{source}"
        );
    }
}

/// A colorized texture's accessors are its color attributes and `avgColor`.
#[test]
fn a_colorized_texture_reads_as_before() {
    let bytes = corpus_bytes("2026/feature-pack.skp");
    let m = file("2026/feature-pack.skp");
    let mut seen = 0;
    for i in m.materials() {
        let r = m.material(i).unwrap();
        if !r.colorized() {
            continue;
        }
        let (_, attrs, average) = attributes(&bytes, r.name());
        let c = r.color();
        assert_eq!([c.r, c.g, c.b], attrs, "{}", r.name());
        assert_eq!(r.texture_average(), Some(color(average)), "{}", r.name());
        seen += 1;
    }
    assert!(seen > 0);
}

// ------------------------------------------------------------- the image

/// The average of a material without a set color is its color too.
#[test]
fn an_average_set_on_a_new_texture_is_its_color() {
    let image = file("2026/house.skp");
    let image = image.material(id(&image, WOOD)).unwrap().texture().unwrap();
    let mut m = Model::new();
    let brick = m
        .add_textured_material("Brick", image.image().to_vec(), [10.0, 10.0])
        .unwrap();
    m.material_mut(brick)
        .unwrap()
        .set_texture_average(color(NEW))
        .unwrap();
    assert_eq!(accessors(&m, "Brick"), (color(NEW), Some(color(NEW))));
}

/// A new image keeps the material's color and clears the average of the
/// old one.
#[test]
fn a_new_image_keeps_the_color() {
    for source in HOUSES {
        let old = file(source);
        let image = old.material(id(&old, WOOD)).unwrap().texture().unwrap();
        // Another image: the bytes of the old one and one more.
        let mut bytes = image.image().to_vec();
        bytes.push(0);
        let m = edited(source, |x| {
            x.set_texture(Some((bytes, image.size()))).unwrap();
        });
        assert_eq!(accessors(&m, WOOD), (color(AVERAGE), None), "{source}");
    }
}

#[test]
fn a_texture_taken_away_leaves_the_color() {
    for source in HOUSES {
        let m = edited(source, |x| x.set_texture(None).unwrap());
        assert_eq!(accessors(&m, WOOD), (color(AVERAGE), None), "{source}");
    }
}

// --------------------------------------------------------------- the alpha

/// The alpha of the color of an uncolorized texture is that of the first
/// place, which both containers hold.
#[test]
fn a_color_alpha_set_is_the_alpha_of_the_first_place() {
    for source in HOUSES {
        let m = edited(source, |x| x.set_color_alpha(136).unwrap());
        let [r, g, b, _] = AVERAGE;
        let held = [r, g, b, 136];
        let want = (color(held), Some(color(held)));
        assert_eq!(accessors(&m, WOOD), want, "{source}");
        let bytes = written(&m, Release::R2017);
        assert_eq!(places(&bytes, WOOD), (Some(held), Some(SECOND)), "{source}");

        let options = WriteOptions::new()
            .release(Release::LATEST)
            .env(WriteEnv::new(1_700_000_000, 7))
            .unchecked();
        let out = m.to_bytes(&options).unwrap();
        assert!(
            out.notes
                .iter()
                .all(|n| n.kind() != NoteKind::MaterialColorAlpha),
            "{source}: {:?}",
            out.notes
        );
        let (_, attrs, average) = attributes(&out.bytes, WOOD);
        assert_eq!((attrs, average), (rgb(SECOND), held), "{source}");
        assert_eq!(
            accessors(&Model::parse(&out.bytes).unwrap(), WOOD),
            want,
            "{source}"
        );
    }
}

/// The one color of a texture that stores no average is written as
/// `avgColor`, alpha and all, so no alpha is lost.
#[test]
fn the_alpha_of_a_color_without_an_average_is_written_and_not_noted() {
    let replaced = edited("2026/house.skp", |x| {
        x.set_color_alpha(136).unwrap();
        x.set_texture(Some((wood_image(), [10.0, 10.0]))).unwrap();
    });
    let mut built = Model::new();
    let brick = built
        .add_textured_material("Brick", wood_image(), [10.0, 10.0])
        .unwrap();
    let mut x = built.material_mut(brick).unwrap();
    x.set_color(color(SET)).unwrap();
    x.set_color_alpha(136).unwrap();
    let [r, g, b, _] = AVERAGE;
    let [sr, sg, sb, _] = SET;
    let mut png = file("2017/png-texture.skp");
    let clear = id(&png, "TextureWithAlpha");
    png.material_mut(clear)
        .unwrap()
        .set_texture(Some((wood_image(), [10.0, 10.0])))
        .unwrap();
    for (m, name, want) in [
        (replaced, WOOD, [r, g, b, 136]),
        (built, "Brick", [sr, sg, sb, 136]),
        (png, "TextureWithAlpha", [112, 112, 112, 136]),
    ] {
        assert_eq!(accessors(&m, name), (color(want), None), "{name}");
        let options = WriteOptions::new()
            .release(Release::LATEST)
            .env(WriteEnv::new(1_700_000_000, 7))
            .unchecked();
        let out = m.to_bytes(&options).unwrap();
        assert!(
            out.notes
                .iter()
                .all(|n| n.kind() != NoteKind::MaterialColorAlpha),
            "{name}: {:?}",
            out.notes
        );
        assert_eq!(
            accessors(&Model::parse(&out.bytes).unwrap(), name).0,
            color(want),
            "{name}"
        );
    }
}

// ----------------------------------------- an average the model does not hold

const GREY: [u8; 4] = [128, 128, 128, 255];
const SET: [u8; 4] = [9, 8, 7, 255];

/// The image of `[Wood Floor Light]`.
fn wood_image() -> Vec<u8> {
    let m = file("2026/house.skp");
    let r = m.material(id(&m, WOOD)).unwrap();
    r.texture().unwrap().image().to_vec()
}

/// A write of `m` holds `color` as the color of `name` and in the average's
/// place, in both containers, while `m` itself holds no average.
#[track_caller]
fn writes_the_color_as_the_average(m: &Model, name: &str, want: [u8; 4], what: &str) {
    assert_eq!(accessors(m, name), (color(want), None), "{what}");

    let (_, attrs, average) = attributes(&written(m, Release::R2027), name);
    assert_eq!((attrs, average), (rgb(want), want), "{what}: 2027");

    let bytes = written(m, Release::R2017);
    assert_eq!(
        places(&bytes, name),
        (Some(want), Some(want)),
        "{what}: 2017"
    );
}

/// A new textured material with its color set.
#[test]
fn a_new_texture_writes_its_color_as_the_average() {
    let mut m = Model::new();
    let brick = m
        .add_textured_material("Brick", wood_image(), [10.0, 10.0])
        .unwrap();
    m.material_mut(brick)
        .unwrap()
        .set_color(color(SET))
        .unwrap();
    writes_the_color_as_the_average(&m, "Brick", SET, "set_color");
}

#[test]
fn a_solid_material_given_an_image_writes_its_color_as_the_average() {
    let mut m = Model::new();
    let paint = m.add_material("Paint", color(SET)).unwrap();
    m.material_mut(paint)
        .unwrap()
        .set_texture(Some((wood_image(), [10.0, 10.0])))
        .unwrap();
    writes_the_color_as_the_average(&m, "Paint", SET, "solid to textured");
}

#[test]
fn a_read_texture_given_a_new_image_writes_its_color_as_the_average() {
    for source in HOUSES {
        let old = file(source);
        let image = old.material(id(&old, WOOD)).unwrap().texture().unwrap();
        // Another image: the bytes of the old one and one more.
        let mut bytes = image.image().to_vec();
        bytes.push(0);
        let m = edited(source, |x| {
            x.set_texture(Some((bytes, image.size()))).unwrap();
        });
        writes_the_color_as_the_average(&m, WOOD, AVERAGE, source);
    }
}

/// With neither a color nor an average, the writers have only their default.
#[test]
fn a_new_texture_with_no_color_set_writes_grey() {
    let mut m = Model::new();
    m.add_textured_material("Brick", wood_image(), [10.0, 10.0])
        .unwrap();
    assert_eq!(accessors(&m, "Brick").1, None);
    let (_, attrs, average) = attributes(&written(&m, Release::R2027), "Brick");
    assert_eq!((attrs, average), (rgb(GREY), GREY));
    let (first, _) = places(&written(&m, Release::R2017), "Brick");
    assert_eq!(first, Some(GREY));
}

// ------------------------------- a colorized texture with no color of its own

/// `2026/feature-pack.skp` with the color attributes taken off the document
/// of `*1`, a colorized texture whose `avgColor` is 192,192,192.
fn colorized_without_color_attributes() -> Model {
    let mut d = ArchiveDocument::open(&corpus_bytes("2026/feature-pack.skp")).unwrap();
    let (name, mut xml) = d
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with("materials/") && n.ends_with("/material.xml"))
        .map(|n| {
            let xml = String::from_utf8(d.entry(n).unwrap().to_vec()).unwrap();
            (n.to_string(), xml)
        })
        .find(|(_, xml)| xml.contains("name=\"*1\""))
        .expect("the material");
    assert!(xml.contains("type=\"2\""), "{xml}");
    for attribute in [
        " colorRed=\"204\"",
        " colorGreen=\"165\"",
        " colorBlue=\"165\"",
    ] {
        assert!(xml.contains(attribute), "{xml}");
        xml = xml.replace(attribute, "");
    }
    d.set_entry(&name, xml.into_bytes());
    Model::parse(&d.write().unwrap()).unwrap()
}

/// Toggled off, the average is the color; the toggle on again keeps what
/// the accessors report then.
#[test]
fn a_toggle_of_a_colorized_texture_without_a_tint_takes_its_average() {
    const AVG: [u8; 4] = [192, 192, 192, 255];
    let mut m = colorized_without_color_attributes();
    assert_eq!(
        accessors(&m, "*1"),
        (color(GREY), Some(color(AVG))),
        "the source"
    );
    let tint = id(&m, "*1");

    // Without the tint, the texture's color is its average.
    let held = (color(AVG), Some(color(AVG)));
    for (colorized, kind) in [(false, "1"), (true, "2")] {
        m.material_mut(tint)
            .unwrap()
            .set_colorized(colorized)
            .unwrap();
        assert_eq!(accessors(&m, "*1"), held, "colorized {colorized}");
        assert_eq!(
            attributes(&written(&m, Release::LATEST), "*1"),
            (kind.to_string(), rgb(AVG), AVG),
            "colorized {colorized}"
        );
    }
}

// --------------------------------------------------------------- the notes

/// What a stream file holds for a textured material without its image is
/// the material's color.
#[test]
fn the_note_on_a_texture_without_its_image_names_the_color() {
    let mut raw = file("2017/house.skp").as_raw().clone();
    for material in &mut raw.materials {
        if let Material::Textured {
            name, image_bytes, ..
        } = material
        {
            if name == WOOD {
                *image_bytes = None;
            }
        }
    }
    let options = WriteOptions::new()
        .release(Release::R2017)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    let out = Model::from_raw(raw).to_bytes(&options).unwrap();
    let back = Model::parse(&out.bytes).unwrap();
    assert_eq!(accessors(&back, WOOD), (color(AVERAGE), None));
    let notes: Vec<_> = out
        .notes
        .iter()
        .filter(|n| n.kind() == NoteKind::MaterialWithoutImage)
        .map(|n| n.message().to_string())
        .collect();
    assert_eq!(
        notes,
        [format!(
            "material {WOOD:?} has no image and is written as its color"
        )]
    );
}
