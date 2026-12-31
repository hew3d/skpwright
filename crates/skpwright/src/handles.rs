//! The handles of the public model: opaque names of its entities.
//!
//! A handle stays valid until its entity is removed, whatever else is added,
//! removed or reordered, and the model never issues a removed entity's
//! handle again. It belongs to the model that issued it and to that model's
//! clones; on another model a call answers as for a removed entity, or
//! names some entity of that model, and never panics. Handles are given as
//! the file is read, so the same bytes give the same handles; no file holds
//! them.
//!
//! A handle prints as `<kind>:<n>`, or for a kind that lives in a container
//! as `<kind>:<container>/<n>`, the container being `root` or the
//! definition's number: `material:7`, `edge:root/12`, `face:4/3`. Its
//! `FromStr` reads that text back and refuses any other with
//! [`ErrorKind::InvalidInput`](crate::ErrorKind). A parsed handle is looked
//! up like any other: it names the entity of that model with that number,
//! or nothing. [`Entities`] prints as `root` or `definition:<n>`,
//! [`EntityId`] as the handle it holds, and [`OwnerId`] as the handle it
//! holds, or else as its name in snake case, followed by `:` and its number
//! if it has one: `scene_rendering:3`, `line_style:4`, `model`.
//!
//! Iteration gives entities in the same order on every read of the same
//! bytes, and that order is part of the API. For a model as read, the
//! definitions, materials, layers, scenes and styles, and the instances and
//! images of each container, come in the order of the file's lists.

/// A handle to a material of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialId(pub(crate) u32);

/// A handle to a layer (tag) of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerId(pub(crate) u32);

/// A handle to a layer folder of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerFolderId(pub(crate) u32);

/// A handle to a component, group or image definition of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DefinitionId(pub(crate) u32);

/// A handle to a construction line of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GuideId(pub(crate) u32);

/// A handle to a text of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextId(pub(crate) u32);

/// A handle to a linear dimension of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DimensionId(pub(crate) u32);

/// A handle to a radius or diameter dimension of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RadialDimensionId(pub(crate) u32);

/// A handle to a scene of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SceneId(pub(crate) u32);

/// A handle to a style of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StyleId(pub(crate) u32);

/// A handle to a font of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FontId(pub(crate) u32);

/// A handle to a watermark of the model's list of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WatermarkId(pub(crate) u32);

/// A handle to a classification schema of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClassificationId(pub(crate) u32);

/// A handle to a hatch pattern of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HatchPatternId(pub(crate) u32);

/// A handle to an environment of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EnvironmentId(pub(crate) u32);

/// A handle to a snap of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SnapId(pub(crate) u32);

/// A handle to a procedure of a [`Model`](crate::Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProcedureId(pub(crate) u32);

/// A handle to a placement of a component or group of a [`Model`](crate::Model). It names
/// the placement in whichever container holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(pub(crate) u32);

/// A handle to a placed image of a [`Model`](crate::Model). It names the
/// image in whichever container holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageId(pub(crate) u32);

/// A handle to a vertex of a [`Model`](crate::Model), in one of its
/// containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VertexId {
    pub(crate) within: Container,
    pub(crate) n: u32,
}

/// A handle to an edge of a [`Model`](crate::Model), in one of its
/// containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EdgeId {
    pub(crate) within: Container,
    pub(crate) n: u32,
}

/// A handle to a face of a [`Model`](crate::Model), in one of its
/// containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FaceId {
    pub(crate) within: Container,
    pub(crate) n: u32,
}

/// A handle to a curve or arc of a [`Model`](crate::Model), in one of its
/// containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CurveId {
    pub(crate) within: Container,
    pub(crate) n: u32,
}

/// A handle to a section plane of a [`Model`](crate::Model), in one of its
/// containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SectionPlaneId {
    pub(crate) within: Container,
    pub(crate) n: u32,
}

/// A handle to a guide point of a [`Model`](crate::Model), in one of its
/// containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GuidePointId {
    pub(crate) within: Container,
    pub(crate) n: u32,
}

/// A handle to a 3D polyline of a [`Model`](crate::Model), in one of its
/// containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PolylineId {
    pub(crate) within: Container,
    pub(crate) n: u32,
}

/// The container of an entity handle: 0 for the model's own entities, else
/// one more than the definition's handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Container(u32);

#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
impl Container {
    pub(crate) fn of(within: Entities) -> Container {
        match within {
            Entities::Root => Container(0),
            Entities::Definition(d) => Container(d.0.saturating_add(1)),
        }
    }

    pub(crate) fn entities(self) -> Entities {
        match self.0.checked_sub(1) {
            None => Entities::Root,
            Some(d) => Entities::Definition(DefinitionId(d)),
        }
    }
}

