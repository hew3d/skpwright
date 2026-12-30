//! Values a file holds where the writers emit a constant of
//! [`crate::constants`]. Each is kept beside its owner's print, written back
//! while the owner is as read, and counted in a note where a write does not
//! hold it.
//!
//! The 2021+ reader hands every owner it reads to a [`Reader`], which
//! compares the owner's tabled records; the builder writes the constants and
//! then puts the values kept in their places ([`Carried::place_constants`]).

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

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::entities::{Lists, TakenPlaces};
use super::{file_values, image_print, style_items_print, Carried, Kept, Print, Site};
use crate::archive_read::{Node, Rec};
use crate::archive_settings::ImagePrint;
use crate::archive_tree::Record;
use crate::budget::Budget;
use crate::builds::Row;
use crate::constants::{
    EntityKind, Handling, OwnerKind, Section, StreamField, Written, XmlDocument, ARCHIVE,
    HATCH_COLOUR, STREAM, XML,
};
use crate::model::RawModel;
use crate::pack::{pack_enum, pack_struct};
use crate::remove::Removal;
use crate::{Definition, Diagnostic, MatchPhoto, Material, Owner, Scene, Style};

/// A row of one of the three tables, by its place there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TableId {
    Archive(usize),
    Xml(usize),
    Stream(usize),
}

impl TableId {
    // bound: a `TableId` is built only from a position in its own table.
    #[allow(clippy::indexing_slicing)]
    pub(crate) fn class(self) -> &'static str {
        match self {
            TableId::Archive(i) => ARCHIVE[i].class,
            TableId::Xml(i) => XML[i].class,
            TableId::Stream(i) => STREAM[i].class,
        }
    }

    /// The row of the attribute (or, with `attribute` empty, the element)
    /// of `document`.
    // bound: every caller names a row of the XML table by a literal key.
    #[allow(clippy::panic)]
    pub(crate) fn xml(document: XmlDocument, element: &str, attribute: &str) -> TableId {
        let at = XML.iter().position(|r| {
            r.document == document && r.element == element && r.attribute == attribute
        });
        TableId::Xml(at.unwrap_or_else(|| panic!("no XML row for {element}@{attribute}")))
    }
}

/// Whose value it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ConstOwner {
    File,
    Scene(usize),
    Definition(usize),
    Material(usize),
    Layer(usize),
    Style(usize),
    Camera(Site),
    /// Every entity of the kind in the container of the definition at that
    /// index, or in the model's own. Its print is of the container and the
    /// whole list: the value of an entity moved to another container goes
    /// with it and is counted there, and is written again once the entity is
    /// back in the list as read.
    Entities {
        container: Option<usize>,
        kind: EntityKind,
    },
}

/// A value kept: its row, its owner, and its place in a list of the owner's
/// (a watermark, a line style, an entity); 0 where there is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ConstKey {
    pub(crate) table: TableId,
    pub(crate) owner: ConstOwner,
    pub(crate) ordinal: u32,
}

/// Where the places of a style's stroke images begin among its images: its
/// watermarks are before.
pub(crate) const STROKES: u32 = 0x1_0000;

/// Where the places begin of the values of entities taken out of a list that
/// goes on: past every place of an entity, so that none is written, and each
/// is counted while the list holds another.
const TAKEN: u32 = 0x8000_0000;

impl ConstKey {
    /// Whether the value is of a watermark of a style's list, or of the
    /// current view's when the file owns it.
    fn is_watermark(&self) -> bool {
        match self.table {
            TableId::Archive(i) => ARCHIVE.get(i).is_some_and(|r| r.path.contains(&WATERMARK)),
            TableId::Xml(i) => XML.get(i).is_some_and(|r| r.element == "screenimage"),
            TableId::Stream(i) => STREAM.get(i).is_some_and(|r| match r.field {
                StreamField::WatermarkZero | StreamField::WatermarkBackground => true,
                StreamField::DibQuality | StreamField::DibSubtype => {
                    r.owner == OwnerKind::Style && self.ordinal < STROKES
                }
                _ => false,
            }),
        }
    }

    /// Whether the owner is a list of entities.
    fn is_of_entities(&self) -> bool {
        matches!(self.owner, ConstOwner::Entities { .. })
    }

    /// How many places each entity of the owner's list has: a dimension has
    /// one for each anchor.
    fn places_each(&self) -> u32 {
        let dimension = matches!(
            self.owner,
            ConstOwner::Entities {
                kind: EntityKind::Dimension,
                ..
            }
        );
        match self.stream_field() {
            Some(StreamField::AnchorFour) if dimension => 2,
            _ => 1,
        }
    }

    /// The field, of a value of the stream container.
    fn stream_field(&self) -> Option<StreamField> {
        match self.table {
            TableId::Stream(i) => STREAM.get(i).map(|r| r.field),
            TableId::Archive(_) | TableId::Xml(_) => None,
        }
    }

    /// Whether `value` is a quality any JPEG may have, of a material that
    /// shares its image with the one that holds it: nothing unusual.
    fn is_shared_quality(&self, value: &[u8]) -> bool {
        self.stream_field() == Some(StreamField::DibQualityMaterial)
            && shared_quality(value).is_some()
    }
}

pub(super) type Constants = BTreeMap<ConstKey, Kept<Vec<u8>>>;

/// The other holders of an object that a value is of, each with its print as
/// read: a watermark that several styles, or a style and the current view,
/// list is kept under the first and outlives it.
pub(super) type Holders = BTreeMap<ConstKey, Vec<(ConstKey, Print)>>;

/// The place of the value of an entity after a removal, `None` where the
/// entity is taken.
pub(crate) type PlacesAfter = BTreeMap<ConstKey, Option<u32>>;

/// The keys of the values a write has written.
pub(crate) type Placed = BTreeSet<ConstKey>;

/// The quality `value` holds, up to 100.
fn shared_quality(value: &[u8]) -> Option<u32> {
    let quality = u32::from_le_bytes(value.try_into().ok()?);
    (quality <= 100).then_some(quality)
}

const WATERMARK: u16 = 0x2EE0;
const LINE_STYLE: u16 = 0x4076;
const PHOTO: u16 = 0x2904;
const SCENE: u16 = 0x7148;
const DEFINITION: u16 = 0x157C;
const LAYER: u16 = 0x3C8C;
const MATERIAL: u16 = 0x32C8;

// ---- prints

/// Of a scene, its persistent ids left out: the entities it hides and its
/// section planes go by their number, its layers by their names, so that an
/// id given anew or a layer removed elsewhere is no change of it. A new field
/// does not compile until it is taken or passed over here, as for the other
/// owners below.
fn scene_print(model: &RawModel, scene: &Scene) -> Print {
    let Scene {
        name,
        description,
        saved,
        stream_flags,
        camera,
        rendering,
        style,
        shadows,
        axes,
        hidden_entities,
        active_section_planes,
        hidden_layers,
        in_animation,
        thumbnail,
        match_photo,
    } = scene;
    let layers: Vec<_> = hidden_layers
        .iter()
        .map(|&i| model.layers.get(i).map(|l| &l.name))
        .collect();
    let photo = match_photo.as_ref().map(photo_print);
    Print::of(&(
        (name, description, saved, stream_flags, camera),
        (rendering.as_ref().map(Print::rendering), style, shadows),
        (axes, hidden_entities.len(), active_section_planes.len()),
        (layers, in_animation),
        (thumbnail.as_deref().map(image_print), photo),
    ))
}

fn photo_print(photo: &MatchPhoto) -> Print {
    let MatchPhoto {
        path,
        image,
        width,
        height,
        time,
        scale,
        points,
    } = photo;
    Print::of(&(
        (path, image_print(image), width, height),
        (time, scale, points),
    ))
}

/// Of the section planes of the model, in every container: their number, and
/// the name and the symbol of each, in their order.
fn sections_print(model: &RawModel) -> Print {
    let planes = model.geometry.iter().flat_map(|r| &r.sections);
    let names: Vec<_> = planes.map(|s| (&s.name, &s.symbol)).collect();
    Print::of(&(names.len(), names))
}

/// Of a definition; `map_index` is an id.
pub(crate) fn definition_print(definition: &Definition) -> Print {
    let Definition {
        name,
        guid,
        kind,
        description,
        source_path,
        behavior,
        timestamp,
        map_index: _,
        thumbnail,
        thumbnail_camera,
        point_m,
        twin: _,
        flag,
    } = definition;
    Print::of(&(
        (name, guid, kind, description, source_path, behavior),
        (timestamp, thumbnail.as_deref().map(image_print)),
        (thumbnail_camera, point_m, flag),
    ))
}

