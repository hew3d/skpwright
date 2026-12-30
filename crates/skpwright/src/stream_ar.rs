//! The stream container's archive codec (`docs/WRITING.md`, SKP_FORMAT §3):
//! one type that both reads and writes the MFC `CArchive` object stream, so
//! every record layout in [`crate::stream_file`] is written once and serves both
//! directions. Reading fills a value from the stream; writing emits the
//! value. A layout that reads a file and writes it back reproduces the
//! bytes, because the two directions cannot disagree about a field.
//!
//! The codec owns what the stream shares between records: the single
//! 1-based store map (one running slot counter for class declarations and
//! objects), lazy class declaration at first use, back-references by slot,
//! the big-tag escape at slot 0x7FFF, string length escalation and the
//! presence-masked persistent id, which the codec reads and writes only
//! in a release that stores it (§14, [`Release::has_pids`]).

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

use std::collections::HashMap;

use crate::budget::Budget;
use crate::model::Error;
use crate::release::ClassVersions;
use crate::stream_constants::Found;
use crate::stream_file::{Body, Obj, Ptr};
use crate::Release;

pub(crate) type R<T = ()> = Result<T, Error>;

const W_NEW_CLASS: u16 = 0xFFFF;
const W_BIG: u16 = 0x7FFF;
const DW_BIG_CLASS: u32 = 0x8000_0000;
/// The ids of objects read in place ([`Ar::inline`]) count from here,
/// past every store-map slot a file can hold.
pub(crate) const INLINE_IDS: u32 = 0x4000_0000;

/// Deepest object nesting followed: definitions inline inside instances
/// inside definitions. Far past any observed model; a stream that nests
/// deeper is refused rather than overflowing the stack.
const MAX_DEPTH: u32 = 256;

/// A UTF-16 string as stored: code units, so an unpaired surrogate
/// survives a round trip.
#[derive(Clone, PartialEq, Eq, Default, Hash)]
pub(crate) struct S16(pub Vec<u16>);

impl std::fmt::Debug for S16 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.text())
    }
}

impl S16 {
    pub fn new(s: &str) -> S16 {
        S16(s.encode_utf16().collect())
    }
    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.0)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<&str> for S16 {
    fn from(s: &str) -> S16 {
        S16::new(s)
    }
}

/// Where an object lies in the file it is read from, kept while it is
/// being read.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Frame {
    pub id: u32,
    /// The offset of the object's tag.
    pub at: usize,
    /// The offset past its last byte.
    pub end: usize,
    /// The last slot assigned while it was read: its own, or that of the
    /// last object inside it.
    pub last: u32,
    /// Offsets the layouts mark ([`Ar::mark`]). The first: the
    /// coordinates of a vertex, the drawing base of an element, the
    /// length of an image. The second: the transform of an instance,
    /// the entity list of a definition.
    pub marks: [usize; 2],
    /// The last slot assigned before the entity list of a definition
    /// (or of the model), and the last one assigned inside the list.
    pub entities: (u32, u32),
}

/// A field of a display settings block that no setting holds, as a file
/// holds it ([`crate::constants::rendering_fields`] and the tail
/// after the view's block).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Constant {
    /// The slot of the scene whose block it is, 0 for the view's.
    pub slot: u32,
    /// The field's offset in the 2017 block; the tail's is the block's
    /// length.
    pub off17: usize,
    /// Where the file holds it.
    pub at: usize,
    pub len: usize,
}

impl Constant {
    /// The bytes the writer writes there.
    // bound: the rendering fields of the table hold a literal for the release 6 row, and a
    // tail constant starts at 0 and is no longer than the tail.
    #[allow(clippy::expect_used, clippy::indexing_slicing)]
    pub fn written(&self) -> &'static [u8] {
        use crate::constants::{stream_literal, StreamField, RENDERING_TAIL};
        match self.off17.checked_sub(crate::stream_file::RENDERING_LEN) {
            Some(at) => &RENDERING_TAIL[at..at.saturating_add(self.len)],
            None => stream_literal(StreamField::RenderingView(self.off17), crate::Release::R6)
                .expect("a rendering field the table holds"),
        }
    }
}

/// `e` in the body of an object.
#[cold]
#[inline(never)]
fn in_class(e: Error, body: &Body) -> Error {
    e.prefixed(&format!("{}: ", body.class_name()))
}

/// What a reader that collects ([`Ar::collector`]) holds when the file
/// is read: every object as the entity the model is built from, by
/// slot, and the records of the classes the settings are read from.
pub(crate) struct Collected {
    /// The release the file was read as.
    pub release: Release,
    /// The store map: slot 0 a sentinel, a class or an object at every
    /// other.
    pub map: Vec<crate::carchive::Slot>,
    /// The definitions, as they ended.
    pub definitions: Vec<Frame>,
    /// The offset and the length of each layer folder, by its slot.
    pub layer_folders: HashMap<u32, (usize, usize)>,
    /// Every attribute container an object names in its preamble, as
    /// (the object's slot, the container's slot); the model's own space
    /// names its container as slot 0.
    pub attributes: Vec<(u32, u32)>,
    /// The marks set outside any object: by the model's own space.
    pub file: Frame,
    pub records: HashMap<u32, Body>,
    /// The fields of the display settings blocks read that no setting
    /// holds, in file order.
    pub constants: Vec<Constant>,
    /// The other fields that hold another value than the one written.
    pub found: Found,
    /// The undecoded fields of objects that are not kept (D7).
    pub opaque: crate::stream_read::Opaque17,
}

impl Collected {
    fn new(release: Release) -> Collected {
        Collected {
            release,
            map: vec![crate::carchive::Slot::Sentinel],
            definitions: Vec::new(),
            layer_folders: HashMap::new(),
            attributes: Vec::new(),
            file: Frame::default(),
            records: HashMap::new(),
            constants: Vec::new(),
            found: Found::new(release),
            opaque: Default::default(),
        }
    }
}

