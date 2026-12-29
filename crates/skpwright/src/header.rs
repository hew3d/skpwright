//! `.skp` fixed header: version string + per-model GUID, and the offset at
//! which the MFC object stream begins.
//!
//! Header layout (`FF FE FF <len:u8>` UTF-16LE string records):
//! ```text
//! 0x00  "SketchUp Model"   string record
//! 0x20  "{17.3.116}"       version string
//! 0x3A  16 bytes           model GUID (per model; kept across re-saves)
//! 0x4C  4 bytes            doc-id / seed (per-save noise)
//! 0x56  FFFF 0000 ... "CVersionMap"   first MFC class record
//! ```
//! Port of `parse_header` / `object_stream_start` in the Python reference.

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

use crate::carchive::decode_utf16le;

pub struct Header {
    pub version: String,
    pub model_guid: String,
}

/// Read a `FF FE FF <len:u8>` UTF-16LE string record at `off`; return the string
/// and the offset just past it. `None` if the record is malformed / truncated.
fn read_str_record(d: &[u8], off: usize) -> Option<(String, usize)> {
    if is_8bit(d) {
        return read_str_record_8bit(d, off);
    }
    let (&[0xff, 0xfe, 0xff, n], rest) = d.get(off..)?.split_first_chunk::<4>()? else {
        return None;
    };
    let len = usize::from(n).saturating_mul(2);
    let text = rest.get(..len)?;
    let end = off.saturating_add(4).saturating_add(len);
    Some((decode_utf16le(text), end))
}

/// Whether the file is in the 8-bit string form (§2): every string a
/// length byte and that many bytes, so the file opens with `0E` and
/// `SketchUp Model` where the UTF-16 form has `FF FE FF 0E`. One release 3
/// file is known.
pub(crate) fn is_8bit(d: &[u8]) -> bool {
    d.starts_with(b"\x0eSketchUp Model")
}

/// A string record at `off` (8-bit form): the escalating length (a byte;
/// `FF` and a WORD below 0xFFFE; `FF FF FF` and a DWORD), then the bytes,
/// each one character. `FF FE` is the UTF-16 marker and is refused.
fn read_str_record_8bit(d: &[u8], off: usize) -> Option<(String, usize)> {
    let b = *d.get(off)? as usize;
    let (n, start) = if b != 0xFF {
        (b, off.saturating_add(1))
    } else {
        let w = u16::from_le_bytes(
            d.get(off.saturating_add(1)..off.saturating_add(3))?
                .try_into()
                .ok()?,
        );
        match w {
            0xFFFE => return None,
            0xFFFF => {
                let dw = u32::from_le_bytes(
                    d.get(off.saturating_add(3)..off.saturating_add(7))?
                        .try_into()
                        .ok()?,
                );
                (dw as usize, off.saturating_add(7))
            }
            w => (w as usize, off.saturating_add(3)),
        }
    };
    let end = start.checked_add(n)?;
    Some((d.get(start..end)?.iter().map(|&b| b as char).collect(), end))
}

pub fn parse_header(d: &[u8]) -> Option<Header> {
    let (_model_tag, off) = read_str_record(d, 0)?;
    let (version, off) = read_str_record(d, off)?;
    let model_guid = hex(d.get(off..off.saturating_add(16))?);
    Some(Header {
        version,
        model_guid,
    })
}

/// The two leading string records: document type and version.
pub(crate) fn strings(d: &[u8]) -> Option<(String, String)> {
    let (first, off) = read_str_record(d, 0)?;
    let (version, _) = read_str_record(d, off)?;
    Some((first, version))
}

/// Offset just past the two leading string records (document type and
/// version) — where the archive container's ZIP archive follows.
pub(crate) fn strings_end(d: &[u8]) -> Option<usize> {
    let (_model_tag, off) = read_str_record(d, 0)?;
    let (_version, off) = read_str_record(d, off)?;
    Some(off)
}

/// Offset just past the fixed header (2 str recs, GUID, doc-name str rec, doc id).
pub fn object_stream_start(d: &[u8]) -> Option<usize> {
    let (_model_tag, off) = read_str_record(d, 0)?;
    let (_version, off) = read_str_record(d, off)?;
    let off = off.saturating_add(16); // model GUID
    let (_doc_name, off) = read_str_record(d, off)?;
    Some(off.saturating_add(4)) // doc_id u32
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len().saturating_mul(2));
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}
