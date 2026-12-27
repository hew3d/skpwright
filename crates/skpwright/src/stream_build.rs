//! Authoring a stream-container file from a [`Model`] (`docs/WRITING.md`): the typed
//! document of [`crate::stream_file`] filled from the model, every decoded
//! field from the model's value and every undecoded field at the value
//! SketchUp writes in a default document (`corpus/2017/empty.skp`).
//!
//! The document is built in stream order, because an object is written
//! where it is first mentioned and referred back to afterwards: a texture
//! image inside the first material that uses it, a vertex inside its
//! first edge, a font inside the first annotation, a style inside the
//! first scene that names it. Definitions are written before the
//! definitions that place them, as SketchUp writes them.
//!
//! What a `Model` does not carry is not written (`docs/WRITING.md` lists
//! every gap).

use crate::archive_build_features::style_constant;
use crate::{Capability, Feature, MaterialId, Note, NoteKind, OwnerId, StyleId, Subject};
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::carried::constants::{ConstOwner, Placed, STROKES};
use crate::carried::{OpaqueField, OpaqueValue, Site};
use crate::constants::{self, EntityKind, OwnerKind, StreamField as F};
use crate::entity_order::Listed;
use crate::ids::{Claim, Claims};
use crate::model::Error;
use crate::settings::{RenderingOptions, RoKind, RoValue, RO_FIELDS};
use crate::stream_ar::S16;
use crate::stream_defaults::default_layer;
use crate::stream_file::*;
use crate::{
    count_dictionaries, deep_note, AttrValue, DefinitionKind, GeometryRun, Material, RawModel,
    Release, Scene, SceneProperties, INCH,
};

const M_PER_INCH: f64 = 0.0254;

/// The display settings block of a default document (§10.7), its tabled
/// bytes zero until [`rendering_block`] writes them.
const RENDERING_BASE: [u8; RENDERING_LEN] = [
    0x02, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0xcc, 0xcc, 0xc9, 0xff, 0x00,
    0x00, 0x00, 0xff, 0x00, 0x01, 0xff, 0xff, 0x00, 0x00, 0x00, 0xff, 0x00, 0x00, 0x00, 0x01, 0x01,
    0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x01, 0x02, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00,
    0x00, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff,
    0xff, 0xa4, 0xb2, 0xbb, 0xff, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xd0, 0x3f, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0xe0, 0x3f, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0xf0, 0xbf, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf0, 0xbf, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x01, 0x01, 0x00, 0xc6, 0xcd, 0xd0, 0xff, 0x00, 0x00, 0x00,
    0x00, 0xd2, 0xd0, 0xb9, 0xff, 0x01, 0x00, 0x01, 0x32, 0x00, 0x00, 0x00, 0xff, 0x87, 0x00, 0xff,
    0x70, 0x69, 0x61, 0xff, 0x00, 0x00, 0x00, 0xff, 0x03, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0x00,
    0x00, 0xff, 0x01, 0xcd, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xe4, 0x3f, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0xf0, 0x3f, 0x01, 0x9a, 0x99, 0x99, 0x99, 0x99, 0x99, 0xe9, 0x3f,
];

/// The display settings block of a default document: the modelled bytes of
/// [`RENDERING_BASE`] and the fields the table holds.
pub(crate) fn rendering_block() -> [u8; RENDERING_LEN] {
    let mut block = RENDERING_BASE;
    constants::rendering_overlay(&mut block);
    block
}

/// The offset in the 2017 display-settings block of the endpoints length
/// (`settings.rs`, `endpoints_length`). Releases 3 and 4 hold no endpoints
/// part (§14, [`crate::Release::rendering_parts`]).
pub(crate) const ENDPOINTS_LENGTH_OFF: usize = 51;

/// The endpoints length a release without an endpoints part reads as
/// (§14): SketchUp reads 5 where the block holds none, not the default
/// document's 7.
pub(crate) const ENDPOINTS_LENGTH_UNSTORED: u32 = 5;

/// The arrow of a linear or radial dimension in a release before 6, which
/// holds no arrow word (§10.11, §14): SketchUp reads 1, as a new dimension
/// starts with (`values.rs`).
pub(crate) const DIMENSION_ARROW_UNSTORED: u32 = 1;

/// Rendering offset of "shadows displayed" (§10.7), which lives in the
/// display settings and not in the shadow record.
const SHADOWS_DISPLAYED: usize = 27;

/// The dimension defaults of a default document (§10.11), its tabled bytes
/// zero until [`dimension_defaults`] writes them.
const DIMENSION_BASE: [u8; 61] = [
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3f, 0x3f,
    0x3f, 0xff, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// The text defaults of a default document (§10.11), its tabled bytes zero
/// until [`text_defaults`] writes them.
const TEXT_BASE: [u8; 22] = [
    0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x3f, 0x3f,
    0x3f, 0xff, 0x3f, 0x3f, 0x3f, 0xff,
];

/// The items of a style (§10.8) with the values of the default style, in
/// the order every style lists them. Colors are u32 values.
const STYLE_ITEMS: &[(u32, StyleDefault)] = &[
    (1000, StyleDefault::U32(1)),
    (1001, StyleDefault::U32(0)),
    (1002, StyleDefault::U32(1)),
    (1004, StyleDefault::U8(0)),
    (1005, StyleDefault::U32(2)),
    (1006, StyleDefault::U8(1)),
    (1007, StyleDefault::U32(2)),
    (1008, StyleDefault::U8(0)),
    (1009, StyleDefault::U32(4)),
    (1010, StyleDefault::U8(0)),
    (1011, StyleDefault::U32(7)),
    (1012, StyleDefault::U8(0)),
    (1014, StyleDefault::U32(0xFF00_0000)),
    (1015, StyleDefault::U8(0)),
    (2001, StyleDefault::U32(2)),
    (2002, StyleDefault::U32(0xFFFF_FFFF)),
    (2003, StyleDefault::U32(0xFFBB_B2A4)),
    (2004, StyleDefault::U8(0)),
    (2005, StyleDefault::U8(1)),
    (2006, StyleDefault::U32(0)),
    (2007, StyleDefault::U8(1)),
    (2008, StyleDefault::F64(0.65)),
    (4000, StyleDefault::U32(0xFFC9_CCCC)),
    (4001, StyleDefault::U32(0xFFD0_CDC6)),
    (4002, StyleDefault::U8(1)),
    (4003, StyleDefault::U32(0xFFB9_D0D2)),
    (4004, StyleDefault::U8(0)),
    (4005, StyleDefault::U32(50)),
    (4006, StyleDefault::U8(1)),
    (5000, StyleDefault::U8(1)),
    (ITEM_WATERMARKS, StyleDefault::Watermarks),
    (7000, StyleDefault::U32(0xFFFF_0100)),
    (7001, StyleDefault::U32(0xFF00_00FF)),
    (7002, StyleDefault::U32(0xFF00_0000)),
    (7003, StyleDefault::U32(0xFF00_87FF)),
    (7004, StyleDefault::U32(0xFF61_6970)),
    (7005, StyleDefault::U32(0xFF00_0000)),
    (7008, StyleDefault::U8(1)),
    (7010, StyleDefault::U8(0)),
    (7011, StyleDefault::U8(0)),
    (7012, StyleDefault::U8(0)),
    (7013, StyleDefault::U32(2)),
    (7014, StyleDefault::U32(3)),
    (8000, StyleDefault::U8(1)),
    (8001, StyleDefault::F64(1.0)),
    (8002, StyleDefault::U8(1)),
    (8003, StyleDefault::F64(0.8)),
];

#[derive(Clone, Copy)]
enum StyleDefault {
    U8(u8),
    U32(u32),
    F64(f64),
    Watermarks,
}

/// What the model could not give the file, for the caller to see.
#[derive(Debug, Clone, Default)]
pub(crate) struct Built {
    pub file: File17,
    pub notes: Vec<Note>,
}

/// What makes two watermarks one object: the name, the file, the image
/// and every setting.
type WatermarkKey = (String, String, Vec<u8>, [u64; 8]);

/// An object written where it is first mentioned.
struct Once {
    id: u32,
    body: Option<Body>,
}

impl Once {
    fn ptr(&mut self) -> Ptr {
        match self.body.take() {
            Some(b) => Ptr::new(self.id, b),
            None => Ptr::Ref(self.id),
        }
    }
}

/// The objects of one run, by the persistent id the model gives them.
#[derive(Default)]
struct RunTable {
    entities: HashMap<u32, u32>,
    vertices: HashMap<u32, u32>,
    instances: HashMap<u32, u32>,
}

/// Persistent ids: an entity keeps the model's when it is nonzero and
/// free, else it takes the next unused one.
struct Pids {
    /// Past `u32::MAX` when a write needed an id and none was left.
    next: u64,
    used: HashSet<u32>,
    max: u32,
}

impl Pids {
    fn fresh(&mut self) -> u32 {
        while u32::try_from(self.next).is_ok_and(|n| self.used.contains(&n)) {
            self.next += 1;
        }
        // Past the last id the value is unusable; `finish` refuses the
        // write.
        let pid = self.next as u32;
        self.used.insert(pid);
        self.max = self.max.max(pid);
        pid
    }
    /// The model's id when it is nonzero and free, else a fresh one,
    /// reported to the census with `entity`, the entity it belongs to.
    fn keep(&mut self, pid: u32, entity: Option<crate::Owner>) -> u32 {
        if pid != 0 && self.used.insert(pid) {
            self.max = self.max.max(pid);
            pid
        } else {
            let fresh = self.fresh();
            crate::census::renumbered(pid, fresh as u64);
            crate::census::replaced(entity, pid, fresh as u64);
            fresh
        }
    }
    /// The id an object that is not an entity claims, when it is free,
    /// else 0, which is what a file holds for one without an id (R2.3).
    fn keep_object(&mut self, id: Claim) -> u32 {
        let pid = id.kept;
        if pid != 0 && self.used.insert(pid) {
            self.max = self.max.max(pid);
            pid
        } else {
            0
        }
    }
}

/// The quality of a JPEG (§8.1).
#[derive(Clone, Copy)]
enum Quality<'a> {
    /// A material's own, where the model holds one.
    Stored(Option<u32>),
    /// The one kept for what holds the image, by the kind of its row.
    Of(OwnerKind, &'a [(ConstOwner, u32)]),
}

struct Builder<'m> {
    model: &'m RawModel,
    /// The first run of each definition (`runs_by_def`).
    run_of_def: HashMap<usize, usize>,
    /// The release the file is written as.
    release: Release,
    next_id: u32,
    pids: Pids,
    claims: Claims<'m>,
    seed: u64,
    notes: Vec<Note>,
    /// Material slot → object id.
    material_of_slot: HashMap<u16, u32>,
    /// Layer slot → object id (the default layer has none).
    layer_of_slot: HashMap<u16, u32>,
    /// Layer index → object id.
    layer_ids: Vec<u32>,
    stock_line_styles: Vec<Ptr>,
    /// Definition index → object id, once written.
    def_ids: Vec<Option<u32>>,
    fonts: Vec<Once>,
    styles: Vec<Once>,
    instance_names: HashMap<u32, String>,
    /// Dictionaries and texture placements a release without attributes
    /// left out (§14, 3 → 4).
    lost_dictionaries: usize,
    /// Dictionaries nested deeper than [`MAX_NESTING`], left out.
    lost_deep: usize,
    /// What the nesting limit cut from each owner's dictionaries.
    cut: HashMap<crate::Owner, crate::Cut>,
    /// Dictionaries of a scene's sub-record the scene does not save.
    lost_unsaved: usize,
    /// For a release before 4: each curve whose ends were read from such
    /// a release, and the two edges to point it at, as object ids.
    curve_names: Vec<[u32; 3]>,
    lost_placements: usize,
    /// Objects by persistent id, for scenes; the model's own entity wins
    /// over one inside a definition.
    obj_of_pid: HashMap<u32, u32>,
    /// Objects by persistent id per run of the model, for anchors: a
    /// stream-container file can reuse an id across definitions, so an anchor is
    /// resolved in the run that holds it.
    runs: Vec<RunTable>,
    /// Images already written, by content: the object and its quality.
    dib_of_image: HashMap<Vec<u8>, (u32, u32)>,
    /// The model's dictionaries, by owner.
    dicts: HashMap<crate::Owner, Vec<crate::Dictionary>>,
    /// What the model carries, held to the model as it was handed over
    /// ([`crate::Carried::matching`]). The undecoded fields (D7) are read
    /// from it.
    carried: crate::Carried,
    /// Whether it holds a constant of a stream file.
    kept: bool,
    /// The constants kept that the write has written.
    placed: Placed,
    /// What the release writes in the soft, smooth and locked bytes of a
    /// drawing base that has no such setting.
    drawn: [u8; 3],
    /// The undecoded fields of entities the write used.
    opaque_used: HashSet<(OpaqueField, u64, u32)>,
    /// The undecoded fields of owners no longer as read that are written
    /// otherwise than read.
    opaque_replaced: usize,
    /// The current styles read (rulings R14.1, R14.2) that the write loses.
    working_replaced: usize,
    /// An entity list is written in the order read, which can name an
    /// object before the entity that holds it (C5).
    reordered: bool,
}

/// The stored value `x` (inches) the reader turns into `m` (meters) by
/// `read`: the quotient, or a neighbor of it when the quotient misses
/// by the last bit. A value that came from a file is written back as the
/// very bits the file held.
pub(crate) fn unread(m: f64, guess: f64, read: impl Fn(f64) -> f64) -> f64 {
    if !guess.is_finite() || read(guess) == m {
        return guess;
    }
    let bits = guess.to_bits();
    for d in 1u64..=4 {
        for c in [bits.wrapping_add(d), bits.wrapping_sub(d)] {
            let x = f64::from_bits(c);
            if x.is_finite() && read(x) == m {
                return x;
            }
        }
    }
    guess
}

/// Inches of a length the reader multiplies by 0.0254: vertices.
pub(crate) fn inch_v(m: f64) -> f64 {
    unread(m, m / M_PER_INCH, |x| x * M_PER_INCH)
}

/// Inches of a length the reader divides by [`INCH`]: every other
/// length.
pub(crate) fn inch(m: f64) -> f64 {
    unread(m, m * INCH, |x| x / INCH)
}

/// An arc as the 14 f64 of a `CArcCurve` (§6.4), inches: center,
/// normal, x axis, start and end angle, y axis.
fn arc_params(a: &crate::Arc) -> [f64; 14] {
    let mut p = [0.0f64; 14];
    p[..3].copy_from_slice(&a.twins.center.inches_of(a.center_m, inch));
    p[3..6].copy_from_slice(&a.normal);
    p[6..9].copy_from_slice(&a.twins.x_axis.inches_of(a.x_axis_m, inch));
    p[9] = a.start_rad;
    p[10] = a.end_rad;
    p[11..].copy_from_slice(&a.twins.y_axis.inches_of(a.y_axis_m, inch));
    p
}

fn put(dst: &mut [u8], at: usize, src: &[u8]) {
    dst[at..at + src.len()].copy_from_slice(src);
}

/// A camera (§10.6).
fn camera(c: &crate::settings::Camera) -> Camera17 {
    let mut cam = Camera17::default();
    let b = &mut cam.body;
    let up = crate::archive_build::upright(c);
    for (k, v) in c
        .eye_in()
        .iter()
        .chain(&c.target_in())
        .chain(&up)
        .enumerate()
    {
        put(b, k * 8, &v.to_le_bytes());
    }
    put(b, 72, &c.undecoded[0].to_le_bytes());
    put(b, 80, &c.undecoded[1].to_le_bytes());
    b[88] = c.perspective as u8;
    put(b, 89, &c.fov_deg.to_le_bytes());
    put(b, 97, &c.parallel_height_in().to_le_bytes());
    cam.description = S16::new(&c.description);
    put(b, 129, &c.aspect_ratio.to_le_bytes());
    put(&mut cam.tail, 0, &c.image_width.to_le_bytes());
    cam.tail[8] = c.two_point_perspective as u8;
    put(&mut cam.tail, 9, &c.scale_2d.to_le_bytes());
    put(&mut cam.tail, 17, &c.offset_2d[0].to_le_bytes());
    put(&mut cam.tail, 25, &c.offset_2d[1].to_le_bytes());
    cam
}

/// The view directions read from a release 3 file that still hold for
/// their cameras, by the eye and target a camera body is built with.
fn held_directions(model: &RawModel) -> HashMap<Vec<u8>, [f64; 3]> {
    (model.camera.iter())
        .chain(model.scenes.iter().filter_map(|s| s.camera.as_ref()))
        .chain((model.definitions.iter()).filter_map(|d| d.thumbnail_camera.as_ref()))
        .filter_map(|c| {
            let direction = c.twins.direction.current(&c.eye_m, &c.target_m)?;
            Some((camera(c).body[..48].to_vec(), direction))
        })
        .collect()
}

/// The camera of a definition that stores no thumbnail image: at
/// (0, 0, 1) looking along +Z, 30° field of view, as every group's
/// definition holds it.
fn empty_camera() -> Camera17 {
    let mut cam = Camera17::default();
    let b = &mut cam.body;
    for (k, v) in [0.0, 0.0, 1.0, 0.0, 0.0, 2.0, 0.0, 1.0, 0.0]
        .iter()
        .enumerate()
    {
        put(b, k * 8, &f64::to_le_bytes(*v));
    }
    b[88] = 1;
    put(b, 89, &30.0f64.to_le_bytes());
    put(b, 97, &1.0f64.to_le_bytes());
    put(&mut cam.tail, 9, &1.0f64.to_le_bytes());
    cam
}

/// One rendering value as the bytes of a field of `kind`.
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

/// A distance of the model (meters, negative for unset) as the file
/// stores it (inches).
fn stored(name: &str, v: RoValue) -> RoValue {
    match v {
        RoValue::F64(f) if name.ends_with("_m") && f >= 0.0 => RoValue::F64(inch(f)),
        v => v,
    }
}

/// The display settings a release's block has no byte for (§14,
/// [`Release::rendering_parts`]) that `ro` sets otherwise than the
/// default document, by name: what a file of the release cannot keep.
fn rendering_lost(ro: &RenderingOptions, release: Release) -> Vec<&'static str> {
    let held = |o: usize| {
        release
            .rendering_parts()
            .iter()
            .any(|&(a, b)| (a..b).contains(&o))
    };
    let mut default = RenderingOptions::sketchup_default();
    if !held(ENDPOINTS_LENGTH_OFF) {
        default.endpoints_length = ENDPOINTS_LENGTH_UNSTORED;
    }
    RO_FIELDS
        .iter()
        .zip(ro.values().into_iter().zip(default.values()))
        .filter(|(f, ((_, a), (_, b)))| {
            (f.off17.is_some_and(|o| !held(o)) && a.is_some() && a != b)
                || (f.off17.is_none()
                    && f.item.is_none()
                    && a.as_ref().is_some_and(|v| only_2026_set(f.name, v)))
        })
        .map(|(f, _)| f.name)
        .chain(
            // A release before 2020 holds one switch for hidden geometry
            // and hidden objects (§14.5).
            (release < Release::R2020 && ro.hidden_objects != ro.hidden_geometry)
                .then_some("hidden_objects"),
        )
        // Dashes off has no byte before 2019 (§14.5).
        .chain((release < Release::R2019 && ro.dashes == Some(false)).then_some("dashes"))
        .collect()
}

/// The notes of the display settings of scenes that a scene's block of no
/// release has a byte for, and that a style holds only for the view
/// (§14, §16.22): ambient occlusion, by scenes with a value of their own
/// other than the view's, or where the view holds none other than the one a
/// style without the setting takes, and the default section fill style, by
/// scenes with it on.
fn scene_own_settings_notes(model: &RawModel, release: Release) -> Vec<Note> {
    let default = RenderingOptions::sketchup_default();
    let view = model.rendering.as_ref().unwrap_or(&default);
    let shown: Vec<_> = (view.values().into_iter().zip(default.values()))
        .map(|((_, v), (_, d))| v.or(d))
        .collect();
    let scenes = || model.scenes.iter().filter_map(|s| s.rendering.as_ref());
    let ambient = scenes()
        .filter(|ro| {
            (RO_FIELDS.iter().zip(ro.values()).zip(&shown)).any(|((f, (_, own)), shown)| {
                let Some(own) = own.filter(|_| f.name.starts_with("ambient_occlusion")) else {
                    return false;
                };
                match shown {
                    Some(shown) => own != *shown,
                    None => {
                        f.item.and_then(style_constant)
                            != Some(crate::archive_xml::ro_item(f.kind, own).1.as_str())
                    }
                }
            })
        })
        .count();
    let fill_styles = scenes()
        .filter(|ro| ro.default_section_fill_style == Some(true))
        .count();
    let number = release.number();
    let mut out = Vec::new();
    if ambient > 0 {
        out.push(Note::counted(
            NoteKind::AmbientOcclusionSettings,
            ambient,
            format!("ambient occlusion settings of scenes are not stored by release {number}; {ambient} scenes written without their own"),
        ));
    }
    if fill_styles > 0 {
        out.push(Note::counted(
            NoteKind::SceneDefaultSectionFillStyle,
            fill_styles,
            format!("default section fill styles of scenes are not stored by release {number}; {fill_styles} scenes written without their own"),
        ));
    }
    out
}

/// Whether a setting no 2017 block byte and no style item holds is set
/// (`corpus/2027`).
fn only_2026_set(name: &str, v: &RoValue) -> bool {
    matches!((name, v), ("profiles_only", RoValue::Bool(true)))
}

/// The display settings block (§10.7) over the default document's, as
/// `release` holds it.
fn rendering(
    ro: Option<&RenderingOptions>,
    shadows_displayed: bool,
    release: Release,
) -> Rendering17 {
    let mut r = rendering_full(ro, shadows_displayed);
    r.fields.0 = release.rendering_of(&r.fields.0);
    r
}

fn rendering_full(ro: Option<&RenderingOptions>, shadows_displayed: bool) -> Rendering17 {
    let mut fields = rendering_block().to_vec();
    if let Some(ro) = ro {
        for (f, (_, v)) in RO_FIELDS.iter().zip(ro.values()) {
            // `hidden_objects` shares its byte with `hidden_geometry`,
            // which is the setting a 2017 file has.
            if f.name == "hidden_objects" {
                continue;
            }
            if let (Some(off), Some(v)) = (f.off17, v) {
                put(&mut fields, off, &ro_bytes(f.kind, stored(f.name, v)));
            }
        }
    }
    if let Some(m) = ro.and_then(|r| r.edges_mode.filter(|_| r.edges)) {
        put(&mut fields, 7, &m.to_le_bytes());
    }
    fields[SHADOWS_DISPLAYED] = shadows_displayed as u8;
    // The bytes releases after 2017 add (§14.5): the section fill colour
    // and switch, the dashes switch of 2019, the hidden-objects switch of
    // 2020.
    let colour = ro
        .and_then(|r| r.section_fill_color)
        .unwrap_or([0xff, 0, 0, 0]);
    fields.extend(colour);
    fields.push(ro.and_then(|r| r.section_fill).unwrap_or(false) as u8);
    fields.push(ro.and_then(|r| r.dashes).unwrap_or(true) as u8);
    fields.push(ro.is_some_and(|r| r.hidden_objects) as u8);
    Rendering17 {
        pre: Pre::default(),
        fields: Blob(fields),
    }
}

