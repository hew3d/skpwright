//! The text of a handle: `Display` and `FromStr` of every handle type, of
//! `EntityId`, `Entities` and `OwnerId`.
//!
//! `<kind>:<n>` for a kind of the whole model, `<kind>:<container>/<n>` for
//! one that lives in a container, the container being `root` or the number
//! of the definition.

use std::fmt::{Debug, Display};
use std::str::FromStr;

use skpwright::*;

/// Every handle type whose number is one across the model, by the word of
/// its text.
macro_rules! model_wide {
    ($each:ident) => {
        $each!(MaterialId, "material");
        $each!(LayerId, "layer");
        $each!(LayerFolderId, "layer_folder");
        $each!(DefinitionId, "definition");
        $each!(GuideId, "guide");
        $each!(TextId, "text");
        $each!(DimensionId, "dimension");
        $each!(RadialDimensionId, "radial_dimension");
        $each!(SceneId, "scene");
        $each!(StyleId, "style");
        $each!(FontId, "font");
        $each!(WatermarkId, "watermark");
        $each!(ClassificationId, "classification");
        $each!(HatchPatternId, "hatch_pattern");
        $each!(EnvironmentId, "environment");
        $each!(SnapId, "snap");
        $each!(ProcedureId, "procedure");
        $each!(InstanceId, "instance");
        $each!(ImageId, "image");
    };
}

/// Every handle type that names its container.
macro_rules! contained {
    ($each:ident) => {
        $each!(VertexId, "vertex");
        $each!(EdgeId, "edge");
        $each!(FaceId, "face");
        $each!(CurveId, "curve");
        $each!(SectionPlaneId, "section_plane");
        $each!(GuidePointId, "guide_point");
        $each!(PolylineId, "polyline");
    };
}

/// `text` parses, prints as itself and parses again to an equal value.
#[track_caller]
fn round_trip<T>(text: &str) -> T
where
    T: FromStr<Err = Error> + Display + PartialEq + Debug,
{
    let value: T = match text.parse() {
        Ok(v) => v,
        Err(e) => panic!("{text:?} does not parse: {e}"),
    };
    assert_eq!(value.to_string(), text);
    assert_eq!(value.to_string().parse::<T>().unwrap(), value);
    value
}

#[track_caller]
fn invalid<T>(text: &str)
where
    T: FromStr<Err = Error> + Debug,
{
    match text.parse::<T>() {
        Ok(v) => panic!("{text:?} parsed as {v:?}"),
        Err(e) => assert_eq!(e.kind(), ErrorKind::InvalidInput, "{text:?}: {e}"),
    }
}

/// Texts that are wrong for any handle of the word `kind`.
fn malformed(kind: &str) -> Vec<String> {
    let mut out: Vec<String> = ["", ":", ":3", "3", "nonsense", "nonsense:3", "root/3"]
        .map(String::from)
        .into();
    let upper = kind.to_uppercase();
    out.extend([
        kind.to_string(),
        format!("{kind}:"),
        format!("{upper}:3"),
        format!("{upper}:root/3"),
        format!("{kind}s:3"),
        format!("x{kind}:3"),
    ]);
    out
}

/// Number texts that are no number of a handle.
const BAD_NUMBERS: [&str; 11] = [
    "",
    "+3",
    "-3",
    "3x",
    "3 ",
    " 3",
    "3.0",
    "0x3",
    "4294967296",
    "99999999999999999999999",
    "\u{663}",
];

fn bad_model_wide(kind: &str) -> Vec<String> {
    let mut out = malformed(kind);
    out.extend(BAD_NUMBERS.map(|n| format!("{kind}:{n}")));
    out.extend([
        format!(" {kind}:3"),
        format!("{kind} :3"),
        format!("{kind}::3"),
        format!("{kind}/3"),
        format!("{kind}:3:"),
        format!("{kind}:3/"),
        format!("{kind}:3/4"),
        // The form of a kind that lives in a container.
        format!("{kind}:root/3"),
        format!("{kind}:1/3"),
        // Another handle's text.
        "vertex:root/3".to_string(),
        if kind == "material" {
            "layer:3".into()
        } else {
            "material:3".into()
        },
    ]);
    out
}

