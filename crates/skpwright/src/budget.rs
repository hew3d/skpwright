//! The limits of a read: the public [`ReadOptions`] and the [`Budget`] a
//! read is charged to.
//!
//! An entry function makes one budget and every stage of the read borrows
//! it, so a file cannot spend a limit once per stage. A charge that would
//! pass a limit is refused, and so is every charge after it: the stop is
//! sticky. A function with an error channel returns the error; one without
//! ends its loop and returns what it has. Either way each boundary between
//! two stages calls [`Budget::check`] before it looks at what the stage
//! gave, so that a spent budget is never taken for damage or for absence,
//! and no fallback reader starts after it.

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

use std::cell::Cell;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::model::Error;
use crate::{detect_container, Container};

/// Limits on one read and on the work that follows it.
///
/// A limit counts work or memory, not time: a file counts the same on
/// every run and on every machine of the same word size. Memory is counted
/// from the sizes of the library's types, so a 32-bit build counts less
/// than a 64-bit one for the same file. A read that would pass a limit is
/// refused with
/// [`ErrorKind::Limit`](crate::ErrorKind::Limit) and gives no partial
/// model. A limit of 0 refuses every file a call
/// has to read (`inspect_with` of a stream file reads only its header and
/// still answers), `u64::MAX` is no limit, and a limit may be set above
/// the default.
///
/// A [`Model`](crate::Model) and a [`Document`](crate::Document) keep the
/// options they were read with, and their `clone` keeps them too.
/// [`Document::model`](crate::Document::model) reads again, under the
/// document's limits.
///
/// Bytes that [`detect_container`](crate::detect_container) does not know
/// are [`ErrorKind::NotSketchUp`](crate::ErrorKind::NotSketchUp) under any
/// limit: that is decided before anything is charged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadOptions {
    work: u64,
    memory: u64,
}

impl ReadOptions {
    /// The work limit of [`new`](Self::new), in units: 2^34. The largest
    /// value measured on a real file is 1.16e9.
    pub const DEFAULT_WORK: u64 = 1 << 34;
    /// The memory limit of [`new`](Self::new), in bytes: 2^36 (64 GiB),
    /// and 8 GiB on a 32-bit target, `wasm32` included. The largest value
    /// measured on a real file is 7.25e9.
    ///
    /// The default bounds a read; it does not protect a machine with less
    /// memory than the limit. A service that takes untrusted files sets
    /// its own through [`ReadOptions`].
    #[cfg(not(target_pointer_width = "32"))]
    pub const DEFAULT_MEMORY: u64 = 1 << 36;
    /// The memory limit of [`new`](Self::new), in bytes: 2^36 (64 GiB),
    /// and 8 GiB on a 32-bit target, `wasm32` included. The largest value
    /// measured on a real file is 7.25e9.
    ///
    /// The default bounds a read; it does not protect a machine with less
    /// memory than the limit. A service that takes untrusted files sets
    /// its own through [`ReadOptions`].
    #[cfg(target_pointer_width = "32")]
    pub const DEFAULT_MEMORY: u64 = 8 << 30;

    /// The default limits.
    pub fn new() -> ReadOptions {
        ReadOptions {
            work: Self::DEFAULT_WORK,
            memory: Self::DEFAULT_MEMORY,
        }
    }

    /// Allow `units` of work. A unit is one small bounded step: a byte
    /// read, an object visited, one turn of an inner loop.
    pub fn work(mut self, units: u64) -> ReadOptions {
        self.work = units;
        self
    }

    /// Allow `bytes` of memory, counted as it is asked for: nothing is
    /// given back when a part of it is freed.
    pub fn memory(mut self, bytes: u64) -> ReadOptions {
        self.memory = bytes;
        self
    }

    /// The work limit, in units.
    pub fn work_limit(&self) -> u64 {
        self.work
    }

    /// The memory limit, in bytes.
    pub fn memory_limit(&self) -> u64 {
        self.memory
    }