fn default_shadows() -> crate::ShadowInfo {
    crate::ShadowInfo {
        time: 1794144600,
        city: "Boulder (CO)".into(),
        country: "USA".into(),
        longitude: -105.242139,
        latitude: 40.018309,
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

/// A shadow record (§10.9).
fn shadow(s: &crate::ShadowInfo, release: Release) -> Shadow17 {
    let mut tail = [0u8; 14];
    tail[13..].copy_from_slice(&constants::stream_bytes::<1>(F::ShadowTail, release));
    tail[0] = s.north_displayed as u8;
    tail[1] = s.on_faces as u8;
    tail[2] = s.on_ground as u8;
    tail[3] = s.from_edges as u8;
    put(&mut tail, 4, &s.light.to_le_bytes());
    put(&mut tail, 8, &s.dark.to_le_bytes());
    tail[12] = s.use_sun_for_shading as u8;
    Shadow17 {
        pre: Pre::default(),
        time: s.time,
        a: s.daylight_saving as u8,
        city: S16::new(&s.city),
        country: S16::new(&s.country),
        longitude: s.longitude,
        latitude: s.latitude,
        tz_offset: s.tz_offset_h,
        north: s.north,
        tail,
    }
}

/// The axes (§10.10) but their drawing base; `shown` is whether a scene
/// displays them, and the table's on the model's.
fn axes(a: Option<&crate::settings::Axes>, shown: u8) -> Axes17 {
    let mut out = Axes17 {
        shown,
        ..Default::default()
    };
    if let Some(a) = a {
        out.origin = a.origin_in();
        out.x = a.x;
        out.y = a.y;
        out.z = a.z;
    }
    out
}

fn entry(key: &str, value: AttrVal) -> Entry {
    Entry {
        key: S16::new(key),
        value,
    }
}

/// A dictionary as the 2017 record, `level` dictionaries below those of its
/// owner, its children in a container of its own (§10.5); the store ids
/// follow the stream, a container before what it holds. An entry the record
/// cannot hold, an empty key, a value nested deeper than eight arrays or a
/// transform below release 8, is left out and counted in `lost`. `d` is
/// cut at the nesting limit
/// ([`bounded_dictionaries`](crate::bounded_dictionaries)).
fn named(d: &crate::Dictionary, release: Release, next_id: &mut u32, lost: &mut usize) -> Ptr {
    *next_id += 1;
    let id = *next_id;
    let mut pre = Pre::default();
    if !d.children.is_empty() {
        *next_id += 1;
        let container = *next_id;
        let dictionaries = d
            .children
            .iter()
            .map(|c| named(c, release, next_id, lost))
            .collect();
        pre.attrs = Ptr::new(
            container,
            Body::AttrContainer(AttrContainer {
                pre: Pre::default(),
                dictionaries,
            }),
        );
    }
    let body = AttrNamed {
        pre,
        name: S16::new(&d.name),
        entries: d
            .entries
            .iter()
            .filter_map(|(k, v)| {
                if k.is_empty() || depth(v) > 8 {
                    *lost += 1;
                    return None;
                }
                // Below release 8 a transform is left out where it
                // stands, as in the archive writers: a lone one with
                // its entry, one in an array alone.
                if release < Release::R8 && holds_transform(v) {
                    return without_transforms(v, lost).map(|v| entry(k, value17(&v)));
                }
                Some(entry(k, value17(v)))
            })
            .collect(),
        tail: d.flag,
        four: constants::stream_bytes(F::AttrNamedFour, release),
    };
    Ptr::new(id, Body::AttrNamed(body))
}

/// Whether `v` is, or an array holds, a [`Value::Transform`](crate::Value),
/// which the stream container writes from release 8 (type `0x14`; reading
/// takes it at any stream release).
fn holds_transform(v: &crate::Value) -> bool {
    match v {
        crate::Value::Transform(_) => true,
        crate::Value::Array(items) => items.iter().any(holds_transform),
        _ => false,
    }
}

/// `v` without its [`Value::Transform`](crate::Value) elements, each
/// counted in `lost`; `None` for a transform itself.
fn without_transforms(v: &crate::Value, lost: &mut usize) -> Option<crate::Value> {
    match v {
        crate::Value::Transform(_) => {
            *lost += 1;
            None
        }
        crate::Value::Array(items) => Some(crate::Value::Array(
            items
                .iter()
                .filter_map(|i| without_transforms(i, lost))
                .collect(),
        )),
        other => Some(other.clone()),
    }
}

/// How deep a value nests arrays.
fn depth(v: &crate::Value) -> usize {
    match v {
        crate::Value::Array(items) => 1 + items.iter().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

fn value17(v: &crate::Value) -> AttrVal {
    use crate::Value;
    match v {
        Value::Nil => AttrVal::Nil,
        Value::Int(x) => AttrVal::I32(*x),
        Value::Float(x) => AttrVal::F32(*x),
        Value::Double(x) => AttrVal::F64(*x),
        Value::Bool(b) => AttrVal::Bool(*b as u8),
        Value::Time(t) => AttrVal::Time(*t),
        Value::Text(s) => AttrVal::Str(S16::new(s)),
        Value::Array(items) => AttrVal::Array(items.iter().map(value17).collect()),
        Value::Bytes8(b) => AttrVal::Raw8(*b),
        Value::Vector(p) => AttrVal::Vec3(*p),
        Value::Direction(p) => AttrVal::Dir3(*p),
        Value::Transform(p) => AttrVal::Xform(*p),
    }
}

fn value_of(v: &AttrValue) -> crate::Value {
    match v {
        AttrValue::Int(i) => crate::Value::Int(*i),
        AttrValue::F64(f) => crate::Value::Double(*f),
        AttrValue::Bool(b) => crate::Value::Bool(*b),
    }
}

/// A font (§10.1).
fn font(f: &crate::Font) -> Font17 {
    let mut tail = [0u8; 15];
    tail[0] = f.bold as u8;
    tail[1] = f.italic as u8;
    put(&mut tail, 2, &f.size_pt.to_le_bytes());
    tail[6] = f.model_height as u8;
    put(&mut tail, 7, &f.height_in().to_le_bytes());
    Font17 {
        pre: Pre::default(),
        name: S16::new(&f.family),
        tail,
    }
}

/// The definitions in the order they can be written: each after the
/// definitions it places. Both containers need it: SketchUp's web app drops
/// a 2026 definition that places one written after it, and a 2017 object
/// is written where it is first mentioned. A file SketchUp wrote is already
/// in this order, and keeps it.
pub(crate) fn definition_order(model: &RawModel) -> Result<Vec<usize>, Error> {
    let n = model.definitions.len();
    let index_of_ref = |defref: u32| -> Option<usize> {
        model
            .definition_links
            .binary_search_by_key(&defref, |l| l.0)
            .ok()
            .map(|i| model.definition_links[i].1)
    };
    let runs = runs_by_def(model);
    let mut needs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, d) in model.definitions.iter().enumerate() {
        let Some(run) = run_of(model, &runs, d.map_index) else {
            continue;
        };
        for defref in run
            .placed
            .iter()
            .map(|p| p.defref)
            .chain(run.images.iter().map(|im| im.defref))
        {
            if let Some(j) = index_of_ref(defref) {
                if j != i {
                    needs[i].push(j);
                }
            }
        }
    }
    // The placements in the wrapper of a procedure's result count too.
    for p in &model.features.procedures {
        for r in &p.results {
            if p.definition < n && r.definition < n && r.definition != p.definition {
                needs[p.definition].push(r.definition);
            }
        }
    }
    // Depth-first, iteratively: a definition is placed after all it needs.
    let mut state = vec![0u8; n]; // 0 new, 1 open, 2 done
    let mut order = Vec::with_capacity(n);
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        let mut stack = vec![(root, 0usize)];
        state[root] = 1;
        while let Some((i, k)) = stack.pop() {
            if let Some(&j) = needs[i].get(k) {
                stack.push((i, k + 1));
                match state[j] {
                    0 => {
                        state[j] = 1;
                        stack.push((j, 0));
                    }
                    1 => {
                        return Err(Error::invalid_model(format!(
                            "model cannot be written: definitions {:?} and {:?} place each other",
                            model.definitions[i].name, model.definitions[j].name
                        )))
                    }
                    _ => {}
                }
            } else {
                state[i] = 2;
                order.push(i);
            }
        }
    }
    Ok(order)
}

/// The count of the placed images whose own values pass `f`.
fn images_with(model: &RawModel, f: impl Fn(&crate::ImageOwn) -> bool) -> usize {
    model
        .geometry
        .iter()
        .enumerate()
        .map(|(r, run)| {
            (0..run.images.len())
                .filter(|&i| f(model.image_own_or_none(r, i)))
                .count()
        })
        .sum()
}

/// The number of edges each curve of `run` is written with.
pub(crate) fn curve_members(run: &GeometryRun) -> Vec<u32> {
    let mut members = vec![0u32; run.curves.len()];
    for e in &run.mesh.edges {
        if let Some(n) = e.curve.and_then(|c| members.get_mut(c as usize)) {
            *n += 1;
        }
    }
    for (n, c) in members.iter_mut().zip(&run.curves) {
        if *n == 0 {
            *n = c.members;
        }
    }
    members
}

/// Whether a scene that saves its axes shows them. SketchUp turns a scene's
/// axes on when this byte is set whatever the rendering options say
/// (§10.10): the byte is the axes' visibility as the scene shows them.
/// `settings` is whether the scene saves its display settings.
pub(crate) fn scene_axes_shown(model: &RawModel, s: &Scene, settings: bool) -> bool {
    (settings.then_some(s.rendering.as_ref()).flatten())
        .or(model.rendering.as_ref())
        .is_none_or(|r| r.model_axes)
}

/// The word that ends a file from 2018.
pub(crate) fn tail_count(model: &RawModel) -> u32 {
    let planes = model.geometry.iter().map(|r| r.sections.len() as u32);
    1 + planes.sum::<u32>()
}

/// The materials of placed images, by index: an image's own material,
/// marked in both containers (§8.1, §16.6).
pub(crate) fn image_materials(model: &RawModel) -> HashSet<usize> {
    let runs = runs_by_def(model);
    model
        .definitions
        .iter()
        .filter(|d| d.kind == DefinitionKind::Image)
        .filter_map(|d| run_of(model, &runs, d.map_index))
        .flat_map(|r| r.mesh.faces.iter())
        .filter_map(|f| f.front_material)
        .filter_map(|slot| {
            model
                .material_links
                .iter()
                .find(|l| l.0 == slot)
                .map(|l| l.1)
        })
        .collect()
}

/// The first run of each definition, by map index.
fn runs_by_def(model: &RawModel) -> HashMap<usize, usize> {
    let mut runs = HashMap::new();
    for (i, r) in model.geometry.iter().enumerate() {
        if let Some(d) = r.def_index {
            runs.entry(d).or_insert(i);
        }
    }
    runs
}

/// The first run of the definition with `map_index`, from `runs_by_def`.
fn run_of<'m>(
    model: &'m RawModel,
    runs: &HashMap<usize, usize>,
    map_index: Option<usize>,
) -> Option<&'m GeometryRun> {
    runs.get(&map_index?).map(|&i| &model.geometry[i])
}

/// Whether a ring of vertices bounds no area, as `Model::validate` finds a
/// face without area, or has a point that is not finite: no direction can
/// be told for it.
pub(crate) fn bounds_no_area(ring: &[u32], vertices: &[[f64; 3]]) -> bool {
    let points: Vec<[f64; 3]> = ring.iter().map(|&v| vertices[v as usize]).collect();
    let n = crate::edit_mesh::newell(&points);
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    !(length > crate::edit_mesh::NO_AREA && length.is_finite())
}

