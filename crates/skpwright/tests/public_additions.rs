//! `dashed_guid` and `short_guid`, `MaterialRef::is_image_material`, and
//! the second color of a texture (`MaterialRef::texture_second_color`,
//! `MaterialMut::set_texture_second_color`).

use std::path::Path;
use std::time::{Duration, Instant};

use skpwright::*;

fn corpus(name: &str) -> Model {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(name);
    Model::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
}

// The GUID forms. Each pair is the sixteen bytes a file of `corpus/2017`
// stores, at the offset given, and the text SketchUp Make 2017 reports for
// them (`corpus/truth/2017`).

/// File, offset, stored bytes, the dashed form of a model or a definition.
const DASHED: [(&str, usize, &str, &str); 6] = [
    (
        "box-group",
        56,
        "5f2bbe7a60fb4f1fa44fab398b487a39",
        "7abe2b5f-fb60-1f4f-a44f-ab398b487a39",
    ),
    (
        "box-group",
        11321,
        "9e7f5cd5a27b48ce9c05c7fdc0e59f9d",
        "d55c7f9e-7ba2-ce48-9c05-c7fdc0e59f9d",
    ),
    (
        "box-group",
        63204,
        "7ebdf3560d8345fbace7b80f051d440e",
        "56f3bd7e-830d-fb45-ace7-b80f051d440e",
    ),
    (
        "house",
        56,
        "86fc67a1ec1546e8af019ffbcbada203",
        "a167fc86-15ec-e846-af01-9ffbcbada203",
    ),
    (
        "nested-component",
        11540,
        "72c323d0255846cb865cf31454092a13",
        "d023c372-5825-cb46-865c-f31454092a13",
    ),
    (
        "image",
        12479,
        "ca2fc00ddadf4bd1b1b87665bab3c8f2",
        "0dc02fca-dfda-d14b-b1b8-7665bab3c8f2",
    ),
];

/// The same for the 22-character form of a group or an instance.
const SHORT: [(&str, usize, &str, &str); 6] = [
    (
        "box-group",
        75351,
        "3039d6b8e32a4aea9f1b34bca200f4af",
        "2urZamAkFgIfyRDBoY0FIl",
    ),
    (
        "group",
        75040,
        "406048aa672f4200b1fe932248b9f700",
        "2gI610BsS0Gh7_ao98kVS0",
    ),
    (
        "box-component-two-instances",
        77205,
        "5c710d5cbc1848a39c3501226704f531",
        "1S3N5S6BoZI9mr0I9d1FKn",
    ),
    (
        "box-component-two-instances",
        77348,
        "fdc2b7378ea345e69faf331e18eef84e",
        "0tjyBzeuxcHP_lCnuOxlXE",
    ),
    (
        "nested-component",
        77254,
        "64bdbc1e3c7b49828a316620c9cd28f7",
        "0UlBraUpo2IOenPY39pIZt",
    ),
    (
        "component-glued",
        79110,
        "8320e3abb78440fb88088be1812bdda6",
        "2huo23XBVxG8W8Y_61Azsc",
    ),
];

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// The pairs are of the bytes the files hold.
#[track_caller]
fn stored(file: &str, offset: usize, hex: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/2017")
        .join(format!("{file}.skp"));
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(
        bytes[offset..offset + 16],
        unhex(hex)[..],
        "{file} {offset}"
    );
}

#[test]
fn the_dashed_form_is_what_sketchup_prints() {
    for (file, offset, hex, printed) in DASHED {
        stored(file, offset, hex);
        assert_eq!(dashed_guid(hex).as_deref(), Some(printed), "{file}");
        let upper = hex.to_ascii_uppercase();
        assert_eq!(dashed_guid(&upper).as_deref(), Some(printed), "{upper}");
    }
}

#[test]
fn the_short_form_is_what_sketchup_prints() {
    for (file, offset, hex, printed) in SHORT {
        stored(file, offset, hex);
        assert_eq!(short_guid(hex).as_deref(), Some(printed), "{file}");
        let upper = hex.to_ascii_uppercase();
        assert_eq!(short_guid(&upper).as_deref(), Some(printed), "{upper}");
    }
}

