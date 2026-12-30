//! Minimal read-only ZIP access for the archive container (SKP_FORMAT
//! §14): the central directory, stored and DEFLATE entries, and a CRC-32
//! check on every entry read. Follows the public PKWARE APPNOTE layout; no
//! ZIP64, encryption, or multi-disk support (none observed in `.skp` files).
//!
//! Everything here is charged to the read's [`Budget`]: any number of names
//! may share one compressed stream, so what a file inflates to is bounded by
//! what it has cost so far and not by its length.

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

use crate::budget::{Budget, Which};
use crate::extract::le_bytes;
use crate::model::Error;

const EOCD_SIG: u32 = 0x0605_4b50;
const CDIR_SIG: u32 = 0x0201_4b50;
const LOCAL_SIG: u32 = 0x0403_4b50;

/// Largest accepted inflate ratio. The most compressible entry in the
/// corpus is 5.9:1 (style XML; `model.dat` compresses less). The bound is
/// DEFLATE's own ceiling (a 258-byte match in one bit pair is ~1032:1), so
/// no stream that inflates cleanly is refused — a `model.dat` of repeated
/// records written at level 1 can pass 100:1 — while a crafted declared
/// size is still capped relative to the file. What it may be beyond that is
/// for the memory limit of the read to say.
const MAX_DEFLATE_RATIO: usize = 1032;
/// The general-purpose bits that name the DEFLATE level (bits 1 and 2).
const LEVEL_FLAGS: u16 = 0x6;

/// One central-directory entry.
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    /// General-purpose bit flags of the local header (bits 1–2 record the
    /// compression level SketchUp used: `0x6` = fastest, `0x0` = normal).
    flags: u16,
    method: u16,
    crc32: u32,
    compressed: usize,
    pub size: usize,
    /// Absolute offset of the entry's local file header in the file.
    local: usize,
}

impl Entry {
    pub fn flags(&self) -> u16 {
        self.flags
    }

    /// Compression method: 8 (DEFLATE) or 0 (stored).
    pub fn method(&self) -> u16 {
        self.method
    }
}

/// A ZIP archive embedded somewhere inside `data` (the `.skp` header
/// precedes it, so every stored offset is relative to the archive start).
pub struct Archive<'a> {
    data: &'a [u8],
    budget: &'a Budget,
    pub entries: Vec<Entry>,
}

/// The work of comparing `name` with `scanned` entry names: a unit for each,
/// and more for a name so long that one comparison takes longer than that.
pub(crate) fn lookup_work(scanned: usize, name: &str) -> usize {
    scanned.saturating_mul((name.len() / 1024).saturating_add(1))
}

/// The names and sizes of a directory of `len` entries, charged to `budget`;
/// cut short where that is spent.
pub(crate) fn listed<'n>(
    budget: &Budget,
    len: usize,
    entries: impl Iterator<Item = (&'n str, usize)>,
) -> Vec<(String, usize)> {
    if budget.charge(len).is_err() || budget.reserve_of::<(String, usize)>(len).is_err() {
        return Vec::new();
    }
    entries
        .map_while(|(name, size)| {
            budget.copy(name.len()).ok()?;
            Some((name.to_string(), size))
        })
        .collect()
}

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    le_bytes::<2>(d, o).map(u16::from_le_bytes)
}

fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    le_bytes::<4>(d, o).map(u32::from_le_bytes)
}

