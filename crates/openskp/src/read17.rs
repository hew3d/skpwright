//! The model of a 2017 file, read by the whole-file grammar
//! ([`crate::file17`], `docs/SKP_FORMAT.md` §2–§10): the file is read
//! once from its header to its last byte, every object in the place the
//! grammar gives it, and the model is built from what was read. Nothing
//! is searched for and nothing is calibrated: a material is a `CMaterial`
//! object, a scene is an element of the scene list, the root entities
//! are the model's entity list.
//!
//! The objects are collected as they are read ([`crate::ar17::Collected`]):
//! each as the [`Entity`] the mesh and the scene are built from, in the
//! store map slot the file gives it, and the records the settings are
//! read from — materials, layers, scenes, styles — as the grammar's own
//! typed records.

use std::collections::HashMap;

use crate::ar17::{Collected, Frame, S16};
use crate::carchive::{Child, Slot};
use crate::entity::{DefMeta, DimensionBody, Entity, Ftc, TextBody};
use crate::file17::{
    AttrVal, Body, Camera17, Entry, File17, InstanceClass, Ptr, Rendering17, Shadow17, Style17,
    StyleVal, Watermark17, Axes17, ITEM_WATERMARKS,
};
use crate::model::Error;
use crate::settings::*;
use crate::settings17::Settings17;
use crate::walk2::{Continuous, DefSpan};
use crate::{AttrValue, Attribute, Image, Material, INCH};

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

fn slot32(p: &Ptr) -> u32 {
    p.id().unwrap_or(0)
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
            | Body::AttrNamed(_)
            | Body::Material(_)
            | Body::Scene(_)
            | Body::Style(_)
            | Body::Watermark(_)
            | Body::BackgroundImage(_)
            | Body::Def(_)
    )
}

