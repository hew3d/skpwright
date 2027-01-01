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
use crate::below::{Below, Start};
use crate::ids::{held_pids, Gaps};
use crate::{Capability, Feature, MaterialId, Note, NoteKind, OwnerId, StyleId, Subject};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use crate::budget::Repeats;
use crate::carried::constants::{ConstOwner, Placed, STROKES};
use crate::carried::{DefinitionLayer, OpaqueField, OpaqueValue, Site};
use crate::constants::{self, EntityKind, OwnerKind, StreamField as F};
use crate::entity_order::{Beside, Listed};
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
/// and every setting, and the record both were read from, for one as read of
/// a name and image that several records hold.
type WatermarkKey = (String, String, Vec<u8>, [u64; 9], Option<u32>);

/// The key of `w`, whose image is `bytes`, read from the record at `slot`.
fn watermark_key(w: &crate::Watermark, bytes: &[u8], slot: Option<u32>) -> WatermarkKey {
    (
        w.name.clone(),
        w.source_file.clone(),
        bytes.to_vec(),
        [
            w.position as u64,
            w.tiled as u64,
            w.stretched as u64,
            w.keep_aspect_ratio as u64,
            w.background as u64,
            w.mask as u64,
            w.blend.to_bits(),
            w.scale.to_bits(),
            u64::from(w.time),
        ],
        slot,
    )
}

/// Where a watermark is listed: the saved style, or the file for the current
/// settings, and its place in the list.
type WatermarkPlace = (ConstOwner, u32);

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
/// free, else it takes the next unused one past the model's, or a gap once
/// none is left below `u32::MAX`.
struct Pids<'m> {
    model: &'m RawModel,
    next: u64,
    gaps: Gaps,
    used: HashSet<u32>,
    /// By the id of a watermark record read, the id written for it and the
    /// slots of the records it was written for.
    records: HashMap<u32, (u32, HashSet<u32>)>,
    /// What each id of `u32::MAX` of a carried definition layer is written
    /// with: its own and its color material's.
    last_layer: [Option<u32>; 2],
    max: u32,
    /// An id of `u32::MAX` was written as another.
    replaced_last: bool,
}

impl Pids<'_> {
    fn fresh(&mut self) -> u32 {
        while u32::try_from(self.next).is_ok_and(|n| self.used.contains(&n)) {
            self.next += 1;
        }
        let pid = match u32::try_from(self.next) {
            Ok(next) if next < u32::MAX => next,
            _ => {
                let (model, used) = (self.model, &self.used);
                let taken = |id: u32| used.contains(&id);
                // None only with every id in use, which no model read can be.
                let gap = self.gaps.take(|| held_pids(model), taken);
                gap.unwrap_or_default()
            }
        };
        self.used.insert(pid);
        self.max = self.max.max(pid);
        pid
    }
    /// The model's id when it is nonzero and free, else a fresh one,
    /// reported to the census with `entity`, the entity it belongs to.
    fn keep(&mut self, pid: u32, entity: Option<crate::Owner>) -> u32 {
        // `u32::MAX` is never written: no id can follow it.
        if pid != 0 && pid != u32::MAX && self.used.insert(pid) {
            self.max = self.max.max(pid);
            pid
        } else {
            let fresh = self.fresh();
            self.replaced_last |= pid == u32::MAX;
            crate::census::renumbered(pid, fresh as u64);
            crate::census::replaced(entity, pid, fresh as u64);
            fresh
        }
    }
    /// The id an object that is not an entity claims, when it is free,
    /// else 0, which is what a file holds for one without an id (R2.3).
    /// The one that holds `u32::MAX` gets a fresh one.
    fn keep_object(&mut self, id: Claim) -> u32 {
        let pid = id.kept;
        // The note is owed also where the keeper of the id is not written.
        self.replaced_last |= id.held == u32::MAX;
        if pid == u32::MAX {
            let fresh = self.fresh();
            crate::census::renumbered(pid, fresh as u64);
            fresh
        } else if pid != 0 && self.used.insert(pid) {
            self.max = self.max.max(pid);
            pid
        } else {
            0
        }
    }
    /// [`keep_object`](Self::keep_object) of a watermark record read at
    /// `slot`. Two records can store one id, and both keep it; a second
    /// object made of one record gets none.
    fn keep_record(&mut self, id: Claim, slot: u32) -> u32 {
        if let Some((written, slots)) = self.records.get_mut(&id.kept) {
            return if slots.insert(slot) { *written } else { 0 };
        }
        let pid = self.keep_object(id);
        if pid != 0 {
            self.records.insert(id.kept, (pid, HashSet::from([slot])));
        }
        pid
    }
}

/// The image objects written of the same bytes: the id and the quality of
/// the first of each subtype, and the id of each quality of one. A file can
/// hold any number of them, told apart by which of the records of these bytes
/// each was in the file read.
#[derive(Default)]
struct Written {
    /// By that record and the subtype.
    first: HashMap<(u32, u32), (u32, u32)>,
    /// By those and the quality.
    exact: HashMap<(u32, u32, u32), u32>,
}

impl Written {
    fn find(&self, copy: u32, subtype: u32, quality: Option<u32>) -> Option<(u32, u32)> {
        match quality {
            Some(q) => Some((*self.exact.get(&(copy, subtype, q))?, q)),
            None => self.first.get(&(copy, subtype)).copied(),
        }
    }

    fn add(&mut self, copy: u32, subtype: u32, (id, quality): (u32, u32)) {
        self.first.entry((copy, subtype)).or_insert((id, quality));
        (self.exact.entry((copy, subtype, quality))).or_insert(id);
    }
}

/// The quality of a JPEG (§8.1).
#[derive(Clone, Copy)]
enum Quality<'a> {
    /// The one the material at an index holds, where it holds one.
    Material(usize, Option<u32>),
    /// The one kept for what holds the image, by the kind of its row.
    Of(OwnerKind, &'a [(ConstOwner, u32)]),
}

/// What equal watermarks share: the text and image, the other fields, the
/// time, and the bits of the numbers.
type Alike<'m> = (&'m str, &'m str, Option<&'m [u8]>, [u32; 7], [u64; 2]);

/// The places of the watermarks that are one object, by what they share and
/// the record they were read from.
type Watermarks<'m> = HashMap<(Alike<'m>, Option<u32>), Vec<WatermarkPlace>>;

/// The places of the watermarks a value of their image is kept for.
type KeptImages<'m> = HashMap<u32, HashMap<&'m [u8], Vec<WatermarkPlace>>>;

/// `None` for a watermark that holds a NaN, which equals none.
fn watermark_like(w: &crate::Watermark) -> Option<Alike<'_>> {
    // Every field: a new one has to be told apart here.
    let crate::Watermark {
        name,
        source_file,
        background,
        tiled,
        stretched,
        keep_aspect_ratio,
        position,
        mask,
        blend,
        scale,
        image_bytes,
        time,
    } = w;
    // The two zeros are equal.
    let bits = |x: f64| (!x.is_nan()).then(|| if x == 0.0 { 0 } else { x.to_bits() });
    let fields = [
        *position,
        u32::from(*tiled),
        u32::from(*stretched),
        u32::from(*keep_aspect_ratio),
        u32::from(*background),
        u32::from(*mask),
        *time,
    ];
    let numbers = [bits(*blend)?, bits(*scale)?];
    Some((name, source_file, image_bytes.as_deref(), fields, numbers))
}

struct Builder<'m> {
    model: &'m RawModel,
    /// What the write has made by repeating shared values.
    repeats: &'m Repeats,
    /// The style items a note has named, by the name of the style.
    listed_items: HashMap<String, HashSet<u32>>,
    /// The first run of each definition (`runs_by_def`).
    run_of_def: HashMap<usize, usize>,
    /// The model's own.
    root_run: Option<usize>,
    /// The release the file is written as.
    release: Release,
    next_id: u32,
    pids: Pids<'m>,
    claims: Claims<'m>,
    seed: u64,
    notes: Vec<Note>,
    /// The note of a model holding `u32::MAX`, given once the id is written
    /// as another; `None` for a release that stores no ids.
    renumbered: Option<Note>,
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
    /// Texture pins past the four a side of a placement holds.
    lost_pins: usize,
    /// Objects by persistent id, for scenes; the model's own entity wins
    /// over one inside a definition.
    obj_of_pid: HashMap<u32, u32>,
    /// Objects by persistent id per run of the model, for anchors: a
    /// stream-container file can reuse an id across definitions, so an anchor is
    /// resolved in the run that holds it.
    runs: Vec<RunTable>,
    /// The runs that hold each persistent id among `runs`' entities and
    /// vertices.
    holders: HashMap<u32, Vec<usize>>,
    /// The first placement of each persistent id of a run, by the ref of
    /// the definition placed; a run's table is made when a path first
    /// goes through it.
    placements: HashMap<usize, HashMap<u32, u32>>,
    /// The runs by what they place, made when an anchor is first looked for
    /// below one.
    below: Option<Below>,
    /// The annotations of each definition index.
    beside: Rc<Beside>,
    /// The first page extras of each scene, made at the first scene.
    pages: Option<HashMap<usize, &'m crate::features::PageExtras>>,
    /// The scenes that do not save the environment, made at the first scene
    /// of a release whose word says so.
    unsaved: Option<HashSet<usize>>,
    /// The watermarks of the styles and the current settings, those that are
    /// one object together, made at the first one looked for.
    watermarks: Option<Watermarks<'m>>,
    /// The places of the watermarks a value of their image is kept for, by
    /// which of the records of its bytes the image is, then by the bytes;
    /// made at the first image none of whose own places has one.
    kept_images: Option<KeptImages<'m>>,
    /// The names and images of the watermarks the file read held several
    /// records of.
    several_records: HashSet<crate::carried::Print>,
    /// Images already written that may be shared, by content.
    dib_of_image: HashMap<Vec<u8>, Written>,
    /// The images written as JPEGs for want of a known format, and whether
    /// the last one asked for is such.
    unknown_images: usize,
    guessed: bool,
    /// The id of each material, by index, once written.
    material_ids: Vec<u32>,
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
    /// The key of each face by run ([`crate::carried::FaceKeys`]), empty
    /// where no value of a face was read.
    face_keys: Vec<Vec<u64>>,
    /// By run, the place of the active section plane whose id is 0.
    active_sections: BTreeMap<usize, usize>,
    /// The undecoded fields of entities the write used.
    opaque_used: HashSet<(OpaqueField, u64, u32)>,
    /// The uses read for the loops, and the faces, by run and place, the
    /// write gave theirs.
    loops: crate::carried::loop_uses::LoopsNow,
    loops_used: HashSet<(usize, usize)>,
    /// How many faces are left out for a loop that does not close.
    left_out: usize,
    /// By run, the edges without vertices to write in its entity list, by
    /// their places in it.
    endless: BTreeMap<usize, Vec<crate::carried::EndlessAt>>,
    /// By run, the edges to leave out of its entity list.
    unlisted: BTreeMap<usize, crate::carried::UnlistedAt>,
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
pub(crate) fn inch_v(m: f64) -> f64 {
    unread(m, m / M_PER_INCH, |x| x * M_PER_INCH)
}

/// Inches of a length the reader divides by [`INCH`]: every other
/// length.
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

// bound: a cast from a float saturates and takes NaN to 0, which is meant.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn float_u32(x: f64) -> u32 {
    x as u32
}

