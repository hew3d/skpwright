//! The model of a stream-container file, read by the whole-file grammar
//! ([`crate::stream_file`], `docs/SKP_FORMAT.md` §2–§10): the file is read
//! once from its header to its last byte, every object in the place the
//! grammar gives it, and the model is built from what was read. Nothing
//! is searched for and nothing is calibrated: a material is a `CMaterial`
//! object, a scene is an element of the scene list, the root entities
//! are the model's entity list.
//!
//! The objects are collected as they are read ([`crate::stream_ar::Collected`]):
//! each as the [`Entity`] the mesh and the scene are built from, in the
//! store map slot the file gives it, and the records the settings are
//! read from — materials, layers, scenes, styles — as the grammar's own
//! typed records.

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

use crate::budget::Budget;
use crate::carried::{DefinitionLayer, Transparency};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::carchive::{Child, Slot};
use crate::entity::{DefMeta, DimensionBody, Entity, Ftc, RadialDimensionBody, TextBody};
use crate::model::Error;
use crate::settings::*;
use crate::stream_ar::{Collected, Frame, S16};
use crate::stream_file::{
    AttrVal, Axes17, Body, Camera17, Entry, File17, InstanceClass, Layer17, Pre, Ptr, Shadow17,
    Style17, StyleVal, Watermark17, ITEM_WATERMARKS,
};
use crate::stream_settings::Settings17;
use crate::twin::Twin;
use crate::walk2::{Continuous, DefSpan};
use crate::{AttrValue, Attribute, Image, Material, INCH, MAX_NESTING};

fn child(p: &Ptr) -> Child {
    match p.id() {
        Some(id) => Child::Obj(id as usize),
        None => Child::Null,
    }
}

/// The slot a drawing base names, as the model holds it: 0 for none, and
/// for a slot past what the model's 16 bits hold.
fn slot16(p: &Ptr) -> u16 {
    p.id().and_then(|id| u16::try_from(id).ok()).unwrap_or(0)
}

/// A drawing base's flags in the 2026 layout (§16.4).
fn flags(d: &crate::stream_file::Drawbase) -> u8 {
    (d.hidden != 0) as u8
        | ((d.casts_shadows != 0) as u8) << 1
        | ((d.receives_shadows != 0) as u8) << 2
        | ((d.soft != 0) as u8) << 3
        | ((d.smooth != 0) as u8) << 4
}

fn drawn(d: &crate::stream_file::Drawbase) -> crate::entity::Drawn {
    crate::entity::Drawn {
        material: slot16(&d.material),
        layer: slot16(&d.layer),
        hidden: d.hidden != 0,
        casts_shadows: d.casts_shadows != 0,
        receives_shadows: d.receives_shadows != 0,
    }
}

fn slot32(p: &Ptr) -> u32 {
    p.id().unwrap_or(0)
}

/// A byte offset as an entity holds it.
fn offset32(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The records kept beside the entities: what the settings, the
/// materials and the attributes are read from.
pub(crate) fn kept(b: &Body) -> bool {
    matches!(
        b,
        Body::Dib(_)
            | Body::Camera(_)
            | Body::Thumbnail(_)
            | Body::AttrContainer(_)
            | Body::AttrNamed(_)
            | Body::Material(_)
            | Body::Scene(_)
            | Body::Style(_)
            | Body::Watermark(_)
            | Body::BackgroundImage(_)
            | Body::SchemaZip(_)
            | Body::Def(_)
            | Body::Layer(_)
            | Body::LayerGroup(_)
            | Body::LineStyle(_)
            | Body::Font(_)
    )
}

/// The attribute container an object names in its preamble, or, for a
/// material, in its texture. A dictionary owns none of its own.
pub(crate) fn attributes_of(b: &Body) -> Option<u32> {
    // A nested dictionary names its container as any entity does; what it
    // holds is read with the dictionary.
    if matches!(b, Body::AttrNamed(_)) {
        return None;
    }
    if let Body::Material(m) = b {
        if let Some(id) = m.texture.as_ref().and_then(|t| t.attrs.id()) {
            return Some(id);
        }
    }
    b.pre()?.attrs.id()
}

/// An object as the entity the model is built from. In a release that
/// stores no persistent ids (§14) an entity's id is its store-map slot:
/// unique within the file and the same on every read of its bytes, so
/// what the model keys by id — scene visibility, annotation anchors,
/// in-place edits — holds.
pub(crate) fn entity(b: &Body, f: &Frame, release: crate::Release) -> Entity {
    let pid = |p: &Pre| if release.has_pids() { p.pid } else { f.id };
    match b {
        Body::VersionMap(v) => Entity::VersionMap {
            entries: v
                .iter()
                .filter(|(n, _)| n.text() != crate::stream_file::END_OF_VERSION_MAP)
                .map(|(n, s)| (n.text(), *s))
                .collect(),
        },
        Body::Dib(v) => Entity::Dib {
            subtype: v.subtype,
            at: f.marks[0].saturating_add(4),
            len: v.data.0.len(),
        },
        Body::Camera(v) => Entity::Camera {
            desc: v.description.text(),
        },
        Body::Thumbnail(v) => Entity::Thumbnail {
            camera: child(&v.camera),
            image: child(&v.image),
        },
        Body::AttrContainer(v) => Entity::AttrContainer {
            children: v.dictionaries.iter().map(child).collect(),
        },
        Body::AttrNamed(v) => Entity::AttrNamed {
            name: v.name.text(),
            entries: v.entries.len(),
        },
        Body::Material(v) => Entity::Material {
            pid: pid(&v.pre),
            name: v.name.text(),
            dib: v
                .texture
                .as_ref()
                .map(|t| child(&t.image))
                .unwrap_or(Child::Null),
        },
        Body::Layer(v) => Entity::Layer {
            pid: pid(&v.pre),
            name: v.name.text(),
            hidden: v.hidden != 0,
            rgba: v.rgba,
        },
        Body::Def(v) => Entity::ComponentDef {
            pid: pid(&v.space.pre),
            meta: Box::new(DefMeta {
                name: v.name.text(),
                desc: v.description.text(),
                source: v.source.text(),
                guid: hex(&v.guid),
                timestamp: v.timestamp,
                behavior: Behavior {
                    glues_to_surface: v.mid[28] != 0,
                    cuts_opening: v.mid[29] != 0,
                    glue_plane: u32::from_le_bytes([v.mid[30], v.mid[31], v.mid[32], v.mid[33]]),
                    always_faces_camera: v.mid[34] & 1 != 0,
                    shadows_face_sun: v.mid[34] & 2 != 0,
                    extra: u32::from_le_bytes([v.mid[35], v.mid[36], v.mid[37], v.mid[38]]),
                },
                flag: v.mid[0] != 0,
                point_in: definition_point(&v.mid),
            }),
            decl_index: (slot32(&v.space.active_layer) as usize).saturating_sub(1),
            count: v.space.entities.len(),
            entities: v.space.entities.iter().map(child).collect(),
        },
        Body::Vertex(v) => Entity::Vertex {
            pid: pid(&v.pre),
            x: v.p[0],
            y: v.p[1],
            z: v.p[2],
            at: offset32(f.marks[0]),
        },
        Body::Edge(v) => Entity::Edge {
            pid: pid(&v.pre),
            at: offset32(f.marks[0]),
            material: slot16(&v.drawbase.material),
            flags: flags(&v.drawbase),
            layer: slot16(&v.drawbase.layer),
            v0: child(&v.v0),
            v1: child(&v.v1),
            curve: child(&v.curve),
        },
        Body::EdgeUse(v) => Entity::EdgeUse {
            edge: child(&v.edge),
            dir: v.dir,
            parent: child(&v.parent),
        },
        Body::Loop(v) => Entity::Loop {
            outer: v.c[0] == 1,
            edge_uses: v.uses.iter().map(child).collect(),
        },
        Body::Face(v) => Entity::Face {
            pid: pid(&v.pre),
            at: offset32(f.marks[0]),
            front_material: slot16(&v.drawbase.material),
            back_material: slot16(&v.back_material),
            flags: flags(&v.drawbase),
            layer: slot16(&v.drawbase.layer),
            plane: Box::new(v.plane),
            loops: v.loops.iter().map(child).collect(),
            attrs: child(&v.pre.attrs),
        },
        Body::ArcCurve(v) => Entity::ArcCurve {
            pid: pid(&v.pre),
            params: Box::new(v.params),
        },
        Body::Curve(v) => Entity::Curve {
            pid: pid(&v.pre),
            members: v.members,
        },
        Body::Instance(v) if v.class == InstanceClass::Image => Entity::Image {
            pid: pid(&v.pre),
            defref: slot32(&v.definition),
            transform: Box::new(v.transform),
            hidden: v.drawbase.hidden != 0,
            layer: slot16(&v.drawbase.layer),
            flags: flags(&v.drawbase),
            material: slot16(&v.drawbase.material),
            more: Box::new(crate::entity::InstanceMore {
                name: v.name.text(),
                guid: v.guid,
                casts_shadows: v.drawbase.casts_shadows != 0,
                receives_shadows: v.drawbase.receives_shadows != 0,
                locked: v.drawbase.locked != 0,
            }),
        },
        Body::Instance(v) => Entity::InstancePlaced {
            pid: pid(&v.pre),
            defref: slot32(&v.definition),
            transform: Box::new(v.transform),
            tf_at: f.marks[1],
            drawbase_at: f.marks[0],
            hidden: v.drawbase.hidden != 0,
            layer: slot16(&v.drawbase.layer),
            material: slot16(&v.drawbase.material),
            is_group: v.class == InstanceClass::Group,
            more: Box::new(crate::entity::InstanceMore {
                name: v.name.text(),
                guid: v.guid,
                casts_shadows: v.drawbase.casts_shadows != 0,
                receives_shadows: v.drawbase.receives_shadows != 0,
                locked: v.drawbase.locked != 0,
            }),
        },
        Body::Relationship(v) => Entity::Relationship {
            pid: pid(&v.pre),
            a: child(&v.a),
            b: child(&v.b),
            next: Child::Null,
        },
        Body::Ftc(v) => {
            // Front matrix and extra, then the back ones.
            let [a0, a1, a2, a3, a4, a5, a6, a7, a8, b0, b1, b2, c0, c1, c2, c3, c4, c5, c6, c7, c8, d0, d1, d2] =
                v.k;
            Entity::FaceTextureCoords {
                pid: pid(&v.pre),
                ftc: Box::new(Ftc {
                    front: [a0, a1, a2, a3, a4, a5, a6, a7, a8],
                    front_extra: [b0, b1, b2],
                    back: [c0, c1, c2, c3, c4, c5, c6, c7, c8],
                    back_extra: [d0, d1, d2],
                    front_pins: v.front_pins.clone(),
                    back_pins: v.back_pins.clone(),
                    flags: v.flags,
                }),
            }
        }
        Body::Font(v) => Entity::Font {
            name: v.name.text(),
            bold: v.tail[0] != 0,
            italic: v.tail[1] != 0,
            size_pt: u32::from_le_bytes([v.tail[2], v.tail[3], v.tail[4], v.tail[5]]),
            model_height: v.tail[6] != 0,
            // A release before 6 holds no height: the default (§14).
            height_in: if release.font_tail_len() < 15 {
                10.0
            } else {
                let [.., h0, h1, h2, h3, h4, h5, h6, h7] = v.tail;
                f64::from_le_bytes([h0, h1, h2, h3, h4, h5, h6, h7])
            },
        },
        Body::RadialDimension(v) => Entity::RadialDimension {
            pid: pid(&v.pre),
            body: Box::new(RadialDimensionBody {
                drawn: drawn(&v.drawbase),
                arrow: if release.dimension_has_font() {
                    v.arrow
                } else {
                    crate::stream_build::DIMENSION_ARROW_UNSTORED
                },
                text_override: v.text.text(),
                font: child(&v.font),
                aligned: v.aligned != 0,
                edge: child(&v.edge),
                leader: v.leader,
                diameter: v.diameter != 0,
                arc: v.arc,
            }),
        },
        Body::Polyline(v) => Entity::Polyline {
            pid: pid(&v.pre),
            points_in: v.points.clone(),
            drawn: drawn(&v.drawbase),
        },
        Body::Dimension(v) => Entity::Dimension {
            pid: pid(&v.pre),
            body: Box::new(DimensionBody {
                drawn: drawn(&v.drawbase),
                arrow: if release.dimension_has_font() {
                    v.arrow
                } else {
                    crate::stream_build::DIMENSION_ARROW_UNSTORED
                },
                text_override: v.text.text(),
                font: child(&v.font),
                anchors: [
                    (v.start.kind, v.start.point, child(&v.start.entity)),
                    (v.end.kind, v.end.point, child(&v.end.entity)),
                ],
                paths: [
                    v.start.path.iter().map(child).collect(),
                    v.end.path.iter().map(child).collect(),
                ],
                seconds: [
                    (
                        child(&v.start.second),
                        v.start.second_path.iter().map(child).collect(),
                    ),
                    (
                        child(&v.end.second),
                        v.end.second_path.iter().map(child).collect(),
                    ),
                ],
                normal: v.normal,
                x_axis: v.x_axis,
                offset: v.offset,
                text_position: v.text_position,
                aligned: v.aligned != 0,
                variant: v.u,
                zero: v.zero,
            }),
        },
        Body::Text(v) => Entity::Text {
            pid: pid(&v.pre),
            body: Box::new(TextBody {
                drawn: drawn(&v.drawbase),
                content: v.content.text(),
                font: child(&v.font),
                screen_position: v.screen,
                anchor_kind: v.anchor.kind,
                anchor_point: v.anchor.point,
                anchor_entity: child(&v.anchor.entity),
                anchor_path: v.anchor.path.iter().map(child).collect(),
                anchor_second: child(&v.anchor.second),
                anchor_second_path: v.anchor.second_path.iter().map(child).collect(),
                leader_offset: v.leader_offset,
                view_direction: v.view_direction,
                leader: v.leader,
                arrow: v.arrow,
                leader_hidden: v.leader_shown == 0,
            }),
        },
        Body::SectionPlane(v) => Entity::SectionPlane {
            pid: pid(&v.pre),
            plane: v.plane,
            drawn: drawn(&v.drawbase),
            names: Box::new([text16(&v.names[0]), text16(&v.names[1])]),
        },
        Body::GuidePoint(v) => Entity::ConstructionPoint {
            pid: pid(&v.pre),
            points_in: Box::new([v.point, v.anchor]),
            drawn: drawn(&v.drawbase),
            flag: v.b,
        },
        Body::GuideLine(v) => Entity::ConstructionLine {
            pid: pid(&v.pre),
            params: Box::new(v.params),
            drawn: drawn(&v.drawbase),
            stipple: guide_stipple(&v.tail, release),
        },
        Body::Scene(_)
        | Body::Style(_)
        | Body::Watermark(_)
        | Body::BackgroundImage(_)
        | Body::LineStyle(_)
        | Body::LayerGroup(_)
        | Body::SchemaZip(_) => Entity::Other(b.class_name().to_string()),
    }
}

/// The three doubles after the first byte of a definition's middle.
fn definition_point(mid: &[u8; 43]) -> [f64; 3] {
    let [_, x0, x1, x2, x3, x4, x5, x6, x7, y0, y1, y2, y3, y4, y5, y6, y7, z0, z1, z2, z3, z4, z5, z6, z7, ..] =
        *mid;
    [
        [x0, x1, x2, x3, x4, x5, x6, x7],
        [y0, y1, y2, y3, y4, y5, y6, y7],
        [z0, z1, z2, z3, z4, z5, z6, z7],
    ]
    .map(f64::from_le_bytes)
}

/// What the grammar read of a file, for [`crate::Model`] to be built
/// from: the structure the entities are grouped by, and everything that
/// is no entity.
pub(crate) struct Read17 {
    /// The fields that hold another value than the one written.
    pub constants: crate::stream_constants::Gathered,
    /// Bytes of 0x80 and above in the strings of an 8-bit file (§2), of
    /// an unknown code page.
    pub high_bytes: usize,
    /// The strings are in the 8-bit form (§2).
    pub eight_bit: bool,
    /// The offset of the first of them.
    pub high_first: usize,
    pub walk: Continuous,
    pub materials: Vec<Material>,
    pub material_links: Vec<(u16, usize)>,
    /// The stored transparency of each of `materials`.
    pub material_transparency: Vec<crate::carried::Transparency>,
    pub attributes: Vec<Attribute>,
    pub images: Vec<Image>,
    pub settings: Settings17,
    /// The slot of the model's active layer.
    pub active_layer: Option<usize>,
    /// The slot of the current paint material.
    pub current_material: Option<usize>,
    /// The dictionaries of every object that holds any, by the object's
    /// slot, and the model's own (its space's, then its properties).
    pub dictionaries: Vec<(usize, Vec<crate::Dictionary>)>,
    /// The texture placements (§9) of each edge that holds any, by the edge's
    /// slot; a face's are read with its loops.
    pub edge_placements: HashMap<usize, Vec<crate::FaceTexture>>,
    /// The objects, by their slot, whose attribute container holds nothing.
    pub empty_containers: Vec<usize>,
    pub model_dictionaries: Vec<crate::Dictionary>,
    /// The dictionaries of the display settings record.
    pub rendering_dictionaries: Vec<crate::Dictionary>,
    /// The dictionaries of the document's settings and lists (§16.8):
    /// the lists, the styles, the axes, the shadow settings, the line
    /// styles, the scenes and their copies, and the layer folders.
    pub settings_dictionaries: Vec<(crate::Owner, Vec<crate::Dictionary>)>,
    /// Where dictionaries were left out (§10.5), and the level of the first:
    /// of the model and its settings, and of objects by their slot.
    pub dictionary_cuts: Vec<(crate::Owner, usize)>,
    pub slot_cuts: Vec<(usize, usize)>,
    /// The model's preview images.
    pub thumbnail: Option<Vec<u8>>,
    pub preview: Option<Vec<u8>>,
    /// Each definition's preview image and camera, by the definition's
    /// slot.
    pub definition_thumbnails: HashMap<usize, (Option<Vec<u8>>, Option<Camera>)>,
    pub classifications: Vec<crate::Classification>,
    /// The post-2017 features this release stores (2019: layer line
    /// styles, 2020: layer folders).
    pub features: crate::Features,
    /// Where bytes after the last record start, and how many.
    pub slack: Option<(usize, usize)>,
    /// The persistent ids of the materials, layers, styles and scenes.
    pub ids: crate::ObjectIds,
    /// The watermarks whose record holds the keep-aspect-ratio byte set
    /// while they are not stretched (§10.8).
    pub hidden_aspect: Vec<crate::carried::Print>,
    /// The materials and the watermarks whose image is a record of its own
    /// though an earlier one has the same bytes, and how many have: for each
    /// material of one name and image, in their order.
    pub image_copies: HashMap<crate::carried::Print, Vec<u32>>,
    /// The record of each watermark, by the style that lists it and its place
    /// there.
    pub watermark_records: Vec<((Option<usize>, usize), crate::carried::WatermarkRecord)>,
    /// The persistent id of each definition, by its object's slot.
    pub definition_pids: HashMap<usize, u32>,
    /// What the color material of each layer of the list stores beside its
    /// color, in list order.
    pub layer_colours: Vec<crate::carried::LayerColour>,
    /// The option sets (§10.5), in file order.
    pub option_sets: Vec<crate::stream_file::OptionSet>,
    /// The inventory of the early build of release 7, whose display blocks
    /// are release 6's (§14); `None` for any other file.
    pub early_map: Option<Vec<(String, u32)>>,
    /// The undecoded fields (D7), by the slots of their owners.
    pub opaque: Opaque17,
}

/// The undecoded fields of a stream file (D7, `carried::OpaqueField`) by
/// the slot of their owner, before the model they belong to is built.
#[derive(Debug, Default)]
pub(crate) struct Opaque17 {
    /// Each definition's own layer list (`None` for one that holds more
    /// than one layer, or one with an attribute container or a line style),
    /// and the middle of its body; by the definition's slot.
    pub definitions: HashMap<usize, (Option<DefinitionLayer>, [u8; 43])>,
    /// The material each definition's space names, by its index in the
    /// model; by the definition's slot.
    pub space_materials: HashMap<usize, usize>,
    /// The slots of the definitions each definition's space lists, where it
    /// lists any; by the definition's slot.
    pub space_definitions: HashMap<usize, Vec<usize>>,
    /// Each guide line's tail where it is not the writer's own, by slot.
    pub guide_tails: HashMap<usize, [u8; 4]>,
    /// The convexity byte of each loop, by its slot.
    pub loops: HashMap<u32, u8>,
    /// The slots of each face's loops in stored order, by the face's slot.
    pub face_loops: HashMap<usize, Vec<u32>>,
    /// The slots of the two edges each curve of a release before 4 points
    /// to (§14), by the curve's slot.
    pub curve_ends: HashMap<usize, [usize; 2]>,
}

/// Keep the undecoded fields of `body`, the object at slot `id`, that the
/// records do not keep: where an entity's value is not the writer's own.
pub(crate) fn collect_opaque(body: &Body, id: u32, release: crate::Release, out: &mut Opaque17) {
    match body {
        Body::Loop(l) => {
            out.loops.insert(id, l.c[1]);
        }
        Body::Face(f) => {
            let loops = f.loops.iter().filter_map(Ptr::id).collect();
            out.face_loops.insert(id as usize, loops);
        }
        Body::Curve(c) => collect_ends(&c.ends, id, out),
        Body::ArcCurve(c) => collect_ends(&c.ends, id, out),
        _ => {}
    }
    if let Body::GuideLine(g) = body {
        let stipple = guide_stipple(&g.tail, release);
        if release.guide_has_tail()
            && g.tail != crate::stream_defaults::guide_tail(stipple, release)
        {
            out.guide_tails.insert(id as usize, g.tail);
        }
    }
}

fn collect_ends(ends: &[Ptr; 2], id: u32, out: &mut Opaque17) {
    if let (Some(first), Some(last)) = (ends[0].id(), ends[1].id()) {
        out.curve_ends
            .insert(id as usize, [first as usize, last as usize]);
    }
}

/// Fill [`Opaque17::definitions`].
fn definition_fields(records: &Records<'_>, out: &mut Opaque17) {
    // Each layer is looked at once, whatever names it: whether it is kept.
    let mut seen: HashMap<u32, Option<Arc<Layer17>>> = HashMap::new();
    for (&id, b) in &records.held {
        let Body::Def(d) = b else {
            continue;
        };
        let null_active = d.space.active_layer == Ptr::Null;
        let entry = size_of::<(usize, (Option<DefinitionLayer>, [u8; 43]))>();
        if records.budget.copy(entry).is_err() {
            return;
        }
        let copy = match &d.space.layers[..] {
            [] if null_active => Some(DefinitionLayer {
                layer: None,
                null_active,
            }),
            [p] => (p.id())
                .and_then(|layer| {
                    let held = seen.entry(layer);
                    held.or_insert_with(|| definition_layer(layer, records))
                        .clone()
                })
                .map(|layer| DefinitionLayer {
                    layer: Some(layer),
                    null_active,
                }),
            _ => None,
        };
        out.definitions.insert(id as usize, (copy, d.mid));
    }
}

/// The layer at slot `id` as a definition's own is kept, its place in the
/// store cleared, which the writer assigns; `None` for one with an attribute
/// container or a line style. Any number of definitions can name one, so it
/// is held once.
fn definition_layer(id: u32, records: &Records<'_>) -> Option<Arc<Layer17>> {
    let Some(Body::Layer(l)) = records.get(&id) else {
        return None;
    };
    if l.style != Ptr::Null || l.pre.attrs != Ptr::Null {
        return None;
    }
    let units = (l.name.0.len())
        .saturating_add(l.internal.0.len())
        .saturating_add(l.empty.0.len());
    let held = size_of::<Layer17>().saturating_add(units.saturating_mul(2));
    records.budget.copy(held).ok()?;
    Some(Arc::new(Layer17 {
        zero: 0,
        ..(**l).clone()
    }))
}

/// The index of the material that the space of each definition names, by the
/// definition's slot ([`Opaque17::space_materials`]).
fn space_materials(ids: &[u32], records: &HashMap<u32, Body>) -> HashMap<usize, usize> {
    let materials = (ids.iter()).filter(|id| matches!(records.get(id), Some(Body::Material(_))));
    let index: HashMap<u32, usize> = materials.enumerate().map(|(k, &id)| (id, k)).collect();
    (records.iter())
        .filter_map(|(&id, b)| match b {
            Body::Def(d) => {
                let material = d.space.drawbase.material.id()?;
                Some((id as usize, *index.get(&material)?))
            }
            _ => None,
        })
        .collect()
}

/// The dash pattern of a guide line's tail. It is stored from 2018; a zero
/// (a guide the save left as it was, and every guide before 2018) is the
/// plain solid line (§14.5).
fn guide_stipple(tail: &[u8; 4], release: crate::Release) -> u16 {
    match u16::from_le_bytes([tail[0], tail[1]]) {
        0 => 0xFFFF,
        m if release >= crate::Release::R2018 => m,
        _ => 0xFFFF,
    }
}

/// Read a stream-container file by the grammar. An error names what does not fit:
/// a structure that is not decoded, a file of another release, a file
/// that is damaged.
///
/// What the model takes from the records is charged to `budget` where the
/// file can ask for it more than once: a copy of an image, a text or a list
/// that several pointers name, and a search of a list for each of another.
/// What is copied once is charged when its record is read. The functions
/// here have no error to give: one that is refused a charge leaves the
/// part out, and `read` ends with the error.
pub(crate) fn read(d: &[u8], budget: &Budget) -> Result<Read17, Error> {
    let read = read_records(d, budget);
    budget.check()?;
    read
}

/// The records of the file by slot, with the budget that the copies made
/// of them are charged to.
struct Records<'a> {
    held: HashMap<u32, Body>,
    budget: &'a Budget,
}

