//! The census: a file as a flat list of typed leaves, so that two files can
//! be compared without the model between them.
//!
//! # Paths
//!
//! A path names a kind of value, not one instance of it: the instance is the
//! owner, or else the order among leaves of the same path.
//!
//! - Archive container: the ZIP entry name first, then for `model.dat` (and
//!   every other `.dat` entry) the record tags from the root in hexadecimal,
//!   `model.dat/01f4/01f6/1388/1389/09c4/09c5[0]`, and for an XML entry the
//!   element path and the attribute,
//!   `…/material.xml/materialDocument/mat:material@trans` (an element with an
//!   `id` attribute is named with it, `sty:item[1014]`, and an element's
//!   text is `#text`). An XML name is its expanded name, `{URI}local`, the
//!   URI left out where it is the parent element's; never its prefix. A
//!   record the readers parse as records, though the record tree keeps it
//!   a leaf (the hatch patterns, layer folders, polylines, ...), is walked
//!   as records. Any other entry is one [`LeafValue::Bytes`] leaf named by
//!   the entry. Every leaf of an entry has a path that starts with the
//!   entry's name, save that the folder of a material or a hatch pattern
//!   is `*` (`materials/*/material.xml/…`). The version label of the
//!   header is `header/version`.
//! - Stream container: the layout struct and field names,
//!   `Edge17.drawbase.hidden`; an element of a fixed array is `name[i]`, an
//!   option set, a dictionary entry or a style item is named by its name,
//!   key or id (`Style17.items[1014]`). The fields between the objects are
//!   `File17.…`.
//!
//! # Owners
//!
//! Archive container: the persistent id of the nearest record that holds an
//! entity base (`0x05dc > 0x05de`, also through a drawing element, a guide
//! base, a curve base, an instance or an entity container); every leaf of
//! an entry in a material's or a hatch pattern's folder, that material or
//! pattern. Stream
//! container: the persistent id of the object the field is in; an object
//! with none (a material at 2017, an image) has a stand-in, [`SYNTHETIC`]
//! derived from a holder's identity and the field that points at it (for a
//! named object, from its class and name; a dictionary also its name, a
//! placement its position among the placements), the least of those over its
//! holders. In a release that stores no persistent ids every entity's owner id
//! is [`LOCAL`] plus its store-map slot, the id the reader gives it (a
//! dictionary container, dictionary or placement is derived as above); so is
//! that of an object whose id another object holds too ([`occurrences`]).
//! An option set of an archive file is owned by a stand-in for its name.
//!
//! # Values
//!
//! Store-map slot numbers of the stream container and positions in an
//! archive file are not values. Every `f64` is its own [`LeafValue::Float`]
//! leaf (a point is three), and every reference to an entity, a persistent
//! id itself included, is a [`LeafValue::Ids`], so that an id map applies to
//! it. A null reference is id 0. A stream pointer is given as the owner id
//! of the object it names.
//!
//! An archive leaf record's type comes from its tag: the tags the writers
//! emit as ids, numbers, strings or floats, and the display settings by
//! their table. A tag of unknown type is an [`LeafValue::Int`] up to 8
//! bytes (little-endian, unsigned) and [`LeafValue::Bytes`] past that.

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

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use crate::archive_tree::{Body as RBody, Record};
use crate::settings::{RoKind, RO_FIELDS};
use crate::stream_ar::S16;
use crate::stream_file::{
    Anchor17, ArcCurve17, AttrContainer, AttrNamed, AttrVal, Axes17, BackgroundImage17, Blob, Body,
    Camera17, Curve17, Def17, Dib, Dimension17, Drawbase, Edge17, EdgeUse17, Entry, Face17, File17,
    Font17, Ftc17, GuideLine17, GuidePoint17, Instance17, InstanceClass, Layer17, LayerGroup17,
    LineStyle17, Loop17, Material17, Obj, OptionSet, Polyline17, Pre, Ptr, RadialDimension17,
    Relationship17, Rendering17, Scene17, SchemaZip, SectionPlane17, Shadow17, Space, Strokes17,
    Style17, StyleItem, StyleVal, Text17, Texture17, Thumbnail, Vertex17, Watermark17, CLASSES,
    RENDERING_LEN,
};
use crate::{Container, Error};

/// One value of a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    /// Where the value sits (see the module documentation).
    pub path: String,
    /// The persistent id of the entity or owner the value belongs to; `None`
    /// where there is none.
    pub owner: Option<u32>,
    /// The value.
    pub value: LeafValue,
}

/// The value of a [`Leaf`].
#[derive(Debug, Clone, PartialEq)]
pub enum LeafValue {
    /// An integer or a boolean (0 or 1).
    Int(i128),
    /// A floating-point number.
    Float(f64),
    /// A string.
    Str(String),
    /// Entity ids: one for a single reference, several for a list.
    Ids(Vec<u32>),
    /// Bytes that are not decoded further.
    Bytes {
        /// Their length.
        len: usize,
        /// A hash of them.
        hash: u64,
    },
}

/// The ids a write renumbered: the id in the source to the id written. An id
/// that is not a key was written as it was.
///
/// A model that holds one id on several entities (a stream file can) keeps
/// it on the first and gives the others fresh ids; the map holds the first
/// renumbering of such an id only.
pub type IdMap = BTreeMap<u32, u32>;

/// Where the stand-in owner ids of stream objects without a persistent id
/// start: above every id a corpus file holds, and far enough below
/// `u32::MAX` that a test may add to one.
pub const SYNTHETIC: u32 = 0x6000_0000;

/// Where the owner ids of a stream file of a release that stores no
/// persistent ids start: this plus the object's store-map slot (or its
/// in-place id). Two files' slots name different objects, so such an id is
/// the same entity in another file only through an [`IdMap`]: a census
/// write maps the slot each entity was read from to the slot it was written
/// at.
pub const LOCAL: u32 = 0x8000_0000;

/// The leaves of a file of either container, in file order.
pub fn leaves(bytes: &[u8]) -> Result<Vec<Leaf>, Error> {
    let mut out = Vec::new();
    leaves_into(bytes, &IdMap::new(), &mut |l| out.push(l))?;
    Ok(out)
}

/// [`leaves`], each leaf handed to `sink` as it is made. `numbering` renames
/// the ids of holders before the stand-in ids of the objects they hold are
/// derived: for a written file, the written id of each entity to the
/// source's, so that the two files derive one stand-in for one object.
pub fn leaves_into(
    bytes: &[u8],
    numbering: &IdMap,
    sink: &mut dyn FnMut(Leaf),
) -> Result<(), Error> {
    match crate::detect_container(bytes) {
        Container::Stream => stream_leaves(bytes, numbering, sink),
        Container::Archive => archive_leaves(bytes, sink),
        Container::Unknown => Err(Error::not_sketchup("not a .skp file".into())),
    }
}

/// The catalogue of an archive file (design D8), as the lines of the
/// crate's tables: its (parent, tag) pairs of `model.dat`, those of
/// `meta/meta.dat`, and its entry-name patterns.
pub fn catalogue(bytes: &[u8]) -> Result<[std::collections::BTreeSet<String>; 3], Error> {
    let doc = crate::ArchiveDocument::open(bytes)?;
    let dat = doc
        .entry("model.dat")
        .ok_or_else(|| Error::damaged("2026 container without model.dat".into()))?;
    let names: Vec<String> = doc.entry_names().into_iter().map(String::from).collect();
    Ok(crate::archive_catalogue::pairs_of(
        dat,
        doc.entry("meta/meta.dat"),
        &names,
    ))
}

fn hash(b: &[u8]) -> u64 {
    // FNV-1a.
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &x in b {
        h ^= x as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn bytes_value(b: &[u8]) -> LeafValue {
    LeafValue::Bytes {
        len: b.len(),
        hash: hash(b),
    }
}

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len().saturating_mul(2));
    for x in b {
        let _ = write!(s, "{x:02x}");
    }
    s
}

// ---------------------------------------------------------------- id map

/// An entity whose persistent id a write replaced, because the model held
/// none (zero) or another entity held it first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replaced {
    /// The entity: its kind, its run and its index in the run's list, as
    /// the model places it.
    pub entity: crate::Owner,
    /// The id the model held: 0 for none.
    pub from: u32,
    /// The id written.
    pub to: u32,
}

/// What a write did to the ids of the model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WriteIds {
    /// Each id renumbered, by the id. A stream file of a release without
    /// ids gives the slot an entity was read from to the slot written.
    pub map: IdMap,
    /// Each replacement, by the entity it belongs to: the only way to tell
    /// apart entities that held one id, or none (`per_occurrence`).
    pub replaced: Vec<Replaced>,
}

#[derive(Default)]
struct Recorder {
    map: IdMap,
    replaced: Vec<Replaced>,
    /// The slot map of a release whose writer reads its own file back
    /// before it is done ([`composed_slots`]).
    slots: Option<IdMap>,
}

thread_local! {
    static RECORDER: RefCell<Option<Recorder>> = const { RefCell::new(None) };
    static READ_OWNERS: RefCell<Option<HashMap<usize, crate::Owner>>> =
        const { RefCell::new(None) };
}

/// A writer gave the entity whose model id is `from` the id `to`. Recorded
/// only while [`recording`] runs, and only when the two differ and `from`
/// is an id (nonzero).
pub(crate) fn renumbered(from: u32, to: u64) {
    if from == 0 || from as u64 == to {
        return;
    }
    let Ok(to) = u32::try_from(to) else { return };
    RECORDER.with(|r| {
        if let Some(rec) = r.borrow_mut().as_mut() {
            rec.map.entry(from).or_insert(to);
        }
    });
}

/// A writer replaced the id `from` (0 for none) of `entity` with `to`, a
/// fresh one. Recorded only while [`recording`] runs.
pub(crate) fn replaced(entity: Option<crate::Owner>, from: u32, to: u64) {
    let (Some(entity), Ok(to)) = (entity, u32::try_from(to)) else {
        return;
    };
    if from as u64 == to as u64 {
        return;
    }
    RECORDER.with(|r| {
        if let Some(rec) = r.borrow_mut().as_mut() {
            rec.replaced.push(Replaced { entity, from, to });
        }
    });
}

/// The slot map of a stream write whose file is read back and written
/// again before it is done (release 3, §14): the model id of each entity
/// (its slot as read) to the slot it ends at. Recorded only while
/// [`recording`] runs.
pub(crate) fn composed_slots(map: IdMap) {
    RECORDER.with(|r| {
        if let Some(rec) = r.borrow_mut().as_mut() {
            rec.slots = Some(map);
        }
    });
}

/// Whether [`recording`] runs: the writer works out [`composed_slots`] only
/// then.
pub(crate) fn is_recording() -> bool {
    RECORDER.with(|r| r.borrow().is_some())
}

/// Run `f`, a write, and return what it returns with the ids it renumbered,
/// and the composed slot map if it recorded one.
pub(crate) fn recording<T>(f: impl FnOnce() -> T) -> (T, WriteIds, Option<IdMap>) {
    struct Restore(Option<Recorder>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let prev = self.0.take();
            RECORDER.with(|r| *r.borrow_mut() = prev);
        }
    }
    let prev = RECORDER.with(|r| r.replace(Some(Recorder::default())));
    let restore = Restore(prev);
    let out = f();
    let rec = RECORDER.with(|r| r.borrow_mut().take()).unwrap_or_default();
    drop(restore);
    let ids = WriteIds {
        map: rec.map,
        replaced: rec.replaced,
    };
    (out, ids, rec.slots)
}