    /// A budget of these limits, nothing of it used.
    pub(crate) fn budget(&self) -> Budget {
        Budget {
            work: Counter::of(self.work),
            memory: Counter::of(self.memory),
            spent: Cell::new(None),
        }
    }
}

impl Default for ReadOptions {
    fn default() -> ReadOptions {
        ReadOptions::new()
    }
}

/// Which limit a read passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Which {
    Work,
    Memory,
}

#[derive(Debug)]
struct Counter {
    used: Cell<u64>,
    limit: u64,
}

impl Counter {
    fn of(limit: u64) -> Counter {
        Counter {
            used: Cell::new(0),
            limit,
        }
    }

    /// Whether `n` more would pass [`add`](Self::add).
    #[inline]
    fn has(&self, n: u64) -> bool {
        self.used.get().saturating_add(n) <= self.limit
    }

    /// Add `n`, or change nothing and give `false` where that would pass
    /// the limit. The sum saturates, so a limit of `u64::MAX` never fails.
    #[inline]
    fn add(&self, n: u64) -> bool {
        let held = self.has(n);
        if held {
            self.used.set(self.used.get().saturating_add(n));
        }
        held
    }
}

/// The most bytes one write makes by repeating what the model holds once.
/// The largest value measured on a real file is 635,891.
pub(crate) const DEFAULT_REPEATED: u64 = 256 << 20;

/// The bytes a write has made by repeating what the model holds once: a
/// name, a text or a list of entities that many owners share. A file can
/// share a long value among many small owners, so the written file, and the
/// document a writer builds first, can be larger than the model by any
/// factor. A write charges each copy past the first before it makes it.
///
/// As with a [`Budget`], the stop is sticky: a function without an error
/// channel makes no more copies, and its caller calls [`check`](Self::check).
#[derive(Debug)]
pub(crate) struct Repeats {
    bytes: Counter,
    spent: Cell<bool>,
}

impl Repeats {
    pub(crate) fn new() -> Repeats {
        Repeats {
            bytes: Counter::of(DEFAULT_REPEATED),
            spent: Cell::new(false),
        }
    }

    /// Take `copies` more copies of `size` bytes.
    pub(crate) fn charge(&self, copies: usize, size: usize) -> Result<(), Error> {
        let bytes = (copies as u64).saturating_mul(size as u64);
        if !self.spent.get() && self.bytes.add(bytes) {
            return Ok(());
        }
        self.spent.set(true);
        self.check()
    }

    /// The error of the limit, if it was passed.
    pub(crate) fn check(&self) -> Result<(), Error> {
        if self.spent.get() {
            return Err(Error::limit(format!(
                "the write passed its limit of {} bytes repeated from shared values",
                self.bytes.limit
            )));
        }
        Ok(())
    }

    /// The bytes charged.
    #[cfg(test)]
    pub(crate) fn used(&self) -> u64 {
        self.bytes.used.get()
    }
}

/// What is left of the limits of one read, borrowed by every stage of it.
#[derive(Debug)]
pub(crate) struct Budget {
    work: Counter,
    memory: Counter,
    spent: Cell<Option<Which>>,
}

impl Budget {
    /// A budget with no limit, which still counts.
    pub(crate) fn unlimited() -> Budget {
        ReadOptions::new().work(u64::MAX).memory(u64::MAX).budget()
    }

    /// Take `units` of work.
    #[inline]
    pub(crate) fn charge(&self, units: usize) -> Result<(), Error> {
        if self.spent.get().is_none() && self.work.add(units as u64) {
            return Ok(());
        }
        Err(self.stop(Which::Work))
    }