impl<'a> Archive<'a> {
    /// Locate the end-of-central-directory record and read the directory
    /// of the archive that starts at `start` (in a `.skp`, right after the
    /// header string records).
    ///
    /// The EOCD is the last 22 bytes plus an optional comment (< 64 KiB)
    /// that must run exactly to the end of the file, and its directory must
    /// place the archive's first byte at `start` — which rejects an EOCD
    /// signature, or a whole second archive, hidden inside the comment.
    ///
    /// The archive keeps `budget`, and charges every later read to it.
    pub fn open(data: &'a [u8], start: usize, budget: &'a Budget) -> Result<Archive<'a>, Error> {
        let lo = data.len().saturating_sub(22 + 0xFFFF);
        let mut found = None;
        for o in (lo..=data.len().saturating_sub(22)).rev() {
            // The field at `n` bytes into the record.
            let at = |n: usize| o.saturating_add(n);
            let ends_file =
                u16_at(data, at(20)).map(|c| at(22).saturating_add(c as usize)) == Some(data.len());
            if u32_at(data, o) != Some(EOCD_SIG) || !ends_file {
                continue;
            }
            let (Some(count), Some(cd_size), Some(cd_off)) = (
                u16_at(data, at(10)),
                u32_at(data, at(12)),
                u32_at(data, at(16)),
            ) else {
                continue;
            };
            // ZIP64 marks these fields with all-ones sentinels.
            if count == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_off == 0xFFFF_FFFF {
                return Err(damaged("ZIP64 archives are not supported"));
            }
            // Stored offsets count from the archive's first byte; the
            // directory ends where the EOCD begins.
            let (cd_size, cd_off) = (cd_size as usize, cd_off as usize);
            if o.checked_sub(cd_size.saturating_add(cd_off)) == Some(start) {
                found = Some((count as usize, cd_off));
                break;
            }
        }
        let (count, cd_off) = found
            .ok_or_else(|| damaged("no ZIP end-of-central-directory record for this archive"))?;
        let truncated = || damaged("truncated entry");
        let base = start;
        budget.charge(count)?;
        budget.reserve_of::<Entry>(count)?;
        let mut entries = Vec::with_capacity(count);
        let mut o = base.saturating_add(cd_off);
        for _ in 0..count {
            if u32_at(data, o) != Some(CDIR_SIG) {
                return Err(Error::damaged(format!(
                    "bad central-directory entry at {o:#x}"
                )));
            }
            let at = |n: usize| o.saturating_add(n);
            let flags = u16_at(data, at(8)).ok_or_else(truncated)?;
            let method = u16_at(data, at(10)).ok_or_else(truncated)?;
            let crc32 = u32_at(data, at(16)).ok_or_else(truncated)?;
            let compressed = u32_at(data, at(20)).ok_or_else(truncated)? as usize;
            let size = u32_at(data, at(24)).ok_or_else(truncated)? as usize;
            let nlen = u16_at(data, at(28)).ok_or_else(truncated)? as usize;
            let xlen = u16_at(data, at(30)).ok_or_else(truncated)? as usize;
            let clen = u16_at(data, at(32)).ok_or_else(truncated)? as usize;
            let local = u32_at(data, at(42)).ok_or_else(truncated)? as usize;
            let name = data
                .get(at(46)..)
                .and_then(|d| d.get(..nlen))
                .ok_or_else(|| damaged("truncated entry name"))?;
            if flags & 1 != 0 {
                return Err(damaged("encrypted ZIP entries are not supported"));
            }
            budget.copy(nlen)?;
            let name = String::from_utf8(name.to_vec())
                .map_err(|_| Error::damaged(format!("entry name at {o:#x} is not UTF-8")))?;
            entries.push(Entry {
                name,
                flags,
                method,
                crc32,
                compressed,
                size,
                local: base.saturating_add(local),
            });
            o = at(46)
                .saturating_add(nlen)
                .saturating_add(xlen)
                .saturating_add(clen);
        }
        Ok(Archive {
            data,
            budget,
            entries,
        })
    }

    /// The first entry of the name; `Ok(None)` when absent.
    pub fn entry(&self, name: &str) -> Result<Option<&Entry>, Error> {
        let at = self.entries.iter().position(|e| e.name == name);
        let scanned = at.map_or(self.entries.len(), |i| i.saturating_add(1));
        self.budget.charge(lookup_work(scanned, name))?;
        Ok(at.and_then(|i| self.entries.get(i)))
    }

    /// The entry's compressed bytes exactly as stored in the archive.
    pub(crate) fn raw(&self, e: &Entry) -> &'a [u8] {
        let d = self.data;
        let at = |n: usize| e.local.saturating_add(n);
        let nlen = u16_at(d, at(26)).unwrap_or(0) as usize;
        let xlen = u16_at(d, at(28)).unwrap_or(0) as usize;
        let start = at(30).saturating_add(nlen).saturating_add(xlen);
        d.get(start..start.saturating_add(e.compressed))
            .unwrap_or(&[])
    }

    /// The uncompressed bytes of `e`, CRC-checked. Each call inflates the
    /// entry anew and is charged for it.
    pub fn read_entry(&self, e: &Entry) -> Result<Vec<u8>, Error> {
        let bad = |what: String| Error::damaged(format!("{}: {what}", e.name));
        let truncated = || damaged("truncated local header");
        let d = self.data;
        if u32_at(d, e.local) != Some(LOCAL_SIG) {
            return Err(bad("bad local header".into()));
        }
        let at = |n: usize| e.local.saturating_add(n);
        let nlen = u16_at(d, at(26)).ok_or_else(truncated)? as usize;
        let xlen = u16_at(d, at(28)).ok_or_else(truncated)? as usize;
        let start = at(30).saturating_add(nlen).saturating_add(xlen);
        let raw = d
            .get(start..start.saturating_add(e.compressed))
            .ok_or_else(|| bad("entry data overruns the file".into()))?;
        // Bound memory before inflating: the declared size is untrusted.
        if e.size
            > e.compressed
                .saturating_mul(MAX_DEFLATE_RATIO)
                .saturating_add(1024)
        {
            return Err(bad(format!("implausible declared size {}", e.size)));
        }
        if e.method == 0 && raw.len() != e.size {
            return Err(bad(format!("size {} != declared {}", raw.len(), e.size)));
        }
        // No buffer is longer than `isize::MAX`, which a size of 32 bits can
        // pass where the pointers have 32 bits too, whatever the limit says.
        if isize::try_from(e.size).is_err() {
            return Err(self.budget.stop(Which::Memory));
        }
        // The memory first, so that an entry past both limits names the one
        // its size is held against. The stream is work of its own: DEFLATE
        // has blocks that hold nothing, so a long one may inflate to little.
        self.budget.reserve(e.size)?;
        self.budget.charge(e.size)?;
        self.budget.charge(e.compressed)?;
        // The output buffer is reserved fallibly: a host that cannot hold
        // the entry gets an error, not an abort.
        let mut out = Vec::new();
        out.try_reserve_exact(e.size)
            .map_err(|_| bad(format!("out of memory for {} bytes", e.size)))?;
        match e.method {
            0 => out.extend_from_slice(raw),
            8 => {
                out.resize(e.size, 0);
                let n = miniz_oxide::inflate::decompress_slice_iter_to_slice(
                    &mut out,
                    std::iter::once(raw),
                    false,
                    true,
                )
                .map_err(|err| bad(format!("inflate failed: {err:?}")))?;
                out.truncate(n);
            }
            m => return Err(bad(format!("unsupported compression method {m}"))),
        }
        if out.len() != e.size {
            return Err(bad(format!("size {} != declared {}", out.len(), e.size)));
        }
        if crc32(&out) != e.crc32 {
            return Err(bad("CRC-32 mismatch".into()));
        }
        Ok(out)
    }

    /// [`read_entry`](Self::read_entry) by name; `Ok(None)` when absent.
    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        self.entry(name)?.map(|e| self.read_entry(e)).transpose()
    }
}