/// The reader placed the object of each map slot as `owners` says. Kept
/// only while [`occurrences`] reads.
pub(crate) fn read_owners(owners: &HashMap<usize, crate::Owner>) {
    READ_OWNERS.with(|r| {
        if let Some(m) = r.borrow_mut().as_mut() {
            m.extend(owners.iter().map(|(&k, &v)| (k, v)));
        }
    });
}

/// An object of a stream file whose persistent id does not name it: the
/// id is zero, or another object holds it too. Its owner in the leaves is
/// a stand-in ([`SYNTHETIC`]) or its slot ([`LOCAL`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Occurrence {
    /// The entity the reader made of it.
    pub entity: crate::Owner,
    /// Its owner id in [`leaves`].
    pub owner: u32,
    /// The persistent id the file holds for it.
    pub pid: u32,
}

/// The objects of a stream file that [`leaves`] cannot name by their
/// persistent id, with the entity the reader made of each. Empty for an
/// archive file and for a release that stores no ids.
pub fn occurrences(bytes: &[u8]) -> Result<Vec<Occurrence>, Error> {
    Ok(parse_with_occurrences(bytes)?.1)
}

/// The model of `bytes` and its [`occurrences`], from one parse.
pub fn parse_with_occurrences(bytes: &[u8]) -> Result<(crate::RawModel, Vec<Occurrence>), Error> {
    struct Restore(Option<HashMap<usize, crate::Owner>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let prev = self.0.take();
            READ_OWNERS.with(|r| *r.borrow_mut() = prev);
        }
    }
    let prev = READ_OWNERS.with(|r| r.replace(Some(HashMap::new())));
    let restore = Restore(prev);
    let read = crate::RawModel::parse(bytes);
    let placed = READ_OWNERS
        .with(|r| r.borrow_mut().take())
        .unwrap_or_default();
    drop(restore);
    let model = read?;
    if crate::detect_container(bytes) != Container::Stream {
        return Ok((model, Vec::new()));
    }
    let mut f = File17::read(bytes)?;
    if !f.release.has_pids() {
        return Ok((model, Vec::new()));
    }
    let pid_of = pids_by_slot(&mut f);
    let ident = identities(&f, &pid_of, &IdMap::new())?;
    let mut out: Vec<Occurrence> = placed
        .into_iter()
        .filter_map(|(slot, entity)| {
            let slot = u32::try_from(slot).ok()?;
            let owner = *ident.get(&slot)?;
            let pid = *pid_of.get(&slot)?;
            (owner != pid).then_some(Occurrence { entity, owner, pid })
        })
        .collect();
    out.sort_by_key(|o| o.owner);
    Ok((model, out))
}

/// The id map of a write of a stream file's model, per occurrence: `ids`
/// with each object of `occ` (the source's [`occurrences`]) mapped to the
/// id its entity was written with. Each entity the write replaced an id of
/// maps to the replacement; of the objects that held one id, the one whose
/// entity kept it maps to it. A map entry keyed by an id that no single
/// object holds is dropped: it named whichever entity came first.
pub fn per_occurrence(ids: &WriteIds, occ: &[Occurrence]) -> IdMap {
    if occ.is_empty() {
        return ids.map.clone();
    }
    let shared: std::collections::HashSet<u32> = occ.iter().map(|o| o.pid).collect();
    let mut out: IdMap = ids
        .map
        .iter()
        .filter(|(s, _)| !shared.contains(s))
        .map(|(&s, &w)| (s, w))
        .collect();
    let by_entity: HashMap<crate::Owner, u32> =
        ids.replaced.iter().map(|r| (r.entity, r.to)).collect();
    let mut kept: HashMap<u32, Vec<u32>> = HashMap::new();
    for o in occ {
        match by_entity.get(&o.entity) {
            Some(&w) => {
                out.insert(o.owner, w);
            }
            None if o.pid != 0 => kept.entry(o.pid).or_default().push(o.owner),
            None => {}
        }
    }
    for (pid, owners) in kept {
        if let [one] = owners.as_slice() {
            out.insert(*one, pid);
        }
    }
    out
}

/// As [`per_occurrence`], with the written file's [`occurrences`]: a source
/// occurrence whose entity is a written occurrence maps to that one's owner,
/// so that objects that keep one shared id are not paired at random; those
/// with no id and the others as [`per_occurrence`] maps them.
pub fn per_occurrence_written(
    ids: &WriteIds,
    source: &[Occurrence],
    written: &[Occurrence],
) -> IdMap {
    let mut out = per_occurrence(ids, source);
    let by_entity: HashMap<crate::Owner, u32> =
        written.iter().map(|o| (o.entity, o.owner)).collect();
    // An object with no id is named by what it is, the same in both files;
    // its place in the model is not its identity.
    for o in source.iter().filter(|o| o.pid != 0) {
        if let Some(&w) = by_entity.get(&o.entity) {
            out.insert(o.owner, w);
        }
    }
    out
}

/// The persistent id the preamble of each object holds, by slot. The file
/// is not changed; a copy of one read from a file could overflow the stack.
fn pids_by_slot(f: &mut File17) -> HashMap<u32, u32> {
    fn visit(p: &mut Ptr, out: &mut HashMap<u32, u32>) {
        if let Ptr::New(o) = p {
            if let Some(pre) = o.body.pre() {
                out.insert(o.id, pre.pid);
            }
            for q in crate::stream_file::body_ptrs(&mut o.body) {
                visit(q, out);
            }
        }
    }
    let mut out = HashMap::new();
    for p in crate::stream_file::file_ptrs(f) {
        visit(p, &mut out);
    }
    out
}

/// The ids of a stream write at a release that stores no persistent ids:
/// an entity's model id is the slot it was read from (§14), and the id
/// written is the slot it was written at, both as owner ids ([`LOCAL`]).
/// `built` is the file the writer built, whose preambles hold the model
/// ids, and `slots` the slot each of its objects is written at. Release 3,
/// whose file the writer reads back before it is done, holds no model ids
/// there and gives an empty map.
pub(crate) fn slot_map(built: &File17, slots: &HashMap<u32, u32>) -> IdMap {
    fn visit(p: &mut Ptr, slots: &HashMap<u32, u32>, map: &mut IdMap) {
        if let Ptr::New(o) = p {
            let pid = o.body.pre().map_or(0, |x| x.pid);
            if let (true, Some(&slot)) = (pid != 0, slots.get(&o.id)) {
                map.insert(LOCAL | (pid & 0x7FFF_FFFF), LOCAL | (slot & 0x7FFF_FFFF));
            }
            for q in crate::stream_file::body_ptrs(&mut o.body) {
                visit(q, slots, map);
            }
        }
    }
    let mut f = built.clone();
    let mut map = IdMap::new();
    for p in crate::stream_file::file_ptrs(&mut f) {
        visit(p, slots, &mut map);
    }
    map
}

// ---------------------------------------------------------------- stream

fn stream_leaves(bytes: &[u8], numbering: &IdMap, sink: &mut dyn FnMut(Leaf)) -> Result<(), Error> {
    let mut f = File17::read(bytes)?;
    let pid_of = pids_by_slot(&mut f);
    let ident = identities(&f, &pid_of, numbering)?;
    drop(pid_of);
    let mut s = Stream::new(&f, Walk::Emit { ident, sink });
    s.file(&f);
    Ok(())
}

/// The owner id of every object of the file, by slot (design D12): an
/// identity-only walk, then the stand-in of each object the file does not
/// name by an id.
fn identities(
    f: &File17,
    pid_of: &HashMap<u32, u32>,
    numbering: &IdMap,
) -> Result<HashMap<u32, u32>, Error> {
    let mut count: HashMap<u32, u32> = HashMap::new();
    for &pid in pid_of.values().filter(|&&p| p != 0) {
        let n = count.entry(pid).or_default();
        *n = n.saturating_add(1);
    }
    let mut s = Stream::new(
        f,
        Walk::Identify(Graph {
            shared: count
                .into_iter()
                .filter(|&(_, n)| n > 1)
                .map(|(p, _)| p)
                .collect(),
            slots: !f.release.has_pids(),
            ..Graph::default()
        }),
    );
    s.file(f);
    let Walk::Identify(g) = s.walk else {
        // The walk made above is of this kind to its end.
        return Ok(HashMap::new());
    };
    g.resolve(numbering)
}

/// The walk of a stream file: to learn who holds what, or to emit leaves.
enum Walk<'a> {
    Identify(Graph),
    Emit {
        ident: HashMap<u32, u32>,
        sink: &'a mut dyn FnMut(Leaf),
    },
}

/// What the identity walk learns of the objects.
#[derive(Default)]
struct Graph {
    /// The persistent ids more than one object holds: such an object's
    /// owner id is its slot, as in a release without ids, so that each is
    /// its own owner (`per_occurrence` maps it).
    shared: std::collections::HashSet<u32>,
    /// A release that stores no persistent ids (§14).
    slots: bool,
    /// Objects the file names: slot to owner id.
    fixed: HashMap<u32, u32>,
    /// Objects it does not: slot to what their stand-in is made of.
    loose: HashMap<u32, Loose>,
    /// The holders of the loose objects that have no name of their own:
    /// (object, holder slot or 0 for the file, hash of the field, position).
    held: Vec<(u32, u32, u64, u32)>,
}

struct Loose {
    class: &'static str,
    /// A hash of the object's name, where the class has one.
    name: Option<u64>,
    /// Whether the name alone identifies it (its holders do not).
    by_name: bool,
    placement: bool,
    /// The holder that writes it: the first to point at it. Pointers back
    /// from what it holds come later.
    born: Option<u32>,
}

/// The classes whose objects have a name that identifies them among their
/// class, whoever holds them.
fn own_name(b: &Body) -> Option<String> {
    Some(match b {
        Body::Material(v) => v.name.text(),
        Body::Layer(v) => v.name.text(),
        Body::Def(v) => v.name.text(),
        Body::Style(v) => v.name.text(),
        Body::LineStyle(v) => v.name.text(),
        Body::LayerGroup(v) => v.name.text(),
        Body::Scene(v) => v.name.text(),
        Body::Font(v) => format!("{}\u{0}{}", v.name.text(), hex(&v.tail)),
        Body::Watermark(v) => format!("{}\u{0}{}", v.name.text(), v.time),
        _ => return None,
    })
}