    /// The start of `d` that a reader at `pos` may read before the work
    /// limit is looked at again, at one unit a byte. It holds while nothing
    /// else is charged to this budget; what was read of it is counted with
    /// [`settle`](Self::settle).
    pub(crate) fn covered<'d>(&self, d: &'d [u8], pos: usize) -> &'d [u8] {
        let left = match self.spent.get() {
            None => self.work.limit.saturating_sub(self.work.used.get()),
            Some(_) => return &[],
        };
        let left = usize::try_from(left).unwrap_or(usize::MAX);
        d.get(..pos.saturating_add(left)).unwrap_or(d)
    }

    /// Count `units` of work done inside what [`covered`](Self::covered)
    /// gave. They fit the limit, so nothing is refused, and they count
    /// after a stop too: they were done before it.
    pub(crate) fn settle(&self, units: usize) {
        let units = units as u64;
        debug_assert!(self.work.has(units), "settled work passes the limit");
        self.work
            .used
            .set(self.work.used.get().saturating_add(units));
    }

    /// Take `bytes` of memory, before they are allocated.
    #[inline]
    pub(crate) fn reserve(&self, bytes: usize) -> Result<(), Error> {
        if self.spent.get().is_none() && self.memory.add(bytes as u64) {
            return Ok(());
        }
        Err(self.stop(Which::Memory))
    }

    /// Take `memory` bytes and `work` units together, for what is counted
    /// before any of it is made. Either may be more than a `usize` holds.
    pub(crate) fn take(&self, work: u64, memory: u64) -> Result<(), Error> {
        if self.spent.get().is_none() {
            if !self.memory.add(memory) {
                return Err(self.stop(Which::Memory));
            }
            if self.work.add(work) {
                return Ok(());
            }
        }
        Err(self.stop(Which::Work))
    }

    /// Whether [`take`](Self::take) of these would pass.
    pub(crate) fn holds(&self, work: u64, memory: u64) -> bool {
        self.spent.get().is_none() && self.work.has(work) && self.memory.has(memory)
    }

    /// Take the work and the memory of a copy of `bytes`.
    #[inline]
    pub(crate) fn copy(&self, bytes: usize) -> Result<(), Error> {
        self.charge(bytes)?;
        self.reserve(bytes)
    }

    /// Take the memory of `n` values of `T`.
    #[inline]
    pub(crate) fn reserve_of<T>(&self, n: usize) -> Result<(), Error> {
        self.reserve(n.saturating_mul(std::mem::size_of::<T>()))
    }

    /// Set the flag, unless an earlier charge did.
    #[cold]
    #[inline(never)]
    pub(crate) fn stop(&self, which: Which) -> Error {
        let which = self.spent.get().unwrap_or(which);
        self.spent.set(Some(which));
        self.error(which)
    }

    fn error(&self, which: Which) -> Error {
        let (name, limit, unit) = match which {
            Which::Work => ("work", self.work.limit, "units"),
            Which::Memory => ("memory", self.memory.limit, "bytes"),
        };
        Error::limit(format!(
            "the read passed its {name} limit of {limit} {unit}"
        ))
    }

    /// The work limit, in units.
    pub(crate) fn work_limit(&self) -> u64 {
        self.work.limit
    }

    /// The memory that may still be taken, in bytes.
    fn memory_left(&self) -> u64 {
        self.memory.limit.saturating_sub(self.memory.used.get())
    }

    /// The limit passed, if one was.
    pub(crate) fn spent(&self) -> Option<Which> {
        self.spent.get()
    }

    /// The boundary between two stages: the error of the limit passed, if
    /// one was.
    pub(crate) fn check(&self) -> Result<(), Error> {
        match self.spent() {
            None => Ok(()),
            Some(which) => Err(self.error(which)),
        }
    }

    /// The work and the memory used.
    pub(crate) fn used(&self) -> (u64, u64) {
        (self.work.used.get(), self.memory.used.get())
    }
}