/// Of every field of a material, its image by length and CRC-32.
pub(super) fn material_print(material: &Material) -> Print {
    match material {
        Material::Solid {
            name,
            rgba,
            opacity,
            colorize_type,
        } => Print::of(&(name, rgba, opacity, colorize_type)),
        Material::Textured {
            name,
            texture,
            applied_size_in,
            jpeg_quality,
            image_bytes,
            avg_rgba,
            colorized,
            texture_avg_rgba,
            colorize_type,
            opacity,
        } => {
            let colour = (avg_rgba, texture_avg_rgba, colorized, colorize_type);
            let image = image_bytes.as_deref().map(image_print);
            Print::of(&(
                name,
                colour,
                opacity,
                texture,
                applied_size_in,
                jpeg_quality,
                image,
            ))
        }
    }
}

fn style_print(style: &Style) -> Print {
    Print::of(&(&style.name, &style.description, style_items_print(style)))
}

/// The print of the owner of `key` in `model`, `None` where the model has no
/// such owner. The file is always as read; a watermark of the current view,
/// which is the file's, goes by its own fields, since the list changes. A
/// list of entities is [`Prints::entities`]'s.
fn owner_print(model: &RawModel, key: &ConstKey) -> Option<Print> {
    match key.owner {
        ConstOwner::File if key.is_watermark() => {
            let watermark = model.watermarks.get(key.ordinal as usize)?;
            Some(file_values::watermark_fields(watermark))
        }
        ConstOwner::File => match key.stream_field() {
            Some(StreamField::DibQuality | StreamField::DibSubtype) => {
                file_image(model, key.ordinal).map(|b| Print::of(&image_print(b)))
            }
            Some(StreamField::TailCount) => Some(sections_print(model)),
            // The view shows the photo of the selected scene.
            Some(StreamField::ViewPhoto) => {
                let scene = model.scenes.get(model.selected_scene?)?;
                let photo = scene.match_photo.as_ref()?;
                Some(Print::of(&(&scene.name, photo_print(photo))))
            }
            _ => Some(Print::of(&())),
        },
        ConstOwner::Material(i) if key.stream_field() == Some(StreamField::DibSubtype) => {
            match model.materials.get(i)? {
                Material::Textured { image_bytes, .. } => {
                    image_bytes.as_deref().map(|b| Print::of(&image_print(b)))
                }
                Material::Solid { .. } => None,
            }
        }
        ConstOwner::Scene(i) => model.scenes.get(i).map(|s| scene_print(model, s)),
        ConstOwner::Definition(i) => model.definitions.get(i).map(definition_print),
        ConstOwner::Material(i) => model.materials.get(i).map(material_print),
        ConstOwner::Layer(i) => model.layers.get(i).map(Print::of),
        ConstOwner::Style(i) => model.styles.get(i).map(style_print),
        ConstOwner::Camera(site) => super::camera_print(model, site),
        ConstOwner::Entities { .. } => None,
    }
}

/// The image of the file at `place`: its thumbnail, its preview, or a stroke
/// image of the current style, which is written as the active one's.
fn file_image(model: &RawModel, place: u32) -> Option<&[u8]> {
    match place {
        0 => model.thumbnail.as_deref(),
        1 => model.preview.as_deref(),
        _ => {
            let style = model.styles.get(model.active_style.unwrap_or(0))?;
            let k = place.checked_sub(STROKES)? as usize;
            style.strokes.as_ref()?.images.get(k).map(Vec::as_slice)
        }
    }
}

/// The prints of the owners asked for, each taken once.
pub(super) struct Prints<'a> {
    model: &'a RawModel,
    held: BTreeMap<ConstOwner, Option<Print>>,
    /// Of lists of entities, with the number of them.
    entities: BTreeMap<ConstOwner, Option<(Print, usize)>>,
    lists: Option<Lists>,
}

impl<'a> Prints<'a> {
    pub(super) fn new(model: &'a RawModel) -> Prints<'a> {
        Prints {
            model,
            held: BTreeMap::new(),
            entities: BTreeMap::new(),
            lists: None,
        }
    }

    /// The print of a list of entities and their number, `None` for a list
    /// with none.
    fn entities(&mut self, owner: ConstOwner) -> Option<(Print, usize)> {
        let ConstOwner::Entities { container, kind } = owner else {
            return None;
        };
        let (model, lists) = (self.model, &mut self.lists);
        *(self.entities.entry(owner)).or_insert_with(|| {
            let lists = lists.get_or_insert_with(|| Lists::of(model));
            let (print, len) = lists.print(model, container, kind)?;
            // Lists alike in two containers are not one list.
            let map = lists.map_of(model, container)?;
            Some((Print::of(&(map, print.0)), len))
        })
    }

    /// Whether the model holds the owner of `key`, as read or not.
    fn has_owner(&mut self, key: &ConstKey) -> bool {
        match key.owner {
            ConstOwner::Entities { .. } => self.entities(key.owner).is_some(),
            _ => self.of(key).is_some(),
        }
    }

    /// The print of the owner of `key`, `None` where the model does not hold
    /// it, or an entity at that place of its list.
    pub(super) fn of(&mut self, key: &ConstKey) -> Option<Print> {
        // Of these the print is of a part that goes by the field.
        if key.owner == ConstOwner::File || key.stream_field() == Some(StreamField::DibSubtype) {
            return owner_print(self.model, key);
        }
        if let ConstOwner::Entities { .. } = key.owner {
            let (print, len) = self.entities(key.owner)?;
            let len = (key.places_each() as usize).saturating_mul(len);
            return ((key.ordinal as usize) < len).then_some(print);
        }
        let model = self.model;
        *(self.held.entry(key.owner)).or_insert_with(|| owner_print(model, key))
    }
}

// ---- reading

/// The record that an owner of the 2021+ container is read from, which the
/// paths of its rows start with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Base {
    Top,
    LineStyle,
    ViewCamera,
    SceneCamera,
    DefinitionCamera,
    Scene,
    Photo,
    Definition,
    Material,
    Layer,
    Meta,
}

impl Base {
    const ALL: [Base; 11] = [
        Base::Top,
        Base::LineStyle,
        Base::ViewCamera,
        Base::SceneCamera,
        Base::DefinitionCamera,
        Base::Scene,
        Base::Photo,
        Base::Definition,
        Base::Material,
        Base::Layer,
        Base::Meta,
    ];

    fn path(self) -> (&'static [u16], OwnerKind) {
        match self {
            Base::Top => (&[0x01F4], OwnerKind::File),
            Base::LineStyle => (
                &[0x01F4, 0x0208, 0x4074, 0x4075, LINE_STYLE],
                OwnerKind::File,
            ),
            Base::ViewCamera => (&[0x01F4, 0x01FA, 0x34BC], OwnerKind::Camera),
            Base::SceneCamera => (
                &[0x01F4, 0x0207, 0x6D60, 0x6D61, SCENE, 0x714A, 0x34BC],
                OwnerKind::Camera,
            ),
            Base::DefinitionCamera => (
                &[
                    0x01F4, 0x01F9, 0x1770, 0x1771, DEFINITION, 0x1585, 0x251C, 0x251D, 0x34BC,
                ],
                OwnerKind::Camera,
            ),
            Base::Scene => (&[0x01F4, 0x0207, 0x6D60, 0x6D61, SCENE], OwnerKind::Scene),
            Base::Photo => (&[0x01F4, 0x0201, PHOTO], OwnerKind::Scene),
            Base::Definition => (
                &[0x01F4, 0x01F9, 0x1770, 0x1771, DEFINITION],
                OwnerKind::Definition,
            ),
            Base::Material => (
                &[0x01F4, 0x01F7, 0x30D4, 0x30D5, MATERIAL],
                OwnerKind::Material,
            ),
            Base::Layer => (&[0x01F4, 0x01F8, 0x3A98, 0x3A99, LAYER], OwnerKind::Layer),
            Base::Meta => (&[0x0064], OwnerKind::File),
        }
    }

    /// The rows compared at this record, each by its place in the table and
    /// its path below the record. The line styles are compared one by one.
    fn rows(self) -> Vec<(usize, &'static [u16])> {
        let (base, owner) = self.path();
        (ARCHIVE.iter().enumerate())
            .filter(|(_, r)| r.owner == owner && r.written != Written::Derived)
            .filter(|(_, r)| self != Base::Top || !r.path.contains(&LINE_STYLE))
            .filter_map(|(i, r)| Some((i, r.path.strip_prefix(base)?)))
            .filter(|(_, below)| !below.is_empty())
            .collect()
    }
}