impl std::ops::Deref for Records<'_> {
    type Target = HashMap<u32, Body>;
    fn deref(&self) -> &HashMap<u32, Body> {
        &self.held
    }
}

fn read_records(d: &[u8], budget: &Budget) -> Result<Read17, Error> {
    let (f, c) = File17::collect_within(d, budget)?;
    let Collected {
        map,
        mut definitions,
        layer_folders,
        file,
        records,
        attributes: owned,
        mut opaque,
        constants,
        found,
        ..
    } = c;
    let records = Records {
        held: records,
        budget,
    };
    definition_fields(&records, &mut opaque);
    definitions.sort_by_key(|f| f.id);

    // A definition holds the slots from its own to the last assigned
    // while it was read, short of those of the definitions inside it.
    // The definitions are in slot order, so those inside one follow it
    // in the list and end where the first one past its last slot begins.
    let own = |outer: &Frame| -> Vec<(usize, usize)> {
        let (lo, hi) = (outer.id as usize + 1, outer.last as usize + 1);
        let mut ranges = Vec::new();
        let mut from = lo;
        let first = definitions.partition_point(|i| i.id <= outer.id);
        for inner in definitions
            .get(first..)
            .unwrap_or_default()
            .iter()
            .take_while(|i| i.id <= outer.last)
        {
            // A definition inside others is met once for each of them.
            if budget.charge(1).is_err() {
                break;
            }
            let (a, b) = (inner.id as usize, inner.last as usize + 1);
            if a < from {
                continue; // inside a definition already left out
            }
            if a > from {
                ranges.push((from, a));
            }
            from = b;
        }
        if hi > from {
            ranges.push((from, hi));
        }
        ranges
    };
    let defs: Vec<DefSpan> = definitions
        .iter()
        .map(|f| DefSpan {
            slot: f.id as usize,
            start: f.at,
            end: f.end,
            members: own(f),
            active_slot: match records.get(&f.id) {
                Some(Body::Def(body)) => body.space.active_section.id().map(|id| id as usize),
                _ => None,
            },
        })
        .collect();
    // The model's entity list: the slots assigned inside it, short of
    // the definitions written inside (none in an observed file).
    let root = Frame {
        id: file.entities.0,
        last: file.entities.1,
        ..Default::default()
    };
    let layer_slots: Vec<usize> = f
        .space
        .layers
        .iter()
        .filter_map(|p| p.id())
        .map(|id| id as usize)
        .filter(|&s| matches!(map.get(s), Some(Slot::Object(Entity::Layer { .. }))))
        .collect();
    let base = layer_slots
        .first()
        .map(|s| s.saturating_sub(2))
        .unwrap_or(0);
    // The root list's relationships are stored after its entity list, past
    // the slots the list assigns.
    let mut root_members = own(&root);
    root_members.extend(
        (f.space.relationships.iter())
            .filter_map(|p| p.id())
            .map(|id| (id as usize, id as usize + 1)),
    );
    // The collector holds the inventory in the store map, without its end
    // marker.
    let early_map = (f.release.early_build_in(f.classes))
        .then(|| {
            map.iter().find_map(|slot| match slot {
                Slot::Object(Entity::VersionMap { entries }) => Some(entries.clone()),
                _ => None,
            })
        })
        .flatten();
    let walk = Continuous {
        base,
        layer_slots,
        defs,
        roots: f.space.entities.iter().map(child).collect(),
        root_list_at: file.marks[1],
        root_slot_floor: file.entities.0 as usize + 1,
        root_members,
        end: d.len(),
        root_active_slot: f.space.active_section.id().map(|id| id as usize),
        bound: Vec::new(),
        map,
    };

    let ids = {
        let mut v: Vec<u32> = records.keys().copied().collect();
        v.sort_unstable();
        v
    };
    opaque.space_materials = space_materials(&ids, &records);
    opaque.space_definitions = (records.iter())
        .filter_map(|(&id, b)| match b {
            Body::Def(d) if !d.space.definitions.is_empty() => {
                // Two bytes of the file name a definition here.
                let named = d.space.definitions.len();
                records.budget.reserve_of::<usize>(named).ok()?;
                let listed = d.space.definitions.iter().filter_map(Ptr::id);
                Some((id as usize, listed.map(|id| id as usize).collect()))
            }
            _ => None,
        })
        .collect();
    let mut object_ids = crate::ObjectIds::default();
    let (materials, material_links, material_transparency) =
        materials(&ids, &records, f.release, &mut object_ids);
    // The layers of the list, as `walk.layer_slots` takes them.
    // A pointer to anything but a layer is not listed.
    let listed = (f.space.layers.iter()).filter_map(|p| match records.get(&p.id()?)? {
        Body::Layer(l) if f.release.has_pids() => Some(l),
        _ => None,
    });
    for (k, l) in listed.enumerate() {
        if l.pre.pid != 0 || l.pid2 != 0 {
            object_ids.layers.push((k, [l.pre.pid, l.pid2]));
        }
    }
    // What each listed layer's color material stores beside its color, at
    // every release (§9).
    let layer_colours = (f.space.layers.iter())
        .filter_map(|p| match records.get(&p.id()?)? {
            Body::Layer(l) => Some(crate::carried::LayerColour {
                opacity: l.opacity,
                flag: l.use_opacity,
                promo: None,
            }),
            _ => None,
        })
        .collect();
    let attributes = attributes(&f);
    let images = images(&ids, &records);
    let mut settings = settings(&f, &ids, &records, &walk, &mut object_ids);
    let features = features(
        &f,
        &records,
        &layer_folders,
        &mut object_ids,
        &mut settings.diagnostics,
    );
    let definition_pids = (definitions.iter())
        .filter(|_| f.release.has_pids())
        .filter_map(|d| match records.get(&d.id)? {
            Body::Def(body) => Some((d.id as usize, body.space.pre.pid)),
            _ => None,
        })
        .collect();
    let mut dictionary_cuts = Vec::new();
    let settings_dictionaries =
        settings_dictionaries(&f, &records, &settings.styles, &mut dictionary_cuts);
    let mut own = |owner, containers: &[Option<u32>]| {
        let containers = containers.iter().flatten().copied();
        let (dictionaries, cut) = dictionaries_of(containers, &records);
        dictionary_cuts.extend(cut.map(|level| (owner, level)));
        dictionaries
    };
    let rendering_dictionaries = own(
        crate::Owner::RenderingOptions,
        &[f.rendering.pre.attrs.id()],
    );
    let model_dictionaries = own(
        crate::Owner::Model,
        &[f.space.pre.attrs.id(), f.properties.id()],
    );
    let mut slot_cuts = Vec::new();
    let empty_containers = (owned.iter())
        .filter(|(_, container)| {
            matches!(records.get(container), Some(Body::AttrContainer(c)) if c.dictionaries.is_empty())
        })
        .map(|&(owner, _)| owner as usize)
        .collect();
    let dictionaries = owned
        .iter()
        .filter_map(|&(owner, container)| {
            let (dicts, cut) = dictionaries_of([container], &records);
            slot_cuts.extend(cut.map(|level| (owner as usize, level)));
            (!dicts.is_empty()).then_some((owner as usize, dicts))
        })
        .collect();
    let edge_placements = (owned.iter())
        .filter(|(owner, _)| {
            let held = walk.map.get(*owner as usize);
            matches!(held, Some(Slot::Object(Entity::Edge { .. })))
        })
        .map(|&(owner, container)| {
            let held = crate::mesh::placements(&walk.map, Some(1), container as usize, budget);
            (owner as usize, held)
        })
        .filter(|(_, held)| !held.is_empty())
        .collect();
    let constants = {
        let held = |c: &crate::stream_ar::Constant| d.get(c.at..c.at.saturating_add(c.len));
        let definitions = definitions.iter().map(|d| d.id).collect();
        crate::stream_constants::gather(
            found,
            &crate::stream_constants::Parts {
                file: &f,
                records: &records,
                ids: &ids,
                definitions,
                styles: &settings.listed_styles,
                attributes: &owned,
                rendering: (constants.iter())
                    .filter_map(|c| Some((*c, held(c).filter(|v| *v != c.written())?)))
                    .collect(),
                carried_copy: &|id| {
                    (opaque.definitions.get(&(id as usize))).is_some_and(|(copy, _)| copy.is_some())
                },
            },
        )
    };
    // The slack is the end of `d`.
    let slack = (d.len().checked_sub(f.slack.len()))
        .filter(|_| !f.slack.is_empty())
        .map(|at| (at, f.slack.len()));
    let copies = copies_before(&records);
    // The view's own list names the watermarks of the current style in their
    // order.
    let in_view: Vec<u32> = f.watermarks.iter().filter_map(Ptr::id).collect();
    let current = (settings.watermark_slots.iter()).filter(|(place, _)| place.0.is_none());
    let same_length = current.count() == in_view.len();
    let watermark_records = (settings.watermark_slots.iter())
        .filter_map(|&(place, slot)| {
            let Some(Body::Watermark(w)) = records.get(&slot) else {
                return None;
            };
            let copy = w.image.id().and_then(|id| copies.get(&id).copied());
            let record = crate::carried::WatermarkRecord {
                slot,
                pid: if f.release.has_pids() { w.pre.pid } else { 0 },
                copy: copy.unwrap_or(0),
                viewed: (in_view.get(place.1).copied())
                    .filter(|_| place.0.is_none() && same_length),
            };
            Some((place, record))
        })
        .collect();
    Ok(Read17 {
        constants,
        high_bytes: f.high_bytes,
        eight_bit: f.eight_bit,
        high_first: f.high_first.unwrap_or(0),
        walk,
        slack,
        features,
        materials,
        material_links,
        material_transparency,
        attributes,
        images,
        settings,
        active_layer: f.space.active_layer.id().map(|id| id as usize),
        current_material: f.space.current_material.id().map(|id| id as usize),
        dictionaries,
        edge_placements,
        empty_containers,
        settings_dictionaries,
        rendering_dictionaries,
        model_dictionaries,
        dictionary_cuts,
        slot_cuts,
        thumbnail: image_bytes(&f.thumbnail, &records),
        preview: image_bytes(&f.preview, &records),
        classifications: f
            .schemas
            .iter()
            .filter_map(|p| match records.get(&p.id()?)? {
                Body::SchemaZip(z) => {
                    let texts = z.name.0.len().saturating_add(z.path.0.len());
                    let held = texts.saturating_mul(2).saturating_add(z.data.0.len());
                    budget.copy(held).ok()?;
                    Some(crate::Classification {
                        name: z.name.text(),
                        source_path: z.path.text(),
                        data: z.data.0.clone(),
                    })
                }
                _ => None,
            })
            .collect(),
        definition_thumbnails: records
            .iter()
            .filter_map(|(id, b)| match b {
                Body::Def(d) => match records.get(&d.thumbnail.id()?)? {
                    Body::Thumbnail(t) => Some((
                        *id as usize,
                        (
                            image_bytes(&t.image, &records),
                            camera_of(&t.camera, &records, f.release),
                        ),
                    )),
                    _ => None,
                },
                _ => None,
            })
            .collect(),
        ids: object_ids,
        definition_pids,
        layer_colours,
        option_sets: f.option_sets.clone(),
        early_map,
        opaque,
        image_copies: image_copies(&ids, &records, &copies),
        watermark_records,
        hidden_aspect: records
            .values()
            .filter_map(|b| match b {
                Body::Watermark(w) if w.stretched == 0 && w.keep_aspect != 0 => Some(
                    crate::carried::watermark_print(None, &watermark(w, false, &records)?),
                ),
                _ => None,
            })
            .collect(),
    })
}