/// One rendering value as the bytes of a field of `kind`.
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
fn ro_bytes(kind: RoKind, v: RoValue) -> Vec<u8> {
    let n = match v {
        RoValue::Bool(b) => u32::from(b),
        RoValue::U32(x) => x,
        RoValue::Rgba(c) => u32::from_le_bytes(c),
        RoValue::F64(f) => float_u32(f),
        RoValue::F32(f) => float_u32(f64::from(f)),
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
                put(&mut fields, off, &ro_bytes(f.kind, ro.stored(f.name, v)));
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
                if k.is_empty() || crate::arrays_deeper_than(v, 8) {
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
pub(crate) fn definition_order(model: &RawModel) -> Result<Vec<usize>, Error> {
    definition_order_with(model, |_| Vec::new())
}

/// [`definition_order`], each definition after those `listed` gives for its
/// index too.
fn definition_order_with(
    model: &RawModel,
    listed: impl Fn(usize) -> Vec<usize>,
) -> Result<Vec<usize>, Error> {
    let n = model.definitions.len();
    let index_of_ref = |defref: u32| -> Option<usize> {
        model
            .definition_links
            .binary_search_by_key(&defref, |l| l.0)
            .ok()
            .and_then(|i| model.definition_links.get(i))
            .map(|l| l.1)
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
                if let Some(needed) = needs.get_mut(i).filter(|_| j != i) {
                    needed.push(j);
                }
            }
        }
    }
    // The placements in the wrapper of a procedure's result count too.
    for p in &model.features.procedures {
        for r in &p.results {
            if p.definition < n && r.definition < n && r.definition != p.definition {
                if let Some(needed) = needs.get_mut(p.definition) {
                    needed.push(r.definition);
                }
            }
        }
    }
    for (i, needs) in needs.iter_mut().enumerate() {
        needs.extend(listed(i).into_iter().filter(|&j| j != i && j < n));
    }
    // Depth-first, iteratively: a definition is placed after all it needs.
    let mut state = vec![0u8; n]; // 0 new, 1 open, 2 done
    let mut order = Vec::with_capacity(n);
    for root in 0..n {
        if state.get(root) != Some(&0) {
            continue;
        }
        let mut stack = vec![(root, 0usize)];
        if let Some(s) = state.get_mut(root) {
            *s = 1;
        }
        while let Some((i, k)) = stack.pop() {
            if let Some(&j) = needs.get(i).and_then(|needed| needed.get(k)) {
                stack.push((i, k.saturating_add(1)));
                match state.get_mut(j) {
                    Some(s @ 0) => {
                        *s = 1;
                        stack.push((j, 0));
                    }
                    Some(1) => {
                        return Err(Error::invalid_model(format!(
                            "model cannot be written: definitions {:?} and {:?} place each other",
                            model.definitions.get(i).map_or("", |d| d.name.as_str()),
                            model.definitions.get(j).map_or("", |d| d.name.as_str())
                        )))
                    }
                    _ => {}
                }
            } else {
                if let Some(s) = state.get_mut(i) {
                    *s = 2;
                }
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
pub(crate) fn curve_members(run: &GeometryRun) -> Vec<u32> {
    let mut members = vec![0u32; run.curves.len()];
    for e in &run.mesh.edges {
        if let Some(n) = e.curve.and_then(|c| members.get_mut(c as usize)) {
            *n = n.saturating_add(1);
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
pub(crate) fn scene_axes_shown(model: &RawModel, s: &Scene, settings: bool) -> bool {
    (settings.then_some(s.rendering.as_ref()).flatten())
        .or(model.rendering.as_ref())
        .is_none_or(|r| r.model_axes)
}

/// The word that ends a file from 2018.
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
pub(crate) fn tail_count(model: &RawModel) -> u32 {
    model.geometry.iter().fold(1, |count, r| {
        count.saturating_add(u32::try_from(r.sections.len()).unwrap_or(u32::MAX))
    })
}

/// The materials of placed images, by index: an image's own material,
/// marked in both containers (§8.1, §16.6).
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
pub(crate) fn image_materials(model: &RawModel) -> HashSet<usize> {
    let runs = runs_by_def(model);
    let mut material_of = HashMap::new();
    for &(slot, index) in &model.material_links {
        material_of.entry(slot).or_insert(index);
    }
    model
        .definitions
        .iter()
        .filter(|d| d.kind == DefinitionKind::Image)
        .filter_map(|d| run_of(model, &runs, d.map_index))
        .flat_map(|r| r.mesh.faces.iter())
        .filter_map(|f| f.front_material)
        .filter_map(|slot| material_of.get(&slot).copied())
        .collect()
}

/// The place of `item` in `list`, which it is an element of or not.
fn place_of<T>(list: &[T], item: &T) -> Option<usize> {
    let bytes = (std::ptr::from_ref(item) as usize).wrapping_sub(list.as_ptr() as usize);
    let at = bytes.checked_div(std::mem::size_of::<T>())?;
    list.get(at).filter(|x| std::ptr::eq(*x, item)).map(|_| at)
}

/// The value of the first pair of `list` under each key.
pub(crate) fn first_of<V: Copy>(list: &[(usize, V)]) -> HashMap<usize, V> {
    let mut first = HashMap::new();
    for &(key, value) in list {
        first.entry(key).or_insert(value);
    }
    first
}

/// The first run of each definition, by map index.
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
fn runs_by_def(model: &RawModel) -> HashMap<usize, usize> {
    let mut runs = HashMap::new();
    for (i, r) in model.geometry.iter().enumerate() {
        if let Some(d) = r.def_index {
            runs.entry(d).or_insert(i);
        }
    }
    runs
}

/// The first run of the definition the ref `defref` names, `runs` being
/// `runs_by_def`.
fn run_of_ref(model: &RawModel, runs: &HashMap<usize, usize>, defref: u32) -> Option<usize> {
    let links = &model.definition_links;
    let i = links.binary_search_by_key(&defref, |l| l.0).ok()?;
    let map_index = model.definitions[model.definition_links[i].1].map_index?;
    runs.get(&map_index).copied()
}

/// The first run of the definition with `map_index`, from `runs_by_def`.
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
fn run_of<'m>(
    model: &'m RawModel,
    runs: &HashMap<usize, usize>,
    map_index: Option<usize>,
) -> Option<&'m GeometryRun> {
    runs.get(&map_index?).and_then(|&i| model.geometry.get(i))
}

/// Whether a ring of vertices bounds no area, as `Model::validate` finds a
/// face without area, or has a point that is not finite: no direction can
/// be told for it.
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
pub(crate) fn bounds_no_area(ring: &[u32], vertices: &[[f64; 3]]) -> bool {
    let points: Option<Vec<[f64; 3]>> = (ring.iter())
        .map(|&v| vertices.get(v as usize).copied())
        .collect();
    // A ring naming no vertex bounds nothing.
    let Some(points) = points else {
        return true;
    };
    let n = crate::edit_mesh::newell(&points);
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    !(length > crate::edit_mesh::NO_AREA && length.is_finite())
}

/// The first edge between each two vertices, the lower one first.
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
pub(crate) fn edges_by_ends(edges: &[crate::MeshEdge]) -> HashMap<(u32, u32), usize> {
    let mut out = HashMap::with_capacity(edges.len());
    for (i, e) in edges.iter().enumerate() {
        out.entry((e.v0.min(e.v1), e.v0.max(e.v1))).or_insert(i);
    }
    out
}

/// The ring `ring` in the order a file holds it: that of the loop `k` of a
/// face, 0 the outer one, with the normal `n`. A ring wound against the
/// normal is turned ([`wound_against`](crate::archive_build::wound_against)).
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
pub(crate) fn stored_ring(ring: &[u32], k: usize, vertices: &[[f64; 3]], n: [f64; 3]) -> Vec<u32> {
    let mut ring = ring.to_vec();
    if crate::archive_build::wound_against(&ring, k != 0, n, vertices) {
        ring.reverse();
    }
    ring
}

/// The uses of the loop `ring`, in the order a file holds it: the place of
/// each one's edge, the first between its two vertices, and the direction
/// byte, 0 along the edge and 1 against it.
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
    (ring.iter().zip(ring.iter().cycle().skip(1)))
        .filter_map(|(&a, &b)| {
            // `validate` has checked that the edge exists.
            let &e = by_ends.get(&(a.min(b), a.max(b)))?;
            let against = edges.get(e)?.v0 != a;
            Some((u32::try_from(e).ok()?, u8::from(against)))
        })
        .collect()
}

/// The Newell normal of a ring of vertices.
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
pub(crate) fn newell(ring: &[u32], vertices: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0f64; 3];
    let point = |v: u32| vertices.get(v as usize);
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let (Some(a), Some(b)) = (point(a), point(b)) else {
            continue;
        };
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

/// Take the edges at `places` of a run out of its entity list `items` and
/// store each in the first face use that names it. Nothing changes, and the
/// answer is false, unless a face uses each of them. `edge_ids` is the
/// object id of each edge.
fn store_in_uses(items: &mut Vec<(Listed, Ptr)>, places: &[usize], edge_ids: &[u32]) -> bool {
    fn each_use(p: &mut Ptr, f: &mut dyn FnMut(&mut Ptr)) {
        let Ptr::New(o) = p else { return };
        match &mut o.body {
            Body::Face(face) => face.loops.iter_mut().for_each(|l| each_use(l, f)),
            Body::Loop(l) => l.uses.iter_mut().for_each(|u| each_use(u, f)),
            Body::EdgeUse(u) => f(&mut u.edge),
            _ => {}
        }
    }
    let mut out: HashSet<u32> = (places.iter())
        .filter_map(|&k| edge_ids.get(k).copied())
        .collect();
    let mut unused = out.clone();
    for (_, p) in items.iter_mut() {
        each_use(p, &mut |edge| {
            if let Some(id) = edge.id() {
                unused.remove(&id);
            }
        });
    }
    if !unused.is_empty() {
        return false;
    }
    let mut edges: HashMap<u32, Ptr> = HashMap::new();
    let held = std::mem::take(items);
    for (l, p) in held {
        match p.id().filter(|id| out.remove(id)) {
            Some(id) => {
                edges.insert(id, p);
            }
            None => items.push((l, p)),
        }
    }
    for (_, p) in items.iter_mut() {
        each_use(p, &mut |edge| {
            if let Some(stored) = edge.id().and_then(|id| edges.remove(&id)) {
                *edge = stored;
            }
        });
    }
    true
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
pub(crate) fn convex(ring: &[u32], vertices: &[[f64; 3]], normal: [f64; 3]) -> bool {
    let mut sign = 0.0f64;
    let second = ring.iter().cycle().skip(1);
    let third = ring.iter().cycle().skip(2);
    for ((&i, &j), &k) in ring.iter().zip(second).zip(third) {
        let at = |v: u32| vertices.get(v as usize).copied();
        // A ring naming no vertex is not convex.
        let (Some(a), Some(b), Some(c)) = (at(i), at(j), at(k)) else {
            return false;
        };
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
    ring.len() >= 3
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
    /// `more` (the texture placements of a face or an edge); null when there
    /// is nothing.
    fn container(&mut self, owner: crate::Owner, more: Vec<Ptr>) -> Ptr {
        let dicts = self.dicts.get(&owner).cloned().unwrap_or_default();
        // An owner read with a container that holds nothing keeps it at
        // releases 4 to 6, which wrote it (§10.5). That of a 2021+ file is
        // a record of that container.
        let empty = dicts.is_empty() && more.is_empty();
        let kept = empty
            && (crate::Release::R4..=crate::Release::R6).contains(&self.release)
            && self.model.container == crate::Container::Stream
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
        if let Some((r, t)) = run.and_then(|r| Some((r, self.runs.get_mut(r)?))) {
            t.entities.entry(pid).or_insert_with(|| {
                self.holders.entry(pid).or_default().push(r);
                id
            });
        }
    }

    /// The object an anchor of an annotation in run `owner` names, and
    /// the instances leading to it from that run: through the placements
    /// `through` names (persistent ids, from that run down) when it names
    /// any, else the run itself first, then the definitions it places,
    /// depth first.
    fn locate(
        &mut self,
        owner: Option<usize>,
        pid: u32,
        vertex: bool,
        through: &[u32],
    ) -> Option<(u32, Vec<u32>)> {
        let model = self.model;
        // A definition placed more than once holds the entity once per
        // placement; the path tells which of them the anchor is on. A
        // path the file left short (a step it does not resolve) is
        // followed as far as it goes, and the search continues below
        // the placement it reached rather than from the owner.
        let r = owner?;
        let mut path = Vec::with_capacity(through.len());
        let mut at = r;
        for &step in through {
            let Some(defref) = self.placed_by(at, step) else {
                break;
            };
            let Some(&inst) = self.runs.get(at).and_then(|t| t.instances.get(&step)) else {
                break;
            };
            let Some(child) = self.run_of_ref(defref) else {
                break;
            };
            path.push(inst);
            at = child;
        }
        let find = |runs: &[RunTable], r: usize| -> Option<u32> {
            let t = runs.get(r)?;
            let (first, second) = if vertex {
                (&t.vertices, &t.entities)
            } else {
                (&t.entities, &t.vertices)
            };
            first.get(&pid).or_else(|| second.get(&pid)).copied()
        };
        if let Some(id) = find(&self.runs, at) {
            return Some((id, path));
        }
        // Then the definitions placed below, depth first, from the run
        // reached and then from the owner.
        let holders = self.holders.get(&pid)?;
        for (from, mut path) in [(at, path), (r, Vec::new())] {
            if let Some(id) = find(&self.runs, from) {
                return Some((id, path));
            }
            let start = Start {
                run: from,
                depth: 0,
                own: false,
            };
            let below = self.below.get_or_insert_with(|| {
                Below::new(model, |d| run_of_ref(model, &self.run_of_def, d))
            });
            if let Some((run, more)) = below.find(start, pid, holders) {
                let id = find(&self.runs, run)?;
                for (run, step) in more {
                    path.push(*self.runs.get(run)?.instances.get(&step)?);
                }
                return Some((id, path));
            }
        }
        None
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

    /// The record of the camera `c` of `site`, with the up vector the site
    /// `held` read while that camera is as read.
    fn camera_record(&mut self, c: &crate::settings::Camera, held: Site, site: Site) -> Camera17 {
        let mut out = camera(c);
        if self.carried.holds_up(held) {
            for (k, v) in c.up.iter().enumerate() {
                put(&mut out.body, 48 + k * 8, &v.to_le_bytes());
            }
        }
        self.camera_of(out, site)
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
        let parts = self.display_release().rendering_parts();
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

    /// The six bytes of the drawing base of the space of `owner`. The lock
    /// is not written to a release that does not store it.
    fn space_base(&mut self, kind: OwnerKind, owner: ConstOwner, space: &mut Space) {
        let field = F::SpaceDrawbase;
        let Some(held) = self.kept_constant(field, kind, &[(owner, 0)], Some(6)) else {
            return;
        };
        let base = &mut space.drawbase;
        let fields = [
            &mut base.hidden,
            &mut base.casts_shadows,
            &mut base.receives_shadows,
            &mut base.soft,
            &mut base.smooth,
            &mut base.locked,
        ];
        for (out, byte) in fields.into_iter().zip(&held) {
            *out = *byte;
        }
        if held[5] != 0 && !self.release.drawbase_has_locked() {
            let held = self.carried.stream_constant(field, kind, owner, 0);
            if let Some(key) = held.map(|(key, _)| key) {
                self.placed.remove(&key);
            }
        }
    }

    /// The material the drawing base of the space of the definition at
    /// `index` names, while the definition is as read and the model holds
    /// the material; else null, and counted.
    fn space_material(&mut self, index: usize) -> Ptr {
        let field = OpaqueField::SpaceMaterial;
        let held = match self.carried.opaque(field, index) {
            Some(OpaqueValue::Material(held)) => *held,
            Some(_) => None,
            None if self.carried.opaque_dropped(field, index).is_some() => None,
            None => return Ptr::Null,
        };
        match held.and_then(|k| self.material_ids.get(k)) {
            Some(&id) => Ptr::Ref(id),
            None => {
                self.opaque_replaced += 1;
                Ptr::Null
            }
        }
    }

    /// The definitions the space of the definition at `index` lists, while
    /// that definition is as read. One the model no longer holds, or that is
    /// written after its lister, is left out and counted.
    fn space_definitions(&mut self, index: usize) -> Vec<Ptr> {
        let field = OpaqueField::SpaceDefinitions;
        let listed = match self.carried.opaque(field, index) {
            Some(OpaqueValue::Definitions(listed)) => listed.as_slice(),
            _ => {
                let dropped = self.carried.opaque_dropped(field, index).is_some();
                self.opaque_replaced += usize::from(dropped);
                return Vec::new();
            }
        };
        let held = |i: &Option<usize>| self.def_ids.get((*i)?).copied().flatten();
        let out: Vec<Ptr> = listed.iter().filter_map(held).map(Ptr::Ref).collect();
        self.opaque_replaced += usize::from(out.len() < listed.len());
        out
    }

    /// An image object, one for each distinct content, subtype and quality:
    /// a material's texture, which materials share (§8.1), or a watermark's
    /// image, which `owners` name. A JPEG of a material for which no quality
    /// is known is the first written of its bytes. `copy` tells records of
    /// the same bytes in the file read apart ([`ImageCopies`]).
    ///
    /// [`ImageCopies`]: crate::carried::ImageCopies
    fn dib(&mut self, bytes: &[u8], quality: Quality<'_>, copy: u32) -> Ptr {
        let subtype = self.subtype(bytes, quality);
        let wanted = self.quality(subtype, quality);
        let held = self.dib_of_image.get(bytes);
        if let Some((id, held)) = held.and_then(|w| w.find(copy, subtype, wanted)) {
            if let Quality::Material(index, None) = quality {
                self.shared_quality_placed(index, held);
            }
            return Ptr::Ref(id);
        }
        let id = self.id();
        let new = self.new_dib(id, bytes, subtype, wanted);
        if let Ptr::New(o) = &new {
            if let Body::Dib(d) = &o.body {
                let (subtype, quality) = (d.subtype, d.quality);
                let all = self.dib_of_image.entry(bytes.to_vec()).or_default();
                all.add(copy, subtype, (id, quality));
            }
        }
        new
    }

    /// The quality read for the image of the material at `index`, which may
    /// no longer be as read, is in the file where it is the one `written`, or
    /// where the release has no place for any: a note says that of them all.
    fn shared_quality_placed(&mut self, index: usize, written: u32) {
        let held = self.model.carried.shared_quality(index);
        let has_place = self.release.dib_has_quality();
        let same = held.filter(|&(_, q)| q == written || !has_place);
        self.placed.extend(same.map(|(key, _)| key));
    }

    /// The subtype of an image: the one kept for what holds it, else the one
    /// its first bytes tell, else that of a JPEG.
    fn subtype(&mut self, bytes: &[u8], of: Quality<'_>) -> u32 {
        let material;
        let (kind, owners) = match of {
            Quality::Material(index, _) => {
                material = [(ConstOwner::Material(index), 0)];
                (OwnerKind::Material, &material[..])
            }
            Quality::Of(kind, owners) => (kind, owners),
        };
        let held = self.kept_constant(F::DibSubtype, kind, owners, Some(4));
        let kept = held.and_then(|v| Some(u32::from_le_bytes(v.try_into().ok()?)));
        let known = kept.or_else(|| Some(crate::archive_xml::known_image_format(bytes)?.0));
        self.guessed = known.is_none();
        known.unwrap_or(1)
    }

    /// The quality of an image of `subtype`, 0 where the file has no place
    /// for one; `None` for a material that knows none.
    fn quality(&mut self, subtype: u32, quality: Quality<'_>) -> Option<u32> {
        if subtype != 1 || !self.release.dib_has_quality() {
            if let Quality::Material(index, _) = quality {
                self.shared_quality_placed(index, 0);
            }
            return Some(0);
        }
        match quality {
            Quality::Material(_, Some(q)) => Some(q),
            Quality::Material(index, None) => {
                let owner = [(ConstOwner::Material(index), 0)];
                let field = F::DibQualityMaterial;
                let held = self.kept_constant(field, OwnerKind::Material, &owner, Some(4))?;
                Some(u32::from_le_bytes(held.try_into().ok()?))
            }
            Quality::Of(kind, owners) => Some(self.constant_u32(F::DibQuality, kind, owners)),
        }
    }

    /// An image object of its own, shared with nothing: a preview, a
    /// stroke or a photo. SketchUp frees such an image with its owner,
    /// and one owned twice is freed twice.
    fn dib_alone(&mut self, bytes: &[u8], kind: OwnerKind, owner: ConstOwner, place: u32) -> Ptr {
        let id = self.id();
        let owner = [(owner, place)];
        let quality = Quality::Of(kind, &owner);
        let subtype = self.subtype(bytes, quality);
        let quality = self.quality(subtype, quality);
        self.new_dib(id, bytes, subtype, quality)
    }

    /// A new image object; the usual quality where there is none.
    fn new_dib(&mut self, id: u32, bytes: &[u8], subtype: u32, quality: Option<u32>) -> Ptr {
        self.unknown_images += usize::from(self.guessed);
        let quality = quality.unwrap_or_else(|| {
            u32::from_le_bytes(constants::stream_bytes(F::DibQuality, self.release))
        });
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
        let mut copies = self.model.carried.material_image_copies();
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
                            let of = Quality::Material(index, *jpeg_quality);
                            // Before release 6 the image is held in the
                            // texture, without a quality (§14).
                            let (image, embedded) = if self.release.texture_image_object() {
                                {
                                    let copy = copies.next_of(name, bytes);
                                    (self.dib(bytes, of, copy), None)
                                }
                            } else {
                                let subtype = self.subtype(bytes, of);
                                self.shared_quality_placed(index, 0);
                                self.unknown_images += usize::from(self.guessed);
                                let dib = Dib {
                                    subtype,
                                    data: Blob(bytes.to_vec()),
                                    quality: 0,
                                };
                                (Ptr::Null, Some(dib))
                            };
                            let c = self
                                .kept_constant(
                                    F::TextureC,
                                    OwnerKind::Material,
                                    &[(owner, 0)],
                                    Some(1),
                                )
                                .map_or(image_materials.contains(&index) as u8, |v| v[0]);
                            m.texture = Some(Texture17 {
                                attrs: Ptr::Null,
                                b: self.constant_u8(F::TextureB, OwnerKind::Material, owner),
                                image,
                                embedded,
                                size_in: [size.0, size.1],
                                file_name: S16::new(texture.as_deref().unwrap_or("")),
                                avg_color: avg,
                                c,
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
        self.material_ids = ids;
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
            if let Some(held) = self.kept_constant(F::LayerInternal, kind, &owners, None) {
                out.internal = S16::new(&String::from_utf8_lossy(&held));
            }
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
            let now = style_items(self.release, Some(index), s, &s.settings, None);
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
        let mut now = style_items(self.release, index, s, settings, None);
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
        let behaviors = first_of(&model.features.layer_page_behavior);
        let line_styles = first_of(&model.features.layer_line_styles);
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
                if let Some(&v) = behaviors.get(&index) {
                    body.tail = v;
                }
            }
            if self.release.layer_has_style() {
                if let Some(&s) = line_styles.get(&index) {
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

    /// The texture placements of the face or the edge at `at` of the list
    /// `owner`, children of its attribute container (§9), in order.
    fn placements(
        &mut self,
        held: &[crate::FaceTexture],
        owner: ConstOwner,
        at: usize,
    ) -> Vec<Ptr> {
        // A release without attributes leaves the placements out whole.
        if self.release.has_attributes() {
            let sides = held.iter().flat_map(|t| [&t.front_pins, &t.back_pins]);
            self.lost_pins += sides
                .map(|pins| pins.len().saturating_sub(crate::stream_file::SIDE_PINS))
                .sum::<usize>();
        }
        (held.iter().enumerate())
            .map(|(nth, t)| self.face_texture(t, (nth == 0).then_some((owner, at as u32))))
            .collect()
    }

    /// One texture placement; the reader keeps the constant of a holder's
    /// first alone, which `kept` names.
    fn face_texture(&mut self, t: &crate::FaceTexture, kept: Option<(ConstOwner, u32)>) -> Ptr {
        let mut k = [0.0f64; 24];
        k[..9].copy_from_slice(&t.front);
        k[9..12].copy_from_slice(&t.front_extra);
        k[12..21].copy_from_slice(&t.back);
        k[21..].copy_from_slice(&t.back_extra);
        let pins = |held: &[[f64; 4]]| {
            let most = held.iter().take(crate::stream_file::SIDE_PINS);
            most.copied().collect()
        };
        let ftc = Ftc17 {
            pre: Pre::default(),
            zero: self.constant_u32(
                F::FtcZero,
                OwnerKind::Entities(EntityKind::Face),
                kept.as_slice(),
            ),
            k,
            front_pins: pins(&t.front_pins),
            back_pins: pins(&t.back_pins),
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
            // An anchor that names no entity keeps its path.
            None if a.entity.is_none() => (None, self.walk_path(owner, &a.path)),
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

    /// The object ids of the instances an anchor's path `through` names,
    /// followed from the run `owner`; a path that resolves from the root
    /// alone is cut to what lies below `owner`, as
    /// `archive_build::locate` does. A step that does not resolve ends it.
    fn walk_path(&mut self, owner: Option<usize>, through: &[u32]) -> Vec<u32> {
        let mut steps = self.steps_of(owner, through);
        if steps.len() < through.len() {
            let from_root = self.steps_of(self.root_run, through);
            if from_root.len() == through.len() {
                if let Some(k) = from_root.iter().rposition(|s| Some(s.1) == owner) {
                    steps = from_root[k + 1..].to_vec();
                }
            }
        }
        steps.into_iter().map(|s| s.0).collect()
    }

    /// The steps of `through` that resolve from the run `from` on: the object
    /// id of each instance and the run of what it places.
    fn steps_of(&mut self, from: Option<usize>, through: &[u32]) -> Vec<(u32, usize)> {
        let mut steps = Vec::with_capacity(through.len());
        let Some(mut at) = from else {
            return steps;
        };
        for &step in through {
            let id = self.runs.get(at).and_then(|t| t.instances.get(&step));
            let Some(&id) = id else { break };
            let child = self.placed_by(at, step).and_then(|d| self.run_of_ref(d));
            let Some(child) = child else { break };
            steps.push((id, child));
            at = child;
        }
        steps
    }

    /// The ref of the definition that the first placement with the id `step`
    /// of the run `at` places.
    fn placed_by(&mut self, at: usize, step: u32) -> Option<u32> {
        let model = self.model;
        let run = model.geometry.get(at)?;
        let placed = self.placements.entry(at).or_insert_with(|| {
            let mut first = HashMap::new();
            for p in &run.placed {
                first.entry(p.pid).or_insert(p.defref);
            }
            first
        });
        placed.get(&step).copied()
    }

    /// The first run of the definition the ref `defref` names.
    fn run_of_ref(&self, defref: u32) -> Option<usize> {
        run_of_ref(self.model, &self.run_of_def, defref)
    }

    /// The inventory of the early build of release 7 (§14), written back
    /// with its shorter display blocks while the view's display settings are
    /// as read.
    fn early_map(&self) -> Option<&[(String, u32)]> {
        let own = self.release == Release::R7 && self.model.release() == Some(Release::R7);
        self.carried.early_map().filter(|_| own)
    }

    /// The release whose display block the file holds.
    fn display_release(&self) -> Release {
        match self.early_map() {
            Some(_) => Release::R6,
            None => self.release,
        }
    }

    /// Note what is left out of the entity list of the definition
    /// `container`, `None` for the model's own. A list that many definitions
    /// share is written for each, with its notes. Past the limit there are
    /// no more, and the caller finds it passed.
    fn left_out(
        &mut self,
        container: Option<usize>,
        kind: NoteKind,
        message: impl FnOnce() -> String,
    ) {
        left_out_note(&mut self.notes, self.repeats, container, kind, message);
    }

    /// A run's relationships (§7.1), naming entities the run's list
    /// already holds; one whose entity the run lacks is left out.
    fn relationships(&mut self, run: &GeometryRun, container: Option<usize>) -> Vec<Ptr> {
        let ri = place_of(&self.model.geometry, run);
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
                _ => self.left_out(container, NoteKind::DanglingRelationship, || format!(
                    "a relationship names entities {a} and {b}, which its list does not hold, and is left out"
                )),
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
        let ri = place_of(&model.geometry, run);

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
                    p[10] = self.model.carried.arcs().stored_end(c.pid, a);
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
        let edge_of_ends = edges_by_ends(&m.edges);
        edge_ids.extend(m.edges.iter().map(|_| self.id()));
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
                    if let Some((r, t)) = ri.and_then(|r| Some((r, b.runs.get_mut(r)?))) {
                        t.vertices.entry(model_pid).or_insert_with(|| {
                            b.holders.entry(model_pid).or_default().push(r);
                            id
                        });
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
            // A run built for a definition without one holds no edge.
            let attrs = match ri.map(|r| crate::Owner::Edge(r, i)) {
                Some(owner) => {
                    let held = self.model.edge_textures.get(&owner);
                    let held = held.map_or(&[][..], Vec::as_slice);
                    let ftc = self.placements(held, owner_of(EntityKind::Edge), i);
                    self.container(owner, ftc)
                }
                None => Ptr::Null,
            };
            keys.push(Listed::Edge(i));
            out.push(Ptr::new(
                id,
                Body::Edge(Box::new(Edge17 {
                    pre: Pre { attrs, pid },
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
            let ftc = self.placements(&f.textures, owner_of(EntityKind::Face), fi);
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
            let key = (ri.and_then(|r| self.face_keys.get(r)?.get(fi))).copied();
            let plane = key
                .and_then(|key| self.model.carried.planes().get(key))
                .unwrap_or_else(|| {
                    let d = crate::archive_build::plane_offset(f, m, inch_v);
                    [n[0], n[1], n[2], d]
                });
            let place = ri.map(|r| (r, fi));
            self.loops_used
                .extend(place.filter(|&p| self.loops.is_whole(p)));
            let mut loops = Vec::with_capacity(1 + f.holes.len());
            for (k, ring) in std::iter::once(&f.outer).chain(&f.holes).enumerate() {
                let ring = stored_ring(ring, k, &m.vertices, n);
                let loop_id = self.id();
                let uses = ri
                    .and_then(|r| Some(self.loops.uses((r, fi), k)?.to_vec()))
                    .unwrap_or_else(|| derived_uses(&ring, &m.edges, &edge_of_ends))
                    .into_iter()
                    .map(|(edge, dir)| {
                        Ptr::new(
                            self.id(),
                            Body::EdgeUse(EdgeUse17 {
                                pre: Pre::default(),
                                edge: Ptr::Ref(edge_ids[edge as usize]),
                                dir,
                                parent: Ptr::Ref(loop_id),
                            }),
                        )
                    })
                    .collect();
                let ours = crate::stream_defaults::loop_convex(&ring, &m.vertices, n);
                let convex = key
                    .and_then(|key| self.opaque_entity(OpaqueField::LoopConvex, key, k as u32))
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
                self.left_out(container, NoteKind::InstanceWithoutDefinition, || {
                    format!(
                    "instance {model_pid} places a definition that is not written and is left out"
                )
                });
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
        let beside = Rc::clone(&self.beside);
        let listed = is_root || run.def_index.is_some();
        let here = |of: fn(&Beside, Option<usize>) -> &[usize]| -> &[usize] {
            if listed {
                of(&beside, run.def_index)
            } else {
                &[]
            }
        };
        for (at, &gi) in here(Beside::guides).iter().enumerate() {
            let g = &model.guides[gi];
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
        let unnamed = ri.and_then(|r| self.active_sections.get(&r)).copied();
        for (k, s) in run.sections.iter().enumerate() {
            let id = self.id();
            let pid = self
                .pids
                .keep(s.pid, ri.map(|r| crate::Owner::SectionPlane(r, k)));
            self.note_pid(s.pid, id, is_root, ri);
            if (s.pid != 0 && run.active_section == Some(s.pid)) || unnamed == Some(k) {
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
        for (at, &xi) in here(Beside::texts).iter().enumerate() {
            let x = &model.texts[xi];
            let Some(anchor) = self.anchor(&x.anchor, ri, (owner_of(EntityKind::Text), at)) else {
                self.left_out(container, NoteKind::DanglingTextAnchor, || {
                    format!(
                        "text {:?} is anchored to an entity the file does not hold and is left out",
                        x.content
                    )
                });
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
            let hidden = self.kept_constant(F::TextTailHidden, kind, &owner, Some(1));
            let hidden = hidden.map_or(x.leader_hidden as u8, |v| v[0]);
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
                    tail: [t[0], hidden, t[1], t[2], t[3]],
                })),
            ));
        }
        for (at, &di) in here(Beside::dimensions).iter().enumerate() {
            let d = &model.dimensions[di];
            // Its anchors are two of the list's.
            let list = owner_of(EntityKind::Dimension);
            let (Some(start), Some(end)) = (
                self.anchor(&d.start, ri, (list, 2 * at)),
                self.anchor(&d.end, ri, (list, 2 * at + 1)),
            ) else {
                self.left_out(container, NoteKind::DanglingDimensionAnchor, || {
                    format!(
                    "dimension {} is anchored to an entity the file does not hold and is left out",
                    d.pid
                )
                });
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
        for (at, &di) in here(Beside::radials).iter().enumerate() {
            let d = &model.radial_dimensions[di];
            // The measured edge, in the same entity list; without one,
            // the measured arc itself (§10.12).
            let edge = d
                .edge
                .and_then(|p| self.locate(ri, p, false, &[]))
                .filter(|(_, path)| path.is_empty());
            let (edge, arc) = match (edge, &d.arc) {
                (Some((edge, _)), _) => (Ptr::Ref(edge), None),
                (None, Some(a)) if d.edge.is_none() => {
                    let mut p = arc_params(a);
                    let held = [a.start_rad, a.end_rad];
                    p[10] = (a.twins.angles.current(&held)).map_or(p[10], |[_, end]| end);
                    (Ptr::Null, Some(p))
                }
                (None, None) if d.edge.is_none() => {
                    self.left_out(container, NoteKind::EdgelessRadialDimension, || {
                        format!(
                            "radial dimension {} names no edge and holds no arc and is left out",
                            d.pid
                        )
                    });
                    continue;
                }
                _ => {
                    self.left_out(container, NoteKind::RadialDimensionEdgeMissing, || format!(
                        "radial dimension {} measures an edge its entity list does not hold and is left out",
                        d.pid
                    ));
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
        if let Some(at) = ri.and_then(|r| self.unlisted.remove(&r)) {
            if store_in_uses(&mut items, &at.places, &edge_ids) {
                self.opaque_used
                    .insert((OpaqueField::UnlistedEdges, at.print, 0));
                self.reordered = true;
            }
        }
        let items = items.into_iter().map(|x| x.1).collect();
        (self.with_endless(items, ri), active)
    }

    /// `items`, the entity list of the run at `run`, with the edges without
    /// vertices read in it put back where the list held them.
    fn with_endless(&mut self, items: Vec<Ptr>, run: Option<usize>) -> Vec<Ptr> {
        let Some(edges) = run.and_then(|r| self.endless.remove(&r)) else {
            return items;
        };
        let mut out = Vec::with_capacity(items.len() + edges.len());
        let mut items = items.into_iter();
        for e in edges {
            out.extend(
                items
                    .by_ref()
                    .take((e.place as usize).saturating_sub(out.len())),
            );
            self.opaque_used
                .insert((OpaqueField::EdgeWithoutVertices, e.print, e.place));
            let id = self.id();
            let edge = e.edge;
            let mut drawbase = self.drawbase(edge.material, edge.flags & 0x01 != 0, edge.layer);
            drawbase.casts_shadows = (edge.flags & 0x02 != 0) as u8;
            drawbase.receives_shadows = (edge.flags & 0x04 != 0) as u8;
            drawbase.soft = (edge.flags & 0x08 != 0) as u8;
            drawbase.smooth = (edge.flags & 0x10 != 0) as u8;
            out.push(Ptr::new(
                id,
                Body::Edge(Box::new(Edge17 {
                    pre: Pre {
                        attrs: Ptr::Null,
                        pid: self.pids.keep(edge.pid, None),
                    },
                    drawbase,
                    ..Default::default()
                })),
            ));
        }
        out.extend(items);
        out
    }

    /// A definition (§7.1), with its own copy of the default layer.
    fn definition(&mut self, index: usize) -> Result<Ptr, Error> {
        let model = self.model;
        let d = &model.definitions[index];
        let id = self.id();
        // The id is known before the entities are built: a definition
        // that places itself refers to its own object, whose slot the
        // archive assigns before its body (§3.1).
        self.def_ids[index] = Some(id);
        let layer_id = self.id();
        // Every copy holds the name of the model's first layer twice.
        let name = model.layers.first().map_or(0, |l| l.name.len());
        self.repeats.charge(1, name.saturating_mul(4))?;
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
        let ours = DefinitionLayer {
            layer: Some(std::sync::Arc::new(ours)),
            null_active: false,
        };
        let mut layer = match self.opaque(OpaqueField::DefinitionLayer, index, || {
            OpaqueValue::Layer(Box::new(ours.clone()))
        }) {
            Some(OpaqueValue::Layer(l)) => {
                // One record read can be that of many definitions.
                if let Some(l) = &l.layer {
                    let texts = [&l.name, &l.internal, &l.empty].map(|t| t.0.len());
                    let texts = texts.into_iter().fold(0, usize::saturating_add);
                    self.repeats.charge(1, texts.saturating_mul(2))?;
                }
                *l
            }
            Some(OpaqueValue::LayerNotKept) => {
                self.opaque_replaced += 1;
                ours
            }
            _ => ours,
        };
        // The ids are the list's own, which nothing else gives up for them;
        // the next id to give out is past them all the same.
        if let Some(l) = &mut layer.layer {
            if l.pre.pid == u32::MAX || l.pid2 == u32::MAX {
                let l = std::sync::Arc::make_mut(l);
                let ids = [&mut l.pre.pid, &mut l.pid2];
                for (at, pid) in ids.into_iter().enumerate() {
                    if *pid == u32::MAX {
                        // The same of every definition that names the record.
                        let last = self.pids.last_layer.get(at).copied().flatten();
                        *pid = last.unwrap_or_else(|| self.pids.fresh());
                        if let Some(slot) = self.pids.last_layer.get_mut(at) {
                            *slot = Some(*pid);
                        }
                        self.pids.replaced_last = true;
                    }
                }
            }
            self.pids.max = self.pids.max.max(l.pre.pid).max(l.pid2);
        }
        let active_layer = match &layer.layer {
            Some(_) if !layer.null_active => Ptr::Ref(layer_id),
            _ => Ptr::Null,
        };
        let layers = (layer.layer.into_iter())
            .map(|l| Ptr::new(layer_id, Body::Layer(Box::new((*l).clone()))))
            .collect();
        let empty = empty_run(d.map_index);
        let run = run_of(model, &self.run_of_def, d.map_index).unwrap_or(&empty);
        let (entities, active_section) = self.entities(run, Some(index));
        let relationships = self.relationships(run, Some(index));
        self.repeats.check()?;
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
        let site = Site::Definition(index);
        let thumb_camera = match &d.thumbnail_camera {
            Some(c) => self.camera_record(c, site, site),
            None => self.camera_of(empty_camera(), site),
        };
        let attrs = self.container(crate::Owner::Definition(index), Vec::new());
        let claim = self.claims.definition(index);
        let pid = match self.pids.keep_object(claim) {
            // As read: another holder has the id too, and keeps it. None is
            // written with `u32::MAX`.
            0 => (self.carried.definition_id(index))
                .filter(|&id| id == claim.held && id != u32::MAX)
                .unwrap_or(0),
            kept => kept,
        };
        let definitions = self.space_definitions(index);
        let mut body = Def17 {
            space: Space {
                pre: Pre { attrs, pid },
                layers,
                active_layer,
                definitions,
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
        self.space_base(OwnerKind::Definition, owner, &mut body.space);
        body.space.drawbase.material = self.space_material(index);
        Ok(Ptr::new(id, Body::Def(Box::new(body))))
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
    ) -> Result<(Style17, Vec<Ptr>), Error> {
        let list = self.watermark_list(watermarks, written, owner);
        let viewed = match owner {
            ConstOwner::File => self.viewed_records(watermarks, written),
            _ => HashMap::new(),
        };
        let refs = list
            .iter()
            .map(|p| match p.id() {
                Some(id) => Ptr::Ref(viewed.get(&id).copied().unwrap_or(id)),
                None => Ptr::Null,
            })
            .collect();
        let mut lost = ItemNotes {
            notes: &mut self.notes,
            listed: self.listed_items.entry(s.name.clone()).or_default(),
            repeats: self.repeats,
        };
        let mut derived = style_items(self.release, style_index, s, settings, Some(&mut lost));
        self.repeats.check()?;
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
        Ok((body, refs))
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
    pub(crate) fn is_derived(&self) -> bool {
        let strokes = |items: &[StyleItem]| {
            items.partition_point(|i| i.id < crate::stream_file::ITEM_STROKES)
        };
        self.items == self.derived && self.strokes_at.is_none_or(|at| at == strokes(&self.items))
    }
}

/// The first item of each id.
fn first_items(items: &[StyleItem]) -> HashMap<u32, &StyleItem> {
    items.iter().rev().map(|i| (i.id, i)).collect()
}

/// The items written for a record whose items `r` were read, the writer's
/// own being `derived`: at the release read, the items as read; at another,
/// the writer's items for that release, each with the value read for its
/// id where one was (the type too: both are the stream container's).
pub(crate) fn replayed(r: &StyleItems, derived: &[StyleItem], release: Release) -> Vec<StyleItem> {
    if r.release == release {
        return r.items.clone();
    }
    let read = first_items(&r.items);
    derived
        .iter()
        .map(|d| match read.get(&d.id) {
            Some(&i) if d.id != ITEM_WATERMARKS && !i.values.is_empty() => i.clone(),
            _ => d.clone(),
        })
        .collect()
}

/// Whether a write of `now` in place of the items `r` read loses one: an
/// item read with a value other than the writer's for the owner as read,
/// where the written value is the writer's still. An item whose written
/// value an edit changed is the edit's, and loses nothing.
pub(crate) fn style_items_lost(r: &StyleItems, now: &[StyleItem]) -> bool {
    let (derived, now) = (first_items(&r.derived), first_items(now));
    r.items.iter().filter(|c| c.id != ITEM_WATERMARKS).any(|c| {
        let before = derived.get(&c.id).map(|i| &i.values);
        let written = now.get(&c.id).map(|i| &i.values);
        before != Some(&c.values) && (written.is_none() || written == before)
    })
}

/// Items 1016 and 7010 of the current style follow the model's display
/// settings `r`, not the active style's items: the dashes switch, and
/// whether either hidden switch is on. A list style keeps its own values,
/// as does the current style of a model with no display settings.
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
            Some(at) => {
                if let Some(item) = items.get_mut(at) {
                    item.values = values;
                }
            }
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

/// Where [`style_items`] notes the items it leaves out.
pub(crate) struct ItemNotes<'a> {
    notes: &'a mut Vec<Note>,
    /// The items already noted for styles of this name. The saved style and
    /// the current-settings style can leave out the same item.
    listed: &'a mut HashSet<u32>,
    repeats: &'a Repeats,
}

impl ItemNotes<'_> {
    /// Note the item `id` of `s`, once. A note repeats the style's name,
    /// escaped; past the limit there are no more, and the caller finds it
    /// passed.
    fn left_out(&mut self, s: &crate::Style, id: u32, style_index: Option<usize>) {
        if !self.listed.insert(id) {
            return;
        }
        // Past the limit the name is not formatted at all.
        if self.repeats.check().is_err() {
            return;
        }
        let message = format!(
            "style {:?} item {id} is left out: its value type has no 2017 form",
            s.name
        );
        if self.repeats.charge(1, message.len()).is_err() {
            return;
        }
        let note = Note::new(NoteKind::StyleItemValueType, message);
        self.notes.push(style_note(note, style_index));
    }
}

/// The items the writer gives a style record (§10.8) at `release`: the
/// settings `settings` names over the default style's, then the style's
/// own items, in the order of their ids. The watermark list, item 5001, is
/// held with no values, and item 1013 is held with no strokes where `s` has
/// strokes; [`Builder::style`] writes both. Notes go to `notes`, each once.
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
pub(crate) fn style_items(
    release: Release,
    style_index: Option<usize>,
    s: &crate::Style,
    settings: &RenderingOptions,
    mut lost: Option<&mut ItemNotes<'_>>,
) -> Vec<StyleItem> {
    let mut items = Vec::with_capacity(STYLE_ITEMS.len());
    let values = settings.values();
    for (id, default) in STYLE_ITEMS {
        let set = RO_FIELDS
            .iter()
            .zip(&values)
            .find(|(f, _)| f.item == Some(*id) && f.name != "hidden_objects")
            .and_then(|(_, (_, v))| *v);
        let values = match (*default, set) {
            (StyleDefault::Watermarks, _) => Vec::new(),
            (StyleDefault::U8(_), Some(v)) => (ro_bytes(RoKind::Bool, v).first())
                .map(|&b| StyleVal::U8(b))
                .into_iter()
                .collect(),
            (StyleDefault::U32(_), Some(v)) => (ro_bytes(RoKind::U32, v).first_chunk())
                .map(|&b| StyleVal::U32(u32::from_le_bytes(b)))
                .into_iter()
                .collect(),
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
                crate::StyleValue::Int(i) => {
                    vec![StyleVal::U32(u32::from_le_bytes(i.to_le_bytes()))]
                }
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
        let value = match (f.kind, v) {
            (RoKind::Bool, v) => {
                let Some(&b) = ro_bytes(RoKind::Bool, v).first() else {
                    continue;
                };
                StyleVal::U8(b)
            }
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
                if let Some(lost) = lost.as_mut().filter(|_| !constant) {
                    lost.left_out(s, id, style_index);
                }
                continue;
            }
            (_, v) => {
                let Some(&b) = ro_bytes(RoKind::U32, v).first_chunk() else {
                    continue;
                };
                StyleVal::U32(u32::from_le_bytes(b))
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
            crate::StyleValue::Int(i) => StyleVal::U32(u32::from_le_bytes(i.to_le_bytes())),
            crate::StyleValue::Double(f) => StyleVal::F64(*f),
            crate::StyleValue::Color(c) => StyleVal::Rgba(*c),
            crate::StyleValue::Other { kind, text } => {
                // A value every 2026 file holds loses nothing.
                let constant = crate::archive_xml::STYLE_CONSTANTS
                    .iter()
                    .any(|(id, k, t)| *id == x.id && k == kind && t == text);
                if let Some(lost) = lost.as_mut().filter(|_| !constant) {
                    lost.left_out(s, x.id, style_index);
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
    /// The record the watermark `w` at `place` was read from, and whether it
    /// is as read there.
    fn watermark_record(
        &self,
        (owner, at): WatermarkPlace,
        w: &crate::Watermark,
    ) -> Option<(crate::carried::WatermarkRecord, bool)> {
        let document = match owner {
            ConstOwner::Style(i) => Some(i),
            _ => None,
        };
        self.carried.watermark_record(document, at as usize, w)
    }

    /// Whether the file held several records of the name and image of `w`.
    fn has_several_records(&self, w: &crate::Watermark) -> bool {
        !self.several_records.is_empty()
            && (self.several_records).contains(&crate::carried::watermark_print(None, w))
    }

    /// The slot of that record, for a watermark as read.
    fn watermark_slot(&self, place: WatermarkPlace, w: &crate::Watermark) -> Option<u32> {
        let (record, _) = self.watermark_record(place, w).filter(|r| r.1)?;
        Some(record.slot)
    }

    /// Which of the image records of the same bytes that of `w` is.
    fn watermark_image_copy(&self, place: WatermarkPlace, w: &crate::Watermark) -> u32 {
        match self.watermark_record(place, w) {
            Some((record, true)) => record.copy,
            _ => self.model.carried.watermark_image_copy(w),
        }
    }

    /// Every watermark of the styles, then of the current settings, by place.
    fn listed_watermarks(&self) -> impl Iterator<Item = (WatermarkPlace, &'m crate::Watermark)> {
        let model = self.model;
        (model.styles.iter().enumerate())
            .map(|(i, s)| (ConstOwner::Style(i), &s.watermarks))
            .chain([(ConstOwner::File, &model.watermarks)])
            .flat_map(|(owner, list)| {
                let places = list.iter().enumerate();
                places.map(move |(k, w)| ((owner, k as u32), w))
            })
    }

    /// The places of the watermarks that are one object with `w`, that at
    /// `place`.
    fn watermark_places(
        &mut self,
        place: WatermarkPlace,
        w: &crate::Watermark,
    ) -> Vec<WatermarkPlace> {
        if !self.kept {
            return Vec::new();
        }
        if self.watermarks.is_none() {
            let mut held = Watermarks::new();
            for (at, x) in self.listed_watermarks() {
                if let Some(like) = watermark_like(x) {
                    let slot = self.watermark_slot(at, x);
                    held.entry((like, slot)).or_default().push(at);
                }
            }
            self.watermarks = Some(held);
        }
        let slot = self.watermark_slot(place, w);
        let held = self.watermarks.as_ref();
        let alike = held.and_then(|h| h.get(&(watermark_like(w)?, slot)));
        alike.cloned().unwrap_or_default()
    }

    /// The places of the watermarks that hold the image record of `w`, that
    /// at `place`: its own, `places`, first; and which record of these bytes
    /// it is. What is kept for one of them is of the image they share.
    fn image_places(
        &mut self,
        place: WatermarkPlace,
        w: &crate::Watermark,
        places: &[WatermarkPlace],
    ) -> (Vec<WatermarkPlace>, u32) {
        let copy = self.watermark_image_copy(place, w);
        let mut out = places.to_vec();
        let model = self.model;
        let carried = &model.carried;
        let value = |field: F, &(owner, place): &WatermarkPlace| {
            let held = carried.stream_constant(field, OwnerKind::Style, owner, place);
            held.map(|x| x.1)
        };
        const FIELDS: [F; 2] = [F::DibQuality, F::DibSubtype];
        let kept = |at: &WatermarkPlace| FIELDS.iter().any(|&f| value(f, at).is_some());
        if !self.kept || places.iter().any(kept) {
            return (out, copy);
        }
        if self.kept_images.is_none() {
            let mut held = KeptImages::new();
            for (at, x) in self.listed_watermarks().filter(|(at, _)| kept(at)) {
                if let Some(bytes) = &x.image_bytes {
                    let copy = self.watermark_image_copy(at, x);
                    let held = held.entry(copy).or_default();
                    held.entry(bytes.as_slice()).or_default().push(at);
                }
            }
            self.kept_images = Some(held);
        }
        let bytes = w.image_bytes.as_deref().unwrap_or_default();
        let held = self.kept_images.as_mut();
        if let Some(alike) = held.and_then(|h| h.get_mut(&copy)?.get_mut(bytes)) {
            out.extend(alike.iter().copied());
            // Any number of watermarks can share the image. With the first
            // the values of all these are written; the others need no more
            // than the place each value is taken from.
            let taken = |field: F| {
                let mut alike = alike.iter();
                alike.position(|at| value(field, at).is_some_and(|v| v.len() == 4))
            };
            let mut taken: Vec<_> = FIELDS.into_iter().filter_map(taken).collect();
            taken.sort_unstable();
            taken.dedup();
            *alike = (taken.into_iter())
                .filter_map(|i| alike.get(i).copied())
                .collect();
        }
        (out, copy)
    }

    /// The records the view's own list names where they are not those of the
    /// current style, equal ones: by the id of the style's.
    fn viewed_records(
        &self,
        watermarks: &[crate::Watermark],
        written: &HashMap<WatermarkKey, u32>,
    ) -> HashMap<u32, u32> {
        let viewed = |(at, w): (usize, &crate::Watermark)| {
            let place = (ConstOwner::File, at as u32);
            let (record, _) = self.watermark_record(place, w).filter(|r| r.1)?;
            let id = |slot| written.get(&watermark_key(w, w.image_bytes.as_ref()?, Some(slot)));
            Some((*id(record.slot)?, *id(record.viewed?)?))
        };
        watermarks.iter().enumerate().filter_map(viewed).collect()
    }

    /// A watermark list as item 5001 holds it: the background watermarks,
    /// a null for the model, the overlays; empty without watermarks.
    fn watermark_list(
        &mut self,
        watermarks: &[crate::Watermark],
        written: &mut HashMap<WatermarkKey, u32>,
        owner: ConstOwner,
    ) -> Vec<Ptr> {
        let mut one = |b: &mut Builder, at: usize, w: &crate::Watermark| -> Option<Ptr> {
            let bytes = w.image_bytes.as_ref()?;
            let place = (owner, at as u32);
            let key = watermark_key(w, bytes, b.watermark_slot(place, w));
            if let Some(&id) = written.get(&key) {
                return Some(Ptr::Ref(id));
            }
            let id = b.id();
            written.insert(key, id);
            let owners = b.watermark_places(place, w);
            let (holders, copy) = b.image_places(place, w, &owners);
            let image = b.dib(bytes, Quality::Of(OwnerKind::Style, &holders), copy);
            let mut zero = [0];
            b.constant(F::WatermarkZero, OwnerKind::Style, &owners, &mut zero);
            // The place in the list decides the side; the byte is kept.
            let field = F::WatermarkBackground;
            let background = b.kept_constant(field, OwnerKind::Style, &owners, Some(1));
            let background = background.map_or(u8::from(w.background), |v| v[0]);
            let pid = match b.watermark_record(place, w) {
                Some((read, _)) => {
                    let claim = b.claims.watermark_record(w, read.pid);
                    b.pids.keep_record(claim, read.slot)
                }
                // The ids held for its name and image are those of others.
                None if b.has_several_records(w) => 0,
                None => b.pids.keep_object(b.claims.watermark(w)),
            };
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
                    time: b.model.carried.watermark_time(w),
                    position: w.position,
                    tiled: w.tiled as u8,
                    stretched: w.stretched as u8,
                    keep_aspect: keep_aspect as u8,
                    background,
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
        for (at, w) in watermarks.iter().enumerate() {
            match one(self, at, w) {
                Some(p) if w.background => background.push(p),
                Some(p) => overlay.push(p),
                None => (self.notes).push(crate::note::watermark_without_image(&w.name)),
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
    fn scene_flags(&mut self, index: usize, s: &Scene) -> u32 {
        // From 2018 the word is the archive container's, and every page
        // saves the environment property (§16.15).
        if self.release >= Release::R2018 {
            // The word as read, at the releases that stored it.
            let held = (self.carried.scene_word(index)).filter(|_| self.release <= Release::R2020);
            held.unwrap_or_else(|| {
                let model = self.model;
                let unsaved = self
                    .unsaved
                    .get_or_insert_with(|| model.unsaved_environments());
                model.newer_scene_word(index, true, unsaved)
            })
        } else {
            (s.saved.0 & SceneProperties::SHARED) | s.stream_flags
        }
    }

    fn scene(&mut self, index: usize, s: &Scene, style: Ptr, scene_id: u32) -> Result<Ptr, Error> {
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
                let k = place_of(&model.scenes, s);
                let extra = k.and_then(|k| {
                    let pages = self.pages.get_or_insert_with(|| {
                        let mut first = HashMap::new();
                        for (i, x) in &model.features.scene_pages {
                            first.entry(*i).or_insert(x);
                        }
                        first
                    });
                    pages.get(&k).copied()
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
            let held = place_of(&model.scenes, s).map(|k| self.claims.photo(k));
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
            // A scene without a camera of its own repeats the view's.
            if let (None, Some(view)) = (&s.camera, &model.camera) {
                self.repeats.charge(1, view.description.len())?;
            }
            // A scene without a camera of its own takes the view's.
            let held = match s.camera {
                Some(_) => Site::Scene(index),
                None => Site::View,
            };
            let c = s
                .camera
                .clone()
                .or_else(|| model.camera.clone())
                .unwrap_or_default();
            let camera = self.camera_record(&c, held, Site::Scene(index));
            body.camera = Ptr::new(self.id(), Body::Camera(Box::new(camera)));
        }
        let shadows = s.shadows.as_ref().or(model.shadows.as_ref());
        if has(SceneProperties::STYLE_AND_FOG) {
            body.rendering = rendering(
                s.rendering.as_ref().or(model.rendering.as_ref()),
                shadows.map(|x| x.displayed).unwrap_or(false),
                self.display_release(),
            );
            self.rendering_kept(&mut body.rendering.fields.0, owner);
            body.style = style;
        }
        if has(SceneProperties::SHADOWS) {
            // So it does the model's shadow settings.
            if let (None, Some(x)) = (&s.shadows, &model.shadows) {
                let texts = x.city.len().saturating_add(x.country.len());
                self.repeats.charge(1, texts)?;
            }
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
        let refs = |b: &mut Builder, pids: &[u32], what: &str| -> Result<Vec<Ptr>, Error> {
            pids.iter()
                .filter_map(|p| match b.obj_of_pid.get(p) {
                    Some(&id) => Some(Ok(Ptr::Ref(id))),
                    None => {
                        // Each note repeats the scene's name, escaped.
                        let message = match repeated_message(b.repeats, || {
                            format!(
                                "scene {:?} names {what} {p}, which the file does not hold",
                                s.name
                            )
                        }) {
                            Ok(message) => message,
                            Err(e) => return Some(Err(e)),
                        };
                        b.notes
                            .push(Note::new(NoteKind::DanglingSceneReference, message).about(
                                crate::Subject::Owner(crate::OwnerId::Scene(crate::SceneId(
                                    index as u32,
                                ))),
                            ));
                        None
                    }
                })
                .collect()
        };
        if has(SceneProperties::HIDDEN_GEOMETRY) {
            body.hidden_entities = refs(self, &s.hidden_entities, "hidden entity")?;
        }
        if has(SceneProperties::VISIBLE_LAYERS) {
            body.hidden_layers = s
                .hidden_layers
                .iter()
                .filter_map(|&i| self.layer_ids.get(i).map(|&id| Ptr::Ref(id)))
                .collect();
        }
        if has(SceneProperties::ACTIVE_SECTION_PLANES) {
            body.section_planes = refs(self, &s.active_section_planes, "section plane")?;
        }
        Ok(Ptr::new(scene_id, Body::Scene(Box::new(body))))
    }

    // bound: the option sets were set just above, and the last is the units set.
    #[allow(clippy::expect_used)]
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
        if release.has_schema_list() && release.has_tail_count() {
            // Of another set of planes the count read is not known to be
            // right, and the model's own is written.
            let owner = [(ConstOwner::File, 0)];
            let held = self.kept_constant(F::TailCount, OwnerKind::File, &owner, Some(4));
            if let Some(held) = held.and_then(|v| v.try_into().ok()) {
                f.tail_count = u32::from_le_bytes(held);
            }
        }
        let mut lost: Vec<&str> = model
            .rendering
            .iter()
            .chain(model.scenes.iter().filter_map(|s| s.rendering.as_ref()))
            .flat_map(|ro| rendering_lost(ro, self.display_release()))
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
        }) || (0..model.materials.len())
            .any(|k| model.carried.shared_quality(k).is_some());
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
        let map: Vec<(S16, u32)> = match self.early_map() {
            Some(map) => (map.iter())
                .map(|(n, s)| (S16::new(n), *s))
                .chain([(S16::new(END_OF_VERSION_MAP), 0)])
                .collect(),
            None => release
                .version_map()
                .into_iter()
                .chain([(END_OF_VERSION_MAP, 0)])
                .map(|(n, s)| (S16::new(n), s))
                .collect(),
        };
        if self.early_map().is_some() {
            f.classes = crate::release::ClassVersions::of_entries(
                (self.early_map().into_iter().flatten()).map(|(n, s)| (n.as_str(), *s)),
            );
        }
        f.version_map = Ptr::new(self.id(), Body::VersionMap(map));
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
                entries: self.carried.print_options(),
            };
            f.option_sets.insert(2, print);
        }
        // The sets as read, at the release read, while the options they
        // hold are unchanged.
        let as_read = self.carried.stream_option_sets();
        if self.carried.has_stream_option_sets() && model.release() == Some(release) {
            f.option_sets = as_read.to_vec();
        }
        let mut written = crate::carried::OptionPairs::new();
        for s in &f.option_sets {
            let keys = written.entry(s.name.text()).or_default();
            keys.extend(s.entries.iter().map(|e| e.key.text()));
        }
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
        let view = model.camera.clone().unwrap_or_default();
        let view = self.camera_record(&view, Site::View, Site::View);
        f.camera = Ptr::new(self.id(), Body::Camera(Box::new(view)));
        f.rendering = rendering(
            model.rendering.as_ref(),
            shadows.displayed,
            self.display_release(),
        );
        self.rendering_kept(&mut f.rendering.fields.0, ConstOwner::File);
        f.rendering.pre.attrs = self.container(crate::Owner::RenderingOptions, Vec::new());

        // ---- the model
        f.space.pre.attrs = space_attrs;
        self.space_groups(OwnerKind::File, ConstOwner::File, &mut f.space);
        self.space_base(OwnerKind::File, ConstOwner::File, &mut f.space);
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
        // A definition its own space lists is written before its lister where
        // the placements allow it.
        let listed = |i: usize| match self.carried.opaque(OpaqueField::SpaceDefinitions, i) {
            Some(OpaqueValue::Definitions(listed)) => listed.iter().flatten().copied().collect(),
            _ => Vec::new(),
        };
        let order = definition_order_with(model, listed).or_else(|_| definition_order(model))?;
        for index in order {
            let d = self.definition(index)?;
            f.space.definitions.push(d);
        }
        let defined: HashSet<usize> = (model.definitions.iter())
            .filter_map(|d| d.map_index)
            .collect();
        for r in &model.geometry {
            let owned = r.def_index.is_none_or(|d| defined.contains(&d));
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
        f.space.relationships = self.relationships(root, None);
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
        let mut named: HashMap<&str, usize> = HashMap::new();
        for (i, x) in styles.iter().enumerate() {
            named.entry(&x.name).or_insert(i);
        }
        let scene_style: Vec<Option<usize>> = model
            .scenes
            .iter()
            .map(|s| {
                (s.saved.0 & SceneProperties::STYLE_AND_FOG != 0).then(|| {
                    s.style
                        .as_deref()
                        .and_then(|n| named.get(n).copied())
                        .unwrap_or(active_style)
                })
            })
            .collect();
        let mut order: Vec<usize> = Vec::new();
        let mut ordered = vec![false; styles.len()];
        for i in scene_style.iter().flatten().copied().chain(0..styles.len()) {
            if !std::mem::replace(&mut ordered[i], true) {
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
            )?;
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
            let mut scene = self.scene(k, s, style, scene_ids[k])?;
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
        let owner = [(ConstOwner::File, 0)];
        let null = self.kept_constant(F::ViewPhoto, OwnerKind::File, &owner, Some(4));
        if null.is_some() {
            f.view_photo = Ptr::Null;
        }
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
        let before = self.working_replaced;
        let replay = self.current_replay(index, &current, settings);
        // The record is counted once, whatever of it is replaced.
        let lost = self.model.carried.loses_identity(&self.carried);
        if lost && self.working_replaced == before {
            self.working_replaced += 1;
        }
        self.working_replaced += self.current_guid_replaced(&current);
        let mut record = current.clone();
        if let Some(own) = self.carried.current_identity().cloned() {
            record.name = own.name.unwrap_or(record.name);
            record.guid = own.guid.unwrap_or(record.guid);
            record.strokes = own.strokes.unwrap_or(record.strokes);
        }
        let (body, current_watermarks) = self.style(
            index,
            &record,
            settings,
            &model.watermarks,
            &mut written,
            replay.as_ref(),
            model.rendering.as_ref(),
            ConstOwner::File,
        )?;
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
        f.root[3] = self.pids.max.saturating_add(1);
        let replaced = self.pids.replaced_last;
        self.notes
            .extend(self.renumbered.take().filter(|_| replaced));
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
        if self.unknown_images > 0 {
            let note = crate::archive_xml::unknown_format_note(self.unknown_images);
            self.notes.push(note);
        }
        let replaced = self.model.carried.arcs().circles_lost(self.model)
            + self.opaque_replaced
            + self.left_out
            + (self.carried).loop_uses_lost(self.model, |face| self.loops_used.contains(&face))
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
        let lost = usize::from(held.loses_meta_77(self.model, &Default::default(), None))
            + usize::from(held.loses_meta_70(self.model, &Default::default(), None));
        if lost > 0 {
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
                "texture placements are not stored by release {}; {} placements on faces and edges are left out",
                release.number(),
                self.lost_placements
            )));
        }
        if self.lost_pins > 0 {
            self.notes.push(Note::counted(
                NoteKind::TexturePins,
                self.lost_pins,
                format!(
                    "{} texture pins are left out: a stream-container file holds at most \
                     four on each side of a placement",
                    self.lost_pins
                ),
            ));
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
        // The string form of the file read, at its own release and while
        // every character fits a byte.
        if self.carried.values.eight_bit && self.model.release() == Some(release) {
            f.eight_bit = true;
            if f.write().is_err() {
                f.eight_bit = false;
                self.notes.push(crate::carried::replaced_note(
                    crate::CarriedFamily::UndecodedField,
                    1,
                ));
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
    from_model_within(model, release, &Repeats::new())
}

/// [`from_model_for`], its repeated bytes charged to `repeats`.
pub(crate) fn from_model_within(
    model: &RawModel,
    release: Release,
    repeats: &Repeats,
) -> Result<Built, Error> {
    if !release.grammar() {
        return Err(Error::unsupported_release(format!(
            "{UNSUPPORTED}: a file of release {} is not written: the grammar is that of {}",
            release.number(),
            Release::grammar_releases()
        )));
    }
    crate::archive_build::check_arrays(model)?;
    let renumbered = (release.has_pids())
        .then(|| crate::ids::renumbered_note(model))
        .flatten();
    let (model, left_out) = crate::carried::loop_uses::without_open_loops(model)?;
    let model = &*model;
    // What the model carries, held to the model as it was handed over.
    let carried = model.carried.matching(model);
    let endless = carried.endless_of_runs(model);
    let unlisted = carried.unlisted_of_runs(model);
    let active_sections = carried.active_sections_of(model);
    // A tree nested past the limit is cut before anything walks or copies
    // it.
    let (model, cut) = model.within_nesting();
    let model = &*model;
    // A slot path read from a file is checked where the material it followed
    // is, as `validate` does. No slot is written here, so what the copy
    // repeats is not counted against the write.
    crate::archive_build::validate(&*crate::archive_build_features::follow_slot_paths(
        model,
        &carried,
        &Repeats::new(),
    )?)?;
    crate::repeats::charge_entities(model, &carried, false, repeats)?;
    let max_pid = model.max_pid();
    let mut fonts = model.fonts.clone();
    if fonts.is_empty() {
        fonts.push(crate::Font::default());
    }
    let several_records = carried.several_records();
    let mut b = Builder {
        model,
        repeats,
        listed_items: HashMap::new(),
        run_of_def: runs_by_def(model),
        root_run: model.geometry.iter().position(|r| r.def_index.is_none()),
        release,
        next_id: 0,
        claims: Claims::of(model, endless.values().flatten().map(|e| e.edge.pid)),
        pids: Pids {
            model,
            next: u64::from(max_pid) + 1,
            gaps: Gaps::default(),
            used: HashSet::new(),
            records: HashMap::new(),
            last_layer: [None; 2],
            max: 0,
            replaced_last: false,
        },
        seed: u32::from_le_bytes(crate::env::random_bytes()) as u64 | 1,
        notes: Vec::new(),
        renumbered,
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
        lost_pins: 0,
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
        holders: HashMap::new(),
        placements: HashMap::new(),
        below: None,
        beside: Rc::new(Beside::of(model)),
        pages: None,
        unsaved: None,
        watermarks: None,
        kept_images: None,
        several_records,
        dib_of_image: HashMap::new(),
        unknown_images: 0,
        guessed: false,
        material_ids: Vec::new(),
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
        face_keys: match carried.has_face_values() {
            true => crate::carried::FaceKeys::of(model),
            false => Vec::new(),
        },
        active_sections,
        carried,
        opaque_used: HashSet::new(),
        loops: model.carried.loops_now(model),
        loops_used: HashSet::new(),
        left_out,
        endless,
        unlisted,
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
fn style_note(note: Note, style_index: Option<usize>) -> Note {
    match style_index {
        Some(i) => match u32::try_from(i) {
            Ok(i) => note.about(Subject::Owner(OwnerId::Style(StyleId(i)))),
            Err(_) => note,
        },
        None => note,
    }
}

/// Note `kind` on `notes`, its message built by `message`. A note of a
/// shared list (`container` is `Some`) is charged to `repeats`, and once the
/// limit is spent it is not built: its message can repeat a name or a whole
/// text. A note of the model's own list is always held.
fn left_out_note(
    notes: &mut Vec<Note>,
    repeats: &Repeats,
    container: Option<usize>,
    kind: NoteKind,
    message: impl FnOnce() -> String,
) {
    if container.is_some() && repeats.check().is_err() {
        return;
    }
    let message = message();
    let size = size_of::<Note>().saturating_add(message.len());
    if container.is_none() || repeats.charge(1, size).is_ok() {
        notes.push(Note::new(kind, message));
    }
}

/// The message of a note that repeats a name, built by `message` and charged
/// to `repeats` at its length. Once the limit is spent it is not built, and
/// the error is the limit's.
fn repeated_message(repeats: &Repeats, message: impl FnOnce() -> String) -> Result<String, Error> {
    repeats.check()?;
    let message = message();
    repeats.charge(1, message.len())?;
    Ok(message)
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
            textures: Box::default(),
            held: Default::default(),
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

    /// A scene record that saves the camera and has a null pointer in its
    /// place is written with the view's, description and all.
    #[test]
    fn the_description_of_the_views_camera_is_charged_for_each_scene() {
        let of = |letters: usize| {
            let mut m = crate::Model::new();
            for k in 0..400 {
                m.add_scene(&format!("S{k}")).unwrap();
            }
            let mut raw = m.into_raw();
            let camera = raw.camera.get_or_insert_with(Default::default);
            camera.description = "d".repeat(letters);
            for s in &mut raw.scenes {
                s.saved = SceneProperties(SceneProperties::CAMERA);
                s.camera = Some(Default::default());
            }
            let mut f = from_model_for(&raw, Release::R2017).unwrap().file;
            for p in &mut f.scenes {
                let Ptr::New(o) = p else { unreachable!() };
                let Body::Scene(b) = &mut o.body else {
                    unreachable!()
                };
                b.camera = Ptr::Null;
            }
            let read = RawModel::parse(&f.write().unwrap()).unwrap();
            assert!(read.scenes.iter().all(|s| s.camera.is_none()));
            assert_eq!(read.camera.as_ref().unwrap().description.len(), letters);
            from_model_for(&read, Release::R2017).map(drop)
        };
        of(10).unwrap();
        assert_eq!(of(1 << 20).unwrap_err().kind(), crate::ErrorKind::Limit);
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

    /// The slot of the record of the one watermark of each document, and
    /// those the view's own list names.
    fn watermark_slots(bytes: &[u8]) -> (HashMap<Option<usize>, u32>, Vec<u32>) {
        let read = crate::stream_read::read(bytes, crate::budget::unlimited()).expect("reads");
        let listed = (read.settings.watermark_slots.iter()).map(|&((d, _), slot)| (d, slot));
        let file = File17::read(bytes).expect("reads");
        let view = file.watermarks.iter().filter_map(Ptr::id).collect();
        (listed.collect(), view)
    }

    /// The view's own list, beside the current style's, can name another of
    /// two equal records than that style does.
    #[test]
    fn the_views_list_names_the_record_it_named() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/2017/watermark-times.skp"
        );
        let mut bytes = std::fs::read(path).unwrap();
        // The times of the two records, the one thing they differ in.
        let [first, second] = [1_798_356_376u32, 1_798_356_249].map(u32::to_le_bytes);
        let at = bytes.windows(4).position(|w| w == second).unwrap();
        bytes[at..at + 4].copy_from_slice(&first);
        let (listed, view) = watermark_slots(&bytes);
        assert_eq!(view, [listed[&None]]);
        assert_ne!(listed[&Some(0)], listed[&Some(1)]);
        assert_eq!(listed[&None], listed[&Some(0)]);

        let mut file = File17::read(&bytes).unwrap();
        for p in file.watermarks.iter_mut().filter(|p| p.id().is_some()) {
            *p = Ptr::Ref(listed[&Some(1)]);
        }
        let model = RawModel::parse(&file.write().unwrap()).unwrap();
        for release in [Release::R2017, Release::R2020] {
            let env = crate::WriteEnv::new(0, 0);
            let (written, _, _) = model.to_stream_with_ids(release, env).unwrap();
            let (listed, view) = watermark_slots(&written);
            assert_eq!(listed[&None], listed[&Some(0)], "{release:?}");
            assert_eq!(view, [listed[&Some(1)]], "{release:?}");
        }
    }

    /// Once the repeat limit is spent, an item note does not format the
    /// style's name. The name here is a megabyte, so formatting ten thousand
    /// notes would take seconds.
    #[test]
    fn left_out_does_not_format_once_the_limit_is_spent() {
        let repeats = Repeats::new();
        assert!(repeats.charge(1, usize::MAX).is_err());
        let s = crate::Style {
            name: "n".repeat(1 << 20),
            description: String::new(),
            guid: String::new(),
            settings: crate::settings::RenderingOptions::default(),
            watermarks: Vec::new(),
            strokes: None,
            items: Vec::new(),
        };
        let mut notes = Vec::new();
        let mut listed = HashSet::new();
        let started = std::time::Instant::now();
        for id in 0..10_000 {
            let mut items = ItemNotes {
                notes: &mut notes,
                listed: &mut listed,
                repeats: &repeats,
            };
            items.left_out(&s, id, None);
        }
        let took = started.elapsed();
        assert!(notes.is_empty());
        assert!(
            took < std::time::Duration::from_secs(1),
            "ten thousand skipped notes took {took:?}"
        );
    }

    /// A shared list's note is not built once the repeat limit is spent,
    /// and a note of the model's own list is held whatever the limit.
    #[test]
    fn left_out_note_is_not_built_past_the_limit() {
        let repeats = Repeats::new();
        assert!(repeats.charge(1, usize::MAX).is_err());
        let built = std::cell::Cell::new(0);
        let message = || {
            built.set(built.get() + 1);
            "a text the file does not hold".to_string()
        };
        let mut notes = Vec::new();
        left_out_note(
            &mut notes,
            &repeats,
            Some(0),
            NoteKind::DanglingTextAnchor,
            message,
        );
        assert_eq!(built.get(), 0, "the message is built past the limit");
        assert!(notes.is_empty());
        left_out_note(
            &mut notes,
            &repeats,
            None,
            NoteKind::DanglingTextAnchor,
            message,
        );
        assert_eq!(built.get(), 1);
        assert_eq!(notes.len(), 1);
    }

    /// A repeated message is charged while the limit holds, and past it the
    /// message is not built: the error is the limit's.
    #[test]
    fn repeated_message_is_not_built_past_the_limit() {
        let repeats = Repeats::new();
        let built = std::cell::Cell::new(0);
        let message = || {
            built.set(built.get() + 1);
            "n".repeat(64)
        };
        let held = repeated_message(&repeats, message);
        assert!(held.is_ok());
        assert!(repeats.charge(1, usize::MAX).is_err());
        assert!(repeated_message(&repeats, message).is_err());
        assert_eq!(built.get(), 1, "the message was built past the limit");
    }

    fn as_2017(model: &RawModel) -> Vec<u8> {
        let built = from_model_for(model, Release::R2017).unwrap();
        built.file.write().unwrap()
    }

    /// The view's `n` watermarks each have an image record of their own, all
    /// of the same bytes.
    #[test]
    fn many_image_records_of_the_same_bytes_are_written_in_linear_time() {
        let make = |n: usize| {
            let mut m = crate::Model::new();
            m.add_watermark(crate::Watermark {
                name: "w".into(),
                image_bytes: Some(vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 1, 0xFF, 0xD9]),
                ..Default::default()
            })
            .unwrap();
            let mut f = File17::read(&as_2017(&m.raw)).unwrap();
            fn list(style: &mut Ptr) -> &mut Vec<StyleVal> {
                let Ptr::New(style) = style else {
                    panic!("a new style");
                };
                let Body::Style(style) = &mut style.body else {
                    panic!("a style");
                };
                let mut items = style.items.iter_mut();
                let item = items.find(|i| i.id == crate::stream_file::ITEM_WATERMARKS);
                &mut item.unwrap().values
            }
            // The style holds the record; the current one and the view name it.
            let held = list(&mut f.styles[0]);
            let new = |v: &StyleVal| matches!(v, StyleVal::Ptr(Ptr::New(_)));
            let at = held.iter().position(new).unwrap();
            let StyleVal::Ptr(Ptr::New(one)) = held.remove(at) else {
                unreachable!()
            };
            f.watermarks.retain(|p| p.id() != Some(one.id));
            list(&mut f.current_style).retain(|v| *v != StyleVal::Ptr(Ptr::Ref(one.id)));
            for k in 0..n as u32 {
                let mut one = one.clone();
                one.id = 1_000_000 + 2 * k;
                let Body::Watermark(w) = &mut one.body else {
                    panic!("a watermark");
                };
                w.name = S16::new(&format!("w{k}"));
                w.pre.pid = 1_000_000 + k;
                let Ptr::New(image) = &mut w.image else {
                    panic!("an image");
                };
                image.id = 1_000_001 + 2 * k;
                let Body::Dib(d) = &mut image.body else {
                    panic!("an image");
                };
                d.quality = k % 90;
                f.watermarks.push(Ptr::Ref(one.id));
                list(&mut f.current_style).push(StyleVal::Ptr(Ptr::Ref(one.id)));
                list(&mut f.styles[0]).push(StyleVal::Ptr(Ptr::New(one)));
            }
            RawModel::parse(&f.write().unwrap()).unwrap()
        };
        crate::growth::assert_near_linear(2_000, make, |m| {
            let n = m.watermarks.len();
            let written = RawModel::parse(&as_2017(m)).unwrap();
            assert_eq!(written.watermarks, m.watermarks);
            let kept = |m: &RawModel| m.carried.constant_keys().count();
            assert!(kept(m) > n / 2);
            assert_eq!(kept(&written), kept(m));
        });
    }

    /// The view's `n` watermarks are of one name, file, image and fields,
    /// each a record of its own with an image of its own quality.
    #[test]
    fn many_alike_watermarks_of_records_of_their_own_are_written_in_linear_time() {
        let make = |n: usize| {
            let mut image = vec![0; 2 << 10];
            image[..8].copy_from_slice(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 1]);
            let mut m = crate::Model::new();
            m.add_watermark(crate::Watermark {
                name: "w".into(),
                image_bytes: Some(image),
                time: 1,
                ..Default::default()
            })
            .unwrap();
            let mut f = File17::read(&as_2017(&m.raw)).unwrap();
            fn list(style: &mut Ptr) -> &mut Vec<StyleVal> {
                let Ptr::New(style) = style else {
                    panic!("a new style");
                };
                let Body::Style(style) = &mut style.body else {
                    panic!("a style");
                };
                let mut items = style.items.iter_mut();
                let item = items.find(|i| i.id == crate::stream_file::ITEM_WATERMARKS);
                &mut item.unwrap().values
            }
            let held = list(&mut f.styles[0]);
            let new = |v: &StyleVal| matches!(v, StyleVal::Ptr(Ptr::New(_)));
            let at = held.iter().position(new).unwrap();
            let StyleVal::Ptr(Ptr::New(one)) = held.remove(at) else {
                unreachable!()
            };
            f.watermarks.retain(|p| p.id() != Some(one.id));
            list(&mut f.current_style).retain(|v| *v != StyleVal::Ptr(Ptr::Ref(one.id)));
            for k in 0..n as u32 {
                let mut one = one.clone();
                one.id = 1_000_000 + 2 * k;
                let Body::Watermark(w) = &mut one.body else {
                    panic!("a watermark");
                };
                w.pre.pid = 1_000_000 + k;
                let Ptr::New(image) = &mut w.image else {
                    panic!("an image");
                };
                image.id = 1_000_001 + 2 * k;
                let Body::Dib(d) = &mut image.body else {
                    panic!("an image");
                };
                d.quality = k % 90;
                f.watermarks.push(Ptr::Ref(one.id));
                list(&mut f.current_style).push(StyleVal::Ptr(Ptr::Ref(one.id)));
                list(&mut f.styles[0]).push(StyleVal::Ptr(Ptr::New(one)));
            }
            RawModel::parse(&f.write().unwrap()).unwrap()
        };
        crate::growth::assert_near_linear(100, make, |m| {
            let written = RawModel::parse(&as_2017(m)).unwrap();
            assert_eq!(written.watermarks, m.watermarks);
        });
    }

    /// Texts that name nothing past the last of many placements.
    #[test]
    fn the_paths_of_many_texts_are_followed_in_linear_time() {
        let make = |n: usize| {
            let mut m = crate::Model::new();
            let kind = crate::DefinitionKind::Component;
            let d = m.add_definition("D", kind).unwrap();
            let within = crate::Entities::Definition(d);
            m.add_edge(within, [0.0; 3], [1.0, 0.0, 0.0]).unwrap();
            let free = crate::Anchor::Point([0.0; 3]);
            m.add_text(crate::Entities::Root, "t", free, Default::default())
                .unwrap();
            for _ in 0..n {
                m.add_instance(crate::Entities::Root, d, crate::Transform::IDENTITY)
                    .unwrap();
            }
            let mut raw = m.into_raw();
            let root = raw.geometry.iter().find(|r| r.def_index.is_none());
            let last = root.unwrap().placed.last().unwrap().pid;
            raw.texts[0].anchor.path = vec![last];
            raw.texts = vec![raw.texts[0].clone(); n];
            raw
        };
        crate::growth::assert_near_linear(3_000, make, |m| {
            let built = from_model_for(m, Release::R2017).unwrap();
            assert!(!built.file.space.entities.is_empty());
        });
    }

    /// An option set of a long name and many entries is written, and looked
    /// for in what is written, without a copy of the name for each.
    #[test]
    fn the_name_of_an_option_set_is_not_copied_for_each_entry() {
        let make = |n: usize| {
            let m = crate::Model::new();
            let mut f = File17::read(&as_2017(&m.raw)).unwrap();
            let set = f.option_sets.last_mut().unwrap();
            let entry = set.entries[0].clone();
            let mut long = set.clone();
            long.name = S16::new(&"n".repeat(n));
            long.entries = (0..n)
                .map(|k| {
                    let mut e = entry.clone();
                    e.key = S16::new(&format!("{k}"));
                    e
                })
                .collect();
            f.option_sets.push(long);
            RawModel::parse(&f.write().unwrap()).unwrap()
        };
        crate::growth::assert_near_linear(3_000, make, |m| {
            let built = from_model_for(m, Release::R2017).unwrap();
            assert_eq!(built.file.option_sets.last().unwrap().entries.len(), {
                m.carried.stream_option_sets().last().unwrap().entries.len()
            });
        });
    }

    /// A style can hold any number of items of ids of their own.
    #[test]
    fn many_items_of_a_style_are_replayed_and_compared_in_linear_time() {
        let make = |n: usize| {
            let item = |id: usize, value: u8| StyleItem {
                id: 100_000 + id as u32,
                values: vec![StyleVal::U8(value)],
                strokes: None,
            };
            StyleItems {
                release: Release::R2017,
                items: (0..n).map(|k| item(k, 1)).collect(),
                strokes_at: None,
                derived: (0..n).map(|k| item(k, 1)).collect(),
            }
        };
        crate::growth::assert_near_linear(5_000, make, |r| {
            assert_eq!(replayed(r, &r.derived, Release::R2020), r.items);
            assert!(!style_items_lost(r, &r.derived));
        });
    }
}
