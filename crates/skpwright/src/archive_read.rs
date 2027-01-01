//! Reader for the 2026 `.skp` container (SketchUp 2026, `{26.x}`;
//! SKP_FORMAT §16). Derived from the corpus/2026 saves against their
//! decoded 2017 originals: entities keep their persistent ids across the
//! conversion, so every field below is pinned to a known 2017 value.
//!
//! The container is the two UTF-16 header string records, then a ZIP
//! archive. `model.dat` is a tree of `u16 tag | u32 length | payload`
//! records; tags are type-scoped (one tag, one meaning, wherever it
//! appears), so the reader descends only into tags it knows as containers.
//! Materials live beside it as `materials/<name>/material.xml` plus their
//! texture images.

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

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::archive_catalogue::SKIPPED;
use crate::archive_tree::Record;
use crate::budget::Budget;
use crate::carried::absent::EntityContainer;
use crate::carried::constants::{Base, ConstOwner, MaterialXml};
use crate::carried::entities::{odd_bits, odd_placement, odd_record, usual, Odds, FLAGS};
use crate::carried::{Arcs, AsRead, FaceKeys, Transparency};
use crate::carried::{Carried, ImageSource, LayerColour, MaterialSource, Planes, Site};
use crate::constants::{EntityKind, DRAWN_BITS, EDGE_BITS, INSTANCE_BITS};
use crate::model::{Error, RawModel};
use crate::twin::{GuidePointTwins, PointTwins, Twin};
use crate::zip::{Archive, Entries};
use crate::{
    AttrValue, Attribute, Definition, Diagnostic, FaceTexture, GeometryRun, Guide, Image, Instance,
    Layer, Material, Mesh, MeshEdge, MeshFace, ObjectIds, PlacedInstance, SectionPlane, Topology,
    INCH, MAX_NESTING,
};

const M_PER_INCH: f64 = 0.0254;

// ---------------------------------------------------------------- records

/// One record: its tag, payload, and the payload's offset in `model.dat`.
#[derive(Clone, Copy)]
pub(crate) struct Rec<'a> {
    pub(crate) tag: u16,
    pub(crate) data: &'a [u8],
    pub(crate) off: usize,
    /// What the read of it is charged to.
    pub(crate) budget: &'a Budget,
}

impl Rec<'_> {
    /// Where the record's header starts in `model.dat`.
    pub(crate) fn record_at(self) -> usize {
        self.off.saturating_sub(6)
    }

    /// The length of the record with its header.
    pub(crate) fn record_len(self) -> usize {
        self.data.len().saturating_add(6)
    }

    /// Where the payload ends in `model.dat`.
    fn end(self) -> usize {
        self.off.saturating_add(self.data.len())
    }

    /// A copy of the payload; empty once the budget is spent.
    pub(crate) fn to_vec(self) -> Vec<u8> {
        match self.budget.copy(self.data.len()) {
            Ok(()) => self.data.to_vec(),
            Err(_) => Vec::new(),
        }
    }

    /// The payload as text; empty once the budget is spent.
    fn text(self) -> String {
        match self.budget.copy(self.data.len()) {
            Ok(()) => String::from_utf8_lossy(self.data).into_owned(),
            Err(_) => String::new(),
        }
    }

    /// The payload in hexadecimal; empty once the budget is spent.
    pub(crate) fn hex(self) -> String {
        // Each byte is made into a text of its own.
        match self.budget.copy(self.data.len().saturating_mul(2)) {
            Ok(()) => self.data.iter().map(|b| format!("{b:02x}")).collect(),
            Err(_) => String::new(),
        }
    }
}

/// The tag and the payload length of the record header at `o`; `None` when
/// fewer than six bytes are left.
fn record_header(data: &[u8], o: usize) -> Option<(u16, usize)> {
    let [t0, t1, l0, l1, l2, l3] = crate::extract::le_bytes::<6>(data, o)?;
    let len = u32::from_le_bytes([l0, l1, l2, l3]) as usize;
    Some((u16::from_le_bytes([t0, t1]), len))
}

/// The `len` bytes of payload of the record at `o`; `None` when they overrun
/// `data`.
fn record_body(data: &[u8], o: usize, len: usize) -> Option<&[u8]> {
    data.get(o.checked_add(6)?..)?.get(..len)
}

/// The child records of a container payload; they must tile it exactly.
pub(crate) fn records<'a>(
    data: &'a [u8],
    base: usize,
    budget: &'a Budget,
) -> Result<Vec<Rec<'a>>, Error> {
    let mut out = Vec::new();
    let mut o = 0usize;
    while o < data.len() {
        let at = base.saturating_add(o);
        let (tag, len) =
            record_header(data, o).ok_or_else(|| err(at, "truncated record header"))?;
        let body = record_body(data, o, len)
            .ok_or_else(|| err(at, &format!("record {tag:#06x} overruns its parent")))?;
        budget.charge(1)?;
        budget.reserve_of::<Rec<'_>>(1)?;
        out.try_reserve(1)
            .map_err(|_| err(at, "out of memory while listing records"))?;
        out.push(Rec {
            tag,
            data: body,
            off: at.saturating_add(6),
            budget,
        });
        o = o.saturating_add(6).saturating_add(len);
    }
    Ok(out)
}

/// Every child tag of an entity container observed (§16.4).
const KNOWN_CONTAINER: &[u16] = &[
    0x07D0, 0x1389, 0x138A, 0x138B, 0x138C, 0x138D, 0x138E, 0x1390, 0x1391, 0x1392, 0x1393, 0x1394,
    0x1395, 0x1396, 0x1397, 0x1398, 0x1399, 0x139A, 0x139B, 0x139D, 0x139E, 0x139F, 0x13A0, 0x13A4,
];

/// A pool of entities under `n`, read up to the first damaged record; the
/// damage is recorded. `None` when the pool is absent.
pub(crate) fn pool<'a>(n: &Node<'a>, tag: u16, diags: &mut Vec<Diagnostic>) -> Option<Node<'a>> {
    Some(pool_of(n.get(tag)?, tag, diags))
}

/// The pool record `r` of tag `tag`, read as [`pool`] reads one.
fn pool_of<'a>(r: Rec<'a>, tag: u16, diags: &mut Vec<Diagnostic>) -> Node<'a> {
    let (node, damaged) = Node::of_lenient(r);
    if let Some(at) = damaged {
        diags.push(Diagnostic::Skipped {
            class: format!("damaged pool {tag:#06x}"),
            at,
            bytes: r.end().saturating_sub(at),
        });
    }
    node
}

/// A section's list node reached through `path`, each level read up to
/// the first damaged record (recorded). `None` when absent.
pub(crate) fn section<'a>(
    top: &Node<'a>,
    tag: u16,
    path: &[u16],
    diags: &mut Vec<Diagnostic>,
) -> Option<Node<'a>> {
    let mut node = pool(top, tag, diags)?;
    for &t in path {
        node = pool(&node, t, diags)?;
    }
    Some(node)
}

/// Record any child of `n` whose tag is not in `known`.
pub(crate) fn report_unknown(
    n: &Node<'_>,
    known: &[u16],
    where_: &str,
    diags: &mut Vec<Diagnostic>,
) {
    for k in &n.kids {
        if !known.contains(&k.tag) {
            if n.budget.reserve(SKIPPED).is_err() {
                return;
            }
            diags.push(Diagnostic::Skipped {
                class: format!("unknown {where_} record {:#06x}", k.tag),
                at: k.record_at(),
                bytes: k.record_len(),
            });
        }
    }
}

pub(crate) fn err(at: usize, what: &str) -> Error {
    Error::damaged(format!("2026 model.dat @{at:#x}: {what}"))
}

/// A container record's children.
pub(crate) struct Node<'a> {
    pub(crate) at: usize,
    pub(crate) len: usize,
    pub(crate) kids: Vec<Rec<'a>>,
    pub(crate) budget: &'a Budget,
}

impl<'a> Node<'a> {
    pub(crate) fn of(r: Rec<'a>) -> Result<Node<'a>, Error> {
        Ok(Node {
            at: r.off,
            len: r.data.len(),
            kids: records(r.data, r.off, r.budget)?,
            budget: r.budget,
        })
    }
    /// The children up to the first damaged record header, and the offset
    /// of the damage when there is one. Entity containers are read this
    /// way so a damaged model still yields everything before the damage,
    /// with the loss recorded as a diagnostic.
    pub(crate) fn of_lenient(r: Rec<'a>) -> (Node<'a>, Option<usize>) {
        let mut kids = Vec::new();
        let mut o = 0usize;
        let damaged = loop {
            if o >= r.data.len() {
                break None;
            }
            let at = r.off.saturating_add(o);
            let Some((tag, len)) = record_header(r.data, o) else {
                break Some(at);
            };
            let Some(body) = record_body(r.data, o, len) else {
                break Some(at);
            };
            let budget = r.budget;
            if budget.charge(1).is_err() || budget.reserve_of::<Rec<'_>>(1).is_err() {
                break Some(at);
            }
            if kids.try_reserve(1).is_err() {
                break Some(at);
            }
            kids.push(Rec {
                tag,
                data: body,
                off: at.saturating_add(6),
                budget,
            });
            o = o.saturating_add(6).saturating_add(len);
        };
        (
            Node {
                at: r.off,
                len: r.data.len(),
                kids,
                budget: r.budget,
            },
            damaged,
        )
    }
    /// The first child `tag`; `None` once the budget is spent, as from every
    /// accessor here that gives an option.
    pub(crate) fn get(&self, tag: u16) -> Option<Rec<'a>> {
        let at = self.kids.iter().position(|r| r.tag == tag);
        let scanned = at.map_or(self.kids.len(), |at| at.saturating_add(1));
        self.budget.charge(scanned).ok()?;
        self.kids.get(at?).copied()
    }
    /// Every child `tag`, ending early once the budget is spent.
    pub(crate) fn all(&self, tag: u16) -> impl Iterator<Item = Rec<'a>> + '_ {
        (self.kids.iter().copied())
            .take_while(|_| self.budget.charge(1).is_ok())
            .filter(move |r| r.tag == tag)
    }
    pub(crate) fn node(&self, tag: u16) -> Result<Option<Node<'a>>, Error> {
        self.get(tag).map(Node::of).transpose()
    }
    pub(crate) fn need(&self, tag: u16) -> Result<Node<'a>, Error> {
        self.node(tag)?
            .ok_or_else(|| err(self.at, &format!("missing record {tag:#06x}")))
    }
    pub(crate) fn nodes(&self, tag: u16) -> Result<Vec<Node<'a>>, Error> {
        self.all(tag).map(Node::of).collect()
    }
}

/// Little-endian unsigned integer of the payload's width: ids are 1–3
/// bytes, just wide enough for their value.
/// A value wider than four bytes reads as absent. For an object's own id
/// the caller reports what it then leaves out; a reference that wide is
/// dropped with no report of its own, since the object it names has an id
/// as wide and is reported.
pub(crate) fn uint(r: Option<Rec<'_>>) -> Option<u32> {
    let b = r?.data;
    (b.len() <= 4).then(|| b.iter().rev().fold(0u32, |v, &x| (v << 8) | x as u32))
}

/// The low byte of a stored value, which is what these fields hold.
fn low_byte(v: u32) -> u8 {
    let [low, ..] = v.to_le_bytes();
    low
}

/// The low two bytes of a stored value.
fn low_u16(v: u32) -> u16 {
    let [a, b, ..] = v.to_le_bytes();
    u16::from_le_bytes([a, b])
}

pub(crate) fn f64s<const N: usize>(r: Option<Rec<'_>>, at: usize) -> Result<[f64; N], Error> {
    let (values, _) = r
        .map(|r| r.data.as_chunks::<8>())
        .filter(|(values, rest)| values.len() == N && rest.is_empty())
        .ok_or_else(|| err(at, &format!("expected {N} f64 values")))?;
    let mut out = [0.0; N];
    for (v, bytes) in out.iter_mut().zip(values) {
        *v = f64::from_le_bytes(*bytes);
    }
    Ok(out)
}

pub(crate) fn text(r: Option<Rec<'_>>) -> String {
    r.map(Rec::text).unwrap_or_default()
}

// ---------------------------------------------------------------- tags

// Entity scaffolding.
const ENTITY: u16 = 0x05DC; // entity base: id (+ attributes)
const ENTITY_ATTRS: u16 = 0x05DD;
const ENTITY_ID: u16 = 0x05DE;
const DRAWING: u16 = 0x07D0; // drawing element: entity base + refs + flags
const DRAWING_MATERIAL: u16 = 0x07D1; // a face's FRONT material
const DRAWING_LAYER: u16 = 0x07D2;
const DRAWING_FLAGS: u16 = 0x07D3; // 0x01 hidden, 0x08 soft, 0x10 smooth
                                   // Entity containers (a definition's or the model's entities).
const ENTITIES: u16 = 0x1388;
const VERTICES: u16 = 0x1389;
const EDGES: u16 = 0x138A;
const FACES: u16 = 0x138B;
const COMPONENTS: u16 = 0x138C;
const GROUPS: u16 = 0x138D;
const IMAGES: u16 = 0x1390;
const GUIDE_LINES: u16 = 0x1391;
const GUIDE_POINTS: u16 = 0x1392;
const SECTION_PLANES: u16 = 0x1393;
const SECTION_PLANE: u16 = 0x445C; // §16.4: drawing element + plane + name + symbol
const SECTION_PLANE_EQ: u16 = 0x445D; // 4 f64: A, B, C, D
const ACTIVE_SECTION_PLANE: u16 = 0x1394; // id of the container's active plane, present only while one is active
const PLAIN_CURVES: u16 = 0x1396;
const ARC_CURVES: u16 = 0x1397;
const TEXTS: u16 = 0x1398;
const DIMENSIONS: u16 = 0x1399;
const ORDER: u16 = 0x138E; // packed ids of the top-level entities
                           // Geometry.
const VERTEX: u16 = 0x09C4;
const VERTEX_POINT: u16 = 0x09C5;
const EDGE: u16 = 0x0BB8;
const EDGE_START: u16 = 0x0BB9;
const EDGE_END: u16 = 0x0BBA;
const FACE: u16 = 0x0DAC;
const FACE_PLANE: u16 = 0x0DAD;
const FACE_LOOPS: u16 = 0x0DAE;
const FACE_BACK_MATERIAL: u16 = 0x0DAF;
const LOOP: u16 = 0x1194;
const LOOP_USES: u16 = 0x1195;
const EDGE_USE: u16 = 0x0FA0;
const EDGE_USE_EDGE: u16 = 0x0FA1;
const EDGE_USE_FORWARD: u16 = 0x0FA2;
const EDGE_CURVE: u16 = 0x0BBB; // the owning curve, when a member
const CURVE: u16 = 0x4A38;
const CURVE_MEMBERS: u16 = 0x4A39;
const CURVE_BYTE: u16 = 0x4A3A;
const CURVE_FIRST: u16 = 0x4A3B; // the curve's first edge
const CURVE_LAST: u16 = 0x4A3C; // the curve's last edge
const ARC_CURVE: u16 = 0x4C2C; // wraps a curve + the arc frame
const ARC_FRAME: u16 = 0x4C2D; // 16 f64: centre, normal, offset, x, y, radius, start, end
const GUIDE_BASE: u16 = 0x4268; // guide line / point base: a drawing element
const GUIDE_LINE: u16 = 0x4269;
const GUIDE_LINE_STIPPLE: u16 = 0x426B;
const GUIDE_LINE_GEOMETRY: u16 = 0x426A; // point, direction, bounds
const GUIDE_POINT: u16 = 0x426C;
const GUIDE_POINT_POINT: u16 = 0x426D;
const GUIDE_POINT_ANCHOR: u16 = 0x426E;
const GUIDE_POINT_FLAG: u16 = 0x426F;
const POLYLINES: u16 = 0x1395;
const POLYLINE: u16 = 0x4844;
const POLYLINE_POINTS: u16 = 0x4845;
const RADIAL_DIMENSIONS: u16 = 0x139A;
const RADIAL_DIMENSION: u16 = 0x5DC0;
const IMAGE_PLACEMENT: u16 = 0x1F40; // wraps one instance of an image definition
const SECTION_PLANE_NAME: u16 = 0x445E;
const SECTION_PLANE_SYMBOL: u16 = 0x445F;
// Instances.
const GROUP: u16 = 0x1D4C;
const INSTANCE: u16 = 0x1964;
const INSTANCE_NAME: u16 = 0x1965;
const INSTANCE_TRANSFORM: u16 = 0x1966;
const INSTANCE_DEFINITION: u16 = 0x1967;
// Definitions.
const DEFINITION: u16 = 0x157C;
const DEFINITION_GUID: u16 = 0x157D;
const DEFINITION_NAME: u16 = 0x157E;
// Attribute dictionaries and typed values.
const ATTR_ROOT: u16 = 0x36B1;
const ATTR_SET: u16 = 0x36B2;
const ATTR_PAIRS: u16 = 0x36B5;
const ATTR_KEY: u16 = 0x36B6;
const VALUE: u16 = 0x38A4;
const VALUE_INT: u16 = 0x38A7;
const VALUE_F64: u16 = 0x38A9;
const VALUE_BOOL: u16 = 0x38AA;
const VALUE_STRING: u16 = 0x38AD;
const VALUE_ARRAY: u16 = 0x38AE;
/// Fixed-size plain data: a time (seconds), eight bytes, a point or vector,
/// and a direction (three f64 each).
const VALUE_TIME: u16 = 0x38AC;
const VALUE_BYTES8: u16 = 0x38AF;
const VALUE_VECTOR: u16 = 0x38B4;
const VALUE_DIRECTION: u16 = 0x38B5;
const ATTR_DICTIONARY: u16 = 0x36B3;
/// The dictionaries a dictionary holds of its own (§16.8).
const ATTR_NESTED: u16 = 0x36B0;

/// A dictionary as read, with what of its records the model does not hold.
pub(crate) struct ReadDictionary {
    pub(crate) dictionary: crate::Dictionary,
    /// The payload of its nested block, empty where it has none.
    nested: Vec<u8>,
    /// The block holds records that the children do not.
    unknown: bool,
    /// The level of a dictionary below this one that was not read.
    cut: Option<usize>,
    /// The `(at, bytes)` of each flag record of this dictionary or of one
    /// nested in it that is longer than four bytes, read from its low four.
    long_flags: Vec<(usize, usize)>,
    /// The `(at, bytes)` of each value record of this dictionary or of one
    /// nested in it that is not read (a type this reader does not know,
    /// or a payload of the wrong size): the entry holds `Nil`.
    unread_values: Vec<(usize, usize)>,
}

/// The dictionaries of one owner as read.
pub(crate) type Dicts = Vec<ReadDictionary>;
const ATTR_NAME: u16 = 0x36B4;
const ATTR_TAIL: u16 = 0x36B7;
const OPTION_PAIRS: u16 = 0x61AC;
const OPTION_KEY: u16 = 0x61AD;
// Face texture placement (inside the face's attribute set).
const TEXTURE: u16 = 0x2710;
/// The empty record a texture placement starts with.
const TEXTURE_HEAD: u16 = 0x36B0;
const TEXTURE_FRONT: u16 = 0x2711;
const TEXTURE_BACK: u16 = 0x2712;
const TEXTURE_SIDE: u16 = 0x2713;
const TEXTURE_FLAGS: u16 = 0x2714;
const TEXTURE_MATRIX: u16 = 0x2715;
const TEXTURE_EXTRA: u16 = 0x2716;
const TEXTURE_PINS: u16 = 0x2717;
const TEXTURE_PIN: u16 = 0x2718;
const TEXTURE_PIN_ANCHOR: u16 = 0x2719;
const TEXTURE_PIN_FACE: u16 = 0x271A;
// Model sections.
const MATERIALS: u16 = 0x01F7;
const LAYERS: u16 = 0x01F8;
const DEFINITIONS: u16 = 0x01F9;
const ROOT: u16 = 0x01F6;