fn mix(parts: &[u64]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for p in parts {
        for b in p.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    // FNV's low bits are weak; the ids are its remainder.
    h ^= h >> 31;
    h = h.wrapping_mul(0x7fb5_d329_728e_a185);
    h ^ (h >> 27)
}

/// The stand-ins of one class: the range [`SYNTHETIC`] to [`LOCAL`] is cut
/// into 64, one for each class, so that two stand-ins tell whether they are
/// of one class.
const CLASS_BITS: u32 = 23;
const STAND_INS: u32 = 1 << CLASS_BITS;

/// The stand-ins given so far, each by the hash of what names an object: the
/// place of its class's range it hashes to, or the next free one. Equal hashes must
/// come one after another, in the order of the objects.
#[derive(Default)]
struct StandIns {
    taken: std::collections::HashSet<u32>,
    /// The last class and hash, and where the next of them starts to look.
    last: Option<(u32, u64, u32)>,
}

impl StandIns {
    /// An error once a class has no number left.
    fn give(&mut self, class: &str, hash: u64) -> Result<u32, Error> {
        let numbered = CLASSES.iter().zip(0u32..);
        let class = { numbered }.find(|(c, _)| **c == class).map_or(63, |x| x.1);
        let next = |at: u32| at.wrapping_add(1) % STAND_INS;
        let mut at = match self.last {
            Some((c, h, next)) if (c, h) == (class, hash) => next,
            _ => (hash.checked_rem(u64::from(STAND_INS)))
                .and_then(|at| u32::try_from(at).ok())
                .unwrap_or(0),
        };
        let mut tries = 0u32;
        while !self.taken.insert(class << CLASS_BITS | at) {
            at = next(at);
            tries = tries.saturating_add(1);
            if tries >= STAND_INS {
                return Err(Error::limit(format!(
                    "more than {STAND_INS} objects of one class"
                )));
            }
        }
        self.last = Some((class, hash, next(at)));
        // Three fields of one word: no bit is shared.
        Ok(SYNTHETIC | (class << CLASS_BITS) | at)
    }
}

impl Graph {
    fn add(&mut self, o: &Obj, own_layer: bool) {
        let slot = o.id;
        let pre = o.body.pre();
        let dependent = matches!(
            o.body,
            Body::AttrContainer(_) | Body::AttrNamed(_) | Body::Ftc(_)
        ) || pre.is_none();
        let fixed = match pre {
            _ if self.slots && !dependent => Some(LOCAL | (slot & 0x7FFF_FFFF)),
            _ if self.slots => None,
            Some(pre) if pre.pid == 0 => None,
            Some(pre) if self.shared.contains(&pre.pid) => Some(LOCAL | (slot & 0x7FFF_FFFF)),
            Some(pre) => Some(pre.pid),
            None => None,
        };
        match fixed {
            Some(id) => {
                self.fixed.insert(slot, id);
            }
            None => {
                let name = match &o.body {
                    Body::AttrNamed(v) => Some(hash(v.name.text().as_bytes())),
                    b => own_name(b).map(|n| hash(n.as_bytes())),
                };
                self.loose.insert(
                    slot,
                    Loose {
                        class: o.body.class_name(),
                        name,
                        by_name: name.is_some()
                            && !matches!(o.body, Body::AttrNamed(_))
                            && !(own_layer && matches!(o.body, Body::Layer(_))),
                        placement: matches!(o.body, Body::Ftc(_)),
                        born: None,
                    },
                );
            }
        }
    }

    /// The object in `slot` is pointed at by `holder` through the field.
    fn hold(&mut self, slot: u32, holder: u32, field: u64, at: u32) {
        if let Some(l) = self.loose.get_mut(&slot).filter(|l| !l.by_name) {
            l.born.get_or_insert(holder);
            self.held.push((slot, holder, field, at));
        }
    }

    /// The owner id of every object. A stand-in is made of the holder's, so
    /// objects are resolved in layers: those held by named objects first.
    fn resolve(mut self, numbering: &IdMap) -> Result<HashMap<u32, u32>, Error> {
        // A slot of the written file that the numbering does not take back
        // to the source is no slot of the source: it is put past every id,
        // so that no stand-in is made of the source's object there.
        let renamed = |id: u32| match numbering.get(&id) {
            Some(&s) => u64::from(s),
            None if id >= LOCAL && !numbering.is_empty() => u64::from(id) | 1 << 32,
            None => u64::from(id),
        };
        let class_of = |slot: &u32| self.loose.get(slot).map_or("", |l| l.class);
        let mut out = std::mem::take(&mut self.fixed);
        let mut stand_ins = StandIns::default();
        // Named objects, in the order of their names' hashes.
        let mut named: Vec<(u64, u32)> = self
            .loose
            .iter()
            .filter(|(_, l)| l.by_name)
            .map(|(&slot, l)| (mix(&[hash(l.class.as_bytes()), l.name.unwrap_or(0)]), slot))
            .collect();
        named.sort_unstable();
        for (h, slot) in named {
            out.insert(slot, stand_ins.give(class_of(&slot), h)?);
        }
        self.held.sort_unstable();
        let mut left: Vec<u32> = self
            .loose
            .keys()
            .copied()
            .filter(|s| !out.contains_key(s))
            .collect();
        left.sort_unstable();
        while !left.is_empty() {
            let mut ready: Vec<(u64, u32)> = Vec::new();
            let mut later = Vec::new();
            for &slot in &left {
                let Some(l) = self.loose.get(&slot) else {
                    continue;
                };
                // An object waits for the one that writes it only: what it
                // holds itself may point back at it.
                let waits = l
                    .born
                    .is_some_and(|h| self.loose.contains_key(&h) && !out.contains_key(&h));
                if waits {
                    later.push(slot);
                    continue;
                }
                let from = self.held.partition_point(|h| h.0 < slot);
                let mut least: Option<u64> = None;
                for &(_, holder, field, at) in
                    self.held.iter().skip(from).take_while(|h| h.0 == slot)
                {
                    let id = match holder {
                        0 => Some(0),
                        h => out.get(&h).map(|&i| renamed(i)),
                    };
                    let Some(id) = id else { continue };
                    // A placement is told by its place among the
                    // placements, another object by its name, else by its
                    // place in the field.
                    let disc = match (l.placement, l.name) {
                        (false, Some(n)) => n,
                        _ => u64::from(at),
                    };
                    let h = mix(&[hash(l.class.as_bytes()), id, field, disc]);
                    least = Some(least.map_or(h, |x| x.min(h)));
                }
                let h = least.unwrap_or_else(|| mix(&[hash(l.class.as_bytes())]));
                ready.push((h, slot));
            }
            if ready.is_empty() {
                // Objects that hold each other: by class alone.
                ready = later
                    .drain(..)
                    .map(|s| (mix(&[hash(class_of(&s).as_bytes())]), s))
                    .collect();
            }
            ready.sort_unstable();
            for (h, slot) in ready {
                out.insert(slot, stand_ins.give(class_of(&slot), h)?);
            }
            left = later;
        }
        Ok(out)
    }
}

struct Stream<'a> {
    walk: Walk<'a>,
    path: String,
    owner: Option<u32>,
    /// The slot of the object being walked, 0 outside one.
    holder: u32,
    /// The release whose layout the display-settings blocks have.
    display: crate::Release,
    /// Whether they hold the whole 2017 block, so that the display
    /// settings' table names their bytes.
    named_rendering: bool,
    /// Whether they hold the fog's lengths where the 2017 layout does.
    fog_in_place: bool,
}

impl<'a> Stream<'a> {
    fn new(f: &File17, walk: Walk<'a>) -> Stream<'a> {
        Stream {
            walk,
            path: "File17".to_string(),
            owner: None,
            holder: 0,
            display: f.display_release(),
            named_rendering: f.display_release() >= crate::Release::R2017,
            fog_in_place: f.display_release() >= crate::Release::R6,
        }
    }
}

fn struct_name(b: &Body) -> &'static str {
    match b {
        Body::VersionMap(_) => "CVersionMap",
        Body::Dib(_) => "Dib",
        Body::Camera(_) => "Camera17",
        Body::Thumbnail(_) => "Thumbnail",
        Body::AttrContainer(_) => "AttrContainer",
        Body::AttrNamed(_) => "AttrNamed",
        Body::Material(_) => "Material17",
        Body::Layer(_) => "Layer17",
        Body::Def(_) => "Def17",
        Body::Vertex(_) => "Vertex17",
        Body::Edge(_) => "Edge17",
        Body::EdgeUse(_) => "EdgeUse17",
        Body::Loop(_) => "Loop17",
        Body::Face(_) => "Face17",
        Body::ArcCurve(_) => "ArcCurve17",
        Body::Curve(_) => "Curve17",
        Body::Instance(_) => "Instance17",
        Body::Relationship(_) => "Relationship17",
        Body::Ftc(_) => "Ftc17",
        Body::Font(_) => "Font17",
        Body::Dimension(_) => "Dimension17",
        Body::RadialDimension(_) => "RadialDimension17",
        Body::Polyline(_) => "Polyline17",
        Body::Text(_) => "Text17",
        Body::SectionPlane(_) => "SectionPlane17",
        Body::LineStyle(_) => "LineStyle17",
        Body::LayerGroup(_) => "LayerGroup17",
        Body::GuidePoint(_) => "GuidePoint17",
        Body::GuideLine(_) => "GuideLine17",
        Body::Scene(_) => "Scene17",
        Body::Style(_) => "Style17",
        Body::Watermark(_) => "Watermark17",
        Body::BackgroundImage(_) => "BackgroundImage17",
        Body::SchemaZip(_) => "SchemaZip",
    }
}

fn le_f64(b: &[u8], at: usize) -> f64 {
    b.get(at..)
        .and_then(|s| s.first_chunk())
        .map_or(0.0, |c| f64::from_le_bytes(*c))
}

fn le_u32(b: &[u8], at: usize) -> u32 {
    b.get(at..)
        .and_then(|s| s.first_chunk())
        .map_or(0, |c| u32::from_le_bytes(*c))
}

