//! Authoring a 2026 document from a [`Model`] (`docs/WRITING.md`): every
//! top-level section of SKP_FORMAT §16.3 in the order SketchUp writes it,
//! decoded fields from the model and every undecoded field at the value
//! the corpus shows, plus the archive entries the records refer to
//! (material and style documents, texture and watermark images, the
//! thumbnails `meta/meta.dat` names).
//!
//! Ids: an entity keeps its persistent id when the model has one and it
//! is unused so far; everything else (materials, layers, fonts, styles,
//! scenes, vertices, definition containers) is numbered after the
//! highest persistent id, or from the gaps below it once none is left
//! under `u32::MAX`. Scenes refer to entities by those ids, so the
//! model's `hidden_entities` and `active_section_planes` resolve.

use crate::ids::{held_pids, Gaps};
use crate::{CarriedFamily, Note, NoteKind, MAX_ARRAYS, MAX_NESTING};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::archive_doc::ArchiveDocument;
use crate::archive_tree::{Body, Record};
use crate::archive_xml;
use crate::below::{Below, Start};
use crate::budget::Repeats;
use crate::builds::{Build, Row, CONTAINER_FLAG, FACE_BITS, IS_LIVE, PAGE_715B, PRINT_OPTIONS};
use crate::carried::absent::{dimension_print, radial_dimension_print, Absent, EntityContainer};
use crate::carried::constants::{ConstOwner, Placed, Places};
use crate::carried::entities::{EntityConstants, Holder, FLAGS};
use crate::carried::loop_uses::LoopsNow;
use crate::carried::{Arcs, AsRead, Carried, FaceKeys, Planes, Print, Site};
use crate::constants::{self, XmlDocument};
use crate::constants::{EntityKind, DRAWN_BITS, EDGE_BITS, INSTANCE_BITS};
use crate::entity_order::{Beside, Listed};
use crate::features::RenderHatch;
use crate::ids::{Claim, Claims};
use crate::model::Error;
use crate::settings::{
    Camera, RenderingOptions, RoKind, RoValue, ShadowInfo, Watermark, RO_FIELDS,
};
use crate::{
    deep_note, AttrValue, DefinitionKind, GeometryRun, Material, MeshFace, RawModel, Scene,
    SceneProperties,
};

const M_PER_INCH: f64 = 0.0254;

/// The flag byte of a drawing element that casts and receives shadows, from
/// the table row `class`.
fn table_flags(class: &str) -> u8 {
    constants::archive_bytes(class)[0]
}

/// The shadow bits of a drawing element's flags (§16.4).
fn shadow_flags(casts: bool, receives: bool) -> u8 {
    (casts as u8) << 1 | (receives as u8) << 2
}

struct Ids<'m> {
    model: &'m RawModel,
    next: u64,
    used: HashSet<u64>,
    gaps: Gaps,
    /// An id read from the file, nonzero, was given up for a fresh one.
    renumbered: bool,
    /// The one given up was `u32::MAX`.
    replaced_last: bool,
}

impl Ids<'_> {
    /// The next unused id past the model's, or a gap once none is left below
    /// `u32::MAX`.
    fn fresh(&mut self) -> u64 {
        while self.used.contains(&self.next) {
            self.next += 1;
        }
        let id = if self.next < u64::from(u32::MAX) {
            self.next
        } else {
            let (model, used) = (self.model, &self.used);
            let taken = |id: u32| used.contains(&u64::from(id));
            // None only with every id in use, which no model read can be.
            let gap = self.gaps.take(|| held_pids(model), taken);
            u64::from(gap.unwrap_or_default())
        };
        self.used.insert(id);
        id
    }
    /// The model's persistent id when it is nonzero and still free, else
    /// a fresh one.
    fn keep(&mut self, pid: u32) -> u64 {
        let id = pid as u64;
        // `u32::MAX` is never written: no id can follow it.
        if id != 0 && pid != u32::MAX && self.used.insert(id) {
            id
        } else {
            let fresh = self.fresh();
            self.renumbered |= pid != 0;
            self.replaced_last |= pid == u32::MAX;
            crate::census::renumbered(pid, fresh);
            fresh
        }
    }
    /// As [`keep`](Self::keep), for an object that is not an entity: the
    /// id it claims, or a new one.
    fn keep_object(&mut self, id: Claim) -> u64 {
        // The note is owed also where the keeper of the id is not written.
        self.replaced_last |= id.held == u32::MAX;
        if id.kept == 0 {
            let fresh = self.fresh();
            self.renumbered |= id.held != 0;
            crate::census::renumbered(id.held, fresh);
            fresh
        } else {
            self.keep(id.kept)
        }
    }
}

// ---------------------------------------------------------------- records

fn entity(id: u64) -> Record {
    Record::kids(0x05DC, vec![Record::narrow(0x05DE, id)])
}

fn entity_with(id: u64, attrs: Option<Record>) -> Record {
    let mut kids = vec![Record::narrow(0x05DE, id)];
    if let Some(a) = attrs {
        kids.push(a);
    }
    Record::kids(0x05DC, kids)
}

/// A drawing-element header (§16.4 `0x07d0`).
fn drawing(
    id: u64,
    material: Option<u64>,
    layer: Option<u64>,
    flags: u8,
    attrs: Option<Record>,
) -> Record {
    let mut kids = vec![entity_with(id, attrs)];
    if let Some(m) = material {
        kids.push(Record::narrow(0x07D1, m));
    }
    if let Some(l) = layer {
        kids.push(Record::narrow(0x07D2, l));
    }
    if flags != 0 {
        kids.push(Record::u8(0x07D3, flags));
    }
    Record::kids(0x07D0, kids)
}

/// The header of a drawing element that holds a layer, a material and a
/// hidden flag and casts and receives shadows. `unnamed` are the flag bits
/// kept beside them.
#[allow(clippy::too_many_arguments)]
fn drawn(
    id: u64,
    layer: u16,
    material: Option<u16>,
    hidden: bool,
    shadows: (bool, bool),
    unnamed: u8,
    owner: Option<crate::Owner>,
    t: &mut Tables,
) -> Record {
    let attrs = owner.and_then(|o| t.attributes(o, Vec::new()));
    drawing(
        id,
        material.and_then(|m| t.material_of_slot.get(&m).copied()),
        t.layer_of_slot.get(&layer).copied().flatten(),
        shadow_flags(shadows.0, shadows.1) | hidden as u8 | unnamed & !DRAWN_BITS,
        attrs,
    )
}

use crate::stream_build::inch_v;

fn rgba(tag: u16, c: [u8; 4]) -> Record {
    Record::leaf(tag, c.to_vec())
}

/// The archive folders of the material documents: those of the materials and
/// those of the layers' color materials, each in list order. A folder held
/// from the read is written as read, and all of these are taken in `taken`
/// before a derived one is given out.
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
pub(crate) fn document_folders(
    materials: &[Material],
    layers: &[crate::Layer],
    carried: &Carried,
    taken: &mut impl Taken,
) -> (Vec<String>, Vec<String>) {
    // A held folder with a path separator, or `..`, would leave its place.
    let mut hold = |folder: Option<&str>| {
        folder
            .filter(|f| !f.is_empty() && *f != ".." && !f.contains(['/', '\\']))
            .filter(|f| taken.take(f.to_lowercase()))
            .map(str::to_string)
    };
    let held_materials: Vec<_> = materials
        .iter()
        .enumerate()
        .map(|(i, m)| hold(carried.material_folder(i, m)))
        .collect();
    let held_layers: Vec<_> = layers
        .iter()
        .enumerate()
        .map(|(i, l)| hold(carried.layer_folder(i, l)))
        .collect();
    let materials = materials
        .iter()
        .zip(held_materials)
        .map(|(m, held)| {
            let (Material::Solid { name, .. } | Material::Textured { name, .. }) = m;
            held.unwrap_or_else(|| folder_name(name, taken))
        })
        .collect();
    let layers = layers
        .iter()
        .zip(held_layers)
        .map(|(l, held)| held.unwrap_or_else(|| layer_folder_name(&l.name, taken)))
        .collect();
    (materials, layers)
}

/// Whether a file name ends in an extension.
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
fn extension(file: &str) -> Option<&str> {
    let (stem, ext) = file.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then_some(ext)
}

/// The entry name of a GIF texture: SketchUp stores GIF bytes under a `.jpg`
/// entry, unconverted (§8.2). A `.gif` or `.jpeg` extension is replaced;
/// anything else after a dot is part of the name.
fn gif_entry_name(name: String) -> String {
    match extension(&name) {
        Some(e) if e.eq_ignore_ascii_case("jpg") => name,
        Some(e) if e.eq_ignore_ascii_case("gif") || e.eq_ignore_ascii_case("jpeg") => {
            format!("{}jpg", &name[..name.len() - e.len()])
        }
        _ => format!("{name}.jpg"),
    }
}

/// The file name of the image of a textured material, `material` being the
/// one at `index` and `folder` its folder. A name without an extension takes
/// that of the image's file name as read, else the one its format implies.
/// A GIF's ends in `.jpg`. It is never that of the folder's `material.xml`.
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
pub(crate) fn texture_file_name(
    carried: &Carried,
    index: usize,
    material: &Material,
    folder: &str,
) -> Option<String> {
    let Material::Textured {
        texture,
        image_bytes,
        ..
    } = material
    else {
        return None;
    };
    let ext = image_bytes
        .as_deref()
        .map(archive_xml::image_ext)
        .unwrap_or("jpg");
    // The texture name can be the full path the image was loaded from
    // (stream-container files keep it); the archive entry is its basename,
    // as SketchUp's conversion writes it.
    let base = texture
        .as_deref()
        .and_then(|t| t.rsplit(['/', '\\']).next())
        .filter(|b| !b.is_empty())
        .map(|b| b.replace([':', '*', '?', '"', '<', '>', '|'], "_"));
    let gif = image_bytes
        .as_deref()
        .and_then(archive_xml::known_image_format)
        .is_some_and(|f| f.0 == 5);
    let name = match base {
        Some(b) if gif => b,
        Some(b) if extension(&b).is_some() => b,
        Some(b) => {
            let read = carried.image_file_name(index, material).and_then(extension);
            format!("{b}.{}", read.unwrap_or(ext))
        }
        None => format!("{folder}.{ext}"),
    };
    let name = if gif { gif_entry_name(name) } else { name };
    // The folder's XML goes by this name, whatever the case: the image
    // takes its format's extension behind it.
    Some(if name.eq_ignore_ascii_case("material.xml") {
        format!("{name}.{ext}")
    } else {
        name
    })
}

/// The entry each textured material's image goes to. A material read with a
/// path shares a member only with those read with the same path and still
/// holding the same image; one without shares with any equal image.
fn image_members(
    model: &RawModel,
    carried: &Carried,
    folders: &[String],
    repeats: &Repeats,
) -> Result<Vec<Option<String>>, Error> {
    let own: Vec<Option<String>> = model
        .materials
        .iter()
        .zip(folders)
        .enumerate()
        .map(|(i, (mat, folder))| {
            let file = texture_file_name(carried, i, mat, folder)?;
            Some(format!("materials/{folder}/{file}"))
        })
        .collect();
    let read = |i: usize| match &model.materials[i] {
        Material::Textured {
            image_bytes: Some(b),
            ..
        } => carried
            .image_source(i, &model.materials[i])
            .map(|s| (s, b.as_slice())),
        _ => None,
    };
    // Which material holds the member of each path read: the one in whose
    // folder it was, else the first that names it.
    let mut holder: HashMap<(&str, &[u8]), usize> = HashMap::new();
    for i in 0..model.materials.len() {
        if let Some((source, bytes)) = read(i).filter(|(s, _)| s.own) {
            holder.entry((&source.path, bytes)).or_insert(i);
        }
    }
    let mut first: HashMap<&[u8], usize> = HashMap::new();
    let mut members: Vec<Option<String>> = Vec::with_capacity(own.len());
    for (i, mat) in model.materials.iter().enumerate() {
        let member = match mat {
            Material::Textured {
                image_bytes: Some(b),
                ..
            } => {
                let at = match read(i) {
                    Some((source, bytes)) => *holder.entry((&source.path, bytes)).or_insert(i),
                    None => *first.get(b.as_slice()).unwrap_or(&i),
                };
                let shared = if at < i { &members[at] } else { &own[at] };
                if at != i {
                    repeats.charge(1, shared.as_ref().map_or(0, String::len))?;
                }
                let member = shared.clone();
                first.entry(b).or_insert(at);
                member
            }
            _ => own[i].clone(),
        };
        members.push(member);
    }
    Ok(members)
}

/// The `file_name` carried for, and the image `id` of, each of the `count`
/// watermarks of `document`. An id read is kept. Otherwise the watermark's
/// place in the list, from 1, unless a kept id or an earlier place already
/// holds that number, in which case the next free number.
fn watermark_images(
    carried: &Carried,
    document: crate::carried::Document,
    count: usize,
) -> Vec<(Option<&str>, u32)> {
    let read: Vec<Option<&crate::carried::WatermarkImage>> = (0..count)
        .map(|i| carried.watermark_image(document, i))
        .collect();
    let mut taken: HashSet<u32> = read.iter().flatten().filter_map(|r| r.id).collect();
    // Every number from the place of an earlier watermark to the one given
    // it is taken, so the search goes on from the last one given.
    let mut given = 0;
    (0..count)
        .map(|i| {
            let id = read[i].and_then(|r| r.id).unwrap_or_else(|| {
                let mut n = (i as u32 + 1).max(given + 1);
                while taken.contains(&n) {
                    n += 1;
                }
                taken.insert(n);
                given = n;
                n
            });
            (read[i].and_then(|r| r.file_name.as_deref()), id)
        })
        .collect()
}

/// A dictionary with what was carried for it.
#[derive(Clone)]
struct Held {
    dictionary: crate::Dictionary,
    /// The payload of its nested block as read, empty where none is carried.
    nested: Vec<u8>,
    /// The carried block holds records that the children do not.
    unknown: bool,
}

impl Held {
    /// A dictionary that nothing is carried for.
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
    fn new(dictionary: crate::Dictionary) -> Held {
        Held {
            dictionary,
            nested: Vec::new(),
            unknown: false,
        }
    }
}

/// What writing dictionaries leaves out.
#[derive(Default)]
struct Lost {
    /// Values of types the container is not known to hold.
    values: usize,
    /// Dictionaries nested deeper than [`MAX_NESTING`].
    deep: usize,
}

/// A dictionary of the model (§16.8), its nested block as carried or, where
/// none is, generated from its children.
fn dictionary_record(held: &Held, lost: &mut Lost) -> Record {
    let Held {
        dictionary: d,
        nested,
        ..
    } = held;
    let block = if nested.is_empty() {
        nested_block(&d.children, lost)
    } else {
        Record::leaf(0x36B0, &nested[..])
    };
    record_holding(d, block, lost)
}

/// The dictionary record of `d` around its nested block.
fn record_holding(d: &crate::Dictionary, block: Record, lost: &mut Lost) -> Record {
    let mut kv = Vec::with_capacity(d.entries.len() * 2);
    for (k, v) in &d.entries {
        match model_value(v, &mut lost.values) {
            Some(r) => {
                kv.push(Record::string(0x36B6, k));
                kv.push(r);
            }
            None => lost.values += 1,
        }
    }
    Record::kids(
        0x36B3,
        vec![
            block,
            Record::string(0x36B4, &d.name),
            Record::kids(0x36B5, kv),
            Record::u32(0x36B7, d.flag),
        ],
    )
}

/// The nested block (`0x36b0`) of the dictionaries `children`: an entity
/// base without an id, empty where there are none. The dictionaries are cut
/// at the nesting limit
/// ([`bounded_dictionaries`](crate::bounded_dictionaries)).
fn nested_block(children: &[crate::Dictionary], lost: &mut Lost) -> Record {
    if children.is_empty() {
        return Record::empty(0x36B0);
    }
    let set = children
        .iter()
        .map(|c| {
            let below = nested_block(&c.children, lost);
            record_holding(c, below, lost)
        })
        .collect();
    Record::kids(
        0x36B0,
        vec![Record::kids(0x05DC, vec![attribute_record(set)])],
    )
}

/// The attribute record (`0x05dd`) of a set of dictionaries.
fn attribute_record(set: Vec<Record>) -> Record {
    Record::kids(
        0x05DD,
        vec![Record::kids(0x36B1, vec![Record::kids(0x36B2, set)])],
    )
}

/// A value of the model as a typed value record: none for a value of a
/// type the container is not known to hold.
fn model_value(v: &crate::Value, lost: &mut usize) -> Option<Record> {
    use crate::Value;
    let one = |r: Record| Some(Record::kids(0x38A4, vec![r]));
    match v {
        Value::Nil => Some(Record::empty(0x38A4)),
        Value::Int(i) => one(Record::leaf(0x38A7, i.to_le_bytes().to_vec())),
        Value::Double(f) => one(Record::f64(0x38A9, *f)),
        Value::Bool(b) => one(Record::u8(0x38AA, *b as u8)),
        Value::Text(s) => one(Record::string(0x38AD, s)),
        Value::Time(t) => one(Record::leaf(0x38AC, t.to_le_bytes().to_vec())),
        Value::Bytes8(b) => one(Record::leaf(0x38AF, b.to_vec())),
        Value::Vector(p) => one(Record::leaf(0x38B4, f64_bytes(p))),
        Value::Direction(p) => one(Record::leaf(0x38B5, f64_bytes(p))),
        Value::Array(items) => {
            let mut inner = Vec::with_capacity(items.len());
            for i in items {
                match model_value(i, lost) {
                    Some(r) => inner.push(r),
                    None => *lost += 1,
                }
            }
            one(Record::kids(0x38AE, inner))
        }
        Value::Float(_) | Value::Transform(_) => None,
    }
}

