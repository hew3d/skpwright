//! The text of a handle: `Display` and `FromStr`. The form is described in
//! `handles.rs`.

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

use std::fmt;
use std::str::FromStr;

use crate::handles::Container;
use crate::{
    ClassificationId, CurveId, DefinitionId, DimensionId, EdgeId, Entities, EntityId,
    EnvironmentId, Error, FaceId, FontId, GuideId, GuidePointId, HatchPatternId, ImageId,
    InstanceId, LayerFolderId, LayerId, MaterialId, OwnerId, PolylineId, ProcedureId,
    RadialDimensionId, SceneId, SectionPlaneId, SnapId, StyleId, TextId, VertexId, WatermarkId,
};

/// The characters of a refused text that its message quotes.
const QUOTED: usize = 64;

fn invalid(text: &str, what: &str) -> Error {
    let mut rest = text.chars();
    let quoted: String = rest.by_ref().take(QUOTED).collect();
    let cut = if rest.next().is_some() { "..." } else { "" };
    Error::invalid_input(format!("{quoted:?}{cut} is not the text of {what}"))
}

/// The error for a text that is not a handle of the kind `word`.
fn not_a_handle(text: &str, word: &str) -> Error {
    let article = if word.starts_with(['a', 'e', 'i', 'o']) {
        "an"
    } else {
        "a"
    };
    invalid(text, &format!("{article} {word} handle"))
}

/// A number as it is printed: digits only, with no leading zero.
fn number<T: FromStr>(text: &str) -> Option<T> {
    let canonical =
        text.bytes().all(|b| b.is_ascii_digit()) && (text == "0" || !text.starts_with('0'));
    canonical.then(|| text.parse().ok()).flatten()
}

/// What follows `word:` in `text`.
fn after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    text.strip_prefix(word)?.strip_prefix(':')
}

macro_rules! model_wide {
    ($($type:ident: $word:literal),+ $(,)?) => {$(
        impl fmt::Display for $type {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($word, ":{}"), self.0)
            }
        }

        impl FromStr for $type {
            type Err = Error;

            fn from_str(text: &str) -> Result<$type, Error> {
                after(text, $word)
                    .and_then(number)
                    .map($type)
                    .ok_or_else(|| not_a_handle(text, $word))
            }
        }
    )+};
}

model_wide!(
    MaterialId: "material",
    LayerId: "layer",
    LayerFolderId: "layer_folder",
    DefinitionId: "definition",
    GuideId: "guide",
    TextId: "text",
    DimensionId: "dimension",
    RadialDimensionId: "radial_dimension",
    SceneId: "scene",
    StyleId: "style",
    FontId: "font",
    WatermarkId: "watermark",
    ClassificationId: "classification",
    HatchPatternId: "hatch_pattern",
    EnvironmentId: "environment",
    SnapId: "snap",
    ProcedureId: "procedure",
    InstanceId: "instance",
    ImageId: "image",
);

/// The container and the number of `<container>/<n>`.
fn in_container(text: &str) -> Option<(Container, u32)> {
    let (within, n) = text.split_once('/')?;
    let within = match within {
        "root" => Entities::Root,
        // The last number has no container of its own.
        d => Entities::Definition(DefinitionId(number(d).filter(|&d| d < u32::MAX)?)),
    };
    Some((Container::of(within), number(n)?))
}

macro_rules! contained {
    ($($type:ident: $word:literal),+ $(,)?) => {$(
        impl fmt::Display for $type {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self.within.entities() {
                    Entities::Root => write!(f, concat!($word, ":root/{}"), self.n),
                    Entities::Definition(DefinitionId(d)) => {
                        write!(f, concat!($word, ":{}/{}"), d, self.n)
                    }
                }
            }
        }

        impl FromStr for $type {
            type Err = Error;

            fn from_str(text: &str) -> Result<$type, Error> {
                after(text, $word)
                    .and_then(in_container)
                    .map(|(within, n)| $type { within, n })
                    .ok_or_else(|| not_a_handle(text, $word))
            }
        }
    )+};
}

contained!(
    VertexId: "vertex",
    EdgeId: "edge",
    FaceId: "face",
    CurveId: "curve",
    SectionPlaneId: "section_plane",
    GuidePointId: "guide_point",
    PolylineId: "polyline",
);

impl fmt::Display for Entities {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Entities::Root => f.write_str("root"),
            Entities::Definition(d) => d.fmt(f),
        }
    }
}

impl FromStr for Entities {
    type Err = Error;

    fn from_str(text: &str) -> Result<Entities, Error> {
        if text == "root" {
            return Ok(Entities::Root);
        }
        text.parse()
            .map(Entities::Definition)
            .map_err(|_| invalid(text, "a list of entities"))
    }
}

impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EntityId::Vertex(id) => id.fmt(f),
            EntityId::Edge(id) => id.fmt(f),
            EntityId::Face(id) => id.fmt(f),
            EntityId::Curve(id) => id.fmt(f),
            EntityId::Instance(id) => id.fmt(f),
            EntityId::Image(id) => id.fmt(f),
            EntityId::SectionPlane(id) => id.fmt(f),
            EntityId::GuidePoint(id) => id.fmt(f),
            EntityId::Polyline(id) => id.fmt(f),
            EntityId::Guide(id) => id.fmt(f),
            EntityId::Text(id) => id.fmt(f),
            EntityId::Dimension(id) => id.fmt(f),
            EntityId::RadialDimension(id) => id.fmt(f),
        }
    }
}

impl FromStr for EntityId {
    type Err = Error;