/// The codec. `Ar::reader` reads, `Ar::writer` writes; every field method
/// takes `&mut` to the value and does the one or the other.
pub(crate) struct Ar<'a> {
    /// The release whose layouts the stream holds.
    release: Release,
    /// The class versions the file's own inventory states, once read
    /// (§14); before, those of the release's.
    classes: ClassVersions,
    /// The inventory read or written is the one the stream build labeled
    /// 21 states ([`Release::stream_21_map`]).
    stream_21: bool,
    /// The strings are in the 8-bit form (§2): a length byte and that
    /// many bytes, each one code unit.
    eight_bit: bool,
    /// Reading the 8-bit form: the bytes of 0x80 and above in strings,
    /// whose code page is unknown.
    high_bytes: usize,
    /// The offset of the first of them.
    high_first: Option<usize>,
    /// Reading: the objects are collected, and every pointer read is a
    /// reference to one.
    collected: Option<Collected>,
    /// Reading: the objects being read, outermost first.
    open: Vec<Frame>,
    rd: Option<&'a [u8]>,
    /// Reading: the start of the file that the work left covers. A read
    /// inside it is charged later ([`Ar::settle`]). Empty when writing.
    covered: &'a [u8],
    /// Reading: the offset up to which the bytes read are charged.
    settled: usize,
    pos: usize,
    out: Vec<u8>,
    /// The last slot assigned (the map is 1-based).
    slots: u32,
    /// Reading: the class declared at a slot.
    class_at: HashMap<u32, &'static str>,
    /// Reading: the class of the object at a slot, by slot; `None` where
    /// the slot holds no object.
    object_at: Vec<Option<&'static str>>,
    /// Writing: the slot a class was declared at.
    slot_of_class: HashMap<&'static str, u32>,
    /// Writing: the slot an object (by id) was written at.
    slot_of_id: HashMap<u32, u32>,
    /// Class schemas: as declared in the stream when reading, as the
    /// version map gives them when writing.
    schemas: HashMap<String, u16>,
    depth: u32,
    /// Reading: the objects read in place so far ([`Ar::inline`]).
    inlined: u32,
    /// Writing: objects named by reference only, written where the
    /// first reference to them falls (a flattened file,
    /// [`crate::stream_file::write_flat_slots`]).
    pub pending: HashMap<u32, Body>,
    /// Reading: what the read is charged to. A writer has none.
    budget: Option<&'a Budget>,
}