/// Three f64 values, little-endian, as a vector or a direction holds them.
fn f64_bytes(p: &[f64; 3]) -> Vec<u8> {
    p.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// A typed attribute value (§16.8).
fn value(v: &AttrValue) -> Record {
    Record::kids(
        0x38A4,
        vec![match v {
            AttrValue::Int(i) => Record::leaf(0x38A7, i.to_le_bytes().to_vec()),
            AttrValue::F64(f) => Record::f64(0x38A9, *f),
            AttrValue::Bool(b) => Record::u8(0x38AA, *b as u8),
        }],
    )
}

fn string_value(s: &str) -> Record {
    Record::kids(0x38A4, vec![Record::string(0x38AD, s)])
}

/// An attribute dictionary (`0x36b3`).
fn dictionary(name: &str, pairs: Vec<(&str, Record)>) -> Record {
    let mut kv = Vec::with_capacity(pairs.len() * 2);
    for (k, v) in pairs {
        kv.push(Record::string(0x36B6, k));
        kv.push(v);
    }
    Record::kids(
        0x36B3,
        vec![
            Record::empty(0x36B0),
            Record::string(0x36B4, name),
            Record::kids(0x36B5, kv),
            Record::u32(0x36B7, 0),
        ],
    )
}

/// An option set (`0x61aa`).
fn option_set(name: &str, pairs: Vec<(&str, Record)>) -> Record {
    let mut kv = Vec::with_capacity(pairs.len() * 2);
    for (k, v) in pairs {
        kv.push(Record::string(0x61AD, k));
        kv.push(v);
    }
    Record::kids(
        0x61AA,
        vec![Record::string(0x61AB, name), Record::kids(0x61AC, kv)],
    )
}

/// Give the option set `set` the value record `value` under `key`.
fn set_pair(set: &mut Record, key: &str, value: Record) {
    let Some(pairs) = set.get_mut(0x61AC).and_then(Record::children_mut) else {
        return;
    };
    let at = pairs
        .iter()
        .position(|r| r.tag == 0x61AD && r.bytes() == Some(key.as_bytes()));
    match at.and_then(|i| pairs.get_mut(i + 1)) {
        Some(old) => *old = value,
        None => pairs.extend([Record::string(0x61AD, key), value]),
    }
}

// ---------------------------------------------------------------- settings

/// A camera record (§16.9).
/// The camera's up vector at a right angle to its line of sight, unit
/// length: what SketchUp stores, and makes of any other on opening.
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
pub(crate) fn upright(c: &Camera) -> [f64; 3] {
    let d = [
        c.target_m[0] - c.eye_m[0],
        c.target_m[1] - c.eye_m[1],
        c.target_m[2] - c.eye_m[2],
    ];
    let len = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let unit = |v: [f64; 3]| {
        let l = len(v);
        (l.is_finite() && l > 1e-9).then(|| v.map(|x| x / l))
    };
    let Some(d) = unit(d) else {
        // No line of sight to be upright to.
        return unit(c.up).unwrap_or([0.0, 0.0, 1.0]);
    };
    let across = |up: [f64; 3]| {
        let along = up[0] * d[0] + up[1] * d[1] + up[2] * d[2];
        unit([
            up[0] - along * d[0],
            up[1] - along * d[1],
            up[2] - along * d[2],
        ])
    };
    let already = c.up[0] * d[0] + c.up[1] * d[1] + c.up[2] * d[2];
    // Candidate, two samples: two saves hold a unit up off square by
    // 3.7e-4 and 7.1e-4 (up . dir), so a lean up to 1e-3 is kept as the
    // file has it.
    if already.abs() <= 1e-3 && (len(c.up) - 1.0).abs() < 1e-12 {
        // Upright as it stands: the bits of the file are kept.
        return c.up;
    }
    // An up vector along the line of sight says nothing: the world's up
    // stands in, and the world's north for a camera looking straight up
    // or down.
    across(c.up)
        .or_else(|| across([0.0, 0.0, 1.0]))
        .or_else(|| across([0.0, 1.0, 0.0]))
        .unwrap_or([0.0, 0.0, 1.0])
}

/// `byte` is the carried `0x34ce` (§16.9).
fn camera_record(c: &Camera, byte: u8) -> Record {
    let up = upright(c);
    Record::kids(
        0x34BC,
        vec![
            Record::f64s_of(0x34BD, &c.eye_in()),
            Record::f64s_of(0x34BE, &c.target_in()),
            Record::f64s_of(0x34BF, &up),
            Record::f64(0x34C0, c.undecoded[0]),
            Record::f64(0x34C1, c.undecoded[1]),
            Record::u8(0x34C2, c.perspective as u8),
            Record::f64(0x34C4, c.fov_deg),
            Record::f64(0x34C3, c.parallel_height_in()),
            Record::f64(0x34C5, c.aspect_ratio),
            Record::leaf(0x34C6, constants::archive_bytes("constant 0x34bc/0x34c6")),
            Record::leaf(0x34C7, constants::archive_bytes("constant 0x34bc/0x34c7")),
            Record::leaf(0x34C8, constants::archive_bytes("constant 0x34bc/0x34c8")),
            Record::f64(0x34C9, c.image_width),
            Record::u8(0x34CA, c.two_point_perspective as u8),
            Record::f64(0x34CB, c.scale_2d),
            Record::f64(0x34CC, c.offset_2d[0]),
            Record::f64(0x34CD, c.offset_2d[1]),
            Record::u8(0x34CE, byte),
        ],
    )
}

/// The rendering-options record (§16.10) in its observed order: the
/// decoded fields from `ro` over the constants every corpus file shares
/// (the values of the default template's style). `sketchy`: the style
/// these settings belong to draws its edges with strokes, which sets
/// `0x7342` (§16.10, `style-sketchy`). `hatch` and `fill_style` are the
/// view's: a scene passes `None` and `false`. The hatch block takes the
/// record's own section fill color, with a hatch or without (§16.22;
/// `corpus/2027/g-page-folders.skp` holds scenes with the plain block; that
/// a scene's follows its own `0x7373` is a candidate). `paint` is the carried
/// paint-tool flag `0x7382`, and `kept` the carried records `(tag, bytes)`
/// the view's current-settings document overrode (§16.14), written as read
/// in place of the settings' values, and `unread` those the model has no
/// setting for, each following the tag before its own.
fn rendering_record(
    ro: &RenderingOptions,
    sketchy: bool,
    hatch: Option<&RenderHatch>,
    fill_style: bool,
    paint: u8,
    kept: &[(u16, Vec<u8>)],
    unread: &[(u16, Vec<u8>)],
) -> Record {
    // (tag, default bytes) in record order.
    let u8v = |t: u16, v: u8| (t, vec![v]);
    let u32v = |t: u16, v: u32| (t, v.to_le_bytes().to_vec());
    let f64v = |t: u16, v: f64| (t, v.to_le_bytes().to_vec());
    let f32v = |t: u16, v: f32| (t, v.to_le_bytes().to_vec());
    let col = |t: u16, c: [u8; 4]| (t, c.to_vec());
    // An entry the reader compares with the same list.
    let constant = |t: u16| {
        let class = format!("constant 0x733c/{t:#06x}");
        (t, constants::archive_bytes(&class).to_vec())
    };
    let mut fields: Vec<(u16, Vec<u8>)> = vec![
        u32v(0x733D, 2),
        u8v(0x733E, 0),
        u8v(0x733F, 1),
        u8v(0x7340, 1),
        u32v(0x7341, 1),
        u32v(0x7342, sketchy as u32),
        u8v(0x7343, 1),
        u8v(0x7344, 1),
        u8v(0x7345, 1),
        u8v(0x7346, 0),
        u8v(0x7347, 0),
        u32v(0x7348, 1),
        u8v(0x7349, 0),
        u8v(0x7380, 0),
        u8v(0x7381, 0),
        u8v(0x734B, 0),
        u8v(0x734C, 1),
        u8v(0x734D, 0),
        u32v(0x734E, 2),
        u8v(0x734F, 1),
        u32v(0x7350, 2),
        u8v(0x7351, 0),
        u32v(0x7352, 4),
        u8v(0x7353, 0),
        u32v(0x7354, 7),
        u8v(0x7355, (ro.profiles_only == Some(true)) as u8),
        u8v(0x7356, 0),
        col(0x7357, [0xCC, 0xCC, 0xC9, 0xFF]),
        col(0x7358, [0, 0, 0, 0xFF]),
        col(0x7359, [0, 1, 0xFF, 0xFF]),
        col(0x735A, [0xFF, 0, 0, 0xFF]),
        col(0x735B, [0, 0, 0, 0xFF]),
        col(0x735C, [0xFF, 0xFF, 0xFF, 0xFF]),
        col(0x735D, [0xA4, 0xB2, 0xBB, 0xFF]),
        u8v(0x735E, 1),
        u8v(0x735F, 0),
        col(0x7360, [0, 0, 0, 0]),
        u8v(0x7361, 1),
        f64v(0x7362, -1.0),
        f64v(0x7363, -1.0),
        constant(0x7364),
        col(0x7365, [0xC6, 0xCD, 0xD0, 0xFF]),
        u32v(0x7366, 0),
        col(0x7367, [0xD2, 0xD0, 0xB9, 0xFF]),
        u8v(0x7368, 1),
        u8v(0x7369, 0),
        u8v(0x736A, 1),
        u32v(0x736B, 50),
        f64v(0x736C, 0.25),
        f64v(0x736D, 0.5),
        u8v(0x736E, 0),
        u8v(0x736F, 0),
        col(0x7370, [0xFF, 0x87, 0, 0xFF]),
        col(0x7371, [0x70, 0x69, 0x61, 0xFF]),
        col(0x7372, [0, 0, 0, 0xFF]),
        col(0x7373, [0, 0, 0, 0xFF]),
        u32v(0x7374, 3),
        u32v(0x7375, 2),
        u8v(0x7376, 0),
        u32v(0x7377, 0),
        f64v(0x7378, 0.65),
        constant(0x7379),
        constant(0x737A),
        constant(0x737B),
        u8v(0x737C, 1),
        f64v(0x737D, 1.0),
        u8v(0x737E, 1),
        f64v(0x737F, 0.8),
        u8v(0x7382, paint),
        u8v(0x7383, 0),
        f32v(0x7385, 10.0),
        u32v(0x7386, 0),
        u8v(0x738B, 0),
        f32v(0x7389, 1.0),
        col(0x738A, [0, 0, 0, 0xFF]),
    ];
    for (field, (_, v)) in RO_FIELDS.iter().zip(ro.values()) {
        let Some(v) = v else { continue };
        // Encoded by the record's kind: a bool-typed setting can live in a
        // u32 record (`edges`), so the value's variant is not the width.
        let bytes = ro_bytes(field.kind, ro.stored(field.name, v));
        if let Some(slot) = fields.iter_mut().find(|(t, _)| *t == field.tag) {
            slot.1 = bytes;
        }
    }
    // The mode applies while the edges are on (`edges` wins when off).
    if let Some(m) = ro.edges_mode.filter(|_| ro.edges) {
        if let Some(slot) = fields.iter_mut().find(|(t, _)| *t == 0x7341) {
            slot.1 = m.to_le_bytes().to_vec();
        }
    }
    // The default section fill style flag follows the section fill colour,
    // and the hatch settings stand between them.
    let at = fields
        .iter()
        .position(|(t, _)| *t == 0x7373)
        .map_or(fields.len(), |p| p + 1);
    fields.insert(at, u8v(0x738C, fill_style as u8));
    for (tag, bytes) in kept {
        if let Some(slot) = fields.iter_mut().find(|(t, _)| t == tag) {
            slot.1.clone_from(bytes);
        }
    }
    for (tag, bytes) in unread {
        if let Some(p) = fields.iter().position(|(t, _)| *t + 1 == *tag) {
            fields.insert(p + 1, (*tag, bytes.clone()));
        }
    }
    let block = RenderHatch {
        color: section_fill_color(&fields),
        ..hatch.cloned().unwrap_or_default()
    };
    let mut record = Record::kids(
        0x733C,
        fields
            .into_iter()
            .map(|(t, b)| Record::leaf(t, b))
            .collect(),
    );
    crate::archive_build_features::insert_render_hatch(&mut record, &block);
    record
}

/// The section fill color (`0x7373`) among the fields of a rendering
/// record.
fn section_fill_color(fields: &[(u16, Vec<u8>)]) -> [u8; 4] {
    fields
        .iter()
        .find(|f| f.0 == 0x7373)
        .and_then(|f| f.1[..].try_into().ok())
        .unwrap_or([0, 0, 0, 255])
}

/// The bytes of a rendering-option value in a record of `kind`.
fn ro_bytes(kind: RoKind, v: RoValue) -> Vec<u8> {
    let n = match v {
        RoValue::Bool(b) => b as u32,
        RoValue::U32(x) => x,
        RoValue::Rgba(c) => u32::from_le_bytes(c),
        RoValue::F64(f) => f as u32,
        RoValue::F32(f) => f as u32,
    };
    match (kind, v) {
        (RoKind::Bool, _) => vec![(n != 0) as u8],
        (RoKind::U32, _) | (RoKind::Rgba, _) => n.to_le_bytes().to_vec(),
        (RoKind::F64, RoValue::F64(f)) => f.to_le_bytes().to_vec(),
        (RoKind::F64, _) => (n as f64).to_le_bytes().to_vec(),
        (RoKind::F32, RoValue::F32(f)) => f.to_le_bytes().to_vec(),
        (RoKind::F32, _) => (n as f32).to_le_bytes().to_vec(),
    }
}

/// A shadow-info record (§16.11).
fn shadow_record(s: &ShadowInfo) -> Record {
    Record::kids(
        0x6590,
        vec![
            Record::u32(0x6591, s.time),
            Record::u8(0x6592, s.daylight_saving as u8),
            Record::string(0x6593, &s.city),
            Record::string(0x6594, &s.country),
            Record::f64(0x6595, s.longitude),
            Record::f64(0x6596, s.latitude),
            Record::f64(0x6597, s.tz_offset_h),
            Record::f64s_of(0x6598, &s.north),
            Record::u8(0x6599, s.displayed as u8),
            Record::u8(0x659A, s.north_displayed as u8),
            Record::u8(0x659B, s.on_faces as u8),
            Record::u8(0x659C, s.on_ground as u8),
            Record::u8(0x659D, s.from_edges as u8),
            Record::u32(0x659E, s.light),
            Record::u32(0x659F, s.dark),
            Record::u8(0x65A0, s.use_sun_for_shading as u8),
        ],
    )
}

fn default_shadows() -> ShadowInfo {
    ShadowInfo {
        time: 1794144600,
        city: "Boulder (CO)".into(),
        country: "USA".into(),
        longitude: -105.24213888888889,
        latitude: 40.018_308_333_333_34,
        tz_offset_h: -7.0,
        displayed: false,
        on_faces: true,
        on_ground: true,
        from_edges: false,
        light: 80,
        dark: 45,
        use_sun_for_shading: false,
        daylight_saving: false,
        north: [0.0, 1.0, 0.0],
        north_displayed: false,
    }
}

/// An axes record (§16.3 `0x4650`).
fn axes_record(a: Option<&crate::settings::Axes>) -> Record {
    let (o, x, y, z) = match a {
        Some(a) => (
            a.origin_in().to_vec(),
            a.x.to_vec(),
            a.y.to_vec(),
            a.z.to_vec(),
        ),
        None => (
            vec![0.0; 3],
            vec![1.0, 0.0, 0.0],
            vec![0.0, 1.0, 0.0],
            vec![0.0, 0.0, 1.0],
        ),
    };
    Record::kids(
        0x4650,
        vec![
            Record::kids(
                0x07D0,
                vec![Record::u8(
                    0x07D3,
                    table_flags("constant 0x4650/0x07d0/0x07d3"),
                )],
            ),
            Record::f64s_of(0x4651, &o),
            Record::f64s_of(0x4652, &x),
            Record::f64s_of(0x4653, &y),
            Record::f64s_of(0x4654, &z),
        ],
    )
}

/// The twelve stock line styles of every file (§16.14).
fn line_styles(ids: &mut Ids, row: &Row, carried: &Carried, claims: &Claims) -> Record {
    // Black, opaque from 26 (`corpus/2026/box.skp`); empty before it
    // (`corpus/2021/Clip2040_v1.skp`).
    let alpha = if row.major_minor().0 >= 26 { 0xFF } else { 0 };
    // The twelve names and patterns, as the table holds them.
    let names = constants::archive_per_ordinal("constant 0x4076/0x4077");
    let patterns = constants::archive_per_ordinal("constant 0x4076/0x4078");
    let styles = names
        .iter()
        .zip(patterns)
        .enumerate()
        .map(|(i, (name, pattern))| {
            Record::kids(
                0x4076,
                vec![
                    entity(ids.keep_object(claims.line_style(i))),
                    Record::leaf(0x4077, *name),
                    Record::leaf(0x4078, *pattern),
                    Record::leaf(0x407A, constants::archive_bytes("constant 0x4076/0x407a")),
                    Record::leaf(0x4079, constants::archive_bytes("constant 0x4076/0x4079")),
                    rgba(0x407B, carried.line_colour(i).unwrap_or([0, 0, 0, alpha])),
                    Record::leaf(0x407C, constants::archive_bytes("constant 0x4076/0x407c")),
                ],
            )
        })
        .collect();
    Record::kids(
        0x0208,
        vec![Record::kids(0x4074, vec![Record::kids(0x4075, styles)])],
    )
}

/// A sketchy-edge style's stroke images beside its document (§16.14). The
/// name of each repeats the style's folder.
fn stroke_entries(
    doc: &mut ArchiveDocument,
    folder: &str,
    strokes: Option<&crate::Strokes>,
    repeats: &Repeats,
) -> Result<(), Error> {
    let Some(st) = strokes else { return Ok(()) };
    repeats.charge(st.images.len(), folder.len())?;
    for (k, png) in st.images.iter().enumerate() {
        doc.set_entry(
            &format!("styles/{folder}/{}", archive_xml::stroke_file(st, k)),
            png.clone(),
        );
    }
    Ok(())
}

/// Characters kept of a material's folder name, and of a layer color
/// material's with its `Layer_`. Candidates: each length is observed in one
/// file, and neither shows whether it counts characters, UTF-16 units or
/// bytes (§16.6).
const MATERIAL_FOLDER_CUT: usize = 58;
const LAYER_FOLDER_CUT: usize = 60;

/// The archive folder of a material that holds none: the sanitized name,
/// cut, and numbered `_1`, `_2` on a collision.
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
pub(crate) fn folder_name(name: &str, taken: &mut impl Taken) -> String {
    let base = sanitized(name).chars().take(MATERIAL_FOLDER_CUT).collect();
    distinct(base, "_", taken)
}

/// The same for the color material of the layer `name`.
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
fn layer_folder_name(name: &str, taken: &mut impl Taken) -> String {
    let base = sanitized(&format!("Layer_{name}"));
    distinct(base.chars().take(LAYER_FOLDER_CUT).collect(), "_", taken)
}

/// The archive folder or file stem of any other named thing (styles, hatch
/// patterns, environments and the like): the sanitized name, numbered `1`,
/// `2` on a collision.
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
pub(crate) fn entry_name(name: &str, taken: &mut impl Taken) -> String {
    distinct(sanitized(name), "", taken)
}

/// A name as an archive path component, as SketchUp derives it from a
/// material name: path separators and the characters Windows forbids become
/// `_`, and so do the two dot names.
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
fn sanitized(name: &str) -> String {
    let base: String = name
        .chars()
        .map(|c| match c {
            '*' | '<' | '>' | ':' | '/' | '\\' | '?' | '"' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    if base.is_empty() || base == "." || base == ".." {
        "_".to_string()
    } else {
        base
    }
}

/// `base`, or `base` with `separator` and the least number that makes it a
/// name not taken. Names are compared without case, since SketchUp extracts
/// entries onto file systems that may fold it.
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
fn distinct(base: String, separator: &str, taken: &mut impl Taken) -> String {
    if taken.take(base.to_lowercase()) {
        return base;
    }
    let mut n = taken.first_untried(&base);
    loop {
        let candidate = format!("{base}{separator}{n}");
        n = n.saturating_add(1);
        if taken.take(candidate.to_lowercase()) {
            taken.tried_below(&base, n);
            return candidate;
        }
    }
}

/// The folder and entry names given out, in lower case.
pub(crate) trait Taken {
    /// Take `name`; `false` where it is taken already.
    fn take(&mut self, name: String) -> bool;

    /// The least suffix of `base` that may still be free.
    fn first_untried(&self, _base: &str) -> u64 {
        1
    }

    /// Every suffix of `base` below `n` is taken.
    fn tried_below(&mut self, _base: &str, _n: u64) {}
}

impl Taken for HashSet<String> {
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
    fn take(&mut self, name: String) -> bool {
        self.insert(name)
    }
}

/// [`Taken`] for a list of any length: a name that many share is not tried
/// from its first suffix each time.
#[derive(Debug, Clone, Default)]
pub(crate) struct FolderNames {
    names: HashSet<String>,
    /// [`Taken::first_untried`], by the base in lower case.
    suffixes: HashMap<String, u64>,
}

impl Taken for FolderNames {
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
    fn take(&mut self, name: String) -> bool {
        self.names.insert(name)
    }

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
    fn first_untried(&self, base: &str) -> u64 {
        self.suffixes
            .get(&base.to_lowercase())
            .copied()
            .unwrap_or(1)
    }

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
    fn tried_below(&mut self, base: &str, n: u64) {
        self.suffixes.insert(base.to_lowercase(), n);
    }
}

impl FolderNames {
    /// The [`entry_name`] of one more named `name`, not taken.
    pub(crate) fn peek(&self, name: &str) -> String {
        entry_name(name, &mut Peek(self))
    }
}

/// [`FolderNames`] that takes nothing.
struct Peek<'a>(&'a FolderNames);

impl Taken for Peek<'_> {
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
    fn take(&mut self, name: String) -> bool {
        !self.0.names.contains(&name)
    }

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
    fn first_untried(&self, base: &str) -> u64 {
        self.0.first_untried(base)
    }
}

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
pub(crate) fn guid_bytes(hex: &str) -> Option<[u8; 16]> {
    if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 16];
    for (b, pair) in out.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
        *b = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

pub(crate) fn random_guid(seed: &mut u64) -> [u8; 16] {
    let mut g = [0u8; 16];
    for chunk in g.chunks_mut(4) {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let r = ((*seed >> 33) as u32) ^ u32::from_le_bytes(crate::env::random_bytes());
        chunk.copy_from_slice(&r.to_le_bytes());
    }
    g
}

// ---------------------------------------------------------------- the build

/// The ids of one container, by the persistent id the model gives each.
/// Vertices and placements are kept apart from the other entities.
#[derive(Default)]
struct RunIds {
    entities: HashMap<u32, u64>,
    vertices: HashMap<u32, u64>,
    instances: HashMap<u32, u64>,
}

#[cfg(test)]
thread_local! {
    /// The entries of [`Tables::holders`] in the last write of this thread.
    static HOLDER_ENTRIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What the model-level tables resolve to in the new file.
struct Tables<'m> {
    /// What the write has made by repeating shared values.
    repeats: &'m Repeats,
    /// Material slot → material id (None for the default material).
    material_of_slot: HashMap<u16, u64>,
    /// Layer slot → layer id, `None` for the default layer.
    layer_of_slot: HashMap<u16, Option<u64>>,
    /// Definition ref (`defref`) → definition container id.
    container_of_defref: HashMap<u32, u64>,
    /// Definition index → definition container id.
    container_of_def: Vec<u64>,
    font_ids: Vec<u64>,
    default_font: u64,
    /// Instance name by persistent id.
    instance_names: HashMap<u32, String>,
    /// Entity ids by persistent id, for scene references and anchors. A
    /// stream-container file can reuse a persistent id across definitions; scenes name
    /// the model's own entities, so the root container's entry wins.
    id_of_pid: HashMap<u32, u64>,
    /// The ids each container gave out, by its run, for the anchors of
    /// texts and dimensions.
    runs: HashMap<Option<usize>, RunIds>,
    /// The model's dictionaries, by owner.
    dicts: HashMap<crate::Owner, Vec<Held>>,
    /// The owners whose attribute record was read with an empty set.
    empty_sets: HashSet<crate::Owner>,
    /// Dictionary values of a type the archive container is not known to
    /// hold, left out.
    lost: Lost,
    /// What the nesting limit cut from each owner's dictionaries.
    cut: HashMap<crate::Owner, crate::Cut>,
    /// Relationships left out: an entity they name is not in their list.
    lost_relationships: usize,
    /// The first run of each definition, by the definition's map index
    /// (`run_index`).
    run_of_map: HashMap<usize, usize>,
    /// The first definition of each map index.
    def_of_map: HashMap<usize, usize>,
    /// The first run without a definition.
    root: Option<usize>,
    /// The annotations of each definition index.
    beside: Rc<Beside>,
    /// The first procedure of each definition.
    procedure_of_def: HashMap<usize, usize>,
    /// The first procedure of each definition map index.
    procedure_of_map: HashMap<usize, usize>,
    /// The runs that hold, among [`RunIds::entities`] and
    /// [`RunIds::vertices`], each persistent id that an anchor names
    /// ([`anchored`]). A model holds far more ids than it anchors.
    holders: HashMap<u32, Vec<usize>>,
    /// The first placement of each persistent id of a run, by the ref of
    /// the definition placed; a run's table is made when a path first
    /// goes through it.
    placements: RefCell<HashMap<usize, HashMap<u32, u32>>>,
    /// The runs by what they place, made when an anchor is first looked for
    /// below one.
    below: RefCell<Option<Below>>,
    /// The runs placed from the root (`live_runs`).
    live: HashSet<usize>,
    /// Each run's bounds with its placed children, once computed.
    bounds: HashMap<usize, Option<[[f64; 3]; 2]>>,
    /// Radial dimensions whose edge the container does not hold.
    lost_radial_dimensions: usize,
    /// Radial dimensions that name no edge (§10.12), whatever arc they
    /// hold: a form not observed in the archive container.
    lost_edgeless_radials: usize,
    /// Texts and dimensions with an anchor on where two edges meet whose
    /// second edge the file does not hold.
    lost_crossings: usize,
    /// The id of each hatch pattern of the model's features.
    hatch_ids: Vec<u64>,
    /// The hatch pattern of an instance, by its place in its run.
    instance_hatch: HashMap<crate::Owner, usize>,
    /// The face planes as read.
    planes: std::sync::Arc<Planes>,
    /// The key of each face by run ([`FaceKeys`]), empty where no value of a
    /// face was read.
    face_keys: Vec<Vec<u64>>,
    /// The edge uses read for the loops.
    loops: LoopsNow,
    /// The arc values as read.
    arcs: std::sync::Arc<Arcs>,
    /// The values of faces, texts and containers as read.
    as_read: std::sync::Arc<AsRead>,
    /// [`container_prints`], empty where no container's values were read.
    container_prints: Vec<u64>,
    /// The row has [`FACE_BITS`].
    writes_face_bits: bool,
    /// The target row stores every container's flags.
    stores_flags: bool,
    /// The constants of entities as read.
    constants: EntityConstants<'m>,
    /// The records the file read lacks.
    absent: std::sync::Arc<Absent>,
}

impl Tables<'_> {
    /// The attribute record of an owner (§16.8): its dictionaries, and
    /// `more` (the texture placements of a face or an edge); none when there
    /// is nothing.
    fn attributes(&mut self, owner: crate::Owner, more: Vec<Record>) -> Option<Record> {
        let dicts = self.dicts.get(&owner).cloned().unwrap_or_default();
        // The model's own are written in two parts and counted once, where
        // they are taken apart.
        if owner != crate::Owner::Model {
            self.count_cut(owner);
        }
        if dicts.is_empty() && more.is_empty() {
            // An owner read with a record that holds nothing keeps it (§16.8).
            let empty = || Record::kids(0x05DD, vec![Record::empty(0x36B1)]);
            return self.empty_sets.contains(&owner).then(empty);
        }
        let mut set: Vec<Record> = dicts
            .iter()
            .map(|d| dictionary_record(d, &mut self.lost))
            .collect();
        set.extend(more);
        Some(attribute_record(set))
    }

    /// Count the dictionaries the nesting limit leaves out of `owner`'s.
    fn count_cut(&mut self, owner: crate::Owner) {
        self.lost.deep += self.cut.get(&owner).map_or(0, |c| c.dictionaries);
    }

    fn note(&mut self, pid: u32, id: u64, run: Option<usize>, is_root: bool) {
        if pid == 0 {
            return;
        }
        let own = self.runs.entry(run).or_default();
        own.entities.entry(pid).or_insert_with(|| {
            if let Some(held) = self.holders.get_mut(&pid) {
                held.extend(run);
            }
            id
        });
        if is_root {
            self.id_of_pid.insert(pid, id);
        } else {
            self.id_of_pid.entry(pid).or_insert(id);
        }
    }
}

/// The persistent ids that the anchors of texts and dimensions name, the
/// only ones [`locate`] is asked for, each still held by no run.
fn anchored(model: &RawModel) -> HashMap<u32, Vec<usize>> {
    let texts = model.texts.iter().map(|x| &x.anchor);
    let ends = model.dimensions.iter().flat_map(|d| [&d.start, &d.end]);
    texts
        .chain(ends)
        .flat_map(|a| [a.entity, a.second])
        .flatten()
        .map(|pid| (pid, Vec::new()))
        .collect()
}

