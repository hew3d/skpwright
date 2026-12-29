//! The lossless 2026 document (`docs/WRITING.md`): a `.skp` file held as
//! its header bytes plus every archive entry, with `model.dat` available
//! as an editable record tree. `open` then `write` returns the bytes
//! read; an edited document is written with the original DEFLATE stream
//! of each untouched entry and the zlib-exact encoder for the rest.
//! `model` reads the same [`Model`] as [`Model::parse`].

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

use crate::archive_tree::Record;
use crate::budget::Budget;
use crate::model::Error;
use crate::zip::{self, Entries, OutEntry};
use crate::Note;
use crate::RawModel;
use std::collections::HashMap;

/// The bytes before the archive of every observed archive-container file: the two
/// string records, then `VFF`, u16 8, u16 1, the u16 revision (§16.27;
/// 17 here, set by [`ArchiveDocument::blank`]) and the integrity word (§16.1).
const HEADER_MAGIC: [u8; 9] = [0x56, 0x46, 0x46, 0x08, 0x00, 0x01, 0x00, 0x11, 0x00];

/// One archive entry: its decoded content, and the original compressed
/// stream while the content is untouched.
#[derive(Debug, Clone)]
struct Entry {
    name: String,
    /// General-purpose flags: `0x6` for level-1 entries, `0x0` for stored.
    flags: u16,
    content: Vec<u8>,
    raw: Option<Vec<u8>>,
}

/// The flags (and so the zlib level) SketchUp uses for an entry name:
/// fastest (`0x6`, level 1) for `.dat` and `.xml`, normal (`0x0`, level 0)
/// for everything else.
pub(crate) fn flags_for(name: &str) -> u16 {
    match name
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("xml") if name.starts_with("environments/") => 0x0,
        Some("xml") if name.starts_with("hatchpatterns/") => 0x2,
        Some("dat" | "xml") => 0x6,
        _ => 0x0,
    }
}

fn level_of(flags: u16) -> u8 {
    match flags & 0x6 {
        0x6 => 1,
        0x2 => 9,
        _ => 0,
    }
}

/// Whether the flags name a zlib level the encoder does not reproduce:
/// `0x4`, which no file seen uses (`0x2`, level 9, is reproduced). Such an
/// entry is carried as the original stream.
fn unreproduced(flags: u16) -> bool {
    flags & 0x6 == 0x4
}

/// The place of the first entry of each name.
fn places_of(entries: &[Entry]) -> HashMap<String, usize> {
    let mut places = HashMap::new();
    for (at, e) in entries.iter().enumerate() {
        places.entry(e.name.clone()).or_insert(at);
    }
    places
}

/// A SketchUp 2026 file, losslessly.
#[derive(Debug, Clone)]
pub struct ArchiveDocument {
    header: Vec<u8>,
    version: String,
    entries: Vec<Entry>,
    /// The place in `entries` of the first entry of each name.
    places: HashMap<String, usize>,
    pub(crate) notes: Vec<Note>,
    /// An entry was added, replaced or removed, so the header's integrity
    /// word (§16.1) no longer matches and [`write`](Self::write) computes
    /// it anew.
    edited: bool,
    /// The length of the earlier copy that was not read
    /// ([`Diagnostic::EarlierCopy`](crate::Diagnostic::EarlierCopy)), or 0.
    earlier: usize,
    /// The bytes the document was opened from (its last copy), returned
    /// by [`write`](Self::write) until the first edit or
    /// [`repack`](Self::repack).
    source: Option<Vec<u8>>,
}

impl ArchiveDocument {
    /// Open an archive-container file's bytes. Refuses what the reader refuses: no
    /// archive, a missing `model.dat`, or an entry that fails its CRC-32.
    pub fn open(d: &[u8]) -> Result<ArchiveDocument, Error> {
        Self::open_within(d, &crate::ReadOptions::new().budget())
    }

    /// [`open`](Self::open) within the limits of `options`.
    pub fn open_with(d: &[u8], options: &crate::ReadOptions) -> Result<ArchiveDocument, Error> {
        Self::open_within(d, &options.budget())
    }