/// A list of entities: the model's own, or a definition's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Entities {
    /// The model's own entities.
    Root,
    /// The entities of a component, group or image definition.
    Definition(DefinitionId),
}

/// A handle to an entity that lives in a container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EntityId {
    /// See [`VertexId`].
    Vertex(VertexId),
    /// See [`EdgeId`].
    Edge(EdgeId),
    /// See [`FaceId`].
    Face(FaceId),
    /// See [`CurveId`].
    Curve(CurveId),
    /// See [`InstanceId`].
    Instance(InstanceId),
    /// See [`ImageId`].
    Image(ImageId),
    /// See [`SectionPlaneId`].
    SectionPlane(SectionPlaneId),
    /// See [`GuidePointId`].
    GuidePoint(GuidePointId),
    /// See [`PolylineId`].
    Polyline(PolylineId),
    /// See [`GuideId`].
    Guide(GuideId),
    /// See [`TextId`].
    Text(TextId),
    /// See [`DimensionId`].
    Dimension(DimensionId),
    /// See [`RadialDimensionId`].
    RadialDimension(RadialDimensionId),
}

/// What owns a set of dictionaries: the model, one of its lists, or an
/// entity of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OwnerId {
    /// The model itself.
    Model,
    /// See [`DefinitionId`].
    Definition(DefinitionId),
    /// See [`MaterialId`].
    Material(MaterialId),
    /// See [`LayerId`].
    Layer(LayerId),
    /// See [`FaceId`].
    Face(FaceId),
    /// See [`VertexId`].
    Vertex(VertexId),
    /// See [`EdgeId`].
    Edge(EdgeId),
    /// See [`CurveId`].
    Curve(CurveId),
    /// See [`InstanceId`].
    Instance(InstanceId),
    /// See [`ImageId`].
    Image(ImageId),
    /// See [`SectionPlaneId`].
    SectionPlane(SectionPlaneId),
    /// See [`GuidePointId`].
    GuidePoint(GuidePointId),
    /// See [`PolylineId`].
    Polyline(PolylineId),
    /// See [`GuideId`].
    Guide(GuideId),
    /// See [`TextId`].
    Text(TextId),
    /// See [`DimensionId`].
    Dimension(DimensionId),
    /// See [`RadialDimensionId`].
    RadialDimension(RadialDimensionId),
    /// The model's display settings.
    RenderingOptions,
    /// The current style settings.
    CurrentStyle,
    /// The model's axes.
    Axes,
    /// The model's shadow settings.
    ShadowInfo,
    /// A stock line style, by its place among the twelve.
    LineStyle(usize),
    /// A scene's own record.
    Scene(SceneId),
    /// A scene's copy of the display settings.
    SceneRendering(SceneId),
    /// A layer folder.
    LayerFolder(LayerFolderId),
    /// A hatch pattern.
    HatchPattern(HatchPatternId),
    /// A style of the list.
    Style(StyleId),
    /// A scene's copy of the shadow settings.
    SceneShadowInfo(SceneId),
    /// A scene's copy of the axes.
    SceneAxes(SceneId),
    /// The material list itself.
    Materials,
    /// The layer list itself.
    Layers,
    /// The definition list itself.
    Definitions,
    /// The scene list itself.
    Scenes,
    /// The style list itself.
    Styles,
    /// The line style list itself.
    LineStyles,
    /// The hatch pattern list itself.
    HatchPatterns,
    /// The environment list itself.
    Environments,
}

impl From<VertexId> for EntityId {
    fn from(id: VertexId) -> EntityId {
        EntityId::Vertex(id)
    }
}

impl From<EdgeId> for EntityId {
    fn from(id: EdgeId) -> EntityId {
        EntityId::Edge(id)
    }
}

impl From<FaceId> for EntityId {
    fn from(id: FaceId) -> EntityId {
        EntityId::Face(id)
    }
}

impl From<CurveId> for EntityId {
    fn from(id: CurveId) -> EntityId {
        EntityId::Curve(id)
    }
}

impl From<InstanceId> for EntityId {
    fn from(id: InstanceId) -> EntityId {
        EntityId::Instance(id)
    }
}

impl From<ImageId> for EntityId {
    fn from(id: ImageId) -> EntityId {
        EntityId::Image(id)
    }
}

impl From<SectionPlaneId> for EntityId {
    fn from(id: SectionPlaneId) -> EntityId {
        EntityId::SectionPlane(id)
    }
}

impl From<GuidePointId> for EntityId {
    fn from(id: GuidePointId) -> EntityId {
        EntityId::GuidePoint(id)
    }
}

