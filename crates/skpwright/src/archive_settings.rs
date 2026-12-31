//! The 2026 settings records (SKP_FORMAT §16.9–§16.15) decoded into
//! the typed structs of [`crate::settings`].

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

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::archive_read::{charge_attributes, entity_id, f64s, text, uint, xml_attrs, Node, Rec};
use crate::budget::Budget;
use crate::carried::absent::{dimension_print, radial_dimension_print};
use crate::carried::constants::{Base, ConstOwner, Reader, StyleXml};
use crate::carried::entities::{odd_bits, odd_record, usual, Odds};
use crate::carried::file_values::StyleSet;
use crate::carried::{
    Carried, Document as CarriedDocument, Print, Site, TextRecords, WatermarkImage,
};
use crate::constants::{EntityKind, XmlDocument};
use crate::model::Error;
use crate::settings::*;
use crate::twin::{CameraTwins, Twin};
use crate::zip::Entries;
use crate::INCH;

fn m3(v: [f64; 3]) -> [f64; 3] {
    [v[0] / INCH, v[1] / INCH, v[2] / INCH]
}

/// The meters of an anchor's point: an edge's anchor (kind 5) keeps its
/// first component, the parameter along the edge, as it is.
fn anchor_m(kind: u32, p: [f64; 3]) -> [f64; 3] {
    if kind == 5 {
        [p[0], p[1] / INCH, p[2] / INCH]
    } else {
        m3(p)
    }
}

fn f64_at(r: Option<Rec<'_>>) -> Option<f64> {
    let b = r?.data;
    <[u8; 8]>::try_from(b).ok().map(f64::from_le_bytes)
}

fn flag(r: Option<Rec<'_>>) -> bool {
    uint(r).unwrap_or(0) != 0
}

/// A packed id list (`<width:u8> <id>`, §16.2) as ids.
pub(crate) fn ids(r: Option<Rec<'_>>) -> Vec<u32> {
    ids_checked(r).0
}

/// [`ids`] and whether the list was cut short: an id wider than 4 bytes
/// (more than a persistent id holds) or running past the record ends it,
/// and the rest of the record is not read.
pub(crate) fn ids_checked(r: Option<Rec<'_>>) -> (Vec<u32>, bool) {
    let mut out = Vec::new();
    let Some(b) = r.map(|r| r.data) else {
        return (out, false);
    };
    let Some(budget) = r.map(|r| r.budget) else {
        return (out, false);
    };
    let mut b = b;
    while let Some((&w, rest)) = b.split_first() {
        // An id of no bytes takes one byte.
        if budget.charge(1).is_err() || budget.reserve_of::<u32>(1).is_err() {
            return (out, true);
        }
        let (v, rest) = match rest.split_at_checked(w as usize) {
            Some(split) if w <= 4 => split,
            _ => return (out, true),
        };
        out.push(v.iter().rev().fold(0u32, |a, &x| (a << 8) | x as u32));
        b = rest;
    }
    (out, false)
}

/// A `0x34bc` camera record (§16.9).
pub(crate) fn camera(n: &Node<'_>) -> Result<Camera, Error> {
    let eye = f64s::<3>(n.get(0x34BD), n.at)?;
    let target = f64s::<3>(n.get(0x34BE), n.at)?;
    let parallel_height = f64_at(n.get(0x34C3)).unwrap_or(0.0);
    let (eye_m, target_m) = (m3(eye), m3(target));
    let parallel_height_m = parallel_height / INCH;
    Ok(Camera {
        twins: CameraTwins::read(
            (eye, eye_m),
            (target, target_m),
            (parallel_height, parallel_height_m),
        ),
        eye_m,
        target_m,
        up: f64s::<3>(n.get(0x34BF), n.at)?,
        perspective: flag(n.get(0x34C2)),
        fov_deg: f64_at(n.get(0x34C4)).unwrap_or(0.0),
        parallel_height_m,
        two_point_perspective: flag(n.get(0x34CA)),
        description: String::new(),
        undecoded: [
            f64_at(n.get(0x34C0)).unwrap_or(1.0),
            f64_at(n.get(0x34C1)).unwrap_or(1000.0),
        ],
        aspect_ratio: f64_at(n.get(0x34C5)).unwrap_or(0.0),
        scale_2d: f64_at(n.get(0x34CB)).unwrap_or(1.0),
        offset_2d: [
            f64_at(n.get(0x34CC)).unwrap_or(0.0),
            f64_at(n.get(0x34CD)).unwrap_or(0.0),
        ],
        image_width: f64_at(n.get(0x34C9)).unwrap_or(0.0),
    })
}

/// The byte `0x34ce` of a camera record; 0 where there is none.
pub(crate) fn camera_byte(n: &Node<'_>) -> u8 {
    first_byte(n.get(0x34CE))
}

/// The paint-tool flag `0x7382` of a rendering record; 0 where there is
/// none.
pub(crate) fn paint_flag(n: &Node<'_>) -> u8 {
    first_byte(n.get(0x7382))
}

fn first_byte(r: Option<crate::archive_read::Rec<'_>>) -> u8 {
    r.and_then(|r| r.data.first().copied()).unwrap_or(0)
}

/// A `0x733c` rendering-options record (§16.10).
pub(crate) fn rendering(n: &Node<'_>) -> RenderingOptions {
    let mut ro = RenderingOptions::default();
    for r in &n.kids {
        // Each is looked up in the table of fields.
        if n.budget.charge(4).is_err() {
            break;
        }
        ro.set_record(r.tag, r.data);
    }
    ro
}

/// A `0x6590` shadow-info record (§16.11).
pub(crate) fn shadow(n: &Node<'_>) -> Result<ShadowInfo, Error> {
    Ok(ShadowInfo {
        time: uint(n.get(0x6591)).unwrap_or(0),
        city: text(n.get(0x6593)),
        country: text(n.get(0x6594)),
        longitude: f64_at(n.get(0x6595)).unwrap_or(0.0),
        latitude: f64_at(n.get(0x6596)).unwrap_or(0.0),
        tz_offset_h: f64_at(n.get(0x6597)).unwrap_or(0.0),
        displayed: flag(n.get(0x6599)),
        on_faces: flag(n.get(0x659B)),
        on_ground: flag(n.get(0x659C)),
        from_edges: flag(n.get(0x659D)),
        light: uint(n.get(0x659E)).unwrap_or(0),
        dark: uint(n.get(0x659F)).unwrap_or(0),
        use_sun_for_shading: flag(n.get(0x65A0)),
        daylight_saving: flag(n.get(0x6592)),
        north: f64s::<3>(n.get(0x6598), n.at).unwrap_or([0.0, 1.0, 0.0]),
        north_displayed: flag(n.get(0x659A)),
    })
}