impl Stream<'_> {
    fn put(&mut self, name: &str, value: LeafValue) {
        let Walk::Emit { sink, .. } = &mut self.walk else {
            return;
        };
        let path = if name.is_empty() {
            self.path.clone()
        } else {
            format!("{}.{name}", self.path)
        };
        sink(Leaf {
            path,
            owner: self.owner,
            value,
        });
    }
    fn int(&mut self, name: &str, v: impl Into<i128>) {
        self.put(name, LeafValue::Int(v.into()));
    }
    fn float(&mut self, name: &str, v: f64) {
        self.put(name, LeafValue::Float(v));
    }
    /// A fixed array of floats, one leaf each, `name[i]`.
    fn floats(&mut self, name: &str, v: &[f64]) {
        for (i, x) in v.iter().enumerate() {
            self.float(&format!("{name}[{i}]"), *x);
        }
    }
    /// A list of points: coordinate `j` of every point is `name[j]`, the
    /// points told apart by order.
    fn points<const N: usize>(&mut self, name: &str, v: &[[f64; N]]) {
        for p in v {
            self.floats(name, p);
        }
    }
    /// Bytes that are separate values: one leaf each, `name[i]`.
    fn bytes(&mut self, name: &str, v: &[u8]) {
        for (i, x) in v.iter().enumerate() {
            self.int(&format!("{name}[{i}]"), *x);
        }
    }
    fn blob(&mut self, name: &str, v: &Blob) {
        self.put(name, bytes_value(&v.0));
    }
    fn guid(&mut self, name: &str, v: &[u8; 16]) {
        self.put(name, LeafValue::Str(hex(v)));
    }
    fn text(&mut self, name: &str, v: &S16) {
        self.put(name, LeafValue::Str(v.text()));
    }
    fn within(&mut self, name: &str, f: impl FnOnce(&mut Self)) {
        let n = self.path.len();
        self.path.push('.');
        self.path.push_str(name);
        f(self);
        self.path.truncate(n);
    }
    fn ptr(&mut self, name: &str, p: &Ptr) {
        self.ptrs(name, std::slice::from_ref(p));
    }
    fn ptrs(&mut self, name: &str, v: &[Ptr]) {
        match &mut self.walk {
            Walk::Identify(g) => {
                let field = mix(&[hash(self.path.as_bytes()), hash(name.as_bytes())]);
                // The definition's own layers, all named as the default
                // one: told apart by the definition that holds them.
                let own_layers = self.path == "Def17.space" && name == "layers";
                let mut placements = 0u32;
                for (k, p) in v.iter().enumerate() {
                    let slot = match p {
                        Ptr::Null => continue,
                        Ptr::Ref(slot) => *slot,
                        Ptr::New(o) => {
                            g.add(o, own_layers);
                            o.id
                        }
                    };
                    let at = match g.loose.get(&slot) {
                        Some(l) if l.placement => {
                            let at = placements;
                            placements = placements.saturating_add(1);
                            at
                        }
                        _ => u32::try_from(k).unwrap_or(u32::MAX),
                    };
                    g.hold(slot, self.holder, field, at);
                }
            }
            Walk::Emit { ident, .. } => {
                let ids = v
                    .iter()
                    .map(|p| match p {
                        Ptr::Null => 0,
                        // A reference names an object the file holds (the
                        // grammar refuses one that does not).
                        Ptr::Ref(slot) => ident.get(slot).copied().unwrap_or(u32::MAX),
                        Ptr::New(o) => ident.get(&o.id).copied().unwrap_or(u32::MAX),
                    })
                    .collect();
                self.put(name, LeafValue::Ids(ids));
            }
        }
        for p in v {
            if let Ptr::New(o) = p {
                self.object(o);
            }
        }
    }

    fn object(&mut self, o: &Obj) {
        let id = match &self.walk {
            Walk::Emit { ident, .. } => ident.get(&o.id).copied(),
            Walk::Identify(_) => None,
        };
        let path = std::mem::replace(&mut self.path, struct_name(&o.body).to_string());
        let owner = std::mem::replace(&mut self.owner, id);
        let holder = std::mem::replace(&mut self.holder, o.id);
        self.body(&o.body);
        self.path = path;
        self.owner = owner;
        self.holder = holder;
    }

    fn pre(&mut self, name: &str, v: &Pre) {
        let Pre { attrs, pid } = v;
        self.within(name, |s| {
            s.ptr("attrs", attrs);
            s.put("pid", LeafValue::Ids(vec![*pid]));
        });
    }
    fn drawbase(&mut self, v: &Drawbase) {
        let Drawbase {
            material,
            hidden,
            casts_shadows,
            receives_shadows,
            soft,
            smooth,
            locked,
            layer,
        } = v;
        self.within("drawbase", |s| {
            s.ptr("material", material);
            s.int("hidden", *hidden);
            s.int("casts_shadows", *casts_shadows);
            s.int("receives_shadows", *receives_shadows);
            s.int("soft", *soft);
            s.int("smooth", *smooth);
            s.int("locked", *locked);
            s.ptr("layer", layer);
        });
    }
    fn dib(&mut self, v: &Dib) {
        let Dib {
            subtype,
            data,
            quality,
        } = v;
        self.int("subtype", *subtype);
        self.blob("data", data);
        self.int("quality", *quality);
    }
    fn attr_value(&mut self, name: &str, v: &AttrVal) {
        match v {
            AttrVal::Nil => self.int(&format!("{name}.nil"), 0),
            AttrVal::I32(x) => self.int(&format!("{name}.i32"), *x),
            AttrVal::F32(x) => self.float(&format!("{name}.f32"), *x as f64),
            AttrVal::F64(x) => self.float(&format!("{name}.f64"), *x),
            AttrVal::Bool(x) => self.int(&format!("{name}.bool"), *x),
            AttrVal::Time(x) => self.int(&format!("{name}.time"), *x),
            AttrVal::Str(x) => self.text(&format!("{name}.str"), x),
            AttrVal::Array(items) => {
                self.int(&format!("{name}.array"), items.len() as i128);
                for x in items {
                    self.attr_value(&format!("{name}.array[]"), x);
                }
            }
            AttrVal::Raw8(x) => self.bytes(&format!("{name}.raw8"), x),
            AttrVal::Vec3(x) => self.floats(&format!("{name}.vec3"), x),
            AttrVal::Dir3(x) => self.floats(&format!("{name}.dir3"), x),
            AttrVal::Xform(x) => self.floats(&format!("{name}.xform"), x),
        }
    }
    fn entries(&mut self, name: &str, v: &[Entry]) {
        for Entry { key, value } in v {
            self.attr_value(&format!("{name}[{}]", key.text()), value);
        }
    }
    fn camera(&mut self, v: &Camera17) {
        let Camera17 {
            body,
            one,
            description,
            tail,
        } = v;
        // The body: eye, target, up, two undecoded f64, the perspective
        // byte, the field of view, the parallel height, three f64 and the
        // aspect ratio. The tail: the image width, the two-point byte, the
        // 2D zoom and pan (`Camera::from_2017`).
        self.within("body", |s| {
            let b = body;
            s.floats("eye", &[le_f64(b, 0), le_f64(b, 8), le_f64(b, 16)]);
            s.floats("target", &[le_f64(b, 24), le_f64(b, 32), le_f64(b, 40)]);
            s.floats("up", &[le_f64(b, 48), le_f64(b, 56), le_f64(b, 64)]);
            s.floats("undecoded", &[le_f64(b, 72), le_f64(b, 80)]);
            s.int("perspective", b[88]);
            s.float("fov", le_f64(b, 89));
            s.float("height", le_f64(b, 97));
            s.floats("b105", &[le_f64(b, 105), le_f64(b, 113), le_f64(b, 121)]);
            s.float("aspect", le_f64(b, 129));
        });
        self.int("one", *one);
        self.text("description", description);
        self.within("tail", |s| {
            let b = tail;
            s.float("image_width", le_f64(b, 0));
            s.int("two_point", b[8]);
            s.float("scale_2d", le_f64(b, 9));
            s.floats("offset_2d", &[le_f64(b, 17), le_f64(b, 25)]);
        });
    }
    fn texture(&mut self, v: &Texture17) {
        let Texture17 {
            attrs,
            b,
            image,
            embedded,
            size_in,
            file_name,
            avg_color,
            c,
        } = v;
        self.within("texture", |s| {
            s.ptr("attrs", attrs);
            s.int("b", *b);
            s.ptr("image", image);
            s.int("embedded?", embedded.is_some() as u8);
            if let Some(d) = embedded {
                s.within("embedded", |s| s.dib(d));
            }
            s.floats("size_in", size_in);
            s.text("file_name", file_name);
            s.bytes("avg_color", avg_color);
            s.int("c", *c);
        });
    }
    fn space(&mut self, v: &Space) {
        let Space {
            pre,
            drawbase,
            materials_pre,
            materials,
            current_material,
            layers_pre,
            layers,
            active_layer,
            groups,
            definitions,
            entities,
            relationships,
            active_section,
        } = v;
        self.within("space", |s| {
            s.pre("pre", pre);
            s.drawbase(drawbase);
            s.pre("materials_pre", materials_pre);
            s.ptrs("materials", materials);
            s.ptr("current_material", current_material);
            s.pre("layers_pre", layers_pre);
            s.ptrs("layers", layers);
            s.ptr("active_layer", active_layer);
            s.bytes("groups.0", &groups.0);
            s.text("groups.1", &groups.1);
            s.ptrs("groups.2", &groups.2);
            s.bytes("groups.3", &groups.3);
            s.ptrs("definitions", definitions);
            s.ptrs("entities", entities);
            s.ptrs("relationships", relationships);
            s.ptr("active_section", active_section);
        });
    }
    fn anchor(&mut self, name: &str, v: &Anchor17) {
        let Anchor17 {
            kind,
            four,
            point,
            entity,
            second,
            path,
            second_path,
        } = v;
        self.within(name, |s| {
            s.int("kind", *kind);
            s.int("four", *four);
            s.floats("point", point);
            s.ptr("entity", entity);
            s.ptr("second", second);
            s.ptrs("path", path);
            s.ptrs("second_path", second_path);
        });
    }
    fn shadow(&mut self, v: &Shadow17) {
        let Shadow17 {
            pre,
            time,
            a,
            city,
            country,
            longitude,
            latitude,
            tz_offset,
            north,
            tail,
        } = v;
        self.within("shadow", |s| {
            s.pre("pre", pre);
            s.int("time", *time);
            s.int("a", *a);
            s.text("city", city);
            s.text("country", country);
            s.float("longitude", *longitude);
            s.float("latitude", *latitude);
            s.float("tz_offset", *tz_offset);
            s.floats("north", north);
            // u8, on faces, on ground, from edges, u32 light, u32 dark,
            // use sun, u8 (§10.9).
            s.within("tail", |s| {
                s.bytes("b", &tail[..4]);
                s.int("light", le_u32(tail, 4));
                s.int("dark", le_u32(tail, 8));
                s.int("use_sun", tail[12]);
                s.int("b13", tail[13]);
            });
        });
    }
    fn axes(&mut self, v: &Axes17) {
        let Axes17 {
            pre,
            drawbase,
            origin,
            x,
            y,
            z,
            shown,
        } = v;
        self.within("axes", |s| {
            s.pre("pre", pre);
            s.drawbase(drawbase);
            s.floats("origin", origin);
            s.floats("x", x);
            s.floats("y", y);
            s.floats("z", z);
            s.int("shown", *shown);
        });
    }
    fn rendering(&mut self, v: &Rendering17) {
        let Rendering17 { pre, fields } = v;
        let (named, display) = (self.named_rendering, self.display);
        let fog = self.fog_in_place;
        self.within("rendering", |s| {
            s.pre("pre", pre);
            let b = &fields.0;
            if !named || b.len() < RENDERING_LEN {
                // From release 6 on the block holds the fog's two lengths at
                // their 2017 offsets: they are one f64 each, not eight bytes.
                if fog && b.len() >= 109 {
                    for (i, x) in b.iter().enumerate() {
                        match i {
                            93 => s.float("fog_start_m", le_f64(b, i)),
                            101 => s.float("fog_end_m", le_f64(b, i)),
                            94..=100 | 102..=108 => {}
                            _ => s.int(&format!("fields[{i}]"), *x),
                        }
                    }
                } else {
                    s.bytes("fields", b);
                }
                return;
            }
            // Releases after 2017 insert bytes (§14.5): a byte is named by
            // its place in the 2017 block, an inserted one by its place
            // after that block, in the order the releases added them.
            let mut place: Vec<usize> = (display.rendering_parts().iter())
                .flat_map(|&(from, to)| from..to)
                .collect();
            let known = place.iter().max().map_or(0, |last| last.saturating_add(1));
            let inserted = b.len().saturating_sub(place.len());
            place.extend(known..known.saturating_add(inserted));
            let block: std::collections::BTreeMap<usize, u8> =
                place.into_iter().zip(b.iter().copied()).collect();
            let mut covered = std::collections::BTreeSet::new();
            for f in RO_FIELDS {
                let Some(off) = f.off17 else { continue };
                let n = match f.kind {
                    RoKind::Bool => 1,
                    RoKind::U32 | RoKind::Rgba | RoKind::F32 => 4,
                    RoKind::F64 => 8,
                };
                let held = off..off.saturating_add(n);
                let v: Option<Vec<u8>> = held.clone().map(|at| block.get(&at).copied()).collect();
                let Some(v) = v else { continue };
                covered.extend(held);
                let value = match f.kind {
                    RoKind::Bool => match v.first() {
                        Some(&x) => LeafValue::Int(x as i128),
                        None => continue,
                    },
                    RoKind::U32 | RoKind::Rgba => LeafValue::Int(le_u32(&v, 0) as i128),
                    RoKind::F32 => match v.first_chunk() {
                        Some(x) => LeafValue::Float(f32::from_le_bytes(*x) as f64),
                        None => continue,
                    },
                    RoKind::F64 => LeafValue::Float(le_f64(&v, 0)),
                };
                s.put(f.name, value);
            }
            for (i, x) in &block {
                if !covered.contains(i) {
                    s.int(&format!("fields[{i}]"), *x);
                }
            }
        });
    }
    fn style_item(&mut self, v: &StyleItem) {
        let StyleItem {
            id,
            values,
            strokes,
        } = v;
        self.within(&format!("items[{id}]"), |s| {
            for x in values {
                match x {
                    StyleVal::U8(x) => s.int("u8", *x),
                    StyleVal::U32(x) => s.int("u32", *x),
                    StyleVal::Rgba(x) => s.int("rgba", u32::from_le_bytes(*x)),
                    StyleVal::F32(x) => s.float("f32", f32::from_le_bytes(*x) as f64),
                    StyleVal::F64(x) => s.float("f64", *x),
                    StyleVal::Ptr(p) => s.ptr("ptr", p),
                }
            }
            s.int("strokes?", strokes.is_some() as u8);
            if let Some(st) = strokes {
                let Strokes17 {
                    numbers,
                    a,
                    b,
                    c,
                    variants,
                    lengths,
                    images,
                } = &**st;
                s.within("strokes", |s| {
                    s.floats("numbers", numbers);
                    s.int("a", *a);
                    s.int("b", *b);
                    s.int("c", *c);
                    s.int("variants", *variants);
                    for l in lengths {
                        s.int("lengths", *l);
                    }
                    s.ptrs("images", images);
                });
            }
        });
    }

    fn body(&mut self, b: &Body) {
        match b {
            Body::VersionMap(entries) => {
                for (name, schema) in entries {
                    self.int(&format!("entries[{}]", name.text()), *schema);
                }
            }
            Body::Dib(v) => self.dib(v),
            Body::Camera(v) => self.camera(v),
            Body::Thumbnail(v) => {
                let Thumbnail { pre, camera, image } = v;
                self.pre("pre", pre);
                self.ptr("camera", camera);
                self.ptr("image", image);
            }
            Body::AttrContainer(v) => {
                let AttrContainer { pre, dictionaries } = v;
                self.pre("pre", pre);
                self.ptrs("dictionaries", dictionaries);
            }
            Body::AttrNamed(v) => {
                let AttrNamed {
                    pre,
                    four,
                    name,
                    entries,
                    tail,
                } = v;
                self.pre("pre", pre);
                self.bytes("four", four);
                self.text("name", name);
                self.entries("entries", entries);
                self.int("tail", *tail);
            }
            Body::Material(v) => {
                let Material17 {
                    pre,
                    name,
                    texture,
                    solid_b,
                    rgba,
                    empty,
                    kind,
                    colorize,
                    opacity,
                    use_opacity,
                } = &**v;
                self.pre("pre", pre);
                self.text("name", name);
                self.int("texture?", texture.is_some() as u8);
                if let Some(t) = texture {
                    self.texture(t);
                }
                self.int("solid_b", *solid_b);
                self.bytes("rgba", rgba);
                self.text("empty", empty);
                self.int("kind", *kind);
                self.int("colorize", *colorize);
                self.float("opacity", *opacity);
                self.int("use_opacity", *use_opacity);
            }
            Body::Layer(v) => {
                let Layer17 {
                    pre,
                    name,
                    hidden,
                    zero,
                    pid2,
                    internal,
                    two,
                    rgba,
                    empty,
                    kind,
                    colorize,
                    opacity,
                    use_opacity,
                    tail,
                    style,
                } = &**v;
                self.pre("pre", pre);
                self.text("name", name);
                self.int("hidden", *hidden);
                self.int("zero", *zero);
                self.put("pid2", LeafValue::Ids(vec![*pid2]));
                self.text("internal", internal);
                self.bytes("two", two);
                self.bytes("rgba", rgba);
                self.text("empty", empty);
                self.int("kind", *kind);
                self.int("colorize", *colorize);
                self.float("opacity", *opacity);
                self.int("use_opacity", *use_opacity);
                self.int("tail", *tail);
                self.ptr("style", style);
            }
            Body::Def(v) => {
                let Def17 {
                    space,
                    guid,
                    name,
                    description,
                    source,
                    timestamp,
                    mid,
                    thumbnail,
                } = &**v;
                self.space(space);
                self.guid("guid", guid);
                self.text("name", name);
                self.text("description", description);
                self.text("source", source);
                self.int("timestamp", *timestamp);
                self.bytes("mid", mid);
                self.ptr("thumbnail", thumbnail);
            }
            Body::Vertex(v) => {
                let Vertex17 { pre, p } = v;
                self.pre("pre", pre);
                self.floats("p", p);
            }
            Body::Edge(v) => {
                let Edge17 {
                    pre,
                    drawbase,
                    v0,
                    v1,
                    curve,
                } = &**v;
                self.pre("pre", pre);
                self.drawbase(drawbase);
                self.ptr("v0", v0);
                self.ptr("v1", v1);
                self.ptr("curve", curve);
            }
            Body::EdgeUse(v) => {
                let EdgeUse17 {
                    pre,
                    edge,
                    dir,
                    parent,
                } = v;
                self.pre("pre", pre);
                self.ptr("edge", edge);
                self.int("dir", *dir);
                self.ptr("parent", parent);
            }
            Body::Loop(v) => {
                let Loop17 { pre, c, uses } = v;
                self.pre("pre", pre);
                self.bytes("c", c);
                self.ptrs("uses", uses);
            }
            Body::Face(v) => {
                let Face17 {
                    pre,
                    drawbase,
                    plane,
                    loops,
                    back_material,
                } = &**v;
                self.pre("pre", pre);
                self.drawbase(drawbase);
                self.floats("plane", plane);
                self.ptrs("loops", loops);
                self.ptr("back_material", back_material);
            }
            Body::ArcCurve(v) => {
                let ArcCurve17 {
                    pre,
                    ends,
                    head,
                    params,
                } = &**v;
                self.pre("pre", pre);
                self.ptrs("ends", ends);
                self.bytes("head", head);
                self.floats("params", params);
            }
            Body::Curve(v) => {
                let Curve17 {
                    pre,
                    ends,
                    b,
                    members,
                } = v;
                self.pre("pre", pre);
                self.ptrs("ends", ends);
                self.int("b", *b);
                self.int("members", *members);
            }
            Body::Instance(v) => {
                let Instance17 {
                    class,
                    pre,
                    drawbase,
                    definition,
                    transform,
                    name,
                    guid,
                } = &**v;
                let class = match class {
                    InstanceClass::Component => 0u8,
                    InstanceClass::Group => 1,
                    InstanceClass::Image => 2,
                };
                self.int("class", class);
                self.pre("pre", pre);
                self.drawbase(drawbase);
                self.ptr("definition", definition);
                self.floats("transform", transform);
                self.text("name", name);
                self.guid("guid", guid);
            }
            Body::Relationship(v) => {
                let Relationship17 { pre, a, b } = v;
                self.pre("pre", pre);
                self.ptr("a", a);
                self.ptr("b", b);
            }
            Body::Ftc(v) => {
                let Ftc17 {
                    pre,
                    zero,
                    k,
                    front_pins,
                    back_pins,
                    flags,
                } = &**v;
                self.pre("pre", pre);
                self.int("zero", *zero);
                self.floats("k", k);
                self.points("front_pins", front_pins);
                self.points("back_pins", back_pins);
                self.int("flags[0]", flags[0]);
                self.int("flags[1]", flags[1]);
            }
            Body::Font(v) => {
                let Font17 { pre, name, tail } = v;
                self.pre("pre", pre);
                self.text("name", name);
                // bold u8, italic u8, size u32, u8, f64 (§10.1).
                self.within("tail", |s| {
                    s.int("bold", tail[0]);
                    s.int("italic", tail[1]);
                    s.int("size", le_u32(tail, 2));
                    s.int("b6", tail[6]);
                    s.float("height", le_f64(tail, 7));
                });
            }
            Body::Dimension(v) => {
                let Dimension17 {
                    pre,
                    drawbase,
                    text,
                    font,
                    aligned,
                    arrow,
                    start,
                    end,
                    normal,
                    x_axis,
                    u,
                    offset,
                    zero,
                    text_position,
                } = &**v;
                self.pre("pre", pre);
                self.drawbase(drawbase);
                self.text("text", text);
                self.ptr("font", font);
                self.int("aligned", *aligned);
                self.int("arrow", *arrow);
                self.anchor("start", start);
                self.anchor("end", end);
                self.floats("normal", normal);
                self.floats("x_axis", x_axis);
                self.int("u", *u);
                self.float("offset", *offset);
                self.float("zero", *zero);
                self.int("text_position", *text_position);
            }
            Body::RadialDimension(v) => {
                let RadialDimension17 {
                    pre,
                    drawbase,
                    text,
                    font,
                    aligned,
                    arrow,
                    edge,
                    leader,
                    diameter,
                    arc,
                } = &**v;
                self.pre("pre", pre);
                self.drawbase(drawbase);
                self.text("text", text);
                self.ptr("font", font);
                self.int("aligned", *aligned);
                self.int("arrow", *arrow);
                self.ptr("edge", edge);
                self.floats("leader", leader);
                self.int("diameter", *diameter);
                self.int("arc?", arc.is_some() as u8);
                if let Some(a) = arc {
                    self.floats("arc", a);
                }
            }
            Body::Polyline(v) => {
                let Polyline17 {
                    pre,
                    drawbase,
                    points,
                } = &**v;
                self.pre("pre", pre);
                self.drawbase(drawbase);
                self.points("points", points);
            }
            Body::Text(v) => {
                let Text17 {
                    pre,
                    drawbase,
                    font,
                    screen,
                    anchor,
                    leader_offset,
                    view_direction,
                    leader,
                    one,
                    a,
                    b,
                    arrow,
                    leader_shown,
                    content,
                    tail,
                } = &**v;
                self.pre("pre", pre);
                self.drawbase(drawbase);
                self.ptr("font", font);
                self.floats("screen", screen);
                self.anchor("anchor", anchor);
                self.floats("leader_offset", leader_offset);
                self.floats("view_direction", view_direction);
                self.int("leader", *leader);
                self.int("one", *one);
                self.int("a", *a);
                self.int("b", *b);
                self.int("arrow", *arrow);
                self.int("leader_shown", *leader_shown);
                self.text("content", content);
                self.bytes("tail", tail);
            }
            Body::SectionPlane(v) => {
                let SectionPlane17 {
                    pre,
                    drawbase,
                    plane,
                    names,
                } = &**v;
                self.pre("pre", pre);
                self.drawbase(drawbase);
                self.floats("plane", plane);
                self.text("names[0]", &names[0]);
                self.text("names[1]", &names[1]);
            }
            Body::LineStyle(v) => {
                let LineStyle17 {
                    pre,
                    zero,
                    pid2,
                    name,
                    pattern,
                    scales,
                } = &**v;
                self.pre("pre", pre);
                self.int("zero", *zero);
                self.put("pid2", LeafValue::Ids(vec![*pid2]));
                self.text("name", name);
                self.text("pattern", pattern);
                self.floats("scales", scales);
            }
            Body::LayerGroup(v) => {
                let LayerGroup17 {
                    pre,
                    name,
                    children,
                    layers,
                    hidden,
                } = &**v;
                self.pre("pre", pre);
                self.text("name", name);
                self.ptrs("children", children);
                self.ptrs("layers", layers);
                self.int("hidden", *hidden);
            }
            Body::GuidePoint(v) => {
                let GuidePoint17 {
                    pre,
                    drawbase,
                    point,
                    anchor,
                    b,
                } = &**v;
                self.pre("pre", pre);
                self.drawbase(drawbase);
                self.floats("point", point);
                self.floats("anchor", anchor);
                self.int("b", *b);
            }
            Body::GuideLine(v) => {
                let GuideLine17 {
                    pre,
                    drawbase,
                    params,
                    tail,
                } = &**v;
                self.pre("pre", pre);
                self.drawbase(drawbase);
                self.floats("params", params);
                self.bytes("tail", tail);
            }
            Body::Scene(v) => {
                let Scene17 {
                    pre,
                    name,
                    description,
                    flags,
                    camera,
                    rendering,
                    style,
                    shadow,
                    axes,
                    hidden_entities,
                    hidden_layers,
                    section_planes,
                    one,
                    in_animation,
                    f,
                    photo,
                    thumb_flags,
                    thumb_kind,
                    thumb,
                } = &**v;
                self.pre("pre", pre);
                self.text("name", name);
                self.text("description", description);
                self.int("flags", *flags);
                self.ptr("camera", camera);
                self.rendering(rendering);
                self.ptr("style", style);
                self.shadow(shadow);
                self.axes(axes);
                self.ptrs("hidden_entities", hidden_entities);
                self.ptrs("hidden_layers", hidden_layers);
                self.ptrs("section_planes", section_planes);
                self.int("one", *one);
                self.int("in_animation", *in_animation);
                self.floats("f", f);
                self.ptr("photo", photo);
                self.bytes("thumb_flags", thumb_flags);
                self.int("thumb_kind", *thumb_kind);
                self.blob("thumb", thumb);
            }
            Body::Style(v) => {
                let Style17 {
                    pre,
                    guid,
                    empty,
                    three,
                    name,
                    description,
                    items,
                } = &**v;
                self.pre("pre", pre);
                self.guid("guid", guid);
                self.text("empty", empty);
                self.int("three", *three);
                self.text("name", name);
                self.text("description", description);
                for item in items {
                    self.style_item(item);
                }
            }
            Body::Watermark(v) => {
                let Watermark17 {
                    pre,
                    zero,
                    path,
                    time,
                    position,
                    tiled,
                    stretched,
                    keep_aspect,
                    background,
                    mask,
                    blend,
                    scale,
                    name,
                    image,
                } = &**v;
                self.pre("pre", pre);
                self.int("zero", *zero);
                self.text("path", path);
                self.int("time", *time);
                self.int("position", *position);
                self.int("tiled", *tiled);
                self.int("stretched", *stretched);
                self.int("keep_aspect", *keep_aspect);
                self.int("background", *background);
                self.int("mask", *mask);
                self.float("blend", *blend);
                self.float("scale", *scale);
                self.text("name", name);
                self.ptr("image", image);
            }
            Body::BackgroundImage(v) => {
                let BackgroundImage17 {
                    pre,
                    path,
                    zero,
                    image,
                    width,
                    height,
                    zero2,
                    time,
                    one,
                    scale,
                    points,
                    tail,
                } = &**v;
                self.pre("pre", pre);
                self.text("path", path);
                self.int("zero", *zero);
                self.ptr("image", image);
                self.int("width", *width);
                self.int("height", *height);
                self.int("zero2", *zero2);
                self.int("time", *time);
                self.int("one", *one);
                self.float("scale", *scale);
                self.points("points", points);
                self.bytes("tail", tail);
            }
            Body::SchemaZip(v) => {
                let SchemaZip { path, name, data } = v;
                self.text("path", path);
                self.text("name", name);
                self.blob("data", data);
            }
        }
    }

    fn option_sets(&mut self, v: &[OptionSet]) {
        for OptionSet { name, entries } in v {
            // A set with no entries has a leaf, so that its removal shows.
            if entries.is_empty() {
                self.int(&format!("option_sets[{}]", name.text()), 0);
            }
            self.entries(&format!("option_sets[{}].entries", name.text()), entries);
        }
    }

    fn file(&mut self, f: &File17) {
        // `release` and `classes` follow from the version string and the
        // version map; `high_bytes` and `high_first` describe the bytes of
        // the strings, which are leaves themselves.
        let File17 {
            release: _,
            doc_type,
            version,
            guid,
            doc_name,
            seed,
            eight_bit,
            high_bytes: _,
            high_first: _,
            declared,
            classes: _,
            version_map,
            root,
            thumbnail,
            b15,
            options_name,
            options_version,
            option_sets,
            properties,
            preview,
            camera,
            rendering,
            rendering_tail,
            space,
            shadow,
            scenes_pre,
            scenes,
            selected_scene,
            axes,
            z70,
            dimension_font,
            dimension_defaults,
            text_font,
            text_defaults,
            screen_font,
            fonts_pre,
            fonts,
            view_photo,
            styles_pre,
            styles,
            line_styles_pre,
            line_styles,
            active_style,
            current_style,
            style_changed,
            watermarks,
            zero,
            anti_aliased_textures,
            schemas,
            tail_count,
            slack,
        } = f;
        self.text("doc_type", doc_type);
        self.text("version", version);
        self.guid("guid", guid);
        self.text("doc_name", doc_name);
        self.int("seed", *seed);
        self.int("eight_bit", *eight_bit as u8);
        for (class, schema) in declared {
            self.int(&format!("declared[{class}]"), *schema);
        }
        self.ptr("version_map", version_map);
        for (i, w) in root.iter().enumerate() {
            self.int(&format!("root[{i}]"), *w);
        }
        self.ptr("thumbnail", thumbnail);
        self.bytes("b15", b15);
        self.text("options_name", options_name);
        self.int("options_version", *options_version);
        self.option_sets(option_sets);
        self.ptr("properties", properties);
        self.ptr("preview", preview);
        self.ptr("camera", camera);
        self.rendering(rendering);
        self.bytes("rendering_tail", rendering_tail);
        self.space(space);
        self.shadow(shadow);
        self.pre("scenes_pre", scenes_pre);
        self.ptrs("scenes", scenes);
        self.ptr("selected_scene", selected_scene);
        self.axes(axes);
        self.bytes("z70", z70);
        self.ptr("dimension_font", dimension_font);
        self.bytes("dimension_defaults", dimension_defaults);
        self.ptr("text_font", text_font);
        self.bytes("text_defaults", text_defaults);
        self.ptr("screen_font", screen_font);
        self.bytes("fonts_pre", fonts_pre);
        self.ptrs("fonts", fonts);
        self.ptr("view_photo", view_photo);
        self.pre("styles_pre", styles_pre);
        self.ptrs("styles", styles);
        self.pre("line_styles_pre", line_styles_pre);
        self.ptrs("line_styles", line_styles);
        self.ptr("active_style", active_style);
        self.ptr("current_style", current_style);
        self.int("style_changed", *style_changed);
        self.ptrs("watermarks", watermarks);
        self.int("zero", *zero);
        self.int("anti_aliased_textures", *anti_aliased_textures);
        self.ptrs("schemas", schemas);
        self.int("tail_count", *tail_count);
        self.put("slack", bytes_value(slack));
    }
}