#[test]
fn the_getters_give_what_the_forms_take() {
    let model = corpus("2017/box-group.skp");
    assert_eq!(
        model.guid().and_then(dashed_guid).as_deref(),
        Some("7abe2b5f-fb60-1f4f-a44f-ab398b487a39")
    );
    let instance = model.instances(Entities::Root).next().unwrap();
    let guid = model.instance(instance).unwrap().guid();
    assert_eq!(short_guid(guid).as_deref(), Some("2urZamAkFgIfyRDBoY0FIl"));
}

#[test]
fn what_is_no_guid_has_neither_form() {
    let good = "7ebdf3560d8345fbace7b80f051d440e";
    let mut bad: Vec<String> = vec![
        String::new(),
        good[..31].into(),
        format!("{good}0"),
        format!("{good} "),
        format!(" {}", &good[..31]),
        format!("g{}", &good[..31]),
        // A sign that a number parser takes.
        format!("+{}", &good[..31]),
        // The dashed form itself.
        "56f3bd7e-830d-fb45-ace7-b80f051d440e".into(),
        // 32 bytes, fewer characters.
        "\u{e9}".repeat(16),
        format!("{}\u{e9}", &good[..30]),
    ];
    bad.push("0".repeat(64));
    for text in &bad {
        assert_eq!(dashed_guid(text), None, "{text:?}");
        assert_eq!(short_guid(text), None, "{text:?}");
    }
}

// `is_image_material`.

fn png() -> Vec<u8> {
    let model = corpus("2017/png-texture.skp");
    let found = model
        .materials()
        .find_map(|id| {
            let image = model.material(id)?.texture()?.image();
            image.starts_with(b"\x89PNG").then(|| image.to_vec())
        })
        .expect("a PNG texture");
    found
}

fn is_image(m: &Model, id: MaterialId) -> bool {
    m.material(id).unwrap().is_image_material()
}

fn square(m: &mut Model, within: Entities, x: f64) -> FaceId {
    let corners = [
        [x, 0.0, 0.0],
        [x + 10.0, 0.0, 0.0],
        [x + 10.0, 10.0, 0.0],
        [x, 10.0, 0.0],
    ];
    m.add_face(within, &corners, &[]).expect("a face")
}

/// The materials SketchUp Make 2017 lists for a file are those of no image
/// (`corpus/truth/2017`).
#[test]
fn the_materials_of_no_image_are_those_sketchup_lists() {
    let house = [
        "Material14",
        "[Translucent Glass Tinted]",
        "Material15",
        "Material13",
        "[Wood Floor Light]",
        "[Carpet Loop Pattern]",
        "[Wallpaper Dog Bone]",
        "[Wood Floor Light]1",
        "birch",
    ];
    let mut plus = house.to_vec();
    plus.push("Material1");
    for (file, listed) in [
        ("2017/image.skp", vec!["Default"]),
        ("2026/image.skp", vec!["Default"]),
        ("2017/house.skp", house.to_vec()),
        ("2017/house-plus.skp", plus),
    ] {
        let model = corpus(file);
        // A stored `*<n>` is shown as `Material<n>`.
        let shown = |name: &str| match name.strip_prefix('*') {
            Some(n) => format!("Material{n}"),
            None => name.to_string(),
        };
        let mut held: Vec<String> = model
            .materials()
            .filter(|&id| !is_image(&model, id))
            .map(|id| shown(model.material(id).unwrap().name()))
            .collect();
        held.sort();
        let mut listed: Vec<String> = listed.into_iter().map(String::from).collect();
        listed.sort();
        assert_eq!(held, listed, "{file}");
        if file.ends_with("image.skp") || file.ends_with("house-plus.skp") {
            assert!(
                model.materials().any(|id| is_image(&model, id)),
                "{file} places an image"
            );
        }
    }
}

/// The material of the image just placed: the one on its definition's face.
fn placed(m: &mut Model, within: Entities) -> (DefinitionId, FaceId, MaterialId) {
    let image = png();
    let (definition, _) = m
        .add_image(
            within,
            image,
            [10.0, 10.0],
            Transform::translation([0.0; 3]),
        )
        .unwrap();
    let face = m.faces(Entities::Definition(definition)).next().unwrap();
    let material = m.face(face).unwrap().front_material().unwrap();
    (definition, face, material)
}