/// The bytes a `BTreeMap` of `n` entries allocates, at most. A node has room
/// for 11 entries, and each but the root holds 5 at least; an inner node also
/// holds the addresses of those below it.
pub(crate) fn tree_bytes<K, V>(n: usize) -> usize {
    use std::mem::size_of;
    let nodes = match n {
        0 => 0,
        1..=11 => 1,
        n => n.saturating_add(4) / 5,
    };
    let entry = size_of::<K>().saturating_add(size_of::<V>());
    let links = 14usize.saturating_mul(size_of::<usize>());
    nodes.saturating_mul(entry.saturating_mul(11).saturating_add(links))
}

/// The bytes a `HashMap` made for `n` entries allocates, at most: its places
/// are a power of two, an eighth of them free, with a byte beside each.
pub(crate) fn table_bytes<K, V>(n: usize) -> usize {
    let places = match n {
        0 => return 0,
        1..=14 => 16,
        n => (n.saturating_mul(8) / 7).saturating_add(1),
    };
    let places = places.checked_next_power_of_two().unwrap_or(usize::MAX);
    let place = std::mem::size_of::<(K, V)>().saturating_add(1);
    places.saturating_mul(place).saturating_add(64)
}

/// The bytes of the file at `path`, their length taken from the memory of
/// `budget`. A file longer than what is left is not read.
pub(crate) fn read_file(path: &Path, budget: &Budget) -> Result<Vec<u8>, Error> {
    /// Enough to tell the container of any file.
    const HEAD: u64 = 64 << 10;
    let io = |e: std::io::Error| Error::io(&e);
    let mut file = File::open(path).map_err(io)?;
    let left = budget.memory_left();
    let length = file.metadata().map_err(io)?.len();
    let mut d = Vec::new();
    if length <= left {
        let length = usize::try_from(length).unwrap_or(usize::MAX);
        d.try_reserve_exact(length)
            .map_err(|_| io(std::io::ErrorKind::OutOfMemory.into()))?;
        // What the file system says can be short of what a file gives.
        (&mut file)
            .take(left.saturating_add(1))
            .read_to_end(&mut d)
            .map_err(io)?;
        if d.len() as u64 <= left {
            budget.reserve(d.len())?;
            return Ok(d);
        }
    } else {
        file.take(HEAD).read_to_end(&mut d).map_err(io)?;
    }
    if detect_container(&d) == Container::Unknown {
        return Err(Error::not_sketchup("not a SketchUp .skp file".into()));
    }
    Err(budget.stop(Which::Memory))
}

/// A budget with no limit for a test that makes a reader by hand. It is
/// leaked, so the reader can be returned from a helper.
#[cfg(test)]
pub(crate) fn unlimited() -> &'static Budget {
    Box::leak(Box::new(Budget::unlimited()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(s: Result<(), Error>) -> String {
        s.unwrap_err().to_string()
    }

    #[test]
    fn a_limit_is_reached_and_not_passed() {
        let b = ReadOptions::new().work(3).memory(8).budget();
        assert!(b.charge(3).is_ok());
        assert!(b.reserve(8).is_ok());
        assert!(b.check().is_ok());
        assert_eq!(b.used(), (3, 8));
        assert!(message(b.reserve(1)).contains("passed its memory limit of 8 bytes"));
        assert_eq!(b.used(), (3, 8));
    }

    #[test]
    fn the_first_stop_stays() {
        let b = ReadOptions::new().work(3).memory(8).budget();
        assert!(b.charge(4).is_err());
        assert_eq!(b.spent(), Some(Which::Work));
        // Nothing passes after it, whatever is left, and the limit named
        // stays the first.
        for later in [b.charge(0), b.charge(1), b.reserve(1), b.check()] {
            assert!(message(later).contains("passed its work limit of 3 units"));
        }
        assert_eq!(b.used(), (0, 0));
    }

    #[test]
    fn no_limit_never_stops() {
        let b = Budget::unlimited();
        for _ in 0..3 {
            assert!(b.charge(usize::MAX).is_ok());
            assert!(b.reserve_of::<[u64; 4]>(usize::MAX).is_ok());
        }
        assert!(b.check().is_ok());
        assert_eq!(b.used().0, u64::MAX);
    }
}
