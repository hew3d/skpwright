//! The private section of a JSON document: what a model read from a file
//! carries for a write that its public values do not hold.
//!
//! The section is bytes: the number of its format, a checksum of the rest, a
//! print of the building version's fingerprints, the roster of the document
//! it was written with, and the packed values. It is for the build that wrote
//! it; one that does not fit is ignored with a note.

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

use std::sync::LazyLock;

use crate::budget::Budget;
use crate::carried::{Carried, HeldLoops, Print};
use crate::constants::{ARCHIVE, STREAM, XML};
use crate::json_refs::Id;
use crate::pack::{Pack, Packer, Unpacker};
use crate::sip::Sip13;
use crate::{Error, RawModel};

/// The number of the section's format. It changes with the layout of the
/// packed values and with what any fingerprint among them covers; a test
/// loads two documents of this format to hold it.
pub(crate) const FORMAT: u32 = 1;

/// The labels of a document in order, with the lengths of its arrays.
pub(crate) struct Roster {
    count: u64,
    print: Sip13,
}

impl Default for Roster {
    fn default() -> Roster {
        Roster {
            count: 0,
            print: Sip13::new(),
        }
    }
}

impl Roster {
    /// The list of a kind starts, with that many elements.
    pub(crate) fn list(&mut self, id: Id, len: usize) {
        self.print.write(id.word().as_bytes());
        self.length(len);
    }

    pub(crate) fn label(&mut self, label: &str) {
        self.count = self.count.saturating_add(1);
        self.length(label.len());
        self.print.write(label.as_bytes());
    }

    pub(crate) fn length(&mut self, len: usize) {
        self.print.write_u64(len as u64);
    }

    fn header(&self) -> (u64, u64) {
        (self.count, self.print.finish())
    }
}

/// Tells apart two builds whose fingerprints of the same value can differ: by
/// how values print, and by the tables the carried constants name rows of.
static BUILD: LazyLock<u64> = LazyLock::new(|| {
    let probe = ("a \"b\"\n", 1.5f64, -0.0f64, Some(3u16), [1u8, 2]);
    // A constant's handling holds a function, whose address is no part.
    let functions = |text: String| -> String {
        let mut parts = text.split("At(0x");
        let first = parts.next().unwrap_or_default().to_string();
        parts.fold(first, |all, part| {
            let rest = part.trim_start_matches(|c: char| c.is_ascii_hexdigit());
            all + "At(" + rest
        })
    };
    let tables = (
        functions(format!("{ARCHIVE:?}")),
        functions(format!("{XML:?}")),
        functions(format!("{STREAM:?}")),
    );
    Print::of(&(probe, tables)).value()
});

fn checksum(bytes: &[u8]) -> u64 {
    let mut hash = Sip13::new();
    hash.write(bytes);
    hash.finish()
}

fn sealed(format: u32, build: u64, rest: &[u8]) -> Vec<u8> {
    let mut held = build.to_le_bytes().to_vec();
    held.extend(rest);
    let mut out = format.to_le_bytes().to_vec();
    out.extend(checksum(&held).to_le_bytes());
    out.extend(held);
    out
}

/// The carried loop marks of the faces, by run and face.
type Marks = Vec<(usize, usize, HeldLoops)>;

fn body(carried: &Carried, marks: &Marks) -> Vec<u8> {
    let mut p = Packer::default();
    carried.pack(&mut p);
    marks.pack(&mut p);
    p.out
}

/// The section of the packed values of the document with `roster`.
pub(crate) fn sealed_for(roster: &Roster, packed: &[u8]) -> Vec<u8> {
    let (count, print) = roster.header();
    let mut rest = count.to_le_bytes().to_vec();
    rest.extend(print.to_le_bytes());
    rest.extend(packed);
    sealed(FORMAT, *BUILD, &rest)
}

/// The section of a model, or nothing where it carries nothing.
pub(crate) fn section(raw: &RawModel, roster: &Roster) -> Option<Vec<u8>> {
    let mut marks = Marks::new();
    for (r, run) in raw.geometry.iter().enumerate() {
        let held = run.mesh.faces.iter().enumerate();
        let held = held.filter(|(_, f)| f.held.is_some());
        marks.extend(held.map(|(i, f)| (r, i, f.held)));
    }
    let packed = body(&raw.carried, &marks);
    if packed == body(&Carried::default(), &Marks::new()) {
        return None;
    }
    Some(sealed_for(roster, &packed))
}

const DAMAGED: &str = "the carried section is damaged";