/// A full circle is stored with equal start and end angles by 2017 and
/// by some 2026 saves, and as start + 2π by others; both readers report
/// the latter.
pub(crate) fn full_circle_end(start: f64, end: f64) -> f64 {
    if end == start {
        start + std::f64::consts::TAU
    } else {
        end
    }
}

pub(crate) fn entity_id(n: &Node<'_>) -> Result<u32, Error> {
    let e = n.need(ENTITY)?;
    uint(e.get(ENTITY_ID)).ok_or_else(|| err(e.at, "entity without an id"))
}

/// Whether an entity carries an id record that `entity_id` cannot read,
/// because it is wider than four bytes. An entity with no id record is not
/// this case. Call it when `entity_id` has failed.
pub(crate) fn id_too_wide(n: &Node<'_>) -> bool {
    n.node(ENTITY)
        .ok()
        .flatten()
        .and_then(|e| e.get(ENTITY_ID))
        .is_some()
}

/// The 0x07d0 header of a drawing element.
struct Drawing<'a> {
    id: u32,
    material: Option<u32>,
    layer: Option<u32>,
    flags: u8,
    attrs: Option<Rec<'a>>,
}

fn drawing<'a>(n: &Node<'a>) -> Result<Drawing<'a>, Error> {
    let h = n.need(DRAWING)?;
    let e = h.need(ENTITY)?;
    let flags = low_byte(uint(h.get(DRAWING_FLAGS)).unwrap_or(0));
    Ok(Drawing {
        id: uint(e.get(ENTITY_ID)).ok_or_else(|| err(e.at, "entity without an id"))?,
        material: uint(h.get(DRAWING_MATERIAL)),
        layer: uint(h.get(DRAWING_LAYER)),
        flags,
        attrs: e.get(ENTITY_ATTRS),
    })
}

/// A packed id list: repeated `<width:u8> <id: width bytes LE>`.
/// The ids of a packed id list: each a length byte, then that many bytes,
/// little-endian.
fn packed_ids(r: Rec<'_>) -> Vec<u64> {
    let b = r.data;
    let mut out = Vec::new();
    // An id of no bytes takes one byte.
    if r.budget.charge(b.len()).is_err() || r.budget.reserve_of::<u64>(id_list(b)).is_err() {
        return out;
    }
    let mut rest = b;
    while let Some((&w, tail)) = rest.split_first() {
        let Some((v, after)) = tail.split_at_checked(usize::from(w)) else {
            break;
        };
        out.push(v.iter().rev().fold(0u64, |a, &x| (a << 8) | x as u64));
        rest = after;
    }
    out
}

/// The first and last edge a curve record names, by id.
fn stored_ends(c: &Node<'_>) -> Option<[u32; 2]> {
    Some([uint(c.get(CURVE_FIRST))?, uint(c.get(CURVE_LAST))?])
}

pub(crate) fn id_list(b: &[u8]) -> usize {
    let (mut n, mut rest) = (0usize, b);
    while let Some((&w, tail)) = rest.split_first() {
        // An id cut short still counts, and ends the list.
        rest = tail.get(usize::from(w)..).unwrap_or_default();
        n = n.saturating_add(1);
    }
    n
}

// ---------------------------------------------------------------- materials

/// The offset of the `>` that ends the start tag `s` begins (or sits
/// inside), skipping any `>` within a quoted attribute value.
pub(crate) fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (None, '>') => return Some(i),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            _ => {}
        }
    }
    None
}

/// The attributes of the first `<prefix …>` start tag in `xml`.
pub(crate) fn xml_attrs(xml: &str, prefix: &str) -> Option<HashMap<String, String>> {
    let start = xml.find(prefix)?.checked_add(prefix.len())?;
    let after = xml.get(start..)?;
    let mut rest = after.get(..tag_end(after)?)?;
    let mut out = HashMap::new();
    while let Some((key, tail)) = rest.split_once("=\"") {
        let (value, after) = tail.split_once('"')?;
        out.insert(key.trim().to_string(), unescape(value));
        rest = after;
    }
    Some(out)
}

/// Charge `budget` for the attributes `xml` can hold, each a key and a value
/// in a map: of five bytes, one can take over a hundred.
pub(crate) fn charge_attributes(xml: &str, budget: &Budget) -> Result<(), Error> {
    budget.charge(xml.len())?;
    let count = xml.matches("=\"").count();
    budget.reserve_of::<[(String, String); 2]>(count)?;
    budget.reserve(xml.len())
}

pub(crate) fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some((before, tail)) = rest.split_once('&') {
        out.push_str(before);
        let Some((ent, after)) = tail.split_once(';') else {
            out.push('&');
            out.push_str(tail);
            return out;
        };
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => ent
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => out.push(c),
            None => {
                out.push('&');
                out.push_str(ent);
                out.push(';');
            }
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// A layer as read: its id and its color material's, the layer, and the
/// color material's preview, folder and what it stores beside its color,
/// with whether it is textured.
type ReadLayer = (
    [u32; 2],
    Layer,
    Option<Vec<u8>>,
    Option<String>,
    (Option<LayerColour>, Option<(MaterialXml, bool)>),
);

// bound: a cast from a float saturates and takes NaN to 0, which is meant.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn float_u8(x: f64) -> u8 {
    x as u8
}

// bound: a cast from a float saturates and takes NaN to 0, which is meant.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn float_u32(x: f64) -> u32 {
    x as u32
}

/// A material record (0x32c8) plus its `materials/<folder>/material.xml`.
/// The record's name is the archive folder; the XML keeps the original
/// name (2017's unnamed `*N` materials live in folder `_N`).
///
/// A missing XML (the material then reads as unnamed-color black) or a
/// missing texture image is recorded in `diags`, never silent.
/// The owner of each slot path given as a whole entry name: the name of
/// the material in whose folder, as the file names it, it lies.
fn slot_owners(
    features: &crate::features::Features,
    materials: &[Material],
    folders: &HashMap<String, usize>,
    budget: &Budget,
) -> BTreeMap<String, String> {
    features
        .material_pbr
        .iter()
        .flat_map(|(_, p)| {
            crate::archive_build_features::slots_of(p)
                .into_iter()
                .flatten()
        })
        .filter_map(|t| {
            let (folder, _) = crate::archive_build_features::member_of(&t.path)?;
            let (Material::Solid { name, .. } | Material::Textured { name, .. }) =
                materials.get(*folders.get(folder)?)?;
            // Any number of slots can name one material.
            budget.copy(t.path.len().saturating_add(name.len())).ok()?;
            Some((t.path.clone(), name.clone()))
        })
        .collect()
}

fn material(
    zip: &dyn Entries,
    rec: &Node<'_>,
    diags: &mut Vec<Diagnostic>,
) -> Result<ReadMaterial, Error> {
    let id = entity_id(rec)?;
    let folder = text(rec.get(0x32CC));
    let entry = format!("materials/{folder}/material.xml");
    // A document that is not UTF-8 is read from its lossy text, and its
    // dictionary block is not one to write back.
    let mut as_read = true;
    let xml = match zip.read(&entry)? {
        Some(b) => String::from_utf8(b).unwrap_or_else(|e| {
            as_read = false;
            diags.push(Diagnostic::Skipped {
                class: "material.xml bytes that are not UTF-8".into(),
                at: rec.at,
                bytes: rec.len,
            });
            String::from_utf8_lossy(e.as_bytes()).into_owned()
        }),
        None => {
            diags.push(Diagnostic::Skipped {
                class: entry,
                at: rec.at,
                bytes: rec.len,
            });
            String::new()
        }
    };
    // The dictionaries' text is free, so the rest is read without them.
    let (xml, block) = crate::matdict::split(&xml, zip.budget());
    let dictionaries = match &block {
        Ok(Some(b)) => as_read.then(|| b.text.to_string()),
        _ => None,
    };
    let unread = |what: &str| Diagnostic::Skipped {
        class: format!("material.xml attribute {what}"),
        at: rec.at,
        bytes: rec.len,
    };
    let block = match block {
        Ok(Some(b)) => {
            diags.extend(b.unread.iter().map(|w| unread(w)));
            diags.extend(b.ignored.iter().map(|name| Diagnostic::Skipped {
                class: format!("material.xml element {name}"),
                at: rec.at,
                bytes: rec.len,
            }));
            Some((
                b.dictionaries,
                crate::carried::MaterialBlock {
                    text: as_read.then(|| b.text.to_string()),
                    unread: b.unread.len().saturating_add(b.ignored.len()),
                    // Counted with the record's dictionaries.
                    held: 0,
                },
                b.cut,
            ))
        }
        Ok(None) => None,
        Err(()) => {
            diags.push(unread("dictionaries that do not close"));
            None
        }
    };
    // The attributes, the names and paths made of them, and the block kept.
    charge_attributes(&xml, zip.budget())?;
    (zip.budget()).reserve(xml.len().saturating_add(folder.len()).saturating_mul(4))?;
    let a = xml_attrs(&xml, "<mat:material").unwrap_or_default();
    let name = a.get("name").cloned().unwrap_or(folder.clone());
    let num = |k: &str| a.get(k).and_then(|v| v.parse::<f64>().ok());
    // `trans` is the transparency (§16.6): 0.8 on a material SketchUp
    // shows at 20% opacity.
    let opacity = if a.get("useTrans").map(String::as_str) == Some("1") {
        num("trans").map_or(1.0, |t| ((1.0 - t) * 1e4).round() / 1e4)
    } else {
        1.0
    };
    let byte = |k: &str| float_u8(num(k).unwrap_or(0.0));
    let rgb = [byte("colorRed"), byte("colorGreen"), byte("colorBlue")];
    let has_texture = a.get("hasTexture").map(String::as_str) == Some("1");
    let t = xml_attrs(&xml, "<mat:texture");
    let transparency = num("trans")
        .filter(|t| t.is_finite())
        .map(|value| Transparency {
            value,
            flag: a
                .get("useTrans")
                .and_then(|v| v.parse::<u8>().ok())
                .unwrap_or(0),
        });
    let mut source = MaterialSource {
        stored: transparency,
        image: None,
        stream_places: None,
    };
    let m = match (has_texture, t) {
        (true, Some(t)) => {
            // A colourised texture (type 2) holds its tint in the colour
            // attributes and the image's average in `avgColor` (packed
            // 0xAABBGGRR). For any other, `avgColor` is the average and
            // the attributes are the material's colour, as the two places
            // of a stream file's record are.
            let colorized = a.get("type").map(String::as_str) == Some("2");
            let image_average = t
                .get("avgColor")
                .and_then(|v| v.parse::<u32>().ok())
                .map(|c| c.to_le_bytes());
            let color = [rgb[0], rgb[1], rgb[2], 255];
            // A document without the attributes states no color.
            let stated = ["colorRed", "colorGreen", "colorBlue"]
                .iter()
                .any(|&k| a.contains_key(k));
            let color = stated.then_some(color);
            let (avg_rgba, texture_avg_rgba) = if colorized {
                (color, image_average)
            } else {
                (image_average, color)
            };
            // The image path is folder-relative ("./x.jpg"), or rooted
            // ("materials/<other>/x.jpg") when another material owns it.
            let img = xml_attrs(&xml, "<mat:image ").unwrap_or_default();
            let path = match img.get("path") {
                Some(p) => match p.strip_prefix("./") {
                    Some(own) => format!("materials/{folder}/{own}"),
                    None => p.clone(),
                },
                None => format!(
                    "materials/{folder}/{}",
                    t.get("textureFilename").map(String::as_str).unwrap_or("")
                ),
            };
            let file_name = img
                .get("file_name")
                .map(String::as_str)
                .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(&path));
            source.image = Some(ImageSource {
                path: path.clone(),
                file_name: file_name.to_string(),
                own: path.starts_with(&format!("materials/{folder}/")),
            });
            let size = |k: &str| t.get(k).and_then(|v| v.parse::<f64>().ok());
            let image_bytes = zip.read(&path)?;
            if image_bytes.is_none() {
                diags.push(Diagnostic::UnresolvedSharedTexture { count: 1 });
            }
            Material::Textured {
                name,
                texture: t.get("textureFilename").cloned(),
                applied_size_in: size("xScale").zip(size("yScale")),
                jpeg_quality: uint(rec.get(0x32CD)),
                image_bytes,
                avg_rgba,
                colorized,
                texture_avg_rgba,
                colorize_type: float_u32(num("colorizeType").unwrap_or(0.0)),
                opacity,
            }
        }
        _ => Material::Solid {
            name,
            rgba: [rgb[0], rgb[1], rgb[2], float_u8(opacity * 255.0)],
            opacity,
            colorize_type: float_u32(num("colorizeType").unwrap_or(0.0)),
        },
    };
    // What a layer color's material stores beside its color (§16.6).
    let stored = num("trans")
        .filter(|t| t.is_finite())
        .map(|opacity| LayerColour {
            opacity,
            flag: a
                .get("useTrans")
                .and_then(|v| v.parse::<u8>().ok())
                .unwrap_or(0),
            promo: a.get("pbrPromoState").and_then(|v| v.parse::<u32>().ok()),
        });
    let held = |k: &str| a.get(k).cloned();
    let pbr = xml.find("<mat:pbrMR").and_then(|start| {
        const END: &str = "</mat:pbrMR>";
        let tail = xml.get(start..)?;
        let len = tail.find(END)?.checked_add(END.len())?;
        tail.get(..len).map(str::to_string)
    });
    let constants = MaterialXml {
        kind: held("type"),
        has_texture: held("hasTexture"),
        colorize_type: held("colorizeType"),
        workflow: held("workflow"),
        image_id: xml_attrs(&xml, "<mat:image ").and_then(|mut i| i.remove("id")),
        pbr,
        dictionaries,
    };
    Ok((id, m, block, source, stored, constants))
}

/// A material record as read: its id, the material, the dictionaries of
/// its document, what else is kept for writing it again, and what a layer
/// color's material keeps.
type ReadMaterial = (
    u32,
    Material,
    Option<MaterialDictionaries>,
    MaterialSource,
    Option<LayerColour>,
    MaterialXml,
);

/// The member a material record's preview (`0x32ce > 0x2134`) names.
/// One that cannot be had is recorded in `diags`.
fn material_preview(
    zip: &dyn Entries,
    rec: &Node<'_>,
    diags: &mut Vec<Diagnostic>,
) -> Option<Vec<u8>> {
    let item = rec.get(0x32CE)?;
    let path = Node::of(item).ok().map(|n| text(n.get(0x2134)));
    let member = path.as_deref().and_then(|p| zip.read(p).ok().flatten());
    if member.is_none() {
        diags.push(Diagnostic::Skipped {
            class: path.unwrap_or_else(|| "material preview".into()),
            at: rec.at,
            bytes: rec.len,
        });
    }
    member
}

/// The dictionaries a material's document holds, and the block's text.
type MaterialDictionaries = (
    Vec<crate::Dictionary>,
    crate::carried::MaterialBlock,
    Option<usize>,
);

// ---------------------------------------------------------------- entities

/// The 1-based u16 slot of the entry that follows `len` entries; `None`
/// once the 65,535 slots a face or an entity can name are taken (the
/// entry is then skipped, never given a wrapped slot).
pub(crate) fn slot_of(len: usize) -> Option<u16> {
    len.checked_add(1).and_then(|n| u16::try_from(n).ok())
}

/// Dense u16 slots for 2026 ids (which exceed u16 on large models), so
/// materials and layers link through the same slot tables as stream-container files.
pub(crate) struct Slots {
    material: HashMap<u32, u16>,
    layer: HashMap<u32, u16>,
    definition_name: HashMap<u32, String>,
    /// Hatch pattern id -> index in `Features::hatch_patterns`.
    hatch: HashMap<u32, usize>,
}

impl Slots {
    fn material(&self, id: Option<u32>) -> Option<u16> {
        id.and_then(|i| self.material.get(&i).copied())
    }
    fn layer(&self, id: Option<u32>) -> u16 {
        id.and_then(|i| self.layer.get(&i).copied()).unwrap_or(0)
    }
    /// The layer slot, the material slot and the hidden flag of the
    /// drawing element whose header `n` holds (§16.4).
    pub(crate) fn drawn(&self, n: &Node<'_>) -> Result<(u16, Option<u16>, bool), Error> {
        let h = drawing(n)?;
        Ok((
            self.layer(h.layer),
            self.material(h.material),
            h.flags & 0x01 != 0,
        ))
    }
    /// Whether that element casts and receives shadows, and the bits of its
    /// flags the model does not name (§16.4).
    pub(crate) fn shadows(&self, n: &Node<'_>) -> Result<(bool, bool, u8), Error> {
        let h = drawing(n)?;
        let unnamed = h.flags & !DRAWN_BITS;
        Ok((h.flags & 0x02 != 0, h.flags & 0x04 != 0, unnamed))
    }
}

/// A texture placement and its record `0x36b0`.
type ReadTexture<'a> = (FaceTexture, Option<Rec<'a>>);

/// The texture placements of the face or the edge whose attribute record is
/// `attrs`, in file order, each read by itself.
fn textures(attrs: Option<Rec<'_>>) -> Result<Vec<Result<ReadTexture<'_>, Error>>, Error> {
    let Some(a) = attrs else {
        return Ok(Vec::new());
    };
    let set = match Node::of(a)?.node(ATTR_ROOT)? {
        Some(root) => root.node(ATTR_SET)?,
        None => None,
    };
    let Some(set) = set else {
        return Ok(Vec::new());
    };
    Ok(set
        .all(TEXTURE)
        .map(|r| Node::of(r).and_then(|t| texture(&t)))
        .collect())
}

fn texture<'a>(t: &Node<'a>) -> Result<ReadTexture<'a>, Error> {
    type Side = ([f64; 9], [f64; 3], Vec<[f64; 4]>, u32);
    let side = |tag: u16| -> Result<Side, Error> {
        let Some(s) = t.node(tag)?.map(|n| n.need(TEXTURE_SIDE)).transpose()? else {
            return Ok(([0.0; 9], [0.0; 3], Vec::new(), 0));
        };
        let mut pins = Vec::new();
        if let Some(pl) = s.node(TEXTURE_PINS)? {
            for p in pl.nodes(TEXTURE_PIN)? {
                let a: [f64; 2] = f64s(p.get(TEXTURE_PIN_ANCHOR), p.at)?;
                let f: [f64; 2] = f64s(p.get(TEXTURE_PIN_FACE), p.at)?;
                pins.push([a[0], a[1], f[0], f[1]]);
            }
        }
        Ok((
            f64s(s.get(TEXTURE_MATRIX), s.at)?,
            f64s(s.get(TEXTURE_EXTRA), s.at)?,
            pins,
            uint(s.get(TEXTURE_FLAGS)).unwrap_or(0),
        ))
    };
    let (front, front_extra, front_pins, ff) = side(TEXTURE_FRONT)?;
    let (back, back_extra, back_pins, bf) = side(TEXTURE_BACK)?;
    let placement = FaceTexture {
        front,
        back,
        front_extra,
        back_extra,
        front_pins,
        back_pins,
        flags: [ff, bf],
    };
    Ok((placement, t.get(TEXTURE_HEAD)))
}