/// Everything an entity container (§16.4) produces.
#[allow(clippy::too_many_arguments)]
fn container(
    run: &GeometryRun,
    ri: Option<usize>,
    model: &RawModel,
    t: &mut Tables,
    ids: &mut Ids,
    seed: &mut u64,
    is_root: bool,
    root_attrs: Option<Record>,
    container_id: u64,
) -> Record {
    let m = &run.mesh;
    let holder: Holder = if is_root {
        Some(None)
    } else {
        let own = run.def_index.and_then(|d| t.def_of_map.get(&d).copied());
        own.map(Some)
    };
    // `ri` is the run's place in the model, which its dictionaries are
    // keyed by; a definition without a run has none.
    let mut kids = Vec::new();
    if is_root {
        // The model's own container has no id of its own (§16.4).
        let mut base = Vec::new();
        if let Some(a) = root_attrs {
            base.push(a);
        }
        kids.push(Record::kids(
            0x07D0,
            vec![
                Record::kids(0x05DC, base),
                Record::u8(0x07D3, table_flags("constant 0x01f6/0x1388/0x07d0/0x07d3")),
            ],
        ));
    } else {
        kids.push(drawing(
            container_id,
            None,
            None,
            table_flags("constant 0x157c/0x1388/0x07d0/0x07d3"),
            root_attrs,
        ));
    }

    // Vertices keep their ids: anchors name them.
    let vids: Vec<u64> = (0..m.vertices.len())
        .map(|i| {
            let pid = m.vertex_pids.get(i).copied().unwrap_or(0);
            let id = ids.keep(pid);
            if pid != 0 {
                let own = t.runs.entry(ri).or_default();
                own.vertices.entry(pid).or_insert_with(|| {
                    if let Some(held) = t.holders.get_mut(&pid) {
                        held.extend(ri);
                    }
                    id
                });
            }
            id
        })
        .collect();
    let vertices: Vec<Record> = m
        .vertices
        .iter()
        .zip(&vids)
        .enumerate()
        .map(|(i, (_, &id))| {
            let attrs = ri.and_then(|r| t.attributes(crate::Owner::Vertex(r, i), Vec::new()));
            Record::kids(
                0x09C4,
                vec![
                    entity_with(id, attrs),
                    Record::f64s_of(0x09C5, &m.inches_of(i, inch_v)),
                ],
            )
        })
        .collect();
    if !vertices.is_empty() {
        kids.push(Record::kids(0x1389, vertices));
    }

    // Edges get their ids first (curves name their first/last member).
    let eids: Vec<u64> = m.edges.iter().map(|e| ids.keep(e.pid)).collect();
    for (e, &id) in m.edges.iter().zip(&eids) {
        t.note(e.pid, id, ri, is_root);
    }
    let cids: Vec<u64> = run.curves.iter().map(|c| ids.keep(c.pid)).collect();
    // A dimension can anchor on a curve (an arc's center).
    for (c, &id) in run.curves.iter().zip(&cids) {
        t.note(c.pid, id, ri, is_root);
    }
    // Member edges per curve: a curve record names its first and last
    // edge (§16.4), which SketchUp checks — a curve whose ends do not
    // match is dropped on load.
    let mut member_idx: Vec<Vec<usize>> = vec![Vec::new(); run.curves.len()];
    for (i, e) in m.edges.iter().enumerate() {
        if let Some(c) = e.curve {
            if let Some(list) = member_idx.get_mut(c as usize) {
                list.push(i);
            }
        }
    }
    // The ends a 2021+ file named (C6), as read while the curve has the
    // members read. After an edit of them, and for the pointers of a
    // release before 4, where the getter takes them and they can be ends.
    let stored = model.carried.entity_order();
    let arc_values = t.arcs.clone();
    let mut curve_record = |i: usize, c: &crate::Curve| {
        let list = &member_idx[i];
        // Else the ends `CurveRef::edges` starts from, so that the file
        // reads in the order the model does.
        let named = ri.and_then(|r| {
            let ends = stored.curve_first_ends(r, i, &m.edges)?;
            if stored.as_read(r, i, list.len()) {
                return Some((ends[0], ends[1]));
            }
            crate::views_mesh::kept_ends(list, c.arc.as_ref(), m, ends)
        });
        let ends = named
            .or_else(|| crate::views_mesh::computed_ends(list, c.arc.as_ref(), m))
            .map_or((0, 0), |(first, last)| (eids[first], eids[last]));
        let attrs = ri.and_then(|r| t.attributes(crate::Owner::Curve(r, i), Vec::new()));
        let byte = t.constants.bytes(holder, EntityKind::Curve, 0x4A3A, i);
        Record::kids(
            0x4A38,
            vec![
                entity_with(cids[i], attrs),
                Record::u32(
                    0x4A39,
                    if list.is_empty() {
                        c.members
                    } else {
                        list.len() as u32
                    },
                ),
                Record::leaf(0x4A3A, byte),
                Record::narrow(0x4A3B, ends.0),
                Record::narrow(0x4A3C, ends.1),
            ],
        )
    };
    let plain: Vec<Record> = run
        .curves
        .iter()
        .enumerate()
        .filter(|(_, c)| c.arc.is_none())
        .map(|(i, c)| curve_record(i, c))
        .collect();
    if !plain.is_empty() {
        kids.push(Record::kids(0x1396, plain));
    }
    let arcs: Vec<Record> = run
        .curves
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.arc.as_ref().map(|a| (i, c, a)))
        .map(|(i, c, a)| {
            let center = a.center_in();
            let x = a.x_axis_in();
            let y = a.y_axis_in();
            let n = a.normal;
            let offset = arc_values
                .offset(c.pid, a)
                .unwrap_or(-(n[0] * center[0] + n[1] * center[1] + n[2] * center[2]));
            let mut frame = Vec::with_capacity(16);
            frame.extend(center);
            frame.extend(n);
            frame.push(offset);
            frame.extend(x);
            frame.extend(y);
            frame.push(a.radius_in());
            frame.push(a.start_rad);
            frame.push(arc_values.stored_end(c.pid, a));
            Record::kids(
                0x4C2C,
                vec![curve_record(i, c), Record::f64s_of(0x4C2D, &frame)],
            )
        })
        .collect();
    if !arcs.is_empty() {
        kids.push(Record::kids(0x1397, arcs));
    }

    // Edges.
    let mut edge_of_ends: HashMap<(u32, u32), usize> = HashMap::new();
    for (i, e) in m.edges.iter().enumerate() {
        edge_of_ends
            .entry((e.v0.min(e.v1), e.v0.max(e.v1)))
            .or_insert(i);
    }
    let edges: Vec<Record> = m
        .edges
        .iter()
        .zip(&eids)
        .enumerate()
        .map(|(k, (e, &id))| {
            let mut flags = shadow_flags(e.casts_shadows, e.receives_shadows);
            if e.hidden {
                flags |= 0x01;
            }
            if e.soft {
                flags |= 0x08;
            }
            if e.smooth {
                flags |= 0x10;
            }
            flags |= t.constants.bits(holder, EntityKind::Edge, k) & !EDGE_BITS;
            let attrs = ri.and_then(|r| {
                let owner = crate::Owner::Edge(r, k);
                let held = model.edge_textures.get(&owner);
                let held = held.map_or(&[][..], Vec::as_slice);
                t.attributes(owner, placement_records(held, Vec::new()))
            });
            let mut k = vec![
                drawing(
                    id,
                    e.material.and_then(|m| t.material_of_slot.get(&m).copied()),
                    t.layer_of_slot.get(&e.layer).copied().flatten(),
                    flags,
                    attrs,
                ),
                Record::narrow(0x0BB9, vids[e.v0 as usize]),
                Record::narrow(0x0BBA, vids[e.v1 as usize]),
            ];
            if let Some(c) = e.curve {
                if let Some(&cid) = cids.get(c as usize) {
                    k.push(Record::narrow(0x0BBB, cid));
                }
            }
            Record::kids(0x0BB8, k)
        })
        .collect();
    if !edges.is_empty() {
        kids.push(Record::kids(0x138A, edges));
    }

    // Faces.
    let mut faces = Vec::with_capacity(m.faces.len());
    let mut fids = Vec::with_capacity(m.faces.len());
    for (k, f) in m.faces.iter().enumerate() {
        let id = ids.keep(f.pid);
        t.note(f.pid, id, ri, is_root);
        fids.push(id);
        let head = (f.textures.first())
            .map(|_| t.constants.bytes(holder, EntityKind::Face, 0x36B0, k))
            .unwrap_or_default();
        faces.push(face_record(
            f,
            id,
            m,
            &edge_of_ends,
            &eids,
            t,
            ri.map(|r| crate::Owner::Face(r, k)),
            head,
        ));
    }
    if !faces.is_empty() {
        kids.push(Record::kids(0x138B, faces));
    }

    // Instances: components, groups, images.
    let mut instance = |pid: u32,
                        defref: u32,
                        transform: &[f64; 13],
                        material: u16,
                        hidden: bool,
                        layer: u16,
                        owner: Option<crate::Owner>,
                        own: Option<(bool, bool, bool, &str)>,
                        name: Option<&str>,
                        unnamed: u8,
                        ids: &mut Ids,
                        t: &mut Tables|
     -> (u64, Record) {
        let id = ids.keep(pid);
        t.note(pid, id, ri, is_root);
        if pid != 0 {
            let own = t.runs.entry(ri).or_default();
            own.instances.entry(pid).or_insert(id);
        }
        // A placed image receives shadows and casts none (§16.4, as
        // the 2017 drawbase of §5.2).
        let mut flags = match own {
            Some((casts, receives, locked, _)) => {
                (casts as u8) << 1 | (receives as u8) << 2 | (locked as u8) << 5
            }
            None => 0x04,
        };
        if hidden {
            flags |= 0x01;
        }
        flags |= unnamed & !INSTANCE_BITS;
        let def_id = t.container_of_defref.get(&defref).copied().unwrap_or(0);
        let attrs = owner.and_then(|o| t.attributes(o, Vec::new()));
        let rec = Record::kids(
            0x1964,
            vec![
                drawing(
                    id,
                    t.material_of_slot.get(&material).copied(),
                    t.layer_of_slot.get(&layer).copied().flatten(),
                    flags,
                    attrs,
                ),
                Record::string(
                    0x1965,
                    name.or_else(|| t.instance_names.get(&pid).map(String::as_str))
                        .unwrap_or(""),
                ),
                Record::f64s_of(0x1966, transform),
                Record::narrow(0x1967, def_id),
                Record::leaf(
                    0x1968,
                    own.and_then(|(_, _, _, g)| guid_bytes(g))
                        .unwrap_or_else(|| random_guid(seed))
                        .to_vec(),
                ),
            ]
            .into_iter()
            .chain(
                owner
                    .and_then(|o| t.instance_hatch.get(&o))
                    .and_then(|&h| t.hatch_ids.get(h))
                    .map(|&id| Record::narrow(0x1969, id)),
            )
            .collect(),
        );
        (id, rec)
    };
    let mut components = Vec::new();
    let mut groups = Vec::new();
    let mut comp_ids = Vec::new();
    let mut group_ids = Vec::new();
    // This container's own ids by persistent id: a 2017 file can reuse a
    // persistent id in another definition, and relationships name
    // entities of their own list.
    let mut local: HashMap<u32, u64> = HashMap::new();
    for (k, p) in run.placed.iter().enumerate() {
        let owner = ri.map(|r| crate::Owner::Instance(r, k));
        let own = Some((
            p.casts_shadows,
            p.receives_shadows,
            p.locked,
            p.guid.as_str(),
        ));
        let unnamed = t.constants.bits(holder, EntityKind::Instance, k);
        let (id, rec) = instance(
            p.pid,
            p.defref,
            &p.transform,
            p.material,
            p.hidden,
            p.layer,
            owner,
            own,
            None,
            unnamed,
            ids,
            t,
        );
        local.entry(p.pid).or_insert(id);
        if p.is_group {
            group_ids.push((Listed::Instance(k), id));
            groups.push(Record::kids(0x1D4C, vec![rec]));
        } else {
            comp_ids.push((Listed::Instance(k), id));
            components.push(rec);
        }
    }
    let mut image_ids = Vec::new();
    let images: Vec<Record> = run
        .images
        .iter()
        .enumerate()
        .map(|(i, im)| {
            let owner = ri.map(|r| crate::Owner::Image(r, image_ids.len()));
            let own = ri.map_or(crate::ImageOwn::NONE, |r| model.image_own_or_none(r, i));
            let unnamed = t.constants.bits(holder, EntityKind::Image, i);
            let (id, rec) = instance(
                im.pid,
                im.defref,
                &im.transform,
                own.material,
                im.hidden,
                im.layer,
                owner,
                Some((
                    im.casts_shadows,
                    im.receives_shadows,
                    own.locked,
                    own.guid.as_str(),
                )),
                Some(own.name.as_str()),
                unnamed,
                ids,
                t,
            );
            image_ids.push(id);
            local.entry(im.pid).or_insert(id);
            Record::kids(0x1F40, vec![rec])
        })
        .collect();
    if !components.is_empty() {
        kids.push(Record::kids(0x138C, components));
    }
    if !groups.is_empty() {
        kids.push(Record::kids(0x138D, groups));
    }
    if !images.is_empty() {
        kids.push(Record::kids(0x1390, images));
    }

    // Annotations belong to the container whose definition index they
    // carry; a definition without a geometry run has none (its stand-in
    // run carries `None`, which names the model).
    let beside = Rc::clone(&t.beside);
    let listed = is_root || run.def_index.is_some();
    let here = |of: fn(&Beside, Option<usize>) -> &[usize]| -> &[usize] {
        if listed {
            of(&beside, run.def_index)
        } else {
            &[]
        }
    };

    // Guide lines and points.
    let mut guide_ids = Vec::new();
    let guides: Vec<Record> = here(Beside::guides)
        .iter()
        .enumerate()
        .map(|(k, &gi)| {
            let g = &model.guides[gi];
            let unnamed = t.constants.bits(holder, EntityKind::Guide, k);
            let id = ids.keep(g.pid);
            t.note(g.pid, id, ri, is_root);
            guide_ids.push((Listed::Guide(gi), id));
            local.entry(g.pid).or_insert(id);
            let mut v = g.point_in().to_vec();
            v.extend(g.direction);
            v.extend(g.bounds);
            Record::kids(
                0x4269,
                vec![
                    Record::kids(
                        0x4268,
                        vec![drawn(
                            id,
                            g.layer,
                            g.material,
                            g.hidden,
                            (g.casts_shadows, g.receives_shadows),
                            unnamed,
                            Some(crate::Owner::Guide(gi)),
                            t,
                        )],
                    ),
                    Record::f64s_of(0x426A, &v),
                    Record::u16(0x426B, g.stipple),
                ],
            )
        })
        .collect();
    if !guides.is_empty() {
        kids.push(Record::kids(0x1391, guides));
    }
    let mut point_ids = Vec::new();
    let points: Vec<Record> = run
        .guide_points
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let id = ids.keep(p.pid);
            t.note(p.pid, id, ri, is_root);
            point_ids.push(id);
            let unnamed = t.constants.bits(holder, EntityKind::GuidePoint, k);
            Record::kids(
                0x426C,
                vec![
                    Record::kids(
                        0x4268,
                        vec![drawn(
                            id,
                            p.layer,
                            p.material,
                            p.hidden,
                            (p.casts_shadows, p.receives_shadows),
                            unnamed,
                            ri.map(|r| crate::Owner::GuidePoint(r, k)),
                            t,
                        )],
                    ),
                    Record::f64s_of(0x426D, &p.point_in()),
                    Record::f64s_of(0x426E, &p.anchor_in()),
                    Record::u8(0x426F, p.flag),
                ],
            )
        })
        .collect();
    if !points.is_empty() {
        kids.push(Record::kids(0x1392, points));
    }

    // 3D polylines (§16.4 `0x1395`), between the guide points and the
    // section planes as SketchUp lists them.
    let mut polyline_ids = Vec::new();
    let polylines: Vec<Record> = run
        .polylines
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let id = ids.keep(p.pid);
            t.note(p.pid, id, ri, is_root);
            polyline_ids.push(id);
            let unnamed = t.constants.bits(holder, EntityKind::Polyline, k);
            let points = p.points_in().concat();
            Record::kids(
                0x4844,
                vec![
                    drawn(
                        id,
                        p.layer,
                        p.material,
                        p.hidden,
                        (p.casts_shadows, p.receives_shadows),
                        unnamed,
                        ri.map(|r| crate::Owner::Polyline(r, k)),
                        t,
                    ),
                    Record::f64s_of(0x4845, &points),
                ],
            )
        })
        .collect();
    if !polylines.is_empty() {
        kids.push(Record::kids(0x1395, polylines));
    }

    // Section planes.
    let mut section_ids = Vec::new();
    let sections: Vec<Record> = run
        .sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let id = ids.keep(s.pid);
            t.note(s.pid, id, ri, is_root);
            section_ids.push(id);
            let unnamed = t.constants.bits(holder, EntityKind::SectionPlane, i);
            let (name, symbol) = model.section_labels(s, i);
            Record::kids(
                0x445C,
                vec![
                    drawn(
                        id,
                        s.layer,
                        s.material,
                        s.hidden,
                        (s.casts_shadows, s.receives_shadows),
                        unnamed,
                        ri.map(|r| crate::Owner::SectionPlane(r, i)),
                        t,
                    ),
                    Record::f64s_of(0x445D, &s.plane),
                    Record::string(0x445E, &name),
                    Record::string(0x445F, &symbol),
                ]
                .into_iter()
                .chain(
                    s.hatch
                        .and_then(|h| t.hatch_ids.get(h))
                        .map(|&id| Record::narrow(0x4460, id)),
                )
                .collect(),
            )
        })
        .collect();
    if !sections.is_empty() {
        kids.push(Record::kids(0x1393, sections));
    }

    // Texts and dimensions of this container.
    let mut text_ids = Vec::new();
    let mut dim_ids = Vec::new();
    let mut radial_ids = Vec::new();
    {
        let texts: Vec<Record> = here(Beside::texts)
            .iter()
            .enumerate()
            .filter_map(|(k, &xi)| {
                let x = &model.texts[xi];
                if !crossing_held(&x.anchor, t, model, ri) {
                    t.lost_crossings += 1;
                    return None;
                }
                let id = ids.keep(x.pid);
                t.note(x.pid, id, ri, is_root);
                text_ids.push((Listed::Text(xi), id));
                local.entry(x.pid).or_insert(id);
                Some(text_record(x, id, (xi, holder, k), t, model, ri))
            })
            .collect();
        if !texts.is_empty() {
            kids.push(Record::kids(0x1398, texts));
        }
        let dims: Vec<Record> = here(Beside::dimensions)
            .iter()
            .enumerate()
            .filter_map(|(k, &di)| {
                let d = &model.dimensions[di];
                let held = |a| crossing_held(a, t, model, ri);
                if !(held(&d.start) && held(&d.end)) {
                    t.lost_crossings += 1;
                    return None;
                }
                let id = ids.keep(d.pid);
                t.note(d.pid, id, ri, is_root);
                dim_ids.push((Listed::Dimension(di), id));
                local.entry(d.pid).or_insert(id);
                Some(dimension_record(d, id, (di, holder, k), t, model, ri))
            })
            .collect();
        if !dims.is_empty() {
            kids.push(Record::kids(0x1399, dims));
        }
        // Radial dimensions, each naming an edge of this container.
        let edge_id: HashMap<u32, u64> = m
            .edges
            .iter()
            .map(|e| e.pid)
            .zip(eids.iter().copied())
            .collect();
        let radials: Vec<Record> = here(Beside::radials)
            .iter()
            .enumerate()
            .filter_map(|(k, &di)| {
                let d = &model.radial_dimensions[di];
                let Some(&edge) = d.edge.and_then(|p| edge_id.get(&p)) else {
                    if d.edge.is_none() && d.arc.is_some() {
                        t.lost_edgeless_radials += 1;
                    } else {
                        t.lost_radial_dimensions += 1;
                    }
                    return None;
                };
                let id = ids.keep(d.pid);
                t.note(d.pid, id, ri, is_root);
                radial_ids.push((Listed::Radial(di), id));
                local.entry(d.pid).or_insert(id);
                Some(radial_dimension_record(d, id, (di, holder, k), edge, t))
            })
            .collect();
        if !radials.is_empty() {
            kids.push(Record::kids(0x139A, radials));
        }
    }

    // Snaps (§16.19), of the container that holds them.
    let mut snap_ids = Vec::new();
    {
        let here = run.def_index.and_then(|d| t.def_of_map.get(&d).copied());
        let listed = if is_root || here.is_some() {
            beside.snaps(here.filter(|_| !is_root))
        } else {
            &[]
        };
        let snaps: Vec<Record> = listed
            .iter()
            .enumerate()
            .map(|(k, &si)| {
                let sn = &model.features.snaps[si];
                let id = ids.keep(sn.pid);
                t.note(sn.pid, id, ri, is_root);
                snap_ids.push((Listed::Snap(si), id));
                let flags = t.constants.bytes(holder, EntityKind::Snap, FLAGS, k);
                Record::kids(
                    0x7530,
                    vec![
                        Record::kids(
                            0x07D0,
                            vec![entity_with(id, None), Record::leaf(FLAGS, flags)],
                        ),
                        Record::f64s_of(0x7531, &sn.position_in()),
                        Record::f64s_of(0x7532, &sn.normal),
                        Record::f64s_of(0x7533, &sn.third_axis),
                        Record::f64s_of(0x7534, &sn.x_axis),
                        Record::u32(0x7535, sn.kind),
                    ],
                )
            })
            .collect();
        if !snaps.is_empty() {
            kids.push(Record::kids(0x139D, snaps));
        }
    }

    let place = holder.map(|h| h.map_or(EntityContainer::Model, EntityContainer::Definition));
    if !place.is_some_and(|c| t.absent.lacks_marker(c)) {
        kids.push(Record::leaf(
            0x139E,
            constants::archive_bytes("constant 0x1388/0x139e"),
        ));
    }
    // Kind by kind, then in the order the file listed them (C5).
    let each = |ids: &[u64], kind: fn(usize) -> Listed| -> Vec<(Listed, u64)> {
        ids.iter()
            .enumerate()
            .map(|(k, &id)| (kind(k), id))
            .collect()
    };
    let mut order: Vec<(Listed, u64)> = each(&eids, Listed::Edge);
    order.extend(each(&fids, Listed::Face));
    order.extend(comp_ids);
    order.extend(group_ids);
    order.extend(each(&image_ids, Listed::Image));
    order.extend(guide_ids);
    order.extend(each(&point_ids, Listed::GuidePoint));
    order.extend(each(&polyline_ids, Listed::Polyline));
    order.extend(each(&section_ids, Listed::Section));
    order.extend(text_ids);
    order.extend(dim_ids);
    order.extend(radial_ids);
    order.extend(snap_ids);
    let (order, _) = crate::entity_order::arrange(order, model.carried.entity_order().list(ri));
    // An empty container lists no entities and holds no `0x138e`.
    if !order.is_empty() {
        kids.push(Record::id_list(0x138E, &order));
    }
    if let Some(active) = run.active_section {
        if let Some(&id) = t.id_of_pid.get(&active) {
            if section_ids.contains(&id) {
                kids.push(Record::narrow(0x1394, id));
            }
        }
    }
    // Relationships (§16.4): pairs of ids of this container's entities.
    for (e, &id) in m.edges.iter().zip(&eids) {
        local.entry(e.pid).or_insert(id);
    }
    for (f, &id) in m.faces.iter().zip(&fids) {
        local.entry(f.pid).or_insert(id);
    }
    for (s, &id) in run.sections.iter().zip(&section_ids) {
        local.entry(s.pid).or_insert(id);
    }
    for (c, &id) in run.curves.iter().zip(&cids) {
        local.entry(c.pid).or_insert(id);
    }
    for (p, &id) in run.guide_points.iter().zip(&point_ids) {
        local.entry(p.pid).or_insert(id);
    }
    for (p, &id) in run.polylines.iter().zip(&polyline_ids) {
        local.entry(p.pid).or_insert(id);
    }
    // A vertex only where nothing else has its id.
    for (&pid, &id) in m.vertex_pids.iter().zip(&vids) {
        local.entry(pid).or_insert(id);
    }
    let relationships: Vec<Record> = run
        .relationships
        .iter()
        .filter_map(|[a, b]| {
            let (a, b) = (local.get(a)?, local.get(b)?);
            Some(Record::kids(
                0x639C,
                vec![Record::narrow(0x639D, *a), Record::narrow(0x639E, *b)],
            ))
        })
        .collect();
    t.lost_relationships += run.relationships.len() - relationships.len();
    kids.push(Record::kids(
        0x139B,
        vec![Record::kids(
            0x639F,
            vec![if relationships.is_empty() {
                Record::empty(0x63A0)
            } else {
                Record::kids(0x63A0, relationships)
            }],
        )],
    ));
    // Bit 0 of the flags: the container is in the model — the root, or a
    // definition placed from it through placements — and holds entities.
    // SketchUp caches the bounds of exactly those (§16.4). The other bits
    // record history and are kept as the model carries them.
    // A container as read keeps its flags and box, or the lack of either. A
    // row that stores flags works them out for one read without them, and
    // keeps the box it was read with where the flag says it has one.
    let live = !order.is_empty() && (is_root || ri.is_some_and(|r| t.live.contains(&r)));
    let held = (ri.and_then(|r| t.container_prints.get(r))).and_then(|&p| t.as_read.container(p));
    let read = held.filter(|_| run.container_flags.is_some() || !t.stores_flags);
    let (flags, bounds) = match read {
        Some(bounds) => (run.container_flags, bounds),
        None => {
            let bounds = match ri {
                Some(r) if live => held.flatten().or_else(|| {
                    run_bounds(model, r, &t.run_of_map, &t.beside, &mut t.bounds, 0)
                        .map(|[lo, hi]| [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]])
                }),
                _ => None,
            };
            (
                Some((run.container_flags.unwrap_or(0) & !1) | live as u8),
                bounds,
            )
        }
    };
    if let Some(flags) = flags {
        kids.push(Record::u8(0x139F, flags));
    }
    // A box read at another length than six f64 values goes back as read
    // while the container is (R19.6).
    let odd = read
        .and(ri.and_then(|r| t.container_prints.get(r)))
        .and_then(|&p| t.as_read.odd_box(p));
    if let Some(odd) = odd {
        // Containers that hold the same share the box; the caller finds the
        // limit passed.
        let odd = if t.repeats.charge(1, odd.len()).is_ok() {
            odd
        } else {
            &[]
        };
        kids.push(Record::leaf(0x13A0, odd.to_vec()));
    } else if let Some(bounds) = bounds {
        kids.push(Record::f64s_of(0x13A0, &bounds));
    }
    // The result of the procedure that made this definition (§16.19).
    let procedure = (run.def_index.filter(|_| !is_root))
        .and_then(|m| t.procedure_of_map.get(&m))
        .map(|&i| &model.features.procedures[i]);
    if let Some(p) = procedure.filter(|p| !p.results.is_empty()) {
        let mut comps = Vec::new();
        let mut groups = Vec::new();
        let mut result_ids = Vec::new();
        let mut placements = Vec::new();
        for (k, r) in p.results.iter().enumerate() {
            // Their values count on from the container's own placements.
            let place = run.placed.len() + k;
            let unnamed = t.constants.bits(holder, EntityKind::Instance, place);
            let defref = defref_of(model, r.definition).unwrap_or(0);
            let (id, rec) = instance(
                r.pid,
                defref,
                &r.transform,
                r.material,
                r.hidden,
                r.layer,
                None,
                Some((
                    r.casts_shadows,
                    r.receives_shadows,
                    r.locked,
                    r.guid.as_str(),
                )),
                None,
                unnamed,
                ids,
                t,
            );
            result_ids.push(id);
            placements.push((defref, r.transform));
            if r.is_group {
                groups.push(Record::kids(0x1D4C, vec![rec]));
            } else {
                comps.push(rec);
            }
        }
        let mut inner = vec![Record::kids(
            0x07D0,
            vec![Record::u8(
                0x07D3,
                table_flags("constant 0x13ec/0x1388/0x07d0/0x07d3"),
            )],
        )];
        if !comps.is_empty() {
            inner.push(Record::kids(0x138C, comps));
        }
        if !groups.is_empty() {
            inner.push(Record::kids(0x138D, groups));
        }
        let lacking = |i| t.absent.lacks_marker(EntityContainer::Result(i));
        if !holder.flatten().is_some_and(lacking) {
            inner.push(Record::leaf(
                0x139E,
                constants::archive_bytes("constant 0x1388/0x139e"),
            ));
        }
        inner.push(Record::id_list(0x138E, &result_ids));
        inner.push(Record::kids(
            0x139B,
            vec![Record::kids(0x639F, vec![Record::empty(0x63A0)])],
        ));
        inner.push(Record::leaf(
            0x139F,
            constants::archive_bytes("constant 0x13ec/0x1388/0x139f"),
        ));
        if let Some([lo, hi]) = add_placements(
            model,
            None,
            &placements,
            &t.run_of_map,
            &t.beside,
            &mut t.bounds,
            0,
        ) {
            inner.push(Record::f64s_of(
                0x13A0,
                &[lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]],
            ));
        }
        kids.push(Record::kids(
            0x13A4,
            vec![Record::kids(0x13EC, vec![Record::kids(0x1388, inner)])],
        ));
    }
    Record::kids(0x1388, kids)
}

/// The reference a placement of definition `index` names it by.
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
fn defref_of(model: &RawModel, index: usize) -> Option<u32> {
    model
        .definitions
        .get(index)?
        .map_index
        .and_then(|m| u32::try_from(m).ok())
        .or_else(|| {
            model
                .definition_links
                .iter()
                .find(|l| l.1 == index)
                .map(|l| l.0)
        })
}

/// The first run and the first definition of each map index. Both
/// skip a run without a definition and a definition without a map index.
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
pub(crate) fn map_indexes(model: &RawModel) -> (HashMap<usize, usize>, HashMap<usize, usize>) {
    let mut runs = HashMap::new();
    for (i, r) in model.geometry.iter().enumerate() {
        if let Some(d) = r.def_index {
            runs.entry(d).or_insert(i);
        }
    }
    let mut defs = HashMap::new();
    for (i, d) in model.definitions.iter().enumerate() {
        if let Some(m) = d.map_index {
            defs.entry(m).or_insert(i);
        }
    }
    (runs, defs)
}

/// The first procedure of each definition.
fn procedures_of_definitions(model: &RawModel) -> HashMap<usize, usize> {
    let mut first = HashMap::new();
    for (i, p) in model.features.procedures.iter().enumerate() {
        first.entry(p.definition).or_insert(i);
    }
    first
}

/// The first procedure of each definition map index.
fn procedures_of_maps(model: &RawModel) -> HashMap<usize, usize> {
    let mut first = HashMap::new();
    for (i, p) in model.features.procedures.iter().enumerate() {
        let map = model
            .definitions
            .get(p.definition)
            .and_then(|d| d.map_index);
        if let Some(m) = map {
            first.entry(m).or_insert(i);
        }
    }
    first
}

/// The run a placement's definition ref names.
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
fn run_of_ref(model: &RawModel, run_of_map: &HashMap<usize, usize>, defref: u32) -> Option<usize> {
    let i = model
        .definition_links
        .binary_search_by_key(&defref, |l| l.0)
        .ok()?;
    let link = model.definition_links.get(i)?;
    let map_index = model.definitions.get(link.1)?.map_index?;
    run_of_map.get(&map_index).copied()
}

/// The runs of the definitions placed from the root, directly or
/// through other placements (§16.4 `0x139f` bit 0).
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
fn live_runs(model: &RawModel, run_of_map: &HashMap<usize, usize>) -> HashSet<usize> {
    let mut live = HashSet::new();
    let mut stack: Vec<usize> = model
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .into_iter()
        .collect();
    let mut procedures: HashMap<usize, Vec<&crate::Procedure>> = HashMap::new();
    for p in &model.features.procedures {
        let map = model
            .definitions
            .get(p.definition)
            .and_then(|d| d.map_index);
        if let Some(m) = map {
            procedures.entry(m).or_default().push(p);
        }
    }
    while let Some(ri) = stack.pop() {
        let Some(run) = model.geometry.get(ri) else {
            continue;
        };
        // The placements in the wrapper of a procedure's result count.
        let results = (run.def_index.and_then(|m| procedures.get(&m)))
            .into_iter()
            .flatten()
            .flat_map(|p| p.results.iter())
            .filter_map(|r| defref_of(model, r.definition));
        let refs = run
            .placed
            .iter()
            .map(|p| p.defref)
            .chain(run.images.iter().map(|i| i.defref))
            .chain(results);
        for r in refs.filter_map(|d| run_of_ref(model, run_of_map, d)) {
            if live.insert(r) {
                stack.push(r);
            }
        }
    }
    live
}

/// A run's bounds with its placed children (§16.4 `0x13a0`): its own
/// (`bounds_in`) and, for each placed instance, group or image, the
/// eight corners of the placed definition's bounds under the placement
/// transform. Memoized by run; a cycle or a depth past 64 counts nothing.
fn run_bounds(
    model: &RawModel,
    ri: usize,
    run_of_map: &HashMap<usize, usize>,
    beside: &Beside,
    cache: &mut HashMap<usize, Option<[[f64; 3]; 2]>>,
    depth: usize,
) -> Option<[[f64; 3]; 2]> {
    if let Some(b) = cache.get(&ri) {
        return *b;
    }
    if depth > 64 {
        return None;
    }
    cache.insert(ri, None);
    let run = &model.geometry[ri];
    let b = bounds_in(run, model, beside);
    let placements: Vec<(u32, [f64; 13])> = run
        .placed
        .iter()
        .map(|p| (p.defref, p.transform))
        .chain(run.images.iter().map(|i| (i.defref, i.transform)))
        .collect();
    let b = add_placements(model, b, &placements, run_of_map, beside, cache, depth);
    cache.insert(ri, b);
    b
}