/// A watermark beside the `path` of its image entry and what else that says.
/// The last is its `info_found`.
type ScreenImage = (Watermark, Option<String>, WatermarkImage, Option<String>);

/// A style document's parts: `(item id, variant type, text)` for the
/// scalar items, the
/// watermarks of item 5001, the strokes of item 1013 with the file
/// names of their images, and the values the writer has a constant for.
type StyleDocument = (
    Vec<(u32, u32, String)>,
    Vec<ScreenImage>,
    Option<(Strokes, Vec<String>)>,
    StyleXml,
);

/// The ids of every item of a `style.xml`.
fn item_ids(xml: &str) -> BTreeSet<u32> {
    xml.split("<sty:item id=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next()?.parse().ok())
        .collect()
}

/// The items of a `style.xml` (§16.14), cut short once `budget` is spent.
fn style_document(xml: &str, budget: &Budget) -> StyleDocument {
    let mut items = Vec::new();
    let mut watermarks = Vec::new();
    let mut strokes = None;
    let mut constants = StyleXml::default();
    // The texts of the items, and those of the structured ones.
    if budget.copy(xml.len().saturating_mul(4)).is_err() {
        return (items, watermarks, strokes, constants);
    }
    let mut rest = xml;
    while let Some((before, from_id)) = rest.split_once("<sty:item id=\"") {
        if budget.reserve_of::<(u32, u32, String)>(2).is_err() {
            break;
        }
        let Some(item) = rest.get(before.len()..) else {
            break;
        };
        rest = from_id;
        let Some((id, _)) = rest.split_once('"') else {
            break;
        };
        let Ok(id) = id.parse::<u32>() else {
            break;
        };
        let Some((_, after)) = rest.split_once("<t:variant type=\"") else {
            break;
        };
        let Some((ty, _)) = after.split_once('"') else {
            break;
        };
        let Ok(ty) = ty.parse::<u32>() else {
            break;
        };
        let Some((_, body)) = after.split_once('>') else {
            break;
        };
        let end = body.find("</sty:item>").unwrap_or(body.len());
        let Some((inner, tail)) = body.split_at_checked(end) else {
            break;
        };
        if ty == 13 && id == 5001 {
            watermarks = screen_images(inner, budget);
        } else if ty == 13 && id == crate::stream_file::ITEM_STROKES {
            strokes = npr_edge(inner, budget).map(|(strokes, files, ids)| {
                constants.stroke_ids = ids;
                (strokes, files)
            });
        } else if ty == 13 && id == 7019 {
            // The display settings hold its values (§16.22).
            let len = item
                .len()
                .saturating_sub(body.len())
                .saturating_add(end)
                .saturating_add("</sty:item>".len());
            constants.hatch_item = item.get(..len).map(str::to_string);
        } else if ty == 13 {
            // Another structured item: none is observed.
        } else {
            let value = crate::archive_read::unescape(
                inner.split_once('<').map_or(inner, |(t, _)| t).trim(),
            );
            items.push((id, ty, value));
        }
        rest = tail;
    }
    constants.info_found = (watermarks.iter_mut())
        .map(|w: &mut ScreenImage| w.3.take())
        .collect();
    (items, watermarks, strokes, constants)
}

/// Item 1013 of a sketchy-edge style, `<nprEdge>` (§16.14): the stroke
/// settings, the lengths, and the image file names in their order (the
/// variants of the first length first), and their ids.
fn npr_edge(xml: &str, budget: &Budget) -> Option<(Strokes, Vec<String>, Vec<Option<String>>)> {
    charge_attributes(xml, budget).ok()?;
    budget.reserve(xml.len()).ok()?;
    let a = xml_attrs(xml, ":nprEdge ")?;
    let f = |k: &str| {
        a.get(k)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    let u = |k: &str| {
        a.get(k)
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(0)
    };
    let mut lengths = Vec::new();
    let mut rest = xml;
    while let Some((_, body)) = rest.split_once(":length>") {
        let Some((length, tail)) = body.find('<').and_then(|end| body.split_at_checked(end)) else {
            break;
        };
        if let Ok(n) = length.trim().parse::<u32>() {
            lengths.push(n);
        }
        rest = tail;
    }
    let mut files = Vec::new();
    let mut ids = Vec::new();
    let mut rest = xml;
    while let Some(tag) = rest.find(":image ").and_then(|i| rest.get(i..)) {
        charge_tag(tag, budget).ok()?;
        let Some(im) = xml_attrs(tag, ":image ") else {
            break;
        };
        // Builds before 25.0.634 name the image by its `path` alone.
        let beside = |p: &String| p.strip_prefix("./").unwrap_or(p).to_string();
        if let Some(name) = im
            .get("file_name")
            .cloned()
            .or_else(|| im.get("path").map(beside))
        {
            files.push(name);
            ids.push(im.get("id").cloned());
        }
        let Some(tail) = tag.get(":image ".len()..) else {
            break;
        };
        rest = tail;
    }
    Some((
        Strokes {
            dropout_length: f("dropoutLength"),
            fade_factor: f("fadeFactor"),
            width: u("width"),
            halo: u("useHalo") != 0,
            halo_length: u("haloLength"),
            variants: u("numProtos"),
            lengths,
            images: Vec::new(),
        },
        files,
        ids,
    ))
}

/// Charge the attributes of the start tag `xml` begins with. A name of a tag
/// can stand in the value of an attribute, so tags found by name can share
/// their text up to one end.
fn charge_tag(xml: &str, budget: &Budget) -> Result<(), Error> {
    let tag = crate::archive_read::tag_end(xml).and_then(|end| xml.get(..end));
    charge_attributes(tag.unwrap_or(xml), budget)
}

/// The `<screenimage>` entries of a watermark list, in order, without the
/// `<MODEL SPACE>` separator (§16.14). Entries that say the same are one:
/// each is given its own copy of the image it names, and a few bytes of
/// text repeat an entry.
fn screen_images(xml: &str, budget: &Budget) -> Vec<ScreenImage> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = xml;
    let mut background = true;
    while let Some(entry_text) = rest.find(":screenimage ").and_then(|i| rest.get(i..)) {
        // The entry, and its text in the set of those seen.
        let entry = budget.reserve_of::<[ScreenImage; 6]>(1);
        if entry.is_err() || charge_tag(entry_text, budget).is_err() {
            break;
        }
        let Some(a) = xml_attrs(entry_text, ":screenimage ") else {
            break;
        };
        let name = a.get("name").cloned().unwrap_or_default();
        if name == "<MODEL SPACE>" {
            background = false;
        } else {
            let b = |k: &str| a.get(k).map(|v| v.trim() != "0").unwrap_or(false);
            let f = |k: &str| {
                a.get(k)
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .unwrap_or(0.0)
            };
            // The image entry: `<n0:image path="watermarks/<file>">`,
            // looked for inside this entry only — up to the next
            // screenimage tag — and not at all when the tag is
            // self-closing.
            let Some(after) = entry_text.get(":screenimage ".len()..) else {
                break;
            };
            let entry_end = after
                .find(":screenimage ")
                .map(|j| j.saturating_add(":screenimage ".len()))
                .unwrap_or(entry_text.len());
            let Some(own) = entry_text.get(..entry_end) else {
                break;
            };
            if charge_attributes(own, budget).is_err() {
                break;
            }
            let self_closing = entry_text
                .split_once('>')
                .map(|(head, _)| head.ends_with('/'))
                .unwrap_or(true);
            let image = (!self_closing)
                .then(|| xml_attrs(own, ":image "))
                .flatten()
                .unwrap_or_default();
            let held = (
                Watermark {
                    name,
                    source_file: a.get("info_filename").cloned().unwrap_or_default(),
                    background,
                    tiled: b("tiled"),
                    stretched: b("stretched"),
                    keep_aspect_ratio: b("maintainAR"),
                    position: a
                        .get("position")
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0),
                    mask: b("intensForAlpha"),
                    blend: f("alphaScale"),
                    scale: f("scale"),
                    image_bytes: None,
                    time: a
                        .get("info_time")
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0),
                },
                image.get("path").cloned(),
                WatermarkImage {
                    file_name: image.get("file_name").cloned(),
                    id: image.get("id").and_then(|v| v.parse().ok()),
                },
            );
            if seen.insert(format!("{held:?}")) {
                let (watermark, path, image) = held;
                out.push((watermark, path, image, a.get("info_found").cloned()));
            }
        }
        let Some(tail) = entry_text.get(":screenimage ".len()..) else {
            break;
        };
        rest = tail;
    }
    out
}