/// The Newell normal of a ring of vertices.
pub(crate) fn newell(ring: &[u32], vertices: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0f64; 3];
    for k in 0..ring.len() {
        let a = vertices[ring[k] as usize];
        let b = vertices[ring[(k + 1) % ring.len()] as usize];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// Bring the member edges of each arc of an entity list in the order read
/// (C5) to where the first of them is first written, in the order
/// [`arc_order`] gives, unless they are first written in that order:
/// SketchUp takes the start vertex of the first member it reads for the
/// arc's start, and a list in the order of a 2021+ file, which names each
/// curve's first and last edge, need not hold them so. An edge is written
/// where it is first named, by the list or by an entity it bounds.
/// `edge_ids` is the object id of each edge, `written` the order of
/// [`arc_order`].
///
/// Only the arcs `take` admits, by their place in the run, are brought
/// together: a list read from a stream file is as SketchUp wrote it, and
/// only an arc an edit made in it is (rulings R14.3).
fn keep_arcs(
    items: &mut Vec<(Listed, Ptr)>,
    run: &GeometryRun,
    edge_ids: &[u32],
    written: &[usize],
    take: impl Fn(usize) -> bool,
) {
    let m = &run.mesh;
    let arcs: Vec<Vec<usize>> = (run.curves.iter().enumerate())
        .filter(|&(ci, c)| c.arc.is_some() && take(ci))
        .map(|(ci, _)| {
            let mine = |i: &usize| m.edges[*i].curve == Some(ci as u32);
            written.iter().copied().filter(mine).collect::<Vec<usize>>()
        })
        .filter(|members| members.len() > 1)
        .collect();
    if arcs.is_empty() {
        return;
    }
    let edge_of: HashMap<u32, usize> = (edge_ids.iter().enumerate())
        .map(|(i, &id)| (id, i))
        .collect();
    // Where each edge is first written: the item and the place within it.
    fn named(p: &mut Ptr, edge_of: &HashMap<u32, usize>, out: &mut Vec<usize>) {
        match p {
            Ptr::Null => {}
            Ptr::Ref(id) => out.extend(edge_of.get(id)),
            Ptr::New(o) => {
                out.extend(edge_of.get(&o.id));
                for q in body_ptrs(&mut o.body) {
                    named(q, edge_of, out);
                }
            }
        }
    }
    let mut first: HashMap<usize, (usize, usize)> = HashMap::new();
    for (at, (_, p)) in items.iter_mut().enumerate() {
        let mut edges = Vec::new();
        named(p, &edge_of, &mut edges);
        for (k, e) in edges.into_iter().enumerate() {
            first.entry(e).or_insert((at, k));
        }
    }
    // The arcs whose members are first written otherwise, each at the
    // item that first names one of them.
    let mut before: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut moved: HashSet<usize> = HashSet::new();
    for members in arcs {
        let mut held = members.clone();
        held.sort_by_key(|e| first.get(e).copied().unwrap_or((usize::MAX, 0)));
        if held == members {
            continue;
        }
        let at = members.iter().filter_map(|e| first.get(e)).min();
        let Some(&(at, _)) = at else { continue };
        moved.extend(members.iter().copied());
        before.entry(at).or_default().extend(members);
    }
    if before.is_empty() {
        return;
    }
    let held = std::mem::take(items);
    let mut edges: HashMap<usize, (Listed, Ptr)> = HashMap::new();
    let mut rest = Vec::with_capacity(held.len());
    for (at, item) in held.into_iter().enumerate() {
        match item.0 {
            Listed::Edge(i) if moved.contains(&i) => {
                edges.insert(i, item);
                rest.push((at, None));
            }
            _ => rest.push((at, Some(item))),
        }
    }
    for (at, item) in rest {
        for e in before.remove(&at).unwrap_or_default() {
            items.extend(edges.remove(&e));
        }
        items.extend(item);
    }
}

/// The order the edges of a run are written in: the model's, except
/// that the member edges of an arc take the places they hold in the
/// order of their parameter from the arc's start, unless that order is
/// no directed chain and the model's is one from the end nearest the
/// start. SketchUp takes the start
/// vertex of the first member it reads for the arc's start and turns the
/// frame of an arc whose first member lies elsewhere.
fn arc_order(run: &GeometryRun) -> Vec<usize> {
    let m = &run.mesh;
    let mut order: Vec<usize> = (0..m.edges.len()).collect();
    for (ci, c) in run.curves.iter().enumerate() {
        let Some(arc) = &c.arc else { continue };
        let places: Vec<usize> = (0..m.edges.len())
            .filter(|&i| m.edges[i].curve == Some(ci as u32))
            .collect();
        if places.len() < 2 {
            continue;
        }
        let angle = |v: u32| -> f64 {
            let p = m.vertices[v as usize];
            crate::mesh::arc_parameter(arc.center_m, arc.x_axis_m, arc.y_axis_m, p)
        };
        let turn = std::f64::consts::TAU;
        // An edge by the angle of its middle, counted from the start.
        // The ends are taken as a pair, so an edge stored against the
        // arc sorts where the same edge stored along it does; the last
        // member of a full circle, whose ends lie either side of the
        // start, has its middle on the far side of them.
        let from_start = |v: u32| (angle(v) - arc.start_rad).rem_euclid(turn);
        let key = |i: usize| -> f64 {
            let (a, b) = (from_start(m.edges[i].v0), from_start(m.edges[i].v1));
            let middle = (a + b) / 2.0;
            if (a - b).abs() > turn / 2.0 + 1e-9 {
                (middle + turn / 2.0).rem_euclid(turn)
            } else {
                middle
            }
        };
        let mut members: Vec<(f64, usize)> = places.iter().map(|&i| (key(i), i)).collect();
        if members.iter().any(|(k, _)| !k.is_finite()) {
            continue;
        }
        members.sort_by(|a, b| a.0.total_cmp(&b.0));
        let sorted: Vec<usize> = members.into_iter().map(|(_, i)| i).collect();
        // An arc whose start is not where the parameter order begins (its
        // chain runs toward decreasing parameter, or starts more than half
        // an edge inside) keeps the model's order when only that is one
        // directed chain, and it starts at the end nearest the arc's
        // start, as `add_curve` leaves it.
        let directed = |at: &[usize]| at.windows(2).all(|w| m.edges[w[0]].v1 == m.edges[w[1]].v0);
        if !directed(&sorted) && directed(&places) && starts_nearest(run, ci, &places) {
            continue;
        }
        for (place, i) in places.iter().zip(sorted) {
            order[*place] = i;
        }
    }
    order
}

/// Whether the first of an arc's member edges, at `places` in the run's
/// edge list, starts at the vertex whose parameter is nearest the arc's
/// start angle, the shorter way round: of the free ends of an open chain,
/// or of every vertex of a closed one.
fn starts_nearest(run: &GeometryRun, curve: usize, places: &[usize]) -> bool {
    let (m, turn) = (&run.mesh, std::f64::consts::TAU);
    let Some(arc) = run.curves[curve].arc.as_ref() else {
        return false;
    };
    let off = |v: u32| {
        let p = m.vertices[v as usize];
        let t = crate::mesh::arc_parameter(arc.center_m, arc.x_axis_m, arc.y_axis_m, p);
        let d = (t - arc.start_rad).rem_euclid(turn);
        d.min(turn - d)
    };
    let mut uses: HashMap<u32, usize> = HashMap::new();
    for &i in places {
        for v in [m.edges[i].v0, m.edges[i].v1] {
            *uses.entry(v).or_default() += 1;
        }
    }
    let open = uses.values().any(|&n| n == 1);
    let nearest = (uses.iter())
        .filter(|x| !open || *x.1 == 1)
        .map(|x| off(*x.0))
        .fold(f64::INFINITY, f64::min);
    places
        .first()
        .is_some_and(|&i| off(m.edges[i].v0) <= nearest)
}

/// Whether a ring turns the same way at every corner, by a clear margin:
/// what the loop's convexity byte says (§6.3). A loop with a straight or
/// reflex corner is written as not convex, the general case.
pub(crate) fn convex(ring: &[u32], vertices: &[[f64; 3]], normal: [f64; 3]) -> bool {
    let n = ring.len();
    let mut sign = 0.0f64;
    for k in 0..n {
        let (a, b, c) = (
            vertices[ring[k] as usize],
            vertices[ring[(k + 1) % n] as usize],
            vertices[ring[(k + 2) % n] as usize],
        );
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let w = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
        let cross = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        let len =
            (u.iter().map(|x| x * x).sum::<f64>() * w.iter().map(|x| x * x).sum::<f64>()).sqrt();
        if len == 0.0 {
            return false;
        }
        let turn = (cross[0] * normal[0] + cross[1] * normal[1] + cross[2] * normal[2]) / len;
        if turn.abs() < 1e-6 || (sign != 0.0 && turn.signum() != sign) {
            return false;
        }
        sign = turn.signum();
    }
    n >= 3
}

impl<'m> Builder<'m> {
    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    fn guid(&mut self, hex: &str) -> [u8; 16] {
        crate::archive_build::guid_bytes(hex)
            .unwrap_or_else(|| crate::archive_build::random_guid(&mut self.seed))
    }

    /// Count the dictionaries the nesting limit leaves out of `owner`'s.
    fn count_cut(&mut self, owner: crate::Owner) {
        let left = self.cut.get(&owner).map_or(0, |c| c.dictionaries);
        if self.release.has_attributes() {
            self.lost_deep += left;
        } else {
            self.lost_dictionaries += left;
        }
    }

    /// The attribute container of an owner (§10.5): its dictionaries and
    /// `more` (a face's texture placement); null when there is nothing.
    fn container(&mut self, owner: crate::Owner, more: Vec<Ptr>) -> Ptr {
        let dicts = self.dicts.get(&owner).cloned().unwrap_or_default();
        // An owner read with a container that holds nothing keeps it at
        // releases 4 to 6, which wrote it (§10.5).
        let empty = dicts.is_empty() && more.is_empty();
        let kept = empty
            && (crate::Release::R4..=crate::Release::R6).contains(&self.release)
            && self.carried.values.holds_empty_container(owner);
        if empty && !kept {
            return Ptr::Null;
        }
        // A release without attributes (§14, 3 → 4) holds no container;
        // the notes count what is left out.
        if !self.release.has_attributes() {
            self.lost_dictionaries += count_dictionaries(&dicts);
            if owner != crate::Owner::Model {
                self.count_cut(owner);
            }
            self.lost_placements += more.len();
            return Ptr::Null;
        }
        // The model's own are written in two parts and counted once, where
        // they are taken apart.
        if owner != crate::Owner::Model {
            self.count_cut(owner);
        }
        let mut lost = 0;
        let mut children: Vec<Ptr> = dicts
            .iter()
            .map(|d| named(d, self.release, &mut self.next_id, &mut lost))
            .collect();
        if lost > 0 {
            self.notes.push(Note::counted(NoteKind::DictionaryEntriesLeftOut, lost, format!(
                "{lost} dictionary entries with an empty key, arrays nested past eight, or values or array elements the release cannot hold are left out"
            )));
        }
        children.extend(more);
        let id = self.id();
        Ptr::new(
            id,
            Body::AttrContainer(AttrContainer {
                pre: Pre::default(),
                dictionaries: children,
            }),
        )
    }

    fn material_ptr(&self, slot: u16) -> Ptr {
        match self.material_of_slot.get(&slot) {
            Some(&id) if slot != 0 => Ptr::Ref(id),
            _ => Ptr::Null,
        }
    }

    fn layer_ptr(&self, slot: u16) -> Ptr {
        match self.layer_of_slot.get(&slot) {
            Some(&id) if slot != 0 => Ptr::Ref(id),
            _ => Ptr::Null,
        }
    }

    fn note_pid(&mut self, pid: u32, id: u32, is_root: bool, run: Option<usize>) {
        if pid == 0 {
            return;
        }
        if is_root {
            self.obj_of_pid.insert(pid, id);
        } else {
            self.obj_of_pid.entry(pid).or_insert(id);
        }
        if let Some(t) = run.and_then(|r| self.runs.get_mut(r)) {
            t.entities.entry(pid).or_insert(id);
        }
    }

    /// The object an anchor of an annotation in run `owner` names, and
    /// the instances leading to it from that run: through the placements
    /// `through` names (persistent ids, from that run down) when it names
    /// any, else the run itself first, then the definitions it places,
    /// depth first.
    fn locate(
        &self,
        owner: Option<usize>,
        pid: u32,
        vertex: bool,
        through: &[u32],
    ) -> Option<(u32, Vec<u32>)> {
        let model = self.model;
        let find = |r: usize| -> Option<u32> {
            let t = self.runs.get(r)?;
            let (first, second) = if vertex {
                (&t.vertices, &t.entities)
            } else {
                (&t.entities, &t.vertices)
            };
            first.get(&pid).or_else(|| second.get(&pid)).copied()
        };
        let run_of_ref = |defref: u32| -> Option<usize> {
            let i = model
                .definition_links
                .binary_search_by_key(&defref, |l| l.0)
                .ok()?;
            let map_index = model.definitions[model.definition_links[i].1].map_index?;
            model
                .geometry
                .iter()
                .position(|r| r.def_index == Some(map_index))
        };
        fn dfs(
            b: &Builder,
            r: usize,
            find: &dyn Fn(usize) -> Option<u32>,
            run_of_ref: &dyn Fn(u32) -> Option<usize>,
            path: &mut Vec<u32>,
            depth: usize,
        ) -> Option<u32> {
            if let Some(id) = find(r) {
                return Some(id);
            }
            if depth > 64 {
                return None;
            }
            for p in &b.model.geometry[r].placed {
                let (Some(child), Some(&inst)) = (
                    run_of_ref(p.defref),
                    b.runs.get(r).and_then(|t| t.instances.get(&p.pid)),
                ) else {
                    continue;
                };
                path.push(inst);
                if let Some(id) = dfs(b, child, find, run_of_ref, path, depth + 1) {
                    return Some(id);
                }
                path.pop();
            }
            None
        }
        // A definition placed more than once holds the entity once per
        // placement; the path tells which of them the anchor is on. A
        // path the file left short (a step it does not resolve) is
        // followed as far as it goes, and the search continues below
        // the placement it reached rather than from the owner.
        let r = owner?;
        let mut path = Vec::with_capacity(through.len());
        let mut at = r;
        for &step in through {
            let Some(p) = model
                .geometry
                .get(at)
                .and_then(|g| g.placed.iter().find(|p| p.pid == step))
            else {
                break;
            };
            let Some(&inst) = self.runs.get(at).and_then(|t| t.instances.get(&step)) else {
                break;
            };
            let Some(child) = run_of_ref(p.defref) else {
                break;
            };
            path.push(inst);
            at = child;
        }
        if let Some(id) = find(at) {
            return Some((id, path));
        }
        if let Some(id) = dfs(self, at, &find, &run_of_ref, &mut path, 0) {
            return Some((id, path));
        }
        let mut path = Vec::new();
        let id = dfs(self, r, &find, &run_of_ref, &mut path, 0)?;
        Some((id, path))
    }

    /// The value kept for `field` of the first of `owners` that has one of
    /// `len` bytes; `None` for the writer's own. The same value of the others
    /// is written with it.
    fn kept_constant(
        &mut self,
        field: F,
        kind: OwnerKind,
        owners: &[(ConstOwner, u32)],
        len: Option<usize>,
    ) -> Option<Vec<u8>> {
        if !self.kept {
            return None;
        }
        let held = |&(owner, place): &(ConstOwner, u32)| {
            let (key, value) = self.carried.stream_constant(field, kind, owner, place)?;
            len.is_none_or(|n| n == value.len()).then_some((key, value))
        };
        let value = owners.iter().find_map(held)?.1.to_vec();
        let all: Vec<_> = (owners.iter().filter_map(held))
            .filter(|(_, v)| *v == value)
            .map(|(key, _)| key)
            .collect();
        self.placed.extend(all);
        Some(value)
    }

    /// Write `field` of the object `owners` share in `out`: the value kept
    /// for them, else the table's. A field the release does not store is left
    /// as it is.
    fn constant(
        &mut self,
        field: F,
        kind: OwnerKind,
        owners: &[(ConstOwner, u32)],
        out: &mut [u8],
    ) {
        let Some(literal) = constants::stream_literal(field, self.release) else {
            return;
        };
        let held = self.kept_constant(field, kind, owners, Some(literal.len()));
        put(out, 0, held.as_deref().unwrap_or(literal));
    }

    /// [`constant`](Self::constant) for a number, 0 where the release does not
    /// store it.
    fn constant_u32(&mut self, field: F, kind: OwnerKind, owners: &[(ConstOwner, u32)]) -> u32 {
        let mut out = [0; 4];
        self.constant(field, kind, owners, &mut out);
        u32::from_le_bytes(out)
    }

    /// The same of a byte.
    fn constant_u8(&mut self, field: F, kind: OwnerKind, owner: ConstOwner) -> u8 {
        let mut out = [0];
        self.constant(field, kind, &[(owner, 0)], &mut out);
        out[0]
    }

    /// The same of a string.
    fn constant_text(&mut self, field: F, kind: OwnerKind, owner: ConstOwner) -> S16 {
        let Some(literal) = constants::stream_literal(field, self.release) else {
            return S16::default();
        };
        let held = self.kept_constant(field, kind, &[(owner, 0)], None);
        S16::new(&String::from_utf8_lossy(held.as_deref().unwrap_or(literal)))
    }

    /// `base` with the bytes that are no setting of an entity of `kind`, the
    /// one at `at` of its list in `container`.
    fn drawn(
        &mut self,
        kind: EntityKind,
        container: Option<usize>,
        at: usize,
        mut base: Drawbase,
    ) -> Drawbase {
        if !self.kept {
            return base;
        }
        let owner = [(ConstOwner::Entities { container, kind }, at as u32)];
        let row = OwnerKind::Entities(EntityKind::Drawn);
        let mut byte = |field, out: &mut u8| {
            self.constant(field, row, &owner, std::slice::from_mut(out));
        };
        if kind != EntityKind::Edge {
            byte(F::DrawbaseSoft, &mut base.soft);
            byte(F::DrawbaseSmooth, &mut base.smooth);
        }
        if !matches!(kind, EntityKind::Instance | EntityKind::Image) {
            byte(F::DrawbaseLocked, &mut base.locked);
        }
        base
    }

    /// `out` with the bytes no camera setting holds.
    fn camera_of(&mut self, mut out: Camera17, site: Site) -> Camera17 {
        let owner = [(ConstOwner::Camera(site), 0)];
        let mut one = out.one.to_le_bytes();
        self.constant(F::CameraOne, OwnerKind::Camera, &owner, &mut one);
        out.one = u16::from_le_bytes(one);
        self.constant(
            F::CameraBody,
            OwnerKind::Camera,
            &owner,
            &mut out.body[105..129],
        );
        out
    }

    /// The fields of a display settings block that no setting holds, where
    /// one is kept: the view's, or that of the scene `owner`.
    fn rendering_kept(&mut self, fields: &mut [u8], owner: ConstOwner) {
        if !self.kept {
            return;
        }
        let parts = self.release.rendering_parts();
        for (off, len) in constants::rendering_fields() {
            let (field, kind) = match owner {
                ConstOwner::File => (F::RenderingView(off), OwnerKind::File),
                _ => (F::RenderingScene(off), OwnerKind::Scene),
            };
            let mut start = 0;
            for &(a, b) in parts {
                if a <= off && off + len <= b {
                    let at = start + off - a;
                    self.constant(field, kind, &[(owner, 0)], &mut fields[at..at + len]);
                }
                start += b - a;
            }
        }
    }

    /// The drawing base of the axes of `owner`.
    fn axes_base(&mut self, field: F, kind: OwnerKind, owner: ConstOwner) -> Drawbase {
        let mut out = [0u8; 6];
        self.constant(field, kind, &[(owner, 0)], &mut out);
        let [hidden, casts_shadows, receives_shadows, soft, smooth, locked] = out;
        Drawbase {
            material: Ptr::Null,
            hidden,
            casts_shadows,
            receives_shadows,
            soft,
            smooth,
            locked,
            layer: Ptr::Null,
        }
    }

    /// The last bytes of the group block of the space of `owner`, in
    /// `groups`. One the release's build does not store is not written.
    fn space_groups(&mut self, kind: OwnerKind, owner: ConstOwner, space: &mut Space) {
        let mut out = [0u8; 2];
        self.constant(F::SpaceGroupsTail, kind, &[(owner, 0)], &mut out);
        let classes = crate::release::ClassVersions::of(self.release);
        let stored = self.release.group_run_len_in(classes) - 4;
        if out
            .get(stored..)
            .is_some_and(|past| past.iter().any(|&b| b != 0))
        {
            let held = (self.carried).stream_constant(F::SpaceGroupsTail, kind, owner, 0);
            if let Some(key) = held.map(|(key, _)| key) {
                self.placed.remove(&key);
            }
        }
        space.groups.3[4..].copy_from_slice(&out);
    }

    /// An image object, written once per distinct content: a material's
    /// texture, which materials share (§8.1), or a watermark's image, which
    /// `owners` name.
    fn dib(&mut self, bytes: &[u8], quality: Quality<'_>) -> Ptr {
        if let Some(&(id, written)) = self.dib_of_image.get(bytes) {
            if let Quality::Of(kind, owners) = quality {
                self.quality_placed(kind, owners, written);
            }
            return Ptr::Ref(id);
        }
        let id = self.id();
        let new = self.own_dib(id, bytes, quality);
        let written = match &new {
            Ptr::New(o) => match &o.body {
                Body::Dib(d) => d.quality,
                _ => 0,
            },
            _ => 0,
        };
        self.dib_of_image.insert(bytes.to_vec(), (id, written));
        new
    }

    /// The qualities kept for `owners` that are the one written are written.
    fn quality_placed(&mut self, kind: OwnerKind, owners: &[(ConstOwner, u32)], written: u32) {
        if !self.release.dib_has_quality() {
            return;
        }
        for &(owner, place) in owners {
            let held = (self.carried).stream_constant(F::DibQuality, kind, owner, place);
            let same = held.filter(|(_, v)| **v == written.to_le_bytes());
            self.placed.extend(same.map(|(key, _)| key));
        }
    }

    /// An image object of its own, shared with nothing: a preview, a
    /// stroke or a photo. SketchUp frees such an image with its owner,
    /// and one owned twice is freed twice.
    fn dib_alone(&mut self, bytes: &[u8], kind: OwnerKind, owner: ConstOwner, place: u32) -> Ptr {
        let id = self.id();
        self.own_dib(id, bytes, Quality::Of(kind, &[(owner, place)]))
    }

    fn own_dib(&mut self, id: u32, bytes: &[u8], quality: Quality<'_>) -> Ptr {
        let subtype = crate::archive_xml::image_type(bytes);
        let quality = match quality {
            _ if subtype != 1 => 0,
            Quality::Stored(Some(q)) => q,
            Quality::Stored(None) => {
                u32::from_le_bytes(constants::stream_bytes(F::DibQuality, self.release))
            }
            Quality::Of(kind, owners) => self.constant_u32(F::DibQuality, kind, owners),
        };
        Ptr::new(
            id,
            Body::Dib(Dib {
                subtype,
                data: Blob(bytes.to_vec()),
                quality,
            }),
        )
    }

    /// A fresh image object that is not shared (thumbnails).
    fn png(&mut self, w: u32, h: u32) -> Ptr {
        let id = self.id();
        Ptr::new(
            id,
            Body::Dib(Dib {
                subtype: 4,
                data: Blob(crate::archive_xml::flat_png(w, h, [0xF0, 0xF0, 0xF0])),
                quality: 0,
            }),
        )
    }

    /// A dimension's font, where the release holds one (§14,
    /// [`Release::dimension_has_font`]).
    fn dimension_font(&mut self, index: Option<usize>) -> Ptr {
        if self.release.dimension_has_font() {
            self.font_ptr(index)
        } else {
            Ptr::Null
        }
    }

    fn font_ptr(&mut self, index: Option<usize>) -> Ptr {
        let i = index.filter(|&i| i < self.fonts.len()).unwrap_or(0);
        self.fonts[i].ptr()
    }

    fn materials(&mut self) -> Vec<Ptr> {
        let model = self.model;
        let image_materials = image_materials(model);
        let mut ids = Vec::with_capacity(model.materials.len());
        let mut out = Vec::with_capacity(model.materials.len());
        let mut lost_averages = 0usize;
        let mut replaced_transparencies = 0usize;
        for (index, mat) in model.materials.iter().enumerate() {
            let id = self.id();
            ids.push(id);
            let owner = ConstOwner::Material(index);
            let mut m = Material17 {
                opacity: 1.0,
                empty: self.constant_text(F::MaterialEmpty, OwnerKind::Material, owner),
                ..Default::default()
            };
            let (name, opacity) = match mat {
                Material::Solid {
                    name,
                    rgba,
                    opacity,
                    colorize_type,
                } => {
                    // The alpha byte is the model's (§8.1), which need not
                    // be the one the opacity gives.
                    m.rgba = *rgba;
                    m.colorize = *colorize_type;
                    (name, *opacity)
                }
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
                    m.colorize = *colorize_type;
                    // An uncolorized texture with no stored average writes
                    // its color where the average goes; grey only when it
                    // holds neither. The model is not changed.
                    let avg = avg_rgba
                        .or((!*colorized).then_some(*texture_avg_rgba).flatten())
                        .unwrap_or([128, 128, 128, 255]);
                    let image_avg = texture_avg_rgba.unwrap_or(avg);
                    match image_bytes {
                        Some(bytes) => {
                            let size = applied_size_in.unwrap_or((1.0, 1.0));
                            // Before release 6 the image is held in the
                            // texture, without a quality (§14).
                            let (image, embedded) = if self.release.texture_image_object() {
                                (self.dib(bytes, Quality::Stored(*jpeg_quality)), None)
                            } else {
                                let subtype = crate::archive_xml::image_type(bytes);
                                let dib = Dib {
                                    subtype,
                                    data: Blob(bytes.to_vec()),
                                    quality: 0,
                                };
                                (Ptr::Null, Some(dib))
                            };
                            m.texture = Some(Texture17 {
                                attrs: Ptr::Null,
                                b: self.constant_u8(F::TextureB, OwnerKind::Material, owner),
                                image,
                                embedded,
                                size_in: [size.0, size.1],
                                file_name: S16::new(texture.as_deref().unwrap_or("")),
                                avg_color: avg,
                                c: image_materials.contains(&index) as u8,
                            });
                            m.kind = if *colorized { 2 } else { 1 };
                        }
                        None => {
                            let alpha = if avg[3] == alpha_byte(*opacity) {
                                ""
                            } else {
                                ", with the opacity's alpha in place of its own"
                            };
                            self.notes.push(
                                Note::new(
                                    NoteKind::MaterialWithoutImage,
                                    format!(
                                        "material {name:?} has no image and is written as its color{alpha}"
                                    ),
                                )
                                .about(Subject::Owner(OwnerId::Material(MaterialId(index as u32)))),
                            )
                        }
                    }
                    // A colourised texture holds its tint in both colours;
                    // for any other the first is the image's average, which
                    // SketchUp takes for the material's colour, and the
                    // second the one carried beside it. A colourised texture's
                    // image average therefore has no place. Without a
                    // second colour, the first stands in for it, opaque. A
                    // colourised texture read from a stream file with two
                    // differing places has both written as held.
                    let second = if model.carried.holds_stream_places(index, mat) {
                        image_avg
                    } else if *colorized {
                        lost_averages += usize::from(image_avg != avg);
                        avg
                    } else {
                        texture_avg_rgba.unwrap_or([avg[0], avg[1], avg[2], 0xFF])
                    };
                    m.rgba = second;
                    // Without an image the record is a solid's: it holds the
                    // material's colour, and the opacity's alpha byte.
                    if image_bytes.is_none() {
                        m.rgba = [avg[0], avg[1], avg[2], alpha_byte(*opacity)];
                    }
                    (name, *opacity)
                }
            };
            m.name = S16::new(name);
            if m.texture.is_none() {
                m.solid_b = self.constant_u8(F::MaterialSolidB, OwnerKind::Material, owner);
            }
            m.pre.attrs = self.container(crate::Owner::Material(index), Vec::new());
            m.pre.pid = self.pids.keep_object(self.claims.material(index));
            // The record stores the transparency; the flag says whether
            // it applies.
            m.use_opacity = (opacity < 1.0) as u8;
            // An opaque material stores 1 there, as with the flag off
            // the record's number does not apply.
            m.opacity = if opacity < 1.0 {
                1.0 - opacity.max(0.0)
            } else {
                1.0
            };
            if let Some(s) = model.carried.transparency(index, mat, None) {
                m.opacity = s.value;
                m.use_opacity = s.flag;
            } else if let Some(s) = model.carried.transparency_dropped(index, mat, None) {
                replaced_transparencies += usize::from(
                    s.value.to_bits() != m.opacity.to_bits() || s.flag != m.use_opacity,
                );
            }
            out.push(Ptr::new(id, Body::Material(Box::new(m))));
        }
        if replaced_transparencies > 0 {
            self.notes.push(crate::carried::replaced_note(
                crate::CarriedFamily::MaterialSource,
                replaced_transparencies,
            ));
        }
        if lost_averages > 0 {
            self.notes.push(Note::counted(
                NoteKind::TextureAverageColor,
                lost_averages,
                format!(
                    "{lost_averages} average colors of textures are left out: a stream file \
                     holds the tint of a colorized texture and not the average of its image"
                ),
            ));
        }
        for (slot, index) in &model.material_links {
            if let Some(&id) = ids.get(*index) {
                self.material_of_slot.insert(*slot, id);
            }
        }
        out
    }

    fn layer(&mut self, index: usize, l: &crate::Layer) -> Layer17 {
        let mut out = crate::stream_defaults::layer(l, self.release);
        if self.kept {
            let (kind, owner) = (OwnerKind::Layer, ConstOwner::Layer(index));
            let owners = [(owner, 0)];
            self.constant(F::LayerTwo, kind, &owners, &mut out.two);
            out.empty = self.constant_text(F::LayerEmpty, kind, owner);
            out.kind = self.constant_u32(F::LayerKind, kind, &owners);
            out.colorize = self.constant_u32(F::LayerColorize, kind, &owners);
        }
        out
    }

    /// The value carried for `field` of the owner at `index` while the owner
    /// is as read (D7); `None` where the writer writes its own value. One
    /// read for an owner no longer as read is counted where it differs
    /// from `ours`, that value.
    fn opaque(
        &mut self,
        field: OpaqueField,
        index: usize,
        ours: impl FnOnce() -> OpaqueValue,
    ) -> Option<OpaqueValue> {
        if let Some(v) = self.carried.opaque(field, index) {
            return Some(v.clone());
        }
        if let Some(read) = self.carried.opaque_dropped(field, index) {
            if *read != ours() {
                self.opaque_replaced += 1;
            }
        }
        None
    }

    /// The items read for the style at `index` (§10.8) while it is as
    /// read. Those of a style no longer as read are counted where the write
    /// loses one.
    fn style_replay(&mut self, index: usize, s: &crate::Style) -> Option<StyleItems> {
        let field = OpaqueField::StyleItems;
        if let Some(OpaqueValue::Items(r)) = self.carried.opaque(field, index) {
            return Some((**r).clone());
        }
        if let Some(OpaqueValue::Items(r)) = self.carried.opaque_dropped(field, index) {
            let r = (**r).clone();
            let now = style_items(self.release, Some(index), s, &s.settings, &mut Vec::new());
            if style_items_lost(&r, &now) {
                self.opaque_replaced += 1;
            }
        }
        None
    }

    /// The items of the current style as read (§10.8, rulings R14.1),
    /// while the display settings and the active style are as read. Once
    /// either changed the writer derives them from `settings` and the
    /// active style `s`, and counts them where that loses one.
    fn current_replay(
        &mut self,
        index: Option<usize>,
        s: &crate::Style,
        settings: &RenderingOptions,
    ) -> Option<StyleItems> {
        let r = self.carried.stream_working()?.clone();
        let model = self.model;
        let hatch = model.features.render_hatch.as_ref();
        if self
            .carried
            .unedited(model.rendering.as_ref(), hatch)
            .is_some()
        {
            return Some(r);
        }
        let mut now = style_items(self.release, index, s, settings, &mut Vec::new());
        follow_switches(self.release, &mut now, model.rendering.as_ref());
        if style_items_lost(&r, &now) {
            self.working_replaced += 1;
        }
        None
    }

    /// One where the GUID a 2021+ file's current-settings record held is
    /// not the active style's (rulings R14.2): a stream file's current style
    /// has the active style's alone.
    fn current_guid_replaced(&self, active: &crate::Style) -> usize {
        let held = self.carried.current_guid_read();
        let written = crate::archive_build::guid_bytes(&active.guid);
        held.is_some_and(|g| Some(g) != written) as usize
    }

    /// The value carried for `field` of the entity of fingerprint `print`,
    /// at `place` within it (D7); `None` where the writer writes its own.
    /// What no entity of the write takes is counted at the end.
    fn opaque_entity(&mut self, field: OpaqueField, print: u64, place: u32) -> Option<OpaqueValue> {
        let v = self.carried.opaque_entity(field, print, place)?.clone();
        self.opaque_used.insert((field, print, place));
        Some(v)
    }

    /// The id of an object that always has one: the one it claims when it
    /// is free, else a new one.
    fn object_pid(&mut self, id: Claim) -> u32 {
        match self.pids.keep_object(id) {
            0 => {
                let fresh = self.pids.fresh();
                crate::census::renumbered(id.held, fresh.into());
                fresh
            }
            kept => kept,
        }
    }

    /// The twelve stock dash patterns, each a new object.
    fn stock_styles(&mut self) -> Vec<Ptr> {
        let names = constants::stream_per_ordinal(F::LineStyleName);
        let patterns = constants::stream_per_ordinal(F::LineStylePattern);
        names
            .iter()
            .zip(patterns)
            .enumerate()
            .map(|(k, (name, pattern))| {
                let owner = [(ConstOwner::File, k as u32)];
                let mut text = |field, stock: &[u8]| {
                    let held = self.kept_constant(field, OwnerKind::File, &owner, None);
                    S16::new(&String::from_utf8_lossy(held.as_deref().unwrap_or(stock)))
                };
                let name = text(F::LineStyleName, name);
                let pattern = text(F::LineStylePattern, pattern);
                let mut scales = [0; 24];
                self.constant(F::LineStyleScales, OwnerKind::File, &owner, &mut scales);
                let scale = |i: usize| {
                    let mut b = [0; 8];
                    b.copy_from_slice(&scales[8 * i..8 * i + 8]);
                    f64::from_le_bytes(b)
                };
                let pid = self.object_pid(self.claims.line_style(k));
                let id = self.id();
                let attrs = self.container(crate::Owner::LineStyle(k), Vec::new());
                Ptr::new(
                    id,
                    Body::LineStyle(Box::new(crate::stream_file::LineStyle17 {
                        pre: Pre { attrs, pid },
                        zero: u16::from_le_bytes(constants::stream_bytes(
                            F::LineStyleZero,
                            self.release,
                        )),
                        pid2: pid,
                        name,
                        pattern,
                        scales: [scale(0), scale(1), scale(2)],
                    })),
                )
            })
            .collect()
    }

    /// A layer folder with the folders and layers in it (2020, §14);
    /// `next` is its place in pre-order, which names its dictionaries.
    fn layer_folder(&mut self, g: &crate::LayerFolder, next: &mut usize) -> Ptr {
        let pid = self.object_pid(self.claims.layer_folder(*next));
        let id = self.id();
        let attrs = self.container(crate::Owner::LayerFolder(*next), Vec::new());
        *next += 1;
        let children = g
            .folders
            .iter()
            .map(|c| self.layer_folder(c, next))
            .collect();
        let layers = g
            .layers
            .iter()
            .filter_map(|&i| self.layer_ids.get(i).map(|&id| Ptr::Ref(id)))
            .collect();
        Ptr::new(
            id,
            Body::LayerGroup(Box::new(crate::stream_file::LayerGroup17 {
                pre: Pre { attrs, pid },
                name: S16::new(&g.name),
                children,
                layers,
                hidden: g.hidden as u8,
            })),
        )
    }

    fn layers(&mut self) -> Vec<Ptr> {
        let model = self.model;
        let mut layers = model.layers.clone();
        if layers.is_empty() {
            layers.push(default_layer());
        }
        let mut out = Vec::with_capacity(layers.len());
        if self.release.has_line_styles() {
            self.stock_line_styles = self.stock_styles();
            // Only the twelve stock styles are written; the dictionaries
            // of any other line style are left out and counted.
            let extra: usize = self
                .dicts
                .iter()
                .filter(|(o, _)| matches!(o, crate::Owner::LineStyle(k) if *k >= constants::stream_per_ordinal(F::LineStyleName).len()))
                .map(|(o, d)| count_dictionaries(d) + self.cut.get(o).map_or(0, |c| c.dictionaries))
                .sum();
            self.lost_dictionaries += extra;
        }
        // A line style past the stock ones is left out, and its layer
        // keeps the default line style.
        let mut dropped: Vec<(usize, String)> = Vec::new();
        let mut lost_colours = 0;
        for (index, l) in layers.iter().enumerate() {
            let id = self.id();
            self.layer_ids.push(id);
            let mut body = self.layer(index, l);
            // What its color material stored, from either container; the
            // promo state has no place here.
            if let Some(stored) = model.carried.layer_colour(index, l) {
                body.opacity = stored.opacity;
                body.use_opacity = stored.flag;
            } else if let Some(read) = model.carried.layer_colour_dropped(index, l) {
                lost_colours += usize::from(
                    read.opacity.to_bits() != body.opacity.to_bits()
                        || read.flag != body.use_opacity,
                );
            }
            if self.release.layer_has_words() {
                if let Some(&(_, v)) = model
                    .features
                    .layer_page_behavior
                    .iter()
                    .find(|(li, _)| *li == index)
                {
                    body.tail = v;
                }
            }
            if self.release.layer_has_style() {
                if let Some(&(_, s)) = model
                    .features
                    .layer_line_styles
                    .iter()
                    .find(|(li, _)| *li == index)
                {
                    match self.stock_line_styles.get_mut(s) {
                        Some(slot) => {
                            // The first user holds the object, the rest and
                            // the style list refer back to it.
                            let sid = slot.id().unwrap_or(0);
                            body.style = std::mem::replace(slot, Ptr::Ref(sid));
                        }
                        None => dropped.push((index, format!("{:?}", l.name))),
                    }
                }
            }
            body.pre.attrs = self.container(crate::Owner::Layer(index), Vec::new());
            let [own, colour] = self.claims.layer(index);
            body.pre.pid = self.pids.keep_object(own);
            body.pid2 = self.pids.keep_object(colour);
            out.push(Ptr::new(id, Body::Layer(Box::new(body))));
        }
        if !dropped.is_empty() {
            let names: Vec<&str> = dropped.iter().map(|(_, n)| n.as_str()).collect();
            let note = Note::new(
                NoteKind::CustomLayerLineStyle,
                format!(
                    "the line style of layer(s) {} is not one of the stock styles this release holds: left out, and the layer takes the default line style",
                    names.join(", ")
                ),
            );
            self.notes.push(match dropped.as_slice() {
                [(layer, _)] => note.about(crate::Subject::Owner(crate::OwnerId::Layer(
                    crate::LayerId(*layer as u32),
                ))),
                _ => note,
            });
        }
        if lost_colours > 0 {
            self.notes.push(crate::carried::replaced_note(
                crate::CarriedFamily::MaterialSource,
                lost_colours,
            ));
        }
        for (slot, index) in &model.layer_links {
            if *index != 0 {
                if let Some(&id) = self.layer_ids.get(*index) {
                    self.layer_of_slot.insert(*slot, id);
                }
            }
        }
        out
    }

    fn drawbase(&self, material: u16, hidden: bool, layer: u16) -> Drawbase {
        Drawbase {
            material: self.material_ptr(material),
            hidden: hidden as u8,
            layer: self.layer_ptr(layer),
            soft: self.drawn[0],
            smooth: self.drawn[1],
            locked: self.drawn[2],
            ..Default::default()
        }
    }

    /// The face's texture placement, a child of its attribute container
    /// (§9).
    fn face_texture(&mut self, t: &crate::FaceTexture, owner: ConstOwner, at: usize) -> Ptr {
        let mut k = [0.0f64; 24];
        k[..9].copy_from_slice(&t.front);
        k[9..12].copy_from_slice(&t.front_extra);
        k[12..21].copy_from_slice(&t.back);
        k[21..].copy_from_slice(&t.back_extra);
        let ftc = Ftc17 {
            pre: Pre::default(),
            zero: self.constant_u32(
                F::FtcZero,
                OwnerKind::Entities(EntityKind::Face),
                &[(owner, at as u32)],
            ),
            k,
            front_pins: t.front_pins.iter().take(4).copied().collect(),
            back_pins: t.back_pins.iter().take(4).copied().collect(),
            flags: t.flags,
        };
        let child = self.id();
        Ptr::new(child, Body::Ftc(Box::new(ftc)))
    }

    /// An anchor (§10.1) of an annotation in run `owner`; `None` when it
    /// names an entity the file does not hold. `four` is the list of the
    /// annotation and the anchor's place among those of the list.
    fn anchor(
        &mut self,
        a: &crate::settings::Anchor,
        owner: Option<usize>,
        four: (ConstOwner, usize),
    ) -> Option<Anchor17> {
        let located = a
            .entity
            .and_then(|p| self.locate(owner, p, a.kind == 2, &a.path));
        // An anchor may name no entity and hold a point alone (a
        // dimension whose ends are free), and an anchor of kind 0 is a
        // point whatever it names. Any other needs the entity it names,
        // and a vertex anchor, which stores no point, its vertex.
        let needs_entity = a.kind == 2 || (a.kind != 0 && a.entity.is_some());
        if located.is_none() && needs_entity {
            return None;
        }
        let (resolved, path) = match located {
            Some((id, path)) => (Some(id), path),
            None => (None, Vec::new()),
        };
        // Where two edges meet (kind 9), the second edge too: SketchUp does
        // not open a file holding such an anchor without it.
        let second = a
            .second
            .and_then(|p| self.locate(owner, p, false, &a.second_path));
        if a.kind == 9 && second.is_none() {
            return None;
        }
        let (second, second_path) = match second {
            Some((id, path)) => (Ptr::Ref(id), path),
            None => (Ptr::Null, Vec::new()),
        };
        // A vertex anchor stores no point: the vertex gives it.
        let point = match a.kind {
            2 => [0.0; 3],
            _ => a.point_in(),
        };
        Some(Anchor17 {
            kind: a.kind,
            four: self.constant_u32(
                F::AnchorFour,
                OwnerKind::Entities(EntityKind::Anchored),
                &[(four.0, four.1 as u32)],
            ),
            point,
            entity: resolved.map(Ptr::Ref).unwrap_or(Ptr::Null),
            second,
            path: path.into_iter().map(Ptr::Ref).collect(),
            second_path: second_path.into_iter().map(Ptr::Ref).collect(),
        })
    }

    /// A run's relationships (§7.1), naming entities the run's list
    /// already holds; one whose entity the run lacks is left out.
    fn relationships(&mut self, run: &GeometryRun) -> Vec<Ptr> {
        let ri = self
            .model
            .geometry
            .iter()
            .position(|r| std::ptr::eq(r, run));
        let mut out = Vec::new();
        for [a, b] in &run.relationships {
            let id = |p: &u32| {
                ri.and_then(|r| self.runs.get(r))
                    .and_then(|t| t.entities.get(p).or_else(|| t.vertices.get(p)))
                    .copied()
            };
            match (id(a), id(b)) {
                (Some(a), Some(b)) => {
                    let body = Body::Relationship(Relationship17 {
                        pre: Pre::default(),
                        a: Ptr::Ref(a),
                        b: Ptr::Ref(b),
                    });
                    out.push(Ptr::new(self.id(), body));
                }
                _ => self.notes.push(Note::new(NoteKind::DanglingRelationship, format!(
                    "a relationship names entities {a} and {b}, which its list does not hold, and is left out"
                ))),
            }
        }
        out
    }

    /// Keep the ends a file before release 4 named for the curves of the
    /// run at `r`, written as `curves` and `edge_ids`.
    fn name_curve_ends(&mut self, r: usize, run: &GeometryRun, curves: &[Once], edge_ids: &[u32]) {
        let m = &run.mesh;
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); run.curves.len()];
        for (i, e) in m.edges.iter().enumerate() {
            if let Some(list) = e.curve.and_then(|c| members.get_mut(c as usize)) {
                list.push(i);
            }
        }
        let order = self.model.carried.entity_order();
        for (ci, ((c, list), once)) in run.curves.iter().zip(&members).zip(curves).enumerate() {
            let named = order
                .pointer_ends(r, ci, &m.edges)
                .and_then(|ends| crate::views_mesh::kept_ends(list, c.arc.as_ref(), m, ends));
            if let Some((first, last)) = named {
                self.curve_names
                    .push([once.id, edge_ids[first], edge_ids[last]]);
            }
        }
    }

    /// The entity list of one run, and its active section plane; `container`
    /// is the definition whose list it is, `None` for the model's own.
    fn entities(&mut self, run: &GeometryRun, container: Option<usize>) -> (Vec<Ptr>, Ptr) {
        let model = self.model;
        let is_root = container.is_none();
        let owner_of = |kind| ConstOwner::Entities { container, kind };
        let m = &run.mesh;
        let mut out: Vec<Ptr> = Vec::new();
        // The entity each of `out` is, for the order read (C5).
        let mut keys: Vec<Listed> = Vec::new();
        let ri = model.geometry.iter().position(|r| std::ptr::eq(r, run));

        // Curves, written inside their first member edge.
        let members = curve_members(run);
        let mut curves: Vec<Once> = Vec::with_capacity(run.curves.len());
        for (ci, (c, n)) in run.curves.iter().zip(&members).enumerate() {
            let pre = Pre {
                attrs: match ri {
                    Some(r) => self.container(crate::Owner::Curve(r, ci), Vec::new()),
                    None => Ptr::Null,
                },
                pid: self
                    .pids
                    .keep(c.pid, ri.map(|r| crate::Owner::Curve(r, ci))),
            };
            let count = *n;
            let owner = [(owner_of(EntityKind::Curve), ci as u32)];
            let kind = OwnerKind::Entities(EntityKind::Curve);
            let body = match &c.arc {
                None => Body::Curve(Curve17 {
                    pre,
                    ends: Default::default(),
                    b: {
                        let mut b = [0];
                        self.constant(F::CurveB, kind, &owner, &mut b);
                        b[0]
                    },
                    members: count,
                }),
                Some(a) => {
                    let mut p = arc_params(a);
                    p[10] = self.model.carried.arcs().end(c.pid, a);
                    let mut head = [0u8; 5];
                    self.constant(F::ArcCurveHead0, kind, &owner, &mut head[..1]);
                    put(&mut head, 1, &count.to_le_bytes());
                    Body::ArcCurve(Box::new(ArcCurve17 {
                        pre,
                        ends: Default::default(),
                        head,
                        params: p,
                    }))
                }
            };
            let id = self.id();
            // A dimension can anchor on a curve (an arc's center).
            self.note_pid(c.pid, id, is_root, ri);
            curves.push(Once {
                id,
                body: Some(body),
            });
        }

        // Edges, each holding its vertices where they first appear.
        let mut vertex_ids: Vec<Option<u32>> = vec![None; m.vertices.len()];
        let mut edge_ids = Vec::with_capacity(m.edges.len());
        let mut edge_of_ends: HashMap<(u32, u32), usize> = HashMap::new();
        for (i, e) in m.edges.iter().enumerate() {
            edge_of_ends
                .entry((e.v0.min(e.v1), e.v0.max(e.v1)))
                .or_insert(i);
            edge_ids.push(self.id());
        }
        let written_order = arc_order(run);
        for &i in &written_order {
            let e = &m.edges[i];
            let id = edge_ids[i];
            let pid = self.pids.keep(e.pid, ri.map(|r| crate::Owner::Edge(r, i)));
            self.note_pid(e.pid, id, is_root, ri);
            let mut vertex = |b: &mut Builder, v: u32| -> Ptr {
                if let Some(id) = vertex_ids[v as usize] {
                    return Ptr::Ref(id);
                }
                let id = b.id();
                vertex_ids[v as usize] = Some(id);
                let model_pid = m.vertex_pids.get(v as usize).copied().unwrap_or(0);
                if model_pid != 0 {
                    if let Some(t) = ri.and_then(|r| b.runs.get_mut(r)) {
                        t.vertices.entry(model_pid).or_insert(id);
                    }
                }
                Ptr::new(
                    id,
                    Body::Vertex(Vertex17 {
                        pre: Pre {
                            attrs: match ri {
                                Some(r) => {
                                    b.container(crate::Owner::Vertex(r, v as usize), Vec::new())
                                }
                                None => Ptr::Null,
                            },
                            pid: b
                                .pids
                                .keep(model_pid, ri.map(|r| crate::Owner::Vertex(r, v as usize))),
                        },
                        p: m.inches_of(v as usize, inch_v),
                    }),
                )
            };
            let v0 = vertex(self, e.v0);
            let v1 = vertex(self, e.v1);
            let curve = match e.curve.and_then(|c| curves.get_mut(c as usize)) {
                Some(c) => c.ptr(),
                None => Ptr::Null,
            };
            let mut drawbase = self.drawbase(e.material.unwrap_or(0), e.hidden, e.layer);
            drawbase.soft = e.soft as u8;
            drawbase.smooth = e.smooth as u8;
            drawbase.casts_shadows = e.casts_shadows as u8;
            drawbase.receives_shadows = e.receives_shadows as u8;
            let drawbase = self.drawn(EntityKind::Edge, container, i, drawbase);
            keys.push(Listed::Edge(i));
            out.push(Ptr::new(
                id,
                Body::Edge(Box::new(Edge17 {
                    pre: Pre {
                        attrs: match ri {
                            Some(r) => self.container(crate::Owner::Edge(r, i), Vec::new()),
                            None => Ptr::Null,
                        },
                        pid,
                    },
                    drawbase,
                    v0,
                    v1,
                    curve,
                })),
            ));
        }

        if self.release.curve_has_ends() {
            if let Some(r) = ri {
                self.name_curve_ends(r, run, &curves, &edge_ids);
            }
        }

        // Faces: loops of edge uses. A use runs along its edge when its
        // direction byte is 0 and against it when 1; the uses follow the
        // loop, counter-clockwise about the normal on the outer loop and
        // clockwise on a hole.
        for (fi, f) in m.faces.iter().enumerate() {
            let id = self.id();
            let pid = self.pids.keep(f.pid, ri.map(|r| crate::Owner::Face(r, fi)));
            self.note_pid(f.pid, id, is_root, ri);
            let ftc = match &f.texture {
                Some(t) => vec![self.face_texture(t, owner_of(EntityKind::Face), fi)],
                None => Vec::new(),
            };
            let attrs = match ri {
                Some(r) => self.container(crate::Owner::Face(r, fi), ftc),
                None => {
                    let id = self.id();
                    match ftc.is_empty() {
                        true => Ptr::Null,
                        false => Ptr::new(
                            id,
                            Body::AttrContainer(AttrContainer {
                                pre: Pre::default(),
                                dictionaries: ftc,
                            }),
                        ),
                    }
                }
            };
            let n = f.normal;
            let plane = self
                .model
                .carried
                .planes()
                .get(f, &m.vertices)
                .unwrap_or_else(|| {
                    let d = crate::archive_build::plane_offset(f, m, inch_v);
                    [n[0], n[1], n[2], d]
                });
            let mut loops = Vec::with_capacity(1 + f.holes.len());
            let print = crate::carried::Planes::print(f, &m.vertices);
            for (k, ring) in std::iter::once(&f.outer).chain(&f.holes).enumerate() {
                let mut ring = ring.clone();
                // A ring wound against the normal is turned: the file holds
                // the outer loop counter-clockwise about it and a hole
                // clockwise. A ring that bounds no area, or has a point that
                // is not finite, is left as it is: stored so that the
                // reader, which turns a ring by the sign of its sum alone,
                // reads it back as held when it can. A ring that the reader
                // would turn either way cannot be read back as held.
                let turn = if bounds_no_area(&ring, &m.vertices) {
                    let read =
                        |r: &[u32]| crate::mesh::turned_on_read(r, &m.vertices, &plane, k != 0);
                    let mut back = ring.clone();
                    back.reverse();
                    read(&ring) && read(&back)
                } else {
                    let w = newell(&ring, &m.vertices);
                    let ccw = w[0] * n[0] + w[1] * n[1] + w[2] * n[2] > 0.0;
                    ccw != (k == 0)
                };
                if turn {
                    ring.reverse();
                }
                let loop_id = self.id();
                let mut uses = Vec::with_capacity(ring.len());
                for j in 0..ring.len() {
                    let (a, b) = (ring[j], ring[(j + 1) % ring.len()]);
                    // `validate` has checked that the edge exists.
                    let Some(&ei) = edge_of_ends.get(&(a.min(b), a.max(b))) else {
                        continue;
                    };
                    uses.push(Ptr::new(
                        self.id(),
                        Body::EdgeUse(EdgeUse17 {
                            pre: Pre::default(),
                            edge: Ptr::Ref(edge_ids[ei]),
                            dir: (m.edges[ei].v0 != a) as u8,
                            parent: Ptr::Ref(loop_id),
                        }),
                    ));
                }
                let ours = crate::stream_defaults::loop_convex(&ring, &m.vertices, n);
                let convex = self
                    .opaque_entity(OpaqueField::LoopConvex, print, k as u32)
                    .map_or(ours, |v| v.bytes_or([ours])[0]);
                loops.push(Ptr::new(
                    loop_id,
                    Body::Loop(Loop17 {
                        pre: Pre::default(),
                        c: [(k == 0) as u8, convex],
                        uses,
                    }),
                ));
            }
            keys.push(Listed::Face(fi));
            out.push(Ptr::new(
                id,
                Body::Face(Box::new(Face17 {
                    pre: Pre { attrs, pid },
                    drawbase: {
                        let base = Drawbase {
                            casts_shadows: f.casts_shadows as u8,
                            receives_shadows: f.receives_shadows as u8,
                            ..self.drawbase(f.front_material.unwrap_or(0), f.hidden, f.layer)
                        };
                        self.drawn(EntityKind::Face, container, fi, base)
                    },
                    plane,
                    loops,
                    back_material: self.material_ptr(f.back_material.unwrap_or(0)),
                })),
            ));
        }

        // Instances: components, groups, images.
        // (class, pid, defref, transform, material, hidden, layer, the
        // placement's own flags and GUID, and an image's own name)
        let placements = run
            .placed
            .iter()
            .map(|p| {
                let class = if p.is_group {
                    InstanceClass::Group
                } else {
                    InstanceClass::Component
                };
                (
                    class,
                    p.pid,
                    p.defref,
                    p.transform,
                    p.material,
                    p.hidden,
                    p.layer,
                    Some((
                        p.casts_shadows,
                        p.receives_shadows,
                        p.locked,
                        p.guid.as_str(),
                    )),
                    None,
                )
            })
            .chain(run.images.iter().enumerate().map(|(i, im)| {
                let own = ri.map_or(crate::ImageOwn::NONE, |r| model.image_own_or_none(r, i));
                (
                    InstanceClass::Image,
                    im.pid,
                    im.defref,
                    im.transform,
                    own.material,
                    im.hidden,
                    im.layer,
                    Some((
                        im.casts_shadows,
                        im.receives_shadows,
                        own.locked,
                        own.guid.as_str(),
                    )),
                    Some(own.name.as_str()),
                )
            }));
        for (k, (class, model_pid, defref, transform, material, hidden, layer, own, image_name)) in
            placements.enumerate()
        {
            let def = model
                .definition_links
                .binary_search_by_key(&defref, |l| l.0)
                .ok()
                .and_then(|i| {
                    self.def_ids
                        .get(model.definition_links[i].1)
                        .copied()
                        .flatten()
                });
            let Some(def) = def else {
                self.notes.push(Note::new(
                    NoteKind::InstanceWithoutDefinition,
                    format!(
                    "instance {model_pid} places a definition that is not written and is left out"
                ),
                ));
                continue;
            };
            let id = self.id();
            let entity = ri.map(|r| match k.checked_sub(run.placed.len()) {
                None => crate::Owner::Instance(r, k),
                Some(i) => crate::Owner::Image(r, i),
            });
            let pid = self.pids.keep(model_pid, entity);
            self.note_pid(model_pid, id, is_root, ri);
            if model_pid != 0 {
                if let Some(t) = ri.and_then(|r| self.runs.get_mut(r)) {
                    t.instances.entry(model_pid).or_insert(id);
                }
            }
            let mut drawbase = self.drawbase(material, hidden, layer);
            if class == InstanceClass::Image {
                drawbase.casts_shadows = 0;
            }
            if let Some((casts, receives, locked, _)) = own {
                drawbase.casts_shadows = casts as u8;
                drawbase.receives_shadows = receives as u8;
                drawbase.locked = locked as u8;
            }
            let drawbase = match k.checked_sub(run.placed.len()) {
                None => self.drawn(EntityKind::Instance, container, k, drawbase),
                Some(i) => self.drawn(EntityKind::Image, container, i, drawbase),
            };
            let guid = own
                .and_then(|(_, _, _, g)| crate::archive_build::guid_bytes(g))
                .unwrap_or_else(|| crate::archive_build::random_guid(&mut self.seed));
            keys.push(match k.checked_sub(run.placed.len()) {
                None => Listed::Instance(k),
                Some(i) => Listed::Image(i),
            });
            out.push(Ptr::new(
                id,
                Body::Instance(Box::new(Instance17 {
                    class,
                    pre: Pre {
                        attrs: match ri {
                            Some(r) if k < run.placed.len() => {
                                self.container(crate::Owner::Instance(r, k), Vec::new())
                            }
                            Some(r) => self.container(
                                crate::Owner::Image(r, k - run.placed.len()),
                                Vec::new(),
                            ),
                            None => Ptr::Null,
                        },
                        pid,
                    },
                    drawbase,
                    definition: Ptr::Ref(def),
                    transform,
                    // A release without instance names (§14, 4 → 5)
                    // holds none.
                    name: S16::new(
                        image_name
                            .or_else(|| self.instance_names.get(&model_pid).map(String::as_str))
                            .filter(|_| self.release.instance_has_name())
                            .unwrap_or(""),
                    ),
                    guid,
                })),
            ));
        }

        // Annotations belong to the run whose definition index they carry.
        let owns = |def_index: Option<usize>| {
            (is_root || run.def_index.is_some()) && def_index == run.def_index
        };
        for (at, (gi, g)) in model
            .guides
            .iter()
            .enumerate()
            .filter(|(_, g)| owns(g.def_index))
            .enumerate()
        {
            let id = self.id();
            let pid = self.pids.keep(g.pid, Some(crate::Owner::Guide(gi)));
            self.note_pid(g.pid, id, is_root, ri);
            let mut params = [0.0f64; 8];
            params[..3].copy_from_slice(&g.point_in());
            params[3..6].copy_from_slice(&g.direction);
            params[6..].copy_from_slice(&g.bounds);
            keys.push(Listed::Guide(gi));
            out.push(Ptr::new(
                id,
                Body::GuideLine(Box::new(GuideLine17 {
                    pre: Pre {
                        attrs: self.container(crate::Owner::Guide(gi), Vec::new()),
                        pid,
                    },
                    drawbase: {
                        let base = Drawbase {
                            casts_shadows: g.casts_shadows as u8,
                            receives_shadows: g.receives_shadows as u8,
                            ..self.drawbase(g.material.unwrap_or(0), g.hidden, g.layer)
                        };
                        self.drawn(EntityKind::Guide, container, at, base)
                    },
                    params,
                    tail: {
                        let ours = crate::stream_defaults::guide_tail(g.stipple, self.release);
                        let print = crate::carried::guide_print(g);
                        (self.release.guide_has_tail())
                            .then(|| self.opaque_entity(OpaqueField::GuideTail, print, 0))
                            .flatten()
                            .map_or(ours, |v| v.bytes_or(ours))
                    },
                })),
            ));
        }
        for (k, g) in run.guide_points.iter().enumerate() {
            let id = self.id();
            let pid = self
                .pids
                .keep(g.pid, ri.map(|r| crate::Owner::GuidePoint(r, k)));
            self.note_pid(g.pid, id, is_root, ri);
            keys.push(Listed::GuidePoint(k));
            out.push(Ptr::new(
                id,
                Body::GuidePoint(Box::new(GuidePoint17 {
                    pre: Pre {
                        attrs: match ri {
                            Some(r) => self.container(crate::Owner::GuidePoint(r, k), Vec::new()),
                            None => Ptr::Null,
                        },
                        pid,
                    },
                    drawbase: {
                        let base = Drawbase {
                            casts_shadows: g.casts_shadows as u8,
                            receives_shadows: g.receives_shadows as u8,
                            ..self.drawbase(g.material.unwrap_or(0), g.hidden, g.layer)
                        };
                        self.drawn(EntityKind::GuidePoint, container, k, base)
                    },
                    point: g.twins.point.inches_of(g.point_m, inch),
                    anchor: g.twins.anchor.inches_of(g.anchor_m, inch),
                    b: g.flag,
                })),
            ));
        }
        for (k, p) in run.polylines.iter().enumerate() {
            let id = self.id();
            let pid = self
                .pids
                .keep(p.pid, ri.map(|r| crate::Owner::Polyline(r, k)));
            self.note_pid(p.pid, id, is_root, ri);
            keys.push(Listed::Polyline(k));
            out.push(Ptr::new(
                id,
                Body::Polyline(Box::new(Polyline17 {
                    pre: Pre {
                        attrs: match ri {
                            Some(r) => self.container(crate::Owner::Polyline(r, k), Vec::new()),
                            None => Ptr::Null,
                        },
                        pid,
                    },
                    drawbase: {
                        let base = Drawbase {
                            casts_shadows: p.casts_shadows as u8,
                            receives_shadows: p.receives_shadows as u8,
                            ..self.drawbase(p.material.unwrap_or(0), p.hidden, p.layer)
                        };
                        self.drawn(EntityKind::Polyline, container, k, base)
                    },
                    points: p.points_in(),
                })),
            ));
        }
        let mut active = Ptr::Null;
        for (k, s) in run.sections.iter().enumerate() {
            let id = self.id();
            let pid = self
                .pids
                .keep(s.pid, ri.map(|r| crate::Owner::SectionPlane(r, k)));
            self.note_pid(s.pid, id, is_root, ri);
            if s.pid != 0 && run.active_section == Some(s.pid) {
                active = Ptr::Ref(id);
            }
            keys.push(Listed::Section(k));
            out.push(Ptr::new(
                id,
                Body::SectionPlane(Box::new(SectionPlane17 {
                    pre: Pre {
                        attrs: match ri {
                            Some(r) => self.container(crate::Owner::SectionPlane(r, k), Vec::new()),
                            None => Ptr::Null,
                        },
                        pid,
                    },
                    drawbase: {
                        let base = Drawbase {
                            casts_shadows: s.casts_shadows as u8,
                            receives_shadows: s.receives_shadows as u8,
                            ..self.drawbase(s.material.unwrap_or(0), s.hidden, s.layer)
                        };
                        self.drawn(EntityKind::SectionPlane, container, k, base)
                    },
                    plane: s.plane,
                    names: if self.release.section_has_names() {
                        let (name, symbol) = self.model.section_labels(s, k);
                        [S16::new(&name), S16::new(&symbol)]
                    } else {
                        Default::default()
                    },
                })),
            ));
        }
        for (at, (xi, x)) in model
            .texts
            .iter()
            .enumerate()
            .filter(|(_, x)| owns(x.def_index))
            .enumerate()
        {
            let Some(anchor) = self.anchor(&x.anchor, ri, (owner_of(EntityKind::Text), at)) else {
                self.notes.push(Note::new(
                    NoteKind::DanglingTextAnchor,
                    format!(
                        "text {:?} is anchored to an entity the file does not hold and is left out",
                        x.content
                    ),
                ));
                continue;
            };
            let id = self.id();
            let pid = self.pids.keep(x.pid, Some(crate::Owner::Text(xi)));
            self.note_pid(x.pid, id, is_root, ri);
            let leader = match x.leader {
                crate::Leader::None => 0,
                crate::Leader::ViewBased => 1,
                crate::Leader::Pushpin => 2,
            };
            let (kind, owner) = (
                OwnerKind::Entities(EntityKind::Text),
                [(owner_of(EntityKind::Text), at as u32)],
            );
            let one = self.constant_u32(F::TextOne, kind, &owner);
            let ([mut a], [mut b], mut t) = ([0], [0], [0; 4]);
            self.constant(F::TextA, kind, &owner, std::slice::from_mut(&mut a));
            self.constant(F::TextB, kind, &owner, std::slice::from_mut(&mut b));
            self.constant(F::TextTail, kind, &owner, &mut t);
            keys.push(Listed::Text(xi));
            out.push(Ptr::new(
                id,
                Body::Text(Box::new(Text17 {
                    pre: Pre {
                        attrs: self.container(crate::Owner::Text(xi), Vec::new()),
                        pid,
                    },
                    drawbase: {
                        let base = Drawbase {
                            casts_shadows: x.casts_shadows as u8,
                            receives_shadows: x.receives_shadows as u8,
                            ..self.drawbase(x.material.unwrap_or(0), x.hidden, x.layer)
                        };
                        self.drawn(EntityKind::Text, container, at, base)
                    },
                    font: self.font_ptr(x.font),
                    screen: x.screen_position,
                    anchor,
                    leader_offset: x.leader_offset_in(),
                    view_direction: x.view_direction,
                    leader,
                    one,
                    a,
                    b,
                    arrow: x.arrow,
                    leader_shown: !x.leader_hidden as u8,
                    content: S16::new(&x.content),
                    tail: [t[0], x.leader_hidden as u8, t[1], t[2], t[3]],
                })),
            ));
        }
        for (at, (di, d)) in model
            .dimensions
            .iter()
            .enumerate()
            .filter(|(_, d)| owns(d.def_index))
            .enumerate()
        {
            // Its anchors are two of the list's.
            let list = owner_of(EntityKind::Dimension);
            let (Some(start), Some(end)) = (
                self.anchor(&d.start, ri, (list, 2 * at)),
                self.anchor(&d.end, ri, (list, 2 * at + 1)),
            ) else {
                self.notes.push(Note::new(
                    NoteKind::DanglingDimensionAnchor,
                    format!(
                    "dimension {} is anchored to an entity the file does not hold and is left out",
                    d.pid
                ),
                ));
                continue;
            };
            let id = self.id();
            let pid = self.pids.keep(d.pid, Some(crate::Owner::Dimension(di)));
            self.note_pid(d.pid, id, is_root, ri);
            keys.push(Listed::Dimension(di));
            out.push(Ptr::new(
                id,
                Body::Dimension(Box::new(Dimension17 {
                    pre: Pre {
                        attrs: self.container(crate::Owner::Dimension(di), Vec::new()),
                        pid,
                    },
                    drawbase: {
                        let base = Drawbase {
                            casts_shadows: d.casts_shadows as u8,
                            receives_shadows: d.receives_shadows as u8,
                            ..self.drawbase(d.material.unwrap_or(0), d.hidden, d.layer)
                        };
                        self.drawn(EntityKind::Dimension, container, at, base)
                    },
                    text: S16::new(&d.text_override),
                    font: self.dimension_font(d.font),
                    aligned: d.aligned as u8,
                    arrow: d.arrow,
                    start,
                    end,
                    normal: d.normal,
                    x_axis: d.x_axis,
                    u: d.variant,
                    offset: d.offset_in(),
                    zero: d.undecoded,
                    text_position: d.text_position,
                })),
            ));
        }
        for (at, (di, d)) in model
            .radial_dimensions
            .iter()
            .enumerate()
            .filter(|(_, d)| owns(d.def_index))
            .enumerate()
        {
            // The measured edge, in the same entity list; without one,
            // the measured arc itself (§10.12).
            let edge = d
                .edge
                .and_then(|p| self.locate(ri, p, false, &[]))
                .filter(|(_, path)| path.is_empty());
            let (edge, arc) = match (edge, &d.arc) {
                (Some((edge, _)), _) => (Ptr::Ref(edge), None),
                (None, Some(a)) if d.edge.is_none() => (Ptr::Null, Some(arc_params(a))),
                (None, None) if d.edge.is_none() => {
                    self.notes.push(Note::new(
                        NoteKind::EdgelessRadialDimension,
                        format!(
                            "radial dimension {} names no edge and holds no arc and is left out",
                            d.pid
                        ),
                    ));
                    continue;
                }
                _ => {
                    self.notes.push(Note::new(NoteKind::RadialDimensionEdgeMissing, format!(
                        "radial dimension {} measures an edge its entity list does not hold and is left out",
                        d.pid
                    )));
                    continue;
                }
            };
            let id = self.id();
            let pid = self
                .pids
                .keep(d.pid, Some(crate::Owner::RadialDimension(di)));
            self.note_pid(d.pid, id, is_root, ri);
            keys.push(Listed::Radial(di));
            out.push(Ptr::new(
                id,
                Body::RadialDimension(Box::new(RadialDimension17 {
                    pre: Pre {
                        attrs: self.container(crate::Owner::RadialDimension(di), Vec::new()),
                        pid,
                    },
                    drawbase: {
                        let base = Drawbase {
                            casts_shadows: d.casts_shadows as u8,
                            receives_shadows: d.receives_shadows as u8,
                            ..self.drawbase(d.material.unwrap_or(0), d.hidden, d.layer)
                        };
                        self.drawn(EntityKind::RadialDimension, container, at, base)
                    },
                    text: S16::new(&d.text_override),
                    font: self.dimension_font(d.font),
                    aligned: d.aligned as u8,
                    arrow: d.arrow,
                    edge,
                    leader: d.leader,
                    diameter: d.diameter as u8,
                    arc,
                })),
            ));
        }
        // The order read; an object a list names before the entity that
        // holds it is written where it is first named ([`Built`]).
        let listed = model.carried.entity_order().list(ri);
        let items = keys.into_iter().zip(out).map(|x| (x.0, x));
        let (mut items, moved) = crate::entity_order::arrange(items.collect(), listed);
        // A list of a 2021+ file need not hold arcs as a stream file does.
        // A stream file's own list is as SketchUp wrote it, but for an arc
        // an edit made in it.
        if moved {
            let order = model.carried.entity_order();
            let stream = model.container == crate::Container::Stream;
            let take = |c: usize| !stream || ri.is_some_and(|r| order.made(r, c));
            keep_arcs(&mut items, run, &edge_ids, &written_order, take);
        }
        self.reordered |= moved;
        (items.into_iter().map(|x| x.1).collect(), active)
    }

    /// A definition (§7.1), with its own copy of the default layer.
    fn definition(&mut self, index: usize) -> Ptr {
        let model = self.model;
        let d = &model.definitions[index];
        let id = self.id();
        // The id is known before the entities are built: a definition
        // that places itself refers to its own object, whose slot the
        // archive assigns before its body (§3.1).
        self.def_ids[index] = Some(id);
        let layer_id = self.id();
        let ours = crate::stream_defaults::definition_layer(
            model,
            // A record read from a stream file and not carried held its own
            // release's default, whichever release is written. A definition
            // added since takes the written release's.
            (model
                .release()
                .filter(|r| r.container() == crate::Container::Stream)
                .filter(|_| model.carried.read_from_stream(index)))
            .or(Some(self.release)),
        );
        let layer = match self.opaque(OpaqueField::DefinitionLayer, index, || {
            OpaqueValue::Layer(Box::new(ours.clone()))
        }) {
            Some(OpaqueValue::Layer(l)) => *l,
            _ => ours,
        };
        let empty = empty_run(d.map_index);
        let run = run_of(model, &self.run_of_def, d.map_index).unwrap_or(&empty);
        let (entities, active_section) = self.entities(run, Some(index));
        let relationships = self.relationships(run);
        let ours = crate::stream_defaults::definition_middle(d);
        let mid = self
            .opaque(OpaqueField::DefinitionMiddle, index, || {
                OpaqueValue::Bytes(Box::new(ours))
            })
            .map_or(ours, |v| v.bytes_or(ours));
        // The preview the model carries; else no image, which every
        // group's definition and some components' store, and the camera
        // such definitions hold.
        let (thumb, cam) = (self.id(), self.id());
        let image = match &d.thumbnail {
            Some(bytes) => {
                let owner = ConstOwner::Definition(index);
                self.dib_alone(bytes, OwnerKind::Definition, owner, 0)
            }
            None => Ptr::Null,
        };
        let thumb_camera = d
            .thumbnail_camera
            .as_ref()
            .map(camera)
            .unwrap_or_else(empty_camera);
        let thumb_camera = self.camera_of(thumb_camera, Site::Definition(index));
        let attrs = self.container(crate::Owner::Definition(index), Vec::new());
        let mut body = Def17 {
            space: Space {
                pre: Pre {
                    attrs,
                    pid: self.pids.keep_object(self.claims.definition(index)),
                },
                layers: vec![Ptr::new(layer_id, Body::Layer(Box::new(layer)))],
                active_layer: Ptr::Ref(layer_id),
                entities,
                relationships,
                active_section,
                ..Default::default()
            },
            guid: self.guid(&d.guid),
            name: S16::new(&d.name),
            description: S16::new(&d.description),
            source: S16::new(&d.source_path),
            timestamp: d.timestamp,
            mid,
            thumbnail: Ptr::new(
                thumb,
                Body::Thumbnail(Thumbnail {
                    pre: Pre::default(),
                    camera: Ptr::new(cam, Body::Camera(Box::new(thumb_camera))),
                    image,
                }),
            ),
        };
        let owner = ConstOwner::Definition(index);
        self.space_groups(OwnerKind::Definition, owner, &mut body.space);
        Ptr::new(id, Body::Def(Box::new(body)))
    }

    /// A style (§10.8): the settings a style holds over the default
    /// style's, and its watermarks. `replay` is the items the record held as
    /// read, written in place of the writer's own while their owner is as
    /// read ([`replayed`]); the watermark list and the strokes are the
    /// model's either way. `switches` is the display settings the current
    /// style's switches follow ([`follow_switches`]), `None` for a list
    /// style. `owner` is the style of the list, or the file for the current
    /// style.
    #[allow(clippy::too_many_arguments)]
    fn style(
        &mut self,
        style_index: Option<usize>,
        s: &crate::Style,
        settings: &RenderingOptions,
        watermarks: &[crate::Watermark],
        written: &mut HashMap<WatermarkKey, u32>,
        replay: Option<&StyleItems>,
        switches: Option<&RenderingOptions>,
        owner: ConstOwner,
    ) -> (Style17, Vec<Ptr>) {
        let list = self.watermark_list(watermarks, written);
        let refs = list
            .iter()
            .map(|p| p.id().map(Ptr::Ref).unwrap_or(Ptr::Null))
            .collect();
        let mut derived = style_items(self.release, style_index, s, settings, &mut self.notes);
        follow_switches(self.release, &mut derived, switches);
        let mut items = match replay {
            Some(r) => replayed(r, &derived, self.release),
            None => derived,
        };
        // The live values: the watermark list, and the strokes of a
        // sketchy-edge style, item 1013, among the items in the order of
        // their ids.
        if !list.is_empty() && !items.iter().any(|i| i.id == ITEM_WATERMARKS) {
            let at = items.partition_point(|i| i.id < ITEM_WATERMARKS);
            items.insert(
                at,
                StyleItem {
                    id: ITEM_WATERMARKS,
                    ..Default::default()
                },
            );
        }
        let mut list = Some(list);
        for item in items.iter_mut().filter(|i| i.id == ITEM_WATERMARKS) {
            item.values = list
                .take()
                .unwrap_or_default()
                .into_iter()
                .map(StyleVal::Ptr)
                .collect();
        }
        items.retain(|i| i.id != crate::stream_file::ITEM_STROKES);
        if let Some(st) = &s.strokes {
            let images = (st.images.iter().enumerate())
                .map(|(k, b)| self.dib_alone(b, OwnerKind::Style, owner, STROKES + k as u32))
                .collect();
            let item = StyleItem {
                id: crate::stream_file::ITEM_STROKES,
                values: Vec::new(),
                strokes: Some(Box::new(crate::stream_file::Strokes17 {
                    numbers: [st.dropout_length, st.fade_factor],
                    a: st.width,
                    b: st.halo as u8,
                    c: st.halo_length,
                    variants: st.variants,
                    lengths: st.lengths.clone(),
                    images,
                })),
            };
            let held = replay.filter(|r| r.release == self.release);
            let at = match held.and_then(|r| r.strokes_at) {
                Some(at) if at <= items.len() => at,
                _ => items.partition_point(|i| i.id < item.id),
            };
            items.insert(at, item);
        }
        let body = Style17 {
            guid: self.guid(&s.guid),
            name: S16::new(&s.name),
            description: S16::new(&s.description),
            items,
            empty: self.constant_text(F::StyleEmpty, OwnerKind::Style, owner),
            three: self.constant_u32(F::StyleThree, OwnerKind::Style, &[(owner, 0)]),
            ..Default::default()
        };
        (body, refs)
    }
}