/// The first child record `tag` of a payload, read up to the first damaged
/// record header.
fn child(r: Rec<'_>, tag: u16) -> Option<Rec<'_>> {
    let mut at = 0;
    loop {
        r.budget.charge(1).ok()?;
        let &[t0, t1, l0, l1, l2, l3] = r.data.get(at..)?.first_chunk::<6>()?;
        let len = u32::from_le_bytes([l0, l1, l2, l3]) as usize;
        let start = at.checked_add(6)?;
        let end = start.checked_add(len)?;
        let data = r.data.get(start..end)?;
        if u16::from_le_bytes([t0, t1]) == tag {
            let off = r.off.saturating_add(start);
            let budget = r.budget;
            return Some(Rec {
                tag,
                data,
                off,
                budget,
            });
        }
        at = end;
    }
}

/// The first record at `path` below `node`.
fn below<'a>(node: &Node<'a>, path: &[u16]) -> Option<Rec<'a>> {
    let (&first, rest) = path.split_first()?;
    rest.iter().try_fold(node.get(first)?, |r, &t| child(r, t))
}

/// The tabled values of a `material.xml`, each where the document has it.
#[derive(Debug, Default)]
pub(crate) struct MaterialXml {
    pub(crate) kind: Option<String>,
    pub(crate) has_texture: Option<String>,
    pub(crate) colorize_type: Option<String>,
    pub(crate) workflow: Option<String>,
    pub(crate) image_id: Option<String>,
    /// The `pbrMR` element.
    pub(crate) pbr: Option<String>,
    /// The dictionary block.
    pub(crate) dictionaries: Option<String>,
}

/// The tabled values of a `style.xml`.
#[derive(Debug, Default)]
pub(crate) struct StyleXml {
    /// `info_found` of each watermark, in their order.
    pub(crate) info_found: Vec<Option<String>>,
    /// The `id` of each stroke image, in their order.
    pub(crate) stroke_ids: Vec<Option<String>>,
    /// Item 7019, from its start tag to its end tag.
    pub(crate) hatch_item: Option<String>,
}

/// The values that differ from the tables, gathered while a 2021+ file is
/// read.
pub(crate) struct Reader {
    /// The rows of each [`Base`], in the order of `Base::ALL`.
    rows: Vec<Vec<(usize, &'static [u16])>>,
    /// Each value kept and the offset of its record, 0 outside `model.dat`.
    kept: BTreeMap<ConstKey, (usize, Vec<u8>)>,
    /// The other keys of a value kept, whose object they share.
    shared: BTreeMap<ConstKey, Vec<ConstKey>>,
    lost: Vec<Diagnostic>,
}

/// The diagnostic for a value of the site `class` that is not kept.
fn another_value(class: &str, at: usize, bytes: usize) -> Diagnostic {
    Diagnostic::Skipped {
        class: format!("{class} holds another value"),
        at,
        bytes,
    }
}

/// Charge the value of `r` before it is kept, or a report of it made.
fn charge_kept(r: &Rec<'_>) -> Result<(), crate::Error> {
    r.budget.reserve(crate::archive_catalogue::SKIPPED)?;
    r.budget.copy(r.data.len())
}

impl Reader {
    pub(crate) fn new() -> Reader {
        Reader {
            rows: Base::ALL.map(Base::rows).into(),
            kept: BTreeMap::new(),
            shared: BTreeMap::new(),
            lost: Vec::new(),
        }
    }

    /// Keep `value` for `keys`, which share the object that holds it: under
    /// the first, and under the next when that one is gone.
    pub(crate) fn keep_shared(&mut self, keys: &[ConstKey], at: usize, value: &[u8]) {
        let Some((&first, others)) = keys.split_first() else {
            return;
        };
        if !others.is_empty() && !self.kept.contains_key(&first) {
            self.shared.insert(first, others.to_vec());
        }
        self.keep(first, at, value);
    }

    /// Keep `value`, read at `at`.
    pub(crate) fn keep(&mut self, key: ConstKey, at: usize, value: &[u8]) {
        match self.kept.entry(key) {
            Entry::Vacant(place) => {
                place.insert((at, value.to_vec()));
            }
            // One place in the written file for two values.
            Entry::Occupied(_) => self.report(key.table.class(), at, value.len()),
        }
    }

    /// A value of the site `class` that is not kept.
    pub(crate) fn report(&mut self, class: &str, at: usize, bytes: usize) {
        self.lost.push(another_value(class, at, bytes));
    }

    /// A texture placement's value that is not kept: on an edge, or on a
    /// face's second or later placement.
    pub(crate) fn lost_placement(&mut self, at: usize, bytes: usize) {
        self.lost.push(Diagnostic::Skipped {
            class: "undecoded placement".into(),
            at,
            bytes,
        });
    }