/// An archive this reader does not take.
fn damaged(what: &str) -> Error {
    Error::damaged(what.into())
}

/// A source of named entries: the ZIP archive of a file on disk, or a
/// [`crate::ArchiveDocument`] being edited in memory. The 2026 reader reads
/// through this so both produce one `Model`.
///
/// A caller may take an error for an absent entry, a spent budget among them:
/// the budget then refuses every later read, and the entry functions of the
/// reader ask it before they give what they made.
pub(crate) trait Entries {
    /// The budget of the read these entries are read for.
    fn budget(&self) -> &Budget;
    /// The entry's decoded bytes; `Ok(None)` when absent.
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, Error>;
    /// Every entry's name and decoded size, in archive order; cut short once
    /// the budget is spent.
    fn list(&self) -> Vec<(String, usize)>;
    /// [`Entries::read`] for a search that may pass the entry over: a
    /// source that records what the file names does not count it.
    fn peek(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        self.read(name)
    }
    /// An owner under `folder` did not read: what it names there is not
    /// known, so no entry of the folder counts as named by nothing.
    fn leave_out(&self, _folder: &str) {}
}

impl Entries for Archive<'_> {
    fn budget(&self) -> &Budget {
        self.budget
    }
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        Archive::read(self, name)
    }
    fn list(&self) -> Vec<(String, usize)> {
        let entries = self.entries.iter().map(|e| (e.name.as_str(), e.size));
        listed(self.budget, self.entries.len(), entries)
    }
}