/// `b` grown by the eight corners of each placed definition's bounds
/// under its placement transform.
fn add_placements(
    model: &RawModel,
    mut b: Option<[[f64; 3]; 2]>,
    placements: &[(u32, [f64; 13])],
    run_of_map: &HashMap<usize, usize>,
    beside: &Beside,
    cache: &mut HashMap<usize, Option<[[f64; 3]; 2]>>,
    depth: usize,
) -> Option<[[f64; 3]; 2]> {
    for &(defref, t) in placements {
        let Some(child) = run_of_ref(model, run_of_map, defref)
            .and_then(|c| run_bounds(model, c, run_of_map, beside, cache, depth + 1))
        else {
            continue;
        };
        for corner in 0..8 {
            let p = [0, 1, 2].map(|k| child[(corner >> k) & 1][k]);
            let w = if t[12] == 0.0 { 1.0 } else { t[12] };
            let q = [0, 1, 2].map(|r| {
                (t[3 * r] * p[0] + t[3 * r + 1] * p[1] + t[3 * r + 2] * p[2] + t[9 + r]) / w
            });
            b = Some(match b {
                None => [q, q],
                Some([lo, hi]) => [
                    std::array::from_fn(|k| lo[k].min(q[k])),
                    std::array::from_fn(|k| hi[k].max(q[k])),
                ],
            });
        }
    }
    b
}

/// How many images of `model` an archive names as JPEGs because their first
/// bytes tell no format. A material that holds a quality is one.
fn unknown_images(model: &RawModel, carried: &crate::Carried) -> usize {
    let materials = (model.materials.iter().enumerate()).filter_map(|(k, m)| match m {
        Material::Textured {
            image_bytes,
            jpeg_quality: None,
            ..
        } if carried.shared_quality(k).is_none() => image_bytes.as_deref(),
        _ => None,
    });
    let previews = (model.definitions.iter()).filter_map(|d| d.thumbnail.as_deref());
    let marks = (model.styles.iter().flat_map(|s| &s.watermarks)).chain(&model.watermarks);
    let marks: HashSet<&[u8]> = marks.filter_map(|w| w.image_bytes.as_deref()).collect();
    let photos = (model.scenes.iter()).filter_map(|s| s.match_photo.as_ref());
    (materials.chain(previews).chain(marks))
        .chain(photos.map(|p| &p.image[..]))
        .filter(|b| !b.is_empty() && archive_xml::known_image_format(b).is_none())
        .count()
}

/// Of each run, a hash of what its container's flags `0x139f` and box
/// `0x13a0` follow from: the flags the model holds, whether it is placed,
/// how many entities of each kind it has, and everything [`bounds_in`] and
/// [`run_bounds`] measure. A container whose print is that of the model as
/// read keeps the values read.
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
pub(crate) fn container_prints(model: &RawModel) -> Vec<u64> {
    container_prints_with(model, &model.features.snaps)
}

/// [`container_prints`] of `model` holding the snaps `held`.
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
fn container_prints_with(model: &RawModel, held: &[crate::Snap]) -> Vec<u64> {
    let (run_of_map, def_of_map) = map_indexes(model);
    let live = live_runs(model, &run_of_map);
    let mut cache = HashMap::new();
    let beside = Beside::of(model);
    let by_definition = |list: &[crate::Snap]| {
        let mut count: HashMap<Option<usize>, usize> = HashMap::new();
        for s in list {
            let n: &mut usize = count.entry(s.definition).or_default();
            *n = n.saturating_add(1);
        }
        count
    };
    let (all_snaps, held) = (by_definition(&model.features.snaps), by_definition(held));
    (model.geometry.iter().enumerate())
        .map(|(ri, run)| {
            let here = run.def_index.and_then(|d| def_of_map.get(&d).copied());
            // A run whose definition the model does not hold has none.
            let snaps = |count: &HashMap<Option<usize>, usize>| {
                let known = run.def_index.is_none() || here.is_some();
                known.then(|| count.get(&here).copied()).flatten()
            };
            let mut count = [
                run.mesh.edges.len(),
                run.mesh.faces.len(),
                run.placed.len(),
                run.images.len(),
                run.sections.len(),
                run.guide_points.len(),
                run.polylines.len(),
                beside.guides(run.def_index).len(),
                beside.texts(run.def_index).len(),
                beside.dimensions(run.def_index).len(),
                beside.radials(run.def_index).len(),
                0,
            ];
            // A container of snaps alone is empty without them.
            let alone = count.iter().all(|&n| n == 0);
            count[11] = snaps(if alone { &all_snaps } else { &held }).unwrap_or(0);
            let geometry = geometry_print(model, ri, &run_of_map, &beside, &mut cache, 0);
            let placed = run.def_index.is_none() || live.contains(&ri);
            Print::of(&(run.def_index, run.container_flags, placed, count, geometry)).value()
        })
        .collect()
}

/// A hash of what [`run_bounds`] measures of a run. Memoized by run; a cycle
/// or a depth past 64 counts nothing. The box is memoized in another order,
/// so where a definition places itself, or nests past 64, an edit can leave
/// a box as read (a known limit).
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
fn geometry_print(
    model: &RawModel,
    ri: usize,
    run_of_map: &HashMap<usize, usize>,
    beside: &Beside,
    cache: &mut HashMap<usize, u64>,
    depth: usize,
) -> u64 {
    if let Some(&p) = cache.get(&ri) {
        return p;
    }
    if depth > 64 {
        return 0;
    }
    cache.insert(ri, 0);
    let Some(run) = model.geometry.get(ri) else {
        return 0;
    };
    let d = run.def_index;
    let children: Vec<([f64; 13], u64)> = (run.placed.iter())
        .map(|p| (p.defref, p.transform))
        .chain(run.images.iter().map(|i| (i.defref, i.transform)))
        .map(|(defref, t)| {
            let child = run_of_ref(model, run_of_map, defref).map(|c| {
                geometry_print(model, c, run_of_map, beside, cache, depth.saturating_add(1))
            });
            (t, child.unwrap_or(0))
        })
        .collect();
    let edges: Vec<_> = (run.mesh.edges.iter())
        .map(|e| (e.pid, e.v0, e.v1, e.curve))
        .collect();
    let arcs: Vec<_> = run.curves.iter().map(|c| c.arc.as_ref()).collect();
    let points: Vec<_> = (run.polylines.iter().flat_map(|p| p.points_in()))
        .chain(run.guide_points.iter().map(|g| g.point_in()))
        .chain((beside.guides(d).iter()).filter_map(|&i| model.guides.get(i).map(|g| g.point_in())))
        .collect();
    let radials: Vec<_> = (beside.radials(d).iter())
        .filter_map(|&i| model.radial_dimensions.get(i))
        .map(|d| (d.edge, d.leader))
        .collect();
    let dimensions: Vec<_> = (beside.dimensions(d).iter())
        .filter_map(|&i| model.dimensions.get(i))
        .map(|d| {
            (
                &d.start,
                &d.end,
                d.offset_in(),
                d.normal,
                d.x_axis,
                d.variant,
            )
        })
        .collect();
    let pushpins: Vec<_> = (beside.texts(d).iter())
        .filter_map(|&i| model.texts.get(i))
        .filter(|x| x.leader == crate::Leader::Pushpin)
        .map(|x| (&x.anchor, x.leader_offset_in()))
        .collect();
    let print = Print::of(&(
        (&run.mesh.vertices, &run.mesh.vertex_pids, edges, arcs),
        (points, radials, dimensions, pushpins),
        children,
    ))
    .value();
    cache.insert(ri, print);
    print
}

/// A container's own contribution to its cached bounds (§16.4
/// `0x13a0`), inches: its vertices, its 3D polylines, its guide points
/// (the point, not the tape anchor), its guide lines' anchor points, the
/// leader end of each radial dimension and of each pushpin text anchored
/// to one of its vertices, and both ends of each linear dimension's line,
/// as SketchUp counts them. Section planes and screen text do not count;
/// placed children are added by `run_bounds`. `None` when nothing
/// counts.
fn bounds_in(run: &GeometryRun, model: &RawModel, beside: &Beside) -> Option<[[f64; 3]; 2]> {
    let m = &run.mesh;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut add = |p: [f64; 3]| {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    };
    let vin = |v: [f64; 3]| v.map(|x| x / M_PER_INCH);
    for v in &m.vertices {
        add(vin(*v));
    }
    for p in &run.polylines {
        p.points_in().into_iter().for_each(&mut add);
    }
    for g in &run.guide_points {
        add(g.point_in());
    }
    let d = run.def_index;
    for g in beside.guides(d).iter().map(|&i| &model.guides[i]) {
        add(g.point_in());
    }
    // A radial dimension's leader ends on the radius at the leader's
    // angle in the curve's frame, `r − leader[1]` from the centre (§10.12).
    // The first edge and vertex of each persistent id.
    let mut edge_of = HashMap::new();
    let mut vertex_of = HashMap::new();
    if !(beside.radials(d).is_empty()
        && beside.dimensions(d).is_empty()
        && beside.texts(d).is_empty())
    {
        for e in &m.edges {
            edge_of.entry(e.pid).or_insert(e);
        }
        for (i, &pid) in m.vertex_pids.iter().enumerate() {
            vertex_of.entry(pid).or_insert(i);
        }
    }
    for d in (beside.radials(d).iter()).map(|&i| &model.radial_dimensions[i]) {
        let arc = d
            .edge
            .and_then(|pid| edge_of.get(&pid))
            .and_then(|e| e.curve)
            .and_then(|c| run.curves.get(c as usize))
            .and_then(|c| c.arc.as_ref());
        let Some(a) = arc else { continue };
        if a.radius_m <= 0.0 {
            continue;
        }
        let (c, s) = (d.leader[0].cos(), d.leader[0].sin());
        let dist = a.radius_m / M_PER_INCH - d.leader[1];
        let centre = vin(a.center_m);
        add(std::array::from_fn(|k| {
            centre[k] + dist * (c * a.x_axis_m[k] + s * a.y_axis_m[k]) / a.radius_m
        }));
    }
    // A linear dimension's line runs through its two anchors moved by the
    // offset: along normal × x axis when the x axis follows the measured
    // line (variant 1), along −x axis when the frame is turned a quarter
    // turn (variant 2) (§16.13).
    let anchor_at = |a: &crate::settings::Anchor| -> Option<[f64; 3]> {
        if !a.path.is_empty() {
            return None;
        }
        let vertex = |pid: u32| {
            vertex_of
                .get(&pid)
                .and_then(|&i| m.vertices.get(i))
                .map(|v| vin(*v))
        };
        match a.kind {
            2 => vertex(a.entity?),
            5 => {
                let e = a.entity.and_then(|pid| edge_of.get(&pid))?;
                let (p, q) = (
                    vin(*m.vertices.get(e.v0 as usize)?),
                    vin(*m.vertices.get(e.v1 as usize)?),
                );
                let t = a.point_m[0];
                Some(std::array::from_fn(|k| p[k] + t * (q[k] - p[k])))
            }
            _ => Some(a.point_in()),
        }
    };
    for d in (beside.dimensions(d).iter()).map(|&i| &model.dimensions[i]) {
        let (Some(p), Some(q)) = (anchor_at(&d.start), anchor_at(&d.end)) else {
            continue;
        };
        let (n, x) = (d.normal, d.x_axis);
        let dir = if d.variant == 2 {
            x.map(|v| -v)
        } else {
            [
                n[1] * x[2] - n[2] * x[1],
                n[2] * x[0] - n[0] * x[2],
                n[0] * x[1] - n[1] * x[0],
            ]
        };
        let off = d.offset_in();
        add(std::array::from_fn(|k| p[k] + off * dir[k]));
        add(std::array::from_fn(|k| q[k] + off * dir[k]));
    }
    // A pushpin text's leader ends at its anchor plus the model-space
    // leader offset (§16.13).
    for x in (beside.texts(d).iter()).map(|&i| &model.texts[i]) {
        if x.leader != crate::Leader::Pushpin || x.anchor.kind != 2 || !x.anchor.path.is_empty() {
            continue;
        }
        let at = x
            .anchor
            .entity
            .and_then(|pid| vertex_of.get(&pid))
            .and_then(|&i| m.vertices.get(i));
        if let Some(v) = at {
            let v = vin(*v);
            let off = x.leader_offset_in();
            add(std::array::from_fn(|k| v[k] + off[k]));
        }
    }
    lo[0].is_finite().then_some([lo, hi])
}

/// The texture placements of a face or an edge (§16.7), in order. The first
/// starts with `head`, the others with the usual empty record.
fn placement_records(held: &[crate::FaceTexture], mut head: Vec<u8>) -> Vec<Record> {
    let record = |(nth, tx): (usize, &crate::FaceTexture)| {
        let side = |k: &[f64; 9], extra: &[f64; 3], pins: &[[f64; 4]], fl: u32| {
            let pins: Vec<Record> = pins
                .iter()
                .map(|p| {
                    Record::kids(
                        0x2718,
                        vec![
                            Record::f64s_of(0x2719, &p[..2]),
                            Record::f64s_of(0x271A, &p[2..]),
                        ],
                    )
                })
                .collect();
            Record::kids(
                0x2713,
                vec![
                    Record::u32(0x2714, fl),
                    Record::f64s_of(0x2715, k),
                    Record::f64s_of(0x2716, extra),
                    if pins.is_empty() {
                        Record::empty(0x2717)
                    } else {
                        Record::kids(0x2717, pins)
                    },
                ],
            )
        };
        Record::kids(
            0x2710,
            vec![
                Record::leaf(
                    0x36B0,
                    if nth == 0 {
                        std::mem::take(&mut head)
                    } else {
                        Vec::new()
                    },
                ),
                Record::kids(
                    0x2711,
                    vec![side(
                        &tx.front,
                        &tx.front_extra,
                        &tx.front_pins,
                        tx.flags[0],
                    )],
                ),
                Record::kids(
                    0x2712,
                    vec![side(&tx.back, &tx.back_extra, &tx.back_pins, tx.flags[1])],
                ),
            ],
        )
    };
    held.iter().enumerate().map(record).collect()
}

/// A face (§16.4): plane, loops rebuilt from the rings, materials, and
/// the texture placements in its attribute set, the first of which starts
/// with `head`.
#[allow(clippy::too_many_arguments)]
fn face_record(
    f: &MeshFace,
    id: u64,
    m: &crate::Mesh,
    edge_of_ends: &HashMap<(u32, u32), usize>,
    eids: &[u64],
    t: &mut Tables,
    owner: Option<crate::Owner>,
    head: Vec<u8>,
) -> Record {
    let mut flags = shadow_flags(f.casts_shadows, f.receives_shadows);
    let key = match owner {
        Some(crate::Owner::Face(r, k)) => t.face_keys.get(r).and_then(|keys| keys.get(k)).copied(),
        _ => None,
    };
    if t.writes_face_bits {
        flags |= key.map_or(0, |key| t.as_read.face_bits(key));
    }
    if f.hidden {
        flags |= 0x01;
    }
    // The texture placements sit in the attribute set with the
    // dictionaries.
    let textures = placement_records(&f.textures, head);
    let attrs = match owner {
        Some(o) => t.attributes(o, textures),
        None => (!textures.is_empty()).then(|| attribute_record(textures)),
    };
    let mut kids = vec![drawing(
        id,
        f.front_material
            .and_then(|s| t.material_of_slot.get(&s).copied()),
        t.layer_of_slot.get(&f.layer).copied().flatten(),
        flags,
        attrs,
    )];
    if let Some(b) = f
        .back_material
        .and_then(|s| t.material_of_slot.get(&s).copied())
    {
        kids.push(Record::narrow(0x0DAF, b));
    }
    let plane = key.and_then(|key| t.planes.get(key)).unwrap_or_else(|| {
        let n = f.normal;
        [n[0], n[1], n[2], plane_offset(f, m, inch_v)]
    });
    kids.push(Record::f64s_of(0x0DAD, &plane));
    // The uses read for a loop, else those its ring gives.
    let loop_of = |ring: &[u32], at: usize| -> Record {
        let edge_use = |ei: usize, forward: u8| {
            Record::kids(
                0x0FA0,
                vec![
                    Record::narrow(0x0FA1, eids[ei]),
                    Record::u8(0x0FA2, forward),
                ],
            )
        };
        let read = match owner {
            Some(crate::Owner::Face(r, k)) => t.loops.uses((r, k), at),
            _ => None,
        };
        let uses = match read {
            Some(read) => {
                let mut uses = read.to_vec();
                // This container starts one use earlier.
                if !uses.is_empty() {
                    uses.rotate_right(1);
                }
                uses
            }
            None => derived_uses(ring, &m.edges, edge_of_ends),
        };
        let uses = uses.into_iter();
        let uses = uses
            .map(|(ei, forward)| edge_use(ei as usize, forward))
            .collect();
        Record::kids(0x1194, vec![Record::kids(0x1195, uses)])
    };
    // A ring wound the wrong way about the stored normal is turned, as the
    // stream writer turns it, so that both containers hold the same face.
    let loops = std::iter::once(&f.outer).chain(&f.holes).enumerate();
    let loops = loops
        .map(|(k, ring)| {
            let mut ring = ring.clone();
            if wound_against(&ring, k != 0, f.normal, &m.vertices) {
                ring.reverse();
            }
            loop_of(&ring, k)
        })
        .collect();
    kids.push(Record::kids(0x0DAE, loops));
    Record::kids(0x0DAC, kids)
}

/// Whether `ring` runs the wrong way about `normal`: the outer loop runs
/// counter-clockwise about it and a `hole` clockwise. A ring that bounds no
/// area, or has a point that is not finite, runs neither way.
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
pub(crate) fn wound_against(
    ring: &[u32],
    hole: bool,
    normal: [f64; 3],
    vertices: &[[f64; 3]],
) -> bool {
    if crate::stream_build::bounds_no_area(ring, vertices) {
        return false;
    }
    let along = crate::mesh::dot(crate::stream_build::newell(ring, vertices), normal);
    match hole {
        true => along > 0.0,
        false => along < 0.0,
    }
}

/// The uses the loop `ring` gives in a 2021+ file: the place of each one's
/// edge and its direction byte. Use `k` names the edge that arrives at
/// ring[k] from ring[k-1], the first between the two, and is forward when
/// that edge's start vertex is ring[k] (§16.4).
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
pub(crate) fn derived_uses(
    ring: &[u32],
    edges: &[crate::MeshEdge],
    by_ends: &HashMap<(u32, u32), usize>,
) -> Vec<(u32, u8)> {
    let from = ring.last().into_iter().chain(ring);
    (from.zip(ring))
        .filter_map(|(&a, &b)| {
            let &e = by_ends.get(&(a.min(b), a.max(b)))?;
            let forward = edges.get(e)?.v0 == b;
            Some((u32::try_from(e).ok()?, u8::from(forward)))
        })
        .collect()
}

/// The offset D of a face's plane `[A, B, C, D]`, inches: the one that
/// puts the plane midway between the face's vertices along its normal.
/// On a flat face that is the offset of any vertex; on a face that is
/// flat only within SketchUp's tolerance it halves the distance of the
/// farthest vertex, where the offset of one vertex can put the others
/// past the tolerance and have SketchUp split the face.
pub(crate) fn plane_offset(f: &MeshFace, m: &crate::Mesh, inches: impl Fn(f64) -> f64) -> f64 {
    let n = f.normal;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &i in f.outer.iter().chain(f.holes.iter().flatten()) {
        let Some(p) = m.vertices.get(i as usize) else {
            continue;
        };
        let h = n[0] * inches(p[0]) + n[1] * inches(p[1]) + n[2] * inches(p[2]);
        lo = lo.min(h);
        hi = hi.max(h);
    }
    if lo.is_finite() && hi.is_finite() {
        -(lo + hi) / 2.0
    } else {
        0.0
    }
}

/// An anchor (§16.13 `0x5208`).
/// The id the file gives the entity `pid` that an anchor of an annotation
/// in run `owner` names, and the placements leading to it from there:
/// through the placements `through` names (persistent ids) as far as they
/// go, then the container reached and the definitions it places, depth
/// first. A persistent id means what it means in the run it is met in. In a
/// definition, a path from the model's root through a placement of it, as a
/// file can store one, is taken from that placement on. The containers
/// below the owner are written before it, so their ids are known.
fn locate(
    t: &Tables,
    model: &RawModel,
    owner: Option<usize>,
    pid: Option<u32>,
    vertex: bool,
    through: &[u32],
) -> (Option<u64>, Vec<u64>) {
    let run_of_ref = |defref: u32| -> Option<usize> {
        let i = model
            .definition_links
            .binary_search_by_key(&defref, |l| l.0)
            .ok()?;
        let map_index = model.definitions[model.definition_links[i].1].map_index?;
        t.run_of_map.get(&map_index).copied()
    };
    // The steps that resolve from `from`: the run of each, its persistent
    // id and the run it leads to.
    let follow = |from: Option<usize>| -> Vec<(usize, u32, usize)> {
        let mut steps = Vec::with_capacity(through.len());
        let Some(mut at) = from else {
            return steps;
        };
        for &step in through {
            let mut placements = t.placements.borrow_mut();
            let placed = placements.entry(at).or_insert_with(|| {
                let mut first = HashMap::new();
                for p in &model.geometry[at].placed {
                    first.entry(p.pid).or_insert(p.defref);
                }
                first
            });
            let Some(child) = placed.get(&step).and_then(|&d| run_of_ref(d)) else {
                break;
            };
            steps.push((at, step, child));
            at = child;
        }
        steps
    };
    let mut steps = follow(owner);
    if steps.len() < through.len() {
        let from_root = follow(t.root);
        if from_root.len() == through.len() {
            if let Some(k) = from_root.iter().rposition(|s| Some(s.2) == owner) {
                steps = from_root[k + 1..].to_vec();
            }
        }
    }
    let mut at = owner;
    let mut path = Vec::with_capacity(steps.len());
    for (run, step, child) in steps {
        let ids = t.runs.get(&Some(run));
        let Some(&instance) = ids.and_then(|ids| ids.instances.get(&step)) else {
            break;
        };
        path.push(instance);
        at = Some(child);
    }
    let Some(pid) = pid else {
        return (None, path);
    };
    let find = |run: Option<usize>| -> Option<u64> {
        let ids = t.runs.get(&run)?;
        let (first, second) = if vertex {
            (&ids.vertices, &ids.entities)
        } else {
            (&ids.entities, &ids.vertices)
        };
        first.get(&pid).or_else(|| second.get(&pid)).copied()
    };
    let found = find(at).or_else(|| {
        let start = at?;
        let holders = t.holders.get(&pid).filter(|held| !held.is_empty())?;
        let start = Start {
            run: start,
            depth: path.len(),
            own: true,
        };
        let mut below = t.below.borrow_mut();
        let below = below.get_or_insert_with(|| Below::new(model, run_of_ref));
        let (run, more) = below.find(start, pid, holders)?;
        for (run, step) in more {
            path.push(*t.runs.get(&Some(run))?.instances.get(&step)?);
        }
        find(Some(run))
    });
    (found, path)
}

/// Whether an anchor that names two entities (kind 9, where two edges
/// meet) can be written whole: SketchUp does not open a file holding one
/// that lacks its second.
fn crossing_held(
    a: &crate::settings::Anchor,
    t: &Tables,
    model: &RawModel,
    owner: Option<usize>,
) -> bool {
    a.kind != 9
        || locate(t, model, owner, a.second, false, &a.second_path)
            .0
            .is_some()
}

/// An anchor of an annotation in run `owner`.
fn anchor_record(
    tag: u16,
    a: &crate::settings::Anchor,
    t: &Tables,
    model: &RawModel,
    owner: Option<usize>,
) -> Record {
    let target = |entity: Option<u32>, through: &[u32], vertex: bool| -> Record {
        let (resolved, path) = locate(t, model, owner, entity, vertex, through);
        let mut kids = Vec::new();
        if let Some(e) = resolved {
            kids.push(Record::narrow(0x53FD, e));
        }
        kids.push(Record::id_list(0x53FE, &path));
        Record::kids(0x53FC, kids)
    };
    let first = target(a.entity, &a.path, a.kind == 2);
    let second = match a.second {
        Some(_) => target(a.second, &a.second_path, false),
        None => Record::kids(0x53FC, vec![Record::empty(0x53FE)]),
    };
    Record::kids(
        tag,
        vec![Record::kids(
            0x5208,
            vec![
                Record::u32(0x5209, a.kind),
                Record::f64s_of(0x520A, &a.point_in()),
                Record::kids(0x520B, vec![first]),
                Record::kids(0x520C, vec![second]),
            ],
        )],
    )
}

fn font_id(t: &Tables, font: Option<usize>) -> u64 {
    font.and_then(|i| t.font_ids.get(i).copied())
        .unwrap_or(t.default_font)
}

/// The place of an annotation in the model's list, its container, and its
/// place among those of the container.
type Listing = (usize, Holder, usize);

fn text_record(
    x: &crate::Text,
    id: u64,
    (index, holder, k): Listing,
    t: &mut Tables,
    model: &RawModel,
    owner: Option<usize>,
) -> Record {
    let leader = match x.leader {
        crate::Leader::None => 0,
        crate::Leader::ViewBased => 1,
        crate::Leader::Pushpin => 2,
    };
    let read = t.as_read.text(x);
    let tail = read.is_none_or(|r| r.tail);
    let word = match read {
        Some(r) => r.word,
        None => Some(x.leader_hidden as u32),
    };
    let unnamed = t.constants.bits(holder, EntityKind::Text, k);
    let [f6, f8, fb] = [0x55F6, 0x55F8, 0x55FB].map(|tag| {
        let value = t.constants.bytes(holder, EntityKind::Text, tag, k);
        Record::leaf(tag, value)
    });
    let mut record = Record::kids(
        0x55F0,
        vec![
            drawn(
                id,
                x.layer,
                x.material,
                x.hidden,
                (x.casts_shadows, x.receives_shadows),
                unnamed,
                Some(crate::Owner::Text(index)),
                t,
            ),
            Record::string(0x55F1, &x.content),
            Record::leaf(0x55FF, constants::archive_bytes("constant 0x55f0/0x55ff")),
            Record::f64(0x55F2, x.screen_position[0]),
            Record::f64(0x55F3, x.screen_position[1]),
            anchor_record(0x55F4, &x.anchor, t, model, owner),
            Record::f64s_of(0x55F5, &x.leader_offset_in()),
            f6,
            Record::f64s_of(0x55F7, &x.view_direction),
            f8,
            Record::narrow(0x55F9, font_id(t, x.font)),
            Record::u32(0x55FA, x.arrow),
            fb,
            Record::u8(0x55FC, !x.leader_hidden as u8),
            Record::u32(0x55FD, leader),
        ],
    );
    if let Body::Kids(kids) = &mut record.body {
        if !tail {
            kids.retain(|k| k.tag != 0x55FF);
        }
        kids.extend(word.map(|w| Record::u32(0x55FE, w)));
    }
    record
}

/// A `0x5dc0` radial dimension (§16.13): the dimension base, then the
/// measured edge, the two leader numbers and the diameter flag.
fn radial_dimension_record(
    d: &crate::RadialDimension,
    id: u64,
    (index, holder, k): Listing,
    edge: u64,
    t: &mut Tables,
) -> Record {
    let unnamed = t.constants.bits(holder, EntityKind::RadialDimension, k);
    let fontless = t.absent.lacks_font(|| radial_dimension_print(d));
    Record::kids(
        0x5DC0,
        vec![
            Record::kids(
                0x59D8,
                vec![
                    drawn(
                        id,
                        d.layer,
                        d.material,
                        d.hidden,
                        (d.casts_shadows, d.receives_shadows),
                        unnamed,
                        Some(crate::Owner::RadialDimension(index)),
                        t,
                    ),
                    Record::string(0x59D9, &d.text_override),
                    Record::narrow(0x59DA, font_id(t, d.font)),
                    Record::u8(0x59DB, d.aligned as u8),
                    Record::u32(0x59DC, d.arrow),
                ]
                .into_iter()
                .filter(|r| r.tag != 0x59DA || !fontless)
                .collect(),
            ),
            Record::narrow(0x5DC1, edge),
            Record::f64(0x5DC3, d.leader[0]),
            Record::f64(0x5DC4, d.leader[1]),
            Record::u8(0x5DC5, d.diameter as u8),
        ],
    )
}