/// A value of a dictionary as the model holds it. Several owners can name
/// one dictionary, so each copy is charged.
fn value(v: &AttrVal, budget: &Budget) -> crate::Value {
    use crate::Value;
    let text = match v {
        AttrVal::Str(s) => s.0.len().saturating_mul(2),
        _ => 0,
    };
    if budget
        .copy(size_of::<Value>().saturating_add(text))
        .is_err()
    {
        return Value::Nil;
    }
    match v {
        AttrVal::Nil => Value::Nil,
        AttrVal::I32(x) => Value::Int(*x),
        AttrVal::F32(x) => Value::Float(*x),
        AttrVal::F64(x) => Value::Double(*x),
        AttrVal::Bool(b) => Value::Bool(*b != 0),
        AttrVal::Time(t) => Value::Time(*t),
        AttrVal::Str(s) => Value::Text(s.text()),
        AttrVal::Array(items) => Value::Array(items.iter().map(|v| value(v, budget)).collect()),
        AttrVal::Raw8(b) => Value::Bytes8(*b),
        AttrVal::Vec3(p) => Value::Vector(*p),
        AttrVal::Dir3(p) => Value::Direction(*p),
        AttrVal::Xform(p) => Value::Transform(*p),
    }
}

/// The dictionaries of the attribute container at `container` (§10.5),
/// in order; a face's texture placement in the same container is not
/// one.
/// The dictionaries of the document's settings and lists, by owner, in
/// the order of `archive_owners::read` (§16.8): each such record's preamble
/// (§5.1) points at them.
fn settings_dictionaries(
    f: &File17,
    records: &Records<'_>,
    styles: &[Style],
    cuts: &mut Vec<(crate::Owner, usize)>,
) -> Vec<(crate::Owner, Vec<crate::Dictionary>)> {
    use crate::Owner;
    let mut out = Vec::new();
    let mut add = |owner: Owner, pre: &Pre| {
        if let Some(id) = pre.attrs.id() {
            let (d, cut) = dictionaries_of([id], records);
            cuts.extend(cut.map(|level| (owner, level)));
            if !d.is_empty() {
                out.push((owner, d));
            }
        }
    };
    let body = |p: &Ptr| p.id().and_then(|id| records.get(&id));
    add(Owner::Materials, &f.space.materials_pre);
    add(Owner::Layers, &f.space.layers_pre);
    add(Owner::Scenes, &f.scenes_pre);
    add(Owner::Styles, &f.styles_pre);
    add(Owner::LineStyles, &f.line_styles_pre);
    if let Some(Body::Style(st)) = body(&f.current_style) {
        add(Owner::CurrentStyle, &st.pre);
    }
    // A style of the list by its place in `RawModel::styles`, which holds
    // each identifier once.
    let mut place_of_guid = HashMap::new();
    for (i, s) in styles.iter().enumerate() {
        if records.budget.reserve_of::<(&str, usize)>(1).is_err() {
            break;
        }
        place_of_guid.entry(s.guid.as_str()).or_insert(i);
    }
    let mut seen = HashSet::new();
    for p in &f.styles {
        let Some(Body::Style(st)) = body(p) else {
            continue;
        };
        if records.budget.charge(1).is_err() {
            break;
        }
        if let Some(&i) = place_of_guid.get(hex(&st.guid).as_str()) {
            if seen.insert(i) {
                add(Owner::Style(i), &st.pre);
            }
        }
    }
    add(Owner::Axes, &f.axes.pre);
    add(Owner::ShadowInfo, &f.shadow.pre);
    for (i, p) in f.line_styles.iter().enumerate() {
        if let Some(Body::LineStyle(l)) = body(p) {
            add(Owner::LineStyle(i), &l.pre);
        }
    }
    for (i, p) in f.scenes.iter().enumerate() {
        if let Some(Body::Scene(sc)) = body(p) {
            add(Owner::Scene(i), &sc.pre);
            add(Owner::SceneRendering(i), &sc.rendering.pre);
            add(Owner::SceneShadowInfo(i), &sc.shadow.pre);
            add(Owner::SceneAxes(i), &sc.axes.pre);
        }
    }
    // The layer folders in pre-order, as `features` lists them and as many.
    fn folders(
        ids: &[Ptr],
        records: &Records<'_>,
        path: &mut Vec<u32>,
        next: &mut usize,
        add: &mut dyn FnMut(Owner, &Pre),
    ) {
        for p in ids {
            if records.budget.charge(path.len().saturating_add(1)).is_err() {
                return;
            }
            let Some(id) = p.id() else { continue };
            let Some(Body::LayerGroup(g)) = records.get(&id) else {
                continue;
            };
            if path.contains(&id) || path.len() >= crate::features::FOLDER_DEPTH || *next >= FOLDERS
            {
                continue;
            }
            add(Owner::LayerFolder(*next), &g.pre);
            *next = next.saturating_add(1);
            path.push(id);
            folders(&g.children, records, path, next, add);
            path.pop();
        }
    }
    folders(
        &f.space.groups.2,
        records,
        &mut Vec::new(),
        &mut 0,
        &mut add,
    );
    out
}

/// The dictionaries of one owner, from each of its attribute containers in
/// turn, with their children (§10.5); a face's texture placement in a
/// container is not one. Each container and dictionary is entered once, and
/// no dictionary past [`MAX_NESTING`] levels. The second value is the level
/// of the first dictionary left out for either reason.
fn dictionaries_of(
    containers: impl IntoIterator<Item = u32>,
    records: &Records<'_>,
) -> (Vec<crate::Dictionary>, Option<usize>) {
    let mut entered = HashSet::new();
    let mut deep = HashSet::new();
    let mut cut = None;
    let dictionaries = containers
        .into_iter()
        .flat_map(|c| contained(c, 0, records, &mut entered, &mut deep, &mut cut))
        .collect();
    (dictionaries, cut)
}

/// The dictionaries of the container at `container`, `level` levels below
/// those of the owner, in order. `deep` holds the containers already
/// checked past the limit, which a second check would find unchanged.
fn contained(
    container: u32,
    level: usize,
    records: &Records<'_>,
    entered: &mut HashSet<u32>,
    deep: &mut HashSet<u32>,
    cut: &mut Option<usize>,
) -> Vec<crate::Dictionary> {
    let Some(Body::AttrContainer(c)) = records.get(&container) else {
        return Vec::new();
    };
    let is_dictionary = |id: &u32| matches!(records.get(id), Some(Body::AttrNamed(_)));
    // A container past the limit is left unentered, so a shallower
    // dictionary that names it still reads it.
    if level > MAX_NESTING {
        if deep.insert(container)
            && records.budget.charge(c.dictionaries.len()).is_ok()
            && c.dictionaries
                .iter()
                .filter_map(Ptr::id)
                .any(|id| is_dictionary(&id))
        {
            cut.get_or_insert(level);
        }
        return Vec::new();
    }
    if !entered.insert(container) {
        cut.get_or_insert(level);
        return Vec::new();
    }
    let mut out = Vec::new();
    for id in c.dictionaries.iter().filter_map(Ptr::id) {
        if records.budget.charge(1).is_err() {
            break;
        }
        let Some(Body::AttrNamed(d)) = records.get(&id) else {
            continue;
        };
        let own = size_of::<crate::Dictionary>().saturating_add(d.name.0.len().saturating_mul(2));
        if records.budget.copy(own).is_err() {
            break;
        }
        if !entered.insert(id) {
            cut.get_or_insert(level);
            continue;
        }
        out.push(crate::Dictionary {
            name: d.name.text(),
            entries: d
                .entries
                .iter()
                .map_while(|e| {
                    let key = size_of::<String>().saturating_add(e.key.0.len().saturating_mul(2));
                    records.budget.copy(key).ok()?;
                    Some((e.key.text(), value(&e.value, records.budget)))
                })
                .collect(),
            flag: d.tail,
            children: d.pre.attrs.id().map_or_else(Vec::new, |inner| {
                contained(inner, level.saturating_add(1), records, entered, deep, cut)
            }),
        });
    }
    out
}