/// The items of a style as read for writing back (§10.8), its record's
/// own: the watermark list (item 5001) held with no values and the strokes
/// (item 1013) by their place alone, since both are references to objects
/// the model writes itself (rulings R13.1).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StyleItems {
    /// The release of the file read: the items are of its layout.
    pub(crate) release: Release,
    pub(crate) items: Vec<StyleItem>,
    /// The place of item 1013 among `items`, where the record held it.
    pub(crate) strokes_at: Option<usize>,
    /// What the writer derived for the owner as read, for telling an
    /// edited value from a carried one ([`style_items_lost`]).
    pub(crate) derived: Vec<StyleItem>,
}

impl StyleItems {
    /// The items of the record `held` read at `release`, beside the
    /// writer's own for the owner as read.
    pub(crate) fn of(release: Release, held: &[StyleItem], derived: Vec<StyleItem>) -> StyleItems {
        let mut strokes_at = None;
        let mut items = Vec::with_capacity(held.len());
        for item in held {
            if item.id == crate::stream_file::ITEM_STROKES {
                strokes_at = Some(items.len());
                continue;
            }
            let values = if item.id == ITEM_WATERMARKS {
                Vec::new()
            } else {
                item.values.clone()
            };
            items.push(StyleItem {
                id: item.id,
                values,
                strokes: None,
            });
        }
        StyleItems {
            release,
            items,
            strokes_at,
            derived,
        }
    }

