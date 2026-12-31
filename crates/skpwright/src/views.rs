//! Reading a model through its handles: the views of its entities.
//!
//! A view is `Copy` and borrows the model; what its accessors return is
//! borrowed from the model, not from the view. A reference the file holds
//! that names nothing reads as `None`, or as the default layer.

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

use std::collections::HashSet;
use std::sync::LazyLock;

use crate::handles::Container;
use crate::index::Keyed;
use crate::tables::Elem;
use crate::{
    Behavior, Camera, Color, Definition, DefinitionId, DefinitionKind, Entities, EntityId, FaceId,
    GeometryRun, HatchPatternId, ImageId, ImagePlacement, Instance, InstanceId, Layer, LayerFolder,
    LayerFolderId, LayerId, Material, MaterialId, Model, PbrMaterial, PlacedInstance, Transform,
};

/// The color of a textured material that stores none, as the writers give it.
pub(crate) const NO_AVERAGE: [u8; 4] = [128, 128, 128, 255];

/// The default layer of a new model, and of a model that lists no layer.
pub(crate) fn default_layer() -> Layer {
    Layer {
        name: "Layer0".into(),
        visible: true,
        // The color both writers give a default layer they synthesize.
        rgba: [255, 84, 84, 255],
    }
}

static DEFAULT_LAYER: LazyLock<Layer> = LazyLock::new(default_layer);

fn color([r, g, b, a]: [u8; 4]) -> Color {
    Color { r, g, b, a }
}

/// The color and the average of a textured material as stored. The raw
/// fields are positional: a colorized texture's color is the first and its
/// average the second. Any other texture's color and average are both the
/// first; one that holds no first takes the second for its color. `None`
/// for a solid material.
pub(crate) fn color_and_average(material: &Material) -> Option<[Option<[u8; 4]>; 2]> {
    match *material {
        Material::Solid { .. } => None,
        Material::Textured {
            colorized,
            avg_rgba,
            texture_avg_rgba,
            ..
        } => Some(if colorized {
            [avg_rgba, texture_avg_rgba]
        } else {
            [avg_rgba.or(texture_avg_rgba), avg_rgba]
        }),
    }
}

impl Model {
    /// The positions of the materials on faces of image definitions.
    pub(crate) fn image_paint(&self) -> HashSet<usize> {
        self.definitions()
            .filter(|&d| {
                self.definition(d)
                    .is_some_and(|d| d.kind() == DefinitionKind::Image)
            })
            .filter_map(|d| self.run(Entities::Definition(d)))
            .flat_map(|r| r.mesh.faces.iter())
            .flat_map(|f| [f.front_material, f.back_material])
            .flatten()
            .filter(|&slot| slot != 0)
            .filter_map(|slot| self.raw.material_slot(slot))
            .collect()
    }

    /// The handle of the material at a position of the raw list.
    pub(crate) fn material_at(&self, position: usize) -> Option<MaterialId> {
        self.tables.materials.id(position).map(MaterialId)
    }

    pub(crate) fn layer_at(&self, position: usize) -> Option<LayerId> {
        self.tables.layers.id(position).map(LayerId)
    }

    fn folder_at(&self, position: usize) -> Option<LayerFolderId> {
        self.tables.folders.id(position).map(LayerFolderId)
    }

    /// The material a raw archive slot names; 0 is none.
    pub(crate) fn material_of_slot(&self, slot: u16) -> Option<MaterialId> {
        if slot == 0 {
            return None;
        }
        self.material_at(self.raw.material_slot(slot)?)
    }

    /// The layer a raw archive slot names; the default layer for 0 and for
    /// a slot that names none.
    pub(crate) fn layer_of_slot(&self, slot: u16) -> LayerId {
        let at = self.raw.layer_slot(slot);
        at.filter(|_| slot != 0)
            .and_then(|at| self.layer_at(at))
            .unwrap_or_else(|| self.default_layer())
    }

    /// The definition a raw def-ref names.
    pub(crate) fn definition_of_ref(&self, defref: u32) -> Option<DefinitionId> {
        let links = &self.raw.definition_links;
        let at = links.binary_search_by_key(&defref, |l| l.0).ok()?;
        let definition = links.get(at)?.1;
        self.tables.definitions.id(definition).map(DefinitionId)
    }