fn dimension_record(
    d: &crate::Dimension,
    id: u64,
    (index, holder, k): Listing,
    t: &mut Tables,
    model: &RawModel,
    owner: Option<usize>,
) -> Record {
    let unnamed = t.constants.bits(holder, EntityKind::Dimension, k);
    let fontless = t.absent.lacks_font(|| dimension_print(d));
    Record::kids(
        0x5BCC,
        vec![
            Record::kids(
                0x59D8,
                vec![
                    drawn(
                        id,
                        d.layer,
                        d.material,
                        d.hidden,
                        (d.casts_shadows, d.receives_shadows),
                        unnamed,
                        Some(crate::Owner::Dimension(index)),
                        t,
                    ),
                    Record::string(0x59D9, &d.text_override),
                    Record::narrow(0x59DA, font_id(t, d.font)),
                    Record::u8(0x59DB, d.aligned as u8),
                    Record::u32(0x59DC, d.arrow),
                ]
                .into_iter()
                .filter(|r| r.tag != 0x59DA || !fontless)
                .collect(),
            ),
            anchor_record(0x5BCD, &d.start, t, model, owner),
            anchor_record(0x5BCE, &d.end, t, model, owner),
            Record::f64s_of(0x5BCF, &d.normal),
            Record::f64s_of(0x5BD0, &d.x_axis),
            Record::u32(0x5BD1, d.variant),
            Record::f64(0x5BD3, d.undecoded),
            Record::f64(0x5BD2, d.offset_in()),
            Record::u32(0x5BD4, d.text_position),
        ],
    )
}

/// Build a 2026 document from `model`.
/// The units as written (§16.12): engineering length format (2) exists
/// only in stream-container files, and SketchUp's conversion writes decimal feet for
/// it, so the option record and `meta.dat` both carry that.
fn written_units(model: &RawModel) -> crate::settings::Units {
    let mut units = model.units.clone();
    if units.length_format == 2 {
        units.length_format = 0;
        units.length_unit = 1;
    }
    units
}

/// Notes for the values of `model` the 2026 container has no place for.
fn unheld_notes(model: &RawModel) -> Vec<Note> {
    let mut notes = Vec::new();
    let points = model
        .definitions
        .iter()
        .filter(|d| d.point_m != [0.0; 3])
        .count();
    if points > 0 {
        notes.push(Note::counted(
            NoteKind::DefinitionPoint,
            points,
            format!(
                "{points} definition points are not stored by the 2026 container and are left out"
            ),
        ));
    }
    // [`written_units`].
    if model.units.length_format == 2 {
        notes.push(Note::new(
            NoteKind::EngineeringLengthFormat,
            "the 2026 container does not hold the engineering length format; decimal feet are written",
        ));
    }
    notes
}

/// The check that comes before every other of a write and of
/// [`Model::validate`](crate::Model::validate): a dictionary the writers
/// write holds no value with arrays nested past [`MAX_ARRAYS`]. What copies
/// or writes a value afterwards recurses over it, to that depth at most.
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
pub(crate) fn check_arrays(model: &RawModel) -> Result<(), Error> {
    // Each dictionary and its level below those of the owner; what lies past
    // the nesting limit is cut unseen.
    let mut open: Vec<(&crate::Dictionary, usize)> = Vec::new();
    for a in &model.dictionaries {
        open.extend(a.dictionaries.iter().map(|d| (d, 0)));
        while let Some((d, level)) = open.pop() {
            for (key, value) in &d.entries {
                if crate::arrays_deeper_than(value, MAX_ARRAYS + 1) {
                    return Err(Error::invalid_model(format!(
                        "model cannot be written: the value {key:?} of the dictionary {:?} \
                         holds arrays nested more than {MAX_ARRAYS} levels below another",
                        d.name
                    )));
                }
            }
            if level < MAX_NESTING {
                open.extend(d.children.iter().map(|c| (c, level.saturating_add(1))));
            }
        }
    }
    Ok(())
}

/// Refuse a model whose indices do not fit together: every edge and ring
/// index must name a vertex of its run, every ring must be closed by
/// edges of its run (each consecutive pair, including the last to the
/// first, must be an edge — SketchUp reads a face as loops of edge uses;
/// a vertex twice in a row needs the edge from it to itself;
/// a loop whose uses are held as read is written with those, whether its
/// ring has them or not, and a face with a loop that was read open and is no
/// longer as read is left out),
/// every curve index a curve, every placement a linked definition, and
/// every definition index a definition. A `Model` the readers produce
/// passes; one assembled by another program is checked here rather than
/// written with dangling references or indexed out of bounds.
///
/// A model of a stream-container file read by the run-based path
/// (`Diagnostic::ContinuousFallback`) is refused: there that path is
/// the fallback, which finds geometry and leaves out what it cannot
/// place, and what it reads of the document's settings is not the
/// file's, so a file written from it would not be the model. A file of
/// releases 3 to 8 or 2013 to 2016 has no other reader and is written as
/// read.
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
pub(crate) fn validate(model: &RawModel) -> Result<(), Error> {
    crate::archive_build_features::validate(model)?;
    let bad = |msg: String| {
        Err(Error::invalid_model(format!(
            "model cannot be written: {msg}"
        )))
    };
    let release: u32 = model
        .version
        .trim_start_matches('{')
        .split('.')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    for d in model.diagnostics.iter().filter(|_| release >= 17) {
        if let crate::Diagnostic::ContinuousFallback { stage, at, .. } = d {
            return bad(format!(
                "the file it was read from was read in part only (the walk of the whole \
                 file stopped in {stage} at {at:#x})"
            ));
        }
    }
    // Whether a loop is written with the uses read for it, or not at all
    // with its face, looked up for the first ring that has not its edges.
    let read = std::cell::OnceCell::new();
    let held = |run: usize, face: usize, which: usize| {
        let loops = read.get_or_init(|| model.carried.loops_now(model));
        loops.uses((run, face), which).is_some() || loops.leaves_out((run, face))
    };
    for (ri, r) in model.geometry.iter().enumerate() {
        let m = &r.mesh;
        let nv = m.vertices.len();
        let mut ends: HashSet<(u32, u32)> = HashSet::with_capacity(m.edges.len());
        for (ei, e) in m.edges.iter().enumerate() {
            if e.v0 as usize >= nv || e.v1 as usize >= nv {
                return bad(format!(
                    "run {ri}: edge {ei} (id {}) refers to vertex {}/{} of {nv}",
                    e.pid, e.v0, e.v1
                ));
            }
            if let Some(c) = e.curve {
                if c as usize >= r.curves.len() {
                    return bad(format!(
                        "run {ri}: edge {ei} (id {}) refers to curve {c} of {}",
                        e.pid,
                        r.curves.len()
                    ));
                }
            }
            ends.insert((e.v0.min(e.v1), e.v0.max(e.v1)));
        }
        for (fi, f) in m.faces.iter().enumerate() {
            let length = f.normal.iter().map(|x| x * x).sum::<f64>().sqrt();
            if !length.is_finite() || (length - 1.0).abs() > 1e-6 {
                return bad(format!(
                    "run {ri}: face {fi} (id {}) has the normal {:?}, which is not a unit vector",
                    f.pid, f.normal
                ));
            }
            for (which, ring) in std::iter::once(&f.outer).chain(&f.holes).enumerate() {
                let what = if which == 0 {
                    "outer loop".to_string()
                } else {
                    format!("hole {which}")
                };
                if ring.len() < 2 {
                    return bad(format!(
                        "run {ri}: face {fi} (id {}) {what} has {} vertices",
                        f.pid,
                        ring.len()
                    ));
                }
                for &i in ring {
                    if i as usize >= nv {
                        return bad(format!(
                            "run {ri}: face {fi} (id {}) {what} refers to vertex {i} of {nv}",
                            f.pid
                        ));
                    }
                }
                for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    if !ends.contains(&(a.min(b), a.max(b))) {
                        // The uses read for it are written in its place, or
                        // the face is left out.
                        if held(ri, fi, which) {
                            break;
                        }
                        return bad(format!(
                            "run {ri}: face {fi} (id {}) {what} has no edge between vertices {a} and {b}",
                            f.pid
                        ));
                    }
                }
            }
        }
        for p in &r.placed {
            if model
                .definition_links
                .binary_search_by_key(&p.defref, |l| l.0)
                .is_err()
            {
                return bad(format!(
                    "run {ri}: instance {} places definition ref {} which no definition link resolves",
                    p.pid, p.defref
                ));
            }
        }
    }
    let nd = model.definitions.len();
    for l in &model.definition_links {
        if l.1 >= nd {
            return bad(format!(
                "definition link {} refers to definition {} of {nd}",
                l.0, l.1
            ));
        }
    }
    let maps: HashSet<usize> = (model.definitions.iter())
        .filter_map(|x| x.map_index)
        .collect();
    // An annotation names its owner by the definition's map index; one
    // that names no definition would be written nowhere.
    let owners = model
        .texts
        .iter()
        .map(|x| ("text", x.pid, x.def_index))
        .chain(
            model
                .dimensions
                .iter()
                .map(|d| ("dimension", d.pid, d.def_index)),
        )
        .chain(model.guides.iter().map(|g| ("guide", g.pid, g.def_index)));
    for (kind, pid, def_index) in owners {
        if let Some(d) = def_index {
            if !maps.contains(&d) {
                return bad(format!(
                    "{kind} {pid} belongs to definition map index {d}, which no definition has"
                ));
            }
        }
    }
    Ok(())
}

/// [`validate`] of `model` as the archive writer checks it: a slot path read
/// from a file follows what it named there.
pub(crate) fn validate_followed(model: &RawModel) -> Result<(), Error> {
    check_arrays(model)?;
    if !model.carried.has_slot_owners() {
        return validate(model);
    }
    let carried = model.carried.matching(model);
    let (model, _) = model.within_nesting();
    let repeats = Repeats::new();
    validate(&*crate::archive_build_features::follow_slot_paths(
        &model, &carried, &repeats,
    )?)
}

/// The build `target` names for `model` (§16.27), or the error for a target
/// that is not written. The header's label is the build's.
fn target_row(model: &RawModel, target: crate::ArchiveTarget) -> Result<Build, Error> {
    use crate::{ArchiveTarget, Revision};
    let revision = match target {
        // The lowest revision that holds the content, and no lower than
        // the one the model was read with (or, for a model built in code,
        // the one its version label names): a re-save keeps the revision
        // of its file unless an edit added a feature that needs more.
        ArchiveTarget::ByContent => {
            let own = model
                .revision
                .map(Revision)
                .or_else(|| model.version.starts_with("{27.").then_some(Revision::R18));
            own.unwrap_or(Revision::R17)
                .max(Revision(model.min_revision()))
                .clamp(Revision::R17, Revision::NEWEST)
        }
        ArchiveTarget::Revision(r) if Revision::WRITTEN.contains(&r) => r,
        ArchiveTarget::Revision(r) => {
            return Err(Error::invalid_input(format!(
            "revision {r} is not written: a 2026-container file is written at revision {} or {}",
            Revision::R17,
            Revision::R18
        )))
        }
        ArchiveTarget::Release(release) => {
            let build = Build::of_release(release).ok_or_else(|| {
                Error::invalid_input(format!(
                    "release {} is not written to the 2026 container: its releases are 2021 to 2027",
                    release.number()
                ))
            })?;
            return Ok(build);
        }
        ArchiveTarget::Build(build) => return Ok(build),
    };
    Ok(Build::of_revision(revision))
}

pub(crate) fn from_model(
    model: &RawModel,
    target: crate::ArchiveTarget,
) -> Result<ArchiveDocument, Error> {
    from_model_within(model, target, &Repeats::new())
}

/// [`from_model`], its repeated bytes charged to `repeats`.
pub(crate) fn from_model_within(
    model: &RawModel,
    target: crate::ArchiveTarget,
    repeats: &Repeats,
) -> Result<ArchiveDocument, Error> {
    check_arrays(model)?;
    let renumbered = crate::ids::renumbered_note(model);
    let (model, left_out) = crate::carried::loop_uses::without_open_loops(model)?;
    let model = &*model;
    // What the model carries, held to the model as it was handed over.
    let mut carried = model.carried.matching(model);
    // The undecoded fields of a stream file (D7), which the archive has no
    // place for.
    let loops = model.carried.loops_now(model);
    let mut undecoded = model.carried.opaque_count()
        + left_out
        + (model.carried).loop_uses_lost(model, |face| loops.is_whole(face))
        + model.carried.arcs().circles_lost(model)
        + model.carried.as_read().lost(model);
    // A tree nested past the limit is cut before anything walks or copies
    // it.
    let model_as_read = model;
    let (model, cut) = model.within_nesting();
    let model = &*model;
    // A slot path read from a file follows what it named there.
    let model = &*crate::archive_build_features::follow_slot_paths(model, &carried, repeats)?;
    validate(model)?;
    crate::repeats::charge_entities(model, &carried, true, repeats)?;
    crate::archive_build_features::validate_slot_previews(model, &carried)?;
    let by_revision = matches!(
        target,
        crate::ArchiveTarget::ByContent | crate::ArchiveTarget::Revision(_)
    );
    let target = target_row(model, target)?;
    // A build the table does not list, written in the layout of its
    // stand-in row under its own name.
    let unlisted = (!by_revision && crate::Build::of_unlisted(model) == Some(target))
        .then(|| model.version.clone());
    let other_row = unlisted.is_none() && crate::Build::of_model(model) != Some(target);
    // A build with no stand-in, written at its release's public row, keeps
    // what that row holds or writes alike.
    let no_stand_in = !by_revision
        && crate::Build::of_model(model).is_none()
        && crate::Build::of_unlisted(model).is_none()
        && model.release().and_then(crate::Build::of_release) == Some(target);
    // The records and entries at file level that the catalogue does not
    // hold go back at the file's own row and at a row of a higher model
    // revision (design D8). A file newer than every row has no own row,
    // and its revision is the one read, not the newest it is read as.
    let read_at = carried.unrecognized.newer().or(model.revision);
    let higher = read_at.is_some_and(|r| target.row().revision > r);
    let own_row = !other_row && carried.unrecognized.newer().is_none();
    let unrecognized_left_out = if !own_row && !higher {
        carried.unrecognized.take()
    } else {
        (0, 0)
    };
    // Records that only the file's own row is known to take. An entry name
    // and a procedure without a list have a place at the public row of a
    // build with no stand-in.
    if other_row {
        if no_stand_in {
            carried.values.take_unplaced();
        } else {
            carried.values.take_own_row();
            carried.take_thumbnail_names();
        }
        carried.take_own_row_display();
    }
    let held = &model_as_read.carried.values;
    let dimension_lost = usize::from(held.loses_dimension_word(model_as_read, &carried.values));
    #[cfg(not(feature = "mutation"))]
    let row = target.row();
    // The mutation test's wrong value, if it has one for this row.
    #[cfg(feature = "mutation")]
    let row = &crate::builds::mutation::row(target);
    // What the row is not known to hold: the face bits, and at another row
    // than the file's own the absence of a text's `0x55ff`, which a 2024
    // save shows and no other (**candidate**, `corpus/2024/formulas.skp`).
    if !row.has(FACE_BITS) {
        undecoded += carried.as_read().faces_with_bits(model);
    }
    if other_row {
        undecoded += carried.add_text_tails(model);
    }
    let mut placed = Placed::new();
    let mut replaced_last = false;
    let doc = if let Some((kept, notes)) =
        crate::archive_build_features::strip_to_row(model, row, by_revision, &mut carried)
    {
        carried.drop_changed_previews(model, &kept);
        let mut doc = build(
            &kept,
            &model.features.snaps,
            row,
            unlisted.as_deref(),
            &carried,
            &cut,
            &mut placed,
            &mut replaced_last,
            repeats,
        )?;
        doc.notes.splice(0..0, notes);
        doc
    } else {
        build(
            model,
            &model.features.snaps,
            row,
            unlisted.as_deref(),
            &carried,
            &cut,
            &mut placed,
            &mut replaced_last,
            repeats,
        )?
    };
    let mut doc = doc;
    doc.notes.extend(renumbered.filter(|_| replaced_last));
    let held = &model_as_read.carried.values;
    let counts = [
        (
            crate::CarriedFamily::MetaString,
            usize::from(held.loses_meta_77(model_as_read, &carried.values, Some(row.m77)))
                + usize::from(held.loses_meta_70(model_as_read, &carried.values, Some(row.m70))),
        ),
        (
            crate::CarriedFamily::WatermarkImage,
            held.watermarks_given_fitting(model_as_read, &carried.values),
        ),
        (crate::CarriedFamily::DisplayRecord, dimension_lost),
    ];
    doc.notes.extend(crate::carried::lost::notes_of(&counts));
    let counts = model_as_read.carried.lost_at_archive(
        model_as_read,
        &carried,
        row.has(crate::builds::HISTORY_BUILD),
        &placed,
    );
    doc.notes.extend(crate::carried::lost::notes_of(&counts));
    doc.notes.extend(crate::carried::unrecognized_notes(
        unrecognized_left_out.0,
        unrecognized_left_out.1,
    ));
    if undecoded > 0 {
        doc.notes.push(crate::carried::replaced_note(
            crate::CarriedFamily::UndecodedField,
            undecoded,
        ));
    }
    // A row without the attribute holds no promo state. A physically based
    // material is left out whole there, under the feature's note. The model
    // as read still names the values of a changed layer color.
    doc.notes
        .extend(crate::archive_build_features::promo_state_note(
            model,
            &model_as_read.carried,
            row.since(archive_xml::PBR_SINCE),
            crate::PbrMaterial::is_physically_based,
            &format!("release 20{}", row.major_minor().0),
        ));
    #[cfg(feature = "mutation")]
    crate::builds::mutation::rewrite(target, &mut doc);
    crate::carried::lost::merge_notes(&mut doc.notes);
    Ok(doc)
}

/// The document of `model` as the build `row` writes it, which holds every
/// feature the model has. `model` is validated; `carried` holds what of its
/// carried values applies, and `placed` takes the constants written of it.
#[allow(clippy::too_many_arguments)]
fn build(
    model: &RawModel,
    // The snaps before the row left any out.
    snaps: &[crate::Snap],
    row: &Row,
    // The version a build the table does not list is named by.
    unlisted: Option<&str>,
    carried: &Carried,
    cut: &HashMap<crate::Owner, crate::Cut>,
    placed: &mut Placed,
    replaced_last: &mut bool,
    repeats: &Repeats,
) -> Result<ArchiveDocument, Error> {
    let (doc, dropped) = archive_xml::counting(|| {
        build_document(
            model,
            snaps,
            row,
            unlisted,
            carried,
            cut,
            placed,
            replaced_last,
            repeats,
        )
    });
    let mut doc = doc?;
    if dropped > 0 {
        doc.notes.push(Note::counted(
            NoteKind::XmlCharactersLeftOut,
            dropped,
            format!("{dropped} characters XML 1.0 cannot carry are left out of the file's XML"),
        ));
    }
    Ok(doc)
}