    /// [`open`](Self::open), charged to `budget`.
    pub(crate) fn open_within(d: &[u8], budget: &Budget) -> Result<ArchiveDocument, Error> {
        if crate::detect_container(d) != crate::Container::Archive {
            return Err(Error::not_sketchup("not a 2026 .skp container".into()));
        }
        budget.charge(d.len())?;
        let earlier = crate::ctx::last_copy(d);
        let malformed = || Error::damaged("malformed .skp header".into());
        let d = d.get(earlier..).ok_or_else(malformed)?;
        let (version, _) = crate::header_info(d).ok_or_else(malformed)?;
        let no_zip = || Error::damaged("no ZIP archive after the header".into());
        let start = crate::ctx::zip_start(d).ok_or_else(no_zip)?;
        let header = d.get(..start).ok_or_else(no_zip)?;
        let zip = zip::Archive::open(d, start, budget)?;
        // The copies of the header and of the source.
        budget.reserve(start.saturating_add(d.len()))?;
        budget.reserve_of::<Entry>(zip.entries.len())?;
        let mut entries = Vec::with_capacity(zip.entries.len());
        for e in &zip.entries {
            let content = zip.read_entry(e)?;
            // The original stream is reused only when it is DEFLATE, the
            // one method the writer declares; a stored entry (method 0)
            // is re-encoded from its content.
            let raw = (e.method() == 8).then(|| zip.raw(e));
            budget.reserve(e.name.len().saturating_add(raw.map_or(0, <[u8]>::len)))?;
            let raw = raw.map(<[u8]>::to_vec);
            entries.push(Entry {
                name: e.name.clone(),
                flags: e.flags(),
                content,
                raw,
            });
        }
        if !entries.iter().any(|e| e.name == "model.dat") {
            return Err(Error::damaged("2026 container without model.dat".into()));
        }
        for e in &entries {
            budget.reserve(
                e.name
                    .len()
                    .saturating_add(std::mem::size_of::<(String, usize)>()),
            )?;
        }
        let places = places_of(&entries);
        Ok(ArchiveDocument {
            header: header.to_vec(),
            version,
            entries,
            places,
            notes: (earlier > 0)
                .then(|| crate::earlier_copy_note(earlier))
                .into_iter()
                .collect(),
            edited: false,
            earlier,
            source: Some(d.to_vec()),
        })
    }

    /// [`open`](Self::open) from a path.
    pub fn read(path: impl AsRef<std::path::Path>) -> Result<ArchiveDocument, Error> {
        let d = std::fs::read(path).map_err(|e| Error::io(&e))?;
        ArchiveDocument::open(&d)
    }

    /// A new, empty document with the standard header for `version`
    /// (e.g. `{26.2.0}`) and `revision`, and no entries; the authoring
    /// path fills it.
    pub(crate) fn blank(version: &str, revision: crate::Revision) -> ArchiveDocument {
        let mut header = Vec::new();
        for s in ["SketchUp Model", version] {
            let [length, ..] = s.encode_utf16().count().to_le_bytes();
            header.extend([0xFF, 0xFE, 0xFF, length]);
            header.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
        }
        let [magic @ .., _, _] = HEADER_MAGIC;
        header.extend(magic);
        header.extend(revision.number().to_le_bytes());
        header.extend(crate::env::random_bytes());
        ArchiveDocument {
            header,
            version: version.to_string(),
            entries: Vec::new(),
            places: HashMap::new(),
            notes: Vec::new(),
            edited: true,
            earlier: 0,
            source: None,
        }
    }

    /// The header's version string, e.g. `{26.2.0}`.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The model revision (§16.27): `0x74` of `meta/meta.dat`, else the
    /// header's revision byte; `None` when the file holds neither. The
    /// value is the file's own, a revision newer than
    /// [`Revision::NEWEST`](crate::Revision::NEWEST) included (the
    /// [`model`](Self::model) reads such a file as the newest). Edits keep
    /// it: none of the in-place setters adds a feature of a newer revision.
    pub fn revision(&self) -> Option<crate::Revision> {
        self.entry("meta/meta.dat")
            .and_then(|m| {
                let budget = crate::ReadOptions::new().budget();
                let meta = crate::revision::read_meta(m, &budget).0;
                // Past a limit the header answers.
                budget.check().ok()?;
                meta.revision
            })
            .or_else(|| crate::revision::header_revision(&self.header).map(u16::from))
            .map(crate::Revision)
    }