    /// Whether the record held what the writer writes for the owner as read.
    pub(crate) fn is_derived(&self) -> bool {
        let strokes = |items: &[StyleItem]| {
            items.partition_point(|i| i.id < crate::stream_file::ITEM_STROKES)
        };
        self.items == self.derived && self.strokes_at.is_none_or(|at| at == strokes(&self.items))
    }
}

/// The items written for a record whose items `r` were read, the writer's
/// own being `derived`: at the release read, the items as read; at another,
/// the writer's items for that release, each with the value read for its
/// id where one was (the type too: both are the stream container's).
pub(crate) fn replayed(r: &StyleItems, derived: &[StyleItem], release: Release) -> Vec<StyleItem> {
    if r.release == release {
        return r.items.clone();
    }
    derived
        .iter()
        .map(|d| match r.items.iter().find(|i| i.id == d.id) {
            Some(i) if d.id != ITEM_WATERMARKS && !i.values.is_empty() => i.clone(),
            _ => d.clone(),
        })
        .collect()
}

/// Whether a write of `now` in place of the items `r` read loses one: an
/// item read with a value other than the writer's for the owner as read,
/// where the written value is the writer's still. An item whose written
/// value an edit changed is the edit's, and loses nothing.
pub(crate) fn style_items_lost(r: &StyleItems, now: &[StyleItem]) -> bool {
    let find = |list: &[StyleItem], id: u32| -> Option<Vec<StyleVal>> {
        list.iter().find(|i| i.id == id).map(|i| i.values.clone())
    };
    r.items.iter().filter(|c| c.id != ITEM_WATERMARKS).any(|c| {
        let before = find(&r.derived, c.id);
        let written = find(now, c.id);
        before.as_ref() != Some(&c.values) && (written.is_none() || written == before)
    })
}

/// Items 1016 and 7010 of the current style follow the model's display
/// settings `r`, not the active style's items: the dashes switch, and
/// whether either hidden switch is on. A list style keeps its own values,
/// as does the current style of a model with no display settings.
pub(crate) fn follow_switches(
    release: Release,
    items: &mut Vec<StyleItem>,
    r: Option<&RenderingOptions>,
) {
    let Some(r) = r else {
        return;
    };
    let hidden = r.hidden_geometry || r.hidden_objects;
    for (id, on) in [(1016, r.dashes), (7010, Some(hidden))] {
        let Some(on) = on else {
            continue;
        };
        let values = vec![StyleVal::U8(on as u8)];
        match items.iter().position(|i| i.id == id) {
            Some(at) => items[at].values = values,
            None if release >= Release::R2019 => {
                let at = items.partition_point(|i| i.id < id);
                let item = StyleItem {
                    id,
                    values,
                    strokes: None,
                };
                items.insert(at, item);
            }
            None => {}
        }
    }
}