    /// The definition with a raw map index, as a run or an annotation names
    /// its container; `None` is the model's own entities.
    pub(crate) fn entities_of_map(&self, map: Option<usize>) -> Option<Entities> {
        let Some(map) = map else {
            return Some(Entities::Root);
        };
        let maps = self.raw.maps();
        if let Some(&at) = maps.definition.get(&map) {
            let id = self.tables.definitions.id(at)?;
            return Some(Entities::Definition(DefinitionId(id)));
        }
        // A definition without a map index, tied to the run by its link.
        self.tables.owner(*maps.run.get(&map)?)
    }

    /// The run of a container, if it has one.
    pub(crate) fn run(&self, within: Entities) -> Option<&GeometryRun> {
        self.raw.geometry.get(self.tables.run(within)?)
    }

    /// The handle numbers of a list of `len` entries of a container.
    fn numbers(&self, within: Container, kind: Elem, len: usize) -> impl Iterator<Item = u32> + '_ {
        (0..len).map(move |position| self.tables.elements.id(within, kind, position))
    }

    /// The component and group placements of a container, in file order.
    ///
    /// For a model as read, the order is that of the file's lists, the same
    /// bytes give the same order on every read, and that order is part of the
    /// API.
    pub fn instances(&self, within: Entities) -> impl Iterator<Item = InstanceId> + '_ {
        let run = self.tables.run(within);
        let len = self.run(within).map_or(0, |r| r.placed.len());
        run.into_iter()
            .flat_map(move |r| (0..len).map(move |at| self.tables.instance_at(r, at)))
    }

    /// The placement of a handle.
    pub fn instance(&self, id: InstanceId) -> Option<InstanceRef<'_>> {
        let (run, position, _) = self.tables.placement(id)?;
        let placed = &self.raw.geometry.get(run)?.placed;
        let row = self.tables.row(run, position);
        Some(InstanceRef {
            model: self,
            id,
            placed: placed.get(position)?,
            row: row.and_then(|i| Some((i, self.raw.instances.get(i)?))),
        })
    }

    /// The placed images of a container, in file order.
    ///
    /// For a model as read, the order is that of the file's lists, the same
    /// bytes give the same order on every read, and that order is part of the
    /// API.
    pub fn images(&self, within: Entities) -> impl Iterator<Item = ImageId> + '_ {
        let run = self.tables.run(within);
        let len = self.run(within).map_or(0, |r| r.images.len());
        run.into_iter()
            .flat_map(move |r| (0..len).map(move |at| self.tables.image_at(r, at)))
    }

    /// The placed image of a handle.
    pub fn image(&self, id: ImageId) -> Option<ImageRef<'_>> {
        let (run, position, _) = self.tables.image(id)?;
        Some(ImageRef {
            model: self,
            image: self.raw.geometry.get(run)?.images.get(position)?,
            own: self.raw.image_own_or_none(run, position),
        })
    }

    /// The faces of a container.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn faces(&self, within: Entities) -> impl Iterator<Item = FaceId> + '_ {
        let len = self.run(within).map_or(0, |r| r.mesh.faces.len());
        let within = Container::of(within);
        self.numbers(within, Elem::Face, len)
            .map(move |n| FaceId { within, n })
    }

    /// The container an entity is in; `None` for a removed one.
    pub fn entities_of(&self, id: EntityId) -> Option<Entities> {
        let raw = &self.raw;
        let t = &self.tables;
        let (within, kind, n) = match id {
            EntityId::Vertex(i) => (i.within, Elem::Vertex, i.n),
            EntityId::Edge(i) => (i.within, Elem::Edge, i.n),
            EntityId::Face(i) => (i.within, Elem::Face, i.n),
            EntityId::Curve(i) => (i.within, Elem::Curve, i.n),
            EntityId::Instance(i) => return self.tables.placement(i).map(|p| p.2),
            EntityId::Image(i) => return self.tables.image(i).map(|p| p.2),
            EntityId::SectionPlane(i) => (i.within, Elem::SectionPlane, i.n),
            EntityId::GuidePoint(i) => (i.within, Elem::GuidePoint, i.n),
            EntityId::Polyline(i) => (i.within, Elem::Polyline, i.n),
            EntityId::Guide(i) => {
                return self.entities_of_map(raw.guides.get(t.guides.position(i.0)?)?.def_index)
            }
            EntityId::Text(i) => {
                return self.entities_of_map(raw.texts.get(t.texts.position(i.0)?)?.def_index)
            }
            EntityId::Dimension(i) => {
                let at = t.dimensions.position(i.0)?;
                return self.entities_of_map(raw.dimensions.get(at)?.def_index);
            }
            EntityId::RadialDimension(i) => {
                let at = t.radial_dimensions.position(i.0)?;
                return self.entities_of_map(raw.radial_dimensions.get(at)?.def_index);
            }
        };
        let entities = within.entities();
        let run = self.run(entities)?;
        let len = match kind {
            Elem::Vertex => run.mesh.vertices.len(),
            Elem::Edge => run.mesh.edges.len(),
            Elem::Face => run.mesh.faces.len(),
            Elem::Curve => run.curves.len(),
            Elem::SectionPlane => run.sections.len(),
            Elem::GuidePoint => run.guide_points.len(),
            Elem::Polyline => run.polylines.len(),
        };
        t.elements.position(within, kind, n, len)?;
        Some(entities)
    }

    /// The materials, in file order.
    ///
    /// For a model as read, the order is that of the file's lists, the same
    /// bytes give the same order on every read, and that order is part of the
    /// API.
    pub fn materials(&self) -> impl Iterator<Item = MaterialId> + '_ {
        self.tables.materials.ids().map(MaterialId)
    }

    /// The material of a handle.
    pub fn material(&self, id: MaterialId) -> Option<MaterialRef<'_>> {
        let position = self.tables.materials.position(id.0)?;
        Some(MaterialRef {
            model: self,
            position,
            material: self.raw.materials.get(position)?,
        })
    }

    /// The layers (tags), in file order, the default layer first.
    ///
    /// For a model as read, the order is that of the file's lists, the same
    /// bytes give the same order on every read, and that order is part of the
    /// API.
    pub fn layers(&self) -> impl Iterator<Item = LayerId> + '_ {
        self.tables.layers.ids().map(LayerId)
    }

    /// The layer of a handle.
    pub fn layer(&self, id: LayerId) -> Option<LayerRef<'_>> {
        let position = self.tables.layers.position(id.0)?;
        let layer = match self.raw.layers.get(position) {
            Some(layer) => layer,
            None if self.raw.layers.is_empty() => &DEFAULT_LAYER,
            None => return None,
        };
        Some(LayerRef {
            model: self,
            position,
            layer,
        })
    }

    /// The layer of what names none: the first of the list. It cannot be
    /// removed, and every model has it.
    pub fn default_layer(&self) -> LayerId {
        // The table has an entry even for a model that lists no layer.
        LayerId(self.tables.layers.id(0).unwrap_or(0))
    }

    /// The layer new entities are drawn on, the default layer when the
    /// model names none.
    pub fn active_layer(&self) -> LayerId {
        self.raw
            .active_layer
            .and_then(|i| self.layer_at(i))
            .unwrap_or_else(|| self.default_layer())
    }

    /// The layer folders, a folder before the folders it holds.
    ///
    /// The order is the same on every read of the same bytes, and that order
    /// is part of the API.
    pub fn layer_folders(&self) -> impl Iterator<Item = LayerFolderId> + '_ {
        self.tables.folders.ids().map(LayerFolderId)
    }

    /// The layer folder of a handle.
    pub fn layer_folder(&self, id: LayerFolderId) -> Option<LayerFolderRef<'_>> {
        let position = self.tables.folders.position(id.0)?;
        let (parent, folder) = self.raw.folder(position)?;
        Some(LayerFolderRef {
            model: self,
            position,
            parent,
            folder,
        })
    }

    /// The component, group and image definitions, in file order.
    ///
    /// For a model as read, the order is that of the file's lists, the same
    /// bytes give the same order on every read, and that order is part of the
    /// API.
    pub fn definitions(&self) -> impl Iterator<Item = DefinitionId> + '_ {
        self.tables.definitions.ids().map(DefinitionId)
    }

    /// The definition of a handle.
    pub fn definition(&self, id: DefinitionId) -> Option<DefinitionRef<'_>> {
        let position = self.tables.definitions.position(id.0)?;
        Some(DefinitionRef {
            model: self,
            id,
            definition: self.raw.definitions.get(position)?,
        })
    }
}