    /// Anything the parse had to work around (a listed container that did
    /// not tile); empty on every corpus file.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Entry names in archive order.
    pub fn entry_names(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.name.as_str()).collect()
    }

    /// An entry's decoded bytes.
    pub fn entry(&self, name: &str) -> Option<&[u8]> {
        let e = self.entries.get(*self.places.get(name)?)?;
        Some(&e.content)
    }

    /// The name and the decoded bytes of the entry at `at` of
    /// [`entry_names`](Self::entry_names).
    pub(crate) fn entry_at(&self, at: usize) -> Option<(&str, &[u8])> {
        let e = self.entries.get(at)?;
        Some((&e.name, &e.content))
    }

    /// Replace an entry's content, or add the entry. A new entry goes
    /// before `model.dat`, which SketchUp writes last.
    pub fn set_entry(&mut self, name: &str, content: Vec<u8>) {
        if let Some(&at) = self.places.get(name) {
            self.set_entry_at(at, content);
            return;
        }
        self.source = None;
        self.edited = true;
        let e = Entry {
            name: name.to_string(),
            flags: flags_for(name),
            content,
            raw: None,
        };
        let at = match self.places.get("model.dat") {
            Some(&at) => at,
            None => self.entries.len(),
        };
        self.entries.insert(at, e);
        // The new entry and those it moved up, `model.dat` alone in a
        // document this crate made.
        let moved = self.entries.iter().enumerate().skip(at.saturating_add(1));
        for (i, e) in moved.rev() {
            if self.places.get(&e.name) == i.checked_sub(1).as_ref() {
                self.places.insert(e.name.clone(), i);
            }
        }
        self.places.insert(name.to_string(), at);
    }

    /// Replace the content of the entry at `at` of
    /// [`entry_names`](Self::entry_names), if there is one.
    pub(crate) fn set_entry_at(&mut self, at: usize, content: Vec<u8>) {
        self.source = None;
        let Some(e) = self.entries.get_mut(at) else {
            return;
        };
        if e.content != content {
            self.edited = true;
            e.content = content;
            e.raw = None;
            if unreproduced(e.flags) {
                e.flags = flags_for(&e.name);
            }
        }
    }

    /// Remove an entry; `true` when it existed.
    pub fn remove_entry(&mut self, name: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.name != name);
        if before != self.entries.len() {
            self.places = places_of(&self.entries);
        }
        let removed = before != self.entries.len();
        self.edited |= removed;
        if removed {
            self.source = None;
        }
        removed
    }

    /// The `model.dat` record tree.
    pub fn tree(&mut self) -> Result<Record, Error> {
        let dat = self
            .entry("model.dat")
            .ok_or_else(|| Error::damaged("2026 container without model.dat".into()))?;
        let mut notes = Vec::new();
        let tree = Record::parse_model_dat(dat, &mut notes)?;
        self.notes = notes;
        Ok(tree)
    }

    /// Replace `model.dat` with the serialization of `root`.
    pub fn set_tree(&mut self, root: &Record) {
        self.set_entry("model.dat", root.to_bytes());
    }

    /// Forget every original compressed stream, so that [`write`](Self::write)
    /// re-encodes every entry from its content.
    ///
    /// An entry whose level the encoder does not reproduce (see
    /// [`carried_streams`](Self::carried_streams)) keeps its original
    /// stream: it has no other faithful encoding.
    pub fn repack(&mut self) {
        self.source = None;
        for e in &mut self.entries {
            if !unreproduced(e.flags) {
                e.raw = None;
            }
        }
    }

    /// The file's bytes: those it was opened from while nothing is
    /// edited, else the header and an archive laid out as SketchUp writes
    /// one. Fails only past the ZIP32 limits (an entry or the archive
    /// over 4 GiB, more than 65,535 entries).
    pub fn write(&self) -> Result<Vec<u8>, Error> {
        match &self.source {
            Some(source) => Ok(source.clone()),
            None => self.rebuild(),
        }
    }

    /// The header and the archive written from the entries, whether or not
    /// anything is edited.
    fn rebuild(&self) -> Result<Vec<u8>, Error> {
        let mut streams: Vec<(u32, Vec<u8>)> = Vec::with_capacity(self.entries.len());
        for e in &self.entries {
            let crc = zip::crc32(&e.content);
            let compressed = match &e.raw {
                Some(raw) => raw.clone(),
                None => crate::deflate::compress(&e.content, level_of(e.flags)),
            };
            streams.push((crc, compressed));
        }
        let out_entries: Vec<OutEntry<'_>> = self
            .entries
            .iter()
            .zip(&streams)
            .map(|(e, (crc, c))| OutEntry {
                name: &e.name,
                flags: e.flags,
                crc32: *crc,
                size: e.content.len(),
                compressed: c,
            })
            .collect();
        let mut out = self.header.clone();
        // A header without the `VFF` block holds no word to write; the
        // layout of the bytes between the tag and the word is free.
        if self.edited && has_word_block(&self.header) {
            let crcs: Vec<u32> = streams.iter().map(|(c, _)| *c).collect();
            if let Some(w) = self.integrity_word(&crcs) {
                if let Some(word) = out.last_chunk_mut::<4>() {
                    *word = w.to_le_bytes();
                }
            }
        }
        out.extend(zip::write_archive(&out_entries).map_err(Error::limit)?);
        Ok(out)
    }

    /// The header's integrity word (§16.15): the CRC-32 of a table of
    /// 32-bit words, one per entry in archive order, the even entries'
    /// first, then the odd. An even entry's word is the CRC-32 of its
    /// content inverted; an odd entry's is that CRC-32 less 42.
    fn integrity_word(&self, crcs: &[u32]) -> Option<u32> {
        let even = crcs.iter().step_by(2).map(|&c| !c);
        let odd = crcs.iter().skip(1).step_by(2).map(|&c| c.wrapping_sub(42));
        let table: Vec<u8> = even.chain(odd).flat_map(u32::to_le_bytes).collect();
        Some(zip::crc32(&table))
    }

    /// [`write`](Self::write) to a path.
    pub fn write_to(&self, path: impl AsRef<std::path::Path>) -> Result<(), Error> {
        std::fs::write(path, self.write()?).map_err(|e| Error::io(&e))
    }

    /// Check the document against `file`, the bytes it was opened from:
    /// the header and an archive written from the entries, as
    /// [`write`](Self::write) lays out an edited document, must give the
    /// file (another writer's layout does not), and
    /// `model.dat` must read as a record tree (§16.2) that serializes to
    /// the entry it was read from, with every container tiling as
    /// records. An error names the first thing that does not fit.
    pub fn verify(&self, file: &[u8]) -> Result<(), Error> {
        self.verify_within(file, &Budget::unlimited())
    }

    /// [`verify`](Self::verify), the read of `model.dat` charged to
    /// `budget`.
    pub(crate) fn verify_within(&self, file: &[u8], budget: &Budget) -> Result<(), Error> {
        let file = file
            .get(crate::ctx::last_copy(file)..)
            .ok_or_else(|| Error::damaged("malformed .skp header".into()))?;
        let written = self.rebuild()?;
        if written != file {
            let at = written
                .iter()
                .zip(file)
                .position(|(a, b)| a != b)
                .unwrap_or(written.len().min(file.len()));
            return Err(Error::damaged(format!(
                "the file does not reproduce from its archive: first difference at {at:#x}"
            )));
        }
        let dat = self
            .entry("model.dat")
            .ok_or_else(|| Error::damaged("2026 container without model.dat".into()))?;
        let mut notes = Vec::new();
        let tree = Record::parse_model_dat_within(dat, &mut notes, budget)?;
        if let Some(note) = notes.first() {
            return Err(Error::damaged(note.message().to_string()));
        }
        let back = tree.to_bytes();
        if back != dat {
            let at = back
                .iter()
                .zip(dat)
                .position(|(a, b)| a != b)
                .unwrap_or(back.len().min(dat.len()));
            return Err(Error::damaged(format!(
                "model.dat does not reproduce from its records: first difference at {at:#x}"
            )));
        }
        Ok(())
    }

    /// The entries whose compressed stream is not the one this encoder
    /// gives for their content: none in a file SketchUp saved. Such an
    /// entry reads the same; [`repack`](Self::repack) changes its bytes.
    pub fn foreign_streams(&self) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|e| !unreproduced(e.flags))
            .filter(|e| match &e.raw {
                Some(raw) => *raw != crate::deflate::compress(&e.content, level_of(e.flags)),
                None => false,
            })
            .map(|e| e.name.as_str())
            .collect()
    }

    /// The entries compressed at a zlib level this encoder does not
    /// reproduce (flags `0x4`; none in any file seen, the hatch pattern
    /// definitions' level 9 being reproduced). They are written as the
    /// original stream, so a file that holds them still round trips; once
    /// the content is replaced the entry takes the flags its name gets.
    pub fn carried_streams(&self) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|e| unreproduced(e.flags) && e.raw.is_some())
            .map(|e| e.name.as_str())
            .collect()
    }

    /// The file as text: the archive's entries, then the records of
    /// `model.dat` in stream order, children indented under their
    /// container. The analysis view of the container, for reading a file
    /// SketchUp wrote next to one written here. A short value is shown
    /// as its bytes, a long one by its length.
    pub fn records(&self) -> Result<String, Error> {
        self.records_within(&crate::ReadOptions::new().budget())
    }

    /// [`records`](Self::records), charged to `budget`.
    pub(crate) fn records_within(&self, budget: &Budget) -> Result<String, Error> {
        use std::fmt::Write;
        let mut out = String::new();
        let _ = writeln!(out, "header {}: {} bytes", self.version, self.header.len());
        for e in &self.entries {
            // A character of a name can be escaped to ten.
            budget.copy(e.name.len().saturating_mul(10).saturating_add(120))?;
            let stream = match &e.raw {
                Some(raw) => format!("{} bytes compressed", raw.len()),
                None => "stored".to_string(),
            };
            let _ = writeln!(
                out,
                "entry {:?}: {} bytes, flags {:#x}, {stream}",
                e.name,
                e.content.len(),
                e.flags
            );
        }
        let dat = self
            .entry("model.dat")
            .ok_or_else(|| Error::damaged("2026 container without model.dat".into()))?;
        let mut notes = Vec::new();
        let tree = Record::parse_model_dat_within(dat, &mut notes, budget)?;
        let _ = writeln!(out, "model.dat:");
        tree.describe_into(&mut out, 1, budget);
        budget.check()?;
        for n in notes {
            let _ = writeln!(out, "note: {n}");
        }
        Ok(out)
    }

    /// The document as a [`RawModel`](crate::unstable::raw::RawModel), the same
    /// decode as [`RawModel::parse`](crate::unstable::raw::RawModel::parse).
    pub fn model(&self) -> Result<RawModel, Error> {
        self.model_within(&crate::ReadOptions::new().budget())
    }

    /// [`model`](Self::model), charged to `budget`.
    pub(crate) fn model_within(&self, budget: &Budget) -> Result<RawModel, Error> {
        let mut m = crate::archive_read::parse_entries(
            &Held { doc: self, budget },
            self.version.clone(),
            crate::revision::header_revision(&self.header),
        )?;
        crate::archive_read::note_earlier_copy(&mut m, self.earlier);
        Ok(m)
    }

    /// A new document from a model (`docs/WRITING.md`): every section
    /// SketchUp 2026 writes, filled from the model, with the archive
    /// entries the records refer to. The model may come from either
    /// container or from another program. The revision is the lowest
    /// that holds the content and no lower than the model's own
    /// ([`ArchiveTarget::ByContent`](crate::ArchiveTarget::ByContent)).
    pub fn from_model(model: &RawModel) -> Result<ArchiveDocument, Error> {
        crate::archive_build::from_model(model, crate::ArchiveTarget::ByContent)
    }

    /// [`from_model`](Self::from_model) with the save time and seed taken
    /// from `env` rather than the system: a reproducible file, or one
    /// written where there is no system clock.
    pub fn from_model_with(
        model: &RawModel,
        env: crate::WriteEnv,
    ) -> Result<ArchiveDocument, Error> {
        crate::env::with_env(env, || {
            crate::archive_build::from_model(model, crate::ArchiveTarget::ByContent)
        })
    }

    /// [`from_model`](Self::from_model) at the revision `target` names
    /// (§16.27): `ArchiveTarget::Revision(Revision::R17)` writes a file of
    /// SketchUp 2026 and the web app (`{26.2.0}`), leaving out what only
    /// revision 18 holds with a note for each kind of thing left out
    /// ([`notes`](Self::notes)); `Revision::R18` a file of SketchUp 2027
    /// (`{27.0.267}`). Any other revision is an error.
    pub fn from_model_for(
        model: &RawModel,
        target: crate::ArchiveTarget,
    ) -> Result<ArchiveDocument, Error> {
        crate::archive_build::from_model(model, target)
    }

    /// Put the entries in the order SketchUp writes them: `meta/`,
    /// hatch patterns, materials, matched photos, watermarks, thumbnails,
    /// styles, scene thumbnails, environments, classifications, then
    /// `model.dat` last (`corpus/2027/g-env.skp`,
    /// `corpus/2026/match-photo.skp`). No file holds environments beside
    /// scene thumbnails, or matched photos beside hatch patterns: their
    /// order in those pairs is a choice. The sort is stable, so the members
    /// of a folder keep the order they were set in.
    pub(crate) fn reorder_entries(&mut self) {
        let rank = |n: &str| -> (u8, u8) {
            if n.starts_with("matched_photos/") {
                return (2, 1);
            }
            if n.starts_with("environments/") {
                return (6, 1);
            }
            let r = if n == "model.dat" {
                9
            } else if n.starts_with("meta/") {
                0
            } else if n.starts_with("hatchpatterns/") {
                1
            } else if n.starts_with("materials/") {
                2
            } else if n.starts_with("watermarks/") {
                3
            } else if n.starts_with("thumbnails/") {
                4
            } else if n.starts_with("styles/") {
                5
            } else if n.starts_with("scene_thumbnails/") {
                6
            } else if n.starts_with("classifications/") {
                7
            } else {
                8
            };
            (r, 0)
        };
        self.entries.sort_by_key(|e| rank(&e.name));
        self.places = places_of(&self.entries);
    }
}