    /// Compare the tabled records of `owner`, read from `node`.
    pub(crate) fn compare(&mut self, base: Base, node: &Node<'_>, owner: ConstOwner, ordinal: u32) {
        let at = Base::ALL.iter().position(|b| *b == base).unwrap_or(0);
        let Some(rows) = self.rows.get_mut(at).map(std::mem::take) else {
            return;
        };
        // Rows side by side are often of one parent record.
        let mut parent: (&[u16], Option<Rec<'_>>) = (&[], None);
        for &(i, path) in &rows {
            let Some(row) = ARCHIVE.get(i) else {
                continue;
            };
            let Some((&tag, above)) = path.split_last() else {
                continue;
            };
            let held = if above.is_empty() {
                node.get(tag)
            } else {
                if parent.0 != above {
                    parent = (above, below(node, above));
                }
                parent.1.and_then(|r| child(r, tag))
            };
            let Some(r) = held else { continue };
            let same = match row.written {
                Written::Bytes(b) => r.data == b,
                Written::PerOrdinal(v) => v.get(ordinal as usize).is_some_and(|b| *b == r.data),
                Written::HatchBlock(b) => {
                    let mut block = b.to_vec();
                    let beside = [above, &[0x7373]].concat();
                    if let Some(c) = below(node, &beside).filter(|c| c.data.len() == 4) {
                        // The range and the record are both four bytes.
                        if let Some(colour) = block.get_mut(HATCH_COLOUR) {
                            colour.copy_from_slice(c.data);
                        }
                    }
                    r.data == block
                }
                Written::Absent => false,
                Written::FlagBits { .. } | Written::Derived => true,
            };
            if same {
                continue;
            }
            // Many owners can name one record.
            if charge_kept(&r).is_err() {
                break;
            }
            let start = if row.section == Section::MetaDat {
                0
            } else {
                r.record_at()
            };
            match row.handling {
                Handling::Carry => {
                    let table = TableId::Archive(i);
                    let key = ConstKey {
                        table,
                        owner,
                        ordinal,
                    };
                    self.keep(key, start, r.data);
                }
                Handling::ReportOnly => self.report(row.class, start, r.record_len()),
            }
        }
        if let Some(place) = self.rows.get_mut(at) {
            *place = rows;
        }
    }

    /// Compare the line styles of the file, `list` holding their records.
    /// The writer writes the stock ones in their order: one past them is
    /// lost, and so is another order of them.
    pub(crate) fn line_styles(&mut self, list: &Node<'_>) {
        let stock = crate::constants::archive_per_ordinal("constant 0x4076/0x4077");
        let all: Vec<Rec<'_>> = list.all(LINE_STYLE).collect();
        if let Some(r) = all.get(stock.len()) {
            let class = "constant line style list length";
            self.report(class, r.record_at(), r.record_len());
        }
        let first = all.get(..stock.len()).unwrap_or(&all);
        let places: Vec<Option<usize>> = first
            .iter()
            .map(|r| {
                let name = child(*r, 0x4077)?.data;
                stock.iter().position(|s| *s == name)
            })
            .collect();
        let distinct: BTreeSet<usize> = places.iter().flatten().copied().collect();
        let reordered =
            distinct.len() == stock.len() && !places.iter().copied().eq((0..stock.len()).map(Some));
        if let Some(r) = first.first().filter(|_| reordered) {
            let class = "constant line style list order";
            self.report(class, r.record_at(), r.record_len());
        }
        for (k, r) in first.iter().enumerate() {
            let Ok(node) = Node::of(*r) else { continue };
            let held = reordered.then(|| std::mem::take(&mut self.kept));
            // Under another order a style is written at its stock place.
            let stocked = places.get(k).copied().flatten();
            let place = stocked.filter(|_| reordered).unwrap_or(k);
            if let Ok(place) = u32::try_from(place) {
                self.compare(Base::LineStyle, &node, ConstOwner::File, place);
            }
            if let Some(held) = held {
                for (key, (at, value)) in std::mem::replace(&mut self.kept, held) {
                    self.report(key.table.class(), at, value.len().saturating_add(6));
                }
            }
        }
    }

    /// Compare the tabled records of `meta/meta.dat`.
    pub(crate) fn meta(&mut self, meta: &[u8], budget: &Budget) {
        let whole = Rec {
            tag: 0,
            data: meta,
            off: 0,
            budget,
        };
        if let Some(top) = child(whole, 0x0064) {
            let node = Node::of_lenient(top).0;
            self.compare(Base::Meta, &node, ConstOwner::File, 0);
        }
    }

    /// Compare an XML value with the literal of its row.
    pub(crate) fn xml(
        &mut self,
        (document, element, attribute): (XmlDocument, &str, &str),
        owner: ConstOwner,
        ordinal: u32,
        value: Option<&str>,
    ) {
        let table = TableId::xml(document, element, attribute);
        let TableId::Xml(row) = table else { return };
        let Some(rule) = XML.get(row) else { return };
        match value {
            Some(v) if rule.value != Some(v) => match rule.handling {
                Handling::Carry => {
                    let key = ConstKey {
                        table,
                        owner,
                        ordinal,
                    };
                    self.keep(key, 0, v.as_bytes());
                }
                Handling::ReportOnly => self.report(rule.class, 0, v.len()),
            },
            _ => {}
        }
    }

    /// Compare the mark `0x32ca` of each material, by its index, with the
    /// one its place in the model gives it.
    pub(crate) fn image_marks(&mut self, model: &RawModel, marks: &[(usize, Rec<'_>)]) {
        if marks.is_empty() {
            return;
        }
        let row = (ARCHIVE.iter()).position(|r| r.class == "constant 0x32c8/0x32ca");
        let Some(row) = row else { return };
        let shown = crate::stream_build::image_materials(model);
        for &(index, mark) in marks {
            if mark.data != [u8::from(shown.contains(&index))] {
                let key = ConstKey {
                    table: TableId::Archive(row),
                    owner: ConstOwner::Material(index),
                    ordinal: 0,
                };
                // The record can be of any length.
                if charge_kept(&mark).is_err() {
                    return;
                }
                self.keep(key, mark.off.saturating_sub(6), mark.data);
            }
        }
    }

    /// Compare the photo records of `0x0201`, each for the scenes that name
    /// it: `photos` holds the id of each scene's.
    pub(crate) fn photos(&mut self, top: &Node<'_>, photos: &[(usize, u32)]) {
        if photos.is_empty() {
            return;
        }
        let Some(list) = top.get(0x0201) else { return };
        let records: BTreeMap<u32, Node<'_>> = (Node::of_lenient(list).0.all(PHOTO))
            .filter_map(|r| Node::of(r).ok())
            .filter_map(|n| Some((crate::archive_read::entity_id(&n).ok()?, n)))
            .collect();
        for &(scene, id) in photos {
            if let Some(n) = records.get(&id) {
                self.compare(Base::Photo, n, ConstOwner::Scene(scene), 0);
            }
        }
    }

    /// Compare the document of the material at `owner`. A textured one's
    /// type is its colorizing.
    pub(crate) fn material(&mut self, xml: &MaterialXml, owner: ConstOwner, solid: bool) {
        use XmlDocument::Material as D;
        if solid {
            self.xml((D, "material", "type"), owner, 0, xml.kind.as_deref());
        } else {
            self.xml((D, "image", "id"), owner, 0, xml.image_id.as_deref());
        }
    }

    /// Compare the document of a layer's color material. Its workflow
    /// and physically based block are written from no value of the layer; its
    /// dictionaries are kept as text, the public model having no owner for
    /// them. A layer has no texture, so the type and the flag of a
    /// `textured` one, which say it has, are lost with it.
    pub(crate) fn layer_material(&mut self, xml: &MaterialXml, owner: ConstOwner, textured: bool) {
        use XmlDocument::LayerMaterial as D;
        for (attribute, value) in [
            ("type", &xml.kind),
            ("hasTexture", &xml.has_texture),
            ("colorizeType", &xml.colorize_type),
        ] {
            let place = (D, "material", attribute);
            match value {
                Some(v) if textured && attribute != "colorizeType" => {
                    let TableId::Xml(row) = TableId::xml(D, "material", attribute) else {
                        continue;
                    };
                    let Some(rule) = XML.get(row) else { continue };
                    if rule.value != Some(v.as_str()) {
                        self.report(rule.class, 0, v.len());
                    }
                }
                _ => self.xml(place, owner, 0, value.as_deref()),
            }
        }
        let workflow = xml.workflow.as_deref().filter(|w| *w != "0");
        self.xml((D, "material", "workflow"), owner, 0, workflow);
        let block = (xml.pbr.as_deref()).filter(|b| !crate::archive_xml::is_plain_pbr(b));
        self.xml((D, "pbrMR", ""), owner, 0, block);
        let dictionaries = xml.dictionaries.as_deref();
        self.xml((D, "AttributeDictionaries", ""), owner, 0, dictionaries);
    }

    /// Compare a style document's structured items.
    pub(crate) fn style(&mut self, xml: &StyleXml, document: XmlDocument, owner: ConstOwner) {
        for (k, found) in xml.info_found.iter().enumerate() {
            let place = (document, "screenimage", "info_found");
            if let Ok(k) = u32::try_from(k) {
                self.xml(place, owner, k, found.as_deref());
            }
        }
        // The strokes' images are numbered from 1.
        for (k, id) in xml.stroke_ids.iter().enumerate() {
            let other = (id.as_deref()).filter(|id| id.parse::<usize>() != Ok(k.saturating_add(1)));
            self.xml((document, "image", "id"), owner, 0, other);
        }
        let Some(item) = &xml.hatch_item else { return };
        if document == XmlDocument::ListStyle {
            let item = format!("    {item}\n");
            self.xml((document, "item[7019]", ""), owner, 0, Some(&item));
        } else {
            let a = crate::archive_read::xml_attrs(item, ":hatch_pattern_settings ");
            let value = a.as_ref().and_then(|a| a.get("hasTexture"));
            let place = (document, "hatch_pattern_settings", "hasTexture");
            self.xml(place, owner, 0, value.map(String::as_str));
        }
    }

    /// Compare the word `0x2ee2` of each watermark record of `0x0203`. A
    /// record belongs to the styles that list its watermark and to the
    /// current view, the first of them before the others. Records of one name
    /// and image are written as one: where their words differ, those that are
    /// not the usual one are reported.
    pub(crate) fn watermarks(
        &mut self,
        top: &Node<'_>,
        zip: &dyn crate::zip::Entries,
        model: &RawModel,
    ) {
        const PATH: [u16; 6] = [0x01F4, 0x0203, 0x2CEC, 0x2CED, WATERMARK, 0x2EE2];
        let Some((row, constant)) = (ARCHIVE.iter().enumerate())
            .find(|(_, r)| r.path == PATH)
            .and_then(|(i, r)| match r.written {
                Written::Bytes(b) => Some((i, b)),
                _ => None,
            })
        else {
            return;
        };
        let Some(list) = below(top, &PATH[1..4]) else {
            return;
        };
        let odd: Vec<Rec<'_>> = (Node::of_lenient(list).0.all(WATERMARK))
            .filter_map(|r| child(r, 0x2EE2))
            .filter(|r| r.data != constant)
            .collect();
        if odd.is_empty() {
            return;
        }
        // The name and image of each odd record, by the offset of its word,
        // and those of records whose words differ.
        let odd_at: BTreeSet<usize> = odd.iter().map(|r| r.off).collect();
        let mut named: HashMap<usize, (String, Option<ImagePrint>)> = HashMap::new();
        let mut words: HashMap<(String, Option<ImagePrint>), Option<&[u8]>> = HashMap::new();
        let mut differ: HashSet<(String, Option<ImagePrint>)> = HashSet::new();
        for (node, name, image) in crate::archive_settings::watermark_records(top, zip) {
            // The name is copied for the record, its word and a difference.
            if (zip.budget().copy(name.len().saturating_mul(3))).is_err() {
                return;
            }
            let word = node.get(0x2EE2);
            let mark = (name, image);
            if let Some(r) = word.filter(|r| odd_at.contains(&r.off)) {
                named.insert(r.off, mark.clone());
            }
            let word = word.map(|r| r.data);
            if *words.entry(mark.clone()).or_insert(word) != word {
                differ.insert(mark);
            }
        }
        named.retain(|_, mark| !differ.contains(mark));
        let names: HashSet<&str> = named.values().map(|(name, _)| name.as_str()).collect();
        // Where each watermark of such a name is listed, once for a list.
        let mut listed: HashMap<(&str, Option<ImagePrint>), Vec<ConstKey>> = HashMap::new();
        let styles = (model.styles.iter().enumerate())
            .map(|(i, s)| (ConstOwner::Style(i), &s.watermarks))
            .chain([(ConstOwner::File, &model.watermarks)]);
        for (owner, list) in styles {
            for (k, w) in list.iter().enumerate() {
                if !names.contains(w.name.as_str()) {
                    continue;
                }
                let image = w.image_bytes.as_deref().map(image_print);
                let keys = listed.entry((&w.name, image)).or_default();
                if keys.last().is_none_or(|key| key.owner != owner) {
                    let Ok(ordinal) = u32::try_from(k) else {
                        continue;
                    };
                    keys.push(ConstKey {
                        table: TableId::Archive(row),
                        owner,
                        ordinal,
                    });
                }
            }
        }
        for r in odd {
            // The word can be of any length.
            if charge_kept(&r).is_err() {
                return;
            }
            let record = named.get(&r.off);
            let keys = record.and_then(|(name, image)| listed.get(&(name.as_str(), *image)));
            match keys {
                Some(keys) => self.keep_shared(keys, r.record_at(), r.data),
                None => {
                    let class = TableId::Archive(row).class();
                    self.report(class, r.record_at(), r.record_len());
                }
            }
        }
    }

    /// Hand the values to `carried`, each beside the print of its owner in
    /// `model`, and give the diagnostics: one for each class kept, and those
    /// of what is lost. A value whose owner the model did not take, the
    /// section being damaged, is dropped; the damage is reported.
    pub(crate) fn finish(self, model: &RawModel, carried: &mut Carried) -> Vec<Diagnostic> {
        struct Seen {
            class: &'static str,
            first: usize,
            offsets: BTreeSet<usize>,
            elsewhere: usize,
        }
        let mut seen: Vec<Seen> = Vec::new();
        let mut prints = Prints::new(model);
        let (mut lost, mut shared) = (self.lost, self.shared);
        for (key, (at, value)) in self.kept {
            let class = key.table.class();
            let Some(print) = prints.of(&key) else {
                // The entities of a container that was read are not in the
                // model where a definition before it has its id.
                // Of a stream file, neither is a style or a camera the
                // model does not take.
                if matches!(key.owner, ConstOwner::Entities { .. })
                    || matches!(key.table, TableId::Stream(_))
                {
                    lost.push(another_value(class, at, value.len().saturating_add(6)));
                }
                continue;
            };
            if key.is_shared_quality(&value) {
                carried.constants.insert(key, Kept { print, value });
                continue;
            }
            let i = seen.iter().position(|s| s.class == class);
            let i = i.unwrap_or_else(|| {
                seen.push(Seen {
                    class,
                    first: at,
                    offsets: BTreeSet::new(),
                    elsewhere: 0,
                });
                seen.len().saturating_sub(1)
            });
            // A record two owners share is one value.
            if let Some(seen) = seen.get_mut(i) {
                if at == 0 {
                    seen.elsewhere = seen.elsewhere.saturating_add(1);
                } else {
                    seen.offsets.insert(at);
                }
                seen.first = seen.first.min(at);
            }
            let others: Vec<_> = (shared.remove(&key).into_iter().flatten())
                .filter_map(|other| Some((other, prints.of(&other)?)))
                .collect();
            if !others.is_empty() {
                carried.constant_holders.insert(key, others);
            }
            carried.constants.insert(key, Kept { print, value });
        }
        let unusual = seen.into_iter().map(|s| Diagnostic::UnusualValue {
            class: s.class.to_string(),
            at: s.first,
            count: s.offsets.len().saturating_add(s.elsewhere),
        });
        unusual.chain(lost).collect()
    }
}

// ---- following a change, checking

impl Carried {
    /// Keep the constants whose owner is as read.
    pub(super) fn retain_constants(&mut self, model: &RawModel) {
        if self.constants.is_empty() {
            return;
        }
        let mut prints = Prints::new(model);
        self.constants
            .retain(|key, kept| prints.of(key) == Some(kept.print));
    }

    /// Move the constants with their owners after `taken` was taken out of
    /// the model. One of a watermark goes to the next that lists it, beside
    /// the print of that one as read; those of what is gone are dropped.
    /// The places in a list of entities are those `places` says; one of an
    /// entity taken goes past them ([`TAKEN`]).
    pub(super) fn cut_constants(&mut self, taken: &Removal, places: &PlacesAfter) {
        use ConstOwner as O;
        if self.constants.is_empty() {
            return;
        }
        let moved = |mut key: ConstKey| {
            key.owner = match key.owner {
                O::File => {
                    if key.is_watermark() {
                        let moved = taken.watermarks.moved(key.ordinal as usize)?;
                        key.ordinal = u32::try_from(moved).ok()?;
                    }
                    O::File
                }
                O::Scene(i) => O::Scene(taken.scenes.moved(i)?),
                O::Definition(i) => O::Definition(taken.definitions.moved(i)?),
                O::Material(i) => O::Material(taken.materials.moved(i)?),
                O::Layer(i) => O::Layer(taken.layers.moved(i)?),
                O::Style(i) => O::Style(taken.styles.moved(i)?),
                O::Camera(Site::View) => O::Camera(Site::View),
                O::Camera(Site::Scene(i)) => O::Camera(Site::Scene(taken.scenes.moved(i)?)),
                O::Camera(Site::Definition(i)) => {
                    O::Camera(Site::Definition(taken.definitions.moved(i)?))
                }
                O::Entities {
                    container: Some(i),
                    kind,
                } => O::Entities {
                    container: Some(taken.definitions.moved(i)?),
                    kind,
                },
                O::Entities { .. } => key.owner,
            };
            Some(key)
        };
        let mut holders = std::mem::take(&mut self.constant_holders);
        let mut gone = Vec::new();
        for (key, mut kept) in std::mem::take(&mut self.constants) {
            if let Some(&place) = places.get(&key) {
                let Some(mut now) = moved(key) else { continue };
                match place {
                    Some(place) => {
                        now.ordinal = place;
                        self.constants.insert(now, kept);
                    }
                    None => gone.push((now, kept)),
                }
                continue;
            }
            let others = holders.remove(&key).into_iter().flatten();
            let mut others = others.filter_map(|(other, print)| Some((moved(other)?, print)));
            let now = moved(key).or_else(|| {
                let (next, print) = others.next()?;
                kept.print = print;
                Some(next)
            });
            let Some(now) = now else { continue };
            let others: Vec<_> = others.collect();
            if !others.is_empty() {
                self.constant_holders.insert(now, others);
            }
            self.constants.insert(now, kept);
        }
        for (key, kept) in gone {
            self.park(key, kept);
        }
    }

    /// Put the value of an entity that is no longer in the list of `key` past
    /// the places of that list ([`TAKEN`]).
    fn park(&mut self, mut key: ConstKey, kept: Kept<Vec<u8>>) {
        let [first, last] = [TAKEN, u32::MAX].map(|ordinal| ConstKey { ordinal, ..key });
        let held = self.constants.range(first..=last).next_back();
        key.ordinal = held.map_or(TAKEN, |(k, _)| k.ordinal.saturating_add(1));
        self.constants.insert(key, kept);
    }

    /// Where the values of entities are after `taken` is taken out of
    /// `model`, which still holds it.
    pub(crate) fn places_after(&self, model: &RawModel, taken: &Removal) -> PlacesAfter {
        let mut out = PlacesAfter::new();
        let mut lists = None;
        let mut taken_places = TakenPlaces::new();
        for key in self.constants.keys().filter(|k| k.ordinal < TAKEN) {
            let ConstOwner::Entities { container, kind } = key.owner else {
                continue;
            };
            let lists = lists.get_or_insert_with(|| Lists::of(model));
            let each = key.places_each();
            let at = key.ordinal.checked_div(each).unwrap_or(0);
            let nth = key.ordinal.checked_rem(each).unwrap_or(0);
            let place = lists.place_after(
                model,
                taken,
                &mut taken_places,
                (container, kind),
                at as usize,
            );
            out.insert(
                *key,
                place.map(|p| {
                    let p = u32::try_from(p).unwrap_or(u32::MAX);
                    p.saturating_mul(each).saturating_add(nth)
                }),
            );
        }
        out
    }

    /// Move the values of a placement or an image with it from `from` to
    /// `now`, in another run of `model`, which has it there. Those after it
    /// in the list it left close up; those of the results of a procedure
    /// that count on after its new place make room. Each keeps its print, which
    /// no list of another container has.
    pub(crate) fn move_constants(&mut self, model: &RawModel, from: Owner, now: Owner) {
        self.shift_constants(model, Some(from), now);
    }

    /// Whether any constant is kept.
    pub(crate) fn has_constants(&self) -> bool {
        !self.constants.is_empty()
    }

    /// Make room for the placement added at the end of the run at `run`:
    /// before the results of a procedure, where its definition has one.
    /// The caller has asked [`has_constants`](Self::has_constants) and for
    /// the procedure.
    pub(crate) fn placement_added(&mut self, model: &RawModel, run: usize) {
        let Some(run_held) = model.geometry.get(run) else {
            return;
        };
        let last = run_held.placed.len().saturating_sub(1);
        self.shift_constants(model, None, Owner::Instance(run, last));
    }

    fn shift_constants(&mut self, model: &RawModel, from: Option<Owner>, now: Owner) {
        let kind = match now {
            Owner::Instance(..) => EntityKind::Instance,
            Owner::Image(..) => EntityKind::Image,
            _ => return,
        };
        let listed = |k: &ConstKey| {
            matches!(k.owner, ConstOwner::Entities { kind: of, .. } if of == kind)
                && k.ordinal < TAKEN
        };
        if !self.constants.keys().any(listed) {
            return;
        }
        let lists = Lists::of(model);
        let place = |owner| match owner {
            Owner::Instance(run, at) | Owner::Image(run, at) => {
                let container = lists.container_of(model, run)?;
                let at = u32::try_from(at).unwrap_or(u32::MAX);
                Some((ConstOwner::Entities { container, kind }, at))
            }
            _ => None,
        };
        let (from, now) = (from.and_then(place), place(now));
        let mut gone = Vec::new();
        for (mut key, kept) in std::mem::take(&mut self.constants) {
            if listed(&key) {
                if from == Some((key.owner, key.ordinal)) {
                    // A run that is no container's has no list to go to.
                    let Some(now) = now else {
                        gone.push((key, kept));
                        continue;
                    };
                    (key.owner, key.ordinal) = now;
                } else if from.is_some_and(|f| f.0 == key.owner && f.1 < key.ordinal) {
                    key.ordinal = key.ordinal.saturating_sub(1);
                } else if now.is_some_and(|n| n.0 == key.owner && n.1 <= key.ordinal) {
                    key.ordinal = key.ordinal.saturating_add(1);
                }
            }
            self.constants.insert(key, kept);
        }
        for (key, kept) in gone {
            self.park(key, kept);
        }
    }

    /// Keep the constants of the entities of `was` for `now`, which is `was`
    /// without some faces: `face` tells where that at a run and place went,
    /// `None` for one taken, whose constants go. One whose list was not as
    /// read stays as it is. The places of faces are taken from what `was`
    /// carries, since their removal has moved those here.
    pub(super) fn constants_outlast(
        &mut self,
        was: &RawModel,
        now: &RawModel,
        face: impl Fn(usize, usize) -> Option<usize>,
    ) {
        if !self.constants.keys().any(ConstKey::is_of_entities) {
            return;
        }
        let of_faces = |key: &ConstKey| {
            let kind = EntityKind::Face;
            matches!(key.owner, ConstOwner::Entities { kind: of, .. } if of == kind)
        };
        let lists = Lists::of(was);
        let (mut before, mut after) = (Prints::new(was), Prints::new(now));
        let others = std::mem::take(&mut self.constants).into_iter();
        let faces = was.carried.constants.iter().filter(|x| of_faces(x.0));
        let faces = faces.map(|(key, kept)| (*key, kept.clone()));
        for (mut key, mut kept) in others.filter(|x| !of_faces(&x.0)).chain(faces) {
            if key.is_of_entities() && before.of(&key) == Some(kept.print) {
                if let ConstOwner::Entities {
                    container,
                    kind: EntityKind::Face,
                } = key.owner
                {
                    let run = lists.run_of(was, container);
                    let Some(to) = run.and_then(|r| face(r, key.ordinal as usize)) else {
                        continue;
                    };
                    key.ordinal = u32::try_from(to).unwrap_or(u32::MAX);
                }
                if let Some(print) = after.of(&key) {
                    kept.print = print;
                }
            }
            self.constants.insert(key, kept);
        }
    }

    /// Drop the constants whose record the build `row` does not hold.
    pub(super) fn drop_constants_for(&mut self, row: &Row) {
        self.constants.retain(|key, _| match key.table {
            TableId::Archive(i) => ARCHIVE
                .get(i)
                .is_some_and(|c| c.gate.is_none_or(|rule| row.has(rule))),
            TableId::Xml(_) | TableId::Stream(_) => true,
        });
    }

    /// Whether every owner a constant is keyed by is one the model holds.
    pub(super) fn check_constants(&self, model: &RawModel) -> Result<(), String> {
        for key in self.constants.keys() {
            let (i, len, what) = match key.owner {
                ConstOwner::File | ConstOwner::Camera(Site::View) => continue,
                ConstOwner::Scene(i) | ConstOwner::Camera(Site::Scene(i)) => {
                    (i, model.scenes.len(), "scene")
                }
                ConstOwner::Definition(i)
                | ConstOwner::Camera(Site::Definition(i))
                | ConstOwner::Entities {
                    container: Some(i), ..
                } => (i, model.definitions.len(), "definition"),
                ConstOwner::Material(i) => (i, model.materials.len(), "material"),
                ConstOwner::Layer(i) => (i, model.layers.len(), "layer"),
                ConstOwner::Style(i) => (i, model.styles.len(), "style"),
                ConstOwner::Entities { .. } => continue,
            };
            if i >= len {
                return Err(format!(
                    "carried {what} constant is keyed {i}, past a list of {len}"
                ));
            }
        }
        Ok(())
    }

    /// The constants whose rows the ledger does not count from the file
    /// itself, by class.
    pub(super) fn undecoded_constants(&self, add: &mut dyn FnMut(&str, String)) {
        for (key, kept) in &self.constants {
            let counted = matches!(key.table, TableId::Archive(i)
            if ARCHIVE.get(i).is_some_and(|r| {
                matches!(r.written, Written::Bytes(_) | Written::Derived)
            }));
            if !counted && !key.is_shared_quality(&kept.value) {
                add(key.table.class(), format!("{:?}", kept.value));
            }
        }
    }
}

// ---- writing

/// Where the builder has put the owners whose records are not in the order
/// of the model's lists.
pub(crate) struct Places<'a> {
    /// The definitions in the order written.
    pub(crate) definitions: &'a [usize],
    /// The scene of each photo record.
    pub(crate) photos: &'a [usize],
    /// The watermark record of the watermark at an index of a style's list,
    /// or (`None`) of the current view's.
    pub(crate) watermark: &'a dyn Fn(Option<usize>, usize) -> Option<usize>,
}

/// The place in `list` of each index it holds, the first of one there twice.
fn inverse(list: &[usize]) -> HashMap<usize, usize> {
    let places = list.iter().enumerate().rev();
    places.map(|(at, &i)| (i, at)).collect()
}

/// [`Places`] by the index asked for.
struct Elements<'a> {
    definitions: HashMap<usize, usize>,
    photos: HashMap<usize, usize>,
    watermark: &'a dyn Fn(Option<usize>, usize) -> Option<usize>,
}

impl<'a> Elements<'a> {
    fn of(places: &Places<'a>) -> Elements<'a> {
        Elements {
            definitions: inverse(places.definitions),
            photos: inverse(places.photos),
            watermark: places.watermark,
        }
    }

    /// The list record the owner of `key` is an element of, and its place
    /// there; `None` for a record there is one of.
    fn element(&self, key: &ConstKey, path: &[u16]) -> Option<(u16, usize)> {
        let definition = |i: usize| self.definitions.get(&i).copied();
        let at = key.ordinal as usize;
        // A place that is not found is past the end of every list.
        let place = |tag: u16, at: Option<usize>| Some((tag, at.unwrap_or(usize::MAX)));
        match key.owner {
            ConstOwner::File if path.contains(&WATERMARK) => {
                place(WATERMARK, (self.watermark)(None, at))
            }
            ConstOwner::File if path.contains(&LINE_STYLE) => Some((LINE_STYLE, at)),
            ConstOwner::File | ConstOwner::Camera(Site::View) => None,
            ConstOwner::Scene(i) if path.contains(&PHOTO) => {
                place(PHOTO, self.photos.get(&i).copied())
            }
            ConstOwner::Scene(i) | ConstOwner::Camera(Site::Scene(i)) => Some((SCENE, i)),
            ConstOwner::Definition(i) | ConstOwner::Camera(Site::Definition(i)) => {
                place(DEFINITION, definition(i))
            }
            ConstOwner::Material(i) => Some((MATERIAL, i)),
            ConstOwner::Layer(i) => Some((LAYER, i)),
            ConstOwner::Style(i) => place(WATERMARK, (self.watermark)(Some(i), at)),
            // The builder places those of entities one by one.
            ConstOwner::Entities { .. } => place(0, None),
        }
    }
}

/// `value` in place of the first record at `path` below the records of
/// `data`; `None` where there is none.
fn replaced(data: &[u8], path: &[u16], value: &[u8]) -> Option<Vec<u8>> {
    let (&tag, rest) = path.split_first()?;
    let budget = Budget::unlimited();
    let whole = Rec {
        tag: 0,
        data,
        off: 0,
        budget: &budget,
    };
    let held = child(whole, tag)?;
    let new = match rest {
        [] => value.to_vec(),
        _ => replaced(held.data, rest, value)?,
    };
    let end = held.off.checked_add(held.data.len())?;
    let mut out = data.get(..held.off.checked_sub(4)?)?.to_vec();
    out.extend(u32::try_from(new.len()).ok()?.to_le_bytes());
    out.extend(new);
    out.extend(data.get(end..)?);
    Some(out)
}

impl Carried {
    /// Put the constants kept in their places in `top`, the finished record
    /// `0x01f4`. One whose record `top` does not hold is not placed.
    pub(crate) fn place_constants(
        &self,
        top: &mut Record,
        places: &Places<'_>,
        placed: &mut Placed,
    ) {
        if self.constants.is_empty() {
            return;
        }
        let elements = Elements::of(places);
        // Where the elements of each list are among the records beside them,
        // by the path of the list: a value replaced moves none.
        let mut lists: HashMap<&[u16], Vec<usize>> = HashMap::new();
        for (key, kept) in &self.constants {
            let TableId::Archive(i) = key.table else {
                continue;
            };
            let Some(row) = ARCHIVE.get(i) else {
                continue;
            };
            if row.section != Section::ModelDat || matches!(key.owner, ConstOwner::Entities { .. })
            {
                continue;
            }
            let mut element = elements.element(key, row.path);
            let Some(rest) = row.path.get(1..) else {
                continue;
            };
            let mut below = rest.iter().enumerate();
            let held = below.try_fold(&mut *top, |r, (depth, &tag)| {
                let kids = r.children_mut()?;
                match element {
                    Some((list, nth)) if list == tag => {
                        element = None;
                        let list_path = row.path.get(..depth.saturating_add(2))?;
                        let all = lists.entry(list_path).or_insert_with(|| {
                            let kids = kids.iter().enumerate();
                            kids.filter(|(_, k)| k.tag == tag).map(|x| x.0).collect()
                        });
                        kids.get_mut(*all.get(nth)?)
                    }
                    _ => kids.iter_mut().find(|k| k.tag == tag),
                }
            });
            if let Some(record) = held {
                *record = Record::leaf(record.tag, kept.value.clone());
                placed.insert(*key);
            }
        }
    }