#[test]
fn a_placed_images_material_is_an_image_material() {
    let mut m = Model::new();
    let unused = m.add_material("unused", Color::new(1, 2, 3, 255)).unwrap();
    let on_root = m.add_material("root", Color::new(4, 5, 6, 255)).unwrap();
    let on_group = m.add_material("group", Color::new(7, 8, 9, 255)).unwrap();
    let textured = m.add_textured_material("wall", png(), [5.0, 5.0]).unwrap();
    let face = square(&mut m, Entities::Root, 100.0);
    m.face_mut(face)
        .unwrap()
        .set_front_material(Some(on_root))
        .unwrap();
    let (group, _) = m
        .add_group(Entities::Root, "", Transform::translation([0.0; 3]))
        .unwrap();
    let face = square(&mut m, Entities::Definition(group), 0.0);
    m.face_mut(face)
        .unwrap()
        .set_front_material(Some(on_group))
        .unwrap();
    m.face_mut(face)
        .unwrap()
        .set_back_material(Some(textured))
        .unwrap();
    for id in [unused, on_root, on_group, textured] {
        assert!(!is_image(&m, id));
    }

    let (_, _, image) = placed(&mut m, Entities::Root);
    assert!(is_image(&m, image));
    // An image placed inside a group counts as well.
    let (_, _, nested) = placed(&mut m, Entities::Definition(group));
    assert!(is_image(&m, nested));
    for id in [unused, on_root, on_group, textured] {
        assert!(!is_image(&m, id));
    }
}

/// Either side of a face of the image's definition, and whatever else the
/// material is on; the answer follows an edit.
#[test]
fn either_side_of_an_images_face_makes_an_image_material() {
    let mut m = Model::new();
    let other = m.add_material("other", Color::new(1, 2, 3, 255)).unwrap();
    let (_, face, image) = placed(&mut m, Entities::Root);
    assert!(is_image(&m, image));
    assert!(!is_image(&m, other));

    m.face_mut(face)
        .unwrap()
        .set_back_material(Some(other))
        .unwrap();
    assert!(is_image(&m, other), "on the back only");
    assert!(is_image(&m, image), "on the front only");

    m.face_mut(face)
        .unwrap()
        .set_front_material(Some(other))
        .unwrap();
    assert!(!is_image(&m, image), "on no face now");

    let root = square(&mut m, Entities::Root, 100.0);
    m.face_mut(root)
        .unwrap()
        .set_front_material(Some(other))
        .unwrap();
    assert!(
        is_image(&m, other),
        "on an image and on the model's own face"
    );
}

/// The larger input is this many times the smaller; a linear pass costs
/// about that many times more, a quadratic one the square of it.
const TIMES: usize = 8;
const MOST: f64 = 24.0;

/// As `growth.rs`: the ratio of the least cost of each size.
#[track_caller]
fn assert_near_linear(small: &Model, large: &Model) {
    let cost = |m: &Model| {
        // A clone, so that nothing the model keeps is left from a run before.
        let m = m.clone();
        let start = Instant::now();
        let found = m.materials().filter(|&id| is_image(&m, id)).count();
        std::hint::black_box(found);
        start.elapsed()
    };
    let mut least = [Duration::MAX; 2];
    let mut ratio = f64::INFINITY;
    for done in 1..=25 {
        least[0] = least[0].min(cost(small));
        least[1] = least[1].min(cost(large));
        ratio = least[1].as_secs_f64() / least[0].as_secs_f64().max(1e-9);
        if done >= 5 && ratio < MOST {
            break;
        }
    }
    assert!(
        ratio < MOST,
        "{:?}, {TIMES} times it {:?}: {ratio:.1}",
        least[0],
        least[1]
    );
}

/// Asking every material in turn of a model with many images, so with as
/// many materials as image definitions. (No public call adds a face to an
/// image's definition.)
#[test]
fn asking_every_material_is_not_quadratic() {
    let make = |n: usize| {
        let mut m = Model::new();
        for _ in 0..n {
            placed(&mut m, Entities::Root);
        }
        m
    };
    assert_near_linear(&make(250), &make(250 * TIMES));
}

// The second color of a texture that is not colorized. `[Wood Floor Light]`
// of `house.skp` holds 203,176,126 as its average and 204,176,127 beside
// it, in both containers (spec §8.1, §16.6).

const WOOD: &str = "[Wood Floor Light]";

fn color(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::new(r, g, b, a)
}