/// Whether a style item of the document `current` differs from the one in
/// `style`, or, where `style` does not hold it, from the one in `before`.
pub(crate) fn style_setting_differs(current: &str, style: &str, before: &str) -> bool {
    let items = |xml| -> HashMap<u32, (u32, String)> {
        style_document(xml, &Budget::unlimited())
            .0
            .into_iter()
            // Type 5 is a colour, as type 4 is.
            .map(|(id, ty, value)| (id, (if ty == 5 { 4 } else { ty }, value)))
            .collect()
    };
    let (style, before) = (items(style), items(before));
    items(current).into_iter().any(|(id, value)| {
        style
            .get(&id)
            .or_else(|| before.get(&id))
            .is_some_and(|base| *base != value)
    })
}

/// Whether writing the document `written` in place of `replay` loses an
/// item: one `replay` holds otherwise than `before`, the document the
/// writer makes of the settings as read, where `written` holds the item as
/// `before` does or not at all. An item an edit changed is the edit's.
pub(crate) fn style_item_lost(replay: &str, written: &str, before: &str) -> bool {
    let items = |xml| -> HashMap<u32, (u32, String)> {
        style_document(xml, &Budget::unlimited())
            .0
            .into_iter()
            .map(|(id, ty, value)| (id, (ty, value)))
            .collect()
    };
    let (written, before) = (items(written), items(before));
    items(replay).into_iter().any(|(id, value)| {
        let base = before.get(&id);
        base != Some(&value) && written.get(&id).is_none_or(|w| Some(w) == base)
    })
}

fn holds_document(zip: &dyn Entries, name: &str) -> bool {
    matches!(zip.read(&format!("styles/{name}/style.xml")), Ok(Some(_)))
}

/// What a `style.xml` holds.
#[derive(Default)]
struct StyleSettings {
    settings: RenderingOptions,
    watermarks: Vec<Watermark>,
    items: Vec<crate::StyleItem>,
    strokes: Option<Strokes>,
    /// What each watermark's image says beyond the model.
    images: Vec<WatermarkImage>,
    /// The ids of the items that hold a color as variant type 5.
    old_colours: BTreeSet<u32>,
    /// The ids of the items that set a field of `settings`.
    held: BTreeSet<u32>,
    /// The values the writer has a constant for.
    constants: StyleXml,
    /// Which items the document holds; `None` without a document.
    set: Option<StyleSet>,
}

impl StyleSettings {
    /// Keep for writing what of this has no place in the model; `guid` is
    /// that of the style of `document`.
    fn carry(&mut self, carried: &mut Carried, document: CarriedDocument, guid: &str) {
        if let Some(set) = self.set.take() {
            carried.values.read_style_set(document, set);
        }
        let images = std::mem::take(&mut self.images);
        for (i, (w, image)) in self.watermarks.iter().zip(images).enumerate() {
            let own = document.map(|_| guid);
            carried.read_watermark_image(document, own, i, w, image);
        }
        carried.read_old_colours(document, guid, std::mem::take(&mut self.old_colours));
    }
}

/// A style's settings from its `styles/<name>/style.xml`.
fn style_settings(zip: &dyn Entries, name: &str) -> StyleSettings {
    let mut ro = RenderingOptions::default();
    let mut extra = Vec::new();
    let mut old_colours = BTreeSet::new();
    let mut held = BTreeSet::new();
    let Ok(Some(xml)) = zip.read(&format!("styles/{name}/style.xml")) else {
        return StyleSettings::default();
    };
    let xml = String::from_utf8_lossy(&xml);
    let (items, watermarks, strokes, constants) = style_document(&xml, zip.budget());
    let set = StyleSet {
        items: item_ids(&xml),
        fitting: (!watermarks.is_empty()).then(|| xml.contains(" fittingType=\"")),
    };
    // The stroke images sit beside the document.
    let strokes = strokes.map(|(mut st, files)| {
        st.images = files
            .iter()
            .filter_map(|f| zip.read(&format!("styles/{name}/{f}")).ok().flatten())
            .collect();
        st
    });
    let (watermarks, images): (Vec<Watermark>, Vec<WatermarkImage>) = watermarks
        .into_iter()
        .map(|(mut w, path, image, _)| {
            // A path that starts with `./` is relative to the document.
            let entry = path.map(|p| match p.strip_prefix("./") {
                Some(file) => format!("styles/{name}/{file}"),
                None => p,
            });
            w.image_bytes = entry.and_then(|p| zip.read(&p).ok().flatten());
            (w, image)
        })
        .unzip();
    for (id, ty, value) in items {
        // An item the rendering options do not name, kept as it is.
        if !RO_FIELDS.iter().any(|f| f.item == Some(id)) {
            let v = match ty {
                1 => Some(crate::StyleValue::Bool(value.trim() != "0")),
                4 => value.trim().parse::<i32>().ok().map(crate::StyleValue::Int),
                7 => value
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .map(crate::StyleValue::Double),
                _ => Some(crate::StyleValue::Other {
                    kind: ty,
                    text: value.clone(),
                }),
            };
            if let Some(value) = v {
                extra.push(crate::StyleItem { id, value });
            }
            continue;
        }
        if ty == 5 {
            old_colours.insert(id);
        }
        let kind = match ty {
            1 => RoKind::Bool,
            // Type 5 is a colour, which older styles keep where newer
            // ones have type 4 (§16.14).
            4 | 5 => RoKind::U32,
            7 => RoKind::F64,
            6 => RoKind::F32,
            _ => continue,
        };
        if let Some(v) = RoValue::parse_item(kind, &value) {
            // colours travel as signed integers under type 4
            let v = match (v, RO_FIELDS.iter().find(|f| f.item == Some(id))) {
                (RoValue::U32(x), Some(f)) if f.kind == RoKind::Rgba => {
                    RoValue::Rgba(x.to_le_bytes())
                }
                _ => v,
            };
            ro.set_item(id, v);
            held.insert(id);
        }
    }
    StyleSettings {
        constants,
        settings: ro,
        watermarks,
        items: extra,
        strokes,
        images,
        old_colours,
        held,
        set: Some(set),
    }
}