/// The items the writer gives a style record (§10.8) at `release`: the
/// settings `settings` names over the default style's, then the style's
/// own items, in the order of their ids. The watermark list, item 5001, is
/// held with no values, and item 1013 is held with no strokes where `s` has
/// strokes; [`Builder::style`] writes both. Notes go to `notes`, each once.
pub(crate) fn style_items(
    release: Release,
    style_index: Option<usize>,
    s: &crate::Style,
    settings: &RenderingOptions,
    notes: &mut Vec<Note>,
) -> Vec<StyleItem> {
    let mut items = Vec::with_capacity(STYLE_ITEMS.len());
    let values = settings.values();
    for (id, default) in STYLE_ITEMS {
        let set = RO_FIELDS
            .iter()
            .zip(&values)
            .find(|(f, _)| f.item == Some(*id) && f.name != "hidden_objects")
            .and_then(|(f, (_, v))| v.map(|v| stored(f.name, v)));
        let values = match (*default, set) {
            (StyleDefault::Watermarks, _) => Vec::new(),
            (StyleDefault::U8(_), Some(v)) => vec![StyleVal::U8(ro_bytes(RoKind::Bool, v)[0])],
            (StyleDefault::U32(_), Some(v)) => {
                let b = ro_bytes(RoKind::U32, v);
                vec![StyleVal::U32(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))]
            }
            (StyleDefault::F64(_), Some(RoValue::F64(f))) => vec![StyleVal::F64(f)],
            (StyleDefault::U8(x), None) => vec![StyleVal::U8(x)],
            (StyleDefault::U32(x), None) => vec![StyleVal::U32(x)],
            (StyleDefault::F64(x), _) => vec![StyleVal::F64(x)],
        };
        // A style that displays its edges another way holds that value in
        // item 1000.
        let values = match (*id, settings.edges_mode.filter(|_| settings.edges)) {
            (1000, Some(m)) => vec![StyleVal::U32(m)],
            _ => values,
        };
        // An item every style holds that no setting names (1001,
        // 7010) takes the style's own value when it keeps one.
        let values = match (set, s.items.iter().find(|x| x.id == *id)) {
            (None, Some(x)) => match &x.value {
                crate::StyleValue::Bool(b) => vec![StyleVal::U8(*b as u8)],
                crate::StyleValue::Int(i) => vec![StyleVal::U32(*i as u32)],
                crate::StyleValue::Double(f) => vec![StyleVal::F64(*f)],
                crate::StyleValue::Color(c) => vec![StyleVal::Rgba(*c)],
                crate::StyleValue::Other { .. } => values,
            },
            _ => values,
        };
        items.push(StyleItem {
            id: *id,
            values,
            strokes: None,
        });
    }
    // Items a later SketchUp adds: the rendering options a 2017 style
    // names only when such a SketchUp saved it (section fill, 7015
    // and 7016), then the items the model keeps as they are, each
    // among the items in the order of their ids. From release 2018
    // every style holds the two hidden switches, 7017 and 7018, the
    // horizon color (4007) and the section fill pair, at these values
    // where unset. A release before it holds no horizon color item
    // while unset, as its files hold none.
    let mut more: Vec<StyleItem> = Vec::new();
    let later = release >= Release::R2018;
    for (f, (_, v)) in RO_FIELDS.iter().zip(&values) {
        let Some(id) = f.item else {
            continue;
        };
        let unset = match f.name {
            "horizon_color" => Some(RoValue::Rgba([0, 0, 0, 0])),
            "section_fill" => Some(RoValue::Bool(false)),
            "section_fill_color" => Some(RoValue::Rgba([0, 0, 0, 255])),
            _ => None,
        };
        let unset = unset.filter(|_| later && !s.items.iter().any(|x| x.id == id));
        let Some(v) = v.or(unset) else {
            continue;
        };
        if STYLE_ITEMS.iter().any(|(i, _)| *i == id)
            || (!later && matches!(f.name, "hidden_geometry" | "hidden_objects"))
            || (!later && f.name == "horizon_color" && matches!(v, RoValue::Rgba([0, 0, 0, 0])))
        {
            continue;
        }
        let value = match (f.kind, stored(f.name, v)) {
            (RoKind::Bool, v) => StyleVal::U8(ro_bytes(RoKind::Bool, v)[0]),
            (RoKind::F64, RoValue::F64(x)) => StyleVal::F64(x),
            (RoKind::F32, v) => {
                // A float item has no 2017 form; the value every
                // 2026 file gives it loses nothing.
                let text = match v {
                    RoValue::F32(x) => crate::archive_xml::g_digits(x as f64, 8),
                    _ => String::new(),
                };
                let constant = crate::archive_xml::STYLE_CONSTANTS
                    .iter()
                    .any(|(i, k, t)| *i == id && *k == 6 && *t == text);
                // The saved style and the current-settings style can
                // leave out the same item: its note is listed once.
                let note = Note::new(
                    NoteKind::StyleItemValueType,
                    format!(
                        "style {:?} item {id} is left out: its value type has no 2017 form",
                        s.name
                    ),
                );
                let note = style_note(note, style_index);
                if !constant && !notes.iter().any(|n| n.message() == note.message()) {
                    notes.push(note);
                }
                continue;
            }
            (_, v) => {
                let b = ro_bytes(RoKind::U32, v);
                StyleVal::U32(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            }
        };
        more.push(StyleItem {
            id,
            values: vec![value],
            strokes: None,
        });
    }
    for x in &s.items {
        let value = match &x.value {
            crate::StyleValue::Bool(b) => StyleVal::U8(*b as u8),
            crate::StyleValue::Int(i) => StyleVal::U32(*i as u32),
            crate::StyleValue::Double(f) => StyleVal::F64(*f),
            crate::StyleValue::Color(c) => StyleVal::Rgba(*c),
            crate::StyleValue::Other { kind, text } => {
                // A value every 2026 file holds loses nothing.
                let constant = crate::archive_xml::STYLE_CONSTANTS
                    .iter()
                    .any(|(id, k, t)| *id == x.id && k == kind && t == text);
                // Listed once per style and item, as above.
                let note = Note::new(
                    NoteKind::StyleItemValueType,
                    format!(
                        "style {:?} item {} is left out: its value type has no 2017 form",
                        s.name, x.id
                    ),
                );
                let note = style_note(note, style_index);
                if !constant && !notes.iter().any(|n| n.message() == note.message()) {
                    notes.push(note);
                }
                continue;
            }
        };
        more.push(StyleItem {
            id: x.id,
            values: vec![value],
            strokes: None,
        });
    }
    let mut have: HashSet<u32> = items.iter().map(|i| i.id).collect();
    let mut more: Vec<StyleItem> = more.into_iter().filter(|i| have.insert(i.id)).collect();
    if !more.is_empty() {
        items.append(&mut more);
        // Stable: items of one id keep their order.
        items.sort_by_key(|i| i.id);
    }
    items
}

impl<'m> Builder<'m> {
    /// The places of `w` among the watermarks of the styles, then among those
    /// of the current settings: a watermark they share is one object.
    fn watermark_places(&self, w: &crate::Watermark) -> Vec<(ConstOwner, u32)> {
        if !self.kept {
            return Vec::new();
        }
        let model = self.model;
        let styles = (model.styles.iter().enumerate())
            .map(|(i, s)| (ConstOwner::Style(i), &s.watermarks))
            .chain([(ConstOwner::File, &model.watermarks)]);
        styles
            .flat_map(|(owner, list)| {
                let same = list.iter().enumerate().filter(|(_, x)| *x == w);
                same.map(move |(k, _)| (owner, k as u32))
            })
            .collect()
    }

    /// A watermark list as item 5001 holds it: the background watermarks,
    /// a null for the model, the overlays; empty without watermarks.
    fn watermark_list(
        &mut self,
        watermarks: &[crate::Watermark],
        written: &mut HashMap<WatermarkKey, u32>,
    ) -> Vec<Ptr> {
        let mut one = |b: &mut Builder, w: &crate::Watermark| -> Option<Ptr> {
            let bytes = w.image_bytes.as_ref()?;
            let key: WatermarkKey = (
                w.name.clone(),
                w.source_file.clone(),
                bytes.clone(),
                [
                    w.position as u64,
                    w.tiled as u64,
                    w.stretched as u64,
                    w.keep_aspect_ratio as u64,
                    w.background as u64,
                    w.mask as u64,
                    w.blend.to_bits(),
                    w.scale.to_bits(),
                ],
            );
            if let Some(&id) = written.get(&key) {
                return Some(Ptr::Ref(id));
            }
            let id = b.id();
            written.insert(key, id);
            let owners = b.watermark_places(w);
            let image = b.dib(bytes, Quality::Of(OwnerKind::Style, &owners));
            let mut zero = [0];
            b.constant(F::WatermarkZero, OwnerKind::Style, &owners, &mut zero);
            let pid = b.pids.keep_object(b.claims.watermark(w));
            // The control is hidden unless the image is stretched; the
            // byte then reads as unset and is written as the file held it.
            let keep_aspect =
                w.keep_aspect_ratio || (!w.stretched && b.model.carried.hidden_aspect(w));
            Some(Ptr::new(
                id,
                Body::Watermark(Box::new(Watermark17 {
                    pre: Pre {
                        pid,
                        ..Default::default()
                    },
                    zero: zero[0],
                    path: S16::new(&w.source_file),
                    time: crate::archive_xml::watermark_time(w),
                    position: w.position,
                    tiled: w.tiled as u8,
                    stretched: w.stretched as u8,
                    keep_aspect: keep_aspect as u8,
                    background: w.background as u8,
                    mask: w.mask as u8,
                    blend: w.blend,
                    scale: w.scale,
                    name: S16::new(&w.name),
                    image,
                })),
            ))
        };
        let mut background = Vec::new();
        let mut overlay = Vec::new();
        for w in watermarks {
            match one(self, w) {
                Some(p) if w.background => background.push(p),
                Some(p) => overlay.push(p),
                None => self.notes.push(Note::new(
                    NoteKind::WatermarkWithoutImage,
                    format!("watermark {:?} has no image and is left out", w.name),
                )),
            }
        }
        if background.is_empty() && overlay.is_empty() {
            return Vec::new();
        }
        background.push(Ptr::Null);
        background.extend(overlay);
        background
    }

    /// The saved-property flags a scene is written with.
    fn scene_flags(&self, index: usize, s: &Scene) -> u32 {
        // From 2018 the word is the archive container's, and every page
        // saves the environment property (§16.15).
        if self.release >= Release::R2018 {
            self.model.newer_scene_word(index, true)
        } else {
            (s.saved.0 & SceneProperties::SHARED) | s.stream_flags
        }
    }

    fn scene(&mut self, index: usize, s: &Scene, style: Ptr, scene_id: u32) -> Ptr {
        let model = self.model;
        // The seven properties of bits 1 to 64 are shared by every release;
        // the bits past them changed meaning at 2018 (§10.10).
        let flags = self.scene_flags(index, s);
        let has = |bit: u32| flags & bit != 0;
        let (kind, owner) = (OwnerKind::Scene, ConstOwner::Scene(index));
        let mut body = Scene17 {
            name: S16::new(&s.name),
            description: S16::new(&s.description),
            flags,
            in_animation: s.in_animation as u8,
            f: {
                // The page's own transition and delay times, -1 for the
                // model's.
                let k = model.scenes.iter().position(|x| std::ptr::eq(x, s));
                let extra = k.and_then(|k| {
                    model
                        .features
                        .scene_pages
                        .iter()
                        .find(|(i, _)| *i == k)
                        .map(|(_, x)| x)
                });
                let time =
                    |t: Option<f64>| t.filter(|t| t.is_finite() && *t >= 0.0).unwrap_or(-1.0);
                [
                    time(extra.and_then(|x| x.transition_s)),
                    time(extra.and_then(|x| x.delay_s)),
                ]
            },
            thumb_flags: if s.thumbnail.is_some() {
                [1, 1]
            } else {
                [model.carried.scene_flag(index, s), 0]
            },
            thumb_kind: s.thumbnail.is_some() as u8,
            thumb: Blob(s.thumbnail.clone().unwrap_or_default()),
            ..Default::default()
        };
        let one = std::slice::from_mut(&mut body.one);
        self.constant(F::SceneOne, kind, &[(owner, 0)], one);
        // A release whose scenes store no thumbnail (§14) holds none of
        // these fields.
        if !self.release.scene_has_thumbnail() {
            (body.thumb_flags, body.thumb_kind, body.thumb) = ([0; 2], 0, Blob::default());
        }
        if let Some(p) = s
            .match_photo
            .as_ref()
            .filter(|_| self.release.scene_has_photo())
        {
            let image = if p.image.is_empty() {
                Ptr::Null
            } else {
                self.dib_alone(&p.image, kind, owner, 0)
            };
            let id = self.id();
            let held = model
                .scenes
                .iter()
                .position(|x| std::ptr::eq(x, s))
                .map(|k| self.claims.photo(k));
            let pid = self.pids.keep_object(held.unwrap_or_default());
            let owners = [(owner, 0)];
            let zero = self.constant_u32(F::PhotoZero, kind, &owners);
            let zero2 = self.constant_u32(F::PhotoZero2, kind, &owners);
            let one = self.constant_u8(F::PhotoOne, kind, owner);
            let mut tail = [0; 36];
            self.constant(F::PhotoTail, kind, &owners, &mut tail);
            body.photo = Ptr::new(
                id,
                Body::BackgroundImage(Box::new(crate::stream_file::BackgroundImage17 {
                    pre: Pre {
                        pid,
                        ..Default::default()
                    },
                    path: S16::new(&p.path),
                    image,
                    width: p.width,
                    height: p.height,
                    time: p.time,
                    scale: p.scale,
                    points: p.points.clone(),
                    zero,
                    zero2,
                    one,
                    tail,
                })),
            );
        }
        if has(SceneProperties::CAMERA) {
            let c = s
                .camera
                .clone()
                .or_else(|| model.camera.clone())
                .unwrap_or_default();
            let camera = self.camera_of(camera(&c), Site::Scene(index));
            body.camera = Ptr::new(self.id(), Body::Camera(Box::new(camera)));
        }
        let shadows = s.shadows.as_ref().or(model.shadows.as_ref());
        if has(SceneProperties::STYLE_AND_FOG) {
            body.rendering = rendering(
                s.rendering.as_ref().or(model.rendering.as_ref()),
                shadows.map(|x| x.displayed).unwrap_or(false),
                self.release,
            );
            self.rendering_kept(&mut body.rendering.fields.0, owner);
            body.style = style;
        }
        if has(SceneProperties::SHADOWS) {
            body.shadow = shadow(shadows.unwrap_or(&default_shadows()), self.release);
            self.constant(
                F::ShadowTail,
                kind,
                &[(owner, 0)],
                &mut body.shadow.tail[13..],
            );
        }
        if has(SceneProperties::AXES) {
            let shown = scene_axes_shown(model, s, has(SceneProperties::STYLE_AND_FOG));
            body.axes = axes(s.axes.as_ref().or(model.axes.as_ref()), shown as u8);
            body.axes.drawbase = self.axes_base(F::AxesDrawbaseScene, kind, owner);
        }
        let refs = |b: &mut Builder, pids: &[u32], what: &str| -> Vec<Ptr> {
            pids.iter()
                .filter_map(|p| match b.obj_of_pid.get(p) {
                    Some(&id) => Some(Ptr::Ref(id)),
                    None => {
                        b.notes.push(
                            Note::new(
                                NoteKind::DanglingSceneReference,
                                format!(
                                    "scene {:?} names {what} {p}, which the file does not hold",
                                    s.name
                                ),
                            )
                            .about(crate::Subject::Owner(
                                crate::OwnerId::Scene(crate::SceneId(index as u32)),
                            )),
                        );
                        None
                    }
                })
                .collect()
        };
        if has(SceneProperties::HIDDEN_GEOMETRY) {
            body.hidden_entities = refs(self, &s.hidden_entities, "hidden entity");
        }
        if has(SceneProperties::VISIBLE_LAYERS) {
            body.hidden_layers = s
                .hidden_layers
                .iter()
                .filter_map(|&i| self.layer_ids.get(i).map(|&id| Ptr::Ref(id)))
                .collect();
        }
        if has(SceneProperties::ACTIVE_SECTION_PLANES) {
            body.section_planes = refs(self, &s.active_section_planes, "section plane");
        }
        Ptr::new(scene_id, Body::Scene(Box::new(body)))
    }