/// A material of a model: solid, or with a texture.
#[derive(Clone, Copy)]
pub struct MaterialRef<'a> {
    model: &'a Model,
    position: usize,
    material: &'a Material,
}

impl<'a> MaterialRef<'a> {
    /// The material's name.
    pub fn name(&self) -> &'a str {
        match self.material {
            Material::Solid { name, .. } | Material::Textured { name, .. } => name,
        }
    }

    /// The material's color; the tint of a colorized texture. A texture
    /// that is not colorized is drawn in its image, and its color is the
    /// stored average of the image, as SketchUp reports it: equal to
    /// [`texture_average`](Self::texture_average), alpha included. Such a
    /// file holds a second color beside the average, which can differ from
    /// it by rounding; a write keeps it, and it is the color only where no
    /// average is stored.
    pub fn color(&self) -> Color {
        match self.material {
            Material::Solid { rgba, .. } => color(*rgba),
            Material::Textured { .. } => {
                let held = color_and_average(self.material).and_then(|[c, _]| c);
                color(held.unwrap_or(NO_AVERAGE))
            }
        }
    }

    /// The opacity, 0 to 1.
    pub fn opacity(&self) -> f64 {
        match self.material {
            Material::Solid { opacity, .. } | Material::Textured { opacity, .. } => *opacity,
        }
    }

    /// The colorize type: 0 as a rule, 1 on some library glass.
    pub fn colorize_type(&self) -> u32 {
        match self.material {
            Material::Solid { colorize_type, .. } | Material::Textured { colorize_type, .. } => {
                *colorize_type
            }
        }
    }

    /// The texture; `None` for a solid material.
    pub fn texture(&self) -> Option<TextureRef<'a>> {
        match self.material {
            Material::Solid { .. } => None,
            Material::Textured {
                texture,
                applied_size_in,
                image_bytes,
                ..
            } => Some(TextureRef {
                image: image_bytes.as_deref().unwrap_or_default(),
                file_name: texture.as_deref().unwrap_or_default(),
                size: applied_size_in.map_or([0.0; 2], |(w, h)| [w, h]),
            }),
        }
    }

    /// The JPEG quality of the texture, 0 to 100; `None` for a PNG, a
    /// solid material and a file that does not hold it.
    pub fn jpeg_quality(&self) -> Option<u32> {
        match self.material {
            Material::Solid { .. } => None,
            Material::Textured { jpeg_quality, .. } => *jpeg_quality,
        }
    }

    /// Whether the texture is drawn tinted with [`color`](Self::color).
    pub fn colorized(&self) -> bool {
        matches!(
            self.material,
            Material::Textured {
                colorized: true,
                ..
            }
        )
    }

    /// Whether the front or the back of a face of an image definition is
    /// painted with the material. SketchUp's material list leaves out the
    /// materials of placed images.
    pub fn is_image_material(&self) -> bool {
        let model = self.model;
        let painted = model.raw.image_paint(|| model.image_paint());
        painted.contains(&self.position)
    }

    /// The second color a texture that is not colorized stores beside its
    /// average; `None` for a solid material, a colorized texture and a file
    /// that states none. A write keeps it, and it is the material's
    /// [`color`](Self::color) only where no average is stored.
    pub fn texture_second_color(&self) -> Option<Color> {
        match *self.material {
            Material::Textured {
                colorized: false,
                texture_avg_rgba,
                ..
            } => texture_avg_rgba.map(color),
            _ => None,
        }
    }

    /// The average color of the texture's image, as stored; `None` for a
    /// solid material and where none is held. On a colorized texture it
    /// differs from [`color`](Self::color), the tint; on any other it is
    /// the color.
    pub fn texture_average(&self) -> Option<Color> {
        color_and_average(self.material)
            .and_then(|[_, average]| average)
            .map(color)
    }

    /// The physically based properties, for a material that differs from a
    /// plain one in them.
    pub fn pbr(&self) -> Option<&'a PbrMaterial> {
        let raw = &self.model.raw;
        let at = raw.keyed(Keyed::MaterialPbr, self.position)?;
        raw.features.material_pbr.get(at).map(|p| &p.1)
    }

    /// The hatch pattern the material uses.
    pub fn hatch(&self) -> Option<HatchPatternId> {
        let raw = &self.model.raw;
        let at = raw.keyed(Keyed::MaterialHatch, self.position)?;
        let &(_, pattern) = raw.features.material_hatch.get(at)?;
        let id = self.model.tables.hatch_patterns.id(pattern)?;
        Some(HatchPatternId(id))
    }
}