/// The `desc` attribute of a style document's `<sty:style>`, unescaped;
/// `None` when the document or the attribute is absent (§16.14).
fn document_description(zip: &dyn Entries, name: &str) -> Option<String> {
    let xml = zip.read(&format!("styles/{name}/style.xml")).ok()??;
    let xml = String::from_utf8_lossy(&xml);
    let from = xml.get(xml.find("<sty:style")?..)?;
    let tag = from.get(..from.find('>')?)?;
    let (_, after) = tag.split_once(" desc=\"")?;
    let (desc, _) = after.split_once('"')?;
    Some(crate::archive_read::unescape(desc))
}

/// What a style document holds beside its watermarks, and the ids of the
/// items that set a field of its settings.
pub(crate) type CurrentDocument = (
    RenderingOptions,
    Vec<crate::StyleItem>,
    Option<Strokes>,
    BTreeSet<u32>,
);

/// The styles of `0x0206` (§16.14): the saved styles, the active style's
/// index, and the id → name map scenes refer to.
#[derive(Default)]
pub(crate) struct Styles26 {
    pub styles: Vec<Style>,
    pub active: Option<usize>,
    pub names: HashMap<u32, String>,
    /// The current settings' watermarks (`0x697b`, the `<name>_1` document).
    pub current_watermarks: Vec<Watermark>,
    /// The settings, unnamed items and strokes of the `<name>_1`
    /// document, where the archive holds it.
    pub current_document: Option<CurrentDocument>,
    /// The names of the saved styles whose documents the archive holds.
    pub documented: Vec<String>,
    /// The current-settings record when it is not the active style's
    /// plain copy.
    pub current: Option<crate::CurrentStyle>,
    /// The modified flag `0x697c`, with or without a `current` record.
    pub modified: bool,
    /// The text `0x6b6e` of the current-settings record.
    pub current_text: String,
    /// The GUID `0x6b6d` of the current-settings record.
    pub current_guid: Option<[u8; 16]>,
    /// The persistent id of each saved style, by its place in `styles`.
    pub ids: Vec<(usize, u32)>,
}

pub(crate) fn styles(
    top: &Node<'_>,
    zip: &dyn Entries,
    carried: &mut Carried,
    constants: &mut Reader,
) -> Result<Styles26, Error> {
    let mut out = Vec::new();
    let mut by_id = HashMap::new();
    let mut active = None;
    let mut current_watermarks = Vec::new();
    let mut current_document = None;
    let mut documented = Vec::new();
    let mut current_rec: Option<(String, String)> = None;
    let mut current_doc = None;
    let mut current_text = String::new();
    let mut current_guid = None;
    let mut ids = Vec::new();
    let Some(sec) = top.node(0x0206)? else {
        return Ok(Styles26 {
            styles: out,
            active,
            names: by_id,
            current_watermarks,
            current_document,
            documented,
            current: None,
            modified: false,
            current_text,
            current_guid,
            ids: Vec::new(),
        });
    };
    let mgr = sec.need(0x6978)?;
    let active_id = uint(mgr.get(0x697A));
    if let Some(cur) = mgr.node(0x697B)? {
        if let Some(rec) = cur.node(0x6B6C)? {
            let name = text(rec.get(0x6B6F));
            let mut doc = style_settings(zip, &name);
            constants.style(&doc.constants, XmlDocument::CurrentStyle, ConstOwner::File);
            current_watermarks = std::mem::take(&mut doc.watermarks);
            if holds_document(zip, &name) {
                current_document = Some((
                    std::mem::take(&mut doc.settings),
                    std::mem::take(&mut doc.items),
                    doc.strokes.take(),
                    std::mem::take(&mut doc.held),
                ));
            }
            current_doc = Some(doc);
            let description =
                document_description(zip, &name).unwrap_or_else(|| text(rec.get(0x6B6E)));
            current_rec = Some((name, description));
            current_text = text(rec.get(0x6B6E));
            current_guid = rec.get(0x6B6D).and_then(|g| g.data.try_into().ok());
        }
    }
    let modified = uint(mgr.get(0x697C)).unwrap_or(0) != 0;
    if let Some(list) = mgr.node(0x6979)? {
        for st in list.nodes(0x6B6C)? {
            st.budget.reserve_of::<(Style, StyleXml, [usize; 16])>(1)?;
            let id = entity_id(&st)?;
            let name = text(st.get(0x6B6F));
            let mut doc = style_settings(zip, &name);
            by_id.insert(id, name.clone());
            if holds_document(zip, &name) {
                documented.push(name.clone());
            }
            if Some(id) == active_id {
                active = Some(out.len());
            }
            let description =
                document_description(zip, &name).unwrap_or_else(|| text(st.get(0x6B6E)));
            let guid: String = st.get(0x6B6D).map(Rec::hex).unwrap_or_default();
            // The image names are those of the watermarks as listed here.
            let watermarks = doc.watermarks.clone();
            doc.carry(carried, Some(out.len()), &guid);
            let owner = ConstOwner::Style(out.len());
            constants.style(&doc.constants, XmlDocument::ListStyle, owner);
            crate::ObjectIds::push(&mut ids, out.len(), id);
            out.push(Style {
                name,
                description,
                guid,
                settings: doc.settings,
                watermarks,
                strokes: doc.strokes,
                items: doc.items,
            });
            if let Some(style) = out.last() {
                let at = out.len().saturating_sub(1);
                carried.read_style_text(at, style, text(st.get(0x6B6E)));
                if st.get(0x6B70).is_none() {
                    carried.values.read_bare_style(at);
                }
            }
        }
    }
    // The current settings' document belongs to the active style.
    if let (Some(mut doc), Some(a)) = (current_doc, active.and_then(|a| out.get(a))) {
        doc.watermarks = current_watermarks.clone();
        doc.carry(carried, None, &a.guid);
    }
    let current = match (current_rec, active.and_then(|a| out.get(a))) {
        (Some((name, description)), Some(a)) => {
            let own = document_description(zip, &a.name).unwrap_or_else(|| a.description.clone());
            let plain = name == format!("{}_1", a.name) && description == own;
            (!plain).then_some(crate::CurrentStyle {
                name,
                description,
                modified,
            })
        }
        _ => None,
    };
    Ok(Styles26 {
        styles: out,
        active,
        names: by_id,
        current_watermarks,
        current_document,
        documented,
        current,
        modified,
        current_text,
        current_guid,
        ids,
    })
}