fn named(m: &Model, name: &str) -> MaterialId {
    m.materials()
        .find(|&i| m.material(i).unwrap().name() == name)
        .unwrap_or_else(|| panic!("no material {name}"))
}

/// The color, the average and the second color of a material.
fn colors(m: &Model, id: MaterialId) -> (Color, Option<Color>, Option<Color>) {
    let r = m.material(id).unwrap();
    (r.color(), r.texture_average(), r.texture_second_color())
}

fn set_second(m: &mut Model, id: MaterialId, to: Color) -> Result<(), Error> {
    m.material_mut(id).unwrap().set_texture_second_color(to)
}

fn reread(m: &Model, release: Release) -> Model {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    let bytes = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .bytes;
    Model::parse(&bytes).unwrap()
}

#[test]
fn the_second_color_of_a_file_is_read() {
    for file in ["2017/house.skp", "2026/house.skp"] {
        let m = corpus(file);
        let average = color(203, 176, 126, 255);
        assert_eq!(
            colors(&m, named(&m, WOOD)),
            (average, Some(average), Some(color(204, 176, 127, 255))),
            "{file}"
        );
    }
}

#[test]
fn a_solid_and_a_colorized_material_have_no_second_color() {
    let mut m = Model::new();
    let solid = m.add_material("solid", color(1, 2, 3, 255)).unwrap();
    let tinted = m
        .add_textured_material("tinted", png(), [5.0, 5.0])
        .unwrap();
    m.material_mut(tinted).unwrap().set_colorized(true).unwrap();
    for id in [solid, tinted] {
        let before = colors(&m, id);
        assert_eq!(before.2, None);
        let e = set_second(&mut m, id, color(9, 8, 7, 6)).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidInput, "{e}");
        assert_eq!(colors(&m, id), before);
    }
}

#[test]
fn a_new_texture_has_no_second_color_until_one_is_set() {
    let mut m = Model::new();
    let id = m.add_textured_material("wall", png(), [5.0, 5.0]).unwrap();
    assert_eq!(colors(&m, id).2, None);
    set_second(&mut m, id, color(10, 20, 30, 40)).unwrap();
    // With no average stored it is the material's color.
    assert_eq!(
        colors(&m, id),
        (color(10, 20, 30, 40), None, Some(color(10, 20, 30, 40)))
    );
}

/// The setter writes all four channels of the second color and nothing else.
#[test]
fn setting_the_second_color_leaves_color_and_average() {
    for file in ["2017/house.skp", "2026/house.skp"] {
        let mut m = corpus(file);
        let id = named(&m, WOOD);
        let average = color(203, 176, 126, 255);
        set_second(&mut m, id, color(10, 20, 30, 40)).unwrap();
        assert_eq!(
            colors(&m, id),
            (average, Some(average), Some(color(10, 20, 30, 40))),
            "{file}"
        );
    }
}

/// The order a rebuild makes its calls in: `set_color`,
/// `set_texture_average`, then the second color.
#[test]
fn a_second_color_set_after_the_others_stays() {
    let mut m = Model::new();
    let id = m.add_textured_material("wall", png(), [5.0, 5.0]).unwrap();
    let average = color(50, 60, 70, 255);
    m.material_mut(id)
        .unwrap()
        .set_color(color(1, 2, 3, 255))
        .unwrap();
    m.material_mut(id)
        .unwrap()
        .set_texture_average(average)
        .unwrap();
    let second = color(51, 61, 71, 200);
    set_second(&mut m, id, second).unwrap();
    assert_eq!(colors(&m, id), (average, Some(average), Some(second)));

    // A stream file holds four channels.
    let back = reread(&m, Release::R2017);
    assert_eq!(
        colors(&back, named(&back, "wall")),
        (average, Some(average), Some(second))
    );
    // A 2021+ file holds red, green and blue.
    let back = reread(&m, Release::R2026);
    assert_eq!(
        colors(&back, named(&back, "wall")),
        (average, Some(average), Some(color(51, 61, 71, 255)))
    );

    // Set again after `set_color` alone, it is as set again.
    m.material_mut(id)
        .unwrap()
        .set_color(color(90, 91, 92, 255))
        .unwrap();
    set_second(&mut m, id, second).unwrap();
    let new = color(90, 91, 92, 255);
    assert_eq!(colors(&m, id), (new, Some(new), Some(second)));
}