/// The texture of a material.
#[derive(Clone, Copy)]
pub struct TextureRef<'a> {
    image: &'a [u8],
    file_name: &'a str,
    size: [f64; 2],
}

impl<'a> TextureRef<'a> {
    /// The bytes of the image; empty when the file's was not read.
    pub fn image(&self) -> &'a [u8] {
        self.image
    }

    /// The image's file name, empty when the material stores none.
    pub fn file_name(&self) -> &'a str {
        self.file_name
    }

    /// The width and height in inches the image is applied at; 0 when the
    /// model holds none.
    pub fn size(&self) -> [f64; 2] {
        self.size
    }
}

/// A layer (tag) of a model.
#[derive(Clone, Copy)]
pub struct LayerRef<'a> {
    model: &'a Model,
    position: usize,
    layer: &'a Layer,
}

impl<'a> LayerRef<'a> {
    /// The layer's name.
    pub fn name(&self) -> &'a str {
        &self.layer.name
    }

    /// Whether the layer is shown.
    pub fn visible(&self) -> bool {
        self.layer.visible
    }

    /// The layer's color.
    pub fn color(&self) -> Color {
        color(self.layer.rgba)
    }

    /// The line style, by its place among the twelve stock styles; `None`
    /// for the default.
    pub fn line_style(&self) -> Option<u32> {
        let raw = &self.model.raw;
        let at = raw.keyed(Keyed::LayerLineStyle, self.position)?;
        let held = raw.features.layer_line_styles.get(at);
        held.and_then(|p| u32::try_from(p.1).ok())
    }

    /// The page behavior, 0 by default.
    pub fn page_behavior(&self) -> u32 {
        let raw = &self.model.raw;
        let at = raw.keyed(Keyed::LayerPageBehavior, self.position);
        let held = at.and_then(|at| raw.features.layer_page_behavior.get(at));
        held.map_or(0, |p| p.1)
    }

    /// The layer folder that lists the layer; `None` at the top level.
    pub fn folder(&self) -> Option<LayerFolderId> {
        let at = self.model.raw.folder_of_layer(self.position)?;
        self.model.folder_at(at)
    }
}