    fn build(mut self) -> Result<Built, Error> {
        let model = self.model;
        let release = self.release;
        if release.space_has_groups()
            && crate::features::folders_too_deep(&model.features.layer_folders, 0)
        {
            return Err(Error::invalid_model(format!(
                "layer folders are nested more than {} deep",
                crate::features::FOLDER_DEPTH
            )));
        }
        let mut f = File17 {
            release,
            classes: crate::release::ClassVersions::of(release),
            version: S16::new(release.version_string()),
            seed: u32::from_le_bytes(crate::env::random_bytes()),
            ..Default::default()
        };
        let (kind, owner) = (OwnerKind::File, ConstOwner::File);
        f.doc_type = self.constant_text(F::DocType, kind, owner);
        f.options_name = self.constant_text(F::OptionsName, kind, owner);
        for (field, k) in [(F::Root0, 0), (F::Root1, 1), (F::Root4, 4)] {
            f.root[k] = self.constant_u32(field, kind, &[(owner, 0)]);
        }
        f.zero = self.constant_u32(F::Zero, kind, &[(owner, 0)]);
        for (field, out) in [
            (F::B15, &mut f.b15[..]),
            (F::Z70, &mut f.z70[..]),
            (
                F::RenderingView(crate::stream_file::RENDERING_LEN),
                &mut f.rendering_tail[..],
            ),
        ] {
            self.constant(field, kind, &[(owner, 0)], out);
        }
        f.root[2] = crate::stream_defaults::third_root_word(release);
        f.declared = crate::stream_defaults::declared_schemas(release)
            .iter()
            .map(|&(class, schema)| (class.to_string(), schema))
            .collect();
        f.guid = self.guid(model.model_guid.as_deref().unwrap_or(""));
        // A 2017 model written as 2017 keeps its own version string.
        if release.keeps_own_version() && model.version.starts_with("{17.") {
            f.version = S16::new(&model.version);
        }
        // What the release cannot hold is reported, never refused (§14).
        let guids = model
            .geometry
            .iter()
            .flat_map(|r| &r.placed)
            .filter(|p| !p.guid.is_empty())
            .count()
            + images_with(model, |o| !o.guid.is_empty());
        if guids > 0 && !release.instance_has_guid() {
            self.notes.push(Note::counted(NoteKind::ReleaseLacks(Capability::InstanceGuids), guids, format!(
                "instance identifiers are not stored by release {}; {guids} instances are written without theirs",
                release.number()
            )));
        }
        // The stream container stores no arc radius; the reader takes the
        // length of the x axis (§6.4).
        let radii = model
            .geometry
            .iter()
            .flat_map(|r| &r.curves)
            .filter_map(|c| c.arc.as_ref())
            .filter(|a| {
                let lx = a.x_axis_in().iter().map(|v| v * v).sum::<f64>().sqrt();
                (a.radius_in() - lx).abs() > crate::validate::ARC_SHAPE * lx
            })
            .count();
        if radii > 0 {
            self.notes.push(Note::counted(
                NoteKind::ArcRadius,
                radii,
                format!(
                    "{radii} arcs have a radius that is not the length of their x axis; a \
                 stream-container file stores no radius, and it is left out"
                ),
            ));
        }
        let stippled = model.guides.iter().filter(|g| g.stipple != 0xFFFF).count();
        if stippled > 0 && release < Release::R2018 {
            self.notes.push(Note::counted(NoteKind::GuideDashPatterns, stippled, format!(
                "guide dash patterns are not stored by release {}; {stippled} guides are written solid",
                release.number()
            )));
        }
        let thumbnails = model
            .scenes
            .iter()
            .filter(|s| s.thumbnail.is_some())
            .count();
        if thumbnails > 0 && !release.scene_has_thumbnail() {
            self.notes.push(Note::counted(NoteKind::ReleaseLacks(Capability::SceneThumbnails), thumbnails, format!(
                "scene thumbnails are not stored by release {}; {thumbnails} scenes are written without theirs",
                release.number()
            )));
        }
        let ft = &model.features;
        let hatched = model
            .geometry
            .iter()
            .flat_map(|r| &r.sections)
            .filter(|s| s.hatch.is_some())
            .count();
        for (what, n) in [
            (Feature::HatchPatterns, ft.hatch_patterns.len()),
            (Feature::MaterialHatch, ft.material_hatch.len()),
            (Feature::InstanceHatch, ft.instance_hatch.len()),
            (Feature::SectionHatch, hatched),
            (Feature::RenderHatch, ft.render_hatch.is_some() as usize),
            (
                Feature::LayerFolders,
                if release.space_has_groups() {
                    0
                } else {
                    ft.layer_folders.len()
                },
            ),
            (
                Feature::LayerLineStyles,
                if release.layer_has_style() {
                    0
                } else {
                    ft.layer_line_styles.len()
                },
            ),
            (
                Feature::LayerPageBehavior,
                if release.layer_has_words() {
                    0
                } else {
                    ft.layer_page_behavior.len()
                },
            ),
            (Feature::Crs, ft.crs.is_some() as usize),
            // An entry without content is reported by its promo state.
            (
                Feature::PbrMaterials,
                ft.material_pbr
                    .iter()
                    .filter(|(_, p)| p.has_content())
                    .count(),
            ),
            (Feature::Environments, ft.environments.len()),
            (
                Feature::PageEnvironments,
                ft.scene_environment
                    .iter()
                    .filter(|(_, p)| ft.uses_page_environment(p))
                    .count(),
            ),
            (
                Feature::PageExtras,
                ft.scene_pages
                    .iter()
                    .filter(|(_, x)| {
                        x.display_name.is_some()
                            || !x.hidden_layer_folders.is_empty()
                            || (!release.scene_has_pair()
                                && (x.transition_s.is_some() || x.delay_s.is_some()))
                    })
                    .count(),
            ),
            (Feature::CurrentStyle, ft.current_style.is_some() as usize),
            // A release without styles stores no modified flag (§14, 3 to 5).
            (
                Feature::ModifiedStyle,
                (!release.has_styles() && model.modified_flag()) as usize,
            ),
            (Feature::Snaps, ft.snaps.len()),
            (Feature::Procedures, ft.procedures.len()),
            (Feature::ProcedureKinds, ft.procedure_kinds.len()),
        ] {
            if n > 0 {
                self.notes.push(Note::counted(
                    NoteKind::ReleaseLacksFeature(what),
                    n,
                    format!(
                        "{} are not stored by release {}; {n} written without them",
                        what.describe(),
                        release.number()
                    ),
                ));
            }
        }
        self.notes
            .extend(crate::archive_build_features::promo_state_note(
                model,
                &model.carried,
                false,
                crate::PbrMaterial::has_content,
                &format!("release {}", release.number()),
            ));
        f.tail_count = tail_count(model);
        let mut lost: Vec<&str> = model
            .rendering
            .iter()
            .chain(model.scenes.iter().filter_map(|s| s.rendering.as_ref()))
            .flat_map(|ro| rendering_lost(ro, release))
            .collect();
        lost.sort_unstable();
        lost.dedup();
        // A release with no endpoints part reads the length as 5 (§14), so
        // a model's other length is not kept, and the note says so.
        let endpoints = lost.contains(&"endpoints_length");
        lost.retain(|name| *name != "endpoints_length");
        let mut parts = Vec::new();
        if endpoints {
            parts.push(format!(
                "the release stores no endpoints length, so the file reads it as {} and not the model's",
                ENDPOINTS_LENGTH_UNSTORED
            ));
        }
        if !lost.is_empty() {
            parts.push(format!(
                "{} are written as the default document's",
                lost.join(", ")
            ));
        }
        if !parts.is_empty() {
            self.notes.push(Note::new(
                NoteKind::DisplaySettingsDefault,
                format!(
                    "display settings are not stored by release {}: {}",
                    release.number(),
                    parts.join("; ")
                ),
            ));
        }
        // A release with styles holds section fill in them, and before 2018
        // a scene's block has no byte for its own, switch or colour.
        if release.has_styles() && release < Release::R2018 {
            let fill = |ro: &RenderingOptions| ro.section_fill;
            let shown = model.rendering.as_ref().and_then(fill).unwrap_or(false);
            let colour = |ro: &RenderingOptions| ro.section_fill_color;
            // A view that holds no colour shows the style constant,
            // opaque black.
            let shown_colour = model.rendering.as_ref().and_then(colour);
            let shown_colour = shown_colour.unwrap_or([0, 0, 0, 255]);
            let n = model
                .scenes
                .iter()
                .filter_map(|s| s.rendering.as_ref())
                .filter(|ro| {
                    fill(ro).is_some_and(|own| own != shown)
                        || colour(ro).is_some_and(|own| own != shown_colour)
                })
                .count();
            if n > 0 {
                self.notes.push(Note::counted(
                    NoteKind::SceneSectionFill,
                    n,
                    format!(
                        "section fills of scenes are not stored by release {}; {n} scenes written without their own",
                        release.number()
                    ),
                ));
            }
        }
        self.notes.extend(scene_own_settings_notes(model, release));
        // The settings and lists a stream file has no record for (§16.8):
        // the definition, hatch-pattern and environment lists and the
        // hatch patterns always, the line styles before 2019, the layer
        // folders before 2020, the styles before release 6. A release
        // without attributes is counted with the other objects.
        let unheld = |o: crate::Owner| {
            use crate::Owner;
            match o {
                Owner::Definitions
                | Owner::HatchPatterns
                | Owner::Environments
                | Owner::HatchPattern(_) => true,
                Owner::LineStyles | Owner::LineStyle(_) => !release.has_line_styles(),
                Owner::LayerFolder(_) => !release.space_has_groups(),
                Owner::Styles | Owner::Style(_) | Owner::CurrentStyle => !release.has_styles(),
                _ => false,
            }
        };
        // Owners, not entries: one that holds a dictionary, counted once.
        // None of them is visited by `container`, so a release without
        // attributes counts them here too.
        let settings_owners = model
            .dictionaries
            .iter()
            .filter(|a| a.owner.is_settings() && unheld(a.owner) && !a.dictionaries.is_empty())
            .map(|a| a.owner)
            .collect::<std::collections::HashSet<_>>()
            .len();
        if settings_owners > 0 {
            self.notes.push(Note::counted(NoteKind::SettingsDictionarySets, settings_owners, format!(
                "{settings_owners} dictionary sets of lists or settings (the definition, hatch pattern or environment list, hatch patterns, or what the release lacks: line styles, layer folders, styles) are not stored by release {}",
                release.number()
            )));
        }
        if !release.has_option_sets() {
            if model.preview.is_some() {
                self.notes.push(Note::new(
                    NoteKind::ReleaseLacks(Capability::Preview),
                    format!(
                        "the document preview image is not stored by release {}",
                        release.number()
                    ),
                ));
            }
            let props = model
                .dictionaries
                .iter()
                .filter(|a| a.owner == crate::Owner::Model)
                .flat_map(|a| &a.dictionaries)
                .any(|d| d.name == "ModelProperties");
            if props {
                self.notes.push(Note::new(
                    NoteKind::ReleaseLacks(Capability::Preview),
                    format!(
                        "the ModelProperties dictionary is not stored by release {}",
                        release.number()
                    ),
                ));
            }
        }
        if !release.has_view_watermarks() && model.anti_aliased_textures == Some(false) {
            self.notes.push(Note::new(
                NoteKind::ReleaseLacks(Capability::AntiAliasedTextures),
                format!(
                    "the anti-aliased textures setting is not stored by release {}; it reads as on",
                    release.number()
                ),
            ));
        }
        if release.has_attributes()
            && !release.attribute_has_tail()
            && (model
                .dictionaries
                .iter()
                .any(|a| crate::matdict::flagged(a.dictionaries.iter()) > 0)
                || self.cut.values().any(|c| c.flags > 0))
        {
            self.notes.push(Note::new(
                NoteKind::DictionaryFlags,
                format!(
                    "dictionary flags are not stored by release {}",
                    release.number()
                ),
            ));
        }
        if !release.definition_has_extra()
            && model.definitions.iter().any(|d| d.behavior.extra != 0)
        {
            self.notes.push(Note::new(
                NoteKind::DefinitionBehaviorWord,
                format!(
                    "the behavior word after a definition's bits is not stored by release {}",
                    release.number()
                ),
            ));
        }
        if !release.definition_has_bits()
            && model
                .definitions
                .iter()
                .any(|d| d.behavior.always_faces_camera || d.behavior.shadows_face_sun)
        {
            self.notes.push(Note::new(NoteKind::ReleaseLacks(Capability::DefinitionBehavior), format!(
                "the behavior bits of definitions (always faces the camera, shadows face the sun) are not stored by release {}",
                release.number()
            )));
        }
        let bounded = model
            .guides
            .iter()
            .filter(|g| g.bounds != [-1e30, 1e30])
            .count();
        if bounded > 0 && !release.guide_has_tail() {
            self.notes.push(Note::counted(NoteKind::ReleaseLacks(Capability::GuideBounds), bounded, format!(
                "guide-line bounds are not stored by release {}; {bounded} guides are written unbounded",
                release.number()
            )));
        }
        // A release before 4 holds the direction to the target, which
        // reads back as the point one inch along it (§14).
        let distant = model
            .camera
            .iter()
            .chain(model.scenes.iter().filter_map(|s| s.camera.as_ref()))
            .filter(|c| {
                let d: f64 = (0..3)
                    .map(|k| (c.target_m[k] - c.eye_m[k]).powi(2))
                    .sum::<f64>()
                    .sqrt();
                d > 0.0 && (d - 0.0254).abs() > 1e-7
            })
            .count();
        if distant > 0 && !release.camera_is_object() {
            self.notes.push(Note::counted(NoteKind::ReleaseLacks(Capability::CameraTargetDistance), distant, format!(
                "the distance from a camera to its target is not stored by release {}; {distant} cameras are written with the target one inch from the eye",
                release.number()
            )));
        }
        if model.selected_scene.is_some() && !release.has_selected_scene() {
            self.notes.push(Note::new(
                NoteKind::ReleaseLacks(Capability::SelectedScene),
                format!(
                    "the selected scene is not stored by release {}",
                    release.number()
                ),
            ));
        }
        let named = model
            .instances
            .iter()
            .filter(|i| i.pid != 0 && i.name.as_ref().is_some_and(|n| !n.is_empty()))
            .count()
            + images_with(model, |o| !o.name.is_empty());
        if named > 0 && !release.instance_has_name() {
            self.notes.push(Note::counted(
                NoteKind::ReleaseLacks(Capability::InstanceNames),
                named,
                format!(
                    "instance names are not stored by release {}; {named} are left out",
                    release.number()
                ),
            ));
        }
        let locked = model
            .geometry
            .iter()
            .flat_map(|g| &g.placed)
            .filter(|p| p.locked)
            .count()
            + images_with(model, |o| o.locked);
        if locked > 0 && !release.drawbase_has_locked() {
            self.notes.push(Note::counted(
                NoteKind::ReleaseLacks(Capability::Locking),
                locked,
                format!(
                    "locks are not stored by release {}; {locked} instances are written unlocked",
                    release.number()
                ),
            ));
        }
        let n = model
            .scenes
            .iter()
            .filter(|s| s.match_photo.is_some())
            .count();
        if n > 0 && !release.scene_has_photo() {
            self.notes.push(Note::counted(
                NoteKind::ReleaseLacks(Capability::ScenePhotos),
                n,
                format!(
                    "matched photos are not stored by release {}; {n} are left out",
                    release.number()
                ),
            ));
        }
        if !model.styles.is_empty() && !release.has_styles() {
            self.notes.push(Note::counted(
                NoteKind::ReleaseLacks(Capability::Styles),
                model.styles.len(),
                format!(
                    "styles are not stored by release {}; {} are left out",
                    release.number(),
                    model.styles.len()
                ),
            ));
        }
        let dimension_style = model.dimensions.iter().any(|d| {
            d.font.is_some()
                || d.aligned
                || d.arrow != DIMENSION_ARROW_UNSTORED
                || d.text_position != 0
        }) || model
            .radial_dimensions
            .iter()
            .any(|d| d.font.is_some() || d.aligned || d.arrow != DIMENSION_ARROW_UNSTORED);
        if dimension_style && !release.dimension_has_font() {
            self.notes.push(Note::new(NoteKind::ReleaseLacks(Capability::DimensionFonts), format!(
                "dimension fonts, alignment, arrows and text positions are not stored by release {}",
                release.number()
            )));
        }
        let screen_text = model.text_defaults.as_ref().is_some_and(|t| {
            t.screen_font.is_some() || ![[0; 4], [63, 63, 63, 255]].contains(&t.screen_text_color)
        });
        if screen_text && !release.has_screen_text() {
            self.notes.push(Note::new(
                NoteKind::ReleaseLacks(Capability::ScreenTextDefaults),
                format!(
                    "the screen-text font and color are not stored by release {}",
                    release.number()
                ),
            ));
        }
        if release.font_tail_len() < 15
            && model.fonts.iter().any(|f| {
                f.model_height || ![0.0, crate::Font::DEFAULT_HEIGHT_M].contains(&f.height_m)
            })
        {
            self.notes.push(Note::new(
                NoteKind::ReleaseLacks(Capability::FontHeights),
                format!(
                    "font heights are not stored by release {}",
                    release.number()
                ),
            ));
        }
        let two_point = model
            .camera
            .iter()
            .chain(model.scenes.iter().filter_map(|s| s.camera.as_ref()))
            .any(|c| c.two_point_perspective || c.scale_2d != 1.0 || c.offset_2d != [0.0; 2]);
        if two_point && release.camera_tail_len() < 33 {
            self.notes.push(Note::new(
                NoteKind::ReleaseLacks(Capability::CameraView),
                format!(
                    "two-point perspective and the 2D zoom and pan are not stored by release {}",
                    release.number()
                ),
            ));
        }
        let qualities = model.materials.iter().any(|m| {
            matches!(
                m,
                Material::Textured {
                    jpeg_quality: Some(_),
                    ..
                }
            )
        });
        if qualities && !release.dib_has_quality() {
            self.notes.push(Note::new(
                NoteKind::JpegQualities,
                format!(
                    "JPEG qualities are not stored by release {}",
                    release.number()
                ),
            ));
        }
        let photos = model
            .scenes
            .iter()
            .filter_map(|s| s.match_photo.as_ref())
            .filter(|p| p.width != 0 || p.height != 0 || p.time != 0)
            .count();
        if photos > 0 && !release.photo_has_size() && release.scene_has_photo() {
            self.notes.push(Note::counted(
                NoteKind::ReleaseLacks(Capability::ScenePhotoSize),
                photos,
                format!(
                "matched-photo sizes and times are not stored by release {}; {photos} are left out",
                release.number()
            ),
            ));
        }
        if !model.classifications.is_empty() && !release.has_schema_list() {
            self.notes.push(Note::counted(
                NoteKind::ClassificationSchemas,
                model.classifications.len(),
                format!(
                    "classification schemas are not stored by release {}; {} are left out",
                    release.number(),
                    model.classifications.len()
                ),
            ));
        }

        // ---- before the model
        f.version_map = Ptr::new(
            self.id(),
            Body::VersionMap(
                release
                    .version_map()
                    .into_iter()
                    .chain([(END_OF_VERSION_MAP, 0)])
                    .map(|(n, s)| (S16::new(n), s))
                    .collect(),
            ),
        );
        f.thumbnail = match &model.thumbnail {
            Some(bytes) => self.dib_alone(bytes, OwnerKind::File, ConstOwner::File, 0),
            None => self.png(128, 128),
        };
        let (u, a) = (&model.units, &model.animation);
        f.option_sets = vec![
            OptionSet {
                name: "NamedOptions".into(),
                entries: vec![],
            },
            OptionSet {
                name: "PageOptions".into(),
                entries: vec![
                    entry("ShowTransition", AttrVal::Bool(a.transitions as u8)),
                    entry("TransitionTime", AttrVal::F64(a.transition_s)),
                ],
            },
            OptionSet {
                name: "SlideshowOptions".into(),
                entries: vec![
                    entry("LoopSlideshow", AttrVal::Bool(a.loop_slideshow as u8)),
                    entry("SlideTime", AttrVal::F64(a.delay_s)),
                ],
            },
            OptionSet {
                name: "UnitsOptions".into(),
                entries: vec![
                    entry("LengthPrecision", AttrVal::I32(u.length_precision as i32)),
                    entry("LengthFormat", AttrVal::I32(u.length_format as i32)),
                    entry("LengthUnit", AttrVal::I32(u.length_unit as i32)),
                    entry("LengthSnapEnabled", AttrVal::Bool(u.length_snap as u8)),
                    entry("LengthSnapLength", AttrVal::F64(u.length_snap_length)),
                    entry("AnglePrecision", AttrVal::I32(u.angle_precision as i32)),
                    entry("AngleSnapEnabled", AttrVal::Bool(u.angle_snap as u8)),
                    entry("SnapAngle", AttrVal::F64(u.snap_angle)),
                    entry(
                        "SuppressUnitsDisplay",
                        AttrVal::Bool(u.suppress_units_display as u8),
                    ),
                    entry(
                        "ForceInchDisplay",
                        AttrVal::Bool(u.force_inch_display as u8),
                    ),
                ],
            },
        ];
        f.options_version = crate::stream_defaults::option_sets_version(release);
        // Area and volume units, which a 2017 file holds when a later
        // SketchUp saved it, after the entries every file has; SketchUp
        // 2017 ignores them (§16.12).
        let units = &mut f.option_sets.last_mut().expect("units options").entries;
        for (key, v) in [
            ("AreaUnit", u.area_unit),
            ("VolumeUnit", u.volume_unit),
            ("AreaPrecision", u.area_precision),
            ("VolumePrecision", u.volume_precision),
        ] {
            if let Some(v) = v {
                units.push(entry(key, AttrVal::I32(v as i32)));
            }
        }
        if crate::stream_defaults::has_print_options(release) {
            let print = OptionSet {
                name: "PrintOptions".into(),
                entries: self.carried.print_options().to_vec(),
            };
            f.option_sets.insert(2, print);
        }
        let written = (f.option_sets.iter())
            .flat_map(|s| {
                let name = s.name.text();
                (s.entries.iter()).map(move |e| (name.clone(), e.key.text()))
            })
            .collect();
        if model.carried.loses_option_pairs(&written) {
            self.notes.push(crate::carried::replaced_note(
                crate::CarriedFamily::OptionSet,
                1,
            ));
        }
        // The model's own dictionaries: `ModelProperties` in the
        // properties container, the rest with the model's space. A
        // model without them takes the properties of a new document and
        // a `GeoReference` built from its settings.
        let own = self.dicts.remove(&crate::Owner::Model).unwrap_or_default();
        self.count_cut(crate::Owner::Model);
        let (properties, rest): (Vec<_>, Vec<_>) =
            own.into_iter().partition(|d| d.name == "ModelProperties");
        f.properties = if !release.has_option_sets() {
            // A release without the field holds no properties (§14, 6 →
            // 7); the note above names a dictionary left out.
            Ptr::Null
        } else if properties.is_empty() {
            let (container, dictionary) = (self.id(), self.id());
            Ptr::new(
                container,
                Body::AttrContainer(AttrContainer {
                    pre: Pre::default(),
                    dictionaries: vec![Ptr::new(
                        dictionary,
                        Body::AttrNamed(AttrNamed {
                            name: "ModelProperties".into(),
                            entries: vec![
                                entry("Description", AttrVal::Str(S16::default())),
                                entry("IsClassified", AttrVal::Bool(0)),
                                entry("IsDynamic", AttrVal::Bool(0)),
                                entry("Name", AttrVal::Str(S16::default())),
                            ],
                            ..Default::default()
                        }),
                    )],
                }),
            )
        } else {
            self.dicts.insert(crate::Owner::Model, properties);
            self.container(crate::Owner::Model, Vec::new())
        };
        // A model built without dictionaries takes a `GeoReference` from
        // its geo-location settings; one read from a file holds its own.
        let mut rest = rest;
        if model.dictionaries.is_empty() {
            rest.extend(self.geo_reference_dictionary());
        }
        let space_attrs = if rest.is_empty() {
            Ptr::Null
        } else {
            self.dicts.insert(crate::Owner::Model, rest);
            self.container(crate::Owner::Model, Vec::new())
        };
        f.preview = match &model.preview {
            _ if !release.has_option_sets() => Ptr::Null,
            Some(bytes) => self.dib_alone(bytes, OwnerKind::File, ConstOwner::File, 1),
            None => self.png(128, 128),
        };
        let shadows = model.shadows.clone().unwrap_or_else(default_shadows);
        let view = camera(model.camera.as_ref().unwrap_or(&Default::default()));
        let view = self.camera_of(view, Site::View);
        f.camera = Ptr::new(self.id(), Body::Camera(Box::new(view)));
        f.rendering = rendering(model.rendering.as_ref(), shadows.displayed, release);
        self.rendering_kept(&mut f.rendering.fields.0, ConstOwner::File);
        f.rendering.pre.attrs = self.container(crate::Owner::RenderingOptions, Vec::new());

        // ---- the model
        f.space.pre.attrs = space_attrs;
        self.space_groups(OwnerKind::File, ConstOwner::File, &mut f.space);
        f.space.materials_pre.attrs = self.container(crate::Owner::Materials, Vec::new());
        f.space.materials = self.materials();
        f.space.layers_pre.attrs = self.container(crate::Owner::Layers, Vec::new());
        f.space.layers = self.layers();
        if release.space_has_groups() {
            let mut next = 0;
            f.space.groups.2 = model
                .features
                .layer_folders
                .iter()
                .map(|g| self.layer_folder(g, &mut next))
                .collect();
        }
        let active = model
            .active_layer
            .and_then(|i| self.layer_ids.get(i).copied())
            .unwrap_or(self.layer_ids[0]);
        f.space.active_layer = Ptr::Ref(active);
        f.space.current_material = model
            .current_material
            .and_then(|i| model.material_links.iter().find(|(_, x)| *x == i))
            .map(|(slot, _)| self.material_ptr(*slot))
            .unwrap_or(Ptr::Null);
        for index in definition_order(model)? {
            let d = self.definition(index);
            f.space.definitions.push(d);
        }
        for r in &model.geometry {
            let owned = match r.def_index {
                None => true,
                some => model.definitions.iter().any(|d| d.map_index == some),
            };
            if !owned {
                self.notes.push(Note::new(NoteKind::RunWithoutDefinition, format!(
                    "a run of {} edges and {} faces belongs to definition map index {:?}, which no definition has, and is left out",
                    r.mesh.edges.len(),
                    r.mesh.faces.len(),
                    r.def_index
                )));
            }
        }
        let empty = empty_run(None);
        let root = model
            .geometry
            .iter()
            .find(|r| r.def_index.is_none())
            .unwrap_or(&empty);
        let (entities, active) = self.entities(root, None);
        f.space.entities = entities;
        f.space.relationships = self.relationships(root);
        f.space.active_section = active;

        // ---- after the model
        f.shadow = shadow(&shadows, release);
        f.shadow.pre.attrs = self.container(crate::Owner::ShadowInfo, Vec::new());
        let mut written = HashMap::new();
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
        // A style keeps one identifier: the current settings name the
        // active style by it.
        // A stream file lists a style once per identifier, so a second
        // style with the same identifier gets a new one.
        let mut guids: std::collections::HashSet<[u8; 16]> = std::collections::HashSet::new();
        let mut renewed = 0;
        for s in styles.iter_mut() {
            match crate::archive_build::guid_bytes(&s.guid) {
                Some(g) if guids.insert(g) => {}
                kept => {
                    renewed += kept.is_some() as usize;
                    let g = crate::archive_build::random_guid(&mut self.seed);
                    guids.insert(g);
                    s.guid = g.iter().map(|b| format!("{b:02x}")).collect();
                }
            }
        }
        if renewed > 0 {
            self.notes.push(Note::counted(NoteKind::RenewedStyleIdentifier, renewed, format!(
                "{renewed} styles shared an identifier with an earlier style and are written with new ones"
            )));
        }
        let active_style = model
            .active_style
            .filter(|&i| i < styles.len())
            .unwrap_or(0);
        // Styles are written where a scene first names them, so their
        // watermarks are made in that order too: scenes first.
        let scene_style: Vec<Option<usize>> = model
            .scenes
            .iter()
            .map(|s| {
                (s.saved.0 & SceneProperties::STYLE_AND_FOG != 0).then(|| {
                    s.style
                        .as_deref()
                        .and_then(|n| styles.iter().position(|x| x.name == n))
                        .unwrap_or(active_style)
                })
            })
            .collect();
        let mut order: Vec<usize> = Vec::new();
        for i in scene_style.iter().flatten().copied().chain(0..styles.len()) {
            if !order.contains(&i) {
                order.push(i);
            }
        }
        // A release without styles (§14, 5 → 6) holds none, and its
        // scenes name none.
        if !release.has_styles() {
            order.clear();
        }
        let mut bodies: Vec<Option<Once>> = (0..styles.len()).map(|_| None).collect();
        for &i in &order {
            let s = styles[i].clone();
            let index = (i < model.styles.len()).then_some(i);
            let replay = index.and_then(|i| self.style_replay(i, &s));
            let (mut body, _) = self.style(
                index,
                &s,
                &s.settings,
                &s.watermarks,
                &mut written,
                replay.as_ref(),
                None,
                ConstOwner::Style(i),
            );
            body.pre.attrs = self.container(crate::Owner::Style(i), Vec::new());
            // The default style made here has no id.
            let id = (i < model.styles.len()).then(|| self.claims.style(i));
            body.pre.pid = self.pids.keep_object(id.unwrap_or_default());
            bodies[i] = Some(Once {
                id: self.id(),
                body: Some(Body::Style(Box::new(body))),
            });
        }
        self.styles = bodies.into_iter().flatten().collect();
        if release >= Release::R2018 {
            self.notes.extend(model.stream_flags_note(true));
        }
        let scene_ids: Vec<u32> = model.scenes.iter().map(|_| self.id()).collect();
        for (k, s) in model.scenes.iter().enumerate() {
            let style = match scene_style[k] {
                Some(i) if release.has_styles() => self.styles[i].ptr(),
                _ => Ptr::Null,
            };
            let mut scene = self.scene(k, s, style, scene_ids[k]);
            if let Ptr::New(o) = &mut scene {
                if let Body::Scene(b) = &mut o.body {
                    b.pre.attrs = self.container(crate::Owner::Scene(k), Vec::new());
                    b.pre.pid = self.pids.keep_object(self.claims.scene(k));
                    // A scene writes a sub-record only for a saved property
                    // (style and fog 2, shadows 4, axes 8); the dictionaries
                    // of one it does not write are left out and counted.
                    let flags = self.scene_flags(k, s);
                    for (bit, owner) in [
                        (2, crate::Owner::SceneRendering(k)),
                        (4, crate::Owner::SceneShadowInfo(k)),
                        (8, crate::Owner::SceneAxes(k)),
                    ] {
                        if flags & bit == 0 {
                            self.lost_unsaved +=
                                self.dicts.get(&owner).map_or(0, |d| count_dictionaries(d))
                                    + self.cut.get(&owner).map_or(0, |c| c.dictionaries);
                            continue;
                        }
                        let attrs = self.container(owner, Vec::new());
                        match owner {
                            crate::Owner::SceneRendering(_) => b.rendering.pre.attrs = attrs,
                            crate::Owner::SceneShadowInfo(_) => b.shadow.pre.attrs = attrs,
                            _ => b.axes.pre.attrs = attrs,
                        }
                    }
                }
            }
            f.scenes.push(scene);
        }
        // The view names the selected scene's photo. A selected scene
        // without a photo, and no selected scene, give null: candidates.
        let selected = model.selected_scene.and_then(|i| f.scenes.get(i));
        let shown = selected.and_then(|p| match p {
            Ptr::New(o) => match &o.body {
                Body::Scene(page) => page.photo.id(),
                _ => None,
            },
            _ => None,
        });
        f.view_photo = shown.map_or(Ptr::Null, Ptr::Ref);
        f.scenes_pre.attrs = self.container(crate::Owner::Scenes, Vec::new());
        f.selected_scene = model
            .selected_scene
            .and_then(|i| scene_ids.get(i))
            .map(|&id| Ptr::Ref(id))
            .unwrap_or(Ptr::Null);
        let shown = self.constant_u8(F::AxesShownModel, OwnerKind::File, ConstOwner::File);
        f.axes = axes(model.axes.as_ref(), shown);
        f.axes.drawbase = self.axes_base(F::AxesDrawbaseModel, OwnerKind::File, ConstOwner::File);
        f.axes.pre.attrs = self.container(crate::Owner::Axes, Vec::new());

        let file = [(ConstOwner::File, 0)];
        let dd = model.dimension_defaults.clone();
        let td = model.text_defaults.clone();
        f.dimension_font = self.font_ptr(dd.as_ref().and_then(|d| d.font));
        f.dimension_defaults = DIMENSION_BASE;
        if let Some(table) = constants::stream_literal(F::DimensionDefaults, release) {
            let mut held = table.to_vec();
            self.constant(F::DimensionDefaults, OwnerKind::File, &file, &mut held);
            constants::put_dimension_unmodelled(&mut f.dimension_defaults, &held);
        }
        if let Some(d) = &dd {
            f.dimension_defaults[0] = d.aligned as u8;
            f.dimension_defaults[22] = d.highlight_non_associated as u8;
            f.dimension_defaults[27] = d.radius_prefix as u8;
            f.dimension_defaults[28] = d.hide_foreshortened as u8;
            f.dimension_defaults[37] = d.hide_small as u8;
            put(&mut f.dimension_defaults, 14, &d.arrow.to_le_bytes());
            put(&mut f.dimension_defaults, 46, &d.color);
            put(
                &mut f.dimension_defaults,
                54,
                &d.text_position.to_le_bytes(),
            );
        }
        f.text_font = self.font_ptr(td.as_ref().and_then(|t| t.font));
        let mut held = [0; 6];
        self.constant(F::TextDefaults, OwnerKind::File, &file, &mut held);
        f.text_defaults = TEXT_BASE;
        constants::put_text_unmodelled(&mut f.text_defaults, &held);
        if let Some(t) = &td {
            put(&mut f.text_defaults, 0, &t.leader.to_le_bytes());
            put(&mut f.text_defaults, 9, &t.arrow.to_le_bytes());
            put(&mut f.text_defaults, 14, &t.leader_text_color);
            put(&mut f.text_defaults, 18, &t.screen_text_color);
        }
        if release.has_screen_text() {
            f.screen_font = self.font_ptr(td.as_ref().and_then(|t| t.screen_font));
        }
        f.fonts = (0..self.fonts.len()).map(|i| self.fonts[i].ptr()).collect();
        if !release.has_styles() {
            return self.finish(f);
        }

        f.styles_pre.attrs = self.container(crate::Owner::Styles, Vec::new());
        f.styles = (0..self.styles.len())
            .map(|i| self.styles[i].ptr())
            .collect();
        if release.has_line_styles() {
            f.line_styles_pre.attrs = self.container(crate::Owner::LineStyles, Vec::new());
            f.line_styles = std::mem::take(&mut self.stock_line_styles);
        }
        f.active_style = Ptr::Ref(self.styles[active_style].id);
        let current = styles[active_style].clone();
        let index = model.active_style.filter(|&i| i < model.styles.len());
        let settings = model.rendering.as_ref().unwrap_or(&current.settings);
        let replay = self.current_replay(index, &current, settings);
        self.working_replaced += self.current_guid_replaced(&current);
        let (body, current_watermarks) = self.style(
            index,
            &current,
            settings,
            &model.watermarks,
            &mut written,
            replay.as_ref(),
            model.rendering.as_ref(),
            ConstOwner::File,
        );
        let mut body = body;
        body.pre.attrs = self.container(crate::Owner::CurrentStyle, Vec::new());
        f.current_style = Ptr::new(self.id(), Body::Style(Box::new(body)));
        f.style_changed = model.modified_flag() as u32;
        // A release without the view's list keeps the watermarks in the
        // current style alone (§14, 6 → 7).
        if release.has_view_watermarks() {
            f.watermarks = current_watermarks;
        }
        f.anti_aliased_textures = model.anti_aliased_textures.unwrap_or(true) as u8;
        // A release without the schema list holds no classification
        // (§14, 2013 and 2014).
        f.schemas = model
            .classifications
            .iter()
            .filter(|_| release.has_schema_list())
            .map(|c| {
                let id = self.id();
                Ptr::new(
                    id,
                    Body::SchemaZip(SchemaZip {
                        path: S16::new(&c.source_path),
                        name: S16::new(&c.name),
                        data: Blob(c.data.clone()),
                    }),
                )
            })
            .collect();
        self.finish(f)
    }