pub(crate) fn axes(n: &Node<'_>) -> Result<Axes, Error> {
    let origin = f64s::<3>(n.get(0x4651), n.at)?;
    Ok(Axes {
        twin: Twin::new(origin, m3(origin)),
        origin_m: m3(origin),
        x: f64s::<3>(n.get(0x4652), n.at)?,
        y: f64s::<3>(n.get(0x4653), n.at)?,
        z: f64s::<3>(n.get(0x4654), n.at)?,
    })
}

/// The scenes, the selected one's index, and the persistent ids of each
/// scene and of its matched photo by the scene's index.
type Scenes26 = (
    Vec<Scene>,
    Option<usize>,
    Vec<(usize, u32)>,
    Vec<(usize, u32)>,
);

/// The scenes of `0x0207` (§16.15).
pub(crate) fn scenes(
    top: &Node<'_>,
    style_names: &HashMap<u32, String>,
    layer_index: &HashMap<u32, usize>,
    zip: &dyn crate::zip::Entries,
    carried: &mut Carried,
    constants: &mut Reader,
    diags: &mut Vec<crate::Diagnostic>,
) -> Result<Scenes26, Error> {
    let mut out = Vec::new();
    let Some(sec) = top.node(0x0207)? else {
        return Ok((out, None, Vec::new(), Vec::new()));
    };
    let photos = match_photos(top, zip)?;
    let list = sec.need(0x6D60)?;
    // The selected scene, by the id of its record (§16.10).
    let selected = uint(list.get(0x6D62));
    let mut scene_ids = Vec::new();
    let mut photo_ids = Vec::new();
    for pg in list.need(0x6D61)?.nodes(0x7148)? {
        pg.budget.reserve_of::<(Scene, [usize; 8])>(1)?;
        scene_ids.push(entity_id(&pg.need(0x6F54)?).ok());
        let base = pg.need(0x6F54)?;
        let name = text(base.get(0x6F55));
        if pg.get(0x7153).is_some_and(|r| text(Some(r)).is_empty()) {
            carried.read_blank_page_name(out.len(), &name);
        }
        let saved = SceneProperties(uint(pg.get(0x7149)).unwrap_or(0));
        let site = Site::Scene(out.len());
        let camera = match pg.node(0x714A)? {
            Some(c) => {
                let n = c.need(0x34BC)?;
                let camera = camera(&n)?;
                constants.compare(Base::SceneCamera, &n, ConstOwner::Camera(site), 0);
                carried.read_camera(site, &name, &camera, camera_byte(&n));
                Some(camera)
            }
            None => None,
        };
        let rendering = match pg.node(0x714D)? {
            Some(r) => {
                let n = r.need(0x733C)?;
                let ro = self::rendering(&n);
                carried.read_paint_flag(site, &name, &ro, paint_flag(&n));
                Some(ro)
            }
            None => None,
        };
        let shadows = match pg.node(0x714E)? {
            Some(s) => Some(shadow(&s.need(0x6590)?)?),
            None => None,
        };
        let axes = match pg.node(0x714F)? {
            Some(a) => Some(axes(&a.need(0x4650)?)?),
            None => None,
        };
        // The preview: an entry the record names, or the PNG inline
        // (§16.15). An inline one beside a path is not read, and is
        // reported as a record the reader does not know.
        let thumbnail = pg.node(0x7158)?.and_then(|t| {
            let path = text(t.get(0x2134));
            let inline = t.get(0x2135);
            if path.is_empty() {
                inline.map(Rec::to_vec).filter(|b| !b.is_empty())
            } else {
                if let Some(r) = inline {
                    diags.push(crate::Diagnostic::Skipped {
                        class: "unknown 0x7158 child record 0x2135".into(),
                        at: r.record_at(),
                        bytes: r.record_len(),
                    });
                }
                zip.read(&path).ok().flatten()
            }
        });
        if let Some(flag) = uint(pg.get(0x7157)) {
            let [low, ..] = flag.to_le_bytes();
            carried.read_scene_flag(out.len(), &name, thumbnail.as_deref(), low);
        }
        let photo_id = uint(pg.get(0x7156)).filter(|id| photos.contains_key(id));
        crate::ObjectIds::push(&mut photo_ids, out.len(), photo_id.unwrap_or(0));
        constants.compare(Base::Scene, &pg, ConstOwner::Scene(out.len()), 0);
        // Any number of scenes can name one style and one photo.
        let style = uint(pg.get(0x714C)).and_then(|id| style_names.get(&id));
        pg.budget.copy(style.map_or(0, String::len))?;
        let match_photo = uint(pg.get(0x7156)).and_then(|id| photos.get(&id));
        pg.budget.copy(match_photo.map_or(0, photo_size))?;
        // A cut list keeps the ids before the cut, and is reported.
        let (hidden_entities, cut) = ids_checked(pg.get(0x714B));
        if let Some(r) = pg.get(0x714B).filter(|_| cut) {
            diags.push(crate::Diagnostic::Skipped {
                class: "scene hidden entities".into(),
                at: r.record_at(),
                bytes: r.record_len(),
            });
        }
        let (active_section_planes, cut) = ids_checked(pg.get(0x7151));
        if let Some(r) = pg.get(0x7151).filter(|_| cut) {
            diags.push(crate::Diagnostic::Skipped {
                class: "scene active section planes".into(),
                at: r.record_at(),
                bytes: r.record_len(),
            });
        }
        out.push(Scene {
            name,
            description: text(base.get(0x6F56)),
            saved,
            stream_flags: 0,
            camera,
            rendering,
            style: style.cloned(),
            shadows,
            axes,
            hidden_entities,
            active_section_planes,
            hidden_layers: ids(pg.get(0x7150))
                .iter()
                .filter_map(|id| layer_index.get(id).copied())
                .collect(),
            in_animation: flag(pg.get(0x7152)),
            thumbnail,
            match_photo: match_photo.cloned(),
        });
    }
    let selected = selected.and_then(|id| scene_ids.iter().position(|x| *x == Some(id)));
    let mut ids = Vec::new();
    for (k, id) in scene_ids.into_iter().enumerate() {
        crate::ObjectIds::push(&mut ids, k, id.unwrap_or(0));
    }
    Ok((out, selected, ids, photo_ids))
}