fn bad_contained(kind: &str) -> Vec<String> {
    let mut out = malformed(kind);
    for n in BAD_NUMBERS {
        out.push(format!("{kind}:root/{n}"));
        out.push(format!("{kind}:1/{n}"));
        if !n.is_empty() {
            out.push(format!("{kind}:{n}/1"));
        }
    }
    out.extend([
        // The form of a kind of the whole model.
        format!("{kind}:3"),
        format!("{kind}:root"),
        format!("{kind}:/3"),
        format!("{kind}:Root/3"),
        format!("{kind}: root/3"),
        format!(" {kind}:root/3"),
        format!("{kind}::root/3"),
        format!("{kind}:root3"),
        format!("{kind}:root//3"),
        format!("{kind}:root/3/"),
        format!("{kind}:root/3/4"),
        format!("{kind}:definition:1/3"),
        format!("{kind}:model/3"),
        "material:3".to_string(),
        if kind == "face" {
            "edge:root/3".into()
        } else {
            "face:root/3".into()
        },
    ]);
    out
}

#[test]
fn a_handle_of_the_whole_model_prints_and_parses() {
    macro_rules! each {
        ($t:ty, $kind:literal) => {
            for n in [0u32, 7, 42, u32::MAX] {
                round_trip::<$t>(&format!("{}:{n}", $kind));
            }
            assert_ne!(
                round_trip::<$t>(concat!($kind, ":7")),
                round_trip::<$t>(concat!($kind, ":8"))
            );
        };
    }
    model_wide!(each);
}

#[test]
fn a_handle_in_a_container_prints_and_parses() {
    macro_rules! each {
        ($t:ty, $kind:literal) => {
            for text in ["root/0", "root/12", "0/0", "4/3", "12/4294967295"] {
                round_trip::<$t>(&format!("{}:{text}", $kind));
            }
            let held: Vec<$t> = ["root/1", "0/1", "1/1", "root/2"]
                .iter()
                .map(|x| round_trip(&format!("{}:{x}", $kind)))
                .collect();
            for (i, a) in held.iter().enumerate() {
                for b in &held[i + 1..] {
                    assert_ne!(a, b);
                }
            }
        };
    }
    contained!(each);
}

#[test]
fn a_malformed_handle_is_invalid_input() {
    macro_rules! whole {
        ($t:ty, $kind:literal) => {
            for text in bad_model_wide($kind) {
                invalid::<$t>(&text);
            }
        };
    }
    model_wide!(whole);
    macro_rules! within {
        ($t:ty, $kind:literal) => {
            for text in bad_contained($kind) {
                invalid::<$t>(&text);
            }
        };
    }
    contained!(within);
}

/// The word of each variant of `EntityId`, with a text of it.
const ENTITY_IDS: [(&str, &str); 13] = [
    ("Vertex", "vertex:root/1"),
    ("Edge", "edge:root/12"),
    ("Face", "face:4/3"),
    ("Curve", "curve:0/2"),
    ("Instance", "instance:5"),
    ("Image", "image:6"),
    ("SectionPlane", "section_plane:root/0"),
    ("GuidePoint", "guide_point:2/9"),
    ("Polyline", "polyline:root/4"),
    ("Guide", "guide:8"),
    ("Text", "text:9"),
    ("Dimension", "dimension:10"),
    ("RadialDimension", "radial_dimension:11"),
];

/// Every variant of `OwnerId`, by its name, with a value and its text.
fn owners() -> Vec<(&'static str, OwnerId, String)> {
    let mut out: Vec<(&'static str, OwnerId, String)> = Vec::new();
    macro_rules! held {
        ($($name:ident: $text:literal),+ $(,)?) => {$(
            out.push((
                stringify!($name),
                OwnerId::$name($text.parse().unwrap()),
                $text.to_string(),
            ));
        )+};
    }
    held!(
        Definition: "definition:3",
        Material: "material:7",
        Layer: "layer:2",
        Face: "face:4/3",
        Vertex: "vertex:root/1",
        Edge: "edge:root/12",
        Curve: "curve:0/2",
        Instance: "instance:5",
        Image: "image:6",
        SectionPlane: "section_plane:root/0",
        GuidePoint: "guide_point:2/9",
        Polyline: "polyline:root/4",
        Guide: "guide:8",
        Text: "text:9",
        Dimension: "dimension:10",
        RadialDimension: "radial_dimension:11",
    );
    // A variant that holds a handle of no entity, or of another owner than
    // the handle's own: its name, then the number.
    macro_rules! named {
        ($($name:ident($of:literal): $text:literal),+ $(,)?) => {$(
            out.push((
                stringify!($name),
                OwnerId::$name($of.parse().unwrap()),
                $text.to_string(),
            ));
        )+};
    }
    named!(
        Scene("scene:3"): "scene:3",
        SceneRendering("scene:3"): "scene_rendering:3",
        SceneShadowInfo("scene:3"): "scene_shadow_info:3",
        SceneAxes("scene:3"): "scene_axes:3",
        LayerFolder("layer_folder:1"): "layer_folder:1",
        HatchPattern("hatch_pattern:2"): "hatch_pattern:2",
        Style("style:5"): "style:5",
    );
    out.push(("LineStyle", OwnerId::LineStyle(4), "line_style:4".into()));
    out.push(("LineStyle", OwnerId::LineStyle(0), "line_style:0".into()));
    macro_rules! unit {
        ($($name:ident: $text:literal),+ $(,)?) => {$(
            out.push((stringify!($name), OwnerId::$name, $text.to_string()));
        )+};
    }
    unit!(
        Model: "model",
        RenderingOptions: "rendering_options",
        CurrentStyle: "current_style",
        Axes: "axes",
        ShadowInfo: "shadow_info",
        Materials: "materials",
        Layers: "layers",
        Definitions: "definitions",
        Scenes: "scenes",
        Styles: "styles",
        LineStyles: "line_styles",
        HatchPatterns: "hatch_patterns",
        Environments: "environments",
    );
    out
}

/// The variants of an enum of `handles.rs`, as the source lists them: the
/// enums are non-exhaustive, so no `match` here can be checked for them.
fn variants(name: &str) -> Vec<String> {
    let source = include_str!("../src/handles.rs");
    let start = source
        .find(&format!("pub enum {name} {{"))
        .unwrap_or_else(|| panic!("no enum {name}"));
    let body = &source[start..];
    let body = &body[..body.find("\n}").expect("the end of the enum")];
    body.lines()
        .skip(1)
        .map(str::trim)
        .filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|l| l.chars().take_while(char::is_ascii_alphanumeric).collect())
        .collect()
}