#[allow(clippy::too_many_arguments)]
fn build_document(
    model: &RawModel,
    snaps: &[crate::Snap],
    row: &Row,
    // The version a build the table does not list is named by.
    unlisted: Option<&str>,
    carried: &Carried,
    cut: &HashMap<crate::Owner, crate::Cut>,
    placed: &mut Placed,
    replaced_last: &mut bool,
    repeats: &Repeats,
) -> Result<ArchiveDocument, Error> {
    let version = unlisted.map_or_else(|| row.version(), str::to_string);
    let mut doc = ArchiveDocument::blank(&version, crate::Revision(row.revision));
    let mut seed: u64 = u32::from_le_bytes(crate::env::random_bytes()) as u64 | 1;

    // Ids start past every persistent id the model carries, and come from
    // its gaps when none is left there. An id an
    // entity holds is the entity's: a material, layer, style or scene
    // that holds it too gets a fresh one.
    let max_pid = model.max_pid();
    let mut ids = Ids {
        model,
        next: max_pid as u64 + 1,
        used: HashSet::new(),
        gaps: Gaps::default(),
        renumbered: false,
        replaced_last: false,
    };
    let claims = Claims::of(model, std::iter::empty());
    let (run_of_map, def_of_map) = map_indexes(model);
    let mut tables = Tables {
        repeats,
        planes: carried.planes().clone(),
        face_keys: match carried.has_face_values() {
            true => FaceKeys::of(model),
            false => Vec::new(),
        },
        loops: carried.loops_now(model),
        arcs: carried.arcs().clone(),
        as_read: carried.as_read().clone(),
        container_prints: if carried.as_read().has_containers() {
            // A snap the row has no place for is no change of the
            // container's other entities, which its box follows.
            container_prints_with(model, snaps)
        } else {
            Vec::new()
        },
        stores_flags: row.has(CONTAINER_FLAG),
        empty_sets: match model.container {
            crate::Container::Archive => carried.values.empty_containers().collect(),
            _ => HashSet::new(),
        },
        constants: carried.entity_constants(repeats),
        absent: carried.values.absent.clone(),
        writes_face_bits: row.has(FACE_BITS),
        material_of_slot: HashMap::new(),
        layer_of_slot: HashMap::new(),
        container_of_defref: HashMap::new(),
        container_of_def: Vec::new(),
        font_ids: Vec::new(),
        default_font: 0,
        instance_names: model
            .instances
            .iter()
            .filter_map(|i| i.name.clone().map(|n| (i.pid, n)))
            .collect(),
        id_of_pid: HashMap::new(),
        runs: HashMap::new(),
        dicts: {
            let mut by_owner: HashMap<crate::Owner, Vec<Held>> = HashMap::new();
            for a in &model.dictionaries {
                let held = by_owner.entry(a.owner).or_default();
                for d in &a.dictionaries {
                    let mut read = Held::new(d.clone());
                    if let Some(block) = carried.nested_block(a.owner, held.len()) {
                        read.nested = block.payload.clone();
                        read.unknown = block.unknown;
                    }
                    held.push(read);
                }
            }
            by_owner
        },
        lost: Lost::default(),
        cut: cut.clone(),
        lost_relationships: 0,
        live: live_runs(model, &run_of_map),
        root: model.geometry.iter().position(|r| r.def_index.is_none()),
        beside: Rc::new(Beside::of(model)),
        procedure_of_def: procedures_of_definitions(model),
        procedure_of_map: procedures_of_maps(model),
        holders: anchored(model),
        placements: Default::default(),
        below: Default::default(),
        run_of_map,
        def_of_map,
        bounds: HashMap::new(),
        lost_radial_dimensions: 0,
        lost_edgeless_radials: 0,
        lost_crossings: 0,
        hatch_ids: Vec::new(),
        instance_hatch: HashMap::new(),
    };
    // ---- hatch patterns: their ids come first, as SketchUp allocates them
    tables.hatch_ids = model
        .features
        .hatch_patterns
        .iter()
        .enumerate()
        .map(|(i, _)| ids.keep_object(claims.hatch_pattern(i)))
        .collect();
    {
        // An instance is named by its place in `RawModel::instances`, which
        // lists the runs' placements in run order. The list may be in any
        // order; of two patterns for one instance the later counts.
        let mut ends = Vec::with_capacity(model.geometry.len());
        let mut end = 0usize;
        for run in &model.geometry {
            end += run.placed.len();
            ends.push(end);
        }
        for &(i, h) in &model.features.instance_hatch {
            let r = ends.partition_point(|&end| end <= i);
            if r < ends.len() {
                let first = r.checked_sub(1).map_or(0, |before| ends[before]);
                tables
                    .instance_hatch
                    .insert(crate::Owner::Instance(r, i - first), h);
            }
        }
    }

    // ---- materials: records, XML, image entries
    let mut taken = FolderNames::default();
    let mut material_ids = Vec::with_capacity(model.materials.len());
    let mut material_records = Vec::with_capacity(model.materials.len());
    let image_materials = crate::stream_build::image_materials(model);
    let (mut lost_unread, mut lost_material, mut lost_chars) = (0, 0, 0);
    let mut lost_flags = 0;
    // Materials whose color has an alpha that is not written: material.xml
    // holds the color's red, green and blue only (§16.6), and a solid's
    // alpha reads back as the byte its opacity gives.
    let mut lost_alpha = 0;
    let mut replaced_transparencies = 0;
    // An uncolorized material that loses one, named where it is the only.
    let mut alpha_subject = None;
    // Dictionaries whose carried block held records the model does not and
    // is not written.
    let mut lost_unknown = model.carried.unknown_dropped(carried);
    let mut layers: Vec<crate::Layer> = model.layers.clone();
    if layers.is_empty() {
        layers.push(crate::Layer {
            name: "Layer0".into(),
            visible: true,
            rgba: [255, 84, 84, 255],
        });
    }
    let (folders, layer_folders) = document_folders(&model.materials, &layers, carried, &mut taken);
    let members = image_members(model, carried, &folders, repeats)?;
    let pbr_of = {
        let mut first = HashMap::new();
        for (m, p) in &model.features.material_pbr {
            first.entry(*m).or_insert(p);
        }
        first
    };
    let hatch_of = crate::stream_build::first_of(&model.features.material_hatch);
    for (mat, folder) in model.materials.iter().zip(folders) {
        let id = ids.keep_object(claims.material(material_ids.len()));
        material_ids.push(id);
        let name = match mat {
            Material::Solid { name, .. } | Material::Textured { name, .. } => name.as_str(),
        };
        // The material's dictionaries are in its document, not its record
        // (§16.6): the block as read while they are unchanged.
        let index = material_ids.len() - 1;
        let held = tables
            .dicts
            .get(&crate::Owner::Material(index))
            .map_or(&[][..], |h| &h[..]);
        let as_read = carried.material_block(index);
        let kept = as_read.and_then(|b| Some((b.text.clone()?, b.held.min(held.len()))));
        // Beside the block as read, the dictionaries of the material's
        // record stay in its record; a generated block takes them all.
        let (block, in_document, in_record) = match kept {
            Some((text, n)) => (Some(text), &held[..n], &held[n..]),
            None => {
                lost_unread += as_read.map_or(0, |b| b.unread);
                let dicts: Vec<crate::Dictionary> =
                    held.iter().map(|d| d.dictionary.clone()).collect();
                let block = (!dicts.is_empty())
                    .then(|| crate::matdict::block(&dicts, &mut lost_material, &mut lost_chars));
                (block, held, &held[..0])
            }
        };
        lost_unknown += in_document.iter().filter(|d| d.unknown).count();
        // `held` borrows `tables.dicts`, so the fields are named.
        let cut = tables.cut.get(&crate::Owner::Material(index));
        let cut = cut.copied().unwrap_or_default();
        tables.lost.deep += cut.dictionaries;
        lost_flags += crate::matdict::flagged(in_document.iter().map(|d| &d.dictionary));
        // A cut tree is never the one a block was read from, so what lies
        // past the limit is of the document.
        lost_flags += cut.flags;
        let mut record_entity = entity(id);
        if let (false, Some(kids)) = (in_record.is_empty(), record_entity.children_mut()) {
            let set = in_record
                .iter()
                .map(|d| dictionary_record(d, &mut tables.lost))
                .collect();
            kids.push(attribute_record(set));
        }
        let with_block = |xml: String| match &block {
            Some(b) => crate::matdict::insert(xml, b).into_bytes(),
            None => xml.into_bytes(),
        };
        let mut rec = vec![
            record_entity,
            Record::string(0x32CC, &folder),
            // An image's own material is marked as such (§16.6).
            Record::u8(
                0x32CA,
                image_materials.contains(&material_ids.len().wrapping_sub(1)) as u8,
            ),
            Record::leaf(0x32CB, constants::archive_bytes("constant 0x32c8/0x32cb")),
        ];
        let pbr = pbr_of.get(&(material_ids.len() - 1)).copied();
        if let Some(p) = pbr {
            crate::archive_build_features::set_pbr_images(p, &folder, &mut doc);
        }
        let stored = carried.transparency(index, mat, pbr);
        // The document has no way to hold a value that is not a number.
        replaced_transparencies += usize::from(stored.is_some_and(|s| !s.value.is_finite()));
        if let Some(read) = carried.transparency_dropped(index, mat, pbr) {
            let (Material::Solid { opacity, .. } | Material::Textured { opacity, .. }) = mat;
            let written = archive_xml::trans_attrs_for(*opacity, pbr, None);
            replaced_transparencies +=
                usize::from((archive_xml::g17(read.value), read.flag) != written);
        }
        // The name the writer gives a textured material's image.
        let mut image_name = None;
        let owner = ConstOwner::Material(index);
        carried.placed_xml(XmlDocument::Material, owner, |_, _| true, placed);
        match mat {
            Material::Solid {
                rgba,
                opacity,
                colorize_type,
                ..
            } => {
                if rgba[3] != crate::stream_build::alpha_byte(*opacity) {
                    lost_alpha += 1;
                    alpha_subject = Some(index);
                }
                doc.set_entry(
                    &format!("materials/{folder}/material.xml"),
                    with_block(archive_xml::solid_material_xml(
                        row,
                        name,
                        [rgba[0], rgba[1], rgba[2]],
                        *opacity,
                        *colorize_type,
                        pbr,
                        stored,
                        carried.xml_value((XmlDocument::Material, "material", "type"), owner, 0),
                    )),
                );
            }
            Material::Textured {
                texture,
                applied_size_in,
                jpeg_quality,
                image_bytes,
                avg_rgba,
                colorized,
                texture_avg_rgba,
                colorize_type,
                opacity,
                ..
            } => {
                let ext = image_bytes
                    .as_deref()
                    .map(archive_xml::image_ext)
                    .unwrap_or("jpg");
                let texture_name = texture.clone().filter(|s| !s.is_empty());
                let file_name = texture_file_name(carried, index, mat, &folder).unwrap_or_default();
                let path = members[index]
                    .clone()
                    .unwrap_or_else(|| format!("materials/{folder}/{file_name}"));
                // A member in another folder is that material's to write.
                if let Some(b) = image_bytes {
                    if path.starts_with(&format!("materials/{folder}/")) {
                        doc.set_entry(&path, b.clone());
                    }
                }
                // An uncolorized texture with no stored average writes its
                // color as the average; grey only when it holds neither.
                let avg = avg_rgba
                    .or((!*colorized).then_some(*texture_avg_rgba).flatten())
                    .unwrap_or([128, 128, 128, 255]);
                // The second place is the image's average for a colourised
                // texture and the material's colour for any other.
                let second = texture_avg_rgba.unwrap_or(avg);
                // The color attributes have no alpha.
                if *colorized {
                    if avg[3] != 255 {
                        lost_alpha += 1;
                        alpha_subject = Some(index);
                    }
                } else if avg_rgba.is_some() && texture_avg_rgba.is_some_and(|c| c[3] != 255) {
                    // Without a first color the second is written as
                    // `avgColor`, which holds its alpha.
                    lost_alpha += 1;
                    alpha_subject = Some(index);
                }
                let (color, image_average) = if *colorized {
                    (avg, second)
                } else {
                    (second, avg)
                };
                doc.set_entry(
                    &format!("materials/{folder}/material.xml"),
                    with_block(archive_xml::textured_material_xml(
                        row,
                        name,
                        &folder,
                        texture_name.as_deref().unwrap_or(&file_name),
                        // The name as read, which need not be the entry's.
                        carried.stored_file_name(index, mat).unwrap_or(&file_name),
                        &path,
                        [color[0], color[1], color[2]],
                        image_average,
                        *colorized,
                        applied_size_in.unwrap_or((1.0, 1.0)),
                        *opacity,
                        *colorize_type,
                        pbr,
                        stored,
                        constants::xml_value(XmlDocument::Material, "image", "id"),
                    )),
                );
                if let Some(q) = jpeg_quality {
                    rec.push(Record::u32(0x32CD, *q));
                } else if let Some((key, q)) =
                    (carried.shared_quality(index)).filter(|_| ext == "jpg")
                {
                    rec.push(Record::u32(0x32CD, q));
                    placed.insert(key);
                } else if ext == "jpg" {
                    rec.push(Record::u32(0x32CD, 70));
                }
                image_name = Some(file_name);
            }
        }
        if let Some(jpeg) = carried.material_preview(index) {
            let own = format!("materials/{folder}/");
            let slot_entries: Vec<String> = pbr
                .into_iter()
                .flat_map(|p| {
                    [&p.metallic, &p.roughness, &p.normal, &p.occlusion]
                        .into_iter()
                        .flatten()
                        .map(|t| crate::archive_build_features::slot_entry(&t.path, &folder))
                })
                .collect();
            let slot_names = slot_entries.iter().filter_map(|e| e.strip_prefix(&own));
            let names = image_name.as_deref().into_iter().chain(slot_names);
            rec.extend(preview_item(&mut doc, &folder, names, jpeg));
        }
        // The hatch pattern the material uses (`0x32cf`), last.
        if let Some(&h) = hatch_of.get(&(material_ids.len() - 1)) {
            rec.push(Record::narrow(0x32CF, tables.hatch_ids[h]));
        }
        material_records.push(Record::kids(0x32C8, rec));
    }
    for (slot, index) in &model.material_links {
        if let Some(&id) = material_ids.get(*index) {
            tables.material_of_slot.insert(*slot, id);
        }
    }

    // ---- layers
    let mut layer_ids = Vec::with_capacity(model.layers.len());
    let mut layer_records = Vec::with_capacity(model.layers.len());
    for (l, folder) in layers.iter().zip(layer_folders) {
        replaced_transparencies += usize::from(
            carried
                .layer_colour(layer_ids.len(), l)
                .is_some_and(|s| !s.opacity.is_finite()),
        );
        let [own, colour] = claims.layer(layer_ids.len());
        let id = ids.keep_object(own);
        let colour_id = ids.keep_object(colour);
        layer_ids.push(id);
        let owner = ConstOwner::Layer(layer_ids.len() - 1);
        carried.placed_xml(XmlDocument::LayerMaterial, owner, |_, _| true, placed);
        let constants = ["type", "hasTexture", "colorizeType"].map(|attribute| {
            let place = (XmlDocument::LayerMaterial, "material", attribute);
            carried.xml_value(place, owner, 0)
        });
        let xml = archive_xml::layer_material_xml(
            row,
            &l.name,
            [l.rgba[0], l.rgba[1], l.rgba[2]],
            carried.layer_colour(layer_ids.len() - 1, l),
            constants,
        );
        let xml = match carried.layer_dictionaries(owner) {
            Some(block) => crate::matdict::insert(xml, block),
            None => xml,
        };
        doc.set_entry(
            &format!("materials/{folder}/material.xml"),
            xml.into_bytes(),
        );
        let mut colour = vec![
            entity(colour_id),
            Record::string(0x32CC, &folder),
            Record::leaf(
                0x32CA,
                constants::archive_bytes("constant 0x3c8f/0x32c8/0x32ca"),
            ),
            Record::leaf(0x32CB, constants::archive_bytes("constant 0x32c8/0x32cb")),
        ];
        if let Some(jpeg) = carried.layer_preview(layer_ids.len() - 1) {
            colour.push(preview_record(&mut doc, &folder, jpeg));
        }
        let layer_attrs = tables.attributes(crate::Owner::Layer(layer_ids.len() - 1), Vec::new());
        layer_records.push(Record::kids(
            0x3C8C,
            vec![
                entity_with(id, layer_attrs),
                Record::string(0x3C8D, &l.name),
                Record::u8(0x3C8E, (!l.visible) as u8),
                Record::kids(0x3C8F, vec![Record::kids(0x32C8, colour)]),
                Record::u32(0x3C90, 0),
            ],
        ));
    }
    tables.layer_of_slot.insert(0, None);
    for (slot, index) in &model.layer_links {
        tables.layer_of_slot.insert(
            *slot,
            if *index == 0 {
                None
            } else {
                layer_ids.get(*index).copied()
            },
        );
    }

    // ---- fonts
    let mut fonts = model.fonts.clone();
    if fonts.is_empty() {
        fonts.push(crate::Font::default());
    }
    let font_records: Vec<Record> = fonts
        .iter()
        .enumerate()
        .map(|(i, f)| {
            // The default font made here has no id.
            let held = model.fonts.get(i).map(|_| claims.font(i));
            let id = ids.keep_object(held.unwrap_or_default());
            tables.font_ids.push(id);
            Record::kids(
                0x5014,
                vec![
                    entity(id),
                    Record::string(0x5015, &f.family),
                    Record::u8(0x5016, f.bold as u8),
                    Record::u8(0x5017, f.italic as u8),
                    Record::u32(0x5018, f.size_pt),
                    Record::u8(0x5019, f.model_height as u8),
                    Record::f64(0x501A, f.height_in()),
                ],
            )
        })
        .collect();
    tables.default_font = tables.font_ids[0];

    // ---- definitions: container ids first, so instances anywhere link
    for (i, d) in model.definitions.iter().enumerate() {
        let cid = ids.keep_object(claims.definition(i));
        tables.container_of_def.push(cid);
        if let Some(mi) = d.map_index {
            tables.container_of_defref.insert(mi as u32, cid);
        }
    }
    for (defref, index) in &model.definition_links {
        if let Some(&cid) = tables.container_of_def.get(*index) {
            tables.container_of_defref.entry(*defref).or_insert(cid);
        }
    }

    // ---- styles and scenes get ids now (scenes refer to styles, styles
    // list their scenes).
    let mut styles: Vec<crate::Style> = model.styles.clone();
    if styles.is_empty() {
        styles.push(crate::Style {
            name: "[Default Style]".into(),
            description: String::new(),
            guid: String::new(),
            settings: model
                .rendering
                .clone()
                .unwrap_or_else(RenderingOptions::sketchup_default),
            watermarks: model.watermarks.clone(),
            strokes: None,
            items: Vec::new(),
        });
    }
    // A style keeps one identifier: the current settings name the active
    // style by it.
    for s in styles.iter_mut() {
        if guid_bytes(&s.guid).is_none() {
            s.guid = random_guid(&mut seed)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
        }
    }
    // A style of the model keeps its id; the default one made here has
    // none.
    let style_ids: Vec<u64> = (0..styles.len())
        .map(|i| ids.keep_object(claims.style(i)))
        .collect();
    let active_style = model
        .active_style
        .filter(|&i| i < styles.len())
        .unwrap_or(0);
    let scene_ids: Vec<u64> = (0..model.scenes.len())
        .map(|i| ids.keep_object(claims.scene(i)))
        .collect();
    let style_index_of_name: HashMap<&str, usize> = styles
        .iter()
        .enumerate()
        .map(|(i, s)| (s.name.as_str(), i))
        .collect();
    let scene_style = |s: &Scene| -> usize {
        s.style
            .as_deref()
            .and_then(|n| style_index_of_name.get(n).copied())
            .unwrap_or(active_style)
    };

    // ---- entity containers
    // The model's own dictionaries: `ModelProperties` under the model
    // record, the rest with the root entity container (§16.8), as a
    // stream-container file keeps them apart. A model without them takes a
    // `GeoReference` built from its settings and the properties of a
    // new document.
    let own = tables
        .dicts
        .remove(&crate::Owner::Model)
        .unwrap_or_default();
    tables.count_cut(crate::Owner::Model);
    let (mut properties, mut rest): (Vec<_>, Vec<_>) = own
        .into_iter()
        .partition(|d| d.dictionary.name == "ModelProperties");
    // From revision 11 the properties say whether the model is live; a 2017
    // model's lack the entry, which SketchUp adds as false, in key order.
    // Before, they do not hold it.
    for Held { dictionary: d, .. } in &mut properties {
        if !row.has(IS_LIVE) {
            d.entries.retain(|(k, _)| k != "IsLive");
        } else if !d.entries.iter().any(|(k, _)| k == "IsLive") {
            let at = d
                .entries
                .iter()
                .position(|(k, _)| k.as_str() > "IsLive")
                .unwrap_or(d.entries.len());
            d.entries
                .insert(at, ("IsLive".into(), crate::Value::Bool(false)));
        }
    }
    // A model built without dictionaries takes a `GeoReference` from its
    // geo-location settings; one read from a file holds its own.
    if model.dictionaries.is_empty() {
        rest.extend(geo_reference(model).map(Held::new));
    }
    let geo_attrs = if rest.is_empty() && !tables.empty_sets.contains(&crate::Owner::Model) {
        None
    } else {
        tables.dicts.insert(crate::Owner::Model, rest);
        tables.attributes(crate::Owner::Model, Vec::new())
    };
    let mut thumbnail_names_taken = FolderNames::default();
    // The names as a reader gives them out, by the definitions alone.
    let mut thumbnail_names_found = FolderNames::default();
    let thumbnail_paths_read: HashSet<String> = (0..model.definitions.len())
        .filter_map(|i| carried.thumbnail_name(i).map(str::to_string))
        .collect();
    let mut previews_left_out = 0usize;
    // The thumbnail entries named so far, and the names read, which no
    // other thumbnail takes.
    let mut thumbnail_members: HashMap<String, &[u8]> = HashMap::new();
    for name in (0..model.definitions.len()).filter_map(|i| carried.thumbnail_name(i)) {
        let stem = name.trim_start_matches("thumbnails/");
        let stem = stem.rsplit_once('.').map_or(stem, |x| x.0);
        Taken::take(&mut thumbnail_names_taken, stem.to_lowercase());
    }
    let mut jpegs_left_out = 0usize;
    let model_own: Vec<Record> = properties
        .iter()
        .map(|d| dictionary_record(d, &mut tables.lost))
        .collect();
    let mut def_records = Vec::with_capacity(model.definitions.len());
    // Each definition after the definitions it places, as SketchUp writes
    // them: SketchUp's web app drops a definition that places one written
    // after it.
    let definition_order = crate::stream_build::definition_order(model)?;
    for &i in &definition_order {
        let d = &model.definitions[i];
        let run = d
            .map_index
            .and_then(|m| tables.run_of_map.get(&m))
            .map(|&r| &model.geometry[r]);
        let empty = GeometryRun {
            start: 0,
            end: 0,
            top_level: 0,
            frame: None,
            def_index: d.map_index,
            topology: Default::default(),
            resolved: (0, 0),
            mesh: Default::default(),
            placed: vec![],
            curve_members: vec![],
            sections: vec![],
            curves: vec![],
            guide_points: vec![],
            polylines: vec![],
            images: vec![],
            active_section: None,
            relationships: vec![],
            container_flags: None,
        };
        let run = run.unwrap_or(&empty);
        let container_id = tables.container_of_def[i];
        let def_attrs = tables.attributes(crate::Owner::Definition(i), Vec::new());
        // The preview image: an entry named after the definition
        // (§16.5), a PNG or a JPEG, named in the record; a name unsafe
        // as a path, or one taken, gets another. Every definition takes
        // a name, preview or not, so that a reader can assign the names
        // the same way when the record is missing.
        let name = entry_name(&d.name, &mut thumbnail_names_taken);
        let read_name = carried.thumbnail_name(i);
        // A definition read without the record has its image, if any, in the
        // entry a reader looks for, which no other definition may hold.
        let found = format!(
            "thumbnails/{}.png",
            entry_name(&d.name, &mut thumbnail_names_found)
        );
        let bare = tables.absent.lacks_preview(i)
            && d.thumbnail.as_ref().is_none_or(|bytes| {
                !thumbnail_paths_read.contains(&found)
                    && thumbnail_members.get(&found).is_none_or(|b| *b == bytes)
            });
        let mut thumbnail_kids = vec![Record::kids(
            0x251D,
            vec![camera_record(
                d.thumbnail_camera.as_ref().unwrap_or(&thumbnail_camera()),
                carried.camera_byte(Site::Definition(i)),
            )],
        )];
        match &d.thumbnail {
            Some(bytes) if matches!(archive_xml::image_type(bytes), 1 | 4) => {
                // The name read, unless another image took it.
                let path = (bare.then_some(found.as_str()).or(read_name))
                    .filter(|p| thumbnail_members.get(*p).is_none_or(|b| *b == bytes))
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        format!("thumbnails/{name}.{}", archive_xml::image_ext(bytes))
                    });
                thumbnail_members.insert(path.clone(), bytes);
                doc.set_entry(&path, bytes.clone());
                let mut image = vec![
                    Record::u32(0x2329, archive_xml::image_type(bytes)),
                    Record::string(0x232A, &path),
                ];
                if archive_xml::image_type(bytes) == 1 {
                    image.push(Record::leaf(
                        0x232C,
                        constants::archive_bytes("constant 0x251c/0x251e/0x2328/0x232c"),
                    ));
                }
                thumbnail_kids.push(Record::kids(0x251E, vec![Record::kids(0x2328, image)]));
            }
            Some(_) => previews_left_out += 1,
            None => {}
        }
        let cont = container(
            run,
            d.map_index.and_then(|m| tables.run_of_map.get(&m).copied()),
            model,
            &mut tables,
            &mut ids,
            &mut seed,
            false,
            def_attrs,
            container_id,
        );
        repeats.check()?;
        let guid = guid_bytes(&d.guid).unwrap_or_else(|| random_guid(&mut seed));
        let b = &d.behavior;
        def_records.push(Record::kids(
            0x157C,
            vec![
                cont,
                Record::leaf(0x157D, guid.to_vec()),
                Record::string(0x157E, &d.name),
                Record::string(0x157F, &d.description),
                Record::string(0x1580, &d.source_path),
                Record::u8(0x1582, d.flag as u8),
            ]
            .into_iter()
            .chain(
                tables
                    .procedure_of_def
                    .get(&i)
                    .map(|&at| &model.features.procedures[at])
                    .map(|p| {
                        Record::kids(
                            0x1588,
                            vec![Record::kids(
                                0x7EC2,
                                vec![
                                    Record::string(0x7EC3, &p.name),
                                    Record::u32(0x7EC4, p.version),
                                    Record::u32(0x7EC5, p.flags),
                                    Record::string(0x7EC6, &p.parameters),
                                ]
                                .into_iter()
                                .filter(|r| r.tag != 0x7EC6 || !carried.values.bare_procedure(i))
                                .collect(),
                            )],
                        )
                    }),
            )
            .chain([
                Record::u32(
                    0x1583,
                    match d.kind {
                        DefinitionKind::Component => 0,
                        DefinitionKind::Group => 1,
                        DefinitionKind::Image => 2,
                    },
                ),
                Record::u32(0x1581, d.timestamp),
                behavior_record(b),
            ])
            .chain(
                (!bare).then(|| Record::kids(0x1585, vec![Record::kids(0x251C, thumbnail_kids)])),
            )
            .collect(),
        ));
    }
    let root_run = model.geometry.iter().find(|r| r.def_index.is_none());
    let empty_root = GeometryRun {
        start: 0,
        end: 0,
        top_level: 0,
        frame: None,
        def_index: None,
        topology: Default::default(),
        resolved: (0, 0),
        mesh: Default::default(),
        placed: vec![],
        curve_members: vec![],
        sections: vec![],
        curves: vec![],
        guide_points: vec![],
        polylines: vec![],
        images: vec![],
        active_section: None,
        relationships: vec![],
        container_flags: None,
    };
    let root_id = ids.fresh();
    let root = container(
        root_run.unwrap_or(&empty_root),
        model
            .geometry
            .iter()
            .position(|r| r.def_index.is_none())
            .filter(|_| root_run.is_some()),
        model,
        &mut tables,
        &mut ids,
        &mut seed,
        true,
        geo_attrs,
        root_id,
    );
    repeats.check()?;
    #[cfg(test)]
    HOLDER_ENTRIES.set(tables.holders.values().map(Vec::len).sum());

    // ---- styles: records and documents. Each distinct watermark (by
    // name and image) gets one `0x2ee0` record and one id, and each distinct
    // image one archive member; a style record lists its watermarks' ids in
    // `0x6b70`.
    let mut wm_entries: HashMap<(String, String), u64> = HashMap::new(); // (name, path) -> id
    let mut wm_members: HashMap<Vec<u8>, String> = HashMap::new(); // image -> path
    let mut wm_taken = FolderNames::default();
    let mut watermark_paths = |doc: &mut ArchiveDocument,
                               ids: &mut Ids,
                               ws: &[Watermark]|
     -> Result<Vec<(usize, String, u64)>, Error> {
        ws.iter()
            .enumerate()
            .filter_map(|(i, w)| {
                let Some(bytes) = w.image_bytes.as_ref() else {
                    doc.notes
                        .push(crate::note::watermark_without_image(&w.name));
                    return None;
                };
                let path = match wm_members.get(bytes) {
                    Some(p) => {
                        if let Err(e) = repeats.charge(1, p.len()) {
                            return Some(Err(e));
                        }
                        p.clone()
                    }
                    None => {
                        // The member takes what follows the last colon.
                        let name = w.name.rsplit(':').next().unwrap_or_default();
                        let base = entry_name(name, &mut wm_taken);
                        let p = format!("watermarks/{base}.{}", archive_xml::image_ext(bytes));
                        doc.set_entry(&p, bytes.clone());
                        wm_members.insert(bytes.clone(), p.clone());
                        p
                    }
                };
                let id = *wm_entries
                    .entry((w.name.clone(), path.clone()))
                    .or_insert_with(|| ids.keep_object(claims.watermark(w)));
                Some(Ok((i, path, id)))
            })
            .collect()
    };
    // What the style documents take from the current view. A named style's
    // document holds the default fill style off and the plain hatch in
    // black (`corpus/2027/n-base.skp`).
    let view = model.rendering.as_ref();
    let default_ro = RenderingOptions::sketchup_default();
    // The settings the view's rendering record is written from.
    let view_ro = view.unwrap_or(&default_ro);
    let black = RenderHatch::default();
    let named_view = archive_xml::ViewSettings {
        section_fill: view_ro.section_fill == Some(true),
        section_fill_color: view_ro.section_fill_color.unwrap_or([0, 0, 0, 255]),
        hatch: &black,
        hatch_item: None,
        hatch_texture: carried.xml_value(
            (
                XmlDocument::CurrentStyle,
                "hatch_pattern_settings",
                "hasTexture",
            ),
            ConstOwner::File,
            0,
        ),
        default_fill_style: false,
    };
    let holds_hatch = row.style_item(7019) != crate::builds::Held::No;
    // A hatch is written in the section fill colour, as its record is
    // (§16.22, `corpus/2027/g-render-hatch.skp`); without one the current
    // document holds the default block, black under any fill colour
    // (`corpus/2027/j-sec-fillcolor.skp`).
    let fill = named_view.section_fill_color;
    let hatch = model.features.render_hatch.as_ref();
    if hatch.is_some_and(|h| h.color != fill) {
        doc.notes.push(Note::new(NoteKind::SectionHatchColor,
            "the section hatch of the display settings names a color other than the section fill color; the fill color is written".to_string(),
        ));
    }
    let view_hatch = hatch.map_or_else(RenderHatch::default, |h| RenderHatch {
        color: fill,
        ..h.clone()
    });
    let current_view = archive_xml::ViewSettings {
        hatch: &view_hatch,
        default_fill_style: view_ro.default_section_fill_style == Some(true),
        ..named_view
    };
    let mut style_records = Vec::with_capacity(styles.len());
    let mut style_folders = FolderNames::default();
    let mut active_xml = String::new();
    for (i, s) in styles.iter().enumerate() {
        let guid = guid_bytes(&s.guid).unwrap_or_else(|| random_guid(&mut seed));
        let wms = watermark_paths(&mut doc, &mut ids, &s.watermarks)?;
        let wm_ids: Vec<u64> = wms.iter().map(|w| w.2).collect();
        let images = watermark_images(carried, Some(i), s.watermarks.len());
        let mut written_wms = HashSet::new();
        let wms: Vec<archive_xml::WatermarkEntry<'_>> = wms
            .into_iter()
            .map(|(k, path, _)| {
                let (file, id) = images[k];
                let place = (XmlDocument::ListStyle, "screenimage", "info_found");
                let found = carried.xml_value(place, ConstOwner::Style(i), k as u32);
                written_wms.insert(k);
                (carried.timed(&s.watermarks[k]), path, file, id, found)
            })
            .collect();
        carried.placed_xml(
            XmlDocument::ListStyle,
            ConstOwner::Style(i),
            |element, k| match element {
                "screenimage" => written_wms.contains(&k),
                _ => holds_hatch,
            },
            placed,
        );
        let folder = entry_name(&s.name, &mut style_folders);
        // A style's settings are written as the model holds them, the
        // active style's too, which may differ from the current ones
        // (§16.14). A style read without its style document holds no settings of
        // its own; one whose document holds only zeros looks the same, so
        // the reader's list tells them apart.
        let no_document = !carried.has_document(&s.name)
            && s.settings == crate::RenderingOptions::default()
            && s.items.is_empty()
            && s.strokes.is_none();
        let settings = if i == active_style && no_document {
            model.rendering.as_ref().unwrap_or(&s.settings)
        } else {
            &s.settings
        };
        let document = |settings: &RenderingOptions,
                        view: Option<archive_xml::ViewSettings<'_>>| {
            archive_xml::style_xml(
                row,
                &s.name,
                &s.description,
                settings,
                &wms,
                &s.items,
                s.strokes.as_ref(),
                view,
                carried.old_colours(Some(i)),
                carried.values.own_items(i),
            )
        };
        let place = (XmlDocument::ListStyle, "item[7019]", "");
        let named_view = archive_xml::ViewSettings {
            hatch_item: Some(carried.xml_value(place, ConstOwner::Style(i), 0)),
            ..named_view
        };
        let xml = document(settings, Some(named_view));
        // The modified flag compares the style's own settings as they are
        // written: the default fill style off, as `named_view` writes it.
        // This document is not written, so what it drops is not counted.
        if i == active_style {
            let mut written = settings.clone();
            written.default_section_fill_style = Some(false);
            active_xml = archive_xml::counting(|| document(&written, None)).0;
        }
        doc.set_entry(&format!("styles/{folder}/style.xml"), xml.into_bytes());
        stroke_entries(&mut doc, &folder, s.strokes.as_ref(), repeats)?;
        let mut record = vec![
            entity(style_ids[i]),
            Record::leaf(0x6B6D, guid.to_vec()),
            Record::string(0x6B6E, carried.style_text(i)),
            Record::string(0x6B6F, &folder),
        ];
        if !carried.values.bare_style(i) {
            record.push(Record::id_list(0x6B70, &wm_ids));
        }
        style_records.push(Record::kids(0x6B6C, record));
    }
    // The current settings: the active style's identity with `_1`.
    let current = &styles[active_style];
    let current_name = format!("{}_1", current.name);
    // The record's own GUID where it had one (rulings R3.14), else the
    // active style's.
    let current_guid = (carried.current_guid())
        .or_else(|| guid_bytes(&current.guid))
        .unwrap_or_else(|| random_guid(&mut seed));
    let current_images = watermark_images(carried, None, model.watermarks.len());
    let mut written_wms = HashSet::new();
    let current_wms: Vec<archive_xml::WatermarkEntry<'_>> =
        watermark_paths(&mut doc, &mut ids, &model.watermarks)?
            .into_iter()
            .map(|(k, path, _)| {
                let (file, id) = current_images[k];
                let place = (XmlDocument::CurrentStyle, "screenimage", "info_found");
                let found = carried.xml_value(place, ConstOwner::File, k as u32);
                written_wms.insert(k);
                (carried.timed(&model.watermarks[k]), path, file, id, found)
            })
            .collect();
    carried.placed_xml(
        XmlDocument::CurrentStyle,
        ConstOwner::File,
        |element, k| match element {
            "screenimage" => written_wms.contains(&k),
            _ => holds_hatch,
        },
        placed,
    );
    let current_name_default = current_name.clone();
    let current_style = model.features.current_style.as_ref();
    let current_name = current_style.map_or(current_name, |c| c.name.clone());
    let current_folder = entry_name(&current_name, &mut style_folders);
    // The record's name is its folder's: a name another folder has, or
    // one a folder name cannot hold, is written changed.
    if let Some(c) = current_style.filter(|c| c.name != current_folder) {
        doc.notes.push(Note::new(
            NoteKind::CurrentSettingsRenamed,
            format!(
                "the current-settings record is written as {current_folder}: its name {} is a \
             folder of the archive already, or holds a character a folder name cannot",
                c.name
            ),
        ));
    }
    // The current-settings document carries the style's own name; only
    // its folder ends in `_1`. Its settings and items may differ from the
    // active style's (§16.14), so a model read from the 2026 container
    // keeps the stored ones while its current settings are as read.
    // Otherwise the current settings make the document, with the active
    // style's items and strokes. Its item 1016 is the dashes switch of the
    // current settings (`n-ro-dashes-off`, §16.10), and item 7010 whether
    // either hidden switch is on.
    let with_switches = |r: Option<&RenderingOptions>| {
        let mut items = current.items.clone();
        let Some(r) = r else {
            return items;
        };
        let hidden = r.hidden_geometry || r.hidden_objects;
        for (id, on) in [(1016, r.dashes), (7010, Some(hidden))] {
            let Some(on) = on else {
                continue;
            };
            let value = crate::StyleValue::Bool(on);
            match items.iter_mut().find(|i| i.id == id) {
                Some(it) => it.value = value,
                None => items.push(crate::StyleItem { id, value }),
            }
        }
        items
    };
    let stored = carried.unedited(view, hatch);
    let (current_settings, current_items, current_strokes) = match stored {
        Some(w) => (&w.settings, w.items.clone(), w.strokes.as_ref()),
        None => (
            model.rendering.as_ref().unwrap_or(&current.settings),
            with_switches(model.rendering.as_ref()),
            current.strokes.as_ref(),
        ),
    };
    let own_items = (carried.values).current_items(stored.is_some(), active_style);
    let current_xml = |settings: &RenderingOptions,
                       items: &[crate::StyleItem],
                       strokes: Option<&crate::Strokes>| {
        archive_xml::style_xml(
            row,
            current_style
                .filter(|c| c.name != current_name_default)
                .map_or(&current.name, |c| &c.name),
            current_style.map_or(&current.description, |c| &c.description),
            settings,
            &current_wms,
            items,
            strokes,
            Some(current_view),
            carried.old_colours(None),
            own_items,
        )
    };
    let written = current_xml(current_settings, &current_items, current_strokes);
    // A stream file's current style as read (rulings R14.1), once the
    // display settings or the active style changed, and a GUID of the
    // record's own once its owner changed: counted where the write loses
    // them. Compared alone, never written: not counted as dropped text.
    let mut working_replaced = 0;
    if let Some(w) = (carried.working_read()).filter(|w| w.stream.is_some() && stored.is_none()) {
        let as_read = w.as_read.as_ref().unwrap_or(&current.settings);
        let ((replay, before), _) = archive_xml::counting(|| {
            (
                current_xml(&w.settings, &w.items, w.strokes.as_ref()),
                current_xml(
                    as_read,
                    &with_switches(Some(as_read)),
                    current.strokes.as_ref(),
                ),
            )
        });
        working_replaced +=
            crate::archive_settings::style_item_lost(&replay, &written, &before) as usize;
    }
    working_replaced += carried
        .current_guid_dropped()
        .is_some_and(|g| g != current_guid) as usize;
    if working_replaced > 0 {
        doc.notes.push(crate::carried::replaced_note(
            crate::CarriedFamily::WorkingStyle,
            working_replaced,
        ));
    }
    // The modified flag (§16.14): while the current settings are as read,
    // the value the model holds, and raised where the active style's own
    // settings are no longer as read. After an edit of the settings it is
    // whether a style setting is apart from the active style, and the
    // caller's flag forces
    // it only when the caller raised it: a flag already set as read is no
    // word of the caller's, so the flag follows
    // the settings and an edit back clears it.
    let given = current_style.map_or(model.style_modified, |c| c.modified);
    let held = model.modified_flag();
    let modified = match carried.edited(view) {
        Some(w) if given && !w.modified_as_read => true,
        Some(w) => {
            // Compared alone, never written: not counted.
            let (before, _) = archive_xml::counting(|| match &w.as_read {
                Some(r) => current_xml(r, &with_switches(Some(r)), current.strokes.as_ref()),
                None => current_xml(&w.settings, &w.items, w.strokes.as_ref()),
            });
            crate::archive_settings::style_setting_differs(&written, &active_xml, &before)
        }
        None => {
            // The active style's own settings, apart from those read. Its
            // default fill style is never written, so it takes no part.
            held || carried.active_style(active_style).is_some_and(|read| {
                styles.get(active_style).is_some_and(|s| {
                    let mut own = s.settings.clone();
                    own.default_section_fill_style = read.default_section_fill_style;
                    !own.same_bits(read)
                })
            })
        }
    };
    doc.set_entry(
        &format!("styles/{current_folder}/style.xml"),
        written.into_bytes(),
    );
    stroke_entries(&mut doc, &current_folder, current_strokes, repeats)?;
    let style_section = Record::kids(
        0x0206,
        vec![Record::kids(
            0x6978,
            vec![
                Record::kids(0x6979, style_records),
                Record::narrow(0x697A, style_ids[active_style]),
                Record::kids(
                    0x697B,
                    vec![Record::kids(
                        0x6B6C,
                        vec![
                            Record::leaf(0x6B6D, current_guid.to_vec()),
                            Record::string(0x6B6E, carried.current_text()),
                            Record::string(0x6B6F, &current_folder),
                        ],
                    )],
                ),
                Record::u8(0x697C, modified as u8),
            ],
        )],
    );

    // Every watermark record (`0x0203`): the styles' and the current
    // view's, one per distinct watermark (name and image), in first-use
    // order.
    let mut all_wms: Vec<(Watermark, String, u64)> = Vec::new();
    let mut recorded = HashSet::new();
    for w in styles
        .iter()
        .flat_map(|s| s.watermarks.iter())
        .chain(model.watermarks.iter())
    {
        let Some(bytes) = w.image_bytes.as_ref() else {
            continue;
        };
        let Some(path) = wm_members.get(bytes) else {
            continue;
        };
        if let Some(id) = wm_entries.get(&(w.name.clone(), path.clone())) {
            if recorded.insert(*id) {
                all_wms.push((w.clone(), path.clone(), *id));
            }
        }
    }
    let mut wm_records = Vec::new();
    // The archive members a record has named so far.
    let mut wm_named: HashSet<&str> = HashSet::new();
    for (w, path, wm_id) in &all_wms {
        let (fitting, stretch) = archive_xml::fitting_of(w);
        let bytes = w.image_bytes.as_deref().unwrap_or(&[]);
        let wm_id = *wm_id;
        // A member is named with its image type once, by its path alone
        // after that (§16.14).
        let image = if wm_named.insert(path) {
            Record::kids(
                0x2328,
                vec![
                    Record::u32(0x2329, archive_xml::image_type(bytes)),
                    Record::string(0x232A, path),
                ],
            )
        } else {
            Record::string(0x232D, path)
        };
        let bare = carried.values.bare_watermark(w);
        wm_records.push(Record::kids(
            0x2EE0,
            vec![
                entity(wm_id),
                Record::string(0x2EE1, &w.source_file),
                Record::leaf(0x2EE2, constants::archive_bytes("constant 0x2ee0/0x2ee2")),
                Record::u32(0x2EE3, carried.watermark_record_time(w)),
                Record::string(0x2EE4, &w.name),
                Record::u32(0x2EE5, w.position),
                Record::kids(0x2EE6, vec![image]),
                Record::u8(0x2EE7, w.tiled as u8),
                Record::u8(0x2EE8, w.stretched as u8),
                Record::u8(0x2EE9, w.keep_aspect_ratio as u8),
                Record::u32(0x2EEE, fitting),
                Record::u32(0x2EEF, stretch),
                Record::u8(0x2EEA, w.background as u8),
                Record::f64(0x2EEB, w.scale),
                Record::u8(0x2EEC, w.mask as u8),
                Record::f64(0x2EED, w.blend),
            ]
            .into_iter()
            .filter(|r| !(bare && matches!(r.tag, 0x2EEE | 0x2EEF)))
            .collect(),
        ));
    }
    let watermark_section = Record::kids(
        0x0203,
        vec![Record::kids(
            0x2CEC,
            vec![
                Record::kids(0x2CED, wm_records),
                // Set where the view has a background watermark (§16.14,
                // **candidate**: whether it counts them is not known).
                Record::u32(0x2CEE, model.watermarks.iter().any(|w| w.background) as u32),
            ],
        )],
    );

    // ---- scenes
    let mut scene_thumbnail_names_taken = FolderNames::default();
    // Matched photos (§16.15 `0x0201`): one record per scene that has
    // one, its image an archive entry, named by the scene's `0x7156`.
    let mut photo_records = Vec::new();
    let mut photo_ids: Vec<Option<u64>> = Vec::with_capacity(model.scenes.len());
    let mut photo_names = FolderNames::default();
    for (k, s) in model.scenes.iter().enumerate() {
        let Some(p) = &s.match_photo else {
            photo_ids.push(None);
            continue;
        };
        let id = ids.keep_object(claims.photo(k));
        photo_ids.push(Some(id));
        let stem = p
            .path
            .rsplit(['/', '\\'])
            .next()
            .and_then(|f| f.rsplit_once('.').map(|x| x.0).or(Some(f)))
            .filter(|f| !f.is_empty())
            .unwrap_or(&s.name);
        let mut image = Vec::new();
        if !p.image.is_empty() {
            let path = format!(
                "matched_photos/{}.{}",
                entry_name(stem, &mut photo_names),
                archive_xml::image_ext(&p.image)
            );
            doc.set_entry(&path, p.image.clone());
            image.push(Record::kids(
                0x2AFB,
                vec![Record::kids(
                    0x2328,
                    vec![
                        Record::u32(0x2329, archive_xml::image_type(&p.image)),
                        Record::string(0x232A, &path),
                    ],
                )],
            ));
        }
        let points: Vec<f64> = p.points.iter().flatten().copied().collect();
        let mut desc = vec![
            Record::string(0x2AF9, &p.path),
            Record::leaf(0x2AFA, constants::archive_bytes("constant 0x2af8/0x2afa")),
        ];
        desc.extend(image);
        desc.extend([
            Record::u32(0x2AFC, p.width),
            Record::u32(0x2AFD, p.height),
            Record::leaf(0x2AFE, constants::archive_bytes("constant 0x2af8/0x2afe")),
            Record::u32(0x2AFF, p.time),
        ]);
        photo_records.push(Record::kids(
            0x2904,
            vec![
                entity(id),
                Record::kids(0x2905, vec![Record::kids(0x2AF8, desc)]),
                Record::leaf(0x2906, constants::archive_bytes("constant 0x2904/0x2906")),
                Record::f64(0x2907, p.scale),
                Record::f64s_of(0x2908, &points),
                Record::leaf(0x2909, constants::archive_bytes("constant 0x2904/0x2909")),
                Record::leaf(0x290A, constants::archive_bytes("constant 0x2904/0x290a")),
                Record::leaf(0x290B, constants::archive_bytes("constant 0x2904/0x290b")),
            ],
        ));
    }
    // The document names a photo in `0x0202`: the only one observed.
    let current_photo = photo_ids.iter().rev().flatten().next().copied();
    let unsaved = model.unsaved_environments();
    let scene_records: Vec<Record> = model
        .scenes
        .iter()
        .enumerate()
        .map(|(k, s)| {
            // Only the builds with `0x715b` save the environment property on
            // every page; before, the mask is kept as it is.
            let bits = model.newer_scene_word(k, row.has(PAGE_715B), &unsaved);
            let mut kids = vec![
                Record::kids(
                    0x6F54,
                    vec![
                        entity(scene_ids[k]),
                        Record::string(0x6F55, &s.name),
                        Record::string(0x6F56, &s.description),
                    ],
                ),
                Record::u32(0x7149, bits),
            ];
            if let Some(c) = &s.camera {
                let byte = carried.camera_byte(Site::Scene(k));
                kids.push(Record::kids(0x714A, vec![camera_record(c, byte)]));
            }
            if bits
                & (SceneProperties::HIDDEN_GEOMETRY
                    | SceneProperties::HIDDEN_GEOMETRY_2
                    | SceneProperties::HIDDEN_OBJECTS)
                != 0
            {
                let hidden: Vec<u64> = s
                    .hidden_entities
                    .iter()
                    .filter_map(|p| tables.id_of_pid.get(p).copied())
                    .collect();
                kids.push(Record::id_list(0x714B, &hidden));
            }
            // A scene that saves no style names none, as a Match Photo
            // scene holds it (§16.15).
            if s.style.is_some() || s.saved.has(SceneProperties::STYLE_AND_FOG) {
                kids.push(Record::narrow(0x714C, style_ids[scene_style(s)]));
            }
            if let Some(r) = &s.rendering {
                let sketchy = styles[scene_style(s)].strokes.is_some();
                let paint = carried.paint_flag(Site::Scene(k));
                let record = rendering_record(r, sketchy, None, false, paint, &[], &[]);
                kids.push(Record::kids(0x714D, vec![record]));
            }
            if let Some(sh) = &s.shadows {
                kids.push(Record::kids(0x714E, vec![shadow_record(sh)]));
            }
            if bits & 512 != 0 {
                kids.push(Record::kids(
                    0x715B,
                    vec![
                        Record::u8(0x7B0F, 0),
                        Record::u8(0x7B10, 0),
                        Record::leaf(0x7B11, constants::archive_bytes("constant 0x715b/0x7b11")),
                        Record::leaf(0x7B12, constants::archive_bytes("constant 0x715b/0x7b12")),
                        Record::leaf(0x7B13, constants::archive_bytes("constant 0x715b/0x7b13")),
                        Record::leaf(0x7B14, constants::archive_bytes("constant 0x715b/0x7b14")),
                        Record::leaf(0x7B15, constants::archive_bytes("constant 0x715b/0x7b15")),
                        Record::leaf(0x7B16, constants::archive_bytes("constant 0x715b/0x7b16")),
                    ],
                ));
            }
            if let Some(a) = &s.axes {
                kids.push(Record::kids(0x714F, vec![axes_record(Some(a))]));
            }
            if s.saved.has(SceneProperties::VISIBLE_LAYERS) {
                let hidden: Vec<u64> = s
                    .hidden_layers
                    .iter()
                    .filter_map(|&i| layer_ids.get(i).copied())
                    .collect();
                kids.push(Record::id_list(0x7150, &hidden));
                kids.push(Record::empty(0x7159));
            }
            if s.saved.has(SceneProperties::ACTIVE_SECTION_PLANES) {
                let active: Vec<u64> = s
                    .active_section_planes
                    .iter()
                    .filter_map(|p| tables.id_of_pid.get(p).copied())
                    .collect();
                kids.push(Record::id_list(0x7151, &active));
            }
            kids.push(Record::u8(0x7152, s.in_animation as u8));
            kids.push(Record::string(
                0x7153,
                &if carried.blank_page_name(k) {
                    String::new()
                } else if s.in_animation {
                    s.name.clone()
                } else {
                    format!("({})", s.name)
                },
            ));
            kids.push(Record::f64(0x7154, -1.0));
            kids.push(Record::f64(0x7155, -1.0));
            if let Some(id) = photo_ids[k] {
                kids.push(Record::narrow(0x7156, id));
            }
            kids.push(Record::leaf(0x715C, constants::archive_bytes("constant 0x7148/0x715c")));
            match &s.thumbnail {
                Some(bytes) if bytes.starts_with(b"\x89PNG") => {
                    let name = entry_name(&s.name, &mut scene_thumbnail_names_taken);
                    let path = format!("scene_thumbnails/{name}.png");
                    doc.set_entry(&path, bytes.clone());
                    kids.push(Record::u8(0x7157, carried.scene_flag(k, s)));
                    kids.push(Record::kids(0x7158, vec![Record::string(0x2134, &path)]));
                }
                Some(_) => {
                    // The archive holds previews as PNG only, so the image is
                    // left out. The scene keeps the flag a scene without an
                    // image takes, and its own note names it.
                    kids.push(Record::u8(0x7157, 1));
                    doc.notes.push(Note::counted(NoteKind::PreviewKind, 1, format!(
                        "the thumbnail of scene \"{}\" is not a PNG and is left out: the archive holds previews as PNG only",
                        s.name
                    )));
                }
                None => kids.push(Record::u8(0x7157, carried.scene_flag(k, s))),
            }
            Record::kids(0x7148, kids)
        })
        .collect();
    doc.notes
        .extend(model.stream_flags_note(row.has(PAGE_715B)));
    let mut scene_kids = vec![Record::kids(0x6D61, scene_records)];
    if let Some(&selected) = model.selected_scene.and_then(|i| scene_ids.get(i)) {
        scene_kids.push(Record::narrow(0x6D62, selected));
    }
    let scene_section = Record::kids(0x0207, vec![Record::kids(0x6D60, scene_kids)]);

    // ---- option sets and the model attribute dictionaries
    let units = written_units(model);
    let u = &units;
    let a = &model.animation;
    // A set as a model that carries none has it.
    let default_set = |name: &str| match name {
        "PageOptions" => option_set(
            name,
            vec![
                ("ShowTransition", value(&AttrValue::Bool(a.transitions))),
                ("TransitionTime", value(&AttrValue::F64(a.transition_s))),
            ],
        ),
        "SlideshowOptions" => option_set(
            name,
            vec![
                ("LoopSlideshow", value(&AttrValue::Bool(a.loop_slideshow))),
                ("SlideTime", value(&AttrValue::F64(a.delay_s))),
            ],
        ),
        "UnitsOptions" => option_set(
            name,
            vec![
                (
                    "LengthPrecision",
                    value(&AttrValue::Int(u.length_precision as i32)),
                ),
                (
                    "LengthFormat",
                    value(&AttrValue::Int(u.length_format as i32)),
                ),
                ("LengthUnit", value(&AttrValue::Int(u.length_unit as i32))),
                ("LengthSnapEnabled", value(&AttrValue::Bool(u.length_snap))),
                (
                    "LengthSnapLength",
                    value(&AttrValue::F64(u.length_snap_length)),
                ),
                (
                    "AnglePrecision",
                    value(&AttrValue::Int(u.angle_precision as i32)),
                ),
                ("AngleSnapEnabled", value(&AttrValue::Bool(u.angle_snap))),
                ("SnapAngle", value(&AttrValue::F64(u.snap_angle))),
                (
                    "SuppressUnitsDisplay",
                    value(&AttrValue::Bool(u.suppress_units_display)),
                ),
                (
                    "ForceInchDisplay",
                    value(&AttrValue::Bool(u.force_inch_display)),
                ),
                (
                    "AreaUnit",
                    value(&AttrValue::Int(u.area_unit.unwrap_or(0) as i32)),
                ),
                (
                    "VolumeUnit",
                    value(&AttrValue::Int(u.volume_unit.unwrap_or(0) as i32)),
                ),
                (
                    "AreaPrecision",
                    value(&AttrValue::Int(u.area_precision.unwrap_or(2) as i32)),
                ),
                (
                    "VolumePrecision",
                    value(&AttrValue::Int(u.volume_precision.unwrap_or(2) as i32)),
                ),
            ],
        ),
        // `NamedOptions` and `PrintOptions`.
        _ => option_set(name, vec![]),
    };
    // At the file's own row the sets are those read, in their order, while
    // what they hold is unchanged. At another the row picks which there are;
    // each is the one read, and the order is the file's when it was saved on
    // the row's line (desktop or web) and its sets are exactly the row's.
    let kept = carried.option_sets();
    let held = row.option_sets();
    let mut read: Vec<&str> = kept.iter().map(|(name, _)| name.as_str()).collect();
    let mut order = read.clone();
    read.sort_unstable();
    let mut wanted = held.to_vec();
    wanted.sort_unstable();
    let as_read = carried.values.keeps_option_sets(model) && !kept.is_empty();
    if !as_read && (crate::builds::saved_on_web(model) != row.web || read != wanted) {
        order = held.to_vec();
    }
    // The first of each name, and those written, since a file can name many
    // sets alike.
    let mut first = HashMap::new();
    for (name, set) in kept {
        first.entry(name.as_str()).or_insert(set);
    }
    let mut times: HashMap<&str, usize> = HashMap::new();
    for name in &order {
        *times.entry(name).or_default() += 1;
    }
    for (name, n) in times.into_iter().filter(|x| x.1 > 1) {
        repeats.charge(n, first.get(name).map_or(0, |set| set.payload_len()))?;
    }
    let order_names = order.clone();
    let sets: Vec<Record> = order
        .into_iter()
        .map(|name| {
            let Some(&set) = first.get(name) else {
                return default_set(name);
            };
            let mut set = set.clone();
            // As `written_units` changes them.
            if name == "UnitsOptions" && model.units.length_format == 2 {
                for (key, x) in [
                    ("LengthFormat", u.length_format),
                    ("LengthUnit", u.length_unit),
                ] {
                    set_pair(&mut set, key, value(&AttrValue::Int(x as i32)));
                }
            }
            set
        })
        .collect();
    let mut written = crate::carried::OptionPairs::new();
    for (name, set) in order_names.iter().zip(&sets) {
        let keys = written.entry(name.to_string()).or_default();
        keys.extend(crate::carried::option_keys(set));
    }
    if model.carried.loses_option_pairs(&written) {
        // Either the row has no `PrintOptions` to hold the pairs read, or
        // an edit replaced the sets.
        let row_lacks = !as_read
            && !held.contains(&PRINT_OPTIONS)
            && kept.iter().any(|(name, set)| {
                name == PRINT_OPTIONS && crate::carried::option_keys(set).next().is_some()
            });
        let message = if row_lacks {
            format!("the pairs of {PRINT_OPTIONS} are left out: this row does not write that set")
        } else {
            "option set pairs of the file read are not in the written file".to_string()
        };
        doc.notes.push(Note::new(
            NoteKind::CarriedValueReplaced(CarriedFamily::OptionSet),
            message,
        ));
    }
    let options = Record::kids(
        0x0200,
        vec![Record::kids(0x61A8, vec![Record::kids(0x61A9, sets)])],
    );
    let model_attrs = Record::kids(
        0x0209,
        vec![Record::kids(
            0x36B1,
            vec![Record::kids(
                0x36B2,
                if model_own.is_empty() {
                    let mut entries = vec![
                        ("Description", string_value("")),
                        ("IsClassified", value(&AttrValue::Bool(false))),
                        ("IsDynamic", value(&AttrValue::Bool(false))),
                        ("IsLive", value(&AttrValue::Bool(false))),
                        ("Name", string_value("")),
                    ];
                    entries.retain(|(k, _)| *k != "IsLive" || row.has(IS_LIVE));
                    vec![dictionary("ModelProperties", entries)]
                } else {
                    model_own
                },
            )],
        )],
    );

    // ---- defaults for texts and dimensions
    let td = model.text_defaults.clone().unwrap_or_default();
    let dd = model.dimension_defaults.clone().unwrap_or_default();
    let text_defaults = Record::kids(
        0x01FE,
        vec![Record::kids(
            0x57E4,
            vec![
                Record::narrow(0x57E5, font_id(&tables, td.font)),
                Record::narrow(0x57E6, font_id(&tables, td.screen_font)),
                Record::u32(0x57E7, td.arrow),
                Record::leaf(0x57E8, constants::archive_bytes("constant 0x57e4/0x57e8")),
                Record::leaf(0x57E9, constants::archive_bytes("constant 0x57e4/0x57e9")),
                Record::u32(0x57EA, td.leader),
                Record::leaf(0x57EB, constants::archive_bytes("constant 0x57e4/0x57eb")),
                rgba(0x57EC, td.leader_text_color),
                rgba(0x57ED, td.screen_text_color),
            ],
        )],
    );
    let dimension_defaults = Record::kids(
        0x01FF,
        vec![Record::kids(
            0x5FB4,
            vec![
                Record::narrow(0x5FB5, font_id(&tables, dd.font)),
                Record::u8(0x5FB6, dd.aligned as u8),
                Record::leaf(0x5FB7, constants::archive_bytes("constant 0x5fb4/0x5fb7")),
                Record::leaf(0x5FB8, constants::archive_bytes("constant 0x5fb4/0x5fb8")),
                Record::leaf(0x5FB9, constants::archive_bytes("constant 0x5fb4/0x5fb9")),
                Record::leaf(0x5FBA, constants::archive_bytes("constant 0x5fb4/0x5fba")),
                Record::u32(0x5FBB, dd.arrow),
                Record::leaf(0x5FBC, constants::archive_bytes("constant 0x5fb4/0x5fbc")),
                Record::u8(0x5FBD, dd.highlight_non_associated as u8),
                Record::leaf(0x5FBE, constants::archive_bytes("constant 0x5fb4/0x5fbe")),
                Record::u8(0x5FBF, dd.radius_prefix as u8),
                Record::u8(0x5FC0, dd.hide_foreshortened as u8),
                Record::leaf(0x5FC1, constants::archive_bytes("constant 0x5fb4/0x5fc1")),
                Record::u8(0x5FC2, dd.hide_small as u8),
                Record::leaf(0x5FC3, constants::archive_bytes("constant 0x5fb4/0x5fc3")),
                rgba(0x5FC4, dd.color),
                rgba(0x5FC5, carried.values.dimension_word()),
                Record::u32(0x5FC6, dd.text_position),
            ],
        )],
    );

    // ---- assemble model.dat
    let next_id = ids.fresh();
    let top = Record::kids(
        0x01F4,
        vec![
            Record::leaf(0x0063, constants::archive_bytes("constant 0x01f4/0x0063")),
            Record::leaf(0x020A, constants::archive_bytes("constant 0x01f4/0x020a")),
            model_attrs,
            options,
            Record::kids(
                0x01F5,
                vec![Record::kids(0x03E8, vec![Record::narrow(0x03E9, next_id)])],
            ),
            Record::kids(
                0x01FA,
                vec![camera_record(
                    model.camera.as_ref().unwrap_or(&Default::default()),
                    carried.camera_byte(Site::View),
                )],
            ),
            Record::kids(0x01FB, {
                let sketchy = styles[active_style].strokes.is_some();
                let mut ro = rendering_record(
                    view_ro,
                    sketchy,
                    hatch,
                    view_ro.default_section_fill_style == Some(true),
                    carried.paint_flag(Site::View),
                    carried.display_records(),
                    carried.own_row_display(),
                );
                // A record read that the settings no longer write.
                let display_left_out = (carried.display_records_dropped().iter())
                    .filter(|(tag, read)| {
                        !matches!(
                            ro.get(*tag).map(|r| &r.body),
                            Some(crate::archive_tree::Body::Leaf(now)) if now == read
                        )
                    })
                    .count();
                if display_left_out > 0 {
                    doc.notes
                        .push(crate::carried::display_record_note(display_left_out));
                }
                // The display settings' own dictionaries lead the record in
                // an entity base without an id (§16.10).
                if let Some(a) = tables.attributes(crate::Owner::RenderingOptions, Vec::new()) {
                    if let crate::archive_tree::Body::Kids(k) = &mut ro.body {
                        k.insert(0, Record::kids(0x05DC, vec![a]));
                    }
                }
                vec![ro]
            }),
            Record::kids(
                0x0204,
                vec![shadow_record(
                    model.shadows.as_ref().unwrap_or(&default_shadows()),
                )],
            ),
            Record::kids(0x01FC, vec![axes_record(model.axes.as_ref())]),
            line_styles(&mut ids, row, carried, &claims),
            Record::kids(
                0x01F7,
                vec![Record::kids(0x30D4, {
                    let mut kids = vec![Record::kids(0x30D5, material_records)];
                    // The current paint material (§16.6).
                    if let Some(&id) = model.current_material.and_then(|i| material_ids.get(i)) {
                        kids.push(Record::narrow(0x30D6, id));
                    }
                    kids
                })],
            ),
            Record::kids(
                0x01F8,
                vec![Record::kids(
                    0x3A98,
                    vec![
                        Record::kids(0x3A99, layer_records),
                        Record::narrow(
                            0x3A9A,
                            model
                                .active_layer
                                .and_then(|i| layer_ids.get(i).copied())
                                .unwrap_or(layer_ids[0]),
                        ),
                        Record::kids(
                            0x3A9B,
                            vec![Record::kids(
                                0x3E80,
                                vec![
                                    Record::leaf(
                                        0x3E81,
                                        constants::archive_bytes("constant 0x3a9b/0x3e80/0x3e81"),
                                    ),
                                    Record::empty(0x3E83),
                                    Record::leaf(
                                        0x3E84,
                                        constants::archive_bytes("constant 0x3a9b/0x3e80/0x3e84"),
                                    ),
                                    Record::leaf(
                                        0x3E82,
                                        constants::archive_bytes("constant 0x3a9b/0x3e80/0x3e82"),
                                    ),
                                    Record::leaf(
                                        0x3E85,
                                        constants::archive_bytes("constant 0x3a9b/0x3e80/0x3e85"),
                                    ),
                                ],
                            )],
                        ),
                    ],
                )],
            ),
            Record::kids(
                0x01FD,
                vec![Record::kids(
                    0x4E20,
                    vec![Record::kids(0x4E21, font_records)],
                )],
            ),
            text_defaults,
            dimension_defaults,
            if photo_records.is_empty() {
                Record::empty(0x0201)
            } else {
                Record::kids(0x0201, photo_records)
            },
            watermark_section,
            Record::kids(
                0x01F9,
                vec![
                    Record::leaf(0x0063, constants::archive_bytes("constant 0x01f9/0x0063")),
                    Record::kids(
                        0x1770,
                        vec![
                            Record::leaf(
                                0x0063,
                                constants::archive_bytes("constant 0x1770/0x0063"),
                            ),
                            Record::kids(0x1771, {
                                let mut v = vec![Record::leaf(
                                    0x0063,
                                    constants::archive_bytes("constant 0x1771/0x0063"),
                                )];
                                v.extend(def_records);
                                v
                            }),
                        ],
                    ),
                ],
            ),
            Record::kids(0x01F6, vec![root]),
            Record::u8(0x020C, model.anti_aliased_textures.unwrap_or(true) as u8),
            Record::leaf(0x0214, constants::archive_bytes("constant 0x01f4/0x0214")),
            Record::u32(0x020D, model.app_session_count.unwrap_or(1)),
            style_section,
            Record::kids(
                0x0210,
                vec![Record::kids(0x7918, vec![Record::empty(0x7919)])],
            ),
            Record::kids(
                0x0213,
                vec![Record::kids(
                    0x7D64,
                    vec![Record::leaf(
                        0x7D65,
                        constants::archive_bytes("constant 0x7d64/0x7d65"),
                    )],
                )],
            ),
            scene_section,
            Record::kids(
                0x0205,
                model
                    .classifications
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let entry =
                            format!("classifications/{}.skc", entry_name(&c.name, &mut taken));
                        let _ = i;
                        doc.set_entry(&entry, c.data.clone());
                        Record::kids(
                            0x6784,
                            vec![
                                Record::string(0x6785, &c.source_path),
                                Record::string(0x6786, &c.name),
                                Record::string(0x6787, &entry),
                            ],
                        )
                    })
                    .collect(),
            ),
            Record::kids(0x020E, vec![behavior_record(&Default::default())]),
            Record::leaf(0x020F, constants::archive_bytes("constant 0x01f4/0x020f")),
        ],
    );
    // `0x03e9` is the next id to allocate: past the line styles too.
    let mut top = top;
    // The hatch list, the procedure registry and the coordinate reference
    // system stand in every file of 27, empty where the model has none
    // (`corpus/2027/n-base.skp`); `prune` takes them from earlier rows.
    let list = crate::archive_build_features::hatch_list(model, &tables.hatch_ids, &mut doc)
        .unwrap_or_else(|| empty_list(0x0211, 0x7D00, 0x7D01));
    crate::archive_build_features::insert_hatch_list(&mut top, list);
    if let (Some(id), crate::archive_tree::Body::Kids(kids)) = (current_photo, &mut top.body) {
        if let Some(at) = kids.iter().position(|r| r.tag == 0x0201) {
            kids.insert(at + 1, Record::narrow(0x0202, id));
        }
    }
    let mut line_style_notes = Vec::new();
    let folder_ids = crate::archive_build_features::apply_layer_features(
        model,
        &mut top,
        &layer_ids,
        &mut |k| ids.keep_object(claims.layer_folder(k)),
        &mut line_style_notes,
    );
    doc.notes.extend(line_style_notes);
    crate::archive_build_features::apply_page_extras(model, &mut top, &folder_ids);
    let lost_owners =
        crate::archive_owners::write(model, &mut top, &mut |o| tables.attributes(o, Vec::new()));
    crate::archive_build_features::apply_environments(model, &mut top, &mut doc, &mut |k| {
        ids.keep_object(claims.environment(k))
    });
    if let crate::archive_tree::Body::Kids(kids) = &mut top.body {
        let kinds = &model.features.procedure_kinds;
        kids.push(if kinds.is_empty() {
            Record::kids(0x0215, vec![Record::empty(0x7D82)])
        } else {
            crate::archive_build_features::procedure_registry(kinds)
        });
        kids.push(match &model.features.crs {
            Some(c) => crate::archive_build_features::crs_section(c),
            None => Record::kids(0x0218, vec![Record::empty(0x7E90)]),
        });
    }
    // The next id to give out: the one after those given, or, where that is
    // not below `u32::MAX`, the one after the greatest written.
    let last = if ids.next < u64::from(u32::MAX - 1) {
        ids.fresh()
    } else {
        // Neither is written: `next_id` only holds the record's place, and
        // the model's own container has no id.
        ids.used.remove(&next_id);
        ids.used.remove(&root_id);
        ids.used.iter().max().map_or(1, |&greatest| greatest + 1)
    };
    if let Some(r) = top.path_mut(&[0x01F5, 0x03E8, 0x03E9]) {
        *r = Record::narrow(0x03E9, last);
    }

    // ---- entries the model refers to
    let unit_name = match written_units(model).length_unit {
        1 => "Feet",
        2 => "Millimeter",
        3 => "Centimeter",
        4 => "Meter",
        _ => "Inches",
    };
    // The model's previews as it carries them, else flat images. A JPEG is
    // kept at the rows of 25, the only rows whose confirmed saves hold one,
    // and at every row of the release the model was read from while it is the
    // image read; elsewhere it is left out with its own note.
    let flat = archive_xml::flat_png(128, 96, [0xF0, 0xF0, 0xF0]);
    let jpeg_row = row.major_minor().0 == 25;
    let own_release = model.release().and_then(crate::Build::of_release);
    let own_release = own_release.is_some_and(|b| b.row().major_minor().0 == row.major_minor().0);
    let as_read = |b: &[u8]| own_release && carried.values.read_jpeg_preview(b);
    let mut preview_entry = |b: &Option<Vec<u8>>| match b {
        Some(bytes) if bytes.starts_with(b"\x89PNG") => bytes.clone(),
        Some(bytes) if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) && (jpeg_row || as_read(bytes)) => {
            bytes.clone()
        }
        Some(bytes) if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) => {
            jpegs_left_out += 1;
            flat.clone()
        }
        Some(_) => {
            previews_left_out += 1;
            flat.clone()
        }
        None => flat.clone(),
    };
    let thumbnail = preview_entry(&model.thumbnail);
    let preview = preview_entry(&model.preview);
    doc.set_entry("meta/model_thumbnail.png", thumbnail.clone());
    doc.set_entry("meta/preview_thumbnail.png", preview.clone());
    let guid = random_guid(&mut seed);
    let temp: String = guid.iter().map(|b| format!("{b:02x}")).collect();
    // The file-level records the catalogue does not hold (design D8) are
    // left out where an id they might name was given anew.
    *replaced_last = ids.replaced_last;
    let renumbered = ids.renumbered || carried.unrecognized.renewed();
    let mut meta = archive_xml::meta_dat(
        &guid,
        unit_name,
        &temp,
        archive_xml::now_secs(),
        row,
        unlisted.map(|v| v.trim_start_matches('{').trim_end_matches('}')),
        &model.save_history,
        carried,
        [&thumbnail, &preview],
    );
    carried.place_meta_constants(&mut meta, placed);
    if !renumbered {
        carried.unrecognized.place_meta_records(&mut meta);
    }
    doc.set_entry("meta/meta.dat", meta);
    prune(&mut top, row);
    // The records holding a value of the file's own in place of a constant.
    let photos: Vec<usize> = (0..photo_ids.len())
        .filter(|&k| photo_ids[k].is_some())
        .collect();
    let wm_places: HashMap<u64, usize> = (all_wms.iter().enumerate())
        .map(|(at, (_, _, id))| (*id, at))
        .collect();
    let watermark = |style: Option<usize>, k: usize| {
        let list = match style {
            Some(i) => &styles.get(i)?.watermarks,
            None => &model.watermarks,
        };
        let w = list.get(k)?;
        let path = wm_members.get(w.image_bytes.as_ref()?)?;
        let id = wm_entries.get(&(w.name.clone(), path.clone()))?;
        wm_places.get(id).copied()
    };
    let places = Places {
        definitions: &definition_order,
        photos: &photos,
        watermark: &watermark,
    };
    carried.place_constants(&mut top, &places, placed);
    placed.append(&mut tables.constants.placed);
    let (lost_records, mut lost_entries) = if renumbered {
        carried.unrecognized.counts()
    } else {
        (carried.unrecognized.place_records(&mut top), 0)
    };
    doc.set_tree(&top);
    if jpegs_left_out > 0 {
        doc.notes.push(Note::counted(NoteKind::JpegPreview, jpegs_left_out, format!(
            "{jpegs_left_out} previews are JPEGs and are left out: no confirmed save of this row holds a JPEG preview"
        )));
    }
    // A scene's `0x738c` is written off (§16.22). A row without the feature
    // has had the value removed, with its own note.
    let scene_fill_styles = model
        .scenes
        .iter()
        .filter_map(|s| s.rendering.as_ref())
        .filter(|r| r.default_section_fill_style == Some(true))
        .count();
    if scene_fill_styles > 0 {
        doc.notes.push(Note::counted(NoteKind::SceneDefaultSectionFillStyle, scene_fill_styles, format!(
            "release 20{} does not hold the default section fill style of a scene; {scene_fill_styles} left out",
            row.major_minor().0
        )));
    }
    if previews_left_out > 0 {
        doc.notes.push(Note::counted(
            NoteKind::PreviewKind,
            previews_left_out,
            format!(
            "{previews_left_out} previews are of a kind this row does not hold and are left out"
        ),
        ));
    }
    let unknown = unknown_images(model, carried);
    if unknown > 0 {
        doc.notes.push(archive_xml::unknown_format_note(unknown));
    }
    if tables.lost_crossings > 0 {
        doc.notes.push(Note::counted(NoteKind::CrossingAnchor, tables.lost_crossings, format!(
            "{} texts and dimensions are anchored where two edges meet, on an edge the file does not hold, and are left out",
            tables.lost_crossings
        )));
    }
    if tables.lost_radial_dimensions > 0 {
        doc.notes.push(Note::counted(
            NoteKind::RadialDimensionEdgeMissing,
            tables.lost_radial_dimensions,
            format!(
            "{} radial dimensions measure an edge their entity list does not hold and are left out",
            tables.lost_radial_dimensions
        ),
        ));
    }
    if tables.lost_edgeless_radials > 0 {
        doc.notes.push(Note::counted(
            NoteKind::EdgelessRadialDimension,
            tables.lost_edgeless_radials,
            format!(
                "{} radial dimensions name no edge, which this writer cannot express in the 2026 container, and are left out",
                tables.lost_edgeless_radials
            ),
        ));
    }
    if tables.lost_relationships > 0 {
        doc.notes.push(Note::counted(
            NoteKind::DanglingRelationship,
            tables.lost_relationships,
            format!(
                "{} relationships name entities their list does not hold and are left out",
                tables.lost_relationships
            ),
        ));
    }
    if lost_owners > 0 {
        doc.notes.push(Note::counted(NoteKind::DictionarySettingsWithoutRecord, lost_owners, format!(
            "{lost_owners} settings or lists with dictionaries have no record in the file and are left out"
        )));
    }
    if lost_unread > 0 {
        doc.notes.push(Note::counted(NoteKind::CarriedValueReplaced(CarriedFamily::MaterialBlock), lost_unread, format!(
            "{lost_unread} values or elements of a material's dictionaries are not read and are left out, the dictionaries having changed"
        )));
    }
    if lost_material > 0 {
        doc.notes.push(Note::counted(NoteKind::MaterialDictionaryValueType, lost_material, format!(
            "{lost_material} values of material dictionaries are of types material.xml is not known to hold and are left out"
        )));
    }
    if lost_unknown > 0 {
        doc.notes.push(crate::carried::unknown_note(lost_unknown));
    }
    if lost_chars > 0 {
        doc.notes.push(Note::counted(
            NoteKind::MaterialXmlCharacters,
            lost_chars,
            format!(
            "{lost_chars} characters XML 1.0 cannot carry are left out of material dictionaries"
        ),
        ));
    }
    if replaced_transparencies > 0 {
        doc.notes.push(crate::carried::replaced_note(
            CarriedFamily::MaterialSource,
            replaced_transparencies,
        ));
    }
    if lost_alpha > 0 {
        let note = Note::counted(NoteKind::MaterialColorAlpha, lost_alpha, format!(
            "{lost_alpha} materials have a color alpha, which material.xml does not hold, and it is left out"
        ));
        doc.notes
            .push(match alpha_subject.filter(|_| lost_alpha == 1) {
                Some(index) => note.about(crate::Subject::Owner(crate::OwnerId::Material(
                    crate::MaterialId(index as u32),
                ))),
                None => note,
            });
    }
    if lost_flags > 0 {
        doc.notes.push(Note::counted(NoteKind::MaterialDictionaryFlag, lost_flags, format!(
            "{lost_flags} dictionaries of materials have a flag, which material.xml does not hold, and it is left out"
        )));
    }
    if tables.lost.values > 0 {
        doc.notes.push(Note::counted(
            NoteKind::DictionaryValueType,
            tables.lost.values,
            format!(
                "{} dictionary values are of types the 2026 container is not known to hold and are left out",
                tables.lost.values
            ),
        ));
    }
    if tables.lost.deep > 0 {
        doc.notes.push(deep_note(tables.lost.deep));
    }
    doc.notes.extend(unheld_notes(model));
    doc.notes.extend(model.dictionary_cut_note());
    doc.notes.extend(model.camera_up_note());
    doc.notes.extend(model.earlier_copy_note());
    doc.notes.extend(model.read_in_part_note());
    doc.notes.extend(model.unread_records_note());
    doc.notes.extend(model.saved_style_display_note());
    doc.reorder_entries();
    // The entries the catalogue does not hold, last before `model.dat`.
    if !renumbered {
        lost_entries = carried.unrecognized.place_entries(&mut doc, repeats)?;
    }
    doc.notes.extend(crate::carried::unrecognized_notes(
        lost_records,
        lost_entries,
    ));
    Ok(doc)
}