/// The memory one object read takes beside what its body holds: the
/// object, its entries in what is kept of the slots, and, collected,
/// its place in the store map.
const OBJECT: usize = std::mem::size_of::<Obj>()
    + 2 * std::mem::size_of::<(u32, &'static str)>()
    + std::mem::size_of::<crate::carchive::Slot>();

fn damaged<T>(msg: String) -> R<T> {
    Err(Error::damaged(msg))
}

fn invalid_model<T>(msg: String) -> R<T> {
    Err(Error::invalid_model(msg))
}

fn truncated<T>(msg: String) -> R<T> {
    Err(Error::truncated(msg))
}

impl<'a> Ar<'a> {
    /// A reader that keeps no tree of objects: each is handed over as
    /// it is read ([`Collected`]), and the pointer to it reads as a
    /// reference.
    pub fn collector(d: &'a [u8], pos: usize, release: Release, budget: &'a Budget) -> Ar<'a> {
        let mut ar = Ar::reader(d, pos, release, budget);
        ar.collected = Some(Collected::new(release));
        ar
    }

    /// The release whose layouts the stream holds.
    pub fn release(&self) -> Release {
        self.release
    }

    /// The class versions of the file's inventory.
    pub fn classes(&self) -> ClassVersions {
        self.classes
    }

    /// The inventory has been read or is being written: the class
    /// versions it states, and whether it is the stream build labeled
    /// 21's.
    pub fn set_inventory(&mut self, classes: ClassVersions, stream_21: bool) {
        self.classes = classes;
        self.stream_21 = stream_21;
    }

    /// Strings are in the 8-bit form.
    pub fn eight_bit(&self) -> bool {
        self.eight_bit
    }

    /// Strings are read and written in the 8-bit form.
    pub fn set_eight_bit(&mut self, on: bool) {
        self.eight_bit = on;
    }

    /// Bytes of 0x80 and above the strings read held (8-bit form).
    pub fn high_bytes(&self) -> usize {
        self.high_bytes
    }

    /// The offset of the first of them.
    pub fn high_first(&self) -> Option<usize> {
        self.high_first
    }

    /// The inventory is the stream build labeled 21's.
    pub fn stream_21(&self) -> bool {
        self.stream_21
    }

    /// Reading, with the objects collected.
    pub fn collecting(&self) -> bool {
        self.collected.is_some()
    }

    /// A collector notes where the display settings block that starts at
    /// `start`, the open scene's or the view's, holds the fields no setting replaces.
    pub fn rendering_constants(&mut self, start: usize) {
        let slot = self.open.last().map_or(0, |f| f.id);
        let parts = self.release.rendering_parts_in(self.classes);
        let Some(collected) = self.collected.as_mut() else {
            return;
        };
        for (off17, len) in crate::constants::rendering_fields() {
            let mut held = start;
            for &(a, b) in parts {
                if a <= off17 && off17.saturating_add(len) <= b {
                    collected.constants.push(Constant {
                        slot,
                        off17,
                        at: held.saturating_add(off17.saturating_sub(a)),
                        len,
                    });
                    break;
                }
                held = held.saturating_add(b.saturating_sub(a));
            }
        }
    }

    /// The same of the `len` bytes at `at` after the view's block.
    pub fn rendering_tail_constant(&mut self, at: usize, len: usize) {
        if let Some(collected) = self.collected.as_mut() {
            collected.constants.push(Constant {
                slot: 0,
                off17: crate::stream_file::RENDERING_LEN,
                at,
                len,
            });
        }
    }

    /// A collector notes that the file's own field `field` starts here.
    pub fn place(&mut self, field: crate::constants::StreamField) {
        let at = self.pos();
        if let Some(collected) = self.collected.as_mut() {
            collected.found.place(field, at);
        }
    }

    /// What a collector read.
    pub fn into_collected(self) -> Option<Collected> {
        self.collected
    }

    fn frame(&mut self) -> Option<&mut Frame> {
        let c = self.collected.as_mut()?;
        Some(match self.open.last_mut() {
            Some(f) => f,
            None => &mut c.file,
        })
    }

    /// Collecting: note the offset as mark `k` of the object being read
    /// (of the file, outside any object).
    pub fn mark(&mut self, k: usize) {
        let pos = self.pos;
        if let Some(f) = self.frame() {
            if let Some(mark) = f.marks.get_mut(k) {
                *mark = pos;
            }
        }
    }

    /// Collecting: an entity list begins (`true`) or has ended.
    pub fn mark_entities(&mut self, begins: bool) {
        let slots = self.slots;
        if let Some(f) = self.frame() {
            if begins {
                f.entities = (slots, slots);
            } else {
                f.entities.1 = slots;
            }
        }
    }

    /// Bytes read are charged to `budget` as work, in runs. The caller calls
    /// [`settle`](Self::settle) when the read ends, which charges the last
    /// run; until then nothing else charges work to `budget`. An object, a
    /// list and a string are charged as memory before they are allocated.
    pub fn reader(d: &'a [u8], pos: usize, release: Release, budget: &'a Budget) -> Ar<'a> {
        Ar {
            release,
            classes: ClassVersions::of(release),
            stream_21: false,
            eight_bit: false,
            high_bytes: 0,
            high_first: None,
            collected: None,
            open: Vec::new(),
            rd: Some(d),
            covered: budget.covered(d, pos),
            settled: pos,
            pos,
            out: Vec::new(),
            slots: 0,
            class_at: HashMap::new(),
            object_at: Vec::new(),
            slot_of_class: HashMap::new(),
            slot_of_id: HashMap::new(),
            schemas: HashMap::new(),
            depth: 0,
            inlined: 0,
            pending: HashMap::new(),
            budget: Some(budget),
        }
    }

    pub fn writer(release: Release) -> Ar<'static> {
        Ar {
            release,
            classes: ClassVersions::of(release),
            stream_21: false,
            eight_bit: false,
            high_bytes: 0,
            high_first: None,
            collected: None,
            open: Vec::new(),
            rd: None,
            covered: &[],
            settled: 0,
            pos: 0,
            out: Vec::new(),
            slots: 0,
            class_at: HashMap::new(),
            object_at: Vec::new(),
            slot_of_class: HashMap::new(),
            slot_of_id: HashMap::new(),
            schemas: HashMap::new(),
            depth: 0,
            inlined: 0,
            pending: HashMap::new(),
            budget: None,
        }
    }

    /// Reading: take `n` units of work.
    #[inline]
    fn charge(&mut self, n: usize) -> R {
        let taken = match self.budget {
            Some(b) => b.charge(n),
            None => Ok(()),
        };
        self.uncover_if_refused(taken)
    }

    /// Reading: take `bytes` of memory, before they are allocated.
    #[inline]
    fn reserve(&mut self, bytes: usize) -> R {
        let taken = match self.budget {
            Some(b) => b.reserve(bytes),
            None => Ok(()),
        };
        self.uncover_if_refused(taken)
    }

    /// Reading: take the memory of `n` more elements of a list, before
    /// they are added.
    pub fn grow<T>(&mut self, n: usize) -> R {
        let taken = match self.budget {
            Some(b) => b.reserve_of::<T>(n),
            None => Ok(()),
        };
        self.uncover_if_refused(taken)
    }

    /// A refused charge stops the budget, so nothing is covered after one:
    /// each later read is charged where it is made, and refused.
    #[inline]
    fn uncover_if_refused(&mut self, taken: R) -> R {
        if taken.is_err() {
            self.covered = &[];
        }
        taken
    }

    pub fn reading(&self) -> bool {
        self.rd.is_some()
    }

    /// A layout failure: the file is damaged when reading, the model
    /// cannot be written when writing.
    pub fn layout_err(&self, msg: String) -> Error {
        if self.reading() {
            Error::damaged(msg)
        } else {
            Error::invalid_model(msg)
        }
    }

    /// The stream offset: bytes read, or bytes written.
    pub fn pos(&self) -> usize {
        if self.reading() {
            self.pos
        } else {
            self.out.len()
        }
    }

    /// Bytes left to read (0 when writing).
    pub fn remaining(&self) -> usize {
        self.rd
            .map(|d| d.len().saturating_sub(self.pos))
            .unwrap_or(0)
    }

    /// The bytes not yet read (empty when writing).
    pub fn rest(&self) -> &[u8] {
        self.rd
            .and_then(|d| d.get(self.pos.min(d.len())..))
            .unwrap_or(&[])
    }

    /// Writing: the slot each object (by id) was written at.
    pub fn slots_of_objects(&self) -> HashMap<u32, u32> {
        self.slot_of_id.clone()
    }

    /// The written stream.
    pub fn into_bytes(self) -> Vec<u8> {
        self.out
    }

    /// Set a class schema for writing (from the version map).
    pub fn set_schema(&mut self, class: &str, schema: u16) {
        self.schemas.insert(class.to_string(), schema);
    }

    /// Reading: the schema every class was declared with, by name.
    pub fn declared(&self) -> Vec<(String, u16)> {
        let mut v: Vec<(String, u16)> = self.schemas.iter().map(|(k, v)| (k.clone(), *v)).collect();
        v.sort();
        v
    }

    /// Reading: the class of the object a reference names.
    pub fn class_of(&self, slot: u32) -> Option<&'static str> {
        self.object_at.get(slot as usize).copied().flatten()
    }

    // ---- primitives

    /// Reading: charge the bytes read since the last charge. A read ends
    /// with this, whether it succeeded or not.
    pub fn settle(&mut self) {
        if let Some(b) = self.budget {
            b.settle(self.pos.saturating_sub(self.settled));
        }
        self.settled = self.pos;
    }

    /// A fixed run of bytes.
    ///
    /// Inlined into every field method: a read that the work left covers is
    /// one bounds check and a copy of a length known there.
    #[inline(always)]
    pub fn bytes(&mut self, v: &mut [u8]) -> R {
        let end = self.pos.saturating_add(v.len());
        if let Some(held) = self.covered.get(self.pos..end) {
            v.copy_from_slice(held);
            self.pos = end;
            return Ok(());
        }
        self.bytes_uncovered(v)
    }

    /// [`bytes`](Self::bytes) past what the work left covers, which is past
    /// the work limit or past the end of the file; or writing.
    #[inline(never)]
    fn bytes_uncovered(&mut self, v: &mut [u8]) -> R {
        match self.rd {
            Some(d) => {
                self.settle();
                let held = self
                    .pos
                    .checked_add(v.len())
                    .and_then(|end| d.get(self.pos..end))
                    .ok_or_else(|| Error::truncated(format!("stream ends at {:#x}", self.pos)))?;
                self.charge(v.len())?;
                v.copy_from_slice(held);
                self.pos = self.pos.saturating_add(held.len());
                self.settled = self.pos;
            }
            None => self.out.extend_from_slice(v),
        }
        Ok(())
    }

    /// `n` bytes held in a vector.
    pub fn vec(&mut self, v: &mut Vec<u8>, n: usize) -> R {
        match self.rd {
            Some(d) => {
                self.settle();
                let held = self
                    .pos
                    .checked_add(n)
                    .and_then(|end| d.get(self.pos..end))
                    .ok_or_else(|| Error::truncated(format!("stream ends at {:#x}", self.pos)))?;
                self.charge(n)?;
                self.reserve(n)?;
                v.clear();
                v.extend_from_slice(held);
                self.pos = self.pos.saturating_add(held.len());
                self.settled = self.pos;
            }
            None => {
                if v.len() != n {
                    return invalid_model(format!("a {n}-byte block holds {} bytes", v.len()));
                }
                self.out.extend_from_slice(v);
            }
        }
        Ok(())
    }

    /// A `u32` length and that many bytes.
    pub fn blob(&mut self, v: &mut Vec<u8>) -> R {
        let n = self.count(v.len())?;
        self.vec(v, n)
    }

    pub fn u8(&mut self, v: &mut u8) -> R {
        let mut b = [*v];
        self.bytes(&mut b)?;
        *v = b[0];
        Ok(())
    }

    pub fn u16(&mut self, v: &mut u16) -> R {
        let mut b = v.to_le_bytes();
        self.bytes(&mut b)?;
        *v = u16::from_le_bytes(b);
        Ok(())
    }

    pub fn u32(&mut self, v: &mut u32) -> R {
        let mut b = v.to_le_bytes();
        self.bytes(&mut b)?;
        *v = u32::from_le_bytes(b);
        Ok(())
    }

    pub fn f64(&mut self, v: &mut f64) -> R {
        let mut b = v.to_le_bytes();
        self.bytes(&mut b)?;
        *v = f64::from_le_bytes(b);
        Ok(())
    }

    pub fn f64s(&mut self, v: &mut [f64]) -> R {
        for x in v {
            self.f64(x)?;
        }
        Ok(())
    }

    /// A `u32` element count: written from `len`, or read and checked
    /// against the bytes that remain (every element takes at least one).
    pub fn count(&mut self, len: usize) -> R<usize> {
        let mut n = u32::try_from(len)
            .map_err(|_| Error::limit(format!("a list of {len} elements exceeds the u32 count")))?;
        self.u32(&mut n)?;
        let n = n as usize;
        if self.reading() && n > self.remaining() {
            return truncated(format!(
                "count {n} at {:#x} exceeds the {} bytes that remain",
                self.pos.saturating_sub(4),
                self.remaining()
            ));
        }
        Ok(n)
    }

    /// A UTF-16 string record (§2.1): `FF FE FF`, the escalating length,
    /// the code units.
    pub fn str(&mut self, v: &mut S16) -> R {
        if self.eight_bit {
            return self.str8(v);
        }
        if self.reading() {
            let at = self.pos;
            let mut m = [0u8; 3];
            self.bytes(&mut m)?;
            if m != [0xFF, 0xFE, 0xFF] {
                return damaged(format!("no string record at {at:#x}: {m:02x?}"));
            }
            let mut b = 0u8;
            self.u8(&mut b)?;
            let mut n = b as usize;
            if b == 0xFF {
                let mut w = 0u16;
                self.u16(&mut w)?;
                n = w as usize;
                if w == 0xFFFF {
                    let mut dw = 0u32;
                    self.u32(&mut dw)?;
                    n = dw as usize;
                }
            }
            if n.checked_mul(2)
                .map(|x| x > self.remaining())
                .unwrap_or(true)
            {
                return truncated(format!(
                    "string of {n} units at {at:#x} runs past the stream"
                ));
            }
            // The bytes, then the units made of them.
            self.reserve(n.saturating_mul(4))?;
            let mut raw = vec![0u8; n.saturating_mul(2)];
            self.bytes(&mut raw)?;
            v.0 = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
        } else {
            let n = v.0.len();
            self.out.extend_from_slice(&[0xFF, 0xFE, 0xFF]);
            if let Some(short) = u8::try_from(n).ok().filter(|&n| n < 0xFF) {
                self.out.push(short);
            } else if let Some(word) = u16::try_from(n).ok().filter(|&n| n < 0xFFFF) {
                self.out.push(0xFF);
                self.out.extend_from_slice(&word.to_le_bytes());
            } else {
                let n32 = u32::try_from(n)
                    .map_err(|_| Error::limit("string exceeds the u32 length".into()))?;
                self.out.extend_from_slice(&[0xFF, 0xFF, 0xFF]);
                self.out.extend_from_slice(&n32.to_le_bytes());
            }
            for u in &v.0 {
                self.out.extend_from_slice(&u.to_le_bytes());
            }
        }
        Ok(())
    }

    /// A string record of the 8-bit form (§2): the escalating length (a
    /// WORD after `FF` below 0xFFFE, then `FF FF FF` and a DWORD; `FF FE`
    /// is the UTF-16 marker and is refused here; escalation is not witnessed), then the bytes,
    /// each one code unit. A byte of 0x80 and above is kept as that code
    /// unit and counted ([`Ar::high_bytes`]): its code page is unknown.
    fn str8(&mut self, v: &mut S16) -> R {
        if self.reading() {
            let at = self.pos;
            let mut b = 0u8;
            self.u8(&mut b)?;
            let mut n = b as usize;
            if b == 0xFF {
                let mut w = 0u16;
                self.u16(&mut w)?;
                n = w as usize;
                if w == 0xFFFE {
                    return damaged(format!(
                        "string at {at:#x} starts with the UTF-16 marker in an 8-bit file"
                    ));
                }
                if w == 0xFFFF {
                    let mut dw = 0u32;
                    self.u32(&mut dw)?;
                    n = dw as usize;
                }
            }
            if n > self.remaining() {
                return truncated(format!(
                    "string of {n} bytes at {at:#x} runs past the stream"
                ));
            }
            // The bytes, then the unit made of each.
            self.reserve(n.saturating_mul(3))?;
            let mut raw = vec![0u8; n];
            let body = self.pos;
            self.bytes(&mut raw)?;
            let high = raw.iter().filter(|b| **b >= 0x80).count();
            self.high_bytes = self.high_bytes.saturating_add(high);
            if self.high_first.is_none() {
                self.high_first = raw
                    .iter()
                    .position(|b| *b >= 0x80)
                    .map(|i| body.saturating_add(i));
            }
            v.0 = raw.iter().map(|&b| u16::from(b)).collect();
        } else {
            let n = v.0.len();
            // A length of 0xFFFE after 0xFF is the UTF-16 marker, so the
            // WORD form stops below it and the DWORD form takes over.
            if let Some(short) = u8::try_from(n).ok().filter(|&n| n < 0xFF) {
                self.out.push(short);
            } else if let Some(word) = u16::try_from(n).ok().filter(|&n| n < 0xFFFE) {
                self.out.push(0xFF);
                self.out.extend_from_slice(&word.to_le_bytes());
            } else {
                let n32 = u32::try_from(n)
                    .map_err(|_| Error::limit("string exceeds the u32 length".into()))?;
                self.out.extend_from_slice(&[0xFF, 0xFF, 0xFF]);
                self.out.extend_from_slice(&n32.to_le_bytes());
            }
            for u in &v.0 {
                let b = u8::try_from(*u).map_err(|_| {
                    Error::invalid_model(format!(
                        "character {u:#x} does not fit the 8-bit string form"
                    ))
                })?;
                self.out.push(b);
            }
        }
        Ok(())
    }

    /// A presence-masked persistent id (§5.1): a mask byte, then the
    /// nonzero bytes of the id, low to high. A release without the field
    /// (§14) holds nothing here: nothing is read or written, and the
    /// value is left as it is.
    pub fn pid(&mut self, v: &mut u32) -> R {
        if !self.release.has_pids() {
            return Ok(());
        }
        if self.reading() {
            let at = self.pos;
            let mut mask = 0u8;
            self.u8(&mut mask)?;
            if mask > 0x0F {
                return damaged(format!("persistent id mask {mask:#x} at {at:#x}"));
            }
            let mut pid = 0u32;
            for k in 0..4u32 {
                if mask & (1 << k) != 0 {
                    let mut b = 0u8;
                    self.u8(&mut b)?;
                    if b == 0 {
                        return damaged(format!("persistent id at {at:#x} stores a zero byte"));
                    }
                    pid |= u32::from(b) << k.saturating_mul(8);
                }
            }
            *v = pid;
        } else {
            let b = v.to_le_bytes();
            let mut mask = 0u8;
            for (k, x) in b.iter().enumerate() {
                if *x != 0 {
                    mask |= 1 << k;
                }
            }
            self.out.push(mask);
            self.out.extend(b.iter().filter(|x| **x != 0));
        }
        Ok(())
    }

    // ---- objects

    /// An object pointer (§3.1): null, a back-reference, or a new object
    /// with its body.
    ///
    /// An object's body holds pointers of its own, to [`MAX_DEPTH`], so the
    /// frames between one call and the next are kept small: a body being
    /// read or written is on the heap, and what is done before and after it
    /// and the texts of the errors are in functions of their own
    /// (`#[inline(never)]`).
    pub fn ptr(&mut self, p: &mut Ptr) -> R {
        self.depth = self.depth.saturating_add(1);
        let r = if self.depth > MAX_DEPTH {
            Err(self.too_deep())
        } else if self.reading() {
            self.read_ptr(p)
        } else {
            self.write_ptr(p)
        };
        self.depth = self.depth.saturating_sub(1);
        r
    }

    #[cold]
    #[inline(never)]
    fn too_deep(&self) -> Error {
        self.layout_err(format!(
            "objects nest deeper than {MAX_DEPTH} at {:#x}",
            self.pos()
        ))
    }

    /// A pointer that must be null or name an object of one of `classes`.
    pub fn ptr_to(&mut self, p: &mut Ptr, classes: &[&str]) -> R {
        let at = self.pos();
        self.ptr(p)?;
        let class = match p {
            Ptr::Null => return Ok(()),
            Ptr::New(o) => Some(o.body.class_name()),
            Ptr::Ref(slot) if self.reading() => self.class_of(*slot),
            Ptr::Ref(_) => return Ok(()),
        };
        match class {
            Some(c) if classes.contains(&c) => Ok(()),
            other => Err(self.other_class(at, other, classes)),
        }
    }

    #[cold]
    #[inline(never)]
    fn other_class(&self, at: usize, other: Option<&str>, classes: &[&str]) -> Error {
        self.layout_err(format!(
            "pointer at {at:#x} names {other:?}, expected one of {classes:?}"
        ))
    }

    fn read_ptr(&mut self, p: &mut Ptr) -> R {
        let at = self.pos;
        let Some(mut object) = self.open_object(p, at)? else {
            return Ok(());
        };
        let read = crate::stream_file::layout(self, &mut object.body);
        *p = self.close_object(object, at, read)?;
        Ok(())
    }

    /// Read a tag: `None` where it starts no object, and `p` is then what
    /// it says; else the object, its body not yet read.
    #[inline(never)]
    fn open_object(&mut self, p: &mut Ptr, at: usize) -> R<Option<Box<Obj>>> {
        let mut tag = 0u16;
        self.u16(&mut tag)?;
        let class: &'static str = match tag {
            0 => {
                *p = Ptr::Null;
                return Ok(None);
            }
            W_NEW_CLASS => {
                let (mut schema, mut len) = (0u16, 0u16);
                self.u16(&mut schema)?;
                self.u16(&mut len)?;
                if len > 64 {
                    return damaged(format!("class name of {len} bytes at {at:#x}"));
                }
                let mut name = vec![0u8; len as usize];
                self.bytes(&mut name)?;
                let name = String::from_utf8(name)
                    .map_err(|_| Error::damaged(format!("class name at {at:#x} is not ASCII")))?;
                let class = Body::static_name(&name).ok_or_else(|| {
                    Error::unsupported_release(format!(
                        "{}: class {name} at {at:#x} has no layout",
                        crate::stream_file::UNSUPPORTED
                    ))
                })?;
                if self.schemas.insert(name.clone(), schema).is_some() {
                    return damaged(format!("class {name} declared twice, at {at:#x}"));
                }
                let slot = self.take_slot()?;
                self.class_at.insert(slot, class);
                if let Some(c) = self.collected.as_mut() {
                    c.map.push(crate::carchive::Slot::Class(class.to_string()));
                }
                class
            }
            W_BIG => {
                let mut v = 0u32;
                self.u32(&mut v)?;
                if v & DW_BIG_CLASS == 0 {
                    *p = self.back_ref(v, at)?;
                    return Ok(None);
                }
                self.class_ref(v & !DW_BIG_CLASS, at)?
            }
            t if t & 0x8000 != 0 => self.class_ref(u32::from(t & 0x7FFF), at)?,
            t => {
                *p = self.back_ref(u32::from(t), at)?;
                return Ok(None);
            }
        };
        let id = self.take_slot()?;
        self.note_object(id, class)?;
        let body = Body::new(class)
            .ok_or_else(|| Error::damaged(format!("no layout for class {class} at {at:#x}")))?;
        self.reserve(OBJECT.saturating_add(body.boxed()))?;
        if let Some(c) = self.collected.as_mut() {
            // The slot is taken before the body is read: the objects
            // inside it take the slots that follow.
            c.map
                .try_reserve(1)
                .map_err(|_| Error::damaged(crate::carchive::OUT_OF_MEMORY.into()))?;
            c.map
                .push(crate::carchive::Slot::Object(crate::entity::Entity::Other(
                    class.to_string(),
                )));
            self.open.push(Frame {
                id,
                at,
                ..Default::default()
            });
        }
        Ok(Some(Box::new(Obj { id, body })))
    }

    /// Note the class of the object at slot `id`, the last one assigned.
    fn note_object(&mut self, id: u32, class: &'static str) -> R {
        // Slots are dense, and each costs bytes of the file.
        let at = id as usize;
        let more = at.saturating_add(1).saturating_sub(self.object_at.len());
        self.object_at
            .try_reserve(more)
            .map_err(|_| Error::damaged(crate::carchive::OUT_OF_MEMORY.into()))?;
        self.object_at.resize(at, None);
        self.object_at.push(Some(class));
        Ok(())
    }

    /// End an object whose layout gave `read`: what a pointer to it is.
    #[inline(never)]
    fn close_object(&mut self, object: Box<Obj>, at: usize, read: R) -> R<Ptr> {
        let frame = self.open.pop();
        read.map_err(|e| {
            let class = object.body.class_name();
            e.prefixed(&format!("{class} at {at:#x}: "))
        })?;
        let (Some(c), Some(mut frame)) = (self.collected.as_mut(), frame) else {
            return Ok(Ptr::New(object));
        };
        let Obj { id, body } = *object;
        (frame.end, frame.last) = (self.pos, self.slots);
        // The slot was pushed when the object was opened.
        let Some(held) = c.map.get_mut(id as usize) else {
            return Err(Error::damaged(format!("slot {id} of {at:#x} is not held")));
        };
        *held = crate::carchive::Slot::Object(crate::stream_read::entity(&body, &frame, c.release));
        if let Some(container) = crate::stream_read::attributes_of(&body) {
            c.attributes.push((id, container));
        }
        if matches!(body, Body::Def(_)) {
            c.definitions.push(frame);
        }
        if matches!(body, Body::LayerGroup(_)) {
            let place = (frame.at, frame.end.saturating_sub(frame.at));
            c.layer_folders.insert(id, place);
        }
        crate::stream_read::collect_opaque(&body, id, c.release, &mut c.opaque);
        c.found.object(&body, id, at);
        if crate::stream_read::kept(&body) {
            c.records.insert(id, body);
        }
        Ok(Ptr::Ref(id))
    }

    fn class_ref(&self, slot: u32, at: usize) -> R<&'static str> {
        self.class_at.get(&slot).copied().ok_or_else(|| {
            Error::damaged(format!(
                "class reference to slot {slot} at {at:#x} names no class"
            ))
        })
    }

    fn back_ref(&self, slot: u32, at: usize) -> R<Ptr> {
        if self.class_of(slot).is_none() {
            return damaged(format!(
                "back-reference to slot {slot} at {at:#x} names no object"
            ));
        }
        Ok(Ptr::Ref(slot))
    }

    fn write_ptr(&mut self, p: &mut Ptr) -> R {
        match p {
            Ptr::New(object) => self.write_object(object),
            Ptr::Ref(id) => match self.take_pending(*id) {
                Some(mut object) => self.write_object(&mut object),
                None => self.write_link(p),
            },
            Ptr::Null => self.write_link(p),
        }
    }

    /// The object `id` where its first mention writes it.
    #[inline(never)]
    fn take_pending(&mut self, id: u32) -> Option<Box<Obj>> {
        if self.slot_of_id.contains_key(&id) {
            return None;
        }
        let body = self.pending.remove(&id)?;
        Some(Box::new(Obj { id, body }))
    }

    fn write_object(&mut self, object: &mut Obj) -> R {
        self.write_tag(object)?;
        crate::stream_file::layout(self, &mut object.body).map_err(|e| in_class(e, &object.body))
    }

    /// A null pointer or a back-reference.
    #[inline(never)]
    fn write_link(&mut self, p: &Ptr) -> R {
        match p {
            Ptr::Null | Ptr::New(_) => self.out.extend_from_slice(&[0, 0]),
            Ptr::Ref(id) => {
                let slot = *self.slot_of_id.get(id).ok_or_else(|| {
                    Error::invalid_model(format!(
                        "reference to object {id}, which is not written yet"
                    ))
                })?;
                match u16::try_from(slot).ok().filter(|&s| s < W_BIG) {
                    Some(short) => self.out.extend_from_slice(&short.to_le_bytes()),
                    None => {
                        self.out.extend_from_slice(&W_BIG.to_le_bytes());
                        self.out.extend_from_slice(&slot.to_le_bytes());
                    }
                }
            }
        }
        Ok(())
    }

    /// The tag of an object, which gets its slot.
    #[inline(never)]
    fn write_tag(&mut self, o: &Obj) -> R {
        let class = o.body.class_name();
        match self.slot_of_class.get(class).copied() {
            None => {
                let schema = *self
                    .schemas
                    .get(class)
                    .ok_or_else(|| Error::invalid_model(format!("no schema for class {class}")))?;
                let len = u16::try_from(class.len())
                    .map_err(|_| Error::limit("class name exceeds the u16 length".into()))?;
                self.out.extend_from_slice(&W_NEW_CLASS.to_le_bytes());
                self.out.extend_from_slice(&schema.to_le_bytes());
                self.out.extend_from_slice(&len.to_le_bytes());
                self.out.extend_from_slice(class.as_bytes());
                let slot = self.take_slot()?;
                self.slot_of_class.insert(class, slot);
            }
            Some(c) => match u16::try_from(c).ok().filter(|&s| s < W_BIG) {
                Some(short) => {
                    self.out.extend_from_slice(&(0x8000 | short).to_le_bytes());
                }
                None => {
                    self.out.extend_from_slice(&W_BIG.to_le_bytes());
                    self.out
                        .extend_from_slice(&(DW_BIG_CLASS | c).to_le_bytes());
                }
            },
        }
        self.slots = self
            .slots
            .checked_add(1)
            .filter(|s| *s < DW_BIG_CLASS)
            .ok_or_else(|| Error::limit("the store map is full".into()))?;
        if self.slot_of_id.insert(o.id, self.slots).is_some() {
            return invalid_model(format!("object id {} is written twice", o.id));
        }
        Ok(())
    }

    /// Assign the next slot of the store map.
    fn take_slot(&mut self) -> R<u32> {
        self.slots = self
            .slots
            .checked_add(1)
            .ok_or_else(|| Error::limit("the store map is full".into()))?;
        Ok(self.slots)
    }

    /// An object held in place of a pointer, by a release whose stream
    /// writes its fields where a later release writes a pointer to it
    /// (§14, [`Release::camera_is_object`]): no tag, no store-map slot.
    /// Read, it gets an id of its own past every slot, so the model
    /// finds it as it finds an object; written, its body is written.
    ///
    /// Not inlined: its frame would be that of every layout that holds a
    /// camera.
    #[inline(never)]
    pub fn inline(&mut self, p: &mut Ptr, class: &'static str) -> R {
        let at = self.pos();
        if self.reading() {
            let (inlined, id) = (self.inlined.checked_add(1))
                .and_then(|n| Some((n, INLINE_IDS.checked_add(n)?)))
                .ok_or_else(|| Error::limit("too many objects read in place".into()))?;
            self.inlined = inlined;
            let mut body = Body::new(class)
                .ok_or_else(|| Error::damaged(format!("no layout for class {class} at {at:#x}")))?;
            self.reserve(OBJECT.saturating_add(body.boxed()))?;
            crate::stream_file::layout(self, &mut body)
                .map_err(|e| e.prefixed(&format!("{class} in place at {at:#x}: ")))?;
            if let Some(c) = self.collected.as_mut() {
                c.found.object(&body, id, at);
                c.records.insert(id, body);
                *p = Ptr::Ref(id);
            } else {
                *p = Ptr::New(Box::new(Obj { id, body }));
            }
            return Ok(());
        }
        if let Ptr::Ref(id) = p {
            if let Some(body) = self.pending.remove(id) {
                *p = Ptr::New(Box::new(Obj { id: *id, body }));
            }
        }
        match p {
            Ptr::New(o) if o.body.class_name() == class => {
                crate::stream_file::layout(self, &mut o.body)
                    .map_err(|e| e.prefixed(&format!("{class} in place: ")))
            }
            _ => Err(self.layout_err(format!("{class} in place at {at:#x} is not one"))),
        }
    }

    /// A counted list of pointers.
    pub fn ptrs(&mut self, v: &mut Vec<Ptr>) -> R {
        let n = self.count(v.len())?;
        if self.reading() {
            v.clear();
            // A count is only known to be honest once its elements are
            // there, so what is past the first allocation is taken as it
            // is added.
            let first = n.min(1 << 16);
            self.grow::<Ptr>(first)?;
            v.reserve(first);
            for k in 0..n {
                let mut p = Ptr::Null;
                self.ptr(&mut p)?;
                if k >= first {
                    self.grow::<Ptr>(1)?;
                }
                v.push(p);
            }
        } else {
            for p in v {
                self.ptr(p)?;
            }
        }
        Ok(())
    }

    /// A list of objects ended by a null pointer.
    pub fn ptrs_until_null(&mut self, v: &mut Vec<Ptr>) -> R {
        if self.reading() {
            v.clear();
            loop {
                let mut p = Ptr::Null;
                self.ptr(&mut p)?;
                if p == Ptr::Null {
                    return Ok(());
                }
                self.grow::<Ptr>(1)?;
                v.push(p);
            }
        }
        for p in v.iter_mut() {
            if *p == Ptr::Null {
                return Err(self.layout_err("a null pointer inside a null-terminated list".into()));
            }
            self.ptr(p)?;
        }
        self.out.extend_from_slice(&[0, 0]);
        Ok(())
    }
}