#[track_caller]
fn same_names(enumeration: &str, tested: impl Iterator<Item = &'static str>) {
    let mut tested: Vec<String> = tested.map(String::from).collect();
    tested.sort();
    tested.dedup();
    let mut held = variants(enumeration);
    held.sort();
    assert_eq!(tested, held, "the variants of {enumeration}");
}

#[test]
fn every_handle_type_is_covered() {
    let mut covered = Vec::new();
    macro_rules! each {
        ($t:ident, $kind:literal) => {
            covered.push(stringify!($t));
        };
    }
    model_wide!(each);
    contained!(each);
    covered.sort_unstable();
    let source = include_str!("../src/handles.rs");
    let mut held: Vec<&str> = source
        .lines()
        .filter_map(|l| l.strip_prefix("pub struct "))
        .filter_map(|l| l.split(['(', ' ', '{']).next())
        .filter(|n| n.ends_with("Id"))
        .collect();
    held.sort_unstable();
    assert_eq!(covered, held);
}

#[test]
fn every_owner_prints_and_parses() {
    let owners = owners();
    same_names("OwnerId", owners.iter().map(|x| x.0));
    for (name, owner, text) in &owners {
        assert_eq!(&owner.to_string(), text, "{name}");
        assert_eq!(text.parse::<OwnerId>().unwrap(), *owner, "{text}");
    }
}

#[test]
fn an_entity_id_prints_as_the_handle_it_holds() {
    same_names("EntityId", ENTITY_IDS.iter().map(|x| x.0));
    for (name, text) in ENTITY_IDS {
        let id: EntityId = round_trip(text);
        assert!(format!("{id:?}").starts_with(&format!("{name}(")), "{id:?}");
        // As an owner it is the same text.
        assert_eq!(OwnerId::from(id).to_string(), text);
        assert_eq!(text.parse::<OwnerId>().unwrap(), OwnerId::from(id));
    }
    assert_eq!(
        round_trip::<EntityId>("face:4/3"),
        EntityId::from("face:4/3".parse::<FaceId>().unwrap())
    );
}

/// The model's own entities are `root`; a definition's print as the
/// definition.
#[test]
fn entities_print_as_root_or_the_definition() {
    same_names("Entities", ["Root", "Definition"].into_iter());
    assert_eq!(round_trip::<Entities>("root"), Entities::Root);
    assert_eq!(Entities::Root.to_string(), "root");
    let held: Entities = round_trip("definition:3");
    assert_eq!(held, Entities::Definition("definition:3".parse().unwrap()));
}

#[test]
fn a_malformed_entity_id_is_invalid_input() {
    let mut texts: Vec<String> = [
        "",
        "model",
        "materials",
        "material:3",
        "layer:3",
        "definition:3",
        "scene:3",
        "font:3",
        "face",
        "face:3",
        "face:root/",
        "face:root/+3",
        "face:root/3x",
        "instance:root/3",
        "instance:+3",
        "instance:4294967296",
        "image:3 ",
        "entity:3",
    ]
    .map(String::from)
    .into();
    texts.push("face:4294967296/1".into());
    for text in texts {
        invalid::<EntityId>(&text);
    }
}