    /// [`place_constants`](Self::place_constants) for the bytes of
    /// `meta/meta.dat`.
    pub(crate) fn place_meta_constants(&self, meta: &mut Vec<u8>, placed: &mut Placed) {
        for (key, kept) in &self.constants {
            let TableId::Archive(i) = key.table else {
                continue;
            };
            let Some(row) = ARCHIVE.get(i) else {
                continue;
            };
            if row.section == Section::MetaDat {
                if let Some(new) = replaced(meta, row.path, &kept.value) {
                    *meta = new;
                    placed.insert(*key);
                }
            }
        }
    }

    /// The XML value to write for `owner`: the one kept, else the literal of
    /// the row.
    pub(crate) fn xml_value(
        &self,
        (document, element, attribute): (XmlDocument, &str, &str),
        owner: ConstOwner,
        ordinal: u32,
    ) -> &str {
        let key = ConstKey {
            table: TableId::xml(document, element, attribute),
            owner,
            ordinal,
        };
        (self.constants.get(&key))
            .and_then(|k| std::str::from_utf8(&k.value).ok())
            .unwrap_or_else(|| crate::constants::xml_value(document, element, attribute))
    }

    /// The dictionary block kept for the material of the layer `owner`.
    pub(crate) fn layer_dictionaries(&self, owner: ConstOwner) -> Option<&str> {
        let key = ConstKey {
            table: TableId::xml(XmlDocument::LayerMaterial, "AttributeDictionaries", ""),
            owner,
            ordinal: 0,
        };
        std::str::from_utf8(&self.constants.get(&key)?.value).ok()
    }