/// The persistent ids of the watermark images of `0x0203` (§16.14), each
/// by the name and image it records. The model's watermarks come from the
/// style documents, so what cannot be read here gives no diagnostic: a
/// record without an id is passed over.
pub(crate) fn watermark_ids(
    top: &Node<'_>,
    zip: &dyn crate::zip::Entries,
    object_ids: &mut crate::ObjectIds,
) {
    let mut held = crate::ids::HeldWatermarks::new();
    for (w, name, image) in watermark_records(top, zip) {
        if let Ok(id) = entity_id(&w) {
            let print = crate::carried::watermark_print_of(None, &name, image);
            object_ids.push_watermark(print, id, &mut held);
        }
    }
}

/// The length and CRC-32 of an image ([`crate::carried::image_print`]).
pub(crate) type ImagePrint = (usize, u32);

/// Each watermark record of `0x0203` that names an image, beside the name
/// it records and the print of its image ([`crate::carried::image_print`]).
/// Records commonly name one image, which is read once and not held: the
/// image is as large as the file allows, the record a few bytes.
pub(crate) fn watermark_records<'a>(
    top: &Node<'a>,
    zip: &dyn crate::zip::Entries,
) -> Vec<(Node<'a>, String, Option<ImagePrint>)> {
    let mut out = Vec::new();
    let mut images: HashMap<String, Option<ImagePrint>> = HashMap::new();
    let list = (top.node(0x0203).ok().flatten())
        .and_then(|s| s.need(0x2CEC).and_then(|n| n.need(0x2CED)).ok());
    let Some(list) = list else {
        return out;
    };
    for w in list.all(0x2EE0).filter_map(|r| Node::of(r).ok()) {
        let Ok(Some(image)) = w.node(0x2EE6) else {
            continue;
        };
        // A member is named with its image type once, by its path alone
        // after that.
        let path = match image.node(0x2328) {
            Ok(Some(named)) => text(named.get(0x232A)),
            Ok(None) => text(image.get(0x232D)),
            Err(_) => continue,
        };
        if path.is_empty() {
            continue;
        }
        let image = *images.entry(path).or_insert_with_key(|path| {
            let bytes = zip.read(path).ok().flatten();
            bytes.as_deref().map(crate::carried::image_print)
        });
        let name = text(w.get(0x2EE4));
        if (zip.budget())
            .reserve_of::<(Node<'_>, String, [usize; 8])>(1)
            .is_err()
        {
            break;
        }
        out.push((w, name, image));
    }
    out
}

/// The name and image of each watermark record of `0x0203` (§16.14) that
/// holds neither `0x2eee` nor `0x2eef`.
pub(crate) fn watermarks_without_fitting(
    top: &Node<'_>,
    zip: &dyn crate::zip::Entries,
) -> Vec<(String, Option<ImagePrint>)> {
    watermark_records(top, zip)
        .into_iter()
        .filter(|(w, ..)| w.get(0x2EEE).is_none() && w.get(0x2EEF).is_none())
        .map(|(_, name, image)| (name, image))
        .collect()
}

/// The name, image and time of a watermark record.
pub(crate) type RecordTime = (String, Option<ImagePrint>, u32);

/// The [`RecordTime`] (`0x2ee3`) of each watermark record of
/// `0x0203` (§16.14).
pub(crate) fn watermark_times(top: &Node<'_>, zip: &dyn crate::zip::Entries) -> Vec<RecordTime> {
    watermark_records(top, zip)
        .into_iter()
        .filter_map(|(w, name, image)| Some((name, image, uint(w.get(0x2EE3))?)))
        .collect()
}

/// The bytes a copy of a matched photo takes.
fn photo_size(p: &MatchPhoto) -> usize {
    let points = std::mem::size_of_val(p.points.as_slice());
    (p.image.len().saturating_add(p.path.len())).saturating_add(points)
}

/// The matched photos of `0x0201` (§16.15) by their ids: each image's
/// source path, its archive entry, size and time, and the Match Photo
/// scale and points.
fn match_photos(
    top: &Node<'_>,
    zip: &dyn crate::zip::Entries,
) -> Result<HashMap<u32, MatchPhoto>, Error> {
    let mut out = HashMap::new();
    let Some(list) = top.node(0x0201)? else {
        return Ok(out);
    };
    for p in list.nodes(0x2904)? {
        let im = p.need(0x2905)?.need(0x2AF8)?;
        let entry = match im.node(0x2AFB)? {
            Some(r) => r.node(0x2328)?.map(|x| text(x.get(0x232A))),
            None => None,
        };
        p.budget.reserve_of::<(u32, MatchPhoto)>(1)?;
        let points = p
            .get(0x2908)
            .map(|r| {
                // The points are of the size of the record.
                if r.budget.copy(r.data.len()).is_err() {
                    return Vec::new();
                }
                r.data
                    .as_chunks::<24>()
                    .0
                    .iter()
                    .filter_map(|c| crate::archive_read::f64_triple(c))
                    .collect()
            })
            .unwrap_or_default();
        out.insert(
            entity_id(&p)?,
            MatchPhoto {
                path: text(im.get(0x2AF9)),
                image: entry
                    .filter(|e| !e.is_empty())
                    .and_then(|e| zip.read(&e).ok().flatten())
                    .unwrap_or_default(),
                width: uint(im.get(0x2AFC)).unwrap_or(0),
                height: uint(im.get(0x2AFD)).unwrap_or(0),
                time: uint(im.get(0x2AFF)).unwrap_or(0),
                scale: f64_at(p.get(0x2907)).unwrap_or(1.0),
                points,
            },
        );
    }
    Ok(out)
}

/// The fonts of `0x01fd` (§16.13) and their id → index map.
pub(crate) fn fonts(top: &Node<'_>) -> Result<(Vec<Font>, HashMap<u32, usize>), Error> {
    let mut out = Vec::new();
    let mut by_id = HashMap::new();
    let Some(sec) = top.node(0x01FD)? else {
        return Ok((out, by_id));
    };
    for f in sec.need(0x4E20)?.need(0x4E21)?.nodes(0x5014)? {
        f.budget.reserve_of::<(Font, [usize; 4])>(1)?;
        by_id.insert(entity_id(&f)?, out.len());
        let height_in = f64_at(f.get(0x501A));
        out.push(Font {
            twin: height_in.map_or_else(Default::default, |h| Twin::new(h, h / INCH)),
            family: text(f.get(0x5015)),
            bold: flag(f.get(0x5016)),
            italic: flag(f.get(0x5017)),
            size_pt: uint(f.get(0x5018)).unwrap_or(0),
            model_height: flag(f.get(0x5019)),
            height_m: height_in.map_or(Font::DEFAULT_HEIGHT_M, |h| h / INCH),
        });
    }
    Ok((out, by_id))
}

fn anchor(n: Option<Node<'_>>, at: usize) -> Result<Anchor, Error> {
    let Some(a) = n else {
        return Ok(Anchor::default());
    };
    let a = a.need(0x5208)?;
    let kind = uint(a.get(0x5209)).unwrap_or(0);
    let p = f64s::<3>(a.get(0x520A), at)?;
    // `0x520b > 0x53fc` names the anchored entity (§16.13), and
    // `0x520c` a second one the same way (kind 9).
    let target = |tag: u16| -> Result<(Option<u32>, Vec<u32>), Error> {
        Ok(match a.node(tag)? {
            Some(e) => match e.node(0x53FC)? {
                Some(t) => (uint(t.get(0x53FD)), ids(t.get(0x53FE))),
                None => (None, Vec::new()),
            },
            None => (None, Vec::new()),
        })
    };
    let (entity, path) = target(0x520B)?;
    let (second, second_path) = target(0x520C)?;
    Ok(Anchor {
        twin: Twin::new(p, anchor_m(kind, p)),
        kind,
        point_m: anchor_m(kind, p),
        entity,
        path,
        second,
        second_path,
    })
}

/// A text as read, its dictionaries, and its [`TextRecords`] where the
/// writer would not write them so.
pub(crate) type ReadText = (
    Text,
    Option<crate::archive_read::Dicts>,
    Option<TextRecords>,
);

/// The texts of an entity container (§16.13).
pub(crate) fn texts(
    container: &Node<'_>,
    fonts: &HashMap<u32, usize>,
    def_index: Option<usize>,
    slots: &crate::archive_read::Slots,
    odds: &mut Odds,
) -> Result<Vec<ReadText>, Error> {
    let mut out = Vec::new();
    let Some(list) = container.node(0x1398)? else {
        return Ok(out);
    };
    let constants = [0x55F6, 0x55F8, 0x55FB, 0x55FF].map(|tag| (tag, usual(EntityKind::Text, tag)));
    for t in list.nodes(0x55F0)? {
        t.budget.reserve_of::<ReadText>(1)?;
        for (tag, usual) in constants {
            if let Some(r) = t.get(tag).filter(|r| r.data != usual) {
                odd_record(odds, EntityKind::Text, out.len(), r);
            }
        }
        let leader = match uint(t.get(0x55FD)).unwrap_or(0) {
            1 => Leader::ViewBased,
            2 => Leader::Pushpin,
            _ => Leader::None,
        };
        let off = f64s::<3>(t.get(0x55F5), t.at)?;
        let (layer, material, hidden) = slots.drawn(&t)?;
        let (casts_shadows, receives_shadows, unnamed) = slots.shadows(&t)?;
        if unnamed != 0 {
            odd_bits(odds, EntityKind::Text, out.len(), &t, unnamed);
        }
        let dicts =
            crate::archive_read::owned_dictionaries(crate::archive_read::attrs_of_drawing(&t));
        let leader_hidden = uint(t.get(0x55FC)) == Some(0);
        let pid = entity_id(&t.need(0x07D0)?)?;
        let records = TextRecords {
            pid,
            word: uint(t.get(0x55FE)),
            tail: t.get(0x55FF).is_some(),
        };
        let derived = records.tail && records.word == Some(leader_hidden as u32);
        out.push((
            Text {
                twin: if leader == Leader::Pushpin {
                    Twin::new(off, m3(off))
                } else {
                    Default::default()
                },
                layer,
                material,
                hidden,
                casts_shadows,
                receives_shadows,
                def_index,
                pid,
                content: text(t.get(0x55F1)),
                screen_position: [
                    f64_at(t.get(0x55F2)).unwrap_or(0.0),
                    f64_at(t.get(0x55F3)).unwrap_or(0.0),
                ],
                anchor: anchor(t.node(0x55F4)?, t.at)?,
                leader_offset: if leader == Leader::Pushpin {
                    m3(off)
                } else {
                    off
                },
                leader,
                view_direction: f64s::<3>(t.get(0x55F7), t.at).unwrap_or([0.0, 0.0, -1.0]),
                arrow: uint(t.get(0x55FA)).unwrap_or(0),
                font: uint(t.get(0x55F9)).and_then(|id| fonts.get(&id).copied()),
                leader_hidden,
            },
            dicts,
            (!derived).then_some(records),
        ));
    }
    Ok(out)
}

/// The linear dimensions of an entity container (§16.13).
pub(crate) fn dimensions(
    container: &Node<'_>,
    fonts: &HashMap<u32, usize>,
    def_index: Option<usize>,
    slots: &crate::archive_read::Slots,
    odds: &mut Odds,
    fontless: &mut Vec<Print>,
) -> Result<Vec<(Dimension, Option<crate::archive_read::Dicts>)>, Error> {
    let mut out = Vec::new();
    let Some(list) = container.node(0x1399)? else {
        return Ok(out);
    };
    for d in list.nodes(0x5BCC)? {
        d.budget
            .reserve_of::<(Dimension, crate::archive_read::Dicts)>(1)?;
        let base = d.need(0x59D8)?;
        let (layer, material, hidden) = slots.drawn(&base)?;
        let (casts_shadows, receives_shadows, unnamed) = slots.shadows(&base)?;
        if unnamed != 0 {
            odd_bits(odds, EntityKind::Dimension, out.len(), &base, unnamed);
        }
        let dicts =
            crate::archive_read::owned_dictionaries(crate::archive_read::attrs_of_drawing(&base));
        let offset = f64_at(d.get(0x5BD2)).unwrap_or(0.0);
        let read = Dimension {
            twin: Twin::new(offset, offset / INCH),
            layer,
            material,
            hidden,
            casts_shadows,
            receives_shadows,
            arrow: uint(base.get(0x59DC)).unwrap_or(0),
            def_index,
            pid: entity_id(&base.need(0x07D0)?)?,
            text_override: text(base.get(0x59D9)),
            start: anchor(d.node(0x5BCD)?, d.at)?,
            end: anchor(d.node(0x5BCE)?, d.at)?,
            normal: f64s::<3>(d.get(0x5BCF), d.at)?,
            x_axis: f64s::<3>(d.get(0x5BD0), d.at)?,
            offset_m: offset / INCH,
            text_position: uint(d.get(0x5BD4)).unwrap_or(0),
            variant: uint(d.get(0x5BD1)).unwrap_or(1),
            undecoded: f64_at(d.get(0x5BD3)).unwrap_or(0.0),
            aligned: flag(base.get(0x59DB)),
            font: uint(base.get(0x59DA)).and_then(|id| fonts.get(&id).copied()),
        };
        if base.get(0x59DA).is_none() {
            fontless.push(dimension_print(&read));
        }
        out.push((read, dicts));
    }
    Ok(out)
}

/// The radial dimensions of an entity container (§16.13 `0x139a`).
pub(crate) fn radial_dimensions(
    container: &Node<'_>,
    fonts: &HashMap<u32, usize>,
    def_index: Option<usize>,
    slots: &crate::archive_read::Slots,
    odds: &mut Odds,
    fontless: &mut Vec<Print>,
) -> Result<Vec<(RadialDimension, Option<crate::archive_read::Dicts>)>, Error> {
    let mut out = Vec::new();
    let Some(list) = container.node(0x139A)? else {
        return Ok(out);
    };
    for d in list.nodes(0x5DC0)? {
        d.budget
            .reserve_of::<(RadialDimension, crate::archive_read::Dicts)>(1)?;
        let base = d.need(0x59D8)?;
        let (layer, material, hidden) = slots.drawn(&base)?;
        let (casts_shadows, receives_shadows, unnamed) = slots.shadows(&base)?;
        if unnamed != 0 {
            odd_bits(odds, EntityKind::RadialDimension, out.len(), &base, unnamed);
        }
        let dicts =
            crate::archive_read::owned_dictionaries(crate::archive_read::attrs_of_drawing(&base));
        let read = RadialDimension {
            layer,
            material,
            hidden,
            casts_shadows,
            receives_shadows,
            arrow: uint(base.get(0x59DC)).unwrap_or(0),
            def_index,
            pid: entity_id(&base.need(0x07D0)?)?,
            text_override: text(base.get(0x59D9)),
            aligned: flag(base.get(0x59DB)),
            font: uint(base.get(0x59DA)).and_then(|id| fonts.get(&id).copied()),
            edge: uint(d.get(0x5DC1)),
            // No 2026 dimension without an edge has been observed.
            arc: None,
            leader: [
                f64_at(d.get(0x5DC3)).unwrap_or(0.0),
                f64_at(d.get(0x5DC4)).unwrap_or(0.0),
            ],
            diameter: flag(d.get(0x5DC5)),
        };
        if base.get(0x59DA).is_none() {
            fontless.push(radial_dimension_print(&read));
        }
        out.push((read, dicts));
    }
    Ok(out)
}

/// A definition's `0x1b58` behavior (§16.5).
pub(crate) fn behavior(def: &Node<'_>) -> Result<Behavior, Error> {
    let Some(b) = def.node(0x1B58)? else {
        return Ok(Behavior::default());
    };
    Ok(Behavior {
        glues_to_surface: flag(b.get(0x1B5B)),
        glue_plane: uint(b.get(0x1B59)).unwrap_or(0),
        cuts_opening: flag(b.get(0x1B5C)),
        always_faces_camera: flag(b.get(0x1B5D)),
        shadows_face_sun: flag(b.get(0x1B5E)),
        extra: uint(b.get(0x1B5A)).unwrap_or(0),
    })
}

/// Defaults for new texts, `0x01fe > 0x57e4` (§16.13).
pub(crate) fn text_defaults(
    top: &Node<'_>,
    fonts: &HashMap<u32, usize>,
) -> Result<Option<TextDefaults>, Error> {
    let Some(sec) = top.node(0x01FE)? else {
        return Ok(None);
    };
    let Some(r) = sec.node(0x57E4)? else {
        return Ok(None);
    };
    let rgba = |t: u16| -> [u8; 4] {
        r.get(t)
            .and_then(|q| q.data.try_into().ok())
            .unwrap_or([0, 0, 0, 255])
    };
    Ok(Some(TextDefaults {
        font: uint(r.get(0x57E5)).and_then(|id| fonts.get(&id).copied()),
        screen_font: uint(r.get(0x57E6)).and_then(|id| fonts.get(&id).copied()),
        arrow: uint(r.get(0x57E7)).unwrap_or(0),
        leader: uint(r.get(0x57EA)).unwrap_or(2),
        leader_text_color: rgba(0x57EC),
        screen_text_color: rgba(0x57ED),
    }))
}

/// Defaults for new dimensions, `0x01ff > 0x5fb4` (§16.13).
pub(crate) fn dimension_defaults(
    top: &Node<'_>,
    fonts: &HashMap<u32, usize>,
) -> Result<Option<DimensionDefaults>, Error> {
    let Some(sec) = top.node(0x01FF)? else {
        return Ok(None);
    };
    let Some(r) = sec.node(0x5FB4)? else {
        return Ok(None);
    };
    Ok(Some(DimensionDefaults {
        font: uint(r.get(0x5FB5)).and_then(|id| fonts.get(&id).copied()),
        aligned: flag(r.get(0x5FB6)),
        arrow: uint(r.get(0x5FBB)).unwrap_or(0),
        text_position: uint(r.get(0x5FC6)).unwrap_or(0),
        highlight_non_associated: flag(r.get(0x5FBD)),
        radius_prefix: r.get(0x5FBF).is_none_or(|q| q.data.first() != Some(&0)),
        hide_foreshortened: flag(r.get(0x5FC0)),
        hide_small: flag(r.get(0x5FC2)),
        color: r
            .get(0x5FC4)
            .and_then(|q| q.data.try_into().ok())
            .unwrap_or([0, 0, 0, 255]),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_image_paths_stay_with_their_own_entry() {
        let xml = concat!(
            "<n0:screenimage name=\"A\" info_filename=\"a.png\" tiled=\"0\"/>",
            "<n0:screenimage name=\"B\" info_filename=\"b.png\" tiled=\"1\">",
            "<n0:images><n0:image path=\"watermarks/b.png\"/></n0:images>",
            "</n0:screenimage>",
            "<n0:screenimage name=\"C\" info_filename=\"c.png\"><n0:images/></n0:screenimage>",
        );
        let out = screen_images(xml, crate::budget::unlimited());
        let paths: Vec<(String, Option<String>)> =
            out.into_iter().map(|(w, p, ..)| (w.name, p)).collect();
        assert_eq!(
            paths,
            vec![
                ("A".to_string(), None),
                ("B".to_string(), Some("watermarks/b.png".to_string())),
                ("C".to_string(), None),
            ]
        );
    }
}