/// The image an object pointer names, whatever its format (§8.2).
fn image_bytes(p: &Ptr, records: &Records<'_>) -> Option<Vec<u8>> {
    match records.get(&p.id()?)? {
        Body::Dib(d) if !d.data.0.is_empty() => {
            records.budget.copy(d.data.0.len()).ok()?;
            Some(d.data.0.clone())
        }
        _ => None,
    }
}

/// The opacity a material shows (§8.1): one minus the stored
/// transparency when the flag says it applies, opaque otherwise.
fn opacity(transparency: f64, flag: u8) -> f64 {
    if flag == 1 {
        ((1.0 - transparency) * 1e4).round() / 1e4
    } else {
        1.0
    }
}

/// How many image records of the same bytes are before each that a material
/// or a watermark holds, by its slot.
fn copies_before(records: &HashMap<u32, Body>) -> HashMap<u32, u32> {
    let mut images: Vec<(u32, &crate::stream_file::Dib)> = records
        .values()
        .filter_map(|b| match b {
            Body::Material(m) => m.texture.as_ref()?.image.id(),
            Body::Watermark(w) => w.image.id(),
            _ => None,
        })
        .filter_map(|id| match records.get(&id)? {
            Body::Dib(d) => Some((id, d)),
            _ => None,
        })
        .collect();
    images.sort_unstable_by_key(|&(id, _)| id);
    images.dedup_by_key(|&mut (id, _)| id);
    let mut equal: HashMap<&[u8], u32> = HashMap::new();
    let mut copies: HashMap<u32, u32> = HashMap::new();
    for (id, d) in images {
        let earlier = equal.entry(&d.data.0).or_default();
        copies.insert(id, *earlier);
        *earlier = earlier.saturating_add(1);
    }
    copies
}

/// What [`Read17::image_copies`] says of the objects of a file, `ids` being
/// their slots in order.
fn image_copies(
    ids: &[u32],
    records: &Records<'_>,
    copies: &HashMap<u32, u32>,
) -> HashMap<crate::carried::Print, Vec<u32>> {
    let mut out: HashMap<_, Vec<u32>> = HashMap::new();
    if copies.values().all(|&copy| copy == 0) {
        return out;
    }
    let copy = |image: &Ptr| copies.get(&image.id()?).copied();
    for b in ids.iter().filter_map(|id| records.get(id)) {
        match b {
            Body::Material(m) => {
                let held = m.texture.as_ref().and_then(|t| {
                    let Body::Dib(d) = records.get(&t.image.id()?)? else {
                        return None;
                    };
                    let print = crate::carried::image_holder_print(&m.name.text(), &d.data.0);
                    Some((print, copy(&t.image)?))
                });
                if let Some((print, copy)) = held {
                    out.entry(print).or_default().push(copy);
                }
            }
            // Equal watermarks are written as one, with the first image.
            Body::Watermark(w) => {
                if let Some(copy) = copy(&w.image) {
                    let Some(w) = watermark(w, false, records) else {
                        break;
                    };
                    let print = crate::carried::whole_watermark_print(&w);
                    let first = out.entry(print).or_insert_with(|| vec![copy]);
                    if let Some(first) = first.first_mut() {
                        *first = copy.min(*first);
                    }
                }
            }
            _ => {}
        }
    }
    out.retain(|_, copies| copies.iter().any(|&copy| copy > 0));
    out
}

/// The quality of the JPEG `image` of the material at slot `id`, where the
/// image is written with the material: it is inside it then, and so after
/// it; a shared one was written before.
pub(crate) fn own_quality(id: u32, image: u32, records: &HashMap<u32, Body>) -> Option<u32> {
    match records.get(&image)? {
        Body::Dib(d) if image > id && d.subtype == 1 && d.quality <= 100 => Some(d.quality),
        _ => None,
    }
}

/// Every material, in the order the file holds them, and the slot of
/// each; the persistent ids go to `object_ids`.
fn materials(
    ids: &[u32],
    records: &Records<'_>,
    release: crate::Release,
    object_ids: &mut crate::ObjectIds,
) -> (Vec<Material>, Vec<(u16, usize)>, Vec<Transparency>) {
    let mut out = Vec::new();
    let mut links = Vec::new();
    let mut stored = Vec::new();
    for id in ids {
        let Some(Body::Material(m)) = records.get(id) else {
            continue;
        };
        if let Ok(slot) = u16::try_from(*id) {
            links.push((slot, out.len()));
        }
        if release.has_pids() {
            crate::ObjectIds::push(&mut object_ids.materials, out.len(), m.pre.pid);
        }
        let name = m.name.text();
        stored.push(Transparency {
            value: m.opacity,
            flag: m.use_opacity,
        });
        out.push(match &m.texture {
            None => Material::Solid {
                name,
                rgba: m.rgba,
                opacity: opacity(m.opacity, m.use_opacity),
                colorize_type: m.colorize,
            },
            Some(t) => {
                let image = t.image.id();
                let quality = image.and_then(|i| own_quality(*id, i, records));
                let file_name = t.file_name.text();
                Material::Textured {
                    name,
                    texture: (!file_name.is_empty()).then_some(file_name),
                    applied_size_in: Some((t.size_in[0], t.size_in[1])),
                    jpeg_quality: quality,
                    image_bytes: match &t.embedded {
                        Some(d) => Some(d.data.0.clone()).filter(|b| !b.is_empty()),
                        None => image_bytes(&t.image, records),
                    },
                    avg_rgba: Some(t.avg_color),
                    colorized: m.kind == 2,
                    texture_avg_rgba: Some(m.rgba),
                    colorize_type: m.colorize,
                    opacity: opacity(m.opacity, m.use_opacity),
                }
            }
        });
    }
    (out, links, stored)
}

pub(crate) fn attribute(e: &Entry) -> Option<Attribute> {
    let value = match &e.value {
        AttrVal::I32(v) => AttrValue::Int(*v),
        AttrVal::F64(v) => AttrValue::F64(*v),
        AttrVal::Bool(b) => AttrValue::Bool(*b != 0),
        _ => return None,
    };
    Some(Attribute {
        key: e.key.text(),
        value,
    })
}

/// The numbers and the switches of the option sets, in the order the file
/// holds them.
fn attributes(f: &File17) -> Vec<Attribute> {
    f.option_sets
        .iter()
        .flat_map(|s| s.entries.iter())
        .filter_map(attribute)
        .collect()
}

fn images(ids: &[u32], records: &Records<'_>) -> Vec<Image> {
    ids.iter()
        .filter_map(|id| match records.get(id)? {
            Body::Dib(d) if d.data.0.len() >= 8 => Some(Image {
                kind: crate::archive_xml::known_image_format(&d.data.0)
                    .map_or("jpg", |f| f.1)
                    .to_string(),
                bytes: d.data.0.len(),
            }),
            _ => None,
        })
        .collect()
}

/// A camera. A release before 4 holds the unit view direction in place
/// of the target (§14, [`crate::Release::camera_is_object`]): the target
/// reads as the point one inch along it from the eye.
pub(crate) fn camera(c: &Camera17, release: crate::Release) -> Option<Camera> {
    let mut body = c.body;
    let mut direction = None;
    if !release.camera_is_object() {
        // The eye, then the direction where the target goes.
        let [x, y, z, u, v, w, ..] = body.as_chunks_mut::<8>().0 else {
            return None;
        };
        direction = Some([*u, *v, *w].map(f64::from_le_bytes));
        for (eye, target) in [(x, u), (y, v), (z, w)] {
            let t = f64::from_le_bytes(*eye) + f64::from_le_bytes(*target);
            *target = t.to_le_bytes();
        }
    }
    let mut d = body.to_vec();
    d.extend_from_slice(&c.tail);
    let mut camera = Camera::from_2017(&d, 0, c.body.len(), c.description.text())?;
    if let Some(direction) = direction {
        camera.twins.direction =
            crate::twin::Direction::new(direction, camera.eye_m, camera.target_m);
    }
    Some(camera)
}

fn camera_of(p: &Ptr, records: &Records<'_>, release: crate::Release) -> Option<Camera> {
    match records.get(&p.id()?)? {
        Body::Camera(c) => {
            records
                .budget
                .copy(c.description.0.len().saturating_mul(2))
                .ok()?;
            camera(c, release)
        }
        _ => None,
    }
}

/// The display settings of a block of `release`. The fields a release's
/// block has no byte for (§14, [`crate::Release::rendering_parts`])
/// read as the default document's.
pub(crate) fn rendering(held: &[u8], release: crate::Release) -> Option<(RenderingOptions, bool)> {
    let block = release.rendering_in(held, &crate::stream_build::rendering_block());
    let shown = block.get(27).is_some_and(|&b| b != 0);
    let mut ro = RenderingOptions::from_2017(&block, 0)?;
    // A release with no endpoints part reads its length as SketchUp does,
    // not as the default document's, which the block was filled from.
    let endpoints_held = release
        .rendering_parts()
        .iter()
        .any(|&(a, b)| (a..b).contains(&crate::stream_build::ENDPOINTS_LENGTH_OFF));
    if !endpoints_held {
        ro.endpoints_length = crate::stream_build::ENDPOINTS_LENGTH_UNSTORED;
    }
    // What releases after 2017 add to the block (§14.5): from 2018 the
    // section fill colour and switch, from 2020 a hidden-objects switch
    // apart from the hidden-geometry one. A block that holds the bytes a
    // new model starts with leaves the settings unset.
    if release >= crate::Release::R2018 {
        let colour: [u8; 4] = *block.get(206..)?.first_chunk()?;
        let fill = *block.get(210)? != 0;
        if colour != [0xff, 0, 0, 0] || fill {
            ro.section_fill_color = Some(colour);
            ro.section_fill = Some(fill);
        }
    }
    if release >= crate::Release::R2019 {
        ro.dashes = Some(*block.get(211)? != 0);
    }
    if release >= crate::Release::R2020 {
        ro.hidden_objects = *block.get(212)? != 0;
    }
    Some((ro, shown))
}

fn shadow(s: &Shadow17, displayed: bool) -> ShadowInfo {
    let b = &s.tail;
    ShadowInfo {
        time: s.time,
        city: s.city.text(),
        country: s.country.text(),
        longitude: s.longitude,
        latitude: s.latitude,
        tz_offset_h: s.tz_offset,
        displayed,
        on_faces: b[1] != 0,
        on_ground: b[2] != 0,
        from_edges: b[3] != 0,
        light: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
        dark: u32::from_le_bytes([b[8], b[9], b[10], b[11]]),
        use_sun_for_shading: b[12] != 0,
        daylight_saving: s.a != 0,
        north: s.north,
        north_displayed: b[0] != 0,
    }
}

fn axes(a: &Axes17) -> Axes {
    Axes {
        twin: Twin::new(a.origin, a.origin.map(|x| x / INCH)),
        origin_m: a.origin.map(|x| x / INCH),
        x: a.x,
        y: a.y,
        z: a.z,
    }
}

/// A watermark of a list, which can name one more than once; `None` when
/// the budget is spent.
fn watermark(w: &Watermark17, background: bool, records: &Records<'_>) -> Option<Watermark> {
    let texts = (w.name.0.len().saturating_add(w.path.0.len())).saturating_mul(2);
    let held = size_of::<Watermark>().saturating_add(texts);
    records.budget.copy(held).ok()?;
    // The record keeps the aspect-ratio byte set while the control is
    // hidden; it means something for a stretched watermark only (§10.8).
    let stretched = w.stretched != 0;
    Some(Watermark {
        name: w.name.text(),
        source_file: w.path.text(),
        background,
        tiled: w.tiled != 0,
        stretched,
        keep_aspect_ratio: stretched && w.keep_aspect != 0,
        position: w.position,
        mask: w.mask != 0,
        blend: w.blend,
        scale: w.scale,
        image_bytes: image_bytes(&w.image, records),
        time: w.time,
    })
}

/// The watermarks a style lists, each after the slot and the id of its
/// record: backgrounds, a null for the model, then overlays (§10.8);
/// cut short once the budget is spent.
fn listed_watermarks(s: &Style17, records: &Records<'_>) -> Vec<(u32, u32, Watermark)> {
    let mut out = Vec::new();
    for item in s.items.iter().filter(|i| i.id == ITEM_WATERMARKS) {
        let mut background = true;
        for v in &item.values {
            let StyleVal::Ptr(p) = v else { continue };
            let held = p.id().and_then(|id| Some((id, records.get(&id)?)));
            match held {
                Some((id, Body::Watermark(w))) => {
                    let Some(held) = watermark(w, background, records) else {
                        return out;
                    };
                    out.push((id, w.pre.pid, held));
                }
                _ => background = false,
            }
        }
    }
    out
}

/// A style's items (§10.8) but its watermarks: `settings` with the fields
/// they set, the strokes, and those the settings do not name.
fn style_onto(
    s: &Style17,
    records: &Records<'_>,
    mut settings: RenderingOptions,
) -> (RenderingOptions, Option<Strokes>, Vec<crate::StyleItem>) {
    let mut strokes = None;
    let mut extra = Vec::new();
    for item in &s.items {
        if let Some(st) = item.strokes.as_deref() {
            strokes = Some(Strokes {
                dropout_length: st.numbers[0],
                fade_factor: st.numbers[1],
                width: st.a,
                halo: st.b != 0,
                halo_length: st.c,
                variants: st.variants,
                lengths: st.lengths.clone(),
                images: st
                    .images
                    .iter()
                    .filter_map(|p| image_bytes(p, records))
                    .collect(),
            });
            continue;
        }
        if item.id == ITEM_WATERMARKS {
            continue;
        }
        // An item the rendering options do not name, kept as it is.
        if !RO_FIELDS.iter().any(|f| f.item == Some(item.id)) {
            if let [v] = item.values.as_slice() {
                let value = match v {
                    StyleVal::U8(x) => Some(crate::StyleValue::Bool(*x != 0)),
                    StyleVal::U32(x) => Some(crate::StyleValue::Int(*x as i32)),
                    StyleVal::Rgba(x) => Some(crate::StyleValue::Color(*x)),
                    StyleVal::F64(x) => Some(crate::StyleValue::Double(*x)),
                    StyleVal::F32(_) | StyleVal::Ptr(_) => None,
                };
                if let Some(value) = value {
                    extra.push(crate::StyleItem { id: item.id, value });
                }
            }
            continue;
        }
        for v in &item.values {
            let (kind, raw): (RoKind, Vec<u8>) = match v {
                StyleVal::U8(x) => (RoKind::Bool, vec![*x]),
                StyleVal::U32(x) => (RoKind::U32, x.to_le_bytes().to_vec()),
                StyleVal::Rgba(x) => (RoKind::Rgba, x.to_vec()),
                StyleVal::F64(x) => (RoKind::F64, x.to_le_bytes().to_vec()),
                StyleVal::F32(x) => (RoKind::F32, x.to_vec()),
                StyleVal::Ptr(_) => continue,
            };
            // A colour is a colour whatever type its value is stored as.
            let colour = RO_FIELDS
                .iter()
                .find(|f| f.item == Some(item.id))
                .is_some_and(|f| f.kind == RoKind::Rgba);
            let value = match (colour, <[u8; 4]>::try_from(raw.as_slice())) {
                (true, Ok(rgba)) => Some(RoValue::Rgba(rgba)),
                (true, Err(_)) => None,
                (false, _) => RoValue::decode(kind, &raw),
            };
            if let Some(value) = value {
                settings.set_item(item.id, value);
            }
        }
    }
    (settings, strokes, extra)
}