/// The texture placements of `holder`, the face or the edge at `ordinal` of
/// its container, for the model. A record that does not read is left out with
/// a diagnostic; so are all of them where the attribute record does not.
fn placements(
    kind: EntityKind,
    ordinal: usize,
    holder: &Node<'_>,
    attrs: Option<Rec<'_>>,
    odds: &mut Odds,
    diags: &mut Vec<Diagnostic>,
) -> Vec<FaceTexture> {
    let mut skipped = || {
        let class = match kind {
            EntityKind::Edge => "edge texture",
            _ => "face texture",
        };
        diags.push(Diagnostic::Skipped {
            class: class.into(),
            at: holder.at,
            bytes: holder.len,
        });
    };
    let Ok(read) = textures(attrs) else {
        skipped();
        return Vec::new();
    };
    let mut out = Vec::with_capacity(read.len());
    for one in read {
        let Ok((t, head)) = one else {
            skipped();
            continue;
        };
        if let Some(r) = head.filter(|r| r.data != usual(EntityKind::Face, TEXTURE_HEAD)) {
            odd_placement(odds, kind, ordinal, out.len(), r);
        }
        out.push(t);
    }
    out
}

/// The placement an instance record (`0x1964`) holds.
fn placement(x: &Node<'_>, is_group: bool, s: &Slots) -> Result<PlacedInstance, Error> {
    let h = drawing(x)?;
    let defref = uint(x.get(INSTANCE_DEFINITION))
        .ok_or_else(|| err(x.at, "instance without a definition"))?;
    let t: [f64; 13] = f64s(x.get(INSTANCE_TRANSFORM), x.at)?;
    Ok(PlacedInstance {
        pid: h.id,
        slot: None,
        defref,
        transform: t,
        is_group,
        material: s.material(h.material).unwrap_or(0),
        hidden: h.flags & 0x01 != 0,
        layer: s.layer(h.layer),
        guid: x.get(0x1968).map(Rec::hex).unwrap_or_default(),
        casts_shadows: h.flags & 0x02 != 0,
        receives_shadows: h.flags & 0x04 != 0,
        locked: h.flags & 0x20 != 0,
    })
}

/// The snaps list (`0x139d`) and a snap's records (§16.19).
const SNAPS: u16 = 0x139D;
const SNAP: u16 = 0x7530;
const SNAP_POSITION: u16 = 0x7531;
const SNAP_NORMAL: u16 = 0x7532;
const SNAP_THIRD_AXIS: u16 = 0x7533;
const SNAP_X_AXIS: u16 = 0x7534;
const SNAP_KIND: u16 = 0x7535;
/// The wrapper of a procedure's result in an entity container, and the
/// record inside it that holds an entity container of its own.
const PROCEDURE_RESULT: u16 = 0x13A4;
const PROCEDURE_RESULT_ENTITIES: u16 = 0x13EC;
/// The empty record of an entity container that some builds write.
const CHILD_MARKER_RECORD: u16 = 0x139E;

/// The placements in the wrapper `w` (`0x13a4 > 0x13ec > 0x1388`). The
/// inner container holds a bare drawing header, the placements and the
/// container's usual bookkeeping; anything else is recorded. Their values
/// count on from `first`, the number of the container's own placements.
fn procedure_results(
    w: Rec<'_>,
    s: &Slots,
    first: usize,
    odds: &mut Odds,
    diags: &mut Vec<Diagnostic>,
) -> Result<Vec<PlacedInstance>, Error> {
    const INNER: &[u16] = &[
        DRAWING, COMPONENTS, GROUPS, ORDER, 0x139B, 0x139E, 0x139F, 0x13A0,
    ];
    let w = Node::of(w)?;
    report_unknown(&w, &[PROCEDURE_RESULT_ENTITIES], "procedure result", diags);
    let mut out = Vec::new();
    let mut ordinal = first;
    let mut place = |x: &Node<'_>, is_group: bool| -> Result<(), Error> {
        let p = placement(x, is_group, s)?;
        // One that names no definition is not taken into the model.
        if s.definition_name.contains_key(&p.defref) {
            let unnamed = drawing(x)?.flags & !INSTANCE_BITS;
            if unnamed != 0 {
                odd_bits(odds, EntityKind::Instance, ordinal, x, unnamed);
            }
            ordinal = ordinal.saturating_add(1);
        }
        w.budget.reserve_of::<PlacedInstance>(1)?;
        out.push(p);
        Ok(())
    };
    for e in w.nodes(PROCEDURE_RESULT_ENTITIES)? {
        report_unknown(&e, &[ENTITIES], "procedure result", diags);
        for inner in e.nodes(ENTITIES)? {
            report_unknown(&inner, INNER, "procedure result", diags);
            if let Some(pool) = pool(&inner, COMPONENTS, diags) {
                for x in pool.nodes(INSTANCE)? {
                    place(&x, false)?;
                }
            }
            if let Some(pool) = pool(&inner, GROUPS, diags) {
                for g in pool.nodes(GROUP)? {
                    place(&g.need(INSTANCE)?, true)?;
                }
            }
        }
    }
    Ok(out)
}

/// The snaps of an entity container.
fn snaps(
    n: &Node<'_>,
    odds: &mut Odds,
    diags: &mut Vec<Diagnostic>,
) -> Result<Vec<crate::Snap>, Error> {
    let mut out = Vec::new();
    let Some(list) = pool(n, SNAPS, diags) else {
        return Ok(out);
    };
    report_unknown(&list, &[SNAP], "snap list", diags);
    for sn in list.nodes(SNAP)? {
        report_unknown(
            &sn,
            &[
                DRAWING,
                SNAP_POSITION,
                SNAP_NORMAL,
                SNAP_THIRD_AXIS,
                SNAP_X_AXIS,
                SNAP_KIND,
            ],
            "snap",
            diags,
        );
        let flags = sn.need(DRAWING)?.get(DRAWING_FLAGS);
        if let Some(r) = flags.filter(|r| r.data != usual(EntityKind::Snap, FLAGS)) {
            odd_record(odds, EntityKind::Snap, out.len(), r);
        }
        let v = |tag: u16| f64s::<3>(sn.get(tag), sn.at);
        n.budget.reserve_of::<crate::Snap>(1)?;
        let position = v(SNAP_POSITION)?;
        let position_m = position.map(|x| x * M_PER_INCH);
        out.push(crate::Snap {
            twin: crate::twin::Twin::new(position, position_m),
            definition: None,
            pid: drawing(&sn)?.id,
            position_m,
            normal: v(SNAP_NORMAL)?,
            third_axis: v(SNAP_THIRD_AXIS)?,
            x_axis: v(SNAP_X_AXIS)?,
            kind: uint(sn.get(SNAP_KIND)).unwrap_or(0),
        });
    }
    Ok(out)
}

/// The id of an entity container, from its drawing header.
pub(crate) fn container_id(n: &Node<'_>) -> Option<u32> {
    drawing(n).ok().map(|h| h.id)
}

/// Everything the model needs from one entity container.
struct Built {
    run: GeometryRun,
    /// What each of the run's images holds beside its placement.
    image_own: Vec<crate::ImageOwn>,
    /// The texture placements of the edges that hold any, by the edge's
    /// place.
    edge_textures: Vec<(usize, Vec<FaceTexture>)>,
    /// (defref, instance record offset, name, placement) per instance.
    instances: Vec<(PlacedInstance, usize, String)>,
    /// The hatch pattern id of each of `instances` (`0x1969`), by position.
    instance_hatch: Vec<Option<u32>>,
    /// The snaps (`0x139d`), without the definition they belong to.
    snaps: Vec<crate::Snap>,
    /// The ids the entity list (`0x138e`) names, in order.
    order: Vec<u64>,
    /// The first and last edge each curve names (`0x4a3b`, `0x4a3c`), as
    /// places in the run's edges, by the curve's place.
    curve_ends: Vec<(usize, [usize; 2])>,
    /// The placements in the wrapper of a procedure's result (`0x13a4`).
    results: Vec<PlacedInstance>,
    guides: Vec<Guide>,
    /// The [`Planes::print`] and the plane of each face.
    planes: Vec<(u64, [f64; 4])>,
    /// The unnamed flag bits of each face that has any, by its place.
    face_bits: Vec<(usize, u8)>,
    /// The uses of each loop that the writer would not derive from its ring,
    /// in the order of a stream file.
    loop_uses: crate::carried::loop_uses::OddLoops,
    /// The box (`0x13a0`), inches.
    bounds: Option<[f64; 6]>,
    /// The payload of a box that is not six f64 values (R19.6).
    odd_box: OddBox,
    /// Of each arc curve: its place, the plane offset of its frame and
    /// whether its angles are stored equal.
    arcs: Vec<(usize, f64, bool)>,
    /// The dictionaries of the container's objects, by the owner they
    /// get once the run has its index.
    dictionaries: Vec<(RunOwner, Dicts)>,
    /// The values the writer emits otherwise.
    odds: Odds,
}

/// The payload of a box `0x13a0` that is not six f64 values.
type OddBox = Option<Vec<u8>>;

/// An owner inside one run, before the run's index is known.
#[derive(Clone, Copy)]
enum RunOwner {
    Face(usize),
    Edge(usize),
    Vertex(usize),
    Curve(usize),
    Instance(usize),
    SectionPlane(usize),
    GuidePoint(usize),
    Polyline(usize),
    Image(usize),
    /// Index into the run's own guides, which the model appends.
    Guide(usize),
}

impl RunOwner {
    /// The memory of the entity in the model, with what is kept to find it.
    fn row_size(self) -> usize {
        use std::mem::size_of;
        match self {
            RunOwner::Face(_) => size_of::<(MeshFace, FaceTexture, (u64, [f64; 4]), (u64, u8))>(),
            RunOwner::Edge(_) => size_of::<(MeshEdge, [u32; 3], (u32, usize))>(),
            RunOwner::Vertex(_) => size_of::<([[f64; 3]; 2], [u32; 3])>(),
            RunOwner::Curve(_) => size_of::<(crate::Curve, [usize; 8])>(),
            // The placement is held twice, beside the instance.
            RunOwner::Instance(_) => size_of::<([PlacedInstance; 2], Instance, [usize; 4])>(),
            RunOwner::SectionPlane(_) => size_of::<SectionPlane>(),
            RunOwner::GuidePoint(_) => size_of::<crate::GuidePoint>(),
            RunOwner::Polyline(_) => size_of::<crate::Polyline>(),
            RunOwner::Image(_) => size_of::<(crate::ImagePlacement, crate::ImageOwn)>(),
            RunOwner::Guide(_) => size_of::<Guide>(),
        }
    }

    fn owner(self, run: usize, first_guide: usize) -> crate::Owner {
        match self {
            RunOwner::Face(k) => crate::Owner::Face(run, k),
            RunOwner::Edge(k) => crate::Owner::Edge(run, k),
            RunOwner::Vertex(k) => crate::Owner::Vertex(run, k),
            RunOwner::Curve(k) => crate::Owner::Curve(run, k),
            RunOwner::Instance(k) => crate::Owner::Instance(run, k),
            RunOwner::SectionPlane(k) => crate::Owner::SectionPlane(run, k),
            RunOwner::GuidePoint(k) => crate::Owner::GuidePoint(run, k),
            RunOwner::Polyline(k) => crate::Owner::Polyline(run, k),
            RunOwner::Image(k) => crate::Owner::Image(run, k),
            RunOwner::Guide(k) => crate::Owner::Guide(first_guide.saturating_add(k)),
        }
    }
}

/// The entry the preview record `0x1585` of a definition names (§16.5).
fn thumbnail_entry_named(preview: &Node<'_>) -> Option<String> {
    let image = (preview.node(0x251C).ok().flatten())
        .and_then(|t| t.node(0x251E).ok().flatten())
        .and_then(|i| i.node(0x2328).ok().flatten())?;
    Some(text(image.get(0x232A))).filter(|p| !p.is_empty())
}

/// The entries the preview records of all definitions name.
fn thumbnail_entries_named(top: &Node<'_>) -> HashSet<String> {
    let mut out = HashSet::new();
    let lists = top.node(DEFINITIONS).ok().flatten();
    for list in lists.iter().flat_map(|l| l.all(0x1770)) {
        let list = Node::of_lenient(list).0.get(0x1771).map(Node::of_lenient);
        for definition in list.iter().flat_map(|(l, _)| l.all(DEFINITION)) {
            let preview = Node::of_lenient(definition).0.node(0x1585);
            out.extend(
                preview
                    .ok()
                    .flatten()
                    .and_then(|p| thumbnail_entry_named(&p)),
            );
        }
    }
    out
}

/// The attribute dictionaries of an entity's attribute record (§16.8):
/// `0x36b1 > 0x36b2 > 0x36b3`, each a name, alternating keys and typed
/// values, and a u32. A record that does not parse gives none.
pub(crate) fn read_dictionaries(attrs: Option<Rec<'_>>) -> Dicts {
    let Some(a) = attrs else { return Vec::new() };
    let Ok(a) = Node::of(a) else {
        return Vec::new();
    };
    let Ok(Some(root)) = a.node(ATTR_ROOT) else {
        return Vec::new();
    };
    let Ok(Some(set)) = root.node(ATTR_SET) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for d in set.all(ATTR_DICTIONARY) {
        if set.budget.reserve_of::<ReadDictionary>(1).is_err() {
            break;
        }
        let (mut unknown, mut cut, mut long_flags) = (false, None, Vec::new());
        let mut unread_values = Vec::new();
        let Some(dictionary) = read_dictionary(
            d,
            0,
            &mut unknown,
            &mut cut,
            &mut long_flags,
            &mut unread_values,
        ) else {
            continue;
        };
        let nested = child(d, ATTR_NESTED).map_or_else(Vec::new, Rec::to_vec);
        out.push(ReadDictionary {
            dictionary,
            nested,
            unknown,
            cut,
            long_flags,
            unread_values,
        });
    }
    out
}

/// The dictionaries of an owner's attribute record, for the owner's place in
/// the list of all: empty for a record whose `0x36b1` holds nothing, which
/// the carried values keep, and `None` for no dictionary otherwise.
pub(crate) fn owned_dictionaries(attrs: Option<Rec<'_>>) -> Option<Dicts> {
    let held = read_dictionaries(attrs);
    let root = || attrs.and_then(|a| child(a, ATTR_ROOT));
    (!held.is_empty() || root().is_some_and(|r| r.data.is_empty())).then_some(held)
}

/// The dictionary of one `0x36b3` record, `level` levels below those of
/// its owner, with the children its `0x36b0` holds. `unknown` is set for a
/// record inside that block that is not read, `cut` to the level of a
/// dictionary past [`MAX_NESTING`], and each flag record longer than four
/// bytes is added to `long_flags`, and each value record that is not read
/// to `unread_values`. `None` for a record that does not parse.
fn read_dictionary(
    d: Rec<'_>,
    level: usize,
    unknown: &mut bool,
    cut: &mut Option<usize>,
    long_flags: &mut Vec<(usize, usize)>,
    unread_values: &mut Vec<(usize, usize)>,
) -> Option<crate::Dictionary> {
    let d = Node::of(d).ok()?;
    let mut entries = Vec::new();
    // Something in the pairs that the entries do not hold; it counts only
    // inside a block.
    let mut odd = false;
    if let Some(pairs) = d.get(ATTR_PAIRS) {
        let kids = records(pairs.data, pairs.off, pairs.budget).ok()?;
        let mut key: Option<String> = None;
        for k in kids {
            if k.tag == ATTR_KEY {
                odd |= key.is_some();
                key = Some(k.text());
            } else if k.tag == VALUE {
                if let Some(key) = key.take() {
                    k.budget
                        .reserve_of::<((String, crate::Value), (usize, usize))>(1)
                        .ok()?;
                    let unread = value_unread(k, 0);
                    if unread {
                        unread_values.push((k.record_at(), k.record_len()));
                    }
                    odd |= unread;
                    entries.push((key, dictionary_value(k)));
                } else {
                    odd = true;
                }
            } else {
                odd = true;
            }
        }
        odd |= key.is_some();
    }
    *unknown |= odd && level > 0;
    // A flag longer than four bytes is read from its low four, and noted.
    let tail = d.get(ATTR_TAIL);
    if let Some(t) = tail.filter(|t| t.data.len() > 4) {
        long_flags.push((t.record_at(), t.record_len()));
    }
    let flag = tail.map_or(0, |t| {
        uint(Some(Rec {
            data: t.data.get(..4).unwrap_or(t.data),
            ..t
        }))
        .unwrap_or(0)
    });
    let children = match d.get(ATTR_NESTED) {
        Some(block) if !block.data.is_empty() => read_block(
            block,
            level.saturating_add(1),
            unknown,
            cut,
            long_flags,
            unread_values,
        ),
        _ => Vec::new(),
    };
    Some(crate::Dictionary {
        name: text(d.get(ATTR_NAME)),
        entries,
        flag,
        children,
    })
}

/// The dictionaries of a nested block, `0x05dc > 0x05dd > 0x36b1 > 0x36b2 >
/// 0x36b3`, at `level`.
fn read_block(
    block: Rec<'_>,
    level: usize,
    unknown: &mut bool,
    cut: &mut Option<usize>,
    long_flags: &mut Vec<(usize, usize)>,
    unread_values: &mut Vec<(usize, usize)>,
) -> Vec<crate::Dictionary> {
    let mut set = Some(block);
    for tag in [ENTITY, ENTITY_ATTRS, ATTR_ROOT, ATTR_SET] {
        set = set.and_then(|r| {
            let kids = match records(r.data, r.off, r.budget) {
                Ok(kids) => kids,
                // A payload that is not records is not a dictionary: it is
                // noted when it is lost, unlike an empty wrapper.
                Err(_) => {
                    *unknown |= !r.data.is_empty();
                    Vec::new()
                }
            };
            // A wrapper with nothing in it holds no dictionary.
            *unknown |= kids.len() > 1 || kids.first().is_some_and(|k| k.tag != tag);
            kids.into_iter().find(|k| k.tag == tag)
        });
    }
    let Some(set) = set else { return Vec::new() };
    let Ok(kids) = records(set.data, set.off, set.budget) else {
        *unknown = true;
        return Vec::new();
    };
    let mut out = Vec::new();
    for d in kids {
        if d.tag != ATTR_DICTIONARY {
            *unknown = true;
        } else if level > MAX_NESTING {
            *cut = Some(level);
        } else if set.budget.reserve_of::<crate::Dictionary>(1).is_err() {
            break;
        } else {
            let tags = [ATTR_NESTED, ATTR_NAME, ATTR_PAIRS, ATTR_TAIL];
            // One bit per known tag: an unknown tag or a second of a known
            // one is noted, in time linear in the number of records.
            let mut seen = [false; 4];
            for k in records(d.data, d.off, d.budget).unwrap_or_default() {
                match tags.iter().zip(&mut seen).find(|(&t, _)| t == k.tag) {
                    Some((_, seen)) => {
                        *unknown |= *seen;
                        *seen = true;
                    }
                    None => *unknown = true,
                }
            }
            match read_dictionary(d, level, unknown, cut, long_flags, unread_values) {
                Some(d) => out.push(d),
                // Of damage, or of a spent budget, which ends the read.
                None => *unknown = true,
            }
        }
    }
    out
}