/// One entry to write: its name, general-purpose flags, CRC-32 and size of
/// the decoded content, and the already-compressed DEFLATE stream.
#[derive(Clone)]
pub(crate) struct OutEntry<'a> {
    pub name: &'a str,
    pub flags: u16,
    pub crc32: u32,
    pub size: usize,
    pub compressed: &'a [u8],
}

/// Serialize an archive exactly as SketchUp 2026 writes one
/// (`docs/WRITING.md`): per entry a local header with version 45, method
/// 8, time 0, date 0x0020, and a 20-byte all-zero ZIP64 extra field; a
/// central directory with version-made-by 0, version-needed 20, no extra
/// field, no comment, internal attribute 1 on `.xml` entries with non-zero flags and no external
/// attributes; a plain end-of-central-directory
/// record. Offsets count from the archive's first byte. Of an entry's
/// flags only the compression-level bits are written: no descriptor
/// follows a stream.
///
/// The layout is plain ZIP32 (the ZIP64 extra field is empty), so an
/// archive past 4 GiB, an entry past 4 GiB, more than 65,535 entries or a
/// name past 65,535 bytes is refused rather than written with wrapped
/// fields.
pub(crate) fn write_archive(entries: &[OutEntry<'_>]) -> Result<Vec<u8>, String> {
    let count = u16::try_from(entries.len())
        .map_err(|_| format!("{} entries exceed the ZIP32 limit of 65535", entries.len()))?;
    let too_big = |what: &str, name: &str, n: usize| -> Result<u32, String> {
        u32::try_from(n).map_err(|_| format!("{name}: {what} {n} exceeds the ZIP32 limit"))
    };
    // The size, compressed size and name length fields of each entry.
    let mut fields = Vec::with_capacity(entries.len());
    for e in entries {
        let size = too_big("size", e.name, e.size)?;
        let compressed = too_big("compressed size", e.name, e.compressed.len())?;
        let name = u16::try_from(e.name.len()).map_err(|_| {
            format!(
                "entry name of {} bytes exceeds the ZIP32 limit",
                e.name.len()
            )
        })?;
        fields.push((size, compressed, name));
    }
    let mut z = Vec::new();
    let mut locals = Vec::with_capacity(entries.len());
    for (e, &(size, compressed, name)) in entries.iter().zip(&fields) {
        locals.push(too_big("offset", e.name, z.len())?);
        z.extend(LOCAL_SIG.to_le_bytes());
        z.extend(45u16.to_le_bytes());
        z.extend((e.flags & LEVEL_FLAGS).to_le_bytes());
        z.extend(8u16.to_le_bytes());
        z.extend(0u16.to_le_bytes()); // time
        z.extend(0x0020u16.to_le_bytes()); // date
        z.extend(e.crc32.to_le_bytes());
        z.extend(compressed.to_le_bytes());
        z.extend(size.to_le_bytes());
        z.extend(name.to_le_bytes());
        z.extend(20u16.to_le_bytes());
        z.extend(e.name.as_bytes());
        z.extend([0x01, 0x00, 0x10, 0x00]);
        z.extend([0u8; 16]);
        z.extend(e.compressed);
    }
    let cd = z.len();
    let cd_off = too_big("central directory offset", "archive", cd)?;
    for ((e, &(size, compressed, name)), &local) in entries.iter().zip(&fields).zip(&locals) {
        let flags = e.flags & LEVEL_FLAGS;
        z.extend(CDIR_SIG.to_le_bytes());
        z.extend(0u16.to_le_bytes()); // version made by
        z.extend(20u16.to_le_bytes()); // version needed
        z.extend(flags.to_le_bytes());
        z.extend(8u16.to_le_bytes());
        z.extend(0u16.to_le_bytes());
        z.extend(0x0020u16.to_le_bytes());
        z.extend(e.crc32.to_le_bytes());
        z.extend(compressed.to_le_bytes());
        z.extend(size.to_le_bytes());
        z.extend(name.to_le_bytes());
        z.extend(0u16.to_le_bytes()); // extra
        z.extend(0u16.to_le_bytes()); // comment
        z.extend(0u16.to_le_bytes()); // disk
                                      // Internal attributes: 1 (text) on `.xml` entries whose flags
                                      // are non-zero, in every corpus file (`.dat` entries are level 1
                                      // but not flagged text; a stored-level `.xml` is not either).
        z.extend(
            u16::from(flags != 0 && e.name.to_ascii_lowercase().ends_with(".xml")).to_le_bytes(),
        );
        z.extend(0u32.to_le_bytes()); // external attributes
        z.extend(local.to_le_bytes());
        z.extend(e.name.as_bytes());
    }
    let cd_len = too_big(
        "central directory size",
        "archive",
        z.len().saturating_sub(cd),
    )?;
    z.extend(EOCD_SIG.to_le_bytes());
    z.extend(0u16.to_le_bytes());
    z.extend(0u16.to_le_bytes());
    z.extend(count.to_le_bytes());
    z.extend(count.to_le_bytes());
    z.extend(cd_len.to_le_bytes());
    z.extend(cd_off.to_le_bytes());
    z.extend(0u16.to_le_bytes()); // comment
    Ok(z)
}

/// The tables of [`crc32`]: `TABLES[n][b]` is the register that byte `b`
/// leaves once `n` zero bytes follow it.
// bound: every index is a byte, or masked to one, and each table holds 256
#[allow(clippy::indexing_slicing)]
static TABLES: [[u32; 256]; 8] = {
    let mut t = [[0u32; 256]; 8];
    let mut byte = 0u32;
    while byte < 256 {
        let mut c = byte;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            bit += 1;
        }
        t[0][byte as usize] = c;
        byte += 1;
    }
    let mut n = 1;
    while n < 8 {
        let mut byte = 0;
        while byte < 256 {
            let c = t[n - 1][byte];
            t[n][byte] = t[0][(c & 0xFF) as usize] ^ (c >> 8);
            byte += 1;
        }
        n += 1;
    }
    t
};