#[test]
fn a_malformed_entities_is_invalid_input() {
    for text in [
        "",
        "3",
        "model",
        "definitions",
        "material:3",
        "instance:3",
        "Root",
        "ROOT",
        " root",
        "root ",
        "root:",
        "root:0",
        "root/3",
        "definition:3 ",
        "definition",
        "definition:",
        "definition:+3",
        "definition:root",
        "definition:root/3",
        "definition:3/4",
        "definition:3x",
        "definition:4294967296",
    ] {
        invalid::<Entities>(text);
    }
}

#[test]
fn a_malformed_owner_is_invalid_input() {
    let mut texts: Vec<String> = [
        "",
        ":",
        "3",
        "Model",
        "MODEL",
        "model ",
        " model",
        "model:",
        "model:0",
        "materials:1",
        "axes:0",
        "rendering_options:1",
        "renderingoptions",
        "scene_rendering",
        "scene_rendering:",
        "scene_rendering:+3",
        "scene_rendering:-3",
        "scene_rendering:3x",
        "scene_rendering:root/3",
        "scene_rendering:4294967296",
        "scene_axes:",
        "scene_shadow_info",
        "line_style",
        "line_style:",
        "line_style:+4",
        "line_style:-4",
        "line_style:4x",
        "line_style:root/4",
        "line_style:99999999999999999999999",
        "material",
        "material:",
        "material:+7",
        "material:7 ",
        "material:root/7",
        "face:3",
        "face:root/3/4",
        "layer_folder",
        "hatch_pattern:3/1",
        // Handle kinds that own no dictionaries.
        "font:1",
        "watermark:1",
        "classification:1",
        "snap:1",
        "procedure:1",
        "environment:1",
        "entities:1",
        "root",
    ]
    .map(String::from)
    .into();
    texts.push("style:4294967296".into());
    for text in texts {
        invalid::<OwnerId>(&text);
    }
}

/// The number of a definition's handle, out of its text.
fn number(id: DefinitionId) -> String {
    let text = id.to_string();
    text.strip_prefix("definition:")
        .unwrap_or_else(|| panic!("{text}"))
        .to_string()
}

#[track_caller]
fn is_contained<T>(id: T, kind: &str, container: &str)
where
    T: FromStr<Err = Error> + Display + PartialEq + Debug,
{
    let text = id.to_string();
    let n = text
        .strip_prefix(&format!("{kind}:{container}/"))
        .unwrap_or_else(|| panic!("{text} is not {kind}:{container}/<n>"));
    assert!(n.parse::<u32>().is_ok(), "{text}");
    assert_eq!(text.parse::<T>().unwrap(), id);
}

/// The handles a model issues print their own container and parse back to
/// themselves, and a parsed handle finds what the issued one does.
#[test]
fn an_issued_handle_names_its_entity_through_its_text() {
    let mut m = Model::new();
    let red = m.add_material("red", Color::new(200, 0, 0, 255)).unwrap();
    let blue = m.add_material("blue", Color::new(0, 0, 200, 255)).unwrap();
    let (group, instance) = m
        .add_group(Entities::Root, "", Transform::translation([0.0; 3]))
        .unwrap();
    let corners = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let root_face = m.add_face(Entities::Root, &corners, &[]).unwrap();
    let inner_face = m
        .add_face(Entities::Definition(group), &corners, &[])
        .unwrap();

    assert_ne!(red.to_string(), blue.to_string());
    let parsed: MaterialId = blue.to_string().parse().unwrap();
    assert_eq!(parsed, blue);
    assert_eq!(m.material(parsed).unwrap().name(), "blue");
    assert_eq!(
        instance.to_string().parse::<InstanceId>().unwrap(),
        instance
    );
    assert_eq!(
        Entities::Definition(group).to_string(),
        group.to_string(),
        "a definition's entities"
    );

    let inner = number(group);
    is_contained(root_face, "face", "root");
    is_contained(inner_face, "face", &inner);
    for id in m.edges(Entities::Root) {
        is_contained(id, "edge", "root");
    }
    for id in m.edges(Entities::Definition(group)) {
        is_contained(id, "edge", &inner);
    }
    for id in m.vertices(Entities::Definition(group)) {
        is_contained(id, "vertex", &inner);
    }
    assert_eq!(m.edges(Entities::Definition(group)).count(), 4);
    let found: FaceId = inner_face.to_string().parse().unwrap();
    assert!(m.face(found).is_some());

    // A number no entity of the model has names nothing.
    let none: MaterialId = "material:4000000000".parse().unwrap();
    assert!(m.material(none).is_none());
    let none: FaceId = "face:root/4000000000".parse().unwrap();
    assert!(m.face(none).is_none());
    let none: FaceId = "face:4000000000/0".parse().unwrap();
    assert!(m.face(none).is_none());
}