/// A typed value record: one child naming the type, none for nil.
fn dictionary_value(r: Rec<'_>) -> crate::Value {
    dictionary_value_at(r, 0)
}

/// Arrays nest to `depth`; past 32 levels, hostile depth, a value reads
/// as nil.
fn dictionary_value_at(r: Rec<'_>, depth: u32) -> crate::Value {
    use crate::Value;
    if depth > 32 {
        return Value::Nil;
    }
    let Ok(kids) = records(r.data, r.off, r.budget) else {
        return Value::Nil;
    };
    let Some(v) = kids.first() else {
        return Value::Nil;
    };
    let b = v.data;
    match v.tag {
        VALUE_INT => {
            <[u8; 4]>::try_from(b).map_or(Value::Nil, |a| Value::Int(i32::from_le_bytes(a)))
        }
        VALUE_F64 => {
            <[u8; 8]>::try_from(b).map_or(Value::Nil, |a| Value::Double(f64::from_le_bytes(a)))
        }
        VALUE_BOOL => match b {
            [x] => Value::Bool(*x != 0),
            _ => Value::Nil,
        },
        VALUE_STRING => Value::Text(v.text()),
        VALUE_TIME => {
            <[u8; 4]>::try_from(b).map_or(Value::Nil, |a| Value::Time(u32::from_le_bytes(a)))
        }
        VALUE_BYTES8 => <[u8; 8]>::try_from(b).map_or(Value::Nil, Value::Bytes8),
        VALUE_VECTOR => f64_triple(b).map_or(Value::Nil, Value::Vector),
        VALUE_DIRECTION => f64_triple(b).map_or(Value::Nil, Value::Direction),
        VALUE_ARRAY => Value::Array(
            records(b, v.off, v.budget)
                .map(|items| {
                    items
                        .into_iter()
                        .filter(|i| i.tag == VALUE)
                        .take_while(|i| i.budget.reserve_of::<Value>(1).is_ok())
                        .map(|i| dictionary_value_at(i, depth.saturating_add(1)))
                        .collect()
                })
                .unwrap_or_default(),
        ),
        _ => Value::Nil,
    }
}

/// Whether the value record `r` holds something [`dictionary_value`] does
/// not take.
fn value_unread(r: Rec<'_>, depth: u32) -> bool {
    let Ok(kids) = records(r.data, r.off, r.budget) else {
        return true;
    };
    match kids[..] {
        [] => false,
        [v] if v.tag == VALUE_ARRAY => {
            depth >= 32
                || records(v.data, v.off, v.budget).map_or(true, |items| {
                    items
                        .into_iter()
                        .any(|i| i.tag != VALUE || value_unread(i, depth.saturating_add(1)))
                })
        }
        [_] => dictionary_value(r) == crate::Value::Nil,
        _ => true,
    }
}

/// Three little-endian f64 values, as a vector or a direction holds them.
pub(crate) fn f64_triple(b: &[u8]) -> Option<[f64; 3]> {
    match b.as_chunks::<8>() {
        ([x, y, z], []) => Some([*x, *y, *z].map(f64::from_le_bytes)),
        _ => None,
    }
}

/// The attribute record of a drawing element.
pub(crate) fn attrs_of_drawing<'a>(n: &Node<'a>) -> Option<Rec<'a>> {
    drawing(n).ok()?.attrs
}

/// The attribute record of an object that has an entity base.
pub(crate) fn attrs_of<'a>(n: &Node<'a>) -> Option<Rec<'a>> {
    n.get(ENTITY)
        .and_then(|e| Node::of(e).ok()?.get(ENTITY_ATTRS))
}

/// A place in a list of a run as the mesh holds it.
fn index_u32(n: usize, at: usize) -> Result<u32, Error> {
    u32::try_from(n).map_err(|_| err(at, "too many entities in one container"))
}

fn container(
    n: &Node<'_>,
    start: usize,
    end: usize,
    def: Option<u32>,
    s: &Slots,
    diags: &mut Vec<Diagnostic>,
) -> Result<Built, Error> {
    report_unknown(n, KNOWN_CONTAINER, "entity container", diags);
    // The unknown-record scan does not descend into these two pools.
    for (tag, item, where_) in [
        (POLYLINES, POLYLINE, "0x1395 child"),
        (RADIAL_DIMENSIONS, RADIAL_DIMENSION, "0x139a child"),
    ] {
        if let Some(r) = n.get(tag) {
            report_unknown(&Node::of_lenient(r).0, &[item], where_, diags);
        }
    }
    let mut odds = Odds::new();
    let mut owned: Vec<(RunOwner, Dicts)> = Vec::new();
    // Every entity comes by here once, before it is taken.
    let mut own = |owner: RunOwner, attrs: Option<Rec<'_>>| -> Result<(), Error> {
        n.budget.reserve(owner.row_size())?;
        if let Some(d) = owned_dictionaries(attrs) {
            n.budget.reserve_of::<(RunOwner, Dicts)>(1)?;
            owned.push((owner, d));
        }
        Ok(())
    };
    // Vertices, keyed by persistent id.
    let mut vindex: HashMap<u32, u32> = HashMap::new();
    let mut vertices = Vec::new();
    let mut vertices_in = Vec::new();
    let mut vertex_pids = Vec::new();
    if let Some(pool) = pool(n, VERTICES, diags) {
        for v in pool.nodes(VERTEX)? {
            let p: [f64; 3] = f64s(v.get(VERTEX_POINT), v.at)?;
            vindex.insert(entity_id(&v)?, index_u32(vertices.len(), v.at)?);
            own(RunOwner::Vertex(vertices.len()), attrs_of(&v))?;
            vertex_pids.push(entity_id(&v)?);
            // Same conversion as the 2017 mesh (× 0.0254), so both readers
            // produce bit-identical coordinates.
            vertices.push(p.map(|x| x * M_PER_INCH));
            vertices_in.push(p);
        }
    }
    let mut arcs = Vec::new();
    // Curves: the plain pool, then the arc pool (§16.4), indexed by id so
    // edges can name theirs.
    let mut curves = Vec::new();
    let mut curve_index: HashMap<u32, u32> = HashMap::new();
    let mut curve_members = Vec::new();
    // The edge ids each curve names first and last (C6).
    let mut end_ids: Vec<Option<[u32; 2]>> = Vec::new();
    let curve_byte = usual(EntityKind::Curve, CURVE_BYTE);
    let odd_byte = |c: &Node<'_>, ordinal: usize, odds: &mut Odds| {
        if let Some(r) = c.get(CURVE_BYTE).filter(|r| r.data != curve_byte) {
            odd_record(odds, EntityKind::Curve, ordinal, r);
        }
    };
    if let Some(pool) = pool(n, PLAIN_CURVES, diags) {
        for c in pool.nodes(CURVE)? {
            odd_byte(&c, curves.len(), &mut odds);
            let members = uint(c.get(CURVE_MEMBERS)).unwrap_or(0);
            own(RunOwner::Curve(curves.len()), attrs_of(&c))?;
            curve_index.insert(entity_id(&c)?, index_u32(curves.len(), c.at)?);
            end_ids.push(stored_ends(&c));
            curve_members.push(members);
            curves.push(crate::Curve {
                pid: entity_id(&c)?,
                members,
                arc: None,
            });
        }
    }
    if let Some(pool) = pool(n, ARC_CURVES, diags) {
        for a in pool.nodes(ARC_CURVE)? {
            let c = a.need(CURVE)?;
            let p: [f64; 16] = f64s(a.get(ARC_FRAME), a.at)?;
            odd_byte(&c, curves.len(), &mut odds);
            let m = |v: [f64; 3]| v.map(|x| x * M_PER_INCH);
            own(RunOwner::Curve(curves.len()), attrs_of(&c))?;
            curve_index.insert(entity_id(&c)?, index_u32(curves.len(), c.at)?);
            end_ids.push(stored_ends(&c));
            arcs.push((curves.len(), p[6], p[14] == p[15]));
            let (center, x, y) = (
                [p[0], p[1], p[2]],
                [p[7], p[8], p[9]],
                [p[10], p[11], p[12]],
            );
            let (center_m, x_axis_m, y_axis_m) = (m(center), m(x), m(y));
            let radius_m = p[13] * M_PER_INCH;
            let (start_rad, end_rad) = (p[14], full_circle_end(p[14], p[15]));
            curves.push(crate::Curve {
                pid: entity_id(&c)?,
                members: uint(c.get(CURVE_MEMBERS)).unwrap_or(0),
                arc: Some(crate::Arc {
                    twins: crate::twin::ArcTwins::read(
                        (center, center_m),
                        (x, x_axis_m),
                        (y, y_axis_m),
                        (p[13], radius_m),
                        ([p[14], p[15]], [start_rad, end_rad]),
                    ),
                    center_m,
                    normal: [p[3], p[4], p[5]],
                    x_axis_m,
                    y_axis_m,
                    radius_m,
                    start_rad,
                    end_rad,
                }),
            });
        }
    }
    let (mut con, mut sat) = (0usize, 0usize);
    let mut edges = Vec::new();
    let mut edge_textures = Vec::new();
    let mut ends: HashMap<u32, (u32, u32)> = HashMap::new();
    if let Some(pool) = pool(n, EDGES, diags) {
        for e in pool.nodes(EDGE)? {
            let h = drawing(&e)?;
            let (a, b) = (uint(e.get(EDGE_START)), uint(e.get(EDGE_END)));
            con = con.saturating_add(2);
            let (Some(a), Some(b)) = (
                a.and_then(|a| vindex.get(&a).copied()),
                b.and_then(|b| vindex.get(&b).copied()),
            ) else {
                // An edge whose ends do not resolve is dropped, recorded.
                diags.push(Diagnostic::Skipped {
                    class: "edge".into(),
                    at: e.at,
                    bytes: e.len,
                });
                continue;
            };
            sat = sat.saturating_add(2);
            ends.insert(h.id, (a, b));
            if h.flags & !EDGE_BITS != 0 {
                odd_bits(
                    &mut odds,
                    EntityKind::Edge,
                    edges.len(),
                    &e,
                    h.flags & !EDGE_BITS,
                );
            }
            own(RunOwner::Edge(edges.len()), h.attrs)?;
            let held = placements(EntityKind::Edge, edges.len(), &e, h.attrs, &mut odds, diags);
            if !held.is_empty() {
                edge_textures.push((edges.len(), held));
            }
            edges.push(MeshEdge {
                pid: h.id,
                v0: a,
                v1: b,
                soft: h.flags & 0x08 != 0,
                smooth: h.flags & 0x10 != 0,
                hidden: h.flags & 0x01 != 0,
                casts_shadows: h.flags & 0x02 != 0,
                receives_shadows: h.flags & 0x04 != 0,
                layer: s.layer(h.layer),
                material: s.material(h.material),
                curve: uint(e.get(EDGE_CURVE)).and_then(|c| curve_index.get(&c).copied()),
            });
        }
    }
    // The curve ends as places among the edges read: the first edge an id
    // names.
    let mut edge_at: HashMap<u32, usize> = HashMap::new();
    for (k, e) in edges.iter().enumerate() {
        edge_at.entry(e.pid).or_insert(k);
    }
    let curve_ends: Vec<(usize, [usize; 2])> = (end_ids.iter().enumerate())
        .filter_map(|(k, ids)| {
            let [a, b] = (*ids)?;
            Some((k, [*edge_at.get(&a)?, *edge_at.get(&b)?]))
        })
        .collect();
    let active_section = uint(n.get(ACTIVE_SECTION_PLANE));
    let mut sections = Vec::new();
    if let Some(pool) = pool(n, SECTION_PLANES, diags) {
        for sp in pool.nodes(SECTION_PLANE)? {
            let h = drawing(&sp)?;
            if h.flags & !DRAWN_BITS != 0 {
                let unnamed = h.flags & !DRAWN_BITS;
                odd_bits(
                    &mut odds,
                    EntityKind::SectionPlane,
                    sections.len(),
                    &sp,
                    unnamed,
                );
            }
            own(RunOwner::SectionPlane(sections.len()), h.attrs)?;
            sections.push(SectionPlane {
                pid: h.id,
                plane: f64s(sp.get(SECTION_PLANE_EQ), sp.at)?,
                hidden: h.flags & 0x01 != 0,
                casts_shadows: h.flags & 0x02 != 0,
                receives_shadows: h.flags & 0x04 != 0,
                layer: s.layer(h.layer),
                material: s.material(h.material),
                name: text(sp.get(SECTION_PLANE_NAME)),
                symbol: text(sp.get(SECTION_PLANE_SYMBOL)),
                hatch: uint(sp.get(crate::archive_read_features::SECTION_HATCH))
                    .and_then(|id| s.hatch.get(&id).copied()),
            });
        }
    }
    let (mut loops, mut uses) = (0usize, 0usize);
    let mut faces = Vec::new();
    let mut planes = Vec::new();
    let mut face_bits = Vec::new();
    let mut loop_uses = Vec::new();
    if let Some(pool) = pool(n, FACES, diags) {
        let by_ends = crate::stream_build::edges_by_ends(&edges);
        for f in pool.nodes(FACE)? {
            let h = drawing(&f)?;
            let plane: [f64; 4] = f64s(f.get(FACE_PLANE), f.at)?;
            let mut rings: Vec<Vec<u32>> = Vec::new();
            let mut whole = true;
            let mut held_uses = Vec::new();
            for lp in f.need(FACE_LOOPS)?.nodes(LOOP)? {
                loops = loops.saturating_add(1);
                // Of each use: the ends of its edge with its direction byte,
                // and the edge's id.
                let mut read = Vec::new();
                for u in lp.need(LOOP_USES)?.nodes(EDGE_USE)? {
                    uses = uses.saturating_add(1);
                    con = con.saturating_add(1);
                    let edge = uint(u.get(EDGE_USE_EDGE)).unwrap_or(0);
                    let Some(&(a, b)) = ends.get(&edge) else {
                        whole = false;
                        continue;
                    };
                    sat = sat.saturating_add(1);
                    let forward = uint(u.get(EDGE_USE_FORWARD)).unwrap_or(0) != 0;
                    read.push((([a, b], forward as u8), edge));
                }
                let (ends, ids): (Vec<_>, Vec<u32>) = read.into_iter().unzip();
                let ring = crate::mesh::ring_as_stored(&ends);
                whole &= ring.is_some();
                let mut ring = ring.unwrap_or_default();
                if !ring.is_empty() {
                    // Use `k` arrives at ring[k]; the ring found is of the
                    // vertices the uses start at.
                    ring.rotate_left(1);
                }
                // The place of each use's edge. An id two edges share may
                // name the other one.
                let named: Option<Vec<(u32, u8)>> = (ends.iter().zip(&ids))
                    .map(|(&([a, b], way), id)| {
                        let at = *edge_at.get(id)?;
                        let e: &MeshEdge = edges.get(at)?;
                        let at = u32::try_from(at).ok()?;
                        ([e.v0, e.v1] == [a, b]).then_some((at, way))
                    })
                    .collect();
                // The writer turns a ring that runs against the normal.
                let normal = [plane[0], plane[1], plane[2]];
                let turned = crate::archive_build::wound_against(
                    &ring,
                    !rings.is_empty(),
                    normal,
                    &vertices,
                );
                let held = named.filter(|n| {
                    turned || *n != crate::archive_build::derived_uses(&ring, &edges, &by_ends)
                });
                if let Some(mut held) = held {
                    // Held in the order of a stream file.
                    if !held.is_empty() {
                        held.rotate_left(1);
                    }
                    let place = u32::try_from(rings.len()).unwrap_or(u32::MAX);
                    held_uses.push((place, held));
                }
                rings.push(ring);
            }
            // A face with an unresolved edge use (or a degenerate loop) is
            // dropped whole, recorded — never emitted with a shortened ring.
            if !whole || rings.is_empty() {
                diags.push(Diagnostic::Skipped {
                    class: "face".into(),
                    at: f.at,
                    bytes: f.len,
                });
                continue;
            }
            // The loops as stored: the outer one first, counter-clockwise
            // about the normal, and the holes clockwise.
            let outer = rings.remove(0);
            own(RunOwner::Face(faces.len()), h.attrs)?;
            let face = MeshFace {
                pid: h.id,
                outer,
                holes: rings,
                normal: [plane[0], plane[1], plane[2]],
                front_material: s.material(h.material),
                back_material: s.material(uint(f.get(FACE_BACK_MATERIAL))),
                hidden: h.flags & 0x01 != 0,
                casts_shadows: h.flags & 0x02 != 0,
                receives_shadows: h.flags & 0x04 != 0,
                layer: s.layer(h.layer),
                textures: placements(EntityKind::Face, faces.len(), &f, h.attrs, &mut odds, diags)
                    .into(),
                held: Default::default(),
            };
            let print = Planes::print(&face, &vertices);
            planes.push((print, plane));
            loop_uses.extend(held_uses.into_iter().map(|(at, u)| (faces.len(), at, u)));
            // The bits of hidden and shadows are the model's own.
            if h.flags & !0x07 != 0 {
                face_bits.push((faces.len(), h.flags & !0x07));
            }
            faces.push(face);
        }
    }
    let mut instances = Vec::new();
    let mut instance_hatch = Vec::new();
    let mut placed = Vec::new();
    let mut place = |x: &Node<'_>, is_group: bool| -> Result<(), Error> {
        let h = drawing(x)?;
        let p = placement(x, is_group, s)?;
        con = con.saturating_add(1);
        sat = sat.saturating_add(usize::from(s.definition_name.contains_key(&p.defref)));
        if h.flags & !INSTANCE_BITS != 0 {
            let unnamed = h.flags & !INSTANCE_BITS;
            odd_bits(&mut odds, EntityKind::Instance, placed.len(), x, unnamed);
        }
        own(RunOwner::Instance(placed.len()), h.attrs)?;
        // Held in the run and by the instance, and once more in its row.
        n.budget.reserve(p.guid.len().saturating_mul(2))?;
        placed.push(p.clone());
        instances.push((p, x.at, text(x.get(INSTANCE_NAME))));
        instance_hatch.push(uint(x.get(crate::archive_read_features::INSTANCE_HATCH)));
        Ok(())
    };
    if let Some(pool) = pool(n, COMPONENTS, diags) {
        for x in pool.nodes(INSTANCE)? {
            place(&x, false)?;
        }
    }
    if let Some(pool) = pool(n, GROUPS, diags) {
        for g in pool.nodes(GROUP)? {
            place(&g.need(INSTANCE)?, true)?;
        }
    }
    let mut guides = Vec::new();
    if let Some(pool) = pool(n, GUIDE_LINES, diags) {
        for g in pool.nodes(GUIDE_LINE)? {
            let v: [f64; 8] = f64s(g.get(GUIDE_LINE_GEOMETRY), g.at)?;
            let (layer, material, hidden) = s.drawn(&g.need(GUIDE_BASE)?)?;
            let (casts_shadows, receives_shadows, unnamed) = s.shadows(&g.need(GUIDE_BASE)?)?;
            if unnamed != 0 {
                let base = g.need(GUIDE_BASE)?;
                odd_bits(&mut odds, EntityKind::Guide, guides.len(), &base, unnamed);
            }
            own(
                RunOwner::Guide(guides.len()),
                drawing(&g.need(GUIDE_BASE)?)?.attrs,
            )?;
            let point = [v[0], v[1], v[2]];
            let point_m = point.map(|x| x / INCH);
            guides.push(Guide {
                twin: Twin::new(point, point_m),
                layer,
                material,
                hidden,
                casts_shadows,
                receives_shadows,
                def_index: def.map(|d| d as usize),
                point_m,
                direction: [v[3], v[4], v[5]],
                pid: drawing(&g.need(GUIDE_BASE)?)?.id,
                bounds: [v[6], v[7]],
                stipple: uint(g.get(GUIDE_LINE_STIPPLE)).map_or(0xFFFF, low_u16),
            });
        }
    }
    let mut guide_points = Vec::new();
    if let Some(pool) = pool(n, GUIDE_POINTS, diags) {
        for g in pool.nodes(GUIDE_POINT)? {
            let p: [f64; 3] = f64s(g.get(GUIDE_POINT_POINT), g.at)?;
            let a: [f64; 3] = f64s(g.get(GUIDE_POINT_ANCHOR), g.at)?;
            let (layer, material, hidden) = s.drawn(&g.need(GUIDE_BASE)?)?;
            let (casts_shadows, receives_shadows, unnamed) = s.shadows(&g.need(GUIDE_BASE)?)?;
            if unnamed != 0 {
                let base = g.need(GUIDE_BASE)?;
                odd_bits(
                    &mut odds,
                    EntityKind::GuidePoint,
                    guide_points.len(),
                    &base,
                    unnamed,
                );
            }
            own(
                RunOwner::GuidePoint(guide_points.len()),
                drawing(&g.need(GUIDE_BASE)?)?.attrs,
            )?;
            let (point_m, anchor_m) = (p.map(|x| x * M_PER_INCH), a.map(|x| x * M_PER_INCH));
            guide_points.push(crate::GuidePoint {
                twins: GuidePointTwins::read((p, point_m), (a, anchor_m)),
                layer,
                material,
                hidden,
                casts_shadows,
                receives_shadows,
                pid: drawing(&g.need(GUIDE_BASE)?)?.id,
                point_m,
                anchor_m,
                flag: uint(g.get(GUIDE_POINT_FLAG)).map_or(1, low_byte),
            });
        }
    }
    let mut polylines = Vec::new();
    if let Some(pool) = pool(n, POLYLINES, diags) {
        for pl in pool.nodes(POLYLINE)? {
            let data = pl.get(POLYLINE_POINTS).map(|r| r.data).unwrap_or(&[]);
            if data.len() % 24 != 0 {
                return Err(err(pl.at, "polyline points are not whole 3-f64 points"));
            }
            // The points in inches and in meters, and the pair kept of them.
            n.budget.copy(data.len().saturating_mul(4))?;
            let points_in: Vec<[f64; 3]> = data
                .as_chunks::<24>()
                .0
                .iter()
                .filter_map(|c| f64_triple(c))
                .collect();
            let points_m: Vec<[f64; 3]> = points_in.iter().map(|p| p.map(|x| x / INCH)).collect();
            let (layer, material, hidden) = s.drawn(&pl)?;
            let (casts_shadows, receives_shadows, unnamed) = s.shadows(&pl)?;
            if unnamed != 0 {
                odd_bits(
                    &mut odds,
                    EntityKind::Polyline,
                    polylines.len(),
                    &pl,
                    unnamed,
                );
            }
            own(RunOwner::Polyline(polylines.len()), drawing(&pl)?.attrs)?;
            polylines.push(crate::Polyline {
                twin: PointTwins::new(&points_in, &points_m),
                pid: drawing(&pl)?.id,
                points_m,
                layer,
                material,
                hidden,
                casts_shadows,
                receives_shadows,
            });
        }
    }
    let mut image_own = Vec::new();
    let mut images = Vec::new();
    if let Some(pool) = pool(n, IMAGES, diags) {
        for im in pool.nodes(IMAGE_PLACEMENT)? {
            let x = im.need(INSTANCE)?;
            let h = drawing(&x)?;
            if h.flags & !INSTANCE_BITS != 0 {
                let unnamed = h.flags & !INSTANCE_BITS;
                odd_bits(&mut odds, EntityKind::Image, images.len(), &x, unnamed);
            }
            own(RunOwner::Image(images.len()), h.attrs)?;
            images.push(crate::ImagePlacement {
                pid: h.id,
                defref: uint(x.get(INSTANCE_DEFINITION))
                    .ok_or_else(|| err(x.at, "image placement without a definition"))?,
                transform: f64s(x.get(INSTANCE_TRANSFORM), x.at)?,
                hidden: h.flags & 0x01 != 0,
                layer: s.layer(h.layer),
                casts_shadows: h.flags & 0x02 != 0,
                receives_shadows: h.flags & 0x04 != 0,
            });
            // The name, GUID, paint and lock, as a placement's.
            image_own.push(crate::ImageOwn {
                name: text(x.get(INSTANCE_NAME)),
                guid: x.get(0x1968).map(Rec::hex).unwrap_or_default(),
                material: s.material(h.material).unwrap_or(0),
                locked: h.flags & 0x20 != 0,
            });
        }
    }
    // Relationships: pairs of entity ids (§16.4).
    let mut relationships = Vec::new();
    if let Some(rel) = n
        .node(0x139B)?
        .and_then(|x| x.node(0x639F).ok().flatten())
        .and_then(|x| x.node(0x63A0).ok().flatten())
    {
        for r in rel.nodes(0x639C)? {
            if let (Some(a), Some(b)) = (uint(r.get(0x639D)), uint(r.get(0x639E))) {
                relationships.push([a, b]);
            }
        }
    }
    let count = |tag: u16| -> Result<usize, Error> {
        Ok(n.get(tag)
            .map(|r| Node::of_lenient(r).0.kids.len())
            .unwrap_or(0))
    };
    let top = n.get(ORDER).map(|r| id_list(r.data)).unwrap_or(0);
    let snaps = snaps(n, &mut odds, diags)?;
    let results = match n.get(PROCEDURE_RESULT) {
        Some(w) => procedure_results(w, s, placed.len(), &mut odds, diags)?,
        None => Vec::new(),
    };
    Ok(Built {
        odds,
        face_bits,
        loop_uses,
        bounds: (n.get(0x13A0)).and_then(|r| f64s::<6>(Some(r), r.off).ok()),
        odd_box: (n.get(0x13A0))
            .filter(|r| r.data.len() != 48)
            .map(Rec::to_vec),
        planes,
        arcs,
        run: GeometryRun {
            start,
            end,
            sections,
            active_section,
            relationships,
            container_flags: uint(n.get(0x139F)).map(low_byte),
            top_level: top,
            frame: Some(top),
            def_index: def.map(|d| d as usize),
            topology: Topology {
                vertices: vertices.len(),
                edges: edges.len(),
                faces: faces.len(),
                loops,
                edge_uses: uses,
                curves: count(PLAIN_CURVES)?.saturating_add(count(ARC_CURVES)?),
                dimensions: count(DIMENSIONS)?,
                texts: count(TEXTS)?,
                section_planes: count(SECTION_PLANES)?,
                images_placed: count(IMAGES)?,
                construction_points: count(GUIDE_POINTS)?,
                radial_dimensions: count(RADIAL_DIMENSIONS)?,
                polylines: count(POLYLINES)?,
            },
            resolved: (sat, con),
            mesh: Mesh {
                vertices,
                vertex_pids,
                faces,
                edges,
                vertices_in,
            },
            placed,
            curve_members,
            curves,
            guide_points,
            polylines,
            images,
        },
        image_own,
        edge_textures,
        instances,
        instance_hatch,
        snaps,
        order: n.get(ORDER).map(packed_ids).unwrap_or_default(),
        curve_ends,
        results,
        guides,
        dictionaries: owned,
    })
}