#[cfg(test)]
impl Ar<'_> {
    /// Nothing is covered, so every read is charged where it is made: the
    /// reference for a read that charges in runs.
    pub(crate) fn unbatched(mut self) -> Self {
        self.covered = &[];
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ErrorKind, ReadOptions};

    const FILE: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

    /// A budget with `left` units of work left of `left + 100`.
    fn budget(left: u64) -> Budget {
        let budget = ReadOptions::new().work(left + 100).budget();
        budget.charge(100).unwrap();
        budget
    }

    fn reader<'a>(d: &'a [u8], pos: usize, budget: &'a Budget) -> Ar<'a> {
        Ar::reader(d, pos, Release::R2017, budget)
    }

    /// Read fields of these lengths, the ones of 100 and more by `vec`.
    fn fields(ar: &mut Ar<'_>, lengths: &[usize]) -> R<Vec<u8>> {
        let mut read = Vec::new();
        for &n in lengths {
            let mut v = vec![0; n % 100];
            if n < 100 {
                ar.bytes(&mut v)?;
            } else {
                ar.vec(&mut v, n % 100)?;
            }
            read.extend(v);
        }
        Ok(read)
    }

    #[test]
    fn a_read_passes_at_its_cost_and_is_refused_one_unit_under() {
        for lengths in [&[4, 8, 2][..], &[4, 108, 2], &[4, 8, 102], &[114], &[14]] {
            let enough = budget(14);
            let mut ar = reader(&FILE, 0, &enough);
            assert_eq!(fields(&mut ar, lengths).unwrap(), &FILE[..14]);
            ar.settle();
            assert_eq!(enough.used().0, 114, "{lengths:?}");
            assert!(enough.check().is_ok());

            let short = budget(13);
            let mut ar = reader(&FILE, 0, &short);
            let refused = fields(&mut ar, lengths).unwrap_err();
            assert_eq!(refused.kind(), ErrorKind::Limit, "{lengths:?}");
            assert!(refused
                .to_string()
                .contains("the read passed its work limit of 113 units"));
            ar.settle();
            // The field refused is not charged, and those before it are.
            let last = lengths.last().unwrap() % 100;
            assert_eq!(short.used().0, 114 - last as u64, "{lengths:?}");
            assert_eq!(short.spent(), Some(crate::budget::Which::Work));
        }
    }

    #[test]
    fn a_reader_that_starts_inside_the_file_is_covered_from_there() {
        let b = budget(4);
        let mut ar = reader(&FILE, 10, &b);
        assert_eq!(fields(&mut ar, &[2, 2]).unwrap(), &FILE[10..14]);
        assert_eq!(fields(&mut ar, &[1]).unwrap_err().kind(), ErrorKind::Limit);
        ar.settle();
        assert_eq!(b.used().0, 104);
    }

    #[test]
    fn a_read_past_the_end_is_truncated_and_not_a_limit() {
        // Whatever is left: more than the file, its length, or less.
        for left in [100, 16, 14] {
            for lengths in [&[4, 10, 4][..], &[4, 10, 104]] {
                let b = budget(left);
                let mut ar = reader(&FILE, 0, &b);
                let e = fields(&mut ar, lengths).unwrap_err();
                assert_eq!(e.kind(), ErrorKind::Truncated, "{left} {lengths:?}");
                assert!(e.to_string().contains("stream ends at 0xe"), "{e}");
                ar.settle();
                assert_eq!(b.used().0, 114, "{left} {lengths:?}");
                assert!(b.check().is_ok());
            }
        }
    }

    #[test]
    fn settling_twice_charges_once() {
        let b = budget(16);
        let mut ar = reader(&FILE, 0, &b);
        fields(&mut ar, &[4]).unwrap();
        ar.settle();
        ar.settle();
        assert_eq!(b.used().0, 104);
        fields(&mut ar, &[2, 103, 1]).unwrap();
        ar.settle();
        assert_eq!(b.used().0, 110);
    }

    #[test]
    fn work_done_before_a_memory_stop_is_counted() {
        let b = ReadOptions::new().work(16).memory(3).budget();
        let mut ar = reader(&FILE, 0, &b);
        fields(&mut ar, &[6]).unwrap();
        let e = ar.grow::<u32>(1).unwrap_err();
        ar.settle();
        assert_eq!(b.used(), (6, 0));
        assert_eq!(b.check().unwrap_err().to_string(), e.to_string());
    }

    #[test]
    fn no_read_passes_after_a_refused_charge() {
        type Refuse = fn(&mut Ar<'_>) -> Error;
        // The memory of a list, the memory of a byte run, and work.
        let cases: [(u64, u64, Refuse); 3] = [
            (16, 3, |ar| ar.grow::<u32>(1).unwrap_err()),
            (16, 3, |ar| ar.vec(&mut Vec::new(), 4).unwrap_err()),
            (8, 100, |ar| ar.bytes(&mut [0; 4]).unwrap_err()),
        ];
        for (work, memory, refuse) in cases {
            let b = ReadOptions::new().work(work).memory(memory).budget();
            let mut ar = reader(&FILE, 0, &b);
            fields(&mut ar, &[6]).unwrap();
            let stop = refuse(&mut ar).to_string();
            ar.settle();
            let used = b.used();
            let e = fields(&mut ar, &[1]).unwrap_err();
            assert_eq!(e.to_string(), stop);
            ar.settle();
            assert_eq!(b.used(), used, "{stop}");
        }
    }

    #[test]
    fn a_reader_on_a_spent_budget_is_covered_nowhere() {
        // Stopped for memory, with all of the work left.
        let b = ReadOptions::new().work(16).memory(3).budget();
        let stop = b.reserve(4).unwrap_err().to_string();
        assert!(b.covered(&FILE, 0).is_empty());
        let mut ar = reader(&FILE, 0, &b);
        assert_eq!(fields(&mut ar, &[1]).unwrap_err().to_string(), stop);
        ar.settle();
        assert_eq!(b.used(), (0, 0));
    }

    #[test]
    fn a_slot_names_an_object_only_where_one_was_read() {
        let b = Budget::unlimited();
        let mut ar = reader(&FILE, 0, &b);
        ar.note_object(2, "CEdge").unwrap();
        ar.note_object(3, "CFace").unwrap();
        ar.note_object(5, "CEdge").unwrap();
        let classes: Vec<_> = (0..7).map(|slot| ar.class_of(slot)).collect();
        let (edge, face) = (Some("CEdge"), Some("CFace"));
        assert_eq!(classes, [None, None, edge, face, None, edge, None]);
        assert_eq!(ar.class_of(u32::MAX), None);
        assert!(ar.back_ref(3, 0).is_ok());
        assert!(ar.back_ref(4, 0).is_err());
    }
}