/// A layer folder of a model.
#[derive(Clone, Copy)]
pub struct LayerFolderRef<'a> {
    model: &'a Model,
    position: usize,
    parent: Option<usize>,
    folder: &'a LayerFolder,
}

impl<'a> LayerFolderRef<'a> {
    /// The folder's name.
    pub fn name(&self) -> &'a str {
        &self.folder.name
    }

    /// Whether the folder is hidden. That does not change the visibility of
    /// the layers in it.
    pub fn hidden(&self) -> bool {
        self.folder.hidden
    }

    /// Whether the folder is hidden on new scenes (a candidate).
    pub fn hidden_on_new_pages(&self) -> bool {
        self.folder.hidden_on_new_pages
    }

    /// The folder that holds this one; `None` at the top level.
    pub fn parent(&self) -> Option<LayerFolderId> {
        self.model.folder_at(self.parent?)
    }

    /// The folders directly in this one.
    pub fn folders(&self) -> Vec<LayerFolderId> {
        let held = self.model.raw.folder_children(self.position).iter();
        held.filter_map(|&i| self.model.folder_at(i)).collect()
    }

    /// The layers directly in the folder.
    pub fn layers(&self) -> Vec<LayerId> {
        let held = self.folder.layers.iter();
        held.filter_map(|&i| self.model.layer_at(i)).collect()
    }
}

/// A component, group or image definition of a model.
#[derive(Clone, Copy)]
pub struct DefinitionRef<'a> {
    model: &'a Model,
    id: DefinitionId,
    definition: &'a Definition,
}