    /// The XML values of `owner` in `document` that `written` says of an
    /// element and a place are in the document written.
    pub(crate) fn placed_xml(
        &self,
        document: XmlDocument,
        owner: ConstOwner,
        written: impl Fn(&str, usize) -> bool,
        placed: &mut Placed,
    ) {
        placed.extend(self.constants.keys().filter(|key| {
            matches!(key.table, TableId::Xml(i) if XML.get(i).is_some_and(|r| {
                r.document == document && written(r.element, key.ordinal as usize)
            })) && key.owner == owner
        }));
    }

    /// The keys of the constants held.
    #[cfg(test)]
    pub(crate) fn constant_keys(&self) -> impl Iterator<Item = &ConstKey> {
        self.constants.keys()
    }

    /// Whether a constant of a stream file is held.
    pub(crate) fn holds_stream_constants(&self) -> bool {
        let mut keys = self.constants.keys();
        keys.any(|key| matches!(key.table, TableId::Stream(_)))
    }

    /// The value kept for `field` of the owner `owner` of kind `kind`, at
    /// `ordinal` of its list, and its key.
    pub(crate) fn stream_constant(
        &self,
        field: StreamField,
        kind: OwnerKind,
        owner: ConstOwner,
        ordinal: u32,
    ) -> Option<(ConstKey, &[u8])> {
        let row = (STREAM.iter()).position(|r| r.field == field && r.owner == kind)?;
        let key = ConstKey {
            table: TableId::Stream(row),
            owner,
            ordinal,
        };
        Some((key, &self.constants.get(&key)?.value))
    }