/// The entries of a document for one read of its model. The budget is of
/// that read; the document keeps none.
struct Held<'a> {
    doc: &'a ArchiveDocument,
    budget: &'a Budget,
}

impl Entries for Held<'_> {
    fn budget(&self) -> &Budget {
        self.budget
    }
    /// A copy, charged each time as an inflation is.
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        let entries = &self.doc.entries;
        let at = entries.iter().enumerate().find(|(_, e)| e.name == name);
        let scanned = at.map_or(entries.len(), |(i, _)| i.saturating_add(1));
        self.budget.charge(zip::lookup_work(scanned, name))?;
        at.map(|(_, e)| {
            let content = &e.content;
            self.budget.copy(content.len())?;
            Ok(content.clone())
        })
        .transpose()
    }
    fn list(&self) -> Vec<(String, usize)> {
        let entries = &self.doc.entries;
        let named = entries.iter().map(|e| (e.name.as_str(), e.content.len()));
        zip::listed(self.budget, entries.len(), named)
    }
}

/// Whether the header ends in a `VFF` block: the tag, two bytes, four
/// bytes and the integrity word.
fn has_word_block(header: &[u8]) -> bool {
    header
        .len()
        .checked_sub(13)
        .and_then(|at| header.get(at..))
        .is_some_and(|block| block.starts_with(b"VFF"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus_files() -> Vec<std::path::PathBuf> {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        let mut files: Vec<_> = std::fs::read_dir(root.join("2026"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("skp"))
            .collect();
        files.push(root.join("third-party/theater-2026.skp"));
        files.sort();
        files
    }

    #[test]
    fn open_write_is_identity_with_and_without_repack() {
        for p in corpus_files() {
            let d = std::fs::read(&p).unwrap();
            let mut doc = ArchiveDocument::open(&d).unwrap();
            let w = doc.write().unwrap();
            if w != d {
                let at = w
                    .iter()
                    .zip(&d)
                    .position(|(a, b)| a != b)
                    .unwrap_or(w.len().min(d.len()));
                panic!(
                    "{}: untouched copy differs at {at:#x} (ours {} bytes, file {} bytes): ours {:02x?} file {:02x?}",
                    p.display(), w.len(), d.len(),
                    &w[at.saturating_sub(4)..(at + 12).min(w.len())],
                    &d[at.saturating_sub(4)..(at + 12).min(d.len())]
                );
            }
            doc.repack();
            assert!(
                doc.write().unwrap() == d,
                "{}: re-encoded copy differs",
                p.display()
            );
            let tree = doc.tree().unwrap();
            doc.set_tree(&tree);
            assert!(
                doc.write().unwrap() == d,
                "{}: re-serialized tree differs",
                p.display()
            );
            assert!(doc.notes().is_empty(), "{}: {:?}", p.display(), doc.notes());
        }
    }

    #[test]
    fn document_model_equals_model_parse() {
        for p in corpus_files() {
            let d = std::fs::read(&p).unwrap();
            let doc = ArchiveDocument::open(&d).unwrap();
            let a = RawModel::parse(&d).unwrap();
            let b = doc.model().unwrap();
            assert_eq!(a.to_json(), b.to_json(), "{}", p.display());
        }
    }

    /// The integrity word recomputed from the entries is the one
    /// SketchUp wrote, in every file whose entry count has a known
    /// constant.
    #[test]
    fn the_integrity_word_is_reproduced() {
        let corpus = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        let (mut n, mut skipped) = (0, 0);
        for dir in ["2026", "2027"] {
            for e in std::fs::read_dir(corpus.join(dir)).unwrap() {
                let p = e.unwrap().path();
                if p.extension().and_then(|x| x.to_str()) != Some("skp") {
                    continue;
                }
                let d = std::fs::read(&p).unwrap();
                let doc = ArchiveDocument::open(&d).unwrap();
                let crcs: Vec<u32> = doc.entries.iter().map(|e| zip::crc32(&e.content)).collect();
                match doc.integrity_word(&crcs) {
                    Some(w) => {
                        let at = doc.header.len() - 4;
                        let stored = u32::from_le_bytes(doc.header[at..].try_into().unwrap());
                        assert_eq!(w, stored, "{}", p.display());
                        n += 1;
                    }
                    None => skipped += 1,
                }
            }
        }
        assert!(n >= 150 && skipped == 0, "{n} reproduced, {skipped} not");
    }

    #[test]
    fn blank_header_matches_the_corpus_shape() {
        let doc = ArchiveDocument::blank("{26.2.0}", crate::Revision::R17);
        assert_eq!(doc.header.len(), 0x41);
        assert_eq!(&doc.header[0x34..0x3d], &HEADER_MAGIC);
        let r18 = ArchiveDocument::blank("{27.0.267}", crate::Revision::R18);
        assert_eq!(crate::revision::header_revision(&r18.header), Some(0x12));
        assert_eq!(&doc.header[0x20..0x24], &[0xFF, 0xFE, 0xFF, 8]);
        assert_eq!(
            &doc.header[0x24..0x34],
            "{26.2.0}"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<u8>>()
                .as_slice()
        );
    }

    /// Every work and memory limit below what a read uses gives a `Limit`
    /// and nothing else, whichever entry it runs out at; at its cost the
    /// read gives what it gives with no limit.
    fn held_to_its_cost<T>(
        name: &str,
        read: impl Fn(&Budget) -> Result<T, Error>,
        same: impl Fn(&T, &T) -> bool,
    ) {
        const STEPS: u64 = 40;
        let free = Budget::unlimited();
        let whole = read(&free).unwrap();
        let (work, memory) = free.used();
        let limits = |work, memory| crate::ReadOptions::new().work(work).memory(memory).budget();
        let at = read(&limits(work, memory)).unwrap();
        assert!(same(&at, &whole), "{name}");
        for k in 0..=STEPS {
            let part = |n: u64| (n / STEPS * k).min(n - 1);
            for budget in [limits(part(work), memory), limits(work, part(memory))] {
                match read(&budget) {
                    Ok(_) => panic!("{name}: read at {k} of {STEPS}: {budget:?}"),
                    Err(e) => assert_eq!(e.kind(), crate::ErrorKind::Limit, "{name} {k}: {e}"),
                }
            }
        }
    }

    #[test]
    fn a_limit_below_the_cost_is_never_an_absent_entry() {
        let corpus = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        // Files that name entries of every folder.
        for file in [
            "2026/feature-pack.skp",
            "2026/match-photo.skp",
            "2027/g-env.skp",
            "2027/n-base.skp",
        ] {
            let d = std::fs::read(corpus.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
            let model = |a: &RawModel, b: &RawModel| {
                a.to_json() == b.to_json() && a.diagnostics == b.diagnostics
            };
            held_to_its_cost(file, |b| RawModel::parse_within(&d, b), model);
            held_to_its_cost(
                file,
                |b| ArchiveDocument::open_within(&d, b),
                |a, b| a.write().unwrap() == b.write().unwrap(),
            );
            let doc = ArchiveDocument::open(&d).unwrap();
            held_to_its_cost(file, |b| doc.model_within(b), model);
        }
    }

    /// `names` entries over one compressed stream of `size` zeros.
    fn shared(names: usize, size: usize) -> Vec<u8> {
        let content = vec![0; size];
        let stream = crate::deflate::compress(&content, 1);
        let names: Vec<String> = (1..names).map(|k| format!("{k:x}")).collect();
        let entries: Vec<OutEntry<'_>> = (names.iter().map(String::as_str))
            .chain(["model.dat"])
            .map(|name| OutEntry {
                name,
                flags: 0x6,
                crc32: zip::crc32(&content),
                size,
                compressed: &stream,
            })
            .collect();
        let mut z = zip::write_archive(&entries).unwrap();
        // Every directory entry points at the first local header.
        let end = z.len() - 22;
        let mut at = u32::from_le_bytes(z[end + 16..end + 20].try_into().unwrap()) as usize;
        for e in &entries {
            z[at + 42..at + 46].fill(0);
            at += 46 + e.name.len();
        }
        let mut file = ArchiveDocument::blank("{26.2.0}", crate::Revision::R17).header;
        file.extend(z);
        file
    }

    /// The index by name holds a second copy of each name.
    #[test]
    fn the_names_of_the_entries_are_charged_where_they_are_copied() {
        let used = |length: usize| {
            let names: Vec<String> = (0..500)
                .map(|k| format!("{}{k:04}", "n".repeat(length)))
                .collect();
            let entry = |name| OutEntry {
                name,
                flags: 0,
                crc32: 0,
                size: 0,
                compressed: &[3, 0],
            };
            let mut entries = vec![entry("model.dat")];
            entries.extend(names.iter().map(|n| entry(n.as_str())));
            let mut file = ArchiveDocument::blank("{26.2.0}", crate::Revision::R17).header;
            file.extend(zip::write_archive(&entries).unwrap());
            let free = Budget::unlimited();
            ArchiveDocument::open_within(&file, &free).unwrap();
            (file.len() as u64, free.used().1)
        };
        let (short, long) = (used(10), used(1010));
        // Each name is in the source twice, and the source is copied once;
        // the document, the directory and the index hold a copy each.
        let names = 500 * 1000;
        assert_eq!(long.0 - short.0, 2 * names);
        assert!(long.1 - short.1 >= 5 * names, "{short:?} {long:?}");
    }

    #[test]
    fn a_stream_shared_by_many_entries_is_charged_for_each() {
        // Zeros of this length are whole records, so the reader goes on to
        // the entries that nothing names.
        let size = 60_000;
        let file = shared(200, size);
        let free = Budget::unlimited();
        ArchiveDocument::open_within(&file, &free).unwrap();
        assert!(free.used().1 >= 200 * size as u64);
        let options = crate::ReadOptions::new().memory(100 * size as u64);
        for read in [
            ArchiveDocument::open_within(&file, &options.budget()).map(drop),
            RawModel::parse_within(&file, &options.budget()).map(drop),
        ] {
            let e = read.unwrap_err();
            assert_eq!(e.kind(), crate::ErrorKind::Limit, "{e}");
            assert!(e.to_string().contains("memory limit"), "{e}");
        }
    }

    /// The fuzz targets' work limit is reached before their memory limit.
    #[test]
    fn the_first_limit_a_shared_stream_passes_is_named() {
        let file = shared(1000, 4 << 20);
        let fuzz = crate::ReadOptions::new().work(1 << 24).memory(256 << 20);
        for (options, limit) in [
            (fuzz.clone(), "work limit"),
            (fuzz.work(u64::MAX), "memory limit"),
        ] {
            let e = ArchiveDocument::open_within(&file, &options.budget()).unwrap_err();
            assert_eq!(e.kind(), crate::ErrorKind::Limit, "{e}");
            assert!(e.to_string().contains(limit), "{e}");
        }
    }

    #[test]
    fn a_stream_of_empty_blocks_is_stopped_by_the_work_limit() {
        // Stored DEFLATE blocks of no bytes, the last one final.
        let mut stream = [0, 0, 0, 0xFF, 0xFF].repeat(20_000);
        stream.extend([1, 0, 0, 0xFF, 0xFF]);
        let entry = OutEntry {
            name: "model.dat",
            flags: 0x6,
            crc32: 0,
            size: 0,
            compressed: &stream,
        };
        let mut file = ArchiveDocument::blank("{26.2.0}", crate::Revision::R17).header;
        file.extend(zip::write_archive(&[entry]).unwrap());
        let free = RawModel::parse_within(&file, &Budget::unlimited()).unwrap_err();
        assert_eq!(free.kind(), crate::ErrorKind::Damaged, "{free}");
        let options = crate::ReadOptions::new().work(50_000);
        for read in [
            ArchiveDocument::open_within(&file, &options.budget()).map(drop),
            RawModel::parse_within(&file, &options.budget()).map(drop),
        ] {
            let e = read.unwrap_err();
            assert_eq!(e.kind(), crate::ErrorKind::Limit, "{e}");
            assert!(e.to_string().contains("work limit"), "{e}");
        }
    }

    /// The text of the records is charged beside the reading of them, in
    /// both containers.
    #[test]
    fn the_text_of_the_records_is_charged() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        let archive = std::fs::read(root.join("2026/box.skp")).unwrap();
        let stream = std::fs::read(root.join("2017/box.skp")).unwrap();
        let of_archive = |b: &Budget| ArchiveDocument::open_within(&archive, b)?.records_within(b);
        let of_stream = |b: &Budget| crate::stream_doc::records(&stream, b);
        type Records<'a> = &'a dyn Fn(&Budget) -> Result<String, Error>;
        let records: [Records<'_>; 2] = [&of_archive, &of_stream];
        for records in records {
            let free = Budget::unlimited();
            let text = records(&free).unwrap();
            let (work, memory) = free.used();
            assert!(work > text.len() as u64 && memory > text.len() as u64);
            let options = crate::ReadOptions::new;
            assert_eq!(
                records(&options().work(work).memory(memory).budget()).unwrap(),
                text
            );
            for options in [
                options().work(work - 1),
                options().work(work - text.len() as u64 / 2),
                options().memory(memory - 1),
                options().memory(memory - text.len() as u64 / 2),
            ] {
                let e = records(&options.budget()).unwrap_err();
                assert_eq!(e.kind(), crate::ErrorKind::Limit, "{e}");
            }
        }
    }

    /// An archive entry stored uncompressed (method 0) is not SketchUp's
    /// layout, but it opens; the writer declares DEFLATE for every entry,
    /// so such an entry is re-encoded from its content rather than
    /// copied through as a stream that is not DEFLATE.
    #[test]
    fn stored_entries_are_reencoded_on_write() {
        let d = std::fs::read(&corpus_files()[0]).unwrap();
        let start = crate::ctx::zip_start(&d).unwrap();
        let dat = ArchiveDocument::open(&d)
            .unwrap()
            .entry("model.dat")
            .unwrap()
            .to_vec();
        let mut file = d[..start].to_vec();
        file.extend(crate::zip::tests::stored_archive(b"model.dat", &dat, b""));
        let doc = ArchiveDocument::open(&file).unwrap();
        // `write` returns an unedited file as it is; `rebuild` is the
        // writer.
        let written = doc.rebuild().unwrap();
        assert_ne!(written, file);
        let again = ArchiveDocument::open(&written).unwrap();
        assert_eq!(again.entry("model.dat").unwrap(), &dat[..]);
        assert_eq!(
            again.model().unwrap().geometry.len(),
            doc.model().unwrap().geometry.len()
        );
    }
}