impl From<PolylineId> for EntityId {
    fn from(id: PolylineId) -> EntityId {
        EntityId::Polyline(id)
    }
}

impl From<GuideId> for EntityId {
    fn from(id: GuideId) -> EntityId {
        EntityId::Guide(id)
    }
}

impl From<TextId> for EntityId {
    fn from(id: TextId) -> EntityId {
        EntityId::Text(id)
    }
}

impl From<DimensionId> for EntityId {
    fn from(id: DimensionId) -> EntityId {
        EntityId::Dimension(id)
    }
}

impl From<RadialDimensionId> for EntityId {
    fn from(id: RadialDimensionId) -> EntityId {
        EntityId::RadialDimension(id)
    }
}

impl From<EntityId> for OwnerId {
    fn from(id: EntityId) -> OwnerId {
        match id {
            EntityId::Vertex(id) => OwnerId::Vertex(id),
            EntityId::Edge(id) => OwnerId::Edge(id),
            EntityId::Face(id) => OwnerId::Face(id),
            EntityId::Curve(id) => OwnerId::Curve(id),
            EntityId::Instance(id) => OwnerId::Instance(id),
            EntityId::Image(id) => OwnerId::Image(id),
            EntityId::SectionPlane(id) => OwnerId::SectionPlane(id),
            EntityId::GuidePoint(id) => OwnerId::GuidePoint(id),
            EntityId::Polyline(id) => OwnerId::Polyline(id),
            EntityId::Guide(id) => OwnerId::Guide(id),
            EntityId::Text(id) => OwnerId::Text(id),
            EntityId::Dimension(id) => OwnerId::Dimension(id),
            EntityId::RadialDimension(id) => OwnerId::RadialDimension(id),
        }
    }
}

impl From<DefinitionId> for OwnerId {
    fn from(id: DefinitionId) -> OwnerId {
        OwnerId::Definition(id)
    }
}

impl From<MaterialId> for OwnerId {
    fn from(id: MaterialId) -> OwnerId {
        OwnerId::Material(id)
    }
}

impl From<LayerId> for OwnerId {
    fn from(id: LayerId) -> OwnerId {
        OwnerId::Layer(id)
    }
}

impl From<FaceId> for OwnerId {
    fn from(id: FaceId) -> OwnerId {
        OwnerId::Face(id)
    }
}

impl From<VertexId> for OwnerId {
    fn from(id: VertexId) -> OwnerId {
        OwnerId::Vertex(id)
    }
}

impl From<EdgeId> for OwnerId {
    fn from(id: EdgeId) -> OwnerId {
        OwnerId::Edge(id)
    }
}

impl From<CurveId> for OwnerId {
    fn from(id: CurveId) -> OwnerId {
        OwnerId::Curve(id)
    }
}

impl From<InstanceId> for OwnerId {
    fn from(id: InstanceId) -> OwnerId {
        OwnerId::Instance(id)
    }
}

impl From<ImageId> for OwnerId {
    fn from(id: ImageId) -> OwnerId {
        OwnerId::Image(id)
    }
}

impl From<SectionPlaneId> for OwnerId {
    fn from(id: SectionPlaneId) -> OwnerId {
        OwnerId::SectionPlane(id)
    }
}

impl From<GuidePointId> for OwnerId {
    fn from(id: GuidePointId) -> OwnerId {
        OwnerId::GuidePoint(id)
    }
}

impl From<PolylineId> for OwnerId {
    fn from(id: PolylineId) -> OwnerId {
        OwnerId::Polyline(id)
    }
}

impl From<GuideId> for OwnerId {
    fn from(id: GuideId) -> OwnerId {
        OwnerId::Guide(id)
    }
}

impl From<TextId> for OwnerId {
    fn from(id: TextId) -> OwnerId {
        OwnerId::Text(id)
    }
}

impl From<DimensionId> for OwnerId {
    fn from(id: DimensionId) -> OwnerId {
        OwnerId::Dimension(id)
    }
}

impl From<RadialDimensionId> for OwnerId {
    fn from(id: RadialDimensionId) -> OwnerId {
        OwnerId::RadialDimension(id)
    }
}

impl From<SceneId> for OwnerId {
    fn from(id: SceneId) -> OwnerId {
        OwnerId::Scene(id)
    }
}

impl From<LayerFolderId> for OwnerId {
    fn from(id: LayerFolderId) -> OwnerId {
        OwnerId::LayerFolder(id)
    }
}

impl From<HatchPatternId> for OwnerId {
    fn from(id: HatchPatternId) -> OwnerId {
        OwnerId::HatchPattern(id)
    }
}

impl From<StyleId> for OwnerId {
    fn from(id: StyleId) -> OwnerId {
        OwnerId::Style(id)
    }
}