    /// The file and its notes, with the next persistent id to give out.
    fn finish(mut self, mut f: File17) -> Result<Built, Error> {
        if self.pids.next > u64::from(u32::MAX) {
            return Err(Error::invalid_input(format!(
                "model cannot be written: no persistent id past {} is left",
                u32::MAX
            )));
        }
        f.root[3] = self.pids.max.saturating_add(1);
        let release = self.release;
        if self.lost_dictionaries > 0 {
            self.notes.push(Note::counted(
                NoteKind::ReleaseLacks(Capability::Attributes),
                self.lost_dictionaries,
                format!(
                    "attribute dictionaries are not stored by release {}; {} are left out",
                    release.number(),
                    self.lost_dictionaries
                ),
            ));
        }
        if self.lost_deep > 0 {
            self.notes.push(deep_note(self.lost_deep));
        }
        let replaced = self.model.carried.arcs().circles_lost(self.model)
            + self.opaque_replaced
            + (self.carried.opaque_entities()).saturating_sub(self.opaque_used.len());
        if replaced > 0 {
            self.notes.push(crate::carried::replaced_note(
                crate::CarriedFamily::UndecodedField,
                replaced,
            ));
        }
        if self.working_replaced > 0 {
            self.notes.push(crate::carried::replaced_note(
                crate::CarriedFamily::WorkingStyle,
                self.working_replaced,
            ));
        }
        let unknown = self.model.carried.unknown_count();
        if unknown > 0 {
            self.notes.push(crate::carried::unknown_note(unknown));
        }
        let held = &self.model.carried.values;
        if held.loses_meta_77(self.model, &Default::default(), None) {
            self.notes.push(crate::carried::replaced_note(
                crate::CarriedFamily::MetaString,
                1,
            ));
        }
        let display = usize::from(held.loses_dimension_word(self.model, &Default::default()));
        let lost = (self.model.carried).lost_at_stream(self.model, &self.carried, &self.placed);
        self.notes.extend(crate::carried::lost::notes_of(&lost));
        if display > 0 {
            self.notes
                .push(crate::carried::display_record_note(display));
        }
        if self.lost_unsaved > 0 {
            self.notes.push(Note::counted(NoteKind::SceneUnsavedSettings, self.lost_unsaved, format!(
                "{} dictionaries of scene style, shadow or axes settings are left out: the scene does not save that property",
                self.lost_unsaved
            )));
        }
        if self.lost_placements > 0 {
            self.notes.push(Note::counted(NoteKind::ReleaseLacks(Capability::TexturePosition), self.lost_placements, format!(
                "texture placements are not stored by release {}; {} faces are written without theirs",
                release.number(),
                self.lost_placements
            )));
        }
        // Before release 4 the cameras hold a direction, and each curve
        // names its first and last edge, the last written in the curve
        // where it is new (§14): the file is written with every object
        // where its first reference falls, and read back as built. So is a
        // file whose entity lists keep the order read, which can name an
        // object before the entity built to hold it (C5).
        let release_pass = !release.camera_is_object() || release.curve_has_ends();
        if release_pass || self.reordered {
            // Read back first, so that the ids follow the stream.
            let census = crate::census::is_recording();
            let (bytes, written) = if self.reordered {
                let mut flat = f.clone();
                let table = crate::stream_file::flatten(&mut flat);
                crate::stream_file::write_flat_slots(&flat, table)?
            } else {
                f.write_slots()?
            };
            let first = census.then(|| crate::census::slot_map(&f, &written));
            f = File17::read(&bytes)?;
            // The object ids of the file read back are its slots.
            let slot = |id: u32| written.get(&id).map(|&s| s & 0x7FFF_FFFF);
            if release_pass {
                let mut table = crate::stream_file::flatten(&mut f);
                if !release.camera_is_object() {
                    let held = held_directions(self.model);
                    for b in table.values_mut() {
                        if let Body::Camera(c) = b {
                            match held.get(&c.body[..48]) {
                                Some(direction) => {
                                    for (k, v) in direction.iter().enumerate() {
                                        put(&mut c.body, 24 + 8 * k, &v.to_le_bytes());
                                    }
                                }
                                None => crate::stream_file::camera_direction(c),
                            }
                        }
                    }
                }
                if release.curve_has_ends() {
                    crate::stream_file::link_curve_ends(&mut table);
                    // Where the model holds the pointers read, those.
                    for &[curve, a, z] in &self.curve_names {
                        let (Some(curve), Some(a), Some(z)) = (slot(curve), slot(a), slot(z))
                        else {
                            continue;
                        };
                        let ends = match table.get_mut(&curve) {
                            Some(Body::Curve(c)) => &mut c.ends,
                            Some(Body::ArcCurve(c)) => &mut c.ends,
                            _ => continue,
                        };
                        *ends = [Ptr::Ref(a), Ptr::Ref(z)];
                    }
                }
                let (bytes, slots) = crate::stream_file::write_flat_slots(&f, table)?;
                f = File17::read(&bytes)?;
                // The census's slot map: model id to the slot read back,
                // then to the slot written (the object ids of the file read
                // back are its slots).
                if let Some(first) = first {
                    let local = crate::census::LOCAL;
                    let at = |id: u32| slots.get(&(id - local)).map(|&s| local + (s & 0x7FFF_FFFF));
                    crate::census::composed_slots(
                        first
                            .into_iter()
                            .filter_map(|(m, s)| Some((m, at(s)?)))
                            .collect(),
                    );
                }
            } else if let Some(first) = first {
                // The file read back writes every object at the slot it
                // was read from.
                crate::census::composed_slots(first);
            }
        }
        crate::carried::lost::merge_notes(&mut self.notes);
        Ok(Built {
            file: f,
            notes: self.notes,
        })
    }

    /// The `GeoReference` dictionary the model's settings give: the
    /// geo-location keys among its attributes, with the flag; none for
    /// a model without any.
    fn geo_reference_dictionary(&self) -> Option<crate::Dictionary> {
        let model = self.model;
        const KEYS: [&str; 6] = [
            "GeoReferenceNorthAngle",
            "Latitude",
            "Longitude",
            "ModelTranslationX",
            "ModelTranslationY",
            "UsesGeoReferencing",
        ];
        let mut entries: Vec<(String, crate::Value)> = KEYS
            .iter()
            .filter_map(|k| {
                model
                    .attributes
                    .iter()
                    .find(|a| a.key == *k)
                    .map(|a| (k.to_string(), value_of(&a.value)))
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
}

fn empty_run(def_index: Option<usize>) -> GeometryRun {
    GeometryRun {
        start: 0,
        end: 0,
        top_level: 0,
        frame: None,
        def_index,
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
    }
}

/// Build the document of `model` as a file of `release`, one whose
/// every layout the grammar holds (§14).
pub(crate) fn from_model_for(model: &RawModel, release: Release) -> Result<Built, Error> {
    if !release.grammar() {
        return Err(Error::unsupported_release(format!(
            "{UNSUPPORTED}: a file of release {} is not written: the grammar is that of {}",
            release.number(),
            Release::grammar_releases()
        )));
    }
    // What the model carries, held to the model as it was handed over.
    let carried = model.carried.matching(model);
    // A tree nested past the limit is cut before anything walks or copies
    // it.
    let (model, cut) = model.within_nesting();
    let model = &*model;
    crate::archive_build::validate(model)?;
    let max_pid = model.max_pid();
    let mut fonts = model.fonts.clone();
    if fonts.is_empty() {
        fonts.push(crate::Font::default());
    }
    let mut b = Builder {
        model,
        run_of_def: runs_by_def(model),
        release,
        next_id: 0,
        claims: Claims::of(model),
        pids: Pids {
            next: u64::from(max_pid) + 1,
            used: HashSet::new(),
            max: 0,
        },
        seed: u32::from_le_bytes(crate::env::random_bytes()) as u64 | 1,
        notes: Vec::new(),
        material_of_slot: HashMap::new(),
        layer_of_slot: HashMap::new(),
        layer_ids: Vec::new(),
        stock_line_styles: Vec::new(),
        def_ids: vec![None; model.definitions.len()],
        fonts: Vec::new(),
        styles: Vec::new(),
        lost_dictionaries: 0,
        lost_deep: 0,
        lost_unsaved: 0,
        curve_names: Vec::new(),
        lost_placements: 0,
        cut,
        instance_names: model
            .instances
            .iter()
            // An instance without an id cannot be told from another.
            .filter(|i| i.pid != 0)
            .filter_map(|i| i.name.clone().map(|n| (i.pid, n)))
            .collect(),
        obj_of_pid: HashMap::new(),
        runs: model.geometry.iter().map(|_| RunTable::default()).collect(),
        dib_of_image: HashMap::new(),
        dicts: {
            let mut by_owner: HashMap<crate::Owner, Vec<crate::Dictionary>> = HashMap::new();
            for a in &model.dictionaries {
                by_owner
                    .entry(a.owner)
                    .or_default()
                    .extend(a.dictionaries.iter().cloned());
            }
            by_owner
        },
        kept: carried.holds_stream_constants(),
        placed: Placed::new(),
        drawn: [F::DrawbaseSoft, F::DrawbaseSmooth, F::DrawbaseLocked]
            .map(|f| constants::stream_bytes::<1>(f, release)[0]),
        carried,
        opaque_used: HashSet::new(),
        reordered: false,
        opaque_replaced: 0,
        working_replaced: 0,
    };
    for (i, f) in fonts.iter().enumerate() {
        let id = b.id();
        let mut body = font(f);
        // The default font made here has no id.
        body.pre.pid = b.pids.keep_object(b.claims.font(i));
        b.fonts.push(Once {
            id,
            body: Some(Body::Font(body)),
        });
    }
    b.build()
}

/// A solid color's alpha byte for an opacity (§8.1): the opacity times
/// 255, truncated.
pub(crate) fn alpha_byte(opacity: f64) -> u8 {
    (opacity.clamp(0.0, 1.0) * 255.0) as u8
}

/// A style item's note is about the style it is in: the list index of the
/// style when the model holds that style, else no subject.
fn style_note(note: Note, style_index: Option<usize>) -> Note {
    match style_index {
        Some(i) => note.about(Subject::Owner(OwnerId::Style(StyleId(i as u32)))),
        None => note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Arc, Curve, Mesh, MeshEdge, MeshFace};

    fn edge(v0: u32, v1: u32, curve: Option<u32>) -> MeshEdge {
        MeshEdge {
            pid: 0,
            v0,
            v1,
            soft: false,
            smooth: false,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            layer: 0,
            material: None,
            curve,
        }
    }

    /// A circle of `n` vertices of radius 1 m about the origin, flat on
    /// the ground, vertex `k` at the angle `k` n-ths of a turn.
    fn circle(n: u32) -> (Vec<[f64; 3]>, Curve) {
        let vertices = (0..n)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / n as f64;
                [a.cos(), a.sin(), 0.0]
            })
            .collect();
        let arc = Arc {
            twins: Default::default(),
            center_m: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis_m: [1.0, 0.0, 0.0],
            y_axis_m: [0.0, 1.0, 0.0],
            radius_m: 1.0,
            start_rad: 0.0,
            end_rad: std::f64::consts::TAU,
        };
        (
            vertices,
            Curve {
                pid: 0,
                members: n,
                arc: Some(arc),
            },
        )
    }

    /// The members of an arc are written from the arc's start, whatever
    /// order the model lists them in and whichever way each is stored;
    /// edges that are no member keep their places.
    #[test]
    fn arc_members_are_written_from_the_arcs_start() {
        let (mut vertices, curve) = circle(8);
        vertices.push([5.0, 5.0, 0.0]);
        vertices.push([6.0, 5.0, 0.0]);
        // Members from vertex k to k + 1, listed from the fourth on, the
        // odd ones stored against the arc, with a plain edge among them.
        let mut edges = Vec::new();
        for j in 0..8u32 {
            let k = (j + 3) % 8;
            let (a, b) = (k, (k + 1) % 8);
            edges.push(if k % 2 == 1 {
                edge(b, a, Some(0))
            } else {
                edge(a, b, Some(0))
            });
            if j == 2 {
                edges.push(edge(8, 9, None));
            }
        }
        let run = GeometryRun {
            mesh: Mesh {
                vertices,
                vertex_pids: vec![],
                faces: vec![],
                edges,
                vertices_in: vec![],
            },
            curves: vec![curve],
            ..Default::default()
        };
        let order = arc_order(&run);
        assert_eq!(order[3], 3, "the plain edge keeps its place");
        let starts: Vec<u32> = order
            .iter()
            .filter(|&&i| run.mesh.edges[i].curve.is_some())
            .map(|&i| run.mesh.edges[i].v0.min(run.mesh.edges[i].v1))
            .collect();
        // The last member joins vertex 7 to vertex 0.
        assert_eq!(starts, [0, 1, 2, 3, 4, 5, 6, 0]);
        let last = &run.mesh.edges[*order.last().unwrap()];
        assert_eq!((last.v0.max(last.v1), last.v0.min(last.v1)), (7, 0));
    }

    /// Three quarters of a circle in two members, both stored against
    /// the arc and listed last first: the member of half a turn, whose
    /// ends say the same either way round, comes first.
    #[test]
    fn a_member_of_half_a_turn_sorts_by_its_ends() {
        let (_, mut curve) = circle(2);
        curve.members = 2;
        if let Some(arc) = curve.arc.as_mut() {
            arc.end_rad = 1.5 * std::f64::consts::PI;
        }
        let run = GeometryRun {
            mesh: Mesh {
                vertices: vec![[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]],
                vertex_pids: vec![],
                faces: vec![],
                edges: vec![edge(2, 1, Some(0)), edge(1, 0, Some(0))],
                vertices_in: vec![],
            },
            curves: vec![curve],
            ..Default::default()
        };
        assert_eq!(arc_order(&run), [1, 0]);
    }

    /// A face that is flat only nearly: the plane lies midway between its
    /// vertices, not through the first.
    #[test]
    fn a_plane_lies_midway_between_the_vertices() {
        let m = Mesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0254e-3],
                [0.0, 1.0, 0.0],
            ],
            vertex_pids: vec![],
            faces: vec![],
            edges: vec![],
            vertices_in: vec![],
        };
        let f = MeshFace {
            pid: 0,
            outer: vec![0, 1, 2, 3],
            holes: vec![],
            normal: [0.0, 0.0, 1.0],
            front_material: None,
            back_material: None,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            layer: 0,
            texture: None,
        };
        // The vertices stand 0 and 0.001 inches up the normal.
        let d = crate::archive_build::plane_offset(&f, &m, |x| x / M_PER_INCH);
        assert!((d + 0.0005).abs() < 1e-12, "{d}");
    }

    #[test]
    fn a_camera_is_stored_upright() {
        let cam = |eye: [f64; 3], target: [f64; 3], up: [f64; 3]| crate::settings::Camera {
            twins: Default::default(),
            eye_m: eye,
            target_m: target,
            up,
            perspective: true,
            fov_deg: 35.0,
            parallel_height_m: 1.0,
            two_point_perspective: false,
            description: String::new(),
            undecoded: [1.0, 1000.0],
            aspect_ratio: 0.0,
            scale_2d: 1.0,
            offset_2d: [0.0; 2],
            image_width: 0.0,
        };
        let check = |c: &crate::settings::Camera| {
            let u = crate::archive_build::upright(c);
            let d = [
                c.target_m[0] - c.eye_m[0],
                c.target_m[1] - c.eye_m[1],
                c.target_m[2] - c.eye_m[2],
            ];
            let dot = u[0] * d[0] + u[1] * d[1] + u[2] * d[2];
            let len = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
            assert!(dot.abs() < 1e-9, "{u:?} is not across {d:?}");
            assert!((len - 1.0).abs() < 1e-12, "{u:?} is not a unit vector");
            u
        };
        // Looking down at an angle with the world's up.
        let u = check(&cam([-4.0, -6.0, 3.5], [0.0, 0.0, 0.5], [0.0, 0.0, 1.0]));
        assert!(u[2] > 0.5);
        // Across already, but too long.
        assert_eq!(
            check(&cam([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 2.0])),
            [0.0, 0.0, 1.0]
        );
        // Up along the line of sight, and straight down.
        check(&cam([0.0; 3], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
        check(&cam([0.0, 0.0, 5.0], [0.0; 3], [0.0, 0.0, 1.0]));
        // Upright as it stands: unchanged to the bit.
        let kept = [0.6, 0.0, 0.8];
        assert_eq!(
            crate::archive_build::upright(&cam([0.0; 3], [0.8, 0.0, -0.6], kept)),
            kept
        );
        // No line of sight at all.
        let u = crate::archive_build::upright(&cam([1.0; 3], [1.0; 3], [0.0, 0.0, 3.0]));
        assert_eq!(u, [0.0, 0.0, 1.0]);
    }

    /// A scene's axes byte follows its rendering options (§10.10): the
    /// file's model axes stay 0, a scene showing the axes writes 1, a
    /// scene hiding them 0, and a scene without options of its own
    /// follows the model's.
    #[test]
    fn a_scenes_axes_byte_follows_its_rendering_options() {
        use crate::{RenderingOptions, Scene, SceneProperties};
        let mut m = RawModel {
            rendering: Some(RenderingOptions {
                model_axes: false,
                ..Default::default()
            }),
            ..Default::default()
        };
        let scene = |name: &str, saved: u32, axes: Option<bool>| Scene {
            name: name.into(),
            saved: SceneProperties(saved),
            rendering: axes.map(|model_axes| RenderingOptions {
                model_axes,
                ..Default::default()
            }),
            ..Default::default()
        };
        m.scenes = vec![
            scene(
                "shown",
                SceneProperties::STYLE_AND_FOG | SceneProperties::AXES,
                Some(true),
            ),
            scene(
                "hidden",
                SceneProperties::STYLE_AND_FOG | SceneProperties::AXES,
                Some(false),
            ),
            scene(
                "inherits",
                SceneProperties::STYLE_AND_FOG | SceneProperties::AXES,
                None,
            ),
            scene("no rendering", SceneProperties::AXES, None),
        ];
        let f = from_model_for(&m, Release::R2017).unwrap().file;
        assert_eq!(f.axes.shown, 0, "the model's axes");
        let bytes: Vec<u8> = f
            .scenes
            .iter()
            .map(|p| match &p.obj().unwrap().body {
                Body::Scene(s) => s.axes.shown,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(bytes, [1, 0, 0, 0]);
        m.rendering.as_mut().unwrap().model_axes = true;
        let f = from_model_for(&m, Release::R2017).unwrap().file;
        let bytes: Vec<u8> = f
            .scenes
            .iter()
            .map(|p| match &p.obj().unwrap().body {
                Body::Scene(s) => s.axes.shown,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(bytes, [1, 0, 1, 1]);
    }
}