impl<'a> DefinitionRef<'a> {
    /// The definition's name.
    pub fn name(&self) -> &'a str {
        &self.definition.name
    }

    /// The definition's identifier string, empty when it has none.
    pub fn guid(&self) -> &'a str {
        &self.definition.guid
    }

    /// Whether this is a component's, a group's or an image's definition.
    pub fn kind(&self) -> DefinitionKind {
        self.definition.kind
    }

    /// The description.
    pub fn description(&self) -> &'a str {
        &self.definition.description
    }

    /// The library path the definition was loaded from, empty when none.
    pub fn source_path(&self) -> &'a str {
        &self.definition.source_path
    }

    /// The component behavior.
    pub fn behavior(&self) -> &'a Behavior {
        &self.definition.behavior
    }

    /// The Unix time of the last edit; 0 when not known.
    pub fn timestamp(&self) -> u32 {
        self.definition.timestamp
    }

    /// The preview image, a PNG or a JPEG.
    pub fn thumbnail(&self) -> Option<&'a [u8]> {
        self.definition.thumbnail.as_deref()
    }

    /// The camera the preview was rendered with.
    pub fn thumbnail_camera(&self) -> Option<Camera> {
        self.definition.thumbnail_camera.as_ref().map(Camera::of)
    }

    /// A point a stream-container file stores with a definition, in inches.
    /// Its meaning is not decoded, it is not the component's axes origin,
    /// and an archive-container file holds none.
    pub fn point(&self) -> [f64; 3] {
        self.definition.point_in()
    }

    /// The definition's own entities.
    ///
    /// A file read by the byte-scan fallback
    /// ([`Diagnostic::ContinuousFallback`](crate::Diagnostic) with
    /// definitions) gives the definitions it found in the file no map
    /// index: their entities read here, and a file written from the model
    /// holds those definitions empty. One the reader made for geometry with
    /// no owner is written with that geometry.
    pub fn entities(&self) -> Entities {
        Entities::Definition(self.id)
    }

    /// Every placement of the definition as a component or group, in any
    /// container: the model's own first, then each definition's in file
    /// order. An image definition is placed by images, which are not
    /// instances.
    pub fn instances(&self) -> Vec<InstanceId> {
        let model = self.model;
        let Some(position) = model.tables.definitions.position(self.id.0) else {
            return Vec::new();
        };
        let held = model.raw.placements_of(position).iter();
        // A run that no container owns holds no placement.
        let mut out: Vec<(usize, usize, usize)> = held
            .filter_map(|&(run, at)| {
                let rank = match model.tables.owner(run)? {
                    Entities::Root => 0,
                    Entities::Definition(d) => {
                        model.tables.definitions.position(d.0)?.saturating_add(1)
                    }
                };
                Some((rank, run, at))
            })
            .collect();
        out.sort_unstable();
        out.into_iter()
            .map(|(_, run, at)| model.tables.instance_at(run, at))
            .collect()
    }
}

/// A placement of a component or group.
#[derive(Clone, Copy)]
pub struct InstanceRef<'a> {
    model: &'a Model,
    id: InstanceId,
    placed: &'a PlacedInstance,
    /// The joined row of `RawModel::instances`, with its position.
    row: Option<(usize, &'a Instance)>,
}

impl<'a> InstanceRef<'a> {
    /// The persistent id; 0 when the file gives none.
    pub fn persistent_id(&self) -> u32 {
        self.placed.pid
    }

    /// The placement's own name, empty when it has none.
    pub fn name(&self) -> &'a str {
        self.row
            .and_then(|(_, row)| row.name.as_deref())
            .unwrap_or_default()
    }

    /// The definition placed; `None` when the file names none that it holds.
    pub fn definition(&self) -> Option<DefinitionId> {
        self.model.definition_of_ref(self.placed.defref)
    }

    /// Whether this is a group rather than a component instance.
    pub fn is_group(&self) -> bool {
        self.placed.is_group
    }

    /// Where the definition's entities are put in the container.
    pub fn transform(&self) -> Transform {
        Transform(self.placed.transform)
    }

    /// The material painted on the placement itself.
    pub fn material(&self) -> Option<MaterialId> {
        self.model.material_of_slot(self.placed.material)
    }

    /// The layer (tag).
    pub fn layer(&self) -> LayerId {
        self.model.layer_of_slot(self.placed.layer)
    }

    /// Whether the placement is hidden.
    pub fn hidden(&self) -> bool {
        self.placed.hidden
    }

    /// Whether it casts shadows.
    pub fn casts_shadows(&self) -> bool {
        self.placed.casts_shadows
    }

    /// Whether it receives shadows.
    pub fn receives_shadows(&self) -> bool {
        self.placed.receives_shadows
    }

    /// Whether it is locked.
    pub fn locked(&self) -> bool {
        self.placed.locked
    }

    /// The placement's identifier string, empty when it has none.
    pub fn guid(&self) -> &'a str {
        &self.placed.guid
    }

    /// The hatch pattern of the placement.
    pub fn hatch(&self) -> Option<HatchPatternId> {
        let (row, _) = self.row?;
        let raw = &self.model.raw;
        let at = raw.keyed(Keyed::InstanceHatch, row)?;
        let &(_, pattern) = raw.features.instance_hatch.get(at)?;
        let id = self.model.tables.hatch_patterns.id(pattern)?;
        Some(HatchPatternId(id))
    }
}