// ---------------------------------------------------------------- attributes

/// A typed value holds exactly one child record naming its type.
fn typed_value(r: Rec<'_>) -> Result<Option<AttrValue>, Error> {
    let Some(v) = records(r.data, r.off, r.budget)?.first().copied() else {
        return Ok(None);
    };
    let b = v.data;
    Ok(match v.tag {
        VALUE_INT => <[u8; 4]>::try_from(b)
            .ok()
            .map(|a| AttrValue::Int(i32::from_le_bytes(a))),
        VALUE_F64 => <[u8; 8]>::try_from(b)
            .ok()
            .map(|a| AttrValue::F64(f64::from_le_bytes(a))),
        VALUE_BOOL => match b {
            [x] => Some(AttrValue::Bool(*x != 0)),
            _ => None,
        },
        _ => None,
    })
}

/// Alternating option-key / 0x38a4 typed-value records; the int, f64 and
/// bool values surface (the same value kinds as the 2017 path).
fn key_values(r: Rec<'_>, out: &mut Vec<Attribute>) -> Result<(), Error> {
    let mut key: Option<String> = None;
    for k in records(r.data, r.off, r.budget)? {
        if k.tag == OPTION_KEY {
            key = Some(k.text());
        } else if k.tag == VALUE {
            if let (Some(key), Some(value)) = (key.take(), typed_value(k)?) {
                k.budget.reserve_of::<Attribute>(1)?;
                out.push(Attribute { key, value });
            }
        }
    }
    Ok(())
}

/// Collect the model option sets (0x61ac) from `r`'s subtree, in document
/// order. Attribute dictionaries (0x36b1) are not entered. Descends only
/// through container records: payloads that do not tile as records (numeric
/// leaves) are skipped. Depth-limited: a crafted file must not exhaust the
/// stack.
fn attributes(r: Rec<'_>, out: &mut Vec<Attribute>, depth: u32) -> Result<(), Error> {
    if depth > 24 {
        return Ok(());
    }
    match r.tag {
        ATTR_ROOT => return Ok(()),
        OPTION_PAIRS => return key_values(r, out),
        VERTEX_POINT | FACE_PLANE | INSTANCE_TRANSFORM | TEXTURE_MATRIX | TEXTURE_EXTRA
        | GUIDE_LINE_GEOMETRY | DEFINITION_GUID => return Ok(()),
        _ => {}
    }
    if r.data.len() < 6 {
        return Ok(());
    }
    let Ok(kids) = records(r.data, r.off, r.budget) else {
        return Ok(());
    };
    if kids.iter().any(|k| k.tag == 0) {
        return Ok(()); // zero bytes that merely tile; not a container
    }
    for k in kids {
        attributes(k, out, depth.saturating_add(1))?;
    }
    Ok(())
}

fn child(r: Rec<'_>, tag: u16) -> Option<Rec<'_>> {
    records(r.data, r.off, r.budget)
        .ok()?
        .into_iter()
        .find(|k| k.tag == tag)
}

/// The option sets (`0x0200 > 0x61a8 > 0x61a9 > 0x61aa`) as they stand,
/// each beside its name, for writing them again. Empty when one of them
/// does not read as a set.
fn option_sets(options: Option<Rec<'_>>) -> Vec<(String, Record)> {
    let read = || {
        let list = child(child(options?, 0x61A8)?, 0x61A9)?;
        records(list.data, list.off, list.budget)
            .ok()?
            .into_iter()
            .filter(|s| s.tag == 0x61AA)
            .map(|s| {
                let name = child(s, 0x61AB)?.text();
                let pairs = child(s, OPTION_PAIRS)?;
                records(pairs.data, pairs.off, pairs.budget).ok()?;
                let record = Record::parse(s.tag, s.data, 0, &mut Vec::new(), s.budget);
                Some((name, record))
            })
            .collect::<Option<Vec<_>>>()
    };
    read().unwrap_or_default()
}

// ---------------------------------------------------------------- model

/// The model GUID from `meta/meta.dat` (§16.1): a `0x64` container whose
/// `0x66` record holds 16 bytes.
fn meta_guid(m: &[u8], budget: &Budget) -> Option<String> {
    let top = *records(m, 0, budget).ok()?.first()?;
    let g = Node::of(top).ok()?.get(0x66)?;
    (g.data.len() == 16).then(|| g.hex())
}

/// Parse a 2026-container file, charged to `budget`. `version` is the
/// header's version string.
pub(crate) fn parse(d: &[u8], version: String, budget: &Budget) -> Result<RawModel, Error> {
    let earlier = crate::ctx::last_copy(d);
    let no_zip = || Error::damaged("no ZIP archive after the header".into());
    let d = d.get(earlier..).ok_or_else(no_zip)?;
    let start = crate::ctx::zip_start(d).ok_or_else(no_zip)?;
    let header = d.get(..start).ok_or_else(no_zip)?;
    let zip = Archive::open(d, start, budget)?;
    let mut m = parse_entries(&zip, version, crate::revision::header_revision(header))?;
    note_earlier_copy(&mut m, earlier);
    Ok(m)
}

/// Report that the `len` bytes of an earlier copy were not read.
pub(crate) fn note_earlier_copy(m: &mut RawModel, len: usize) {
    if len > 0 {
        m.diagnostics.insert(0, Diagnostic::EarlierCopy { len });
    }
}

/// Give each later holder of a repeated definition id a key of its own,
/// which no definition holds and nothing names, and report it: with one key
/// for two, the later one's entities are written as the first one's. `ids`
/// are each definition's id and the offset of its entities; `named` gives the
/// ids that the file's references name, asked for only where an id repeats.
/// Returns the keys made.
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
fn fresh_keys<'a>(
    ids: impl Iterator<Item = (&'a mut u32, usize)>,
    named: impl FnOnce() -> Result<HashSet<u32>, Error>,
    budget: &Budget,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<HashSet<u32>, Error> {
    let mut used = HashSet::new();
    let mut repeated = Vec::new();
    let mut greatest = 0;
    for (id, at) in ids {
        greatest = greatest.max(*id);
        budget.reserve_of::<[u32; 2]>(1)?;
        if !used.insert(*id) {
            budget.reserve_of::<(&mut u32, usize)>(1)?;
            repeated.push((id, at));
        }
    }
    let mut fresh = HashSet::new();
    let Some(at) = repeated.first().map(|r| r.1) else {
        return Ok(fresh);
    };
    let named = named()?;
    budget.reserve_of::<[u32; 2]>(named.len())?;
    used.extend(named);
    // Past the last key, the search goes on from the first.
    let mut key = greatest.wrapping_add(1).max(1);
    for (id, _) in repeated {
        while used.contains(&key) {
            key = key.wrapping_add(1).max(1);
        }
        // The new key, in both sets.
        budget.reserve_of::<[u32; 4]>(1)?;
        used.insert(key);
        fresh.insert(key);
        *id = key;
    }
    diagnostics.push(Diagnostic::UnusualValue {
        class: crate::public_model::REPEATED_DEFINITION_ID.into(),
        at,
        count: fresh.len(),
    });
    Ok(fresh)
}

/// The definition ids that the placements, images and procedure results of
/// the model's and the definitions' entity containers name, those of records
/// that are not read into the model included.
fn named_definitions(
    top: &Node<'_>,
    definitions: &[&Node<'_>],
    budget: &Budget,
) -> Result<HashSet<u32>, Error> {
    fn under<'n, 'a>(n: &'n Node<'a>, tag: u16) -> impl Iterator<Item = Node<'a>> + 'n {
        n.all(tag).map(|r| Node::of_lenient(r).0)
    }
    fn names(list: &Node<'_>, named: &mut HashSet<u32>) -> Result<(), Error> {
        let mut name = |placement: &Node<'_>| -> Result<(), Error> {
            if let Some(id) = uint(placement.get(INSTANCE_DEFINITION)) {
                placement.budget.reserve_of::<[u32; 4]>(1)?;
                named.insert(id);
            }
            Ok(())
        };
        for pool in under(list, COMPONENTS) {
            under(&pool, INSTANCE).try_for_each(|x| name(&x))?;
        }
        for (tag, holder) in [(GROUPS, GROUP), (IMAGES, IMAGE_PLACEMENT)] {
            for pool in under(list, tag) {
                for held in under(&pool, holder) {
                    under(&held, INSTANCE).try_for_each(|x| name(&x))?;
                }
            }
        }
        Ok(())
    }
    // The damage of the root section is reported where it is read.
    let root = pool(top, ROOT, &mut Vec::new())
        .and_then(|r| r.get(ENTITIES))
        .map(|r| Node::of_lenient(r).0);
    let mut named = HashSet::new();
    for list in definitions.iter().copied().chain(root.as_ref()) {
        names(list, &mut named)?;
        for wrapper in under(list, PROCEDURE_RESULT) {
            for entities in under(&wrapper, PROCEDURE_RESULT_ENTITIES) {
                for inner in under(&entities, ENTITIES) {
                    names(&inner, &mut named)?;
                }
            }
        }
    }
    budget.check()?;
    Ok(named)
}

/// Parse a 2026 model from its archive entries — a file's ZIP, or a
/// [`crate::ArchiveDocument`] in memory. `header_revision` is the header's
/// revision byte, checked against the revision of `meta/meta.dat`.
///
/// The readers of the parts take an entry they cannot have for an absent one,
/// so nothing they give, an error included, counts before the budget of
/// `zip` is seen not to be spent.
pub(crate) fn parse_entries(
    zip: &dyn Entries,
    version: String,
    header_revision: Option<u8>,
) -> Result<RawModel, Error> {
    let recorded = Recorded {
        zip,
        read: Default::default(),
        left_out: Default::default(),
    };
    let read = parse_tree(&recorded, version);
    zip.budget().check()?;
    let mut m = read?;
    let unnamed = recorded.unnamed();
    m.diagnostics.extend(unnamed);
    let (meta, problems) = match zip.read("meta/meta.dat").ok().flatten() {
        Some(b) => crate::revision::read_meta(&b, zip.budget()),
        None => (
            Default::default(),
            vec!["meta/meta.dat is absent or unreadable".to_string()],
        ),
    };
    m.diagnostics.extend(
        problems
            .into_iter()
            .map(|detail| Diagnostic::MalformedMeta { detail }),
    );
    m.save_history = meta.history;
    m.carried.read_meta_strings(meta.strings);
    m.carried
        .values
        .read_meta_values(meta.m77, meta.m70, crate::builds::saved_on_web(&m));
    (m.carried.values).read_previews([&m.thumbnail, &m.preview]);
    for &i in &meta.unnumbered {
        if let Some(entry) = m.save_history.get(i) {
            m.carried.read_unnumbered(i, entry);
        }
    }
    // The revision is `0x74`; the header byte repeats it in every file
    // SketchUp wrote, and SketchUp 2027 reads past a header byte that
    // disagrees (§16.27), so the meta record is the one taken.
    if let (Some(r), Some(h)) = (meta.revision, header_revision) {
        if r != h as u16 {
            m.diagnostics
                .push(Diagnostic::RevisionMismatch { meta: r, header: h });
        }
    }
    m.revision = meta.revision.or(header_revision.map(u16::from));
    let mut values = std::mem::take(&mut m.carried.values);
    values.settle_absent(&m);
    m.carried.values = values;
    if let Some(r) = m.revision.filter(|r| *r > crate::Revision::NEWEST.number()) {
        // The tree describes itself: what the newer revision added is
        // skipped as unknown records, and everything known is read.
        // The records skipped, and the records and entries carried.
        let (records, entries) = m.carried.unrecognized.counts();
        let unknown_records = m
            .diagnostics
            .iter()
            .filter(
                |d| matches!(d, Diagnostic::Skipped { class, .. } if class.starts_with("unknown ")),
            )
            .count()
            .saturating_add(records)
            .saturating_add(entries);
        m.diagnostics.push(Diagnostic::NewerRevision {
            revision: r,
            read_as: crate::Revision::NEWEST.number(),
            unknown_records,
        });
        m.carried.unrecognized.read_newer(r);
        m.revision = Some(crate::Revision::NEWEST.number());
    }
    zip.budget().check()?;
    Ok(m)
}

/// The entries of `zip`, the names asked of them and the folders of owners
/// that did not read. The readers ask only for `model.dat`, `meta/meta.dat`,
/// the previews and what a record or a document of the file names; a search
/// of a folder reads through [`Entries::peek`].
struct Recorded<'a> {
    zip: &'a dyn Entries,
    read: std::cell::RefCell<HashSet<String>>,
    left_out: std::cell::RefCell<HashSet<String>>,
}

/// Each folder whose entries the records name, with the top-level sections
/// that hold those records.
const FOLDER_SECTIONS: [(&str, &[u16]); 9] = [
    ("classifications/", &[0x0205]),
    ("environments/", &[0x0210]),
    ("hatchpatterns/", &[0x0211]),
    ("matched_photos/", &[0x0201, 0x0207]),
    ("materials/", &[MATERIALS, LAYERS]),
    ("scene_thumbnails/", &[0x0207]),
    ("styles/", &[0x0206]),
    ("thumbnails/", &[DEFINITIONS]),
    ("watermarks/", &[0x0203, 0x0206]),
];

/// Leave out `materials/<folder>/` for a material record that did not read,
/// or all of `materials/` when the record does not say which.
fn leave_out_material(zip: &dyn Entries, rec: Option<&Node<'_>>) {
    match rec.map(|r| text(r.get(0x32CC))).filter(|f| !f.is_empty()) {
        Some(folder) => zip.leave_out(&format!("materials/{folder}/")),
        None => zip.leave_out("materials/"),
    }
}

impl Recorded<'_> {
    /// One `Skipped` for each entry of a known folder that was never asked
    /// for and lies in no left-out folder: nothing in the file names it
    /// (design D8). An entry no pattern matches is carried instead. An entry
    /// left out is covered by the diagnostic of its owner's failure.
    fn unnamed(&self) -> Vec<Diagnostic> {
        let read = self.read.borrow();
        let left_out = self.left_out.borrow();
        let listed = self.zip.list();
        // Each entry is held against every folder left out.
        let turns = listed
            .len()
            .saturating_mul(left_out.len().saturating_add(1));
        if self.zip.budget().charge(turns).is_err() {
            return Vec::new();
        }
        (listed.into_iter())
            .filter(|(name, _)| {
                name.contains('/')
                    && !name.ends_with('/')
                    && crate::archive_catalogue::is_known_entry(name)
                    && !read.contains(name)
                    && !left_out.iter().any(|f| name.starts_with(f.as_str()))
            })
            .map(|(name, size)| Diagnostic::Skipped {
                class: format!("unknown archive entry {name}"),
                at: 0,
                bytes: size,
            })
            .collect()
    }
}