// ---------------------------------------------------------------- archive

/// Where the archive walks put their leaves.
trait Sink {
    fn push(&mut self, leaf: Leaf);
}

impl Sink for Vec<Leaf> {
    fn push(&mut self, leaf: Leaf) {
        Vec::push(self, leaf);
    }
}

impl<F: FnMut(Leaf) + ?Sized> Sink for &mut F {
    fn push(&mut self, leaf: Leaf) {
        self(leaf);
    }
}

fn archive_leaves(bytes: &[u8], sink: &mut dyn FnMut(Leaf)) -> Result<(), Error> {
    let doc = crate::ArchiveDocument::open(bytes)?;
    sink(Leaf {
        path: "header/version".to_string(),
        owner: None,
        value: LeafValue::Str(doc.version().to_string()),
    });
    let names: Vec<String> = doc.entry_names().into_iter().map(String::from).collect();
    // Every top-level record: the reader takes the first and does not
    // refuse a file for the others, so neither does the census.
    let dat = doc
        .entry("model.dat")
        .ok_or_else(|| Error::damaged("2026 container without model.dat".into()))?;
    let trees = Record::parse_model_dat_all(dat)?;
    let mut folders = HashMap::new();
    for tree in &trees {
        for (folder, id) in folder_owners(tree) {
            folders.entry(folder).or_insert(id);
        }
    }
    // A reference to a binary entry is read as the entry's content: the
    // entry's name is free as long as every reference finds the same bytes
    // (design "After the diagnosis", entry names). A reference that names
    // nothing stays the string.
    let entries: HashMap<&str, String> = names
        .iter()
        .filter(|n| !n.ends_with(".dat") && !n.ends_with(".xml"))
        .map(|n| {
            let data = doc.entry(n).unwrap_or_default();
            let to = format!("@entry {} {:x}", data.len(), hash(data));
            (n.as_str(), to)
        })
        .collect();
    for name in &names {
        // A record names an entry by its whole name; an XML image by `path`,
        // relative to the document's folder. `file_name` and the other
        // names a getter returns are not references and stay as written: so
        // does the `path` of a physically based material's slot, a hatch
        // pattern and an environment, which leaves the image of a material's
        // plain texture and those of a style.
        let folder = name.rsplit_once('/').map_or("", |x| x.0);
        let is_xml = name.ends_with(".xml");
        let entries = &entries;
        let mut resolve = |mut l: Leaf| {
            if let LeafValue::Str(s) = &l.value {
                let to = if !is_xml {
                    entries.get(s.as_str())
                } else if l.path.ends_with("@path")
                    && (folder.starts_with("styles/") || l.path.contains("/images/image"))
                {
                    let file = s.strip_prefix("./").unwrap_or(s);
                    entries.get(format!("{folder}/{file}").as_str())
                } else {
                    None
                };
                if let Some(to) = to {
                    l.value = LeafValue::Str(to.clone());
                }
            }
            sink(l);
        };
        let mut sink: &mut dyn FnMut(Leaf) = &mut resolve;
        if name == "model.dat" {
            for tree in &trees {
                let mut sets = OptionSets::default();
                records(&mut sink, &mut name.clone(), tree, None, 0, &mut sets);
            }
            continue;
        }
        let data = doc.entry(name).unwrap_or_default();
        // An entry in the folder of a material or a hatch pattern is named
        // with `*` for the folder and owned by the material or pattern
        // (X5), so that a renamed folder pairs its documents by owner; the
        // folder's name is the record's own leaf.
        let (mut path, owner) = match folder_of(name, &folders) {
            Some((path, id)) => (path, Some(id)),
            None => (name.clone(), None),
        };
        let mut any = false;
        let mut owned = |mut l: Leaf| {
            any = true;
            if owner.is_some() {
                l.owner = owner;
            }
            sink(l);
        };
        let mut owned: &mut dyn FnMut(Leaf) = &mut owned;
        if name.ends_with(".dat") {
            dat_records(&mut owned, &mut path, data, 0);
        } else if name.ends_with(".xml") {
            xml(
                &mut owned,
                &mut path,
                &String::from_utf8_lossy(data),
                &[],
                "",
                0,
            );
        }
        // Another entry, and one that holds nothing its name promises.
        if !any {
            sink(Leaf {
                path,
                owner,
                value: bytes_value(data),
            });
        }
    }
    Ok(())
}