/// The member `thumbnail.jpg` of a material's folder, after its other
/// members, and the record `0x32ce` that names it.
fn preview_record(doc: &mut ArchiveDocument, folder: &str, jpeg: &[u8]) -> Record {
    let path = format!("materials/{folder}/thumbnail.jpg");
    doc.set_entry(&path, jpeg.to_vec());
    Record::kids(0x32CE, vec![Record::string(0x2134, &path)])
}

/// [`preview_record`] for a listed material, unless an image of its own
/// goes by that name: one of `image_names`, those of its texture and of its
/// physically based slots whether or not the file holds their bytes, or
/// another image already written.
fn preview_item<'a>(
    doc: &mut ArchiveDocument,
    folder: &str,
    mut image_names: impl Iterator<Item = &'a str>,
    jpeg: &[u8],
) -> Option<Record> {
    let named = image_names.any(|n| n.eq_ignore_ascii_case("thumbnail.jpg"));
    let held = doc
        .entry(&format!("materials/{folder}/thumbnail.jpg"))
        .is_some_and(|b| b != jpeg);
    (!named && !held).then(|| preview_record(doc, folder, jpeg))
}

/// A section holding one empty list in its wrapper.
fn empty_list(section: u16, wrapper: u16, list: u16) -> Record {
    Record::kids(
        section,
        vec![Record::kids(wrapper, vec![Record::empty(list)])],
    )
}