/// A scene's matched photo (§10.10).
fn match_photo(p: &Ptr, records: &Records<'_>) -> Option<MatchPhoto> {
    match records.get(&p.id()?)? {
        Body::BackgroundImage(b) => {
            let points = size_of_val(b.points.as_slice());
            let path = b.path.0.len().saturating_mul(2);
            records.budget.copy(path.saturating_add(points)).ok()?;
            Some(MatchPhoto {
                path: b.path.text(),
                image: image_bytes(&b.image, records).unwrap_or_default(),
                width: b.width,
                height: b.height,
                time: b.time,
                scale: b.scale,
                points: b.points.clone(),
            })
        }
        _ => None,
    }
}

fn text16(s: &S16) -> String {
    s.text()
}

fn settings(
    f: &File17,
    ids: &[u32],
    records: &Records<'_>,
    walk: &Continuous,
    object_ids: &mut crate::ObjectIds,
) -> Settings17 {
    let has_pids = f.release.has_pids();
    let mut s = Settings17::default();
    let mut displayed = false;
    s.camera = camera_of(&f.camera, records, f.release);
    if let Some((ro, shown)) = rendering(&f.rendering.fields.0, f.display_release()) {
        displayed = shown;
        s.rendering = Some(ro);
    }
    s.shadows = Some(shadow(&f.shadow, displayed));
    // A release without the byte (§14, 6 → 7) leaves the setting unknown.
    s.anti_aliased_textures = f
        .release
        .view_has_aa_byte_in(f.classes)
        .then_some(f.anti_aliased_textures != 0);
    s.axes = Some(axes(&f.axes));
    s.style_modified = f.style_changed != 0;

    // The watermarks of the style of a document, their ids and slots kept.
    let mut held = crate::ids::HeldWatermarks::new();
    let watermarks_of = |st: &Style17,
                         document: Option<usize>,
                         slots: &mut Vec<((Option<usize>, usize), u32)>,
                         object_ids: &mut crate::ObjectIds,
                         held: &mut crate::ids::HeldWatermarks| {
        let mut out = Vec::new();
        for (slot, pid, w) in listed_watermarks(st, records) {
            if has_pids {
                let print = crate::carried::watermark_print(None, &w);
                object_ids.push_watermark(print, pid, held);
            }
            slots.push(((document, out.len()), slot));
            out.push(w);
        }
        out
    };

    // The saved styles are the style objects of the file short of the
    // one that holds the current settings, each listed once by its
    // identifier.
    let current = f.current_style.id();
    let mut slot_of_style: Vec<u32> = Vec::new();
    // The place in `slot_of_style` of each object, and in `s.styles` of
    // each identifier.
    let mut place_of_slot: HashMap<u32, usize> = HashMap::new();
    let mut place_of_guid: HashMap<String, usize> = HashMap::new();
    for id in ids {
        let Some(Body::Style(st)) = records.get(id) else {
            continue;
        };
        if Some(*id) == current {
            continue;
        }
        if records.budget.charge(1).is_err() {
            break;
        }
        let guid = hex(&st.guid);
        if place_of_guid.contains_key(&guid) {
            continue;
        }
        let (settings, strokes, items) = style_onto(st, records, RenderingOptions::default());
        let watermarks = watermarks_of(
            st,
            Some(s.styles.len()),
            &mut s.watermark_slots,
            object_ids,
            &mut held,
        );
        s.style_items.push(st.items.clone());
        let tables = std::mem::size_of::<((u32, usize), (String, usize))>();
        if records
            .budget
            .reserve(tables.saturating_add(guid.len()))
            .is_err()
        {
            break;
        }
        place_of_slot.entry(*id).or_insert(slot_of_style.len());
        slot_of_style.push(*id);
        place_of_guid.insert(guid.clone(), s.styles.len());
        if has_pids {
            crate::ObjectIds::push(&mut object_ids.styles, s.styles.len(), st.pre.pid);
        }
        s.styles.push(Style {
            name: text16(&st.name),
            description: text16(&st.description),
            guid,
            settings,
            watermarks,
            strokes,
            items,
        });
    }
    s.listed_styles.clone_from(&slot_of_style);
    let style_index = |p: &Ptr| -> Option<usize> {
        let id = p.id()?;
        // By slot, then by identifier.
        records.budget.charge(1).ok()?;
        place_of_slot.get(&id).copied().or_else(|| {
            // A style listed once stands for every object of its
            // identifier.
            let Some(Body::Style(st)) = records.get(&id) else {
                return None;
            };
            place_of_guid.get(&hex(&st.guid)).copied()
        })
    };
    if let Some(Body::Style(cur)) = current.and_then(|id| records.get(&id)) {
        let guid = hex(&cur.guid);
        s.active_style = place_of_guid
            .get(&guid)
            .copied()
            .or_else(|| style_index(&f.active_style));
        let (cur_settings, _, _) = style_onto(cur, records, RenderingOptions::default());
        s.watermarks = watermarks_of(cur, None, &mut s.watermark_slots, object_ids, &mut held);
        // The current style as read, on the display settings (rulings
        // R14.1): fields its record has no item for are the display's.
        let base = s.rendering.clone().unwrap_or_default();
        let (settings, strokes, items) = style_onto(cur, records, base);
        s.current_style = Some(crate::stream_settings::CurrentStyle17 {
            name: text16(&cur.name),
            guid,
            held: cur.items.clone(),
            settings,
            items,
            strokes,
        });
        // Settings the display record has no byte for (section fill) are
        // the current style's, when a later SketchUp saved them there.
        if let Some(ro) = s.rendering.as_mut() {
            for (f, (_, v)) in RO_FIELDS.iter().zip(cur_settings.values()) {
                if let (None, Some(item), Some(v)) = (f.off17, f.item, v) {
                    ro.set_item(item, v);
                }
            }
        }
    } else {
        s.active_style = style_index(&f.active_style);
    }

    for p in &f.scenes {
        let Some(Body::Scene(sc)) = p.id().and_then(|id| records.get(&id)) else {
            continue;
        };
        // The list can name one scene many times.
        let lists = (sc.hidden_entities.len())
            .saturating_add(sc.section_planes.len())
            .saturating_add(sc.hidden_layers.len());
        let texts = (sc.name.0.len())
            .saturating_add(sc.description.0.len())
            .saturating_add(sc.shadow.city.0.len())
            .saturating_add(sc.shadow.country.0.len())
            .saturating_mul(2);
        let held = size_of::<Scene>()
            .saturating_add(lists.saturating_mul(size_of::<usize>()))
            .saturating_add(texts)
            .saturating_add(sc.thumb.0.len());
        let turns = sc
            .hidden_layers
            .len()
            .saturating_mul(walk.layer_slots.len());
        if records.budget.copy(held).is_err() || records.budget.charge(turns).is_err() {
            break;
        }
        let flags = sc.flags;
        let has = |bit: u32| flags & bit != 0;
        let view = has(2)
            .then(|| rendering(&sc.rendering.fields.0, f.display_release()))
            .flatten();
        let shown = view.as_ref().map(|(_, shown)| *shown);
        let slots = |v: &[Ptr]| -> Vec<usize> {
            v.iter()
                .filter_map(|p| p.id())
                .map(|id| id as usize)
                .collect()
        };
        let pids = |v: &[Ptr]| -> Vec<u32> {
            slots(v)
                .iter()
                .filter_map(|&slot| match walk.map.get(slot)? {
                    Slot::Object(e) => e.pid(),
                    _ => None,
                })
                .collect()
        };
        let (saved, stream_flags) = SceneProperties::of_stream_word(flags, f.release);
        if f.release.scene_has_thumbnail() && sc.thumb_flags != [1, 1] {
            s.scene_flags.push((s.scenes.len(), sc.thumb_flags[0]));
        }
        if has_pids {
            crate::ObjectIds::push(&mut object_ids.scenes, s.scenes.len(), sc.pre.pid);
            if let Some(Body::BackgroundImage(b)) = sc.photo.id().and_then(|id| records.get(&id)) {
                crate::ObjectIds::push(&mut object_ids.photos, s.scenes.len(), b.pre.pid);
            }
        }
        s.scenes.push(Scene {
            name: text16(&sc.name),
            description: text16(&sc.description),
            saved,
            stream_flags,
            camera: if has(1) {
                camera_of(&sc.camera, records, f.release)
            } else {
                None
            },
            rendering: view.map(|(ro, _)| ro),
            style: if has(2) {
                style_index(&sc.style).and_then(|i| {
                    let name = &s.styles.get(i)?.name;
                    records.budget.copy(name.len()).ok()?;
                    Some(name.clone())
                })
            } else {
                None
            },
            shadows: has(4).then(|| shadow(&sc.shadow, shown.unwrap_or(displayed))),
            axes: has(8).then(|| axes(&sc.axes)),
            hidden_entities: if has(16) {
                pids(&sc.hidden_entities)
            } else {
                Vec::new()
            },
            active_section_planes: if has(64) {
                pids(&sc.section_planes)
            } else {
                Vec::new()
            },
            hidden_layers: if has(32) {
                slots(&sc.hidden_layers)
                    .iter()
                    .filter_map(|s| walk.layer_slots.iter().position(|q| q == s))
                    .collect()
            } else {
                Vec::new()
            },
            in_animation: sc.in_animation != 0,
            thumbnail: (sc.thumb_flags == [1, 1] && !sc.thumb.0.is_empty())
                .then(|| sc.thumb.0.clone()),
            match_photo: match_photo(&sc.photo, records),
        });
    }

    s.selected_scene = f
        .selected_scene
        .id()
        .and_then(|id| f.scenes.iter().position(|p| p.id() == Some(id)));

    // Fonts, texts and dimensions are entities of the map.
    // `read` sees a spent budget.
    let _ = crate::stream_settings::annotations(&walk.map, &mut s, records.budget);
    if has_pids {
        let held = s.font_index.iter().filter_map(|(&slot, &at)| {
            match records.get(&u32::try_from(slot).ok()?)? {
                Body::Font(f) => Some((f.pre.pid, at)),
                _ => None,
            }
        });
        crate::ObjectIds::places(&mut object_ids.fonts, held);
    }
    let font = |p: &Ptr| -> Option<usize> { s.font_index.get(&(p.id()? as usize)).copied() };
    // Four bytes of a fixed array, the places checked as it is built.
    macro_rules! four {
        ($b:ident, $o:literal) => {
            [$b[$o], $b[$o + 1], $b[$o + 2], $b[$o + 3]]
        };
    }
    let (dd, td) = (&f.dimension_defaults, &f.text_defaults);
    s.dimension_defaults = Some(DimensionDefaults {
        font: font(&f.dimension_font),
        aligned: dd[0] != 0,
        highlight_non_associated: dd[22] != 0,
        radius_prefix: dd[27] != 0,
        hide_foreshortened: dd[28] != 0,
        hide_small: dd[37] != 0,
        arrow: u32::from_le_bytes(four!(dd, 14)),
        text_position: u32::from_le_bytes(four!(dd, 54)),
        color: four!(dd, 46),
    });
    s.text_defaults = Some(TextDefaults {
        font: font(&f.text_font),
        screen_font: font(&f.screen_font),
        arrow: u32::from_le_bytes(four!(td, 9)),
        leader: u32::from_le_bytes(four!(td, 0)),
        leader_text_color: four!(td, 14),
        // A release before 6 holds no screen text colour: the default.
        screen_text_color: if f.release.has_screen_text() {
            four!(td, 18)
        } else {
            [63, 63, 63, 255]
        },
    });
    s
}

/// The most places of layer folders read. A folder is read once for each place
/// that names it, so a short chain of them can have any number of places.
const FOLDERS: usize = 10_000;

/// The reader of the layer folders. Folders nest a few levels in practice;
/// a file that points a folder at itself or at an ancestor, or fans out past
/// what any file holds, reads as far as `left` allows.
struct Folders<'a> {
    layer_ids: &'a [u32],
    records: &'a Records<'a>,
    /// The offset and the length of each folder, by its slot.
    places: &'a HashMap<u32, (usize, usize)>,
    /// The folders the one being read is in.
    path: Vec<u32>,
    /// How many more folders are read.
    left: usize,
    /// The persistent ids of the folders read, in pre-order.
    pids: Vec<u32>,
    /// The folders left out for their depth, each reported once.
    cut: HashSet<u32>,
    /// A folder was left out for want of `left`.
    full: bool,
    diagnostics: &'a mut Vec<crate::Diagnostic>,
}

impl Folders<'_> {
    fn of(&mut self, list: &[Ptr]) -> Vec<crate::LayerFolder> {
        let ids = list.iter().filter_map(Ptr::id);
        ids.filter_map(|id| self.folder(id)).collect()
    }

    fn folder(&mut self, id: u32) -> Option<crate::LayerFolder> {
        let records = self.records;
        let Some(Body::LayerGroup(g)) = records.get(&id) else {
            return None;
        };
        if self.path.contains(&id) {
            return None;
        }
        // Folders nest by references, which the depth of the records does
        // not bound. The cut is the one of the 2021+ reader.
        if self.path.len() >= crate::features::FOLDER_DEPTH {
            if self.cut.insert(id) {
                let (at, bytes) = self.places.get(&id).copied().unwrap_or_default();
                self.diagnostics.push(crate::Diagnostic::Skipped {
                    class: "layer folders nested too deep".into(),
                    at,
                    bytes,
                });
            }
            return None;
        }
        // The reader of the folders' dictionaries stops at the same place, so
        // one diagnostic names both.
        if self.left == 0 {
            if !std::mem::replace(&mut self.full, true) {
                let (at, bytes) = self.places.get(&id).copied().unwrap_or_default();
                self.diagnostics.push(crate::Diagnostic::Skipped {
                    class: format!("layer folders and their dictionaries past {FOLDERS} places"),
                    at,
                    bytes,
                });
            }
            return None;
        }
        self.left = self.left.saturating_sub(1);
        // A folder is read once for each place it has.
        let texts = g.name.0.len().saturating_mul(2);
        let layers = g.layers.len().saturating_mul(size_of::<usize>());
        let turns =
            (g.layers.len().saturating_mul(self.layer_ids.len())).saturating_add(g.children.len());
        let held = size_of::<crate::LayerFolder>()
            .saturating_add(texts)
            .saturating_add(layers);
        records.budget.copy(held).ok()?;
        records.budget.charge(turns).ok()?;
        self.pids.push(g.pre.pid);
        let layer_ids = self.layer_ids;
        let layers = g.layers.iter().filter_map(Ptr::id);
        let layers = layers
            .filter_map(|id| layer_ids.iter().position(|x| *x == id))
            .collect();
        self.path.push(id);
        let folders = self.of(&g.children);
        self.path.pop();
        Some(crate::LayerFolder {
            name: g.name.text(),
            hidden: g.hidden != 0,
            hidden_on_new_pages: false,
            layers,
            folders,
        })
    }
}