/// The archive folders that belong to one owner (X5): `materials/<f>/` of
/// each material, by its folder record (`0x32cc`, §16.6), and
/// `hatchpatterns/<f>/` of each hatch pattern (`0x7d0a`, §16.17), whose
/// folder is not recorded: the reader looks under the pattern's name and
/// beside its preview, `<f>_1/` (`archive_read_features.rs`), and so does
/// this. Each to the owner's persistent id.
fn folder_owners(tree: &Record) -> HashMap<String, u32> {
    let mut out = HashMap::new();
    // Records the walk parsed itself are owned; the tree's are borrowed, so
    // that no level is copied.
    let mut stack: Vec<(Cow<Record>, usize)> = vec![(Cow::Borrowed(tree), 0)];
    while let Some((r, depth)) = stack.pop() {
        let r: Cow<Record> = match &r.body {
            RBody::Leaf(b) if READ_AS_RECORDS.contains(&r.tag) && depth <= MAX_DEPTH => {
                match descend(r.tag, b) {
                    Some(d) => Cow::Owned(d),
                    None => continue,
                }
            }
            _ => r,
        };
        let text = |tag: u16| match r.get(tag).map(|k| &k.body) {
            Some(RBody::Leaf(b)) if !b.is_empty() => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        };
        if let Some(id) = own_id(&r).filter(|&id| id != 0) {
            if r.tag == 0x32C8 {
                if let Some(f) = text(0x32CC) {
                    out.insert(format!("materials/{f}/"), id);
                }
            } else if r.tag == 0x7D0A {
                for name in [text(0x7D15), text(0x7D0B)].into_iter().flatten() {
                    out.entry(format!("hatchpatterns/{name}/")).or_insert(id);
                }
                let preview = r.get(0x7D10).and_then(|t| match &t.body {
                    RBody::Leaf(b) => descend(0x7D10, b),
                    RBody::Kids(_) => Some(t.clone()),
                });
                let path = preview.and_then(|t| match t.get(0x2134).map(|k| &k.body) {
                    Some(RBody::Leaf(b)) => Some(String::from_utf8_lossy(b).into_owned()),
                    _ => None,
                });
                if let Some(dir) = path
                    .as_deref()
                    .and_then(|p| p.rsplit_once('/'))
                    .map(|x| x.0)
                {
                    out.insert(format!("{dir}/"), id);
                    if let Some(def) = dir.strip_suffix("_1") {
                        out.entry(format!("{def}/")).or_insert(id);
                    }
                }
            }
        }
        match r {
            Cow::Borrowed(Record {
                body: RBody::Kids(kids),
                ..
            }) => stack.extend(
                kids.iter()
                    .map(|k| (Cow::Borrowed(k), depth.saturating_add(1))),
            ),
            Cow::Owned(Record {
                body: RBody::Kids(kids),
                ..
            }) => stack.extend(
                kids.into_iter()
                    .map(|k| (Cow::Owned(k), depth.saturating_add(1))),
            ),
            _ => {}
        }
    }
    out
}