/// Leave out every record the build `row` does not write. The writer above
/// makes them all.
fn prune(r: &mut Record, row: &Row) {
    let parent = r.tag;
    let Some(kids) = r.children_mut() else {
        return;
    };
    kids.retain(|k| {
        !crate::builds::GATED_RECORDS
            .iter()
            .any(|&(rule, p, t)| (p, t) == (parent, k.tag) && !row.has(rule))
    });
    for k in kids {
        prune(k, row);
    }
}

fn behavior_record(b: &crate::Behavior) -> Record {
    Record::kids(
        0x1B58,
        vec![
            Record::u32(0x1B59, b.glue_plane),
            Record::u32(0x1B5A, b.extra),
            Record::u8(0x1B5B, b.glues_to_surface as u8),
            Record::u8(0x1B5C, b.cuts_opening as u8),
            Record::u8(0x1B5D, b.always_faces_camera as u8),
            Record::u8(0x1B5E, b.shadows_face_sun as u8),
        ],
    )
}

/// The camera every definition thumbnail record carries when no image
/// is stored.
fn thumbnail_camera() -> Camera {
    Camera {
        twins: Default::default(),
        eye_m: [0.0, 1.0 * M_PER_INCH, 0.0],
        target_m: [0.0, 187.42544670603 * M_PER_INCH, 0.0],
        up: [0.0, 0.0, 1.0],
        perspective: true,
        fov_deg: 35.0,
        parallel_height_m: 133.0 * M_PER_INCH,
        two_point_perspective: false,
        description: String::new(),
        undecoded: [0.0, 0.0],
        aspect_ratio: 0.0,
        scale_2d: 1.0,
        offset_2d: [0.0; 2],
        image_width: 0.0,
    }
}

/// The `GeoReference` dictionary the model's settings give (§16.8): the
/// geo-location keys among its attributes, with the flag; none for a
/// model without any.
pub(crate) fn geo_reference(model: &RawModel) -> Option<crate::Dictionary> {
    let keys = [
        "GeoReferenceNorthAngle",
        "Latitude",
        "Longitude",
        "ModelTranslationX",
        "ModelTranslationY",
        "UsesGeoReferencing",
    ];
    let mut entries: Vec<(String, crate::Value)> = keys
        .iter()
        .filter_map(|k| {
            model.attributes.iter().find(|a| a.key == *k).map(|a| {
                (
                    k.to_string(),
                    match &a.value {
                        AttrValue::Int(i) => crate::Value::Int(*i),
                        AttrValue::F64(f) => crate::Value::Double(*f),
                        AttrValue::Bool(b) => crate::Value::Bool(*b),
                    },
                )
            })
        })
        .collect();
    if entries.is_empty() && !model.geo_located {
        return None;
    }
    if !entries.iter().any(|(k, _)| k == "UsesGeoReferencing") {
        entries.push((
            "UsesGeoReferencing".into(),
            crate::Value::Bool(model.geo_located),
        ));
    }
    Some(crate::Dictionary {
        name: "GeoReference".into(),
        entries,
        flag: 0,
        children: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Half of the watermarks of a list keep the ids read, the first
    /// numbers, and each of the others takes the next one free.
    #[test]
    fn the_ids_of_many_watermarks_beside_kept_ones_are_given_in_linear_time() {
        let make = |n: usize| {
            let mut carried = crate::Carried::default();
            let watermark = crate::Watermark::default();
            for k in 0..n {
                let image = crate::carried::WatermarkImage {
                    file_name: None,
                    id: Some(k as u32 + 1),
                };
                carried.read_watermark_image(None, None, n + k, &watermark, image);
            }
            (carried, n)
        };
        crate::growth::assert_near_linear(1_000, make, |(carried, n)| {
            let ids = watermark_images(carried, None, 2 * *n);
            assert_eq!(ids[*n - 1].1, 2 * *n as u32);
        });
    }

    #[test]
    fn folder_names_are_safe_and_distinct() {
        let mut taken = HashSet::new();
        assert_eq!(folder_name(".", &mut taken), "_");
        assert_eq!(folder_name("..", &mut taken), "__1");
        assert_eq!(folder_name("a/b:c", &mut taken), "a_b_c");
        assert_eq!(folder_name("Wall", &mut taken), "Wall");
        assert_eq!(folder_name("wall", &mut taken), "wall_1");
        assert_eq!(folder_name("WALL", &mut taken), "WALL_2");
        assert_eq!(folder_name("x\u{1}y", &mut taken), "x_y");
        // Cut at 58 characters, not bytes.
        assert_eq!(folder_name(&"x".repeat(200), &mut taken), "x".repeat(58));
        assert_eq!(
            folder_name(&"\u{e9}".repeat(100), &mut taken),
            "\u{e9}".repeat(58)
        );
    }

    #[test]
    fn guid_bytes_takes_only_32_hex_digits() {
        assert_eq!(
            guid_bytes("000102030405060708090a0b0c0d0e0f"),
            Some([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15])
        );
        assert_eq!(guid_bytes(&format!("{}ab", "€".repeat(10))), None);
        assert_eq!(guid_bytes("+f0102030405060708090a0b0c0d0e0f"), None);
        assert_eq!(guid_bytes("abc"), None);
    }

    /// A writer holds the runs of the ids that anchors name and of no other,
    /// and an anchor still resolves, also one found below its container.
    #[test]
    fn holders_are_kept_for_anchored_ids_only() {
        use crate::{
            Anchor, DefinitionKind, DimensionData, EdgeId, Entities, EntityId, Model, TextData,
            Transform, VertexId,
        };
        let mut m = Model::new();
        let d = m.add_definition("D", DefinitionKind::Component).unwrap();
        let within = Entities::Definition(d);
        let edges: Vec<EdgeId> = (0..200)
            .map(|k| {
                let y = f64::from(k);
                m.add_edge(within, [0.0, y, 0.0], [10.0, y, 0.0]).unwrap()
            })
            .collect();
        let placed = m
            .add_instance(Entities::Root, d, Transform::IDENTITY)
            .unwrap();
        let write = |m: &Model| {
            let doc = from_model(m.as_raw(), crate::ArchiveTarget::ByContent).unwrap();
            let held = HOLDER_ENTRIES.get();
            (RawModel::parse(&doc.write().unwrap()).unwrap(), held)
        };
        assert_eq!(write(&m).1, 0, "no anchor");

        let middle = |edge: EdgeId| Anchor::EdgeMidpoint {
            entity: EntityId::Edge(edge),
            path: vec![placed],
        };
        let vertices: Vec<VertexId> = m.vertices(within).collect();
        let corner = |entity: VertexId| Anchor::Vertex {
            entity: EntityId::Vertex(entity),
            path: vec![placed],
        };
        for label in ["by path", "below"] {
            m.add_text(Entities::Root, label, middle(edges[7]), TextData::default())
                .unwrap();
        }
        m.add_dimension(
            Entities::Root,
            corner(vertices[2]),
            corner(vertices[5]),
            DimensionData::default(),
        )
        .unwrap();
        // The second text names its edge without the path to it, so the
        // edge is found by what holds it.
        let mut raw = m.as_raw().clone();
        raw.texts[1].anchor.path = vec![];
        let (read, held) = write(&Model::from_raw(raw));
        assert_eq!(held, 3, "one edge and two vertices are anchored");

        let run = read
            .geometry
            .iter()
            .find(|r| r.def_index.is_some())
            .unwrap();
        let edge = run.mesh.edges[7].pid;
        let step = read.geometry.iter().flat_map(|r| &r.placed).next().unwrap();
        for text in &read.texts {
            assert_eq!(text.anchor.entity, Some(edge), "{}", text.content);
            assert_eq!(text.anchor.path, [step.pid], "{}", text.content);
        }
        let ends = &read.dimensions[0];
        for (anchor, i) in [(&ends.start, 2), (&ends.end, 5)] {
            assert_eq!(anchor.entity, Some(run.mesh.vertex_pids[i]));
            assert_eq!(anchor.path, [step.pid]);
        }
    }
}