/// CRC-32 (IEEE 802.3, reflected polynomial 0xEDB88320), as ZIP stores it.
///
/// Eight bytes are taken at a time: the registers that the eight leave add
/// up by XOR.
// bound: every index is a byte, or masked to one, and each table holds 256
#[allow(clippy::indexing_slicing)]
pub fn crc32(data: &[u8]) -> u32 {
    let t = &TABLES;
    let (eights, rest) = data.as_chunks::<8>();
    let c = eights.iter().fold(!0u32, |c, eight| {
        let x = u64::from_le_bytes(*eight) ^ u64::from(c);
        x.to_le_bytes()
            .iter()
            .zip(t.iter().rev())
            .fold(0, |sum, (&b, table)| sum ^ table[usize::from(b)])
    });
    !rest.iter().fold(c, |c, &b| {
        t[0][((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8)
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::budget::unlimited;
    use crate::{ErrorKind, ReadOptions};

    #[test]
    fn crc32_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn crc32_is_that_of_the_definition_at_every_length() {
        let data: Vec<u8> = (0..100u32).map(|i| (i * 167 + 13) as u8).collect();
        for from in 0..9 {
            for to in from..data.len() {
                let part = &data[from..to];
                let mut c = !0u32;
                for &b in part {
                    c ^= u32::from(b);
                    for _ in 0..8 {
                        c = (c >> 1) ^ (0xEDB8_8320 * (c & 1));
                    }
                }
                assert_eq!(crc32(part), !c, "bytes {from}..{to}");
            }
        }
    }

    #[test]
    fn crc32_table_entries_are_those_of_the_definition() {
        for (zeros, table) in TABLES.iter().enumerate() {
            for (byte, &entry) in (0u32..).zip(table) {
                let mut c = byte;
                for _ in 0..8 * (zeros + 1) {
                    c = (c >> 1) ^ (0xEDB8_8320 * (c & 1));
                }
                assert_eq!(entry, c, "table {zeros}, byte {byte}");
            }
        }
    }

    /// A minimal one-entry archive with `comment` appended to its EOCD.
    fn archive(name: &str, body: &[u8], comment: &[u8]) -> Vec<u8> {
        stored_archive(name.as_bytes(), body, comment)
    }

    /// A one-entry archive whose entry is stored (method 0), with the raw
    /// `name` bytes and `comment` appended to its EOCD.
    pub(crate) fn stored_archive(name: &[u8], body: &[u8], comment: &[u8]) -> Vec<u8> {
        let mut z = Vec::new();
        let crc = crc32(body).to_le_bytes();
        let (n, l) = (
            (name.len() as u16).to_le_bytes(),
            (body.len() as u32).to_le_bytes(),
        );
        z.extend([0x50, 0x4b, 3, 4, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        z.extend(crc);
        z.extend(l);
        z.extend(l);
        z.extend(n);
        z.extend([0, 0]);
        z.extend(name);
        z.extend(body);
        let cd = z.len();
        z.extend([0x50, 0x4b, 1, 2, 20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        z.extend(crc);
        z.extend(l);
        z.extend(l);
        z.extend(n);
        z.extend([0; 12]);
        z.extend(0u32.to_le_bytes());
        z.extend(name);
        let cd_len = (z.len() - cd) as u32;
        z.extend([0x50, 0x4b, 5, 6, 0, 0, 0, 0, 1, 0, 1, 0]);
        z.extend(cd_len.to_le_bytes());
        z.extend((cd as u32).to_le_bytes());
        z.extend((comment.len() as u16).to_le_bytes());
        z.extend(comment);
        z
    }

    #[test]
    fn eocd_must_end_the_file() {
        let outer = archive("model.dat", b"outer", b"");
        assert_eq!(
            Archive::open(&outer, 0, unlimited()).unwrap().entries[0].name,
            "model.dat"
        );
        // A whole second archive smuggled into the comment is not the one
        // read: its EOCD does not end the file.
        let inner = archive("hidden.dat", b"inner", b"");
        let mut outer = archive("model.dat", b"outer", &inner);
        let a = Archive::open(&outer, 0, unlimited()).unwrap();
        assert_eq!(a.entries.len(), 1);
        assert_eq!(a.entries[0].name, "model.dat");
        assert_eq!(a.read("model.dat").unwrap().unwrap(), b"outer");
        outer.push(0); // trailing garbage: no EOCD ends the file
        assert!(Archive::open(&outer, 0, unlimited()).is_err());
    }

    #[test]
    fn zip64_is_refused_by_name() {
        let mut z = archive("model.dat", b"abc", b"");
        let eocd = z.len() - 22;
        z[eocd + 12..eocd + 16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Archive::open(&z, 0, unlimited())
            .err()
            .unwrap()
            .to_string()
            .contains("ZIP64"));
    }

    #[test]
    fn crc_catches_corruption_inflation_cannot() {
        // A stored entry has no inflate step: only the CRC-32 notices.
        let mut z = archive("model.dat", b"abcdef", b"");
        z[30 + 9 + 2] ^= 0x01; // one body byte
        let a = Archive::open(&z, 0, unlimited()).unwrap();
        assert!(a
            .read("model.dat")
            .unwrap_err()
            .to_string()
            .contains("CRC-32"));
    }

    #[test]
    fn implausible_declared_sizes_are_refused() {
        let mut z = archive("model.dat", b"abc", b"");
        // Declare 4 GiB uncompressed in the central directory (offset 24 of
        // the central entry, which starts after the 30+9+3-byte local entry).
        let cd = 30 + 9 + 3;
        z[cd + 24..cd + 28].copy_from_slice(&u32::MAX.to_le_bytes());
        let a = Archive::open(&z, 0, unlimited()).unwrap();
        assert!(a
            .read("model.dat")
            .unwrap_err()
            .to_string()
            .contains("implausible"));
    }

    /// The error of a read past the limit `o` sets, which stays: the next
    /// read, of whatever, gives it again.
    fn stops(z: &[u8], o: ReadOptions, name: &str, limit: &str) {
        let budget = o.budget();
        let a = Archive::open(z, 0, &budget).unwrap();
        for name in [name, name, "absent"] {
            let e = a.read(name).unwrap_err();
            assert_eq!(e.kind(), ErrorKind::Limit, "{e}");
            assert!(e.to_string().contains(limit), "{e}");
        }
        assert!(a.list().is_empty());
        assert!(budget.check().is_err());
    }

    #[test]
    fn an_entry_past_the_memory_limit_is_refused_by_that_limit() {
        // Three GiB declared, over a stream long enough to hold them.
        let mut z = archive("model.dat", &vec![0; 4 << 20], b"");
        let cd = 30 + 9 + (4 << 20);
        z[cd + 10] = 8;
        z[cd + 24..cd + 28].copy_from_slice(&(3u32 << 30).to_le_bytes());
        let memory = ReadOptions::new().memory((3 << 30) - 1);
        stops(&z, memory.clone(), "model.dat", "memory limit");
        // Past both limits, the memory limit is the one named.
        stops(&z, memory.work(1 << 20), "model.dat", "memory limit");
    }

    #[test]
    fn every_read_of_an_entry_is_charged() {
        let z = archive("model.dat", &[7; 1000], b"");
        let budget = Budget::unlimited();
        let a = Archive::open(&z, 0, &budget).unwrap();
        let mut last = budget.used();
        for _ in 0..3 {
            a.read("model.dat").unwrap().unwrap();
            let now = budget.used();
            assert!(now.0 >= last.0 + 1000 && now.1 == last.1 + 1000);
            last = now;
        }
        // A lookup that finds nothing is work too.
        assert!(a.read("absent").unwrap().is_none());
        assert_eq!(budget.used(), (last.0 + 1, last.1));
        let twice = ReadOptions::new().memory(last.1 - 1).budget();
        let a = Archive::open(&z, 0, &twice).unwrap();
        assert!(a.read("model.dat").is_ok() && a.read("model.dat").is_ok());
        assert_eq!(
            a.read("model.dat").unwrap_err().kind(),
            ErrorKind::Limit,
            "the third"
        );
    }

    #[test]
    fn a_stream_that_inflates_to_nothing_is_charged() {
        // Stored DEFLATE blocks of no bytes, the last one final.
        let mut stream = [0, 0, 0, 0xFF, 0xFF].repeat(20_000);
        stream.extend([1, 0, 0, 0xFF, 0xFF]);
        let mut z = archive("model.dat", &stream, b"");
        let cd = 30 + 9 + stream.len();
        z[cd + 10] = 8;
        z[cd + 16..cd + 20].fill(0);
        z[cd + 24..cd + 28].fill(0);
        let budget = Budget::unlimited();
        let a = Archive::open(&z, 0, &budget).unwrap();
        assert_eq!(a.read("model.dat").unwrap().unwrap(), b"");
        assert!(budget.used().0 >= stream.len() as u64);
        let work = ReadOptions::new().work(stream.len() as u64);
        stops(&z, work, "model.dat", "work limit");
    }

    #[test]
    fn a_stored_entry_longer_than_declared_is_not_copied() {
        let mut z = archive("model.dat", &[7; 5000], b"");
        let cd = 30 + 9 + 5000;
        z[cd + 24..cd + 28].copy_from_slice(&1u32.to_le_bytes());
        let budget = Budget::unlimited();
        let a = Archive::open(&z, 0, &budget).unwrap();
        let before = budget.used().1;
        let e = a.read("model.dat").unwrap_err();
        assert!(e.to_string().contains("size 5000 != declared 1"), "{e}");
        assert_eq!(budget.used().1, before);
    }

    #[test]
    fn reads_every_entry_of_every_2026_file() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        let mut files: Vec<_> = std::fs::read_dir(root.join("2026"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("skp"))
            .collect();
        files.push(root.join("third-party/theater-2026.skp"));
        for p in files {
            let d = std::fs::read(&p).unwrap();
            let start = d.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
            let a = Archive::open(&d, start, unlimited())
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            assert!(a.entry("model.dat").unwrap().is_some(), "{}", p.display());
            for e in &a.entries {
                a.read_entry(e)
                    .unwrap_or_else(|err| panic!("{}: {err}", p.display()));
            }
        }
    }

    #[test]
    fn entry_names_must_be_utf8() {
        let z = stored_archive(b"model\xff.dat", b"x", b"");
        let err = Archive::open(&z, 0, unlimited()).err().unwrap();
        assert!(err.to_string().contains("not UTF-8"), "{err}");
    }

    #[test]
    fn write_archive_refuses_zip32_overflows() {
        let one = OutEntry {
            name: "a",
            flags: 0,
            crc32: 0,
            size: 0,
            compressed: &[3, 0],
        };
        assert!(write_archive(std::slice::from_ref(&one)).is_ok());
        let many = vec![one; u16::MAX as usize + 1];
        let err = write_archive(&many).err().unwrap();
        assert!(err.contains("65535"), "{err}");
    }
}