/// How deep the walks descend into records, as the record tree does
/// ([`Record::parse`]): past it a payload is one leaf, so that nesting in a
/// hostile file costs neither stack nor a copy of the payload per level.
const MAX_DEPTH: usize = 64;

/// An entry in an owner's folder: its path with `*` for the folder, and the
/// owner.
fn folder_of(name: &str, folders: &HashMap<String, u32>) -> Option<(String, u32)> {
    let (top, rest) = name.split_once('/')?;
    let (folder, rest) = rest.split_once('/')?;
    let id = *folders.get(&format!("{top}/{folder}/"))?;
    Some((format!("{top}/*/{rest}"), id))
}

/// Tags whose payload the readers parse as records though the record tree
/// keeps it a leaf ([`crate::archive_tree::CONTAINERS`] predates them):
/// every tag the writers build as a list of records outside that table,
/// each read by `archive_read`, `archive_read_features` or
/// `archive_settings` with `Node::of` (X3). Matched photos `0x0201`, hatch
/// patterns `0x0211 > 0x7d00 > 0x7d01 > 0x7d0a`, the coordinate reference
/// system `0x0218 > 0x7e90`, polylines `0x1395 > 0x4844`, radial
/// dimensions `0x139a > 0x5dc0`, a photo's image `0x2904 > 0x2905 > 0x2af8
/// > 0x2afb`, a material's preview `0x32ce`, a nested dictionary block
/// `0x36b0`, layer folders `0x3e83`, the rendering options' hatch `0x7388`
/// and a hatch preview `0x7d10`.
const READ_AS_RECORDS: &[u16] = &[
    0x0201, 0x0211, 0x0218, 0x1395, 0x139A, 0x2904, 0x2905, 0x2AF8, 0x2AFB, 0x32CE, 0x36B0, 0x3E83,
    0x4844, 0x5DC0, 0x7388, 0x7D00, 0x7D01, 0x7D0A, 0x7D10, 0x7E90,
];

/// The record `tag` with `payload` read as records, where it tiles.
fn descend(tag: u16, payload: &[u8]) -> Option<Record> {
    let mut kids = Vec::new();
    let mut rest = payload;
    while !rest.is_empty() {
        let (&[t0, t1, l0, l1, l2, l3], tail) = rest.split_first_chunk::<6>()?;
        let t = u16::from_le_bytes([t0, t1]);
        let len = u32::from_le_bytes([l0, l1, l2, l3]) as usize;
        let (body, after) = tail.split_at_checked(len)?;
        kids.push(Record::parse(
            t,
            body,
            1,
            &mut Vec::new(),
            &crate::budget::Budget::unlimited(),
        ));
        rest = after;
    }
    (!payload.is_empty()).then(|| Record::kids(tag, kids))
}

/// The containers of `meta/meta.dat` (§16.27): the top record, the two
/// image records and the save history.
const META_CONTAINERS: &[u16] = &[0x0064, 0x0067, 0x0068, 0x0078, 0x00C8, 0x00C9, 0x00CA];

/// The records of a `.dat` entry other than `model.dat`: `meta/meta.dat`,
/// whose containers are its own. Bytes that do not tile as records are one
/// leaf.
fn dat_records(out: &mut dyn Sink, path: &mut String, data: &[u8], depth: usize) {
    let mut rest = data;
    while !rest.is_empty() {
        let n = path.len();
        let framed = rest
            .split_first_chunk::<6>()
            .and_then(|(&[t0, t1, l0, l1, l2, l3], tail)| {
                let len = u32::from_le_bytes([l0, l1, l2, l3]) as usize;
                Some((u16::from_le_bytes([t0, t1]), tail.split_at_checked(len)?))
            });
        let Some((tag, (payload, after))) = framed else {
            path.push_str("/rest");
            out.push(Leaf {
                path: path.clone(),
                owner: None,
                value: bytes_value(rest),
            });
            path.truncate(n);
            return;
        };
        let _ = write!(path, "/{tag:04x}");
        if META_CONTAINERS.contains(&tag) && depth < MAX_DEPTH {
            dat_records(out, path, payload, depth.saturating_add(1));
        } else {
            record_leaf(out, path, tag, payload, None);
        }
        path.truncate(n);
        rest = after;
    }
}

/// The persistent id a record holds in its entity base, directly or through
/// one of the headers that wrap one.
fn own_id(r: &Record) -> Option<u32> {
    for k in r.children() {
        match k.tag {
            0x05DC => return k.get(0x05DE).and_then(|p| p.uint()).map(low_word),
            0x07D0 | 0x4268 | 0x4A38 | 0x1964 | 0x1388 => return own_id(k),
            _ => {}
        }
    }
    None
}

/// The stand-ins of the option sets walked, by name.
#[derive(Default)]
struct OptionSets {
    stand_ins: StandIns,
}

/// The option set record (`0x61a8 > 0x61a9`): its name is `0x61ab`.
const OPTION_SET_LIST: u16 = 0x61A9;
const OPTION_SET_NAME: u16 = 0x61AB;

fn records(
    out: &mut dyn Sink,
    path: &mut String,
    r: &Record,
    owner: Option<u32>,
    depth: usize,
    sets: &mut OptionSets,
) {
    let n = path.len();
    let _ = write!(path, "/{:04x}", r.tag);
    match &r.body {
        RBody::Leaf(b) if READ_AS_RECORDS.contains(&r.tag) && depth <= MAX_DEPTH => {
            match descend(r.tag, b) {
                Some(d) => {
                    path.truncate(n);
                    return records(out, path, &d, owner, depth.saturating_add(1), sets);
                }
                None => record_leaf(out, path, r.tag, b, owner),
            }
        }
        RBody::Leaf(b) => record_leaf(out, path, r.tag, b, owner),
        RBody::Kids(kids) => {
            let owner = own_id(r).or(owner);
            for k in kids {
                // An option set is named, not placed: its leaves are owned
                // by a stand-in of its name, so that the order of the sets
                // carries nothing.
                let set = (r.tag == OPTION_SET_LIST)
                    .then(|| k.get(OPTION_SET_NAME))
                    .flatten()
                    .and_then(|name| match &name.body {
                        RBody::Leaf(b) => Some(mix(&[hash(b"option set"), hash(b)])),
                        RBody::Kids(_) => None,
                    });
                let owner = set
                    .and_then(|h| sets.stand_ins.give("option set", h).ok())
                    .or(owner);
                records(out, path, k, owner, depth.saturating_add(1), sets);
            }
        }
    }
    path.truncate(n);
}

/// How a leaf record's payload is read.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// One id, as wide as its value needs.
    Id,
    /// `<width:u8> <id>` repeated.
    IdList,
    F64,
    F32,
    Str,
    Int,
    Bytes,
}

/// The type of a leaf record by its tag: what the writers emit it as
/// (`archive_build.rs`, `archive_build_features.rs`, `archive_xml.rs`), and
/// the display settings by their table.
fn kind(tag: u16) -> Kind {
    match tag {
        // The persistent id of an entity base and every reference the
        // writers make with `Record::narrow`. `0x03e9`, the next id to
        // allocate, is a number.
        0x05DE | 0x07D1 | 0x07D2 | 0x0BB9 | 0x0BBA | 0x0BBB | 0x0DAF | 0x0FA1 | 0x1967 | 0x1969
        | 0x1394 | 0x0202 | 0x30D6 | 0x3A9A | 0x32CF | 0x3C91 | 0x4460 | 0x4A3B | 0x4A3C
        | 0x53FD | 0x55F9 | 0x57E5 | 0x57E6 | 0x59DA | 0x5DC1 | 0x5FB5 | 0x639D | 0x639E
        | 0x697A | 0x6D62 | 0x714C | 0x7156 | 0x715A | 0x791A => Kind::Id,
        0x138E | 0x7159 | 0x7151 | 0x7150 | 0x714B | 0x6B70 | 0x53FE | 0x3E84 => Kind::IdList,
        0x34BF | 0x34BE | 0x34BD | 0x1966 | 0x09C5 | 0x7534 | 0x7533 | 0x7532 | 0x7531 | 0x6598
        | 0x5BD0 | 0x5BCF | 0x55F7 | 0x55F5 | 0x520A | 0x4C2D | 0x4845 | 0x4654 | 0x4653
        | 0x4652 | 0x4651 | 0x445D | 0x426E | 0x426D | 0x426A | 0x2909 | 0x2908 | 0x271A
        | 0x2719 | 0x2716 | 0x2715 | 0x0DAD | 0x13A0 | 0x7155 | 0x7154 | 0x38A9 | 0x34C4
        | 0x34C3 | 0x6597 | 0x6596 | 0x6595 | 0x5FC3 | 0x5FC1 | 0x5DC4 | 0x5DC3 | 0x5BD3
        | 0x5BD2 | 0x55F3 | 0x55F2 | 0x501A | 0x407A | 0x4079 | 0x34CD | 0x34CC | 0x34CB
        | 0x34C9 | 0x34C5 | 0x34C1 | 0x34C0 | 0x2EED | 0x2EEB | 0x290A | 0x2907 => Kind::F64,
        0x7D14 | 0x7D0F | 0x7D0E | 0x7B13 | 0x7B12 => Kind::F32,
        0x232A | 0x2134 | 0x6B6F | 0x6B6E | 0x61AD | 0x59D9 | 0x38AD | 0x36B6 | 0x36B4 | 0x32CC
        | 0x157E | 0x7EC6 | 0x7EC3 | 0x7D84 | 0x7D83 | 0x7D15 | 0x7D13 | 0x7D0B | 0x7B0D
        | 0x7153 | 0x6F56 | 0x6F55 | 0x6787 | 0x6786 | 0x6785 | 0x6594 | 0x6593 | 0x61AB
        | 0x55F1 | 0x5015 | 0x445F | 0x445E | 0x4078 | 0x4077 | 0x3E81 | 0x3C8D | 0x2EE4
        | 0x2EE1 | 0x2AF9 | 0x232D | 0x1580 | 0x157F | 0x020A | 0x00CB | 0x0075 | 0x006F
        | 0x006D | 0x1965 | 0x006A | 0x006B | 0x006C | 0x006E => Kind::Str,
        0x2135 | 0x157D | 0x1968 | 0x0066 => Kind::Bytes,
        _ => match RO_FIELDS.iter().find(|f| f.tag == tag).map(|f| f.kind) {
            Some(RoKind::F64) => Kind::F64,
            Some(RoKind::F32) => Kind::F32,
            _ => Kind::Int,
        },
    }
}