    /// The quality of the image of the material at `index`, which the
    /// material shares with the one that holds it, and its key.
    pub(crate) fn shared_quality(&self, index: usize) -> Option<(ConstKey, u32)> {
        let owner = ConstOwner::Material(index);
        let field = StreamField::DibQualityMaterial;
        let (key, value) = self.stream_constant(field, OwnerKind::Material, owner, 0)?;
        Some((key, shared_quality(value)?))
    }

    /// How many constants held for `model` are not among those `placed` in
    /// the written file. One whose owner the model no longer has is not
    /// counted: what it described is gone.
    pub(super) fn constants_lost(&self, model: &RawModel, placed: &Placed) -> usize {
        let mut prints = Prints::new(model);
        (self.constants.keys())
            .filter(|key| !placed.contains(key) && prints.has_owner(key))
            .count()
    }
}

pack_enum!(TableId { 0 = Archive(row), 1 = Xml(row), 2 = Stream(row) });
pack_enum!(ConstOwner {
    0 = File, 1 = Scene(at), 2 = Definition(at), 3 = Material(at), 4 = Layer(at), 5 = Style(at),
    6 = Camera(site), 7 = Entities { container, kind },
});
pack_struct!(ConstKey {
    table,
    owner,
    ordinal
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::patch_constant;
    use crate::{Model, NoteKind, WriteOptions};

    /// One definition, one scene.
    const FILE: &str = "2027/g-page-elemvis.skp";

    fn patched(class: &str, ordinal: usize, value: &[u8]) -> Model {
        let path = format!("{}/../../corpus/{FILE}", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(path).unwrap();
        Model::parse(&patch_constant(&bytes, class, ordinal, value).unwrap()).unwrap()
    }

    fn owners(m: &Model) -> Vec<ConstOwner> {
        m.raw.carried.constants.keys().map(|k| k.owner).collect()
    }

    fn lost(m: &Model) -> Option<usize> {
        let options = WriteOptions::new()
            .release(m.release().unwrap())
            .unchecked();
        let notes = m.to_bytes(&options).unwrap().notes;
        let kind = NoteKind::CarriedValueReplaced(crate::CarriedFamily::Constant);
        notes.iter().find(|n| n.kind() == kind)?.count()
    }

    /// The definitions come before the model's own entities in `model.dat`.
    #[test]
    fn the_word_of_an_entity_container_is_of_its_definition_or_the_file() {
        for (ordinal, owner, dropped) in [
            (0, ConstOwner::Definition(0), Some(1)),
            (1, ConstOwner::File, None),
        ] {
            let mut m = patched("constant 0x1388/0x139e", ordinal, &[1]);
            assert_eq!(owners(&m), [owner]);
            assert_eq!(lost(&m), None);
            let id = m.definitions().next().unwrap();
            let mut d = m.definition_mut(id).unwrap();
            d.set_description("changed").unwrap();
            assert_eq!(lost(&m), dropped, "{owner:?}");
        }
    }

    /// The view's camera comes before the definitions, a scene's after them.
    #[test]
    fn a_thumbnail_cameras_value_follows_that_camera() {
        for class in ["constant 0x34bc/0x34c6", "constant 0x34bc/0x34c7"] {
            let mut m = patched(class, 1, &[9]);
            assert_eq!(owners(&m), [ConstOwner::Camera(Site::Definition(0))]);
            assert_eq!(lost(&m), None);
            let id = m.definitions().next().unwrap();
            let mut camera = m.definition(id).unwrap().thumbnail_camera().unwrap();
            camera.eye[2] += 1.0;
            let mut d = m.definition_mut(id).unwrap();
            d.set_thumbnail_camera(Some(camera)).unwrap();
            assert_eq!(lost(&m), Some(1), "{class}");
        }
    }

    #[test]
    fn a_plain_block_is_told_from_another_whatever_its_layout() {
        let block = crate::archive_xml::is_plain_pbr;
        assert!(!block("<mat:pbrMR xScale=\"1\" yScale=\"1\"></mat:pbrMR>"));
        let m = patched("constant layer material@workflow", 0, b"0");
        assert_eq!(m.diagnostics(), []);
    }

    /// A watermark record a removed style shares with the current view stays,
    /// and so does its word.
    #[test]
    fn a_shared_watermarks_word_outlives_the_style() {
        let path = "../../corpus/pairs/make2017/style-wm-pos-9.skp";
        let bytes = std::fs::read(format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let mut shared = Model::parse(&bytes).unwrap();
        shared.raw.styles[0].watermarks = shared.raw.watermarks.clone();
        let options = WriteOptions::new().release(crate::Release::R2026);
        let file = shared.to_bytes(&options).unwrap().bytes;
        let class = "constant 0x2ee0/0x2ee2";
        let mut m = Model::parse(&patch_constant(&file, class, 0, &[7]).unwrap()).unwrap();
        assert_eq!(owners(&m), [ConstOwner::Style(0)]);
        let style = m.styles().next().unwrap();
        m.remove_style(style).unwrap();
        assert_eq!(owners(&m), [ConstOwner::File]);
        assert_eq!(lost(&m), None);
        let out = m.to_bytes(&options).unwrap().bytes;
        assert_eq!(crate::patch::read_constant(&out, class, 0).unwrap(), [7]);
        let mut edited = m.clone();
        edited.raw.watermarks[0].blend = 0.25;
        assert_eq!(lost(&edited), Some(1));
        let mark = m.watermarks().next().unwrap();
        m.remove_watermark(mark).unwrap();
        assert_eq!((owners(&m), lost(&m)), (vec![], None));
    }

    /// Two records of one name and image are written as one. Where their
    /// words differ none is kept: which style lists which is not known, and a
    /// word would pass to a watermark that never held it.
    #[test]
    fn the_words_of_two_records_written_as_one_are_reported() {
        let path = "../../corpus/pairs/make2017/style-wm-pos-9.skp";
        let bytes = std::fs::read(format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let mut shared = Model::parse(&bytes).unwrap();
        shared.raw.styles[0].watermarks = shared.raw.watermarks.clone();
        let options = WriteOptions::new().release(crate::Release::R2026);
        let file = shared.to_bytes(&options).unwrap().bytes;
        let mut doc = crate::ArchiveDocument::open(&file).unwrap();
        let mut tree = doc.tree().unwrap();
        let mut list = &mut tree;
        for tag in [0x0203, 0x2CEC, 0x2CED] {
            let mut kids = list.children_mut().unwrap().iter_mut();
            list = kids.find(|r| r.tag == tag).unwrap();
        }
        let kids = list.children_mut().unwrap();
        let record = kids.iter().find(|r| r.tag == WATERMARK).unwrap().clone();
        kids.push(record);
        doc.set_tree(&tree);
        let file = doc.write().unwrap();
        let class = "constant 0x2ee0/0x2ee2";
        let usual = crate::patch::read_constant(&file, class, 0).unwrap();
        for (words, reports) in [
            ([Some(7), None], 1),
            ([None, Some(7)], 1),
            ([Some(7), Some(9)], 2),
        ] {
            let mut file = file.clone();
            for (k, word) in words.into_iter().enumerate() {
                if let Some(word) = word {
                    file = patch_constant(&file, class, k, &[word]).unwrap();
                }
            }
            let mut m = Model::parse(&file).unwrap();
            let skipped = (m.diagnostics().iter())
                .filter(
                    |d| matches!(d, Diagnostic::Skipped { class: c, .. } if c.starts_with(class)),
                )
                .count();
            let written = |m: &Model| {
                let out = m.to_bytes(&options.clone().unchecked()).unwrap().bytes;
                crate::patch::read_constant(&out, class, 0).unwrap()
            };
            let unedited = written(&m);
            let style = m.styles().next().unwrap();
            m.remove_style(style).unwrap();
            let without = written(&m);
            assert_eq!(
                (skipped, &unedited, &without),
                (reports, &usual, &usual),
                "{words:?}"
            );
        }
    }

    /// The document of a layer is written without a texture, so the type and
    /// the flag of a textured one are lost with it.
    #[test]
    fn a_textured_layers_type_and_flag_are_reported() {
        let path = "../../corpus/2026/layers.skp";
        let bytes = std::fs::read(format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let entry = "materials/Layer_Layer0/material.xml";
        let of = |bytes: &[u8]| {
            let doc = crate::ArchiveDocument::open(bytes).unwrap();
            String::from_utf8(doc.entry(entry).unwrap().to_vec()).unwrap()
        };
        let usual = of(&bytes);
        for (kind, texture) in [("1", true), ("2", true), ("2", false)] {
            let mut xml = usual.replace(" type=\"0\"", &format!(" type=\"{kind}\""));
            xml = xml.replace(" colorizeType=\"0\"", " colorizeType=\"1\"");
            if texture {
                xml = xml.replace(" hasTexture=\"0\"", " hasTexture=\"1\"");
                let element = "<mat:texture textureFilename=\"a.png\" xScale=\"1\" yScale=\"1\" avgColor=\"0\"></mat:texture></mat:material>";
                xml = xml.replace("</mat:material>", element);
            }
            let mut doc = crate::ArchiveDocument::open(&bytes).unwrap();
            doc.set_entry(entry, xml.into_bytes());
            let m = Model::parse(&doc.write().unwrap()).unwrap();
            let skipped = |name: &str| {
                let class = format!("constant layer material@{name} holds another value");
                let mut all = m.diagnostics().iter();
                all.any(|d| matches!(d, Diagnostic::Skipped { class: c, .. } if *c == class))
            };
            assert_eq!([skipped("type"), skipped("hasTexture")], [texture; 2]);
            assert!(!skipped("colorizeType"));
            let options = WriteOptions::new().release(crate::Release::R2026);
            let out = of(&m.to_bytes(&options).unwrap().bytes);
            let kept = if texture { "0" } else { kind };
            assert!(out.contains(&format!(" type=\"{kept}\"")), "{out}");
            assert!(out.contains(" hasTexture=\"0\""), "{out}");
            assert!(out.contains(" colorizeType=\"1\""), "{out}");
        }
    }

    /// A record `tag` holding `data`, as the archive frames it.
    fn framed(tag: u16, data: &[u8]) -> Vec<u8> {
        let mut out = tag.to_le_bytes().to_vec();
        out.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
        out.extend(data);
        out
    }

    /// The length of a value a damaged or crafted file can give a record.
    const LONG: usize = 1 << 20;

    #[test]
    fn a_long_image_mark_is_charged_before_it_is_kept() {
        let budget = crate::ReadOptions::new().memory(LONG as u64 / 2).budget();
        let value = vec![7; LONG];
        let mark = Rec {
            tag: 0x32CA,
            data: &value,
            off: 6,
            budget: &budget,
        };
        let mut reader = Reader::new();
        reader.image_marks(&Model::new().raw, &[(0, mark)]);
        assert!(reader.kept.is_empty());
        assert!(budget.check().is_err());
    }

    /// An archive of one image.
    struct OneImage(Budget);

    impl crate::zip::Entries for OneImage {
        fn budget(&self) -> &Budget {
            &self.0
        }
        fn read(&self, _: &str) -> Result<Option<Vec<u8>>, crate::Error> {
            Ok(Some(b"image".to_vec()))
        }
        fn list(&self) -> Vec<(String, usize)> {
            Vec::new()
        }
    }

    #[test]
    fn a_long_watermark_word_is_charged_before_it_is_kept() {
        let zip = OneImage(crate::ReadOptions::new().memory(LONG as u64 / 2).budget());
        let image = framed(0x2EE6, &framed(0x2328, &framed(0x232A, b"i.png")));
        let mark = [
            framed(0x2EE4, b"mark"),
            framed(0x2EE2, &vec![7; LONG]),
            image,
        ]
        .concat();
        let list = framed(0x2CED, &framed(WATERMARK, &mark));
        let top = framed(0x0203, &framed(0x2CEC, &list));
        let top = Rec {
            tag: 0x01F4,
            data: &top,
            off: 6,
            budget: &zip.0,
        };
        let mut model = Model::new().raw;
        model.watermarks.push(crate::Watermark {
            name: "mark".into(),
            image_bytes: Some(b"image".to_vec()),
            ..Default::default()
        });
        let top = Node::of(top).unwrap();
        let mut reader = Reader::new();
        reader.watermarks(&top, &zip, &model);
        assert!(reader.kept.is_empty());
        assert!(zip.0.check().is_err());
    }
}