impl Entries for Recorded<'_> {
    fn budget(&self) -> &Budget {
        self.zip.budget()
    }
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        self.budget().copy(name.len())?;
        self.read.borrow_mut().insert(name.to_string());
        self.zip.read(name)
    }
    fn list(&self) -> Vec<(String, usize)> {
        self.zip.list()
    }
    fn peek(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        self.zip.read(name)
    }
    fn leave_out(&self, folder: &str) {
        self.left_out.borrow_mut().insert(folder.to_string());
    }
}

/// The content of each entry the catalogue does not hold, to be carried
/// (design D8). Entries of equal content share one copy: a directory may
/// list any number of names over the same stored bytes. An entry that does
/// not read is reported, not carried. Ends early once the budget is spent.
fn unrecognized_entries(
    zip: &dyn Entries,
    listed: &[(String, usize)],
    names: Vec<String>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<(String, std::sync::Arc<[u8]>)> {
    let mut out: Vec<(String, std::sync::Arc<[u8]>)> = Vec::new();
    let mut by_print: HashMap<(usize, u32), Vec<usize>> = HashMap::new();
    for name in names {
        let content = match zip.read(&name) {
            Ok(Some(content)) => content,
            Ok(None) => continue,
            Err(e) => {
                // The entry may only be out of reach of a spent budget.
                if zip.budget().charge(listed.len()).is_err() {
                    break;
                }
                let bytes = listed.iter().find(|(n, _)| *n == name).map_or(0, |x| x.1);
                diagnostics.push(Diagnostic::Skipped {
                    class: format!("unreadable archive entry {name}: {e}"),
                    at: 0,
                    bytes,
                });
                continue;
            }
        };
        let print = (content.len(), crate::zip::crc32(&content));
        let same = by_print.entry(print).or_default();
        // A comparison with each content of this print, and the copy kept.
        let compared = content.len().saturating_mul(same.len());
        if zip.budget().charge(compared).is_err() || zip.budget().copy(content.len()).is_err() {
            break;
        }
        let shared = same
            .iter()
            .filter_map(|&i| out.get(i))
            .map(|held| &held.1)
            .find(|held| ***held == *content)
            .cloned();
        let content = shared.unwrap_or_else(|| {
            same.push(out.len());
            content.into()
        });
        out.push((name, content));
    }
    out
}

/// What the print of a hatch pattern goes through.
fn pattern_size(p: &crate::HatchPattern) -> usize {
    let lines =
        (p.lines.iter().map(|l| l.dashes.len().saturating_add(8))).fold(0, usize::saturating_add);
    let texture = p.texture.as_ref().map_or(0, |t| t.png.len());
    p.name.len().saturating_add(lines).saturating_add(texture)
}

/// The folders of `list` and those in them, with their names and members,
/// each counted once for every folder it is in and once for itself.
fn folders_size(list: &[crate::LayerFolder]) -> usize {
    fn size(f: &crate::LayerFolder, all: &mut usize) -> usize {
        let inside = f.folders.iter().map(|f| size(f, all));
        let own = (f.name.len().saturating_add(f.layers.len())).saturating_add(1);
        let own = inside.fold(own, usize::saturating_add);
        *all = all.saturating_add(own);
        own
    }
    let mut all = 0;
    for f in list {
        size(f, &mut all);
    }
    all
}

/// Charge what the prints below take of an object once for each owner that
/// names it: the layers a scene hides, a font, a hatch pattern's name, and
/// the image of a matched photo.
fn charge_shared(model: &RawModel, budget: &Budget) -> Result<(), Error> {
    let layer = |&i: &usize| model.layers.get(i).map_or(0, |l| l.name.len());
    for s in &model.scenes {
        for i in &s.hidden_layers {
            budget.charge(layer(i))?;
        }
        budget.charge(s.match_photo.as_ref().map_or(0, |p| p.image.len()))?;
    }
    let fonts = (model.texts.iter().map(|x| x.font))
        .chain(model.dimensions.iter().map(|x| x.font))
        .chain(model.radial_dimensions.iter().map(|x| x.font));
    for font in fonts.flatten() {
        // The print copies the font.
        budget.copy(model.fonts.get(font).map_or(0, |f| f.family.len()))?;
    }
    let patterns = (model.features.instance_hatch.iter().map(|x| x.1)).chain(
        model
            .geometry
            .iter()
            .flat_map(|r| r.sections.iter())
            .filter_map(|x| x.hatch),
    );
    for h in patterns {
        let pattern = model.features.hatch_patterns.get(h);
        budget.charge(pattern.map_or(0, |p| p.name.len()))?;
    }
    Ok(())
}

/// The model of `model.dat` and the entries it names.
fn parse_tree(zip: &dyn Entries, version: String) -> Result<RawModel, Error> {
    let budget = zip.budget();
    let dat = zip
        .read("model.dat")?
        .ok_or_else(|| Error::damaged("2026 container without model.dat".into()))?;
    let top_rec = *records(&dat, 0, zip.budget())?
        .first()
        .ok_or_else(|| err(0, "empty model.dat"))?;
    let mut diagnostics = Vec::new();
    // The top-level list is read up to the first damaged record header;
    // every section before the damage is still there to be found by tag.
    let (top, damaged) = Node::of_lenient(top_rec);
    if let Some(at) = damaged {
        diagnostics.push(Diagnostic::Skipped {
            class: "damaged top-level records".into(),
            at,
            bytes: top_rec.end().saturating_sub(at),
        });
        // The sections past the damage name entries all the same.
        for (folder, sections) in FOLDER_SECTIONS {
            if sections.iter().any(|&tag| top.get(tag).is_none()) {
                zip.leave_out(folder);
            }
        }
    }
    // `meta/meta.dat` shares the record format; its `0x66` record is the
    // model GUID (§16.1), new on every conversion.
    let meta = zip.read("meta/meta.dat").ok().flatten();
    let model_guid = meta.as_deref().and_then(|m| meta_guid(m, zip.budget()));
    // The values the writer has a constant for.
    let mut constants = crate::carried::constants::Reader::new();
    constants.compare(Base::Top, &top, ConstOwner::File, 0);
    if let Some(meta) = &meta {
        constants.meta(meta, zip.budget());
    }
    let line_styles = (top.node(0x0208).ok().flatten())
        .and_then(|s| s.node(0x4074).ok().flatten())
        .and_then(|s| s.node(0x4075).ok().flatten());
    if let Some(list) = line_styles {
        constants.line_styles(&list);
    }
    // What the catalogue does not hold (design D8): carried at file level,
    // skipped elsewhere.
    let listed = zip.list();
    let names: Vec<String> = listed.iter().map(|(n, _)| n.clone()).collect();
    let outside = crate::archive_catalogue::scan(&dat, meta.as_deref(), &names, zip.budget());
    diagnostics.extend(outside.skipped);
    let unrecognized_entries =
        unrecognized_entries(zip, &listed, outside.entries, &mut diagnostics);
    let unrecognized_records = outside.records;

    // The hatch patterns that section planes, materials, instances and the
    // rendering options name (`archive_read_features`).
    let hatches = crate::archive_read_features::hatch_patterns(&top, zip, &mut diagnostics);

    // Materials (dense slots 1..), layers (slot 0 = the default layer, the
    // list's first entry, as on the 2017 path).
    let mut materials = Vec::new();
    // The material of each folder the file holds.
    let mut folder_materials: HashMap<String, usize> = HashMap::new();
    // The mark `0x32ca` of each material.
    let mut image_marks = Vec::new();
    let mut slots = Slots {
        material: HashMap::new(),
        layer: HashMap::new(),
        definition_name: HashMap::new(),
        hatch: hatches.index.clone(),
    };
    // A damaged material list keeps the materials before the damage; a
    // damaged material is skipped. Faces that used one fall back to the
    // default material. Both are recorded.
    let mut dictionaries: Vec<(crate::Owner, Dicts)> = Vec::new();
    let mut carried = Carried::default();
    carried
        .unrecognized
        .read(unrecognized_records, unrecognized_entries);
    // Carried once the features, which a preview also shows, are read.
    let mut previews: Vec<(usize, Vec<u8>)> = Vec::new();
    // The ids of the materials, layers, styles and scenes (K1).
    let mut object_ids = ObjectIds::default();
    let before = diagnostics.len();
    let list = section(&top, MATERIALS, &[0x30D4, 0x30D5], &mut diagnostics);
    if diagnostics.len() > before {
        zip.leave_out("materials/");
    }
    if let Some(list) = list {
        for r in list.all(0x32C8) {
            let node = Node::of(r);
            let Ok((id, m, block, source, _, xml)) = node
                .as_ref()
                .map_err(|e| e.clone())
                .and_then(|rec| material(zip, rec, &mut diagnostics))
            else {
                diagnostics.push(Diagnostic::Skipped {
                    class: "material".into(),
                    at: r.record_at(),
                    bytes: r.record_len(),
                });
                leave_out_material(zip, node.as_ref().ok());
                continue;
            };
            let Some(slot) = slot_of(materials.len()) else {
                diagnostics.push(Diagnostic::Skipped {
                    class: "material beyond the 65,535 slots a face can name".into(),
                    at: r.record_at(),
                    bytes: r.record_len(),
                });
                continue;
            };
            carried.read_material_source(materials.len(), &m, source);
            let owner = ConstOwner::Material(materials.len());
            constants.material(&xml, owner, matches!(m, Material::Solid { .. }));
            if let Ok(rec) = &node {
                constants.compare(Base::Material, rec, owner, 0);
                if let Some(mark) = rec.get(0x32CA) {
                    image_marks.push((materials.len(), mark));
                }
                folder_materials
                    .entry(text(rec.get(0x32CC)))
                    .or_insert(materials.len());
                carried.read_material_folder(materials.len(), &m, text(rec.get(0x32CC)));
                // Those of the document, then any the record holds under
                // another name.
                let mut d = Dicts::new();
                let mut in_document = None;
                if let Some((own, b, mut cut)) = block {
                    d = own
                        .into_iter()
                        .map(|dictionary| ReadDictionary {
                            dictionary,
                            nested: Vec::new(),
                            unknown: false,
                            cut: cut.take(),
                            long_flags: Vec::new(),
                            unread_values: Vec::new(),
                        })
                        .collect();
                    in_document = Some(b);
                }
                let held = d.len();
                let names: HashSet<String> =
                    (d.iter()).map(|x| x.dictionary.name.clone()).collect();
                for x in read_dictionaries(attrs_of(rec)) {
                    let name = &x.dictionary.name;
                    if !names.contains(name) {
                        d.push(x);
                    } else {
                        // Two dictionaries of one name cannot both be kept;
                        // the read says what it leaves out.
                        diagnostics.push(Diagnostic::Skipped {
                            class: format!(
                                "material record dictionary {name:?}, named as one of its document block"
                            ),
                            at: r.record_at(),
                            bytes: r.record_len(),
                        });
                    }
                }
                if let Some(mut b) = in_document {
                    b.held = held;
                    let all: Vec<_> = d.iter().map(|x| x.dictionary.clone()).collect();
                    carried.read_material_block(materials.len(), &m, &all, b);
                }
                if let Some(jpeg) = material_preview(zip, rec, &mut diagnostics) {
                    previews.push((materials.len(), jpeg));
                }
                if !d.is_empty() {
                    dictionaries.push((crate::Owner::Material(materials.len()), d));
                }
            }
            budget.reserve_of::<(Material, MaterialSource, [Option<String>; 8])>(1)?;
            slots.material.insert(id, slot);
            ObjectIds::push(&mut object_ids.materials, materials.len(), id);
            materials.push(m);
        }
    }
    budget.check()?;
    // `slot_of` keeps both lists within the slots.
    let material_links = (1..=u16::MAX).zip(0..materials.len()).collect();
    // The current paint material, by its id, beside the list (§16.6).
    let current_material = section(&top, MATERIALS, &[0x30D4], &mut diagnostics)
        .and_then(|n| uint(n.get(0x30D6)))
        .and_then(|id| slots.material.get(&id).copied())
        .and_then(|slot| usize::from(slot).checked_sub(1));
    let mut layers = Vec::new();
    let mut layer_ids: Vec<u32> = Vec::new();
    // The current layer, by its id (§16.6).
    let current_layer =
        section(&top, LAYERS, &[0x3A98], &mut diagnostics).and_then(|n| uint(n.get(0x3A9A)));
    let before = diagnostics.len();
    let list = section(&top, LAYERS, &[0x3A98, 0x3A99], &mut diagnostics);
    if diagnostics.len() > before {
        zip.leave_out("materials/");
    }
    if let Some(list) = list {
        for r in list.all(0x3C8C) {
            // A damaged layer is skipped and recorded; entities on it fall
            // back to the default layer.
            let layer = (|| -> Result<ReadLayer, Error> {
                let l = Node::of(r)?;
                let id = entity_id(&l)?;
                // 0x3c8f embeds the layer's colour material, Layer_<name>.
                let mut preview = None;
                let mut folder = None;
                let mut colour_id = 0;
                let mut stored = None;
                let mut xml = None;
                let mut textured = false;
                let rgba = match l.get(0x3C8F) {
                    Some(r) => match Node::of(r)?.node(0x32C8)? {
                        Some(m) => {
                            let (cid, colour, _, _, kept, held) =
                                material(zip, &m, &mut diagnostics)?;
                            xml = Some(held);
                            colour_id = cid;
                            stored = kept;
                            preview = material_preview(zip, &m, &mut diagnostics);
                            folder = Some(text(m.get(0x32CC)));
                            match colour {
                                Material::Solid { rgba, .. } => [rgba[0], rgba[1], rgba[2], 255],
                                Material::Textured { .. } => {
                                    textured = true;
                                    [0, 0, 0, 255]
                                }
                            }
                        }
                        None => [0, 0, 0, 255],
                    },
                    None => [0, 0, 0, 255],
                };
                Ok((
                    [id, colour_id],
                    Layer {
                        name: text(l.get(0x3C8D)),
                        visible: uint(l.get(0x3C8E)).unwrap_or(0) == 0,
                        rgba,
                    },
                    preview,
                    folder,
                    (stored, xml.map(|xml| (xml, textured))),
                ))
            })();
            let Ok(([id, colour_id], layer, preview, folder, (stored, xml))) = layer else {
                diagnostics.push(Diagnostic::Skipped {
                    class: "layer".into(),
                    at: r.record_at(),
                    bytes: r.record_len(),
                });
                // The folder of its colour material, where it has one.
                let colour = Node::of(r).and_then(|l| match l.get(0x3C8F) {
                    Some(c) => Node::of(c)?.node(0x32C8),
                    None => Ok(None),
                });
                match colour {
                    Ok(Some(m)) => leave_out_material(zip, Some(&m)),
                    Ok(None) => {}
                    Err(_) => leave_out_material(zip, None),
                }
                continue;
            };
            let Some(slot) = slot_of(layers.len()) else {
                diagnostics.push(Diagnostic::Skipped {
                    class: "layer beyond the 65,535 slots an entity can name".into(),
                    at: r.record_at(),
                    bytes: r.record_len(),
                });
                continue;
            };
            let owner = ConstOwner::Layer(layers.len());
            if let Some((xml, textured)) = &xml {
                constants.layer_material(xml, owner, *textured);
            }
            if let Ok(l) = Node::of(r) {
                constants.compare(Base::Layer, &l, owner, 0);
                if let Some(d) = owned_dictionaries(attrs_of(&l)) {
                    dictionaries.push((crate::Owner::Layer(layers.len()), d));
                }
            }
            if let Some(jpeg) = preview {
                carried.read_layer_preview(layers.len(), &layer, jpeg);
            }
            if let Some(folder) = folder {
                carried.read_layer_folder(layers.len(), &layer, folder);
            }
            if let Some(stored) = stored {
                carried.read_layer_colour(layers.len(), &layer, stored);
            }
            budget.reserve_of::<(Layer, LayerColour, [usize; 8])>(1)?;
            slots.layer.insert(id, slot);
            layer_ids.push(id);
            if id != 0 || colour_id != 0 {
                object_ids.layers.push((layers.len(), [id, colour_id]));
            }
            layers.push(layer);
        }
    }
    let active_layer = current_layer.and_then(|c| layer_ids.iter().position(|id| *id == c));
    let mut layer_links = Vec::new();
    if !layers.is_empty() {
        layer_links.push((0u16, 0usize));
        layer_links.extend((1..=u16::MAX).zip(0..layers.len()));
    }

    // Definitions: id -> name first, so instance links resolve anywhere.
    let mut defs = Vec::new();
    // What lacks a record the writer gives every owner: containers without
    // `0x139e`, definitions without `0x1585`, dimensions without a font.
    let (mut unmarked, mut unpreviewed, mut fontless) = (Vec::new(), Vec::new(), Vec::new());
    // The names the 2026 writer gives preview entries: taken across the
    // definitions in file order, so a name a later definition shares
    // with an earlier one gets a suffix (§16.5).
    let mut thumbnail_names_taken = crate::archive_build::FolderNames::default();
    // An entry a definition's record names is that definition's, whatever
    // the names of the others.
    let entries_named = thumbnail_entries_named(&top);
    let before = diagnostics.len();
    if let Some(sec) = pool(&top, DEFINITIONS, &mut diagnostics) {
        for lrec in sec.all(0x1770) {
            // Damage here hides the list's definitions.
            let held = pool_of(lrec, 0x1770, &mut diagnostics);
            let Some(list) = pool(&held, 0x1771, &mut diagnostics) else {
                continue;
            };
            for drec in list.all(DEFINITION) {
                // A definition whose record list is damaged keeps what
                // precedes the damage; the loss is recorded.
                let (d, damaged) = Node::of_lenient(drec);
                if let Some(at) = damaged {
                    diagnostics.push(Diagnostic::Skipped {
                        class: "damaged definition".into(),
                        at,
                        bytes: drec.end().saturating_sub(at),
                    });
                }
                budget.reserve_of::<(Definition, [usize; 24])>(1)?;
                let ents_rec = d
                    .get(ENTITIES)
                    .ok_or_else(|| err(d.at, &format!("missing record {ENTITIES:#06x}")))?;
                let (ents, damaged) = Node::of_lenient(ents_rec);
                if let Some(at) = damaged {
                    diagnostics.push(Diagnostic::Skipped {
                        class: "damaged entity container".into(),
                        at,
                        bytes: ents_rec.end().saturating_sub(at),
                    });
                }
                // Without its entity base the container has no identity to
                // link instances to: skip the definition, recorded.
                let Ok(id) = drawing(&ents).map(|h| h.id) else {
                    diagnostics.push(Diagnostic::Skipped {
                        class: "damaged entity container".into(),
                        at: ents_rec.off,
                        bytes: ents_rec.data.len(),
                    });
                    continue;
                };
                let guid: String = d.get(DEFINITION_GUID).map(Rec::hex).unwrap_or_default();
                let rec = ents_rec;
                // What names a repeated id means the first definition of it.
                slots
                    .definition_name
                    .entry(id)
                    .or_insert_with(|| text(d.get(DEFINITION_NAME)));
                let behavior = match crate::archive_settings::behavior(&d) {
                    Ok(b) => b,
                    Err(_) => {
                        diagnostics.push(Diagnostic::Skipped {
                            class: "definition behavior".into(),
                            at: drec.record_at(),
                            bytes: drec.record_len(),
                        });
                        Default::default()
                    }
                };
                let timestamp = uint(d.get(0x1581)).unwrap_or(0);
                // The preview: its camera in the record, its image the
                // entry the record names (§16.5), none for a record that
                // names none; without a record, an entry named after the
                // definition that no other definition's record names.
                let preview = d.node(0x1585).ok().flatten();
                if d.get(0x1585).is_none() {
                    unpreviewed.push(defs.len());
                }
                if ents.get(CHILD_MARKER_RECORD).is_none() {
                    unmarked.push(EntityContainer::Definition(defs.len()));
                }
                let result = (ents.node(PROCEDURE_RESULT).ok().flatten())
                    .and_then(|w| w.node(PROCEDURE_RESULT_ENTITIES).ok().flatten())
                    .and_then(|w| w.node(ENTITIES).ok().flatten());
                if result.is_some_and(|c| c.get(CHILD_MARKER_RECORD).is_none()) {
                    unmarked.push(EntityContainer::Result(defs.len()));
                }
                let thumbnail_camera = preview
                    .as_ref()
                    .and_then(|t| t.node(0x251C).ok().flatten())
                    .and_then(|c| c.node(0x251D).ok().flatten())
                    .and_then(|c| c.need(0x34BC).ok())
                    .and_then(|c| {
                        let camera = crate::archive_settings::camera(&c).ok()?;
                        let owner = ConstOwner::Camera(Site::Definition(defs.len()));
                        constants.compare(Base::DefinitionCamera, &c, owner, 0);
                        Some((camera, crate::archive_settings::camera_byte(&c)))
                    });
                constants.compare(Base::Definition, &d, ConstOwner::Definition(defs.len()), 0);
                let named = preview.as_ref().and_then(thumbnail_entry_named);
                let def_name = text(d.get(DEFINITION_NAME));
                let safe = crate::archive_build::entry_name(&def_name, &mut thumbnail_names_taken);
                // A file from elsewhere names the entry after the
                // definition as it is; a suffixed name says an earlier
                // definition owns the plain entry.
                let first =
                    safe == crate::archive_build::entry_name(&def_name, &mut HashSet::new());
                let named_entry = named.clone().filter(|p| matches!(zip.read(p), Ok(Some(_))));
                let thumbnail = match d.get(0x1585) {
                    Some(_) => named.and_then(|p| zip.read(&p).ok().flatten()),
                    None => std::iter::once(&safe)
                        .chain(first.then_some(&def_name))
                        .map(|name| format!("thumbnails/{name}.png"))
                        .filter(|entry| !entries_named.contains(entry))
                        .find_map(|entry| zip.read(&entry).ok().flatten()),
                };
                let kind = match uint(d.get(0x1583)) {
                    Some(1) => crate::DefinitionKind::Group,
                    Some(2) => crate::DefinitionKind::Image,
                    _ => crate::DefinitionKind::Component,
                };
                let provenance = (kind, text(d.get(0x157F)), text(d.get(0x1580)));
                defs.push((
                    id,
                    text(d.get(DEFINITION_NAME)),
                    guid,
                    ents,
                    rec,
                    behavior,
                    timestamp,
                    provenance,
                    (thumbnail, thumbnail_camera),
                    named_entry,
                    uint(d.get(0x1582)).unwrap_or(1) != 0,
                ));
            }
        }
    }
    // A definition lost or cut short took the name of its preview with it.
    if diagnostics.len() > before {
        zip.leave_out("thumbnails/");
    }
    budget.check()?;
    budget.reserve_of::<((&mut u32, usize), &Node<'_>)>(defs.len())?;
    let (ids, containers): (Vec<_>, Vec<_>) = (defs.iter_mut())
        .map(|d| ((&mut d.0, d.4.off), &d.3))
        .unzip();
    // Read before the repeats take keys of their own.
    let top_repeated = ids
        .iter()
        .filter(|(id, _)| **id == u32::MAX)
        .nth(1)
        .is_some();
    let fresh = fresh_keys(
        ids.into_iter(),
        || named_definitions(&top, &containers, budget),
        budget,
        &mut diagnostics,
    )?;
    let mut definitions = Vec::with_capacity(defs.len());
    let mut definition_links = Vec::with_capacity(defs.len());
    let mut geometry = Vec::with_capacity(defs.len().saturating_add(1));
    let mut instances = Vec::new();
    let mut guides = Vec::new();
    let round5 = |x: f64| (x * 1e5).round() / 1e5;
    let mut instance_hatch_ids: Vec<(usize, u32)> = Vec::new();
    // The snaps, and the placements in the wrapper of a procedure's result
    // by the definition's index.
    let mut snap_list: Vec<crate::Snap> = Vec::new();
    let mut result_list: Vec<(usize, Vec<PlacedInstance>)> = Vec::new();
    let mut planes = Planes::default();
    let mut as_read = AsRead::default();
    let mut face_keys = FaceKeys::default();
    // The box of each run, by its place in `geometry`.
    let mut bounds_read: Vec<(usize, Option<[f64; 6]>, OddBox)> = Vec::new();
    let mut arc_values = Arcs::default();
    let mut image_own = std::collections::BTreeMap::new();
    let mut edge_textures = std::collections::BTreeMap::new();
    // The entity lists by id, resolved once the model holds every entity
    // they can name (C5), and the curve ends (C6).
    let mut order_ids: Vec<(usize, Vec<u64>)> = Vec::new();
    let mut entity_order = crate::entity_order::EntityOrder::default();
    let (mut last_held, mut loop_uses) = (0, Vec::new());
    let mut take = |mut b: Built,
                    geometry: &mut Vec<GeometryRun>,
                    dictionaries: &mut Vec<(crate::Owner, Dicts)>|
     -> Result<(), Error> {
        budget.reserve_of::<(GeometryRun, [usize; 16])>(1)?;
        let keys: Vec<u64> = b.planes.iter().map(|x| face_keys.next(x.0)).collect();
        for (&key, &(_, plane)) in keys.iter().zip(&b.planes) {
            planes.read(key, plane);
        }
        for &(face, bits) in &b.face_bits {
            if let Some(&key) = keys.get(face) {
                as_read.read_face_bits(key, bits);
            }
        }
        bounds_read.push((geometry.len(), b.bounds, b.odd_box.clone()));
        for &(at, offset, equal) in &b.arcs {
            let Some(c) = b.run.curves.get(at) else {
                continue;
            };
            let Some(a) = &c.arc else { continue };
            arc_values.read_offset(c.pid, a, offset);
            if equal {
                arc_values.read_equal_angles(c.pid, a);
            }
        }
        for (k, (p, at, name)) in b.instances.into_iter().enumerate() {
            if let Some(Some(h)) = b.instance_hatch.get(k) {
                instance_hatch_ids.push((instances.len(), *h));
            }
            // Any number of placements can name one definition.
            let definition = slots.definition_name.get(&p.defref);
            budget.copy(definition.map_or(0, String::len))?;
            instances.push(Instance {
                pid: p.pid,
                slot: None,
                definition: definition.cloned(),
                defref: p.defref,
                offset: at,
                translation_m: [
                    round5(p.transform[9] / INCH),
                    round5(p.transform[10] / INCH),
                    round5(p.transform[11] / INCH),
                ],
                transform: p.transform,
                name: Some(name),
                is_group: Some(p.is_group),
                material: Some(p.material),
                hidden: Some(p.hidden),
                layer: Some(p.layer),
                guid: p.guid.clone(),
                casts_shadows: Some(p.casts_shadows),
                receives_shadows: Some(p.receives_shadows),
                locked: Some(p.locked),
            });
        }
        let first_guide = guides.len();
        guides.extend(b.guides);
        let run = geometry.len();
        dictionaries.extend(
            b.dictionaries
                .into_iter()
                .map(|(o, d)| (o.owner(run, first_guide), d)),
        );
        let placed = b.edge_textures.into_iter();
        edge_textures.extend(placed.map(|(k, held)| (crate::Owner::Edge(run, k), held)));
        for (k, o) in b.image_own.into_iter().enumerate() {
            if o != *crate::ImageOwn::NONE {
                image_own.insert((run, k), o);
            }
        }
        if !b.curve_ends.is_empty() {
            let mut members = vec![0; b.run.curves.len()];
            for c in b.run.mesh.edges.iter().filter_map(|e| e.curve) {
                if let Some(n) = members.get_mut(c as usize) {
                    *n = usize::saturating_add(*n, 1);
                }
            }
            for (k, ends) in b.curve_ends {
                if let Some(&held) = members.get(k) {
                    entity_order.read_curve_ends(run, k, ends, held);
                }
            }
        }
        if !b.order.is_empty() {
            order_ids.push((run, b.order));
        }
        let (mesh, odd) = (&mut b.run.mesh, &b.loop_uses);
        crate::carried::loop_uses::keep(mesh, odd, &mut last_held, &mut loop_uses);
        geometry.push(b.run);
        Ok(())
    };
    let (fonts, font_ids) = match crate::archive_settings::fonts(&top) {
        Ok(f) => f,
        Err(_) => {
            diagnostics.push(Diagnostic::Skipped {
                class: "fonts section".into(),
                at: top.get(0x01FD).map(Rec::record_at).unwrap_or(top.at),
                bytes: top.get(0x01FD).map(Rec::record_len).unwrap_or(0),
            });
            (Vec::new(), HashMap::new())
        }
    };
    let mut texts = Vec::new();
    // The records of a text that the writer would not write, by its place.
    let mut text_records = Vec::new();
    let mut dimensions = Vec::new();
    let mut radial_dimensions = Vec::new();
    let mut thumbnail_paths = Vec::new();
    for (id, name, guid, ents, rec, behavior, timestamp, provenance, preview, named, flag) in &defs
    {
        budget.check()?;
        // This definition's place in the list.
        let index = definitions.len();
        // The name and the preview are copied from the records read.
        let copied = [name, guid, &provenance.1, &provenance.2].map(String::len);
        let held = preview.0.as_ref().map_or(0, Vec::len);
        budget.copy(copied.iter().sum::<usize>().saturating_add(held))?;
        if let Some(path) = named {
            thumbnail_paths.push((definitions.len(), path.clone()));
        }
        definition_links.push((*id, definitions.len()));
        if let Ok(h) = drawing(ents) {
            if let Some(d) = owned_dictionaries(h.attrs) {
                dictionaries.push((crate::Owner::Definition(definitions.len()), d));
            }
        }
        if let Some((camera, byte)) = &preview.1 {
            carried.read_camera(Site::Definition(definitions.len()), name, camera, *byte);
        }
        definitions.push(Definition {
            name: name.clone(),
            guid: guid.clone(),
            kind: provenance.0,
            description: provenance.1.clone(),
            source_path: provenance.2.clone(),
            behavior: behavior.clone(),
            timestamp: *timestamp,
            map_index: Some(*id as usize),
            thumbnail: preview.0.clone(),
            thumbnail_camera: preview.1.as_ref().map(|(camera, _)| camera.clone()),
            flag: *flag,
            point_m: [0.0; 3],
            twin: Default::default(),
        });
        // Annotations and geometry of a damaged container are skipped and
        // recorded, as a 2017 desync is.
        let skipped = |diagnostics: &mut Vec<Diagnostic>| {
            diagnostics.push(Diagnostic::Skipped {
                class: "entity container".into(),
                at: rec.off,
                bytes: rec.data.len(),
            })
        };
        let (map, mut odds) = (Some(*id as usize), Odds::new());
        match (
            crate::archive_settings::texts(ents, &font_ids, map, &slots, &mut odds),
            crate::archive_settings::dimensions(
                ents,
                &font_ids,
                map,
                &slots,
                &mut odds,
                &mut fontless,
            ),
            crate::archive_settings::radial_dimensions(
                ents,
                &font_ids,
                map,
                &slots,
                &mut odds,
                &mut fontless,
            ),
        ) {
            (Ok(t), Ok(dm), Ok(rd)) => {
                constants.entities(Some(index), odds);
                for (x, d, records) in t {
                    if let Some(d) = d {
                        dictionaries.push((crate::Owner::Text(texts.len()), d));
                    }
                    text_records.extend(records.map(|r| (texts.len(), r)));
                    texts.push(x);
                }
                for (x, d) in dm {
                    if let Some(d) = d {
                        dictionaries.push((crate::Owner::Dimension(dimensions.len()), d));
                    }
                    dimensions.push(x);
                }
                for (x, d) in rd {
                    if let Some(d) = d {
                        dictionaries
                            .push((crate::Owner::RadialDimension(radial_dimensions.len()), d));
                    }
                    radial_dimensions.push(x);
                }
            }
            _ => {
                skipped(&mut diagnostics);
                continue;
            }
        }
        // A definition's run spans its entity container in model.dat.
        match container(
            ents,
            rec.off,
            rec.end(),
            Some(*id),
            &slots,
            &mut diagnostics,
        ) {
            Ok(mut b) => {
                constants.entities(Some(index), std::mem::take(&mut b.odds));
                snap_list.extend(b.snaps.drain(..).map(|s| crate::Snap {
                    definition: Some(index),
                    ..s
                }));
                if !b.results.is_empty() {
                    result_list.push((index, std::mem::take(&mut b.results)));
                }
                take(b, &mut geometry, &mut dictionaries)?
            }
            Err(_) => skipped(&mut diagnostics),
        }
    }
    definition_links.sort_unstable();
    // The root run's span is empty: `RawModel::scene` treats instances lying
    // outside every run as scene roots, exactly the root's instances.
    // The model's own entities. A file whose damage swallowed the root
    // section still yields its definitions; the missing root is recorded.
    let root_rec = pool(&top, ROOT, &mut diagnostics).and_then(|r| r.get(ENTITIES));
    if let Some(root_rec) = root_rec {
        let (root, damaged) = Node::of_lenient(root_rec);
        if let Some(at) = damaged {
            diagnostics.push(Diagnostic::Skipped {
                class: "damaged entity container".into(),
                at,
                bytes: root_rec.end().saturating_sub(at),
            });
        }
        if root.get(CHILD_MARKER_RECORD).is_none() {
            unmarked.push(EntityContainer::Model);
        }
        // The model's own dictionaries sit with its entity container,
        // whose header has no id of its own (§16.4).
        if let Some(header) = root.get(DRAWING).and_then(|r| Node::of(r).ok()) {
            if let Some(d) = owned_dictionaries(attrs_of(&header)) {
                dictionaries.push((crate::Owner::Model, d));
            }
        }
        match container(&root, root.at, root.at, None, &slots, &mut diagnostics) {
            Ok(mut b) => {
                constants.entities(None, std::mem::take(&mut b.odds));
                // The model's snaps come before the definitions'.
                snap_list.splice(0..0, b.snaps.drain(..));
                take(b, &mut geometry, &mut dictionaries)?
            }
            Err(_) => diagnostics.push(Diagnostic::Skipped {
                class: "root entity container".into(),
                at: root.at,
                bytes: root.len,
            }),
        }

        let mut odds = Odds::new();
        match (
            crate::archive_settings::texts(&root, &font_ids, None, &slots, &mut odds),
            crate::archive_settings::dimensions(
                &root,
                &font_ids,
                None,
                &slots,
                &mut odds,
                &mut fontless,
            ),
            crate::archive_settings::radial_dimensions(
                &root,
                &font_ids,
                None,
                &slots,
                &mut odds,
                &mut fontless,
            ),
        ) {
            (Ok(t), Ok(dm), Ok(rd)) => {
                constants.entities(None, odds);
                for (x, d, records) in t {
                    if let Some(d) = d {
                        dictionaries.push((crate::Owner::Text(texts.len()), d));
                    }
                    text_records.extend(records.map(|r| (texts.len(), r)));
                    texts.push(x);
                }
                for (x, d) in dm {
                    if let Some(d) = d {
                        dictionaries.push((crate::Owner::Dimension(dimensions.len()), d));
                    }
                    dimensions.push(x);
                }
                for (x, d) in rd {
                    if let Some(d) = d {
                        dictionaries
                            .push((crate::Owner::RadialDimension(radial_dimensions.len()), d));
                    }
                    radial_dimensions.push(x);
                }
            }
            _ => diagnostics.push(Diagnostic::Skipped {
                class: "root entity container".into(),
                at: root.at,
                bytes: root.len,
            }),
        }
    } else {
        diagnostics.push(Diagnostic::Skipped {
            class: "root entity container missing".into(),
            at: top.at,
            bytes: 0,
        });
    }

    budget.check()?;
    // A damaged settings section is left empty and recorded; the model's
    // geometry does not depend on it.
    let mut lenient = |section: &str, tag: u16, ok: bool| {
        if !ok {
            for (folder, sections) in FOLDER_SECTIONS {
                if sections.contains(&tag) {
                    zip.leave_out(folder);
                }
            }
            let r = top.get(tag);
            diagnostics.push(Diagnostic::Skipped {
                class: format!("{section} section"),
                at: r.map(|r| r.off).unwrap_or(top.at),
                bytes: r.map(|r| r.data.len()).unwrap_or(0),
            });
        }
    };

    let camera = match top.node(0x01FA).and_then(|n| {
        n.map(|c| {
            let n = c.need(0x34BC)?;
            let camera = crate::archive_settings::camera(&n)?;
            constants.compare(Base::ViewCamera, &n, ConstOwner::Camera(Site::View), 0);
            carried.read_camera(
                Site::View,
                "",
                &camera,
                crate::archive_settings::camera_byte(&n),
            );
            Ok(camera)
        })
        .transpose()
    }) {
        Ok(c) => c,
        Err(_) => {
            lenient("camera", 0x01FA, false);
            None
        }
    };
    // The display settings' own dictionaries: an entity base without an
    // id leading the record (§16.10).
    if let Ok(Some(r)) = top.node(0x01FB) {
        if let Ok(ro) = r.need(0x733C) {
            if let Some(d) = owned_dictionaries(attrs_of(&ro)) {
                dictionaries.push((crate::Owner::RenderingOptions, d));
            }
        }
    }
    // The display settings with their paint-tool flag and their records,
    // which the current-settings document may override (§16.14).
    let view = match top.node(0x01FB).and_then(|n| {
        n.map(|r| {
            let n = r.need(0x733C)?;
            let records: Vec<(u16, Vec<u8>)> = n.kids.iter().map(|k| (k.tag, k.to_vec())).collect();
            let ro = crate::archive_settings::rendering(&n);
            Ok((ro, crate::archive_settings::paint_flag(&n), records))
        })
        .transpose()
    }) {
        Ok(r) => r,
        Err(_) => {
            lenient("rendering", 0x01FB, false);
            None
        }
    };
    let shadows = match top.node(0x0204).and_then(|n| {
        n.map(|s| crate::archive_settings::shadow(&s.need(0x6590)?))
            .transpose()
    }) {
        Ok(s) => s,
        Err(_) => {
            lenient("shadows", 0x0204, false);
            None
        }
    };
    let st = match crate::archive_settings::styles(&top, zip, &mut carried, &mut constants) {
        Ok(st) => st,
        Err(_) => {
            lenient("styles", 0x0206, false);
            Default::default()
        }
    };
    // A setting the current-settings document holds is its value, which
    // SketchUp shows; the records' own values are carried (§16.14). The
    // fingerprints below are taken of the settings so read.
    let mut own_row_display = Vec::new();
    let rendering = view.map(|(mut ro, paint, records)| {
        own_row_display = records
            .iter()
            .filter(|r| matches!(r.0, 0x7384 | 0x7387))
            .cloned()
            .collect();
        if let Some((document, _, _, held)) = &st.current_document {
            let read = ro.clone();
            crate::settings::overlay_items(&mut ro, document, held);
            carried.read_display_records(&ro, &read, records);
        }
        carried.read_paint_flag(Site::View, "", &ro, paint);
        ro
    });
    let layer_index: HashMap<u32, usize> = slots
        .layer
        .iter()
        .filter_map(|(id, i)| Some((*id, usize::from(*i).checked_sub(1)?)))
        .collect();
    let mut unread_previews = Vec::new();
    let (scenes, selected_scene, scene_ids, photo_ids) = match crate::archive_settings::scenes(
        &top,
        &st.names,
        &layer_index,
        zip,
        &mut carried,
        &mut constants,
        &mut unread_previews,
    ) {
        Ok(s) => s,
        Err(_) => {
            lenient("scenes", 0x0207, false);
            (Vec::new(), None, Vec::new(), Vec::new())
        }
    };
    let axes = match top.node(0x01FC).and_then(|n| {
        n.map(|a| crate::archive_settings::axes(&a.need(0x4650)?))
            .transpose()
    }) {
        Ok(a) => a,
        Err(_) => {
            lenient("axes", 0x01FC, false);
            None
        }
    };
    let text_defaults = match crate::archive_settings::text_defaults(&top, &font_ids) {
        Ok(t) => t,
        Err(_) => {
            lenient("text defaults", 0x01FE, false);
            None
        }
    };
    let dimension_defaults = match crate::archive_settings::dimension_defaults(&top, &font_ids) {
        Ok(t) => t,
        Err(_) => {
            lenient("dimension defaults", 0x01FF, false);
            None
        }
    };
    let anti_aliased_textures = uint(top.get(0x020C)).map(|v| v != 0);
    let app_session_count = uint(top.get(0x020D));

    let mut attrs = Vec::new();
    for k in &top.kids {
        if attributes(*k, &mut attrs, 0).is_err() {
            lenient("attributes", k.tag, false);
        }
    }
    diagnostics.extend(unread_previews);
    // The model's properties (§16.8), a dictionary of the model's own.
    let own = read_dictionaries(top.get(0x0209));
    if !own.is_empty() {
        dictionaries.push((crate::Owner::Model, own));
    }
    // The settings' and lists' own dictionaries (§16.10).
    dictionaries.extend(crate::archive_owners::read(
        &top,
        scenes.len(),
        &hatches.index,
    ));

    // Embedded images: every PNG/JPEG in the archive (thumbnails, textures).
    let mut images = Vec::new();
    for (name, size) in zip.list() {
        let kind = match name
            .rsplit('.')
            .next()
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("png") => "png",
            Some("jpg" | "jpeg") => "jpg",
            _ => continue,
        };
        images.push(Image {
            kind: kind.into(),
            bytes: size,
        });
    }

    let material_folders = folder_materials.keys().cloned().collect();
    let mut bare_procedures = HashSet::new();
    let mut features = crate::archive_read_features::features(
        &top,
        zip,
        &hatches,
        &slots.material,
        &slots.layer,
        crate::archive_read_features::Scanned {
            instance_hatch: &instance_hatch_ids,
            snaps: snap_list,
            results: result_list,
            definition_links: &definition_links,
            bare_procedures: &mut bare_procedures,
            carried: &mut carried,
            material_folders: &material_folders,
            object_ids: &mut object_ids,
        },
        &mut diagnostics,
    );
    carried.read_slot_owners(slot_owners(
        &features,
        &materials,
        &folder_materials,
        budget,
    ));
    let units = crate::settings::Units::from_attributes(&attrs);
    let animation = crate::settings::Animation::from_attributes(&attrs);
    features.current_style = st.current.clone();
    budget.check()?;
    // The dictionaries of each material, which are in one place of the list.
    let material_dictionaries: HashMap<usize, &Dicts> = (dictionaries.iter())
        .filter_map(|(owner, d)| match owner {
            crate::Owner::Material(i) => Some((*i, d)),
            _ => None,
        })
        .collect();
    // What the print of a preview takes of the pattern of its material, which
    // others can name too.
    let mut patterns: HashMap<usize, usize> = HashMap::new();
    for &(material, h) in &features.material_hatch {
        let size = features.hatch_patterns.get(h).map_or(0, pattern_size);
        let sum = patterns.entry(material).or_default();
        *sum = sum.saturating_add(size);
    }
    let of_features = (features.material_pbr.len()).saturating_add(features.material_hatch.len());
    for (i, jpeg) in previews {
        budget.charge(of_features.saturating_add(patterns.get(&i).copied().unwrap_or(0)))?;
        let d: Vec<_> = (material_dictionaries.get(&i).into_iter())
            .flat_map(|d| d.iter().map(|d| d.dictionary.clone()))
            .collect();
        if let Some(material) = materials.get(i) {
            carried.read_material_preview(i, material, &d, &features, jpeg);
        }
    }
    carried.read_current_text(&st.styles, st.active, &features, st.current_text);
    carried.read_current_guid(&st.styles, st.active, &features, st.current_guid);
    if let Some((i, s)) = st.active.and_then(|i| Some((i, st.styles.get(i)?))) {
        carried.read_active_style(i, &s.guid, s.settings.clone());
    }
    let active = st.active.and_then(|i| st.styles.get(i));
    carried.read_own_row_display(rendering.as_ref(), active, own_row_display);
    let working = st
        .current_document
        .map(|(settings, items, strokes, _)| crate::WorkingStyle {
            settings,
            items,
            strokes,
            as_read: rendering.clone(),
            hatch_as_read: features.render_hatch.clone(),
            modified_as_read: st.modified,
            stream: None,
            active_as_read: None,
            active_changed: false,
        });
    carried.read_styles(st.documented, working);
    carried.read_loop_uses(loop_uses);
    carried.read_option_sets(option_sets(top.get(0x0200)), &attrs, &units, &animation);
    // The nested blocks' bytes are no part of the model's dictionaries. A
    // cut is reported once for an owner.
    let mut nested = Vec::new();
    let mut cut_owners = std::collections::HashSet::new();
    let mut counts: HashMap<crate::Owner, usize> = HashMap::new();
    let (empty, dictionaries): (Vec<_>, Vec<_>) =
        dictionaries.into_iter().partition(|(_, d)| d.is_empty());
    for (owner, _) in empty {
        carried.values.read_empty_container(owner);
    }
    let dictionaries: Vec<crate::Attributes> = dictionaries
        .into_iter()
        .map(|(owner, held)| {
            let count = counts.entry(owner).or_default();
            let dictionaries = held
                .into_iter()
                .map(|read| {
                    if let Some(level) = read.cut {
                        if cut_owners.insert(owner) {
                            diagnostics.push(Diagnostic::DictionaryNesting { owner, level });
                        }
                    }
                    for &(at, bytes) in &read.long_flags {
                        diagnostics.push(Diagnostic::Skipped {
                            class: "dictionary flag record longer than four bytes".into(),
                            at,
                            bytes,
                        });
                    }
                    for &(at, bytes) in &read.unread_values {
                        diagnostics.push(Diagnostic::UnreadValue { at, bytes });
                    }
                    if !read.nested.is_empty() {
                        nested.push((owner, *count, read.nested, read.unknown));
                    }
                    *count = usize::saturating_add(*count, 1);
                    read.dictionary
                })
                .collect();
            crate::Attributes {
                owner,
                dictionaries,
            }
        })
        .collect();
    budget.check()?;
    let geo_located = crate::model::geo_located_in(&dictionaries);
    object_ids.styles = st.ids;
    object_ids.scenes = scene_ids;
    object_ids.photos = photo_ids;
    // A key the read made is no id of the file's. Nor is a repeated id at
    // the top of the range kept: no write could number a new id past it.
    let held = (definition_links.iter())
        .filter(|l| !fresh.contains(&l.0) && !(top_repeated && l.0 == u32::MAX));
    crate::ObjectIds::places(&mut object_ids.definitions, held.copied());
    crate::ObjectIds::places(
        &mut object_ids.fonts,
        font_ids.iter().map(|(&id, &at)| (id, at)),
    );
    crate::archive_settings::watermark_ids(&top, zip, &mut object_ids);
    let mut model = RawModel {
        cut_short: false,
        carried,
        object_ids,
        image_own,
        edge_textures,
        container: crate::ctx::Container::Archive,
        version,
        model_guid,
        definitions,
        instances,
        geometry,
        materials,
        layers,
        active_layer,
        current_material,
        scenes,
        selected_scene,
        guides,
        attributes: attrs,
        dictionaries,
        classifications: {
            // `0x0205 > 0x6784`: path, name, and the entry that holds the
            // schema (§16.1).
            let mut out = Vec::new();
            let section = top.get(0x0205).map(Node::of);
            if matches!(section, Some(Err(_))) {
                zip.leave_out("classifications/");
            }
            if let Some(Ok(sec)) = section {
                for c in sec.kids.iter().filter(|k| k.tag == 0x6784) {
                    let Ok(c) = Node::of(*c) else {
                        zip.leave_out("classifications/");
                        continue;
                    };
                    let entry = text(c.get(0x6787));
                    let Some(data) = zip.read(&entry).ok().flatten() else {
                        continue;
                    };
                    out.push(crate::Classification {
                        name: text(c.get(0x6786)),
                        source_path: text(c.get(0x6785)),
                        data,
                    });
                }
            }
            out
        },
        thumbnail: zip.read("meta/model_thumbnail.png").ok().flatten(),
        preview: zip.read("meta/preview_thumbnail.png").ok().flatten(),
        images,
        camera,
        rendering,
        shadows,
        units,
        styles: st.styles,
        active_style: st.active,
        watermarks: st.current_watermarks,
        fonts,
        texts,
        dimensions,
        radial_dimensions,
        axes,
        text_defaults,
        dimension_defaults,
        anti_aliased_textures,
        style_modified: st.modified,
        app_session_count,
        revision: None,
        save_history: Vec::new(),
        features,
        animation,
        geo_located,
        definition_links,
        layer_links,
        material_links,
        diagnostics,
    };
    charge_shared(&model, budget)?;
    let mut carried = std::mem::take(&mut model.carried);
    constants.photos(&top, &model.object_ids.photos);
    constants.watermarks(&top, zip, &model);
    constants.image_marks(&model, &image_marks);
    let found = constants.finish(&model, &mut carried);
    model.diagnostics.extend(found);
    carried.read_planes(planes);
    carried.read_arcs(arc_values);
    for (at, records) in text_records {
        if let Some(text) = model.texts.get(at) {
            as_read.read_text(text, records);
        }
    }
    // The prints of the containers, then their entity lists.
    let beside = crate::entity_order::Beside::of(&model);
    for run in &model.geometry {
        budget.charge(beside.cost(run).saturating_mul(2))?;
    }
    let prints = crate::archive_build::container_prints(&model);
    budget.check()?;
    for (run, bounds, odd) in bounds_read {
        if let Some(&print) = prints.get(run) {
            as_read.read_container(print, bounds, odd);
        }
    }
    carried.read_as_read(as_read);
    // Of a folder the print holds those in it, and its place is counted out
    // among all of them. The folder tree is walked once for the whole read
    // (`folder_identities`), so its size is charged once, not per block.
    if nested
        .iter()
        .any(|b| matches!(b.0, crate::Owner::LayerFolder(_)))
    {
        budget.charge(folders_size(&model.features.layer_folders))?;
    }
    carried.read_dictionaries(&model, nested);
    let word = (top.node(0x01FF).ok().flatten())
        .and_then(|s| s.node(0x5FB4).ok().flatten())
        .and_then(|r| <[u8; 4]>::try_from(r.get(0x5FC5)?.data).ok());
    if let Some(word) = word {
        carried
            .values
            .read_dimension_word(model.dimension_defaults.as_ref(), word);
    }
    for procedure in &model.features.procedures {
        if bare_procedures.contains(&procedure.definition) {
            carried.values.read_bare_procedure(procedure);
        }
    }
    for (index, path) in &thumbnail_paths {
        carried.read_thumbnail_name(&model, *index, path);
    }
    carried.values.settle_containers(&model);
    if !(unmarked.is_empty() && unpreviewed.is_empty() && fontless.is_empty()) {
        let absent = Arc::make_mut(&mut carried.values.absent);
        absent.read(&model, &unmarked, &unpreviewed);
        for print in fontless {
            absent.read_font(print);
        }
    }
    carried.values.settle_styles(&model);
    let bare = crate::archive_settings::watermarks_without_fitting(&top, zip);
    carried.values.read_bare_watermarks(&model, &bare);
    let times = crate::archive_settings::watermark_times(&top, zip);
    carried.read_watermark_times(&model, &times);
    for (run, ids) in order_ids {
        entity_order.read_list(run, crate::entity_order::by_ids(&model, &beside, run, &ids));
    }
    carried.read_entity_order(entity_order);
    model.carried = carried;
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(tag: u16, payload: &[u8]) -> Vec<u8> {
        let mut v = tag.to_le_bytes().to_vec();
        v.extend((payload.len() as u32).to_le_bytes());
        v.extend(payload);
        v
    }
    fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
        parts.concat()
    }
    fn header(id: u8) -> Vec<u8> {
        rec(
            DRAWING,
            &cat(&[
                rec(ENTITY, &rec(ENTITY_ID, &[id])),
                rec(DRAWING_FLAGS, &[6]),
            ]),
        )
    }
    fn vertex(id: u8, x: f64) -> Vec<u8> {
        let p: Vec<u8> = [x, 0.0, 0.0].iter().flat_map(|c| c.to_le_bytes()).collect();
        rec(
            VERTEX,
            &cat(&[rec(ENTITY, &rec(ENTITY_ID, &[id])), rec(VERTEX_POINT, &p)]),
        )
    }
    fn edge(id: u8, a: u8, b: u8) -> Vec<u8> {
        rec(
            EDGE,
            &cat(&[header(id), rec(EDGE_START, &[a]), rec(EDGE_END, &[b])]),
        )
    }
    fn face(id: u8, edges: &[u8]) -> Vec<u8> {
        let uses: Vec<Vec<u8>> = edges
            .iter()
            .map(|&e| {
                rec(
                    EDGE_USE,
                    &cat(&[rec(EDGE_USE_EDGE, &[e]), rec(EDGE_USE_FORWARD, &[1])]),
                )
            })
            .collect();
        let lp = rec(LOOP, &rec(LOOP_USES, &cat(&uses)));
        rec(
            FACE,
            &cat(&[
                header(id),
                rec(FACE_PLANE, &[0u8; 32]),
                rec(FACE_LOOPS, &lp),
            ]),
        )
    }

    /// A triangle whose loop names a missing edge is dropped whole and
    /// recorded; its intact twin is kept with its full ring.
    #[test]
    fn unresolved_edge_use_drops_the_face() {
        let body = cat(&[
            header(1),
            rec(
                VERTICES,
                &cat(&[vertex(2, 0.0), vertex(3, 1.0), vertex(4, 2.0)]),
            ),
            rec(
                EDGES,
                &cat(&[edge(5, 2, 3), edge(6, 3, 4), edge(7, 4, 2), edge(8, 2, 9)]),
            ),
            rec(FACES, &cat(&[face(10, &[5, 6, 7]), face(11, &[5, 6, 99])])),
        ]);
        let tree = rec(ENTITIES, &body);
        let n = Node::of(records(&tree, 0, crate::budget::unlimited()).unwrap()[0]).unwrap();
        let slots = Slots {
            material: HashMap::new(),
            layer: HashMap::new(),
            definition_name: HashMap::new(),
            hatch: HashMap::new(),
        };
        let mut diags = Vec::new();
        let b = container(&n, 0, 0, None, &slots, &mut diags).unwrap();
        let mesh = &b.run.mesh;
        assert_eq!(mesh.edges.len(), 3, "edge 8 has an unresolvable end");
        assert_eq!(mesh.faces.len(), 1);
        assert_eq!(mesh.faces[0].pid, 10);
        assert_eq!(mesh.faces[0].outer.len(), 3);
        let skipped: Vec<_> = diags
            .iter()
            .map(|d| match d {
                Diagnostic::Skipped { class, .. } => class.as_str(),
                _ => "other",
            })
            .collect();
        assert_eq!(skipped, ["edge", "face"]);
    }
}

#[cfg(test)]
mod slot_tests {
    use super::slot_of;

    #[test]
    fn a_slot_never_wraps() {
        assert_eq!(slot_of(0), Some(1));
        assert_eq!(slot_of(65_533), Some(65_534));
        assert_eq!(slot_of(65_534), Some(65_535));
        assert_eq!(slot_of(65_535), None);
        assert_eq!(slot_of(usize::MAX), None);
    }
}