fn uint(b: &[u8]) -> Option<u64> {
    (b.len() <= 8).then(|| {
        let mut w = [0u8; 8];
        for (to, from) in w.iter_mut().zip(b) {
            *to = *from;
        }
        u64::from_le_bytes(w)
    })
}

/// The low 32 bits of `v`, which is as far as an id goes.
fn low_word(v: u64) -> u32 {
    let [a, b, c, d, ..] = v.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

fn id_list(b: &[u8]) -> Option<Vec<u32>> {
    let mut ids = Vec::new();
    let mut rest = b;
    while let Some((&w, tail)) = rest.split_first() {
        let (id, after) = tail.split_at_checked(w as usize)?;
        ids.push(low_word(uint(id)?));
        rest = after;
    }
    Some(ids)
}

fn record_leaf(out: &mut (impl Sink + ?Sized), path: &str, tag: u16, b: &[u8], owner: Option<u32>) {
    let mut push = |path: String, value: LeafValue| out.push(Leaf { path, owner, value });
    let k = kind(tag);
    match k {
        Kind::Id => {
            if let Some(v) = uint(b) {
                let ids = if b.is_empty() {
                    vec![]
                } else {
                    vec![low_word(v)]
                };
                return push(path.to_string(), LeafValue::Ids(ids));
            }
        }
        Kind::IdList => {
            if let Some(ids) = id_list(b) {
                return push(path.to_string(), LeafValue::Ids(ids));
            }
        }
        Kind::F64 if !b.is_empty() && b.len().is_multiple_of(8) => {
            for (i, c) in b.as_chunks::<8>().0.iter().enumerate() {
                push(
                    format!("{path}[{i}]"),
                    LeafValue::Float(f64::from_le_bytes(*c)),
                );
            }
            return;
        }
        Kind::F32 if !b.is_empty() && b.len().is_multiple_of(4) => {
            for (i, c) in b.as_chunks::<4>().0.iter().enumerate() {
                let x = f32::from_le_bytes(*c);
                push(format!("{path}[{i}]"), LeafValue::Float(x as f64));
            }
            return;
        }
        Kind::Str => {
            let s = String::from_utf8_lossy(b).into_owned();
            return push(path.to_string(), LeafValue::Str(s));
        }
        _ => {}
    }
    match uint(b) {
        Some(v) if !b.is_empty() && k != Kind::Bytes => {
            push(path.to_string(), LeafValue::Int(v as i128))
        }
        _ => push(path.to_string(), bytes_value(b)),
    }
}

fn xml_value(v: &str) -> LeafValue {
    let t = v.trim();
    if let Ok(i) = t.parse::<i128>() {
        return LeafValue::Int(i);
    }
    let numeric = t.bytes().any(|c| c.is_ascii_digit())
        && t.bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+' | b'e' | b'E'));
    match t.parse::<f64>() {
        Ok(x) if numeric => LeafValue::Float(x),
        _ => LeafValue::Str(v.to_string()),
    }
}

/// A namespace URI as a path names it: the two schema roots SketchUp's
/// documents use are shortened (`G:` for `http://sketchup.google.com/schemas/`,
/// `S:` for `http://sketchup.com/schemas/`), any other URI is whole.
fn ns(uri: &str) -> String {
    if let Some(r) = uri.strip_prefix("http://sketchup.google.com/schemas/") {
        format!("G:{r}")
    } else if let Some(r) = uri.strip_prefix("http://sketchup.com/schemas/") {
        format!("S:{r}")
    } else {
        uri.to_string()
    }
}

/// How deep [`xml`] descends into elements, past any document seen: each
/// level is a call and a copy of the text in it.
const XML_DEPTH: usize = 80;

/// The elements of `s` as leaves under `path`. An element or attribute is
/// named by its expanded name, namespace URI and local name (X4), never by
/// its prefix: `{URI}local`, where an element's URI is left out when it is
/// its parent's (`parent_ns`). An unprefixed attribute has no namespace. A
/// prefix no declaration in scope binds stays as written. The declarations
/// themselves (`@xmlns`, `@xmlns:p`) are leaves, which the census holds to
/// be encoding. `scope` is the declarations in scope, innermost last.
/// `depth` is the elements `s` is in; what holds elements past
/// [`XML_DEPTH`] is one leaf.
fn xml(
    out: &mut dyn Sink,
    path: &mut String,
    s: &str,
    scope: &[(String, String)],
    parent_ns: &str,
    depth: usize,
) {
    for e in crate::archive_read_features::elements(s) {
        let mut inner_scope = scope.to_vec();
        for (k, v) in &e.attrs {
            if k == "xmlns" {
                inner_scope.push((String::new(), v.clone()));
            } else if let Some(p) = k.strip_prefix("xmlns:") {
                inner_scope.push((p.to_string(), v.clone()));
            }
        }
        let lookup = |prefix: &str| {
            inner_scope
                .iter()
                .rev()
                .find(|(p, _)| p == prefix)
                .map(|(_, u)| u.as_str())
        };
        let (prefix, local) = e.name.split_once(':').unwrap_or(("", &e.name));
        let uri = lookup(prefix);
        let n = path.len();
        path.push('/');
        match uri {
            Some(u) if !u.is_empty() && u != parent_ns => {
                let _ = write!(path, "{{{}}}{local}", ns(u));
            }
            Some(_) => path.push_str(local),
            None if prefix.is_empty() => path.push_str(local),
            None => path.push_str(&e.name),
        }
        let this_ns = uri.unwrap_or("").to_string();
        if let Some((_, id)) = e.attrs.iter().find(|(k, _)| k == "id") {
            let _ = write!(path, "[{id}]");
        }
        for (k, v) in &e.attrs {
            let name = match k.split_once(':') {
                Some(("xmlns", _)) => k.clone(),
                Some((p, l)) => match lookup(p) {
                    Some(u) => format!("{{{}}}{l}", ns(u)),
                    None => k.clone(),
                },
                None => k.clone(),
            };
            out.push(Leaf {
                path: format!("{path}@{name}"),
                owner: None,
                value: xml_value(v),
            });
        }
        let close = format!("</{}>", e.name);
        let inner = crate::archive_read::tag_end(&e.raw)
            .and_then(|gt| e.raw.strip_suffix(&close)?.get(gt.checked_add(1)?..))
            .unwrap_or("");
        if inner.contains('<') && depth.saturating_add(1) >= XML_DEPTH {
            out.push(Leaf {
                path: format!("{path}#deeper"),
                owner: None,
                value: bytes_value(inner.as_bytes()),
            });
        } else if inner.contains('<') {
            xml(
                out,
                path,
                inner,
                &inner_scope,
                &this_ns,
                depth.saturating_add(1),
            );
        } else if !e.text.is_empty() {
            out.push(Leaf {
                path: format!("{path}#text"),
                owner: None,
                value: xml_value(&e.text),
            });
        }
        path.truncate(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recorder_keeps_the_first_renumbering_and_only_while_it_runs() {
        renumbered(5, 9);
        replaced(Some(crate::Owner::Edge(0, 1)), 5, 9);
        let ((), ids, slots) = recording(|| {
            renumbered(5, 9);
            renumbered(5, 10);
            renumbered(6, 6);
            renumbered(0, 11);
            replaced(Some(crate::Owner::Edge(0, 2)), 0, 11);
            replaced(None, 5, 10);
            replaced(Some(crate::Owner::Edge(0, 3)), 6, 6);
        });
        assert_eq!(ids.map, IdMap::from([(5, 9)]));
        assert_eq!(
            ids.replaced,
            vec![Replaced {
                entity: crate::Owner::Edge(0, 2),
                from: 0,
                to: 11
            }]
        );
        assert_eq!(slots, None);
        let ((), ids, _) = recording(|| ());
        assert_eq!(ids, WriteIds::default());
    }

    /// Two objects that held one id and one that held none, each mapped to
    /// the id its entity was written with; the entry keyed by the shared id
    /// is dropped.
    #[test]
    fn ids_are_mapped_per_occurrence() {
        use crate::Owner::Edge;
        let occ = [
            Occurrence {
                entity: Edge(0, 0),
                owner: LOCAL + 10,
                pid: 7,
            },
            Occurrence {
                entity: Edge(0, 1),
                owner: LOCAL + 11,
                pid: 7,
            },
            Occurrence {
                entity: Edge(0, 2),
                owner: SYNTHETIC + 1,
                pid: 0,
            },
        ];
        let ids = WriteIds {
            map: IdMap::from([(7, 100), (8, 101)]),
            replaced: vec![
                Replaced {
                    entity: Edge(0, 1),
                    from: 7,
                    to: 100,
                },
                Replaced {
                    entity: Edge(0, 2),
                    from: 0,
                    to: 102,
                },
            ],
        };
        assert_eq!(
            per_occurrence(&ids, &occ),
            IdMap::from([
                (8, 101),
                (SYNTHETIC + 1, 102),
                (LOCAL + 10, 7),
                (LOCAL + 11, 100)
            ])
        );
    }

    #[test]
    fn archive_leaf_types_follow_the_tag() {
        let mut out = Vec::new();
        record_leaf(&mut out, "p", 0x05DE, &[0x34, 0x12], None);
        record_leaf(&mut out, "p", 0x138E, &[1, 7, 2, 0x34, 0x12], None);
        record_leaf(&mut out, "p", 0x09C5, &[0; 24], None);
        record_leaf(&mut out, "p", 0x157E, b"Box", None);
        record_leaf(&mut out, "p", 0x7FFF, &[1, 0], None);
        record_leaf(&mut out, "p", 0x7FFF, &[0; 9], None);
        let v: Vec<_> = out.iter().map(|l| l.value.clone()).collect();
        assert_eq!(v[0], LeafValue::Ids(vec![0x1234]));
        assert_eq!(v[1], LeafValue::Ids(vec![7, 0x1234]));
        assert_eq!(
            &v[2..5],
            &[
                LeafValue::Float(0.0),
                LeafValue::Float(0.0),
                LeafValue::Float(0.0)
            ]
        );
        assert_eq!(out[4].path, "p[2]");
        assert_eq!(v[5], LeafValue::Str("Box".into()));
        assert_eq!(v[6], LeafValue::Int(1));
        assert!(matches!(v[7], LeafValue::Bytes { len: 9, .. }));
    }
}