    fn from_str(text: &str) -> Result<EntityId, Error> {
        let word = text.split_once(':').map_or(text, |(word, _)| word);
        match word {
            "vertex" => text.parse().map(EntityId::Vertex),
            "edge" => text.parse().map(EntityId::Edge),
            "face" => text.parse().map(EntityId::Face),
            "curve" => text.parse().map(EntityId::Curve),
            "instance" => text.parse().map(EntityId::Instance),
            "image" => text.parse().map(EntityId::Image),
            "section_plane" => text.parse().map(EntityId::SectionPlane),
            "guide_point" => text.parse().map(EntityId::GuidePoint),
            "polyline" => text.parse().map(EntityId::Polyline),
            "guide" => text.parse().map(EntityId::Guide),
            "text" => text.parse().map(EntityId::Text),
            "dimension" => text.parse().map(EntityId::Dimension),
            "radial_dimension" => text.parse().map(EntityId::RadialDimension),
            _ => Err(invalid(text, "an entity handle")),
        }
    }
}

impl fmt::Display for OwnerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OwnerId::Model => f.write_str("model"),
            OwnerId::Definition(id) => id.fmt(f),
            OwnerId::Material(id) => id.fmt(f),
            OwnerId::Layer(id) => id.fmt(f),
            OwnerId::Face(id) => id.fmt(f),
            OwnerId::Vertex(id) => id.fmt(f),
            OwnerId::Edge(id) => id.fmt(f),
            OwnerId::Curve(id) => id.fmt(f),
            OwnerId::Instance(id) => id.fmt(f),
            OwnerId::Image(id) => id.fmt(f),
            OwnerId::SectionPlane(id) => id.fmt(f),
            OwnerId::GuidePoint(id) => id.fmt(f),
            OwnerId::Polyline(id) => id.fmt(f),
            OwnerId::Guide(id) => id.fmt(f),
            OwnerId::Text(id) => id.fmt(f),
            OwnerId::Dimension(id) => id.fmt(f),
            OwnerId::RadialDimension(id) => id.fmt(f),
            OwnerId::RenderingOptions => f.write_str("rendering_options"),
            OwnerId::CurrentStyle => f.write_str("current_style"),
            OwnerId::Axes => f.write_str("axes"),
            OwnerId::ShadowInfo => f.write_str("shadow_info"),
            OwnerId::LineStyle(n) => write!(f, "line_style:{n}"),
            OwnerId::Scene(id) => id.fmt(f),
            OwnerId::SceneRendering(id) => write!(f, "scene_rendering:{}", id.0),
            OwnerId::LayerFolder(id) => id.fmt(f),
            OwnerId::HatchPattern(id) => id.fmt(f),
            OwnerId::Style(id) => id.fmt(f),
            OwnerId::SceneShadowInfo(id) => write!(f, "scene_shadow_info:{}", id.0),
            OwnerId::SceneAxes(id) => write!(f, "scene_axes:{}", id.0),
            OwnerId::Materials => f.write_str("materials"),
            OwnerId::Layers => f.write_str("layers"),
            OwnerId::Definitions => f.write_str("definitions"),
            OwnerId::Scenes => f.write_str("scenes"),
            OwnerId::Styles => f.write_str("styles"),
            OwnerId::LineStyles => f.write_str("line_styles"),
            OwnerId::HatchPatterns => f.write_str("hatch_patterns"),
            OwnerId::Environments => f.write_str("environments"),
        }
    }
}

impl FromStr for OwnerId {
    type Err = Error;

    fn from_str(text: &str) -> Result<OwnerId, Error> {
        let bad = || invalid(text, "an owner");
        let unit = match text {
            "model" => Some(OwnerId::Model),
            "rendering_options" => Some(OwnerId::RenderingOptions),
            "current_style" => Some(OwnerId::CurrentStyle),
            "axes" => Some(OwnerId::Axes),
            "shadow_info" => Some(OwnerId::ShadowInfo),
            "materials" => Some(OwnerId::Materials),
            "layers" => Some(OwnerId::Layers),
            "definitions" => Some(OwnerId::Definitions),
            "scenes" => Some(OwnerId::Scenes),
            "styles" => Some(OwnerId::Styles),
            "line_styles" => Some(OwnerId::LineStyles),
            "hatch_patterns" => Some(OwnerId::HatchPatterns),
            "environments" => Some(OwnerId::Environments),
            _ => None,
        };
        if let Some(owner) = unit {
            return Ok(owner);
        }
        let (word, rest) = text.split_once(':').ok_or_else(bad)?;
        let scene = || number(rest).map(SceneId).ok_or_else(bad);
        match word {
            "definition" => text.parse().map(OwnerId::Definition),
            "material" => text.parse().map(OwnerId::Material),
            "layer" => text.parse().map(OwnerId::Layer),
            "scene" => text.parse().map(OwnerId::Scene),
            "layer_folder" => text.parse().map(OwnerId::LayerFolder),
            "hatch_pattern" => text.parse().map(OwnerId::HatchPattern),
            "style" => text.parse().map(OwnerId::Style),
            "scene_rendering" => scene().map(OwnerId::SceneRendering),
            "scene_shadow_info" => scene().map(OwnerId::SceneShadowInfo),
            "scene_axes" => scene().map(OwnerId::SceneAxes),
            "line_style" => number(rest).map(OwnerId::LineStyle).ok_or_else(bad),
            _ => text
                .parse::<EntityId>()
                .map(OwnerId::from)
                .map_err(|_| bad()),
        }
    }
}