/// The values of a section, or why it is ignored.
pub(crate) type Opened = Result<Held, &'static str>;

/// The values of a section, not yet of a model.
pub(crate) struct Held {
    carried: Carried,
    marks: Marks,
}

impl Held {
    /// The greatest persistent id among the values, 0 for none.
    pub(crate) fn greatest_pid(&self) -> u32 {
        self.pids().max().unwrap_or(0)
    }

    /// The persistent ids among the values.
    pub(crate) fn pids(&self) -> impl Iterator<Item = u32> + '_ {
        let edges = self.carried.endless_edges().map(|e| e.pid);
        edges.chain(self.carried.definition_layer_ids())
    }

    /// Put the values into `raw`, the model of the document they were read
    /// from. The text says why they were ignored instead.
    pub(crate) fn restore(self, raw: &mut RawModel) -> Option<&'static str> {
        if self.carried.check_positions(raw).is_err() {
            return Some(DAMAGED);
        }
        raw.carried = self.carried;
        for (run, face, held) in self.marks {
            let run = raw.geometry.get_mut(run);
            if let Some(face) = run.and_then(|r| r.mesh.faces.get_mut(face)) {
                face.held = held;
            }
        }
        None
    }
}

/// The values of `section`, which came with the document that has `roster`.
pub(crate) fn open(section: &[u8], roster: &Roster, budget: &Budget) -> Result<Opened, Error> {
    // The checksum, and the bytes the values are read from.
    budget.charge(section.len())?;
    let Some((format, rest)) = section.split_first_chunk::<4>() else {
        return Ok(Err(DAMAGED));
    };
    if u32::from_le_bytes(*format) != FORMAT {
        return Ok(Err(
            "the carried section has a format number this version does not read",
        ));
    }
    let Some((sum, held)) = rest.split_first_chunk::<8>() else {
        return Ok(Err(DAMAGED));
    };
    if u64::from_le_bytes(*sum) != checksum(held) {
        return Ok(Err(DAMAGED));
    }
    let word = |bytes: &[u8; 8]| u64::from_le_bytes(*bytes);
    let Some((build, rest)) = held.split_first_chunk::<8>() else {
        return Ok(Err(DAMAGED));
    };
    if word(build) != *BUILD {
        return Ok(Err(
            "the carried section was written by another build, whose fingerprints differ",
        ));
    }
    let Some((count, rest)) = rest.split_first_chunk::<8>() else {
        return Ok(Err(DAMAGED));
    };
    let Some((print, rest)) = rest.split_first_chunk::<8>() else {
        return Ok(Err(DAMAGED));
    };
    if (word(count), word(print)) != roster.header() {
        return Ok(Err(
            "the carried section was written for other elements: one was added, removed, moved \
             or given another label",
        ));
    }
    let mut u = Unpacker::new(rest, budget);
    let read = Carried::unpack(&mut u).and_then(|c| Some((c, Marks::unpack(&mut u)?)));
    // A value that did not fit the limits is no damage.
    budget.check()?;
    let Some((carried, marks)) = read.filter(|_| u.done()) else {
        return Ok(Err(DAMAGED));
    };
    Ok(Ok(Held { carried, marks }))
}

/// `json` with the section `change` makes of its own.
#[cfg(feature = "unstable")]
fn changed(json: &str, change: impl Fn(&[u8]) -> Option<Vec<u8>>) -> String {
    let found = || {
        let (before, rest) = json.rsplit_once("\"carried\":\"")?;
        let (section, after) = rest.split_once('"')?;
        let section = change(&crate::features::unbase64(section)?)?;
        let section = crate::features::base64(&section);
        Some(format!("{before}\"carried\":\"{section}\"{after}"))
    };
    found().unwrap_or_else(|| json.to_string())
}

/// For tests: `json` with its carried section marked as written by a build
/// with another build print, the section otherwise sound.
#[cfg(feature = "unstable")]
pub fn section_with_other_build_print(json: &str) -> String {
    changed(json, |section| {
        let (_, rest) = section.split_first_chunk::<20>()?;
        Some(sealed(FORMAT, !*BUILD, rest))
    })
}

/// For tests: `json` with its carried section marked as another format
/// number, the section otherwise sound.
#[cfg(feature = "unstable")]
pub fn section_with_other_format(json: &str) -> String {
    changed(json, |section| {
        let (_, rest) = section.split_first_chunk::<20>()?;
        Some(sealed(FORMAT.wrapping_add(1), *BUILD, rest))
    })
}