/// The layer line styles and layer folders a release 2019 or 2020 file
/// holds, in the terms of `RawModel::features`: layers by their index in
/// the layer list, line styles by their place in the file's style list.
/// `places` holds the offset and the length of each layer folder.
fn features(
    f: &File17,
    records: &Records<'_>,
    places: &HashMap<u32, (usize, usize)>,
    object_ids: &mut crate::ObjectIds,
    diagnostics: &mut Vec<crate::Diagnostic>,
) -> crate::Features {
    let mut out = crate::Features::default();
    let layer_ids: Vec<u32> = f.space.layers.iter().filter_map(|p| p.id()).collect();
    let styles: Vec<u32> = f.line_styles.iter().filter_map(|p| p.id()).collect();
    if f.release.has_pids() {
        for (at, p) in f.line_styles.iter().enumerate() {
            if let Some(Body::LineStyle(l)) = p.id().and_then(|id| records.get(&id)) {
                crate::ObjectIds::push(&mut object_ids.line_styles, at, l.pre.pid);
            }
        }
    }
    for (i, id) in layer_ids.iter().enumerate() {
        let Some(Body::Layer(l)) = records.get(id) else {
            continue;
        };
        if l.tail != 0 {
            out.layer_page_behavior.push((i, l.tail));
        }
        let turns = l.style.id().map_or(0, |_| styles.len());
        if records.budget.charge(turns.saturating_add(1)).is_err() {
            break;
        }
        if let Some(s) = l
            .style
            .id()
            .and_then(|id| styles.iter().position(|s| *s == id))
        {
            out.layer_line_styles.push((i, s));
        }
    }
    for (k, p) in f.scenes.iter().enumerate() {
        if !f.release.scene_has_pair() {
            break;
        }
        let Some(Body::Scene(sc)) = p.id().and_then(|id| records.get(&id)) else {
            continue;
        };
        let (t, d) = (
            (sc.f[0] >= 0.0).then_some(sc.f[0]),
            (sc.f[1] >= 0.0).then_some(sc.f[1]),
        );
        if t.is_some() || d.is_some() {
            out.scene_pages.push((
                k,
                crate::features::PageExtras {
                    transition_s: t,
                    delay_s: d,
                    ..Default::default()
                },
            ));
        }
    }
    let mut folders = Folders {
        layer_ids: &layer_ids,
        records,
        places,
        path: Vec::new(),
        left: FOLDERS,
        pids: Vec::new(),
        cut: HashSet::new(),
        full: false,
        diagnostics,
    };
    out.layer_folders = folders.of(&f.space.groups.2);
    let pids = folders.pids;
    if f.release.has_pids() {
        for (at, pid) in pids.into_iter().enumerate() {
            crate::ObjectIds::push(&mut object_ids.layer_folders, at, pid);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::stream_file::{AttrContainer, AttrNamed, Body, File17, Pre, Ptr};
    use crate::{header, Diagnostic, RawModel};
    use std::path::PathBuf;

    /// A list that names one scene many times takes two bytes for each, and
    /// each is a copy of the scene in the model.
    #[test]
    fn a_scene_listed_many_times_is_charged_each_time() {
        let path = "../../corpus/2017/two-scenes.skp";
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path);
        let bytes = std::fs::read(path).unwrap();
        let mut f = crate::stream_file::File17::read(&bytes).unwrap();
        let first = f.scenes[0].id().unwrap();
        let used = |bytes: &[u8]| {
            let budget = crate::budget::Budget::unlimited();
            let scenes = super::read(bytes, &budget).unwrap().settings.scenes;
            (scenes.len(), budget.used())
        };
        let (scenes, once) = used(&bytes);
        let more = 1000;
        f.scenes
            .extend((0..more).map(|_| crate::stream_file::Ptr::Ref(first)));
        let file = f.write().unwrap();
        let (listed, many) = used(&file);
        assert_eq!(listed, scenes + more);
        let copies = more * std::mem::size_of::<crate::settings::Scene>();
        assert!(many.1 - once.1 >= copies as u64, "{once:?} {many:?}");
        // Under a limit between the two the read is refused as a limit.
        let limit = crate::ReadOptions::new().memory(once.1 + copies as u64 / 2);
        let e = RawModel::parse_within(&file, &limit.budget()).unwrap_err();
        assert_eq!(e.kind(), crate::ErrorKind::Limit);
        assert!(e.message().starts_with("the read passed its memory limit"));
        let e = crate::StreamDocument::open_within(&file, &limit.budget()).unwrap_err();
        assert_eq!(e.kind(), crate::ErrorKind::Limit);
    }

    /// A 2020 file whose list of layer folders names one folder `places`
    /// times. The folder's attribute container holds a chain of `levels`
    /// dictionaries, each in the container of the one before, and the last
    /// container the pointers `held` gives for the slot of the folder.
    fn folder_places(places: usize, levels: usize, held: &dyn Fn(u32) -> Vec<Ptr>) -> Vec<u8> {
        let mut m = crate::Model::new();
        m.add_layer_folder("F", None).unwrap();
        let options = crate::WriteOptions::new().release(crate::Release::R2020);
        let bytes = m.to_bytes(&options.unchecked()).unwrap().bytes;
        let mut f = File17::read(&bytes).unwrap();
        let list = &mut f.space.groups.2;
        let Ptr::New(folder) = &mut list[0] else {
            panic!("a folder");
        };
        let slot = folder.id;
        // Ids no object of the file has.
        let mut next = 1_000_000;
        let mut id = || {
            next += 1;
            next
        };
        let container = |id, dictionaries| {
            let pre = Pre::default();
            Ptr::new(id, Body::AttrContainer(AttrContainer { pre, dictionaries }))
        };
        let mut attrs = container(id(), held(slot));
        for _ in 0..levels {
            let mut dictionary = AttrNamed::default();
            dictionary.pre.attrs = attrs;
            let named = Ptr::new(id(), Body::AttrNamed(dictionary));
            attrs = container(id(), vec![named]);
        }
        folder.body.pre_mut().unwrap().attrs = attrs;
        list.extend((1..places).map(|_| Ptr::Ref(slot)));
        f.write().unwrap()
    }

    /// Reading the folders again for each of their places looks again at all
    /// their attribute containers hold, whether it is read or not.
    #[test]
    fn what_a_container_holds_is_charged_each_time_it_is_looked_at() {
        let work = |file: &[u8], places: usize| {
            let budget = crate::budget::Budget::unlimited();
            let read = super::read(file, &budget).unwrap();
            assert_eq!(read.features.layer_folders.len(), places);
            budget.used().0
        };
        let (places, more) = (200, 1000);
        type Held<'a> = &'a dyn Fn(u32) -> Vec<Ptr>;
        let other = |n: usize| move |folder: u32| vec![Ptr::Ref(folder); n];
        let past = super::MAX_NESTING + 1;
        let cases: [(&str, usize, Held<'_>, Held<'_>); 2] = [
            ("past the limit", past, &other(1), &other(1 + more)),
            ("within the limit", 0, &other(1), &other(1 + more)),
        ];
        for (case, levels, few, many) in cases {
            let of = |held: Held<'_>, n| work(&folder_places(n, levels, held), n);
            // The read of the file itself, without its places.
            let once = of(many, 1) - of(few, 1);
            let each = of(many, places) - of(few, places) - once;
            let least = ((places - 1) * more) as u64;
            assert!(each >= least, "{case}: {each} units, {least} looked at");
        }
    }

    /// The stream-container files to compare the readers on: the corpus, and the
    /// local directories `SKPWRIGHT_WRITE_MODELS` names (searched two
    /// levels deep).
    fn files() -> Vec<PathBuf> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        let mut dirs = vec![root.join("2017"), root.join("third-party")];
        if let Some(extra) = std::env::var_os("SKPWRIGHT_WRITE_MODELS") {
            for d in std::env::split_paths(&extra) {
                if let Ok(rd) = std::fs::read_dir(&d) {
                    dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
                }
                dirs.push(d);
            }
        }
        let mut out = Vec::new();
        for d in dirs {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for p in rd.flatten().map(|e| e.path()) {
                if p.extension().and_then(|e| e.to_str()) == Some("skp") {
                    out.push(p);
                }
            }
        }
        out.sort();
        out
    }

    /// The parts of a model, each as text.
    fn parts(m: &RawModel) -> Vec<(&'static str, String)> {
        let diagnostics: Vec<&Diagnostic> = m
            .diagnostics
            .iter()
            .filter(|d| !matches!(d, Diagnostic::PadSlotBound { .. } | Diagnostic::WholeFile))
            .collect();
        vec![
            ("version", format!("{:?}", m.version)),
            ("model_guid", format!("{:?}", m.model_guid)),
            ("definitions", format!("{:#?}", m.definitions)),
            ("instances", format!("{:#?}", m.instances)),
            ("geometry", format!("{:#?}", m.geometry)),
            ("materials", {
                // One line a material, the image by its length.
                let mut m = m.materials.clone();
                let mut lens = Vec::new();
                for x in m.iter_mut() {
                    if let crate::Material::Textured { image_bytes, .. } = x {
                        lens.push(image_bytes.take().map(|b| b.len()));
                    } else {
                        lens.push(None);
                    }
                }
                m.iter()
                    .zip(lens)
                    .map(|(x, l)| format!("{x:?} image {l:?}\n"))
                    .collect()
            }),
            ("layers", format!("{:#?}", m.layers)),
            ("scenes", format!("{:#?}", m.scenes)),
            ("guides", format!("{:#?}", m.guides)),
            ("attributes", format!("{:#?}", m.attributes)),
            ("images", format!("{:#?}", m.images)),
            ("camera", format!("{:#?}", m.camera)),
            ("rendering", format!("{:#?}", m.rendering)),
            ("shadows", format!("{:#?}", m.shadows)),
            ("units", format!("{:#?}", m.units)),
            ("styles", short(format!("{:#?}", m.styles))),
            ("active_style", format!("{:?}", m.active_style)),
            ("watermarks", short(format!("{:#?}", m.watermarks))),
            ("fonts", format!("{:#?}", m.fonts)),
            ("texts", format!("{:#?}", m.texts)),
            ("dimensions", format!("{:#?}", m.dimensions)),
            ("axes", format!("{:?}", m.axes)),
            ("text_defaults", format!("{:?}", m.text_defaults)),
            ("dimension_defaults", format!("{:?}", m.dimension_defaults)),
            ("anti_aliased", format!("{:?}", m.anti_aliased_textures)),
            ("animation", format!("{:?}", m.animation)),
            ("geo_located", format!("{:?}", m.geo_located)),
            ("definition_links", format!("{:?}", m.definition_links)),
            ("layer_links", format!("{:?}", m.layer_links)),
            ("material_links", format!("{:?}", m.material_links)),
            ("diagnostics", format!("{diagnostics:#?}")),
        ]
    }

    /// A debug text with every byte of an image left out.
    fn short(text: String) -> String {
        text.lines()
            .filter(|l| {
                let t = l.trim().trim_end_matches(',');
                t.is_empty() || t.parse::<u8>().is_err()
            })
            .map(|l| format!("{l}\n"))
            .collect()
    }

    /// Where two texts first differ, with the lines around.
    fn first_difference(a: &str, b: &str) -> String {
        let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
        let at = la
            .iter()
            .zip(&lb)
            .position(|(x, y)| x != y)
            .unwrap_or(la.len().min(lb.len()));
        let show = |l: &[&str]| -> String {
            l[at.saturating_sub(4)..(at + 8).min(l.len())]
                .iter()
                .map(|x| format!("      {x}\n"))
                .collect()
        };
        format!(
            "    line {at} of {}/{}\n    walk:\n{}    grammar:\n{}",
            la.len(),
            lb.len(),
            show(&la),
            show(&lb)
        )
    }

    /// On every corpus file the grammar reads what the walk reads, and
    /// more: the fonts of the annotation defaults, which the walk ends
    /// before; the end of a definition whose thumbnail is a JPEG, which
    /// the walk puts before the image's quality (§8.2); the previews,
    /// the dictionaries and the active layer, which the walk never read.
    /// The flat attribute list is the exception. The walk cannot tell a
    /// dictionary's entries from an option set's and lists both, so the
    /// grammar's list is its entries in order with some left out.
    #[test]
    fn the_grammar_reads_what_the_walk_reads() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        let mut read = 0;
        for dir in ["2017", "third-party"] {
            for e in std::fs::read_dir(root.join(dir)).unwrap().flatten() {
                let path = e.path();
                if path.extension().and_then(|e| e.to_str()) != Some("skp") {
                    continue;
                }
                let d = std::fs::read(&path).unwrap();
                let Some(hdr) = header::parse_header(&d) else {
                    continue;
                };
                if !hdr.version.starts_with("{17.") {
                    continue;
                }
                let name = path.display();
                let mut g = RawModel::parse_grammar(&d, &hdr, crate::budget::unlimited())
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                let mut w = RawModel::parse_walk(&d, hdr, crate::budget::unlimited()).unwrap();
                assert!(
                    g.definitions.iter().any(|d| d.thumbnail_camera.is_some())
                        || g.definitions.is_empty(),
                    "{name}: previews"
                );
                for def in &mut g.definitions {
                    def.thumbnail = None;
                    def.thumbnail_camera = None;
                }
                for s in &mut g.scenes {
                    s.thumbnail = None;
                }
                g.thumbnail = None;
                g.preview = None;
                g.dictionaries.clear();
                // The walk reads no root relationship.
                for root in g.geometry.iter_mut().filter(|r| r.def_index.is_none()) {
                    root.relationships.clear();
                }
                g.active_layer = None;
                g.current_material = None;
                // The walk reads no style items beyond the settings, and
                // says so once.
                let held = g.styles.iter().any(|s| !s.items.is_empty());
                let before = w.diagnostics.len();
                w.diagnostics.retain(|d| {
                    !matches!(d, crate::Diagnostic::Skipped { class, .. } if class == "style settings")
                });
                assert_eq!(
                    before - w.diagnostics.len(),
                    usize::from(held),
                    "{name}: style items"
                );
                for s in &mut g.styles {
                    s.items.clear();
                }
                // The scene flags the walk carries are the grammar's.
                let flags = |r: &RawModel| -> Vec<u8> {
                    (0..r.scenes.len())
                        .map(|i| r.carried.scene_flag(i, &r.scenes[i]))
                        .collect()
                };
                assert_eq!(flags(&w), flags(&g), "{name}: scene flags");
                let mut scanned = w.attributes.iter();
                assert!(
                    g.attributes.iter().all(|a| scanned.any(|b| a == b)),
                    "{name}: attributes"
                );
                for ((part, a), (_, b)) in parts(&w).into_iter().zip(parts(&g)) {
                    let (a, b) = match part {
                        "attributes" | "text_defaults" => continue,
                        "geometry" => {
                            let ends = |t: String| -> String {
                                t.lines()
                                    .filter(|l| !l.trim_start().starts_with("end: "))
                                    .map(|l| format!("{l}\n"))
                                    .collect()
                            };
                            (ends(a), ends(b))
                        }
                        _ => (a, b),
                    };
                    assert!(a == b, "{name}: {part}\n{}", first_difference(&a, &b));
                }
                let (a, b) = (w.text_defaults.unwrap(), g.text_defaults.unwrap());
                assert_eq!(
                    (a.arrow, a.leader_text_color, a.screen_text_color, a.leader),
                    (b.arrow, b.leader_text_color, b.screen_text_color, b.leader),
                    "{name}"
                );
                assert!(b.font.is_some() && b.screen_font.is_some(), "{name}");
                read += 1;
            }
        }
        assert!(read >= 70, "{read} files");
    }

    /// Survey: what a file loses when it is read into a model and the
    /// model is written as a stream-container file. Both files are held as records
    /// and every field is counted by the record it belongs to and its
    /// value; what the source holds more of than the written file is
    /// listed by field, with an example value.
    #[test]
    #[ignore]
    fn survey_what_a_round_trip_loses() {
        use crate::stream_file::{describe, File17};
        let text = |f: &File17| describe(f, crate::budget::unlimited()).unwrap();
        fn fields(text: &str) -> std::collections::HashMap<String, i64> {
            let mut out: std::collections::HashMap<String, i64> = Default::default();
            // The records a line lies in, by their indentation.
            let mut open: Vec<(usize, String)> = Vec::new();
            for line in text.lines() {
                let indent = line.len() - line.trim_start().len();
                let t = line.trim().trim_end_matches(',');
                while open.last().is_some_and(|(i, _)| *i >= indent) {
                    open.pop();
                }
                if let Some(name) = t.strip_suffix(" {").or_else(|| t.strip_suffix("(")) {
                    let name = name.rsplit(": ").next().unwrap_or(name);
                    open.push((indent, name.to_string()));
                    continue;
                }
                let Some((field, value)) = t.split_once(": ") else {
                    continue;
                };
                if field == "id" || value.starts_with("Ref") || field == "pid" || field == "guid" {
                    continue;
                }
                let owner = open
                    .iter()
                    .rev()
                    .map(|(_, n)| n.as_str())
                    .find(|n| n.ends_with("17") || n.chars().next().is_some_and(char::is_uppercase))
                    .unwrap_or("File17");
                *out.entry(format!("{owner}.{field} = {value}")).or_default() += 1;
            }
            out
        }
        let only = std::env::var("SKPWRIGHT_READ17_PART").ok();
        let mut lost: std::collections::BTreeMap<String, (i64, String, String)> =
            Default::default();
        let mut read = 0;
        for path in files() {
            let Ok(d) = std::fs::read(&path) else {
                continue;
            };
            if d.len() > 30_000_000 {
                continue;
            }
            let Some(hdr) = header::parse_header(&d) else {
                continue;
            };
            if !hdr.version.starts_with("{17.") {
                continue;
            }
            let (Ok(source), Ok(model)) = (File17::read(&d), RawModel::parse(&d)) else {
                continue;
            };
            let Ok(built) = crate::stream_build::from_model_for(&model, crate::Release::R2017)
            else {
                continue;
            };
            read += 1;
            let (a, b) = (fields(&text(&source)), fields(&text(&built.file)));
            if let Some(part) = &only {
                // Both sides of one field, file by file.
                let side = |m: &std::collections::HashMap<String, i64>,
                            o: &std::collections::HashMap<String, i64>| {
                    let mut v: Vec<String> = m
                        .iter()
                        .filter(|(k, n)| {
                            k.starts_with(part.as_str()) && **n > o.get(*k).copied().unwrap_or(0)
                        })
                        .map(|(k, n)| {
                            format!(
                                "{}x {}",
                                n - o.get(k).copied().unwrap_or(0),
                                k[part.len()..].chars().take(90).collect::<String>()
                            )
                        })
                        .collect();
                    v.sort();
                    v.truncate(6);
                    v
                };
                let (x, y) = (side(&a, &b), side(&b, &a));
                if !x.is_empty() || !y.is_empty() {
                    eprintln!(
                        "{:?}\n  source {x:?}\n  written {y:?}",
                        path.file_name().unwrap()
                    );
                }
            }
            for (key, n) in a {
                let more = n - b.get(&key).copied().unwrap_or(0);
                if more > 0 {
                    let (field, value) = key.split_once(" = ").unwrap();
                    let e =
                        lost.entry(field.to_string())
                            .or_insert((0, String::new(), String::new()));
                    e.0 += more;
                    if e.1.is_empty() {
                        e.1 = value.chars().take(60).collect();
                        e.2 = path.file_name().unwrap().to_string_lossy().into_owned();
                    }
                }
            }
        }
        eprintln!("{read} files");
        for (field, (n, value, file)) in lost {
            eprintln!("{n:>9}  {field}  e.g. {value}  ({file})");
        }
    }

    // ------------------------------------------------ nested dictionaries

    use crate::Owner;
    use std::collections::HashMap;

    fn nested_file() -> Vec<u8> {
        std::fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017/attr-nested.skp"),
        )
        .unwrap()
    }

    fn body_of(p: &mut Ptr) -> &mut Body {
        match p {
            Ptr::New(o) => &mut o.body,
            other => panic!("not written here: {other:?}"),
        }
    }

    /// The model's `outer` record.
    fn outer_of(f: &mut File17) -> &mut AttrNamed {
        let Body::AttrContainer(c) = body_of(&mut f.space.pre.attrs) else {
            panic!("the model's container");
        };
        c.dictionaries
            .iter_mut()
            .filter_map(|p| match p {
                Ptr::New(o) => match &mut o.body {
                    Body::AttrNamed(d) => Some(d),
                    _ => None,
                },
                _ => None,
            })
            .find(|d| d.name.text() == "outer")
            .expect("outer")
    }

    fn named_record(id: u32, name: &str, attrs: Ptr) -> Ptr {
        Ptr::new(
            id,
            Body::AttrNamed(AttrNamed {
                pre: Pre { attrs, pid: 0 },
                name: name.into(),
                ..Default::default()
            }),
        )
    }

    fn container_record(id: u32, dictionaries: Vec<Ptr>) -> Ptr {
        Ptr::new(
            id,
            Body::AttrContainer(AttrContainer {
                pre: Pre::default(),
                dictionaries,
            }),
        )
    }

    /// The model's `outer` with what `change` gives it, read back.
    fn read_changed(
        change: impl FnOnce(&mut AttrNamed),
    ) -> (crate::Dictionary, Vec<(Owner, usize)>) {
        let mut f = File17::read(&nested_file()).unwrap();
        change(outer_of(&mut f));
        let m = RawModel::parse(&f.write().unwrap()).unwrap();
        assert!(
            m.diagnostics.contains(&Diagnostic::WholeFile),
            "{:?}",
            m.diagnostics
        );
        let cut = m
            .diagnostics
            .iter()
            .filter_map(|d| match d {
                Diagnostic::DictionaryNesting { owner, level } => Some((*owner, *level)),
                _ => None,
            })
            .collect();
        let outer = m
            .dictionaries
            .iter()
            .filter(|a| a.owner == Owner::Model)
            .flat_map(|a| &a.dictionaries)
            .find(|d| d.name == "outer")
            .expect("outer")
            .clone();
        (outer, cut)
    }

    /// Give `outer` a chain of `levels` dictionaries below it.
    fn chain(outer: &mut AttrNamed, levels: u32) {
        let mut attrs = Ptr::Null;
        for n in (1..=levels).rev() {
            let dictionary = named_record(1_000_000 + 2 * n, "level", attrs);
            attrs = container_record(1_000_001 + 2 * n, vec![dictionary]);
        }
        outer.pre.attrs = attrs;
    }

    fn depth_of(d: &crate::Dictionary) -> usize {
        d.children.first().map_or(0, |c| 1 + depth_of(c))
    }

    #[test]
    fn the_stream_reader_cuts_past_sixteen_levels() {
        let (outer, cut) = read_changed(|d| chain(d, 16));
        assert_eq!((depth_of(&outer), cut), (16, vec![]));
        let (outer, cut) = read_changed(|d| chain(d, 20));
        assert_eq!((depth_of(&outer), cut), (16, vec![(Owner::Model, 17)]));
    }

    /// A container first reached past the limit, and cut there, is still
    /// read where a shallower dictionary names it.
    #[test]
    fn a_container_cut_deep_is_read_where_it_is_shallow() {
        let (outer, cut) = read_changed(|d| {
            let deep = named_record(900_000, "deep", Ptr::Null);
            let mut attrs = container_record(900_001, vec![deep]);
            for n in (1..=16u32).rev() {
                let dictionary = named_record(1_000_000 + 2 * n, "level", attrs);
                attrs = container_record(1_000_001 + 2 * n, vec![dictionary]);
            }
            let Ptr::New(chain) = attrs else {
                panic!("a new container");
            };
            let Body::AttrContainer(mut c) = chain.body else {
                panic!("a container");
            };
            let shallow = named_record(900_002, "shallow", Ptr::Ref(900_001));
            c.dictionaries.push(shallow);
            d.pre.attrs = Ptr::new(chain.id, Body::AttrContainer(c));
        });
        assert_eq!(cut, [(Owner::Model, 17)]);
        let names: Vec<&str> = outer.children.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["level", "shallow"]);
        let below: Vec<&str> = outer.children[1]
            .children
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(below, ["deep"]);
    }

    /// A container past the limit that many level-16 dictionaries name is
    /// entered once, not rescanned for each of them: N back-references to a
    /// non-dictionary object in a shared container C, named by M level-16
    /// dictionaries, is M × N work with a rescan per name.
    #[test]
    fn a_container_cut_deep_is_scanned_once_not_per_name() {
        const N: u32 = 70_000;
        const M: u32 = 70_000;
        let started = std::time::Instant::now();
        let (outer, _) = read_changed(|d| {
            // C's first entry is a container that is not a dictionary; the
            // rest refer back to it, so each scan of C finds N non-dictionaries.
            let x = Ptr::new(
                800_000,
                Body::AttrContainer(AttrContainer {
                    pre: Pre::default(),
                    dictionaries: Vec::new(),
                }),
            );
            let mut entries = vec![x];
            entries.extend((1..N).map(|_| Ptr::Ref(800_000)));
            // C is written in the top container, ahead of every reference to it.
            let mut top = vec![Ptr::new(
                800_001,
                Body::AttrContainer(AttrContainer {
                    pre: Pre::default(),
                    dictionaries: entries,
                }),
            )];
            let level16: Vec<Ptr> = (0..M)
                .map(|i| named_record(2_000_000 + i, "level", Ptr::Ref(800_001)))
                .collect();
            let mut attrs = container_record(900_100, level16);
            for n in (1..=15u32).rev() {
                let dictionary = named_record(1_000_000 + 2 * n, "level", attrs);
                attrs = container_record(1_000_001 + 2 * n, vec![dictionary]);
            }
            let Ptr::New(chain) = attrs else {
                panic!("a new container");
            };
            let Body::AttrContainer(c) = chain.body else {
                panic!("a container");
            };
            top.extend(c.dictionaries);
            d.pre.attrs = Ptr::new(
                chain.id,
                Body::AttrContainer(AttrContainer {
                    pre: Pre::default(),
                    dictionaries: top,
                }),
            );
        });
        let elapsed = started.elapsed();
        let mut level = &outer;
        for _ in 0..15 {
            level = &level.children[0];
        }
        assert_eq!(level.children.len(), M as usize);
        assert!(
            elapsed < std::time::Duration::from_secs(10),
            "read in {elapsed:?}"
        );
    }

    /// Two pointers to one dictionary: two wide at every level would be
    /// 2^16 dictionaries inside the depth limit.
    #[test]
    fn a_repeated_dictionary_is_read_once() {
        let (outer, cut) = read_changed(|d| {
            let child = named_record(1_000_000, "child", Ptr::Null);
            d.pre.attrs = container_record(1_000_001, vec![child, Ptr::Ref(1_000_000)]);
        });
        assert_eq!(outer.children.len(), 1);
        assert_eq!(cut.len(), 1);
        assert_eq!(cut[0].0, Owner::Model);

        let (outer, cut) = read_changed(|d| {
            let mut attrs = Ptr::Null;
            for n in (1..=16u32).rev() {
                let id = 1_000_000 + 2 * n;
                let dictionary = named_record(id, "level", attrs);
                attrs = container_record(id + 1, vec![dictionary, Ptr::Ref(id)]);
            }
            d.pre.attrs = attrs;
        });
        assert_eq!((depth_of(&outer), outer.children.len()), (16, 1));
        assert!(!cut.is_empty() && cut.iter().all(|c| c.0 == Owner::Model));
    }

    #[test]
    fn a_pointer_back_to_an_ancestor_ends_there() {
        let mut f = File17::read(&nested_file()).unwrap();
        let Ptr::New(container) = &f.space.pre.attrs else {
            panic!("the model's container");
        };
        let root = container.id;
        outer_of(&mut f).pre.attrs = container_record(
            1_000_001,
            vec![named_record(1_000_000, "child", Ptr::Ref(root))],
        );
        let m = RawModel::parse(&f.write().unwrap()).unwrap();
        let outer = m
            .dictionaries
            .iter()
            .filter(|a| a.owner == Owner::Model)
            .flat_map(|a| &a.dictionaries)
            .find(|d| d.name == "outer")
            .expect("outer");
        assert_eq!(outer.children.len(), 1);
        assert!(outer.children[0].children.is_empty());
        assert!(
            m.diagnostics.iter().any(|d| matches!(
                d,
                Diagnostic::DictionaryNesting {
                    owner: Owner::Model,
                    ..
                }
            )),
            "{:?}",
            m.diagnostics
        );
    }

    /// A nested `CAttributeNamed` names its container as any entity does,
    /// and is no owner of attributes for that.
    #[test]
    fn a_nested_dictionary_is_no_owner_of_its_own() {
        let (_, c) = File17::collect(&nested_file()).unwrap();
        let dictionaries = c
            .attributes
            .iter()
            .filter(|(owner, _)| matches!(c.records.get(owner), Some(Body::AttrNamed(_))))
            .count();
        assert_eq!(dictionaries, 0);
    }

    /// A textured material's container hangs from the entity preamble, as
    /// in files SketchUp writes, not from the texture. The reader accepts
    /// either, so a read back cannot tell the two apart.
    #[test]
    fn a_textured_materials_container_hangs_from_its_preamble() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2026/house.skp");
        let mut m = RawModel::parse(&std::fs::read(path).unwrap()).unwrap();
        let at = m
            .materials
            .iter()
            .position(|x| matches!(x, crate::Material::Textured { .. }))
            .expect("a textured material");
        let crate::Material::Textured { name, .. } = &m.materials[at] else {
            unreachable!();
        };
        let name = name.clone();
        let owner = Owner::Material(at);
        m.dictionaries.retain(|a| a.owner != owner);
        let mut dictionary = crate::Dictionary::new("textured");
        dictionary.children = vec![crate::Dictionary::new("child")];
        m.dictionaries.push(crate::Attributes {
            owner,
            dictionaries: vec![dictionary],
        });
        let built = crate::stream_build::from_model_for(&m, crate::Release::R2017).unwrap();
        let (_, c) = File17::collect(&built.file.write().unwrap()).unwrap();
        let material = c
            .records
            .values()
            .find_map(|b| match b {
                Body::Material(x) if x.name.text() == name => Some(x),
                _ => None,
            })
            .expect("the material");
        let texture = material.texture.as_ref().expect("its texture");
        assert_eq!(texture.attrs.id(), None, "texture.attrs");
        let container = material.pre.attrs.id().expect("pre.attrs");
        let Some(Body::AttrContainer(held)) = c.records.get(&container) else {
            panic!("pre.attrs names no container");
        };
        let names: Vec<String> = held
            .dictionaries
            .iter()
            .filter_map(|p| match c.records.get(&p.id()?) {
                Some(Body::AttrNamed(d)) => Some(d.name.text()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["textured"]);
    }

    /// Every record that holds others, as text, and sorted. A store id is
    /// given relative to that of the record, so the order in which the
    /// subtree is laid out is part of the text.
    fn holders(file: &[u8]) -> Vec<String> {
        fn text(root: u32, id: u32, records: &HashMap<u32, Body>) -> String {
            let at = i64::from(id) - i64::from(root);
            at.to_string()
                + " "
                + &match records.get(&id) {
                    Some(Body::AttrNamed(d)) => format!(
                        "named pid={} four={:?} name={:?} entries={:?} tail={} {}",
                        d.pre.pid,
                        d.four,
                        d.name.text(),
                        d.entries,
                        d.tail,
                        d.pre.attrs.id().map_or(String::new(), |next| format!(
                            "[{}]",
                            text(root, next, records)
                        )),
                    ),
                    Some(Body::AttrContainer(c)) => format!(
                        "container pid={} attrs={} {}",
                        c.pre.pid,
                        c.pre.attrs.id().is_some(),
                        c.dictionaries
                            .iter()
                            .filter_map(|p| p.id())
                            .map(|k| format!("({})", text(root, k, records)))
                            .collect::<String>()
                    ),
                    _ => String::new(),
                }
        }
        let (_, c) = File17::collect(file).unwrap();
        let mut out: Vec<String> = c
            .records
            .iter()
            .filter(|(_, b)| matches!(b, Body::AttrNamed(d) if d.pre.attrs.id().is_some()))
            .map(|(id, _)| text(*id, *id, &c.records))
            .collect();
        out.sort();
        out
    }

    /// The nested records of a rebuild are the ones SketchUp 2017 wrote:
    /// their preambles, their four bytes, their order and their tails.
    #[test]
    fn a_rebuild_writes_the_nested_records_of_the_source() {
        let source = nested_file();
        let want = holders(&source);
        assert_eq!(want.len(), 4, "{want:#?}");
        let model = RawModel::parse(&source).unwrap();
        let built = crate::stream_build::from_model_for(&model, crate::Release::R2017).unwrap();
        assert_eq!(holders(&built.file.write().unwrap()), want);
    }

    /// What the nested dictionaries of one file, or of several, look
    /// like (§10.5). Counts only: a level is a dictionary's depth below
    /// those of its owner.
    #[derive(Default)]
    struct NestedSurvey {
        files: usize,
        max_level: usize,
        /// Dictionaries by level.
        levels: std::collections::BTreeMap<usize, usize>,
        /// `four` of a `CAttributeNamed`, by (nested, bytes).
        four: std::collections::BTreeMap<(bool, [u8; 4]), usize>,
        /// Whether the prefix pid is nonzero, by (object, nested, nonzero).
        pids: std::collections::BTreeMap<(&'static str, bool, bool), usize>,
        /// Store ids of what a nested pointer names, against the holder.
        order: std::collections::BTreeMap<&'static str, usize>,
        /// `tail` by (nested, value).
        tail: std::collections::BTreeMap<(bool, u32), usize>,
    }

    impl NestedSurvey {
        fn file(&mut self, c: &crate::stream_ar::Collected) {
            let records = &c.records;
            let inner: std::collections::HashSet<u32> = records
                .values()
                .filter_map(|b| match b {
                    Body::AttrNamed(d) => d.pre.attrs.id(),
                    _ => None,
                })
                .collect();
            if inner.is_empty() {
                return;
            }
            self.files += 1;
            let mut uses: std::collections::HashMap<u32, usize> = Default::default();
            for b in records.values() {
                match b {
                    Body::AttrNamed(d) => {
                        if let Some(id) = d.pre.attrs.id() {
                            *uses.entry(id).or_default() += 1;
                        }
                    }
                    Body::AttrContainer(c) => {
                        for p in &c.dictionaries {
                            if let Some(id) = p.id() {
                                *uses.entry(id).or_default() += 1;
                            }
                        }
                    }
                    _ => {}
                }
            }
            *self.order.entry("objects named twice").or_default() +=
                uses.values().filter(|&&n| n > 1).count();
            let mut roots: Vec<u32> = records
                .iter()
                .filter(|(id, b)| matches!(b, Body::AttrContainer(_)) && !inner.contains(id))
                .map(|(id, _)| *id)
                .collect();
            roots.sort();
            let mut todo: Vec<(u32, usize)> = roots.into_iter().map(|r| (r, 0)).collect();
            while let Some((container, level)) = todo.pop() {
                let Some(Body::AttrContainer(c)) = records.get(&container) else {
                    continue;
                };
                let nested = level > 0;
                *self
                    .pids
                    .entry(("container", nested, c.pre.pid != 0))
                    .or_default() += 1;
                if c.pre.attrs.id().is_some() {
                    *self.order.entry("a container with attributes").or_default() += 1;
                }
                let mut before = container;
                for p in &c.dictionaries {
                    let Some(id) = p.id() else { continue };
                    let Some(Body::AttrNamed(d)) = records.get(&id) else {
                        continue;
                    };
                    assert!(level < 1000, "a chain of dictionaries does not end");
                    self.max_level = self.max_level.max(level);
                    *self.levels.entry(level).or_default() += 1;
                    *self.four.entry((nested, d.four)).or_default() += 1;
                    *self.tail.entry((nested, d.tail)).or_default() += 1;
                    *self
                        .pids
                        .entry(("dictionary", nested, d.pre.pid != 0))
                        .or_default() += 1;
                    if nested {
                        // A class declaration takes a slot too, so the
                        // first of each class is two on.
                        let step = match id.checked_sub(before) {
                            Some(1) => "child id: previous + 1",
                            Some(2) => "child id: previous + 2",
                            Some(_) => "child id: further on",
                            None => "child id: earlier",
                        };
                        *self.order.entry(step).or_default() += 1;
                    }
                    before = id;
                    if let Some(next) = d.pre.attrs.id() {
                        let step = match next.checked_sub(id) {
                            Some(1) => "container id: holder + 1",
                            Some(2) => "container id: holder + 2",
                            Some(_) => "container id: further on",
                            None => "container id: earlier",
                        };
                        *self.order.entry(step).or_default() += 1;
                        // The next sibling follows the whole subtree.
                        let mut last = next;
                        let mut walk = vec![next];
                        while let Some(k) = walk.pop() {
                            last = last.max(k);
                            match records.get(&k) {
                                Some(Body::AttrContainer(c)) => {
                                    walk.extend(c.dictionaries.iter().filter_map(|p| p.id()))
                                }
                                Some(Body::AttrNamed(d)) => walk.extend(d.pre.attrs.id()),
                                _ => {}
                            }
                        }
                        before = last;
                        todo.push((next, level + 1));
                    }
                }
            }
        }

        fn print(&self, what: &str) {
            eprintln!(
                "{what}: files with nesting {}, max level {}\n  dictionaries by level {:?}\n  \
                 four (nested, bytes) {:?}\n  pid (object, nested, nonzero) {:?}\n  \
                 ids {:?}\n  tail (nested, value) {:?}",
                self.files,
                self.max_level,
                self.levels,
                self.four,
                self.pids,
                self.order,
                self.tail,
            );
        }
    }

    /// Every `.skp` below `dir`.
    fn skp_below(dir: PathBuf) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut todo = vec![dir];
        while let Some(d) = todo.pop() {
            for p in std::fs::read_dir(&d)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
            {
                if p.is_dir() {
                    todo.push(p);
                } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("skp")) {
                    out.push(p);
                }
            }
        }
        out.sort();
        out
    }

    /// Survey: which classes of object carry attribute dictionaries, the
    /// dictionary names and value types they hold, and how dictionaries
    /// nest. `SKPWRIGHT_SURVEY_DIR` names a directory to read whole in
    /// place of the default files.
    #[test]
    #[ignore]
    fn survey_the_attributes() {
        use crate::stream_file::AttrVal;
        let mut owners: std::collections::BTreeMap<String, usize> = Default::default();
        let mut names: std::collections::BTreeMap<String, usize> = Default::default();
        let mut types: std::collections::BTreeMap<String, usize> = Default::default();
        let mut all = NestedSurvey::default();
        // Textured materials, by the pointers that name a container.
        let mut textured: std::collections::BTreeMap<&str, usize> = Default::default();
        fn kind(v: &AttrVal, types: &mut std::collections::BTreeMap<String, usize>) {
            let k = match v {
                AttrVal::Nil => "nil",
                AttrVal::I32(_) => "i32",
                AttrVal::F32(_) => "f32",
                AttrVal::F64(_) => "f64",
                AttrVal::Bool(_) => "bool",
                AttrVal::Str(_) => "str",
                AttrVal::Array(items) => {
                    for i in items {
                        kind(i, types);
                    }
                    "array"
                }
                AttrVal::Raw8(_) => "raw8",
                AttrVal::Vec3(_) => "vec3",
                AttrVal::Time(_) => "time",
                AttrVal::Dir3(_) => "dir3",
                AttrVal::Xform(_) => "xform",
            };
            *types.entry(k.to_string()).or_default() += 1;
        }
        let paths = match std::env::var_os("SKPWRIGHT_SURVEY_DIR") {
            Some(dir) => skp_below(PathBuf::from(dir)),
            None => files(),
        };
        for path in paths {
            let Ok(d) = std::fs::read(&path) else {
                continue;
            };
            if crate::detect_container(&d) != crate::Container::Stream {
                continue;
            }
            let Ok((_, c)) = File17::collect(&d) else {
                continue;
            };
            for (owner, container) in &c.attributes {
                let class = match c.map.get(*owner as usize) {
                    Some(crate::carchive::Slot::Object(e)) => e.class_name().to_string(),
                    _ => "?".into(),
                };
                if matches!(c.records.get(container), Some(Body::AttrContainer(_))) {
                    *owners.entry(class).or_default() += 1;
                }
            }
            for b in c.records.values() {
                if let Body::Material(m) = b {
                    if let Some(t) = &m.texture {
                        let what = match (t.attrs.id(), m.pre.attrs.id()) {
                            (Some(_), Some(_)) => "both pointers",
                            (Some(_), None) => "texture.attrs",
                            (None, Some(_)) => "pre.attrs",
                            (None, None) => "none",
                        };
                        *textured.entry(what).or_default() += 1;
                    }
                }
                let Body::AttrNamed(dict) = b else { continue };
                *names.entry(dict.name.text()).or_default() += 1;
                for e in &dict.entries {
                    kind(&e.value, &mut types);
                }
            }
            let mut one = NestedSurvey::default();
            one.file(&c);
            if one.files > 0 {
                let release = crate::header::parse_header(&d).map(|h| h.version);
                one.print(&format!("{release:?} {}", path.display()));
                all.file(&c);
            }
        }
        eprintln!("owners: {owners:?}\ntypes: {types:?}");
        all.print("all");
        eprintln!("textured materials by attribute pointer: {textured:?}");
        let mut v: Vec<_> = names.into_iter().collect();
        v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for (name, n) in v.iter().take(40) {
            eprintln!("{n:>7} {name:?}");
        }
    }

    /// Survey: the image subtypes of every file, with the first bytes of
    /// the images stored under each, and who holds such an image.
    #[test]
    #[ignore]
    fn survey_the_images() {
        use crate::stream_file::{Body, File17};
        let mut seen: std::collections::BTreeMap<(u32, String), (usize, String)> =
            Default::default();
        for path in files() {
            let Ok(d) = std::fs::read(&path) else {
                continue;
            };
            let Ok((_, c)) = File17::collect(&d) else {
                continue;
            };
            for (id, b) in &c.records {
                let Body::Dib(dib) = b else { continue };
                let magic: String = dib
                    .data
                    .0
                    .iter()
                    .take(4)
                    .map(|b| format!("{b:02x}"))
                    .collect();
                let holder = c
                    .records
                    .iter()
                    .find_map(|(_, r)| match r {
                        Body::Material(m)
                            if m.texture.as_ref().and_then(|t| t.image.id()) == Some(*id) =>
                        {
                            Some(format!("material {:?}", m.name.text()))
                        }
                        Body::Watermark(w) if w.image.id() == Some(*id) => Some("watermark".into()),
                        _ => None,
                    })
                    .unwrap_or_else(|| "other".into());
                let e = seen
                    .entry((dib.subtype, magic))
                    .or_insert((0, String::new()));
                e.0 += 1;
                if e.1.is_empty() || (e.1.starts_with("other") && !holder.starts_with("other")) {
                    e.1 = format!("{holder} in {:?}", path.file_name().unwrap());
                }
            }
        }
        for ((subtype, magic), (n, example)) in seen {
            eprintln!("subtype {subtype} magic {magic}: {n}, e.g. {example}");
        }
    }

    /// Survey: on every file both readers read, which parts of the model
    /// differ. Prints; `SKPWRIGHT_READ17_PART` names one part to show.
    #[test]
    #[ignore]
    fn survey_the_two_readers() {
        let only = std::env::var("SKPWRIGHT_READ17_PART").ok();
        let mut counts: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
        let (mut both, mut grammar_only, mut walk_only, mut neither) = (0, 0, 0, Vec::new());
        for path in files() {
            let Ok(d) = std::fs::read(&path) else {
                continue;
            };
            let Some(hdr) = header::parse_header(&d) else {
                continue;
            };
            if !hdr.version.starts_with("{17.") {
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let g = RawModel::parse_grammar(&d, &hdr, crate::budget::unlimited()).ok();
            let w = RawModel::parse_walk(&d, hdr, crate::budget::unlimited())
                .ok()
                .filter(|m| {
                    m.diagnostics
                        .iter()
                        .any(|d| matches!(d, Diagnostic::ContinuousWalk { .. }))
                });
            let (g, w) = match (g, w) {
                (Some(g), Some(w)) => (g, w),
                (Some(_), None) => {
                    grammar_only += 1;
                    continue;
                }
                (None, Some(_)) => {
                    walk_only += 1;
                    eprintln!(
                        "WALK ONLY {name}: {:?}",
                        super::read(&d, crate::budget::unlimited())
                            .err()
                            .map(|e| e.message().to_string())
                    );
                    continue;
                }
                (None, None) => {
                    neither.push(name);
                    continue;
                }
            };
            both += 1;
            for ((part, a), (_, b)) in parts(&w).into_iter().zip(parts(&g)) {
                if a != b {
                    let seen = counts.entry(part).or_default();
                    if only.as_deref() == Some(part) && seen.len() < 12 {
                        eprintln!("{part} differs in {name}\n{}", first_difference(&a, &b));
                    }
                    seen.push(name.clone());
                }
            }
        }
        eprintln!(
            "both {both}, grammar only {grammar_only}, walk only {walk_only}, neither {neither:?}"
        );
        for (part, names) in &counts {
            eprintln!(
                "{part}: {} files, e.g. {:?}",
                names.len(),
                &names[..names.len().min(4)]
            );
        }
    }
}