/// A placed image.
#[derive(Clone, Copy)]
pub struct ImageRef<'a> {
    model: &'a Model,
    image: &'a ImagePlacement,
    own: &'a crate::ImageOwn,
}

impl<'a> ImageRef<'a> {
    /// The persistent id; 0 when the file gives none.
    pub fn persistent_id(&self) -> u32 {
        self.image.pid
    }

    /// The image definition placed; `None` when the file names none that it
    /// holds.
    pub fn definition(&self) -> Option<DefinitionId> {
        self.model.definition_of_ref(self.image.defref)
    }

    /// The texture of the material on the definition's face.
    fn texture(&self) -> Option<TextureRef<'a>> {
        let model = self.model;
        let run = model.tables.run(Entities::Definition(self.definition()?))?;
        let slot = model.raw.painted(run)?;
        model.material(model.material_of_slot(slot)?)?.texture()
    }

    /// The bytes of the image; empty when the file's was not read.
    pub fn image(&self) -> &'a [u8] {
        self.texture().map_or(&[], |t| t.image())
    }

    /// The width and height in inches the image is applied at; 0 when the
    /// model holds none.
    pub fn size(&self) -> [f64; 2] {
        self.texture().map_or([0.0; 2], |t| t.size())
    }

    /// Where the image is put in the container.
    pub fn transform(&self) -> Transform {
        Transform(self.image.transform)
    }

    /// The layer (tag).
    pub fn layer(&self) -> LayerId {
        self.model.layer_of_slot(self.image.layer)
    }

    /// Whether the image is hidden.
    pub fn hidden(&self) -> bool {
        self.image.hidden
    }

    /// Whether it casts shadows.
    pub fn casts_shadows(&self) -> bool {
        self.image.casts_shadows
    }

    /// Whether it receives shadows.
    pub fn receives_shadows(&self) -> bool {
        self.image.receives_shadows
    }

    /// The image's own name, empty when it has none.
    pub fn name(&self) -> &'a str {
        &self.own.name
    }

    /// The material painted on the image itself.
    pub fn material(&self) -> Option<MaterialId> {
        self.model.material_of_slot(self.own.material)
    }

    /// Whether it is locked.
    pub fn locked(&self) -> bool {
        self.own.locked
    }

    /// The image's identifier string, empty when it has none.
    pub fn guid(&self) -> &'a str {
        &self.own.guid
    }
}

/// `Debug` of a view: what it names, never the model it borrows.
macro_rules! view_debug {
    ($view:ident, $($field:literal: |$v:ident| $value:expr),+ $(,)?) => {
        impl std::fmt::Debug for $view<'_> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let mut out = f.debug_struct(stringify!($view));
                $(
                    let $v = self;
                    out.field($field, &$value);
                )+
                out.finish_non_exhaustive()
            }
        }
    };
}
pub(crate) use view_debug;

view_debug!(MaterialRef,
    "id": |v| v.model.material_at(v.position),
    "name": |v| v.name(),
    "color": |v| v.color(),
    "opacity": |v| v.opacity(),
);
view_debug!(TextureRef,
    "file_name": |v| v.file_name,
    "size": |v| v.size,
    "image_bytes": |v| v.image.len(),
);
view_debug!(LayerRef,
    "id": |v| v.model.layer_at(v.position),
    "name": |v| v.name(),
    "visible": |v| v.visible(),
    "color": |v| v.color(),
);
view_debug!(LayerFolderRef,
    "id": |v| v.model.folder_at(v.position),
    "name": |v| v.name(),
    "hidden": |v| v.hidden(),
);
view_debug!(DefinitionRef,
    "id": |v| v.id,
    "name": |v| v.name(),
    "kind": |v| v.kind(),
);
view_debug!(InstanceRef,
    "id": |v| v.id,
    "persistent_id": |v| v.persistent_id(),
    "name": |v| v.name(),
    "definition": |v| v.definition(),
    "transform": |v| v.transform(),
);
view_debug!(ImageRef,
    "persistent_id": |v| v.persistent_id(),
    "definition": |v| v.definition(),
    "transform": |v| v.transform(),
);