/// An object as the entity the model is built from.
pub(crate) fn entity(b: &Body, f: &Frame) -> Entity {
    match b {
        Body::VersionMap(v) => Entity::VersionMap {
            entries: v
                .iter()
                .filter(|(n, _)| n.text() != crate::file17::END_OF_VERSION_MAP)
                .map(|(n, s)| (n.text(), *s))
                .collect(),
        },
        Body::Dib(v) => Entity::Dib {
            subtype: v.subtype,
            at: f.marks[0] + 4,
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
            pid: v.pre.pid,
            name: v.name.text(),
            dib: v.texture.as_ref().map(|t| child(&t.image)).unwrap_or(Child::Null),
        },
        Body::Layer(v) => Entity::Layer {
            pid: v.pre.pid,
            name: v.name.text(),
            hidden: v.hidden != 0,
            rgba: v.rgba,
        },
        Body::Def(v) => Entity::ComponentDef {
            pid: v.space.pre.pid,
            meta: Box::new(DefMeta {
                name: v.name.text(),
                desc: v.description.text(),
                source: v.source.text(),
                guid: hex(&v.guid),
                timestamp: v.timestamp,
                behaviour: Behaviour {
                    glues_to_surface: v.mid[28] != 0,
                    cuts_opening: v.mid[29] != 0,
                    glue_plane: u32::from_le_bytes([v.mid[30], v.mid[31], v.mid[32], v.mid[33]]),
                    always_faces_camera: v.mid[34] & 1 != 0,
                    shadows_face_sun: v.mid[34] & 2 != 0,
                },
            }),
            decl_index: (slot32(&v.space.active_layer) as usize).saturating_sub(1),
            count: v.space.entities.len(),
            entities: v.space.entities.iter().map(child).collect(),
        },
        Body::Vertex(v) => Entity::Vertex {
            pid: v.pre.pid,
            x: v.p[0],
            y: v.p[1],
            z: v.p[2],
            at: f.marks[0] as u32,
        },
        Body::Edge(v) => Entity::Edge {
            pid: v.pre.pid,
            at: f.marks[0] as u32,
            soft: v.drawbase.soft != 0,
            smooth: v.drawbase.smooth != 0,
            hidden: v.drawbase.hidden != 0,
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
            edge_uses: v.uses.iter().map(child).collect(),
        },
        Body::Face(v) => Entity::Face {
            pid: v.pre.pid,
            at: f.marks[0] as u32,
            front_material: slot16(&v.drawbase.material),
            back_material: slot16(&v.back_material),
            hidden: v.drawbase.hidden != 0,
            layer: slot16(&v.drawbase.layer),
            plane: Box::new(v.plane),
            loops: v.loops.iter().map(child).collect(),
            attrs: child(&v.pre.attrs),
        },
        Body::ArcCurve(v) => Entity::ArcCurve {
            pid: v.pre.pid,
            params: Box::new(v.params),
        },
        Body::Curve(v) => Entity::Curve {
            pid: v.pre.pid,
            members: v.members,
        },
        Body::Instance(v) if v.class == InstanceClass::Image => Entity::Image {
            pid: v.pre.pid,
            defref: slot32(&v.definition),
            transform: Box::new(v.transform),
            hidden: v.drawbase.hidden != 0,
            layer: slot16(&v.drawbase.layer),
        },
        Body::Instance(v) => Entity::InstancePlaced {
            pid: v.pre.pid,
            defref: slot32(&v.definition),
            transform: Box::new(v.transform),
            name: v.name.text(),
            tf_at: f.marks[1],
            drawbase_at: f.marks[0],
            hidden: v.drawbase.hidden != 0,
            layer: slot16(&v.drawbase.layer),
            material: slot16(&v.drawbase.material),
            is_group: v.class == InstanceClass::Group,
        },
        Body::Relationship(v) => Entity::Relationship {
            pid: v.pre.pid,
            a: child(&v.a),
            b: child(&v.b),
            next: Child::Null,
        },
        Body::Ftc(v) => {
            let part = |lo: usize, hi: usize| -> Vec<f64> { v.k[lo..hi].to_vec() };
            Entity::FaceTextureCoords {
                pid: v.pre.pid,
                ftc: Box::new(Ftc {
                    front: part(0, 9).try_into().unwrap_or([0.0; 9]),
                    front_extra: part(9, 12).try_into().unwrap_or([0.0; 3]),
                    back: part(12, 21).try_into().unwrap_or([0.0; 9]),
                    back_extra: part(21, 24).try_into().unwrap_or([0.0; 3]),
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
        },
        Body::Dimension(v) => Entity::Dimension {
            pid: v.pre.pid,
            body: Box::new(DimensionBody {
                text_override: v.text.text(),
                font: child(&v.font),
                anchors: [
                    (v.start.kind, v.start.point, child(&v.start.entity)),
                    (v.end.kind, v.end.point, child(&v.end.entity)),
                ],
                normal: v.normal,
                x_axis: v.x_axis,
                offset: v.offset,
                text_position: v.text_position,
                aligned: v.aligned != 0,
            }),
        },
        Body::Text(v) => Entity::Text {
            pid: v.pre.pid,
            body: Box::new(TextBody {
                content: v.content.text(),
                font: child(&v.font),
                screen_position: v.screen,
                anchor_kind: v.anchor.kind,
                anchor_point: v.anchor.point,
                anchor_entity: child(&v.anchor.entity),
                leader_offset: v.leader_offset,
                leader: v.leader,
                arrow: v.arrow,
            }),
        },
        Body::SectionPlane(v) => Entity::SectionPlane {
            pid: v.pre.pid,
            plane: v.plane,
            hidden: v.drawbase.hidden != 0,
        },
        Body::GuidePoint(v) => Entity::ConstructionPoint {
            pid: v.pre.pid,
            point_in: v.point,
            anchor_in: v.anchor,
        },
        Body::GuideLine(v) => Entity::ConstructionLine {
            pid: v.pre.pid,
            params: Box::new(v.params),
        },
        Body::Scene(_)
        | Body::Style(_)
        | Body::Watermark(_)
        | Body::BackgroundImage(_)
        | Body::SchemaZip(_) => {
            Entity::Other(b.class_name().to_string())
        }
    }
}

/// What the grammar read of a file, for [`crate::Model`] to be built
/// from: the structure the entities are grouped by, and everything that
/// is no entity.
pub(crate) struct Read17 {
    pub walk: Continuous,
    pub materials: Vec<Material>,
    pub material_links: Vec<(u16, usize)>,
    pub attributes: Vec<Attribute>,
    pub images: Vec<Image>,
    pub settings: Settings17,
}

/// Read a 2017 file by the grammar. An error names what does not fit:
/// a structure that is not decoded, a file of another release, a file
/// that is damaged.
pub(crate) fn read(d: &[u8]) -> Result<Read17, Error> {
    let (f, c) = File17::collect(d)?;
    let Collected {
        map,
        mut definitions,
        file,
        records,
    } = c;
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
        for inner in definitions[first..]
            .iter()
            .take_while(|i| i.id <= outer.last)
        {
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
    let walk = Continuous {
        base,
        layer_slots,
        defs,
        roots: f.space.entities.iter().map(child).collect(),
        root_list_at: file.marks[1],
        root_slot_floor: file.entities.0 as usize + 1,
        root_members: own(&root),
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
    let (materials, material_links) = materials(&ids, &records);
    let attributes = attributes(&f, &ids, &records);
    let images = images(&ids, &records);
    let settings = settings(&f, &ids, &records, &walk);
    Ok(Read17 {
        walk,
        materials,
        material_links,
        attributes,
        images,
        settings,
    })
}

/// The image an object pointer names, whatever its format (§8.2).
fn image_bytes(p: &Ptr, records: &HashMap<u32, Body>) -> Option<Vec<u8>> {
    match records.get(&p.id()?)? {
        Body::Dib(d) if !d.data.0.is_empty() => Some(d.data.0.clone()),
        _ => None,
    }
}

/// The opacity a material shows (§8.1): the stored value when the flag
/// says it applies, opaque otherwise.
fn opacity(value: f64, flag: u8) -> f64 {
    if flag == 1 {
        (value * 1e4).round() / 1e4
    } else {
        1.0
    }
}

/// Every material, in the order the file holds them, and the slot of
/// each.
fn materials(ids: &[u32], records: &HashMap<u32, Body>) -> (Vec<Material>, Vec<(u16, usize)>) {
    let mut out = Vec::new();
    let mut links = Vec::new();
    for id in ids {
        let Some(Body::Material(m)) = records.get(id) else {
            continue;
        };
        if let Ok(slot) = u16::try_from(*id) {
            links.push((slot, out.len()));
        }
        let name = m.name.text();
        out.push(match &m.texture {
            None => Material::Solid {
                name,
                rgba: m.rgba,
                opacity: opacity(m.opacity, m.use_opacity),
            },
            Some(t) => {
                let image = t.image.id();
                // An image written with the material is inside it, and
                // so after it; a shared one was written before.
                let own = image.is_some_and(|i| i > *id);
                let quality = image.and_then(|i| match records.get(&i) {
                    Some(Body::Dib(d)) if own && d.subtype == 1 && d.quality <= 100 => {
                        Some(d.quality)
                    }
                    _ => None,
                });
                let file_name = t.file_name.text();
                Material::Textured {
                    name,
                    texture: (!file_name.is_empty()).then_some(file_name),
                    applied_size_in: Some((t.size_in[0], t.size_in[1])),
                    jpeg_quality: quality,
                    image_bytes: image_bytes(&t.image, records),
                    avg_rgba: Some(t.color),
                    colorized: m.kind == 2,
                    texture_avg_rgba: Some(m.rgba),
                    opacity: opacity(m.opacity, m.use_opacity),
                }
            }
        });
    }
    (out, links)
}

fn attribute(e: &Entry) -> Option<Attribute> {
    let value = match &e.value {
        AttrVal::I32(v) if v.unsigned_abs() < 1_000_000 => AttrValue::Int(*v),
        AttrVal::F64(v) if !v.is_nan() && v.abs() < 1e6 => AttrValue::F64(*v),
        AttrVal::Bool(b) if *b <= 1 => AttrValue::Bool(*b == 1),
        _ => return None,
    };
    Some(Attribute {
        key: e.key.text(),
        value,
    })
}

/// The numbers and the switches of the option sets and of every
/// attribute dictionary, in the order the file holds them.
fn attributes(f: &File17, ids: &[u32], records: &HashMap<u32, Body>) -> Vec<Attribute> {
    let mut out: Vec<Attribute> = f
        .option_sets
        .iter()
        .flat_map(|s| s.entries.iter())
        .filter_map(attribute)
        .collect();
    for id in ids {
        if let Some(Body::AttrNamed(d)) = records.get(id) {
            out.extend(d.entries.iter().filter_map(attribute));
        }
    }
    out
}

fn images(ids: &[u32], records: &HashMap<u32, Body>) -> Vec<Image> {
    ids.iter()
        .filter_map(|id| match records.get(id)? {
            Body::Dib(d) if d.data.0.len() >= 8 => Some(Image {
                kind: crate::xml26::image_ext(&d.data.0).to_string(),
                bytes: d.data.0.len(),
            }),
            _ => None,
        })
        .collect()
}

fn camera(c: &Camera17) -> Option<Camera> {
    let mut d = c.body.to_vec();
    d.extend_from_slice(&c.tail);
    Camera::from_2017(&d, 0, c.body.len(), c.description.text())
}

fn camera_of(p: &Ptr, records: &HashMap<u32, Body>) -> Option<Camera> {
    match records.get(&p.id()?)? {
        Body::Camera(c) => camera(c),
        _ => None,
    }
}

fn rendering(r: &Rendering17) -> Option<(RenderingOptions, bool)> {
    let shown = r.fields.0.get(27).is_some_and(|&b| b != 0);
    Some((RenderingOptions::from_2017(&r.fields.0, 0)?, shown))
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
    }
}

fn axes(a: &Axes17) -> Axes {
    Axes {
        origin_m: a.origin.map(|x| x / INCH),
        x: a.x,
        y: a.y,
        z: a.z,
    }
}

fn watermark(w: &Watermark17, background: bool, records: &HashMap<u32, Body>) -> Watermark {
    // The record keeps the aspect-ratio byte set while the control is
    // hidden; it means something for a stretched watermark only (§10.8).
    let stretched = w.stretched != 0;
    Watermark {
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
    }
}

/// A style's settings and its watermarks (§10.8).
fn style(s: &Style17, records: &HashMap<u32, Body>) -> (RenderingOptions, Vec<Watermark>) {
    let mut settings = RenderingOptions::default();
    let mut watermarks = Vec::new();
    for item in &s.items {
        if item.id == ITEM_WATERMARKS {
            // Backgrounds, a null for the model, then overlays.
            let mut background = true;
            for v in &item.values {
                let StyleVal::Ptr(p) = v else { continue };
                match p.id().and_then(|id| records.get(&id)) {
                    Some(Body::Watermark(w)) => watermarks.push(watermark(w, background, records)),
                    _ => background = false,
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
    (settings, watermarks)
}

fn text16(s: &S16) -> String {
    s.text()
}

fn settings(
    f: &File17,
    ids: &[u32],
    records: &HashMap<u32, Body>,
    walk: &Continuous,
) -> Settings17 {
    let mut s = Settings17::default();
    let mut displayed = false;
    s.camera = camera_of(&f.camera, records);
    if let Some((ro, shown)) = rendering(&f.rendering) {
        displayed = shown;
        s.rendering = Some(ro);
    }
    s.shadows = Some(shadow(&f.shadow, displayed));
    s.anti_aliased_textures = Some(f.anti_aliased_textures != 0);
    s.axes = Some(axes(&f.axes));

    // The saved styles are the style objects of the file short of the
    // one that holds the current settings, each listed once by its
    // identifier.
    let current = f.current_style.id();
    let mut slot_of_style: Vec<u32> = Vec::new();
    for id in ids {
        let Some(Body::Style(st)) = records.get(id) else {
            continue;
        };
        if Some(*id) == current {
            continue;
        }
        let guid = hex(&st.guid);
        if s.styles.iter().any(|x| x.guid == guid) {
            continue;
        }
        let (settings, watermarks) = style(st, records);
        slot_of_style.push(*id);
        s.styles.push(Style {
            name: text16(&st.name),
            description: text16(&st.description),
            guid,
            settings,
            watermarks,
        });
    }
    let style_index = |p: &Ptr| -> Option<usize> {
        let id = p.id()?;
        slot_of_style.iter().position(|s| *s == id).or_else(|| {
            // A style listed once stands for every object of its
            // identifier.
            let Some(Body::Style(st)) = records.get(&id) else {
                return None;
            };
            let guid = hex(&st.guid);
            s.styles.iter().position(|x| x.guid == guid)
        })
    };
    if let Some(Body::Style(cur)) = current.and_then(|id| records.get(&id)) {
        let guid = hex(&cur.guid);
        s.active_style = s
            .styles
            .iter()
            .position(|x| x.guid == guid)
            .or_else(|| style_index(&f.active_style));
        s.watermarks = style(cur, records).1;
    } else {
        s.active_style = style_index(&f.active_style);
    }

    for p in &f.scenes {
        let Some(Body::Scene(sc)) = p.id().and_then(|id| records.get(&id)) else {
            continue;
        };
        let flags = sc.flags;
        let has = |bit: u32| flags & bit != 0;
        let view = has(2).then(|| rendering(&sc.rendering)).flatten();
        let shown = view.as_ref().map(|(_, shown)| *shown);
        let slots = |v: &[Ptr]| -> Vec<usize> {
            v.iter().filter_map(|p| p.id()).map(|id| id as usize).collect()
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
        s.scenes.push(Scene {
            name: text16(&sc.name),
            description: text16(&sc.description),
            saved: SceneProperties(flags),
            camera: if has(1) { camera_of(&sc.camera, records) } else { None },
            rendering: view.map(|(ro, _)| ro),
            style: if has(2) {
                style_index(&sc.style).map(|i| s.styles[i].name.clone())
            } else {
                None
            },
            shadows: has(4).then(|| shadow(&sc.shadow, shown.unwrap_or(displayed))),
            axes: has(8).then(|| axes(&sc.axes)),
            hidden_entities: if has(16) { pids(&sc.hidden_entities) } else { Vec::new() },
            active_section_planes: if has(64) { pids(&sc.section_planes) } else { Vec::new() },
            hidden_layers: if has(32) {
                slots(&sc.hidden_layers)
                    .iter()
                    .filter_map(|s| walk.layer_slots.iter().position(|q| q == s))
                    .collect()
            } else {
                Vec::new()
            },
            in_animation: sc.in_animation != 0,
        });
    }

    // Fonts, texts and dimensions are entities of the map.
    crate::settings17::annotations(&walk.map, &mut s);
    let font = |p: &Ptr| -> Option<usize> { s.font_index.get(&(p.id()? as usize)).copied() };
    let u32at = |b: &[u8], o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let rgba = |b: &[u8], o: usize| [b[o], b[o + 1], b[o + 2], b[o + 3]];
    let (dd, td) = (&f.dimension_defaults, &f.text_defaults);
    s.dimension_defaults = Some(DimensionDefaults {
        font: font(&f.dimension_font),
        aligned: dd[0] != 0,
        arrow: u32at(dd, 14),
        text_position: u32at(dd, 54),
        color: rgba(dd, 46),
    });
    s.text_defaults = Some(TextDefaults {
        font: font(&f.text_font),
        screen_font: font(&f.screen_font),
        arrow: u32at(td, 9),
        leader_text_color: rgba(td, 14),
        screen_text_color: rgba(td, 18),
    });
    s
}

#[cfg(test)]
mod tests {
    use crate::{header, Diagnostic, Model};
    use std::path::PathBuf;

    /// The 2017 files to compare the readers on: the corpus, and the
    /// local directories `OPENSKP_WRITE_MODELS` names (searched two
    /// levels deep).
    fn files() -> Vec<PathBuf> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        let mut dirs = vec![root.join("2017"), root.join("third-party")];
        if let Some(extra) = std::env::var_os("OPENSKP_WRITE_MODELS") {
            for d in std::env::split_paths(&extra) {
                if let Ok(rd) = std::fs::read_dir(&d) {
                    dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
                }
                dirs.push(d);
            }
        }
        let mut out = Vec::new();
        for d in dirs {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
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
    fn parts(m: &Model) -> Vec<(&'static str, String)> {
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
    /// two things more: the fonts of the annotation defaults, which the
    /// walk ends before, and the end of a definition whose thumbnail is
    /// a JPEG, which the walk puts before the image's quality (§8.2).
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
                let Some(hdr) = header::parse_header(&d) else { continue };
                if !hdr.version.starts_with("{17.") {
                    continue;
                }
                let name = path.display();
                let g = Model::parse_grammar(&d, &hdr).unwrap_or_else(|e| panic!("{name}: {e}"));
                let w = Model::parse_walk(&d, hdr).unwrap();
                for ((part, a), (_, b)) in parts(&w).into_iter().zip(parts(&g)) {
                    let (a, b) = match part {
                        "text_defaults" => continue,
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
                    (a.arrow, a.leader_text_color, a.screen_text_color),
                    (b.arrow, b.leader_text_color, b.screen_text_color),
                    "{name}"
                );
                assert!(b.font.is_some() && b.screen_font.is_some(), "{name}");
                read += 1;
            }
        }
        assert!(read >= 70, "{read} files");
    }

    /// Survey: the image subtypes of every file, with the first bytes of
    /// the images stored under each, and who holds such an image.
    #[test]
    #[ignore]
    fn survey_the_images() {
        use crate::file17::{Body, File17};
        let mut seen: std::collections::BTreeMap<(u32, String), (usize, String)> = Default::default();
        for path in files() {
            let Ok(d) = std::fs::read(&path) else { continue };
            let Ok((_, c)) = File17::collect(&d) else { continue };
            for (id, b) in &c.records {
                let Body::Dib(dib) = b else { continue };
                let magic: String = dib.data.0.iter().take(4).map(|b| format!("{b:02x}")).collect();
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
                let e = seen.entry((dib.subtype, magic)).or_insert((0, String::new()));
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
    /// differ. Prints; `OPENSKP_READ17_PART` names one part to show.
    #[test]
    #[ignore]
    fn survey_the_two_readers() {
        let only = std::env::var("OPENSKP_READ17_PART").ok();
        let mut counts: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
        let (mut both, mut grammar_only, mut walk_only, mut neither) = (0, 0, 0, Vec::new());
        for path in files() {
            let Ok(d) = std::fs::read(&path) else { continue };
            let Some(hdr) = header::parse_header(&d) else { continue };
            if !hdr.version.starts_with("{17.") {
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let g = Model::parse_grammar(&d, &hdr).ok();
            let w = Model::parse_walk(&d, hdr)
                .ok()
                .filter(|m| m.diagnostics.iter().any(|d| matches!(d, Diagnostic::ContinuousWalk { .. })));
            let (g, w) = match (g, w) {
                (Some(g), Some(w)) => (g, w),
                (Some(_), None) => {
                    grammar_only += 1;
                    continue;
                }
                (None, Some(_)) => {
                    walk_only += 1;
                    eprintln!("WALK ONLY {name}: {:?}", super::read(&d).err().map(|e| e.0));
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
        eprintln!("both {both}, grammar only {grammar_only}, walk only {walk_only}, neither {neither:?}");
        for (part, names) in &counts {
            eprintln!("{part}: {} files, e.g. {:?}", names.len(), &names[..names.len().min(4)]);
        }
    }
}
