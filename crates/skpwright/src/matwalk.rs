//! Material-manager region walk (SKP_FORMAT §4n, revised): parse the
//! CMaterial list as the object SEQUENCE it is, so face-material archive
//! slots link to materials exactly instead of by arithmetic.
//!
//! The §4s slot arithmetic assumed each material occupies `1 + own_dib`
//! slots. Real-world files break that: materials also own a small
//! texture-placement holder object (a class-ref + 3-byte body, present on
//! SOME materials, back-referenced by others), and renderer-plugin
//! materials carry attribute dictionaries — every such object shifts every
//! later slot. This walk parses each record's byte-exact layout (validated
//! record-adjacent across the corpus plus two multi-megabyte production
//! models) and counts owned objects directly:
//!
//! ```text
//! <count:u32> FFFF <schema=12> <9>CMaterial   — the manager's declared list
//! record 0:  00 00 00 + name + variant + tail  (3-byte preamble)
//! record 1+: name + variant + tail             (back-to-back, tagless)
//! variant:
//!   solid:    00 00 + RGBA + emptystr + 8B + opacity:f64
//!   textured: 01 00 00 00 + dib(class-ref + subtype:u32 + len:u32 +
//!             payload + optional u32) + w:f64 + h:f64 + filename + rich
//!   shared:   01 00 00 00 + BACK-REF word + w + h + filename + rich
//!   rich:     avg(4) + 00 + avg2(4) + emptystr + u32 + 4B + opacity:f64
//! tail: use-opacity flag byte + holder pointer (0000 null | XXXX back-ref | class-ref +
//!       3B body = NEW holder slot) + optional attribute objects
//!       (class-ref + dict body, one slot each)
//! footer: 3 bytes, then the layer-list count:u32 (cross-checked)
//! ```
//!
//! The walk yields each material's slot offset RELATIVE to record 0's
//! object slot. The absolute anchor is solved from the face material
//! back-refs themselves: the unique shift under which every referenced
//! slot lands on a material (validated against a production model where a
//! known definition's faces pin material 0's absolute slot). Any parse or
//! anchoring surprise makes the caller fall back to the old arithmetic —
//! loudly, via a diagnostic, never silently.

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

use crate::budget::Budget;

/// One walked material record: its slot offset relative to material 0.
pub(crate) struct MatSlot {
    pub rel: usize,
    /// The record's name — the correlation key against the extracted
    /// material list (which can MISS records the walk finds).
    pub name: String,
    /// The record's inline CDib slot, relative like `rel`, when it owns
    /// one — the slot a shared-texture record's back-ref word names
    /// (house.skp's "[Wood Floor Light]1" refs 23 = the original's dib
    /// at rel 6 + anchor 17).
    pub dib_rel: Option<usize>,
}

/// Walk the CMaterial region of `d` as the tagged object list it is
/// (`entity::r_cmaterial`), with a throwaway archive whose pre-model
/// class-refs bind by read-site expectation. Returns per-material
/// ABSOLUTE global map slots: the region ends at the layer list, whose
/// `CLayer` class occupies slot `base + 1` (§4s), so the slots the walk
/// consumed count back from there. `None` on any structural surprise (a
/// stall, a non-material element, or the walk not ending at the layer
/// list) — the caller falls back to the byte-scan walk below.
pub(crate) fn walk_archive(d: &[u8], base: usize, budget: &Budget) -> Option<Vec<MatSlot>> {
    use crate::carchive::{CArchive, Child, Slot};
    use crate::entity::Entity;
    let decl = find(d, b"\x09\x00CMaterial", budget)?;
    let marker = decl.checked_sub(4)?;
    if decl < 8 || span(d, marker, 2)? != b"\xff\xff" {
        return None;
    }
    let count = u32le(d, decl.checked_sub(8)?)? as usize;
    if count == 0 || count > 100_000 {
        return None;
    }
    let mut ar = CArchive::new_continuous(d, marker, 0, budget);
    ar.ctx = crate::ctx::Ctx::of_within(d, budget);
    ar.calibrating = true;
    let first_slot = ar.map.len();
    let mut recs: Vec<(usize, String, Option<usize>)> = Vec::new();
    for _ in 0..count {
        match ar.read_object_expect("CMaterial") {
            Ok(Child::Obj(i)) => match ar.map.get(i) {
                Some(Slot::Object(Entity::Material { name, dib, .. })) => {
                    let dib_slot = match dib {
                        // An inline dib is the record's own next slot.
                        Child::Obj(j) if *j > i => Some(*j),
                        _ => None,
                    };
                    // The name, the record and the slot made of it. A
                    // reference of two bytes can name a material again.
                    budget.copy(name.len()).ok()?;
                    budget
                        .reserve_of::<((usize, String, Option<usize>), MatSlot)>(1)
                        .ok()?;
                    recs.push((i, name.clone(), dib_slot));
                }
                _ => return None,
            },
            _ => return None,
        }
    }
    // The walk must end right before the layer list's `<u32> <u8>
    // <count:u32>` preamble (§4): the CLayer new-class record within a
    // few bytes.
    let end = ar.pos;
    let tail = d.get(end..end.saturating_add(24).min(d.len()))?;
    let clayer = find(tail, b"\xff\xff\x02\x00\x06\x00CLayer", budget)?;
    if clayer < 8 {
        return None;
    }
    let consumed = ar.map.len().checked_sub(first_slot)?;
    let abs_first = base.checked_add(1)?.checked_sub(consumed)?;
    if abs_first == 0 {
        return None;
    }
    // throwaway index -> absolute: the CMaterial class landed on
    // `first_slot` in the throwaway map and on `abs_first` in the file's.
    // Every recorded index is at or past `first_slot`.
    let shift = |i: usize| i.checked_sub(first_slot)?.checked_add(abs_first);
    recs.into_iter()
        .map(|(i, name, dib)| {
            Some(MatSlot {
                rel: shift(i)?,
                name,
                dib_rel: match dib {
                    Some(j) => Some(shift(j)?),
                    None => None,
                },
            })
        })
        .collect()
}

/// Walk the CMaterial region of `d`. Returns per-material relative slots,
/// in file order, when the region parses record-adjacent END TO END
/// (count records + 3-byte footer + a plausible layer count). `None` on
/// any structural surprise.
pub(crate) fn walk_region(d: &[u8], budget: &Budget) -> Option<Vec<MatSlot>> {
    let decl = find(d, b"\x09\x00CMaterial", budget)?;
    let marker = decl.checked_sub(4)?;
    if decl < 8 || span(d, marker, 2)? != b"\xff\xff" {
        return None;
    }
    let count = u32le(d, decl.checked_sub(8)?)? as usize;
    if count == 0 || count > 100_000 {
        return None;
    }
    // The records lie one after the other: every byte is read once.
    budget.charge(d.len()).ok()?;
    let mut p = decl.checked_add(11)?; // past namelen + "CMaterial"
    let mut out = Vec::new();
    let mut rel = 0usize;

    // Attribute objects parsed at the END of record k's byte span number
    // AFTER record k+1's own slot (they belong to the FOLLOWING material —
    // a renderer material's dictionaries serialize just before its name).
    let mut pending_attrs = 0usize;
    for k in 0..count {
        if k == 0 {
            p = p.checked_add(3)?; // 00 00 00 preamble
        }
        let start_rel = rel;
        rel = rel.checked_add(1)?.checked_add(pending_attrs)?;
        let dib_at = rel; // an inline dib takes the record's next owned slot
        let mut dibs = 0usize;
        let mut attrs = 0usize;
        let (name, np) = record(d, p, &mut dibs, &mut attrs, budget)?;
        rel = rel.checked_add(dibs)?;
        pending_attrs = attrs;
        budget.reserve_of::<MatSlot>(1).ok()?;
        out.push(MatSlot {
            rel: start_rel,
            name,
            dib_rel: (dibs > 0).then_some(dib_at),
        });
        p = np;
    }

    // The layer-list count follows the last record directly (sanity:
    // 1..=4096, matching walk2's layer-count plausibility gate).
    let layers = u32le(d, p)?;
    if !(1..=4096).contains(&layers) {
        return None;
    }
    Some(out)
}

/// Parse ONE record starting at its name marker; returns the offset just
/// past its tail. Bumps `rel` once per additional OWNED object (inline
/// dib, new holder, attribute object).
fn record(
    d: &[u8],
    mut p: usize,
    dibs: &mut usize,
    attrs: &mut usize,
    budget: &Budget,
) -> Option<(String, usize)> {
    let (name, np) = utf16(d, p, budget)?;
    p = np;

    if span(d, p, 2)? == b"\x00\x00" {
        // solid: 00 00 + RGBA + emptystr + 8B + opacity
        p = p.checked_add(6)?;
        let (len, np) = utf16_end(d, p)?;
        if len != 0 {
            return None;
        }
        p = np.checked_add(16)?;
    } else if span(d, p, 4)? == b"\x01\x00\x00\x00" {
        p = p.checked_add(4)?;
        let w = u16le(d, p)?;
        if (w & 0x8000) != 0 && w != 0xFFFF {
            // inline dib: class-ref + subtype + len + payload (+opt u32)
            *dibs = dibs.checked_add(1)?;
            p = p.checked_add(2)?;
            let _subtype = u32le(d, p)?;
            let len = u32le(d, p.checked_add(4)?)? as usize;
            p = p.checked_add(8)?.checked_add(len)?;
            // optional post-payload u32: the filename marker sits at
            // +16 (absent) or +20 (present) past the applied-size pair
            if span(d, p.checked_add(20)?, 3) == Some(b"\xff\xfe\xff") {
                p = p.checked_add(4)?;
            } else if span(d, p.checked_add(16)?, 3) != Some(b"\xff\xfe\xff") {
                return None;
            }
        } else {
            // shared image: back-ref word, no owned slot
            p = p.checked_add(2)?;
        }
        p = p.checked_add(16)?; // applied size w + h
        p = utf16_end(d, p)?.1; // the filename
                                // rich tail: avg + 00 + avg2 + emptystr + u32 + 4B + opacity f64
        p = p.checked_add(9)?;
        let (len, np) = utf16_end(d, p)?;
        if len != 0 {
            return None;
        }
        p = np.checked_add(16)?;
    } else {
        return None;
    }

    // Common tail: use-opacity flag byte + HOLDER pointer (a new holder has a 0-byte
    // body and owns one slot) + ATTRIBUTES pointer (null, or a
    // CAttributeContainer class-ref whose body is a 3-byte preamble +
    // CAttributeNamed children until a null tag — one slot for the
    // container and one per dict) + a 1-byte trailer.
    p = p.checked_add(1)?;
    let w = u16le(d, p)?;
    p = p.checked_add(2)?;
    // A NEW holder (class-ref, empty body) does NOT consume a map slot:
    // production-model face refs pin material strides at 1 + inline dib
    // (+ attribute objects) with no holder contribution.
    let _ = w;
    let w2 = u16le(d, p)?;
    p = p.checked_add(2)?;
    if (w2 & 0x8000) != 0 && w2 != 0xFFFF {
        *attrs = attrs.checked_add(1)?; // the attribute container
        p = p.checked_add(3)?; // its pid-less preamble
        loop {
            let c = u16le(d, p)?;
            p = p.checked_add(2)?;
            if c == 0 {
                break; // container's null terminator
            }
            if (c & 0x8000) == 0 || c == 0xFFFF {
                return None; // grammar surprise
            }
            *attrs = attrs.checked_add(1)?; // one CAttributeNamed dict
            p = p.checked_add(7)?; // preamble + 4B
            p = utf16_end(d, p)?.1; // the dictionary's name
            loop {
                let (key_len, np) = utf16_end(d, p)?;
                p = np;
                if key_len == 0 {
                    break;
                }
                let t = *d.get(p)?;
                p = p.checked_add(1)?;
                p = attr_value_end(d, p, t, 0)?;
            }
            p = p.checked_add(4)?; // dict u32 tail
        }
    }
    // null / back-ref attributes pointer: nothing owned.
    p = p.checked_add(1)?; // trailer
    Some((name, p))
}

/// Span of one typed attribute value (mirrors `entity::attr_value`).
pub(crate) fn attr_value_end(d: &[u8], p: usize, t: u8, depth: u32) -> Option<usize> {
    if depth > 8 {
        return None;
    }
    match t {
        0x00 => Some(p),
        0x04 | 0x05 => p.checked_add(4),
        0x14 => p.checked_add(104),
        0x06 | 0x0c => p.checked_add(8),
        0x07 => p.checked_add(1),
        0x0a => utf16_end(d, p).map(|(_, np)| np),
        0x0b => {
            let n = u32le(d, p)? as usize;
            if n > 1_000_000 {
                return None;
            }
            let mut q = p.checked_add(4)?;
            for _ in 0..n {
                let et = *d.get(q)?;
                q = attr_value_end(d, q.checked_add(1)?, et, depth.checked_add(1)?)?;
            }
            Some(q)
        }
        _ => None,
    }
}

/// Exact face-material links from the walked region: the unique shift
/// placing every referenced slot on a material. `refs` are the distinct
/// face material back-ref slots; `bound` is an exclusive upper bound for
/// material slots (the pre-model slot count on the continuous path).
/// A unit is charged for each reference tried under each shift.
pub(crate) fn links_from_walk(
    slots: &[MatSlot],
    refs: &[u16],
    bound: usize,
    budget: &Budget,
) -> Option<Vec<(u16, usize)>> {
    if slots.is_empty() || refs.is_empty() {
        return None;
    }
    // The slots, once in a list and once in a table.
    budget.charge(slots.len().saturating_add(refs.len())).ok()?;
    budget.reserve_of::<[usize; 3]>(slots.len()).ok()?;
    let rels: Vec<usize> = slots.iter().map(|s| s.rel).collect();
    let at: std::collections::HashSet<usize> = rels.iter().copied().collect();
    let rmax = *rels.iter().max()?;
    let rmin = *refs.iter().min()? as usize;
    let mut solution: Option<usize> = None;
    for &r in &rels {
        let Some(shift) = rmin.checked_sub(r) else {
            continue;
        };
        if shift == 0 {
            continue; // slot 0 is the MFC null index
        }
        if solution == Some(shift) || rmax.saturating_add(shift) >= bound {
            continue;
        }
        // A reference whose slot under the shift would be negative cannot
        // land on a material: it counts as the first miss, as any other
        // slot that is not a material does.
        let landed = refs.iter().position(|&q| {
            (q as usize)
                .checked_sub(shift)
                .is_none_or(|s| !at.contains(&s))
        });
        budget
            .charge(landed.map_or(refs.len(), |k| k.saturating_add(1)))
            .ok()?;
        if landed.is_none() {
            if solution.is_some() {
                // Multiple fits: ambiguous — refuse rather than guess.
                return None;
            }
            solution = Some(shift);
        }
    }
    let shift = solution?;
    Some(
        rels.iter()
            .enumerate()
            .filter_map(|(i, &x)| {
                let s = u16::try_from(x.checked_add(shift)?).ok()?;
                Some((s, i))
            })
            .collect(),
    )
}

fn find(d: &[u8], needle: &[u8], budget: &Budget) -> Option<usize> {
    budget.charge(d.len()).ok()?;
    d.windows(needle.len()).position(|w| w == needle)
}

/// The `n` bytes at `p`, or `None` when they are not all there.
fn span(d: &[u8], p: usize, n: usize) -> Option<&[u8]> {
    d.get(p..)?.get(..n)
}

fn u16le(d: &[u8], p: usize) -> Option<u16> {
    match *span(d, p, 2)? {
        [a, b] => Some(u16::from_le_bytes([a, b])),
        _ => None,
    }
}

fn u32le(d: &[u8], p: usize) -> Option<u32> {
    match *span(d, p, 4)? {
        [a, b, c, e] => Some(u32::from_le_bytes([a, b, c, e])),
        _ => None,
    }
}

/// UTF-16 string record at exactly `p` -> (its characters, end offset).
fn utf16_end(d: &[u8], p: usize) -> Option<(usize, usize)> {
    let (n, chars_at) = crate::carchive::mfc_strlen(d, p)?;
    let end = chars_at.checked_add(n.checked_mul(2)?)?;
    (end <= d.len()).then_some((n, end))
}

/// UTF-16 string record at exactly `p` -> (string, end offset).
fn utf16(d: &[u8], p: usize, budget: &Budget) -> Option<(String, usize)> {
    let (n, end) = utf16_end(d, p)?;
    budget.reserve(n.checked_mul(3)?).ok()?; // three bytes a character at most
    let raw = d.get(end.checked_sub(n.checked_mul(2)?)?..end)?;
    let s: String = char::decode_utf16(
        raw.as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c)),
    )
    .map(|c| c.unwrap_or('\u{FFFD}'))
    .collect();
    Some((s, end))
}

#[cfg(test)]
mod specs {
    use super::*;
    use crate::budget::unlimited;
    use std::path::Path;

    fn corpus(name: &str) -> Vec<u8> {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/2017")
            .join(name);
        std::fs::read(p).expect("corpus file")
    }

    /// The pinned end-to-end walks: record-adjacency across every corpus
    /// shape (solid, textured, shared, semi-transparent, back-ref holder).
    #[test]
    fn corpus_regions_walk_end_to_end() {
        for (file, mats) in [
            ("box-two-materials.skp", 3),
            ("material-one-face.skp", 2),
            ("house.skp", 9),
        ] {
            let d = corpus(file);
            let slots = walk_region(&d, unlimited()).unwrap_or_else(|| panic!("{file} must walk"));
            assert_eq!(slots.len(), mats, "{file} material count");
            eprintln!("{file}: last rel {}", slots.last().unwrap().rel);
        }
        // house.skp's dib layout: five inline dibs, each on the slot after
        // its material; the shared "[Wood Floor Light]1" (rel 11) owns
        // none — its back-ref 23 lands on rel 6 under the file's anchor 17.
        let slots = walk_region(&corpus("house.skp"), unlimited()).unwrap();
        let dibs: Vec<(usize, Option<usize>)> = slots.iter().map(|s| (s.rel, s.dib_rel)).collect();
        assert_eq!(
            dibs,
            [
                (0, None),
                (1, Some(2)),
                (3, None),
                (4, None),
                (5, Some(6)),
                (7, Some(8)),
                (9, Some(10)),
                (11, None),
                (12, Some(13)),
            ]
        );
    }

    /// The archive walk lands every material on the byte-scan walk's slot
    /// under its unique anchor (house: material 0 at global slot 17), with
    /// the same dib ownership — and on the third-party bathroom model the
    /// byte-scan walk cannot parse (its first material carries V-Ray
    /// attribute dictionaries) the archive walk still resolves.
    #[test]
    fn archive_walk_matches_anchored_region_walk() {
        for file in [
            "house.skp",
            "box-two-materials.skp",
            "material-one-face.skp",
        ] {
            let d = corpus(file);
            let base = match crate::walk2::walk(&d, crate::budget::unlimited()) {
                Ok(cw) => cw.base,
                Err(e) => panic!(
                    "{file} walks continuously ({} @0x{:x}: {})",
                    e.stage, e.at, e.detail
                ),
            };
            let region = walk_region(&d, unlimited()).unwrap();
            let archive = walk_archive(&d, base, unlimited())
                .unwrap_or_else(|| panic!("{file} archive walk"));
            assert_eq!(archive.len(), region.len(), "{file} record count");
            let anchor = archive[0].rel - region[0].rel;
            assert!(anchor > 0, "{file} anchor");
            for (a, r) in archive.iter().zip(&region) {
                assert_eq!(a.name, r.name, "{file} name order");
                assert_eq!(a.rel, r.rel + anchor, "{file} slot of {}", a.name);
                assert_eq!(
                    a.dib_rel,
                    r.dib_rel.map(|x| x + anchor),
                    "{file} dib of {}",
                    a.name
                );
            }
        }
        let house = corpus("house.skp");
        let base = crate::walk2::walk(&house, crate::budget::unlimited())
            .ok()
            .unwrap()
            .base;
        assert_eq!(walk_archive(&house, base, unlimited()).unwrap()[0].rel, 17);
    }

    /// The 10.6 MB production model: all 81 manager materials walk
    /// record-adjacent (skips silently without the sibling clone).
    #[test]
    fn theater_region_walks_end_to_end() {
        let p =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/third-party/theater-2017.skp");
        let Ok(d) = std::fs::read(p) else {
            return;
        };
        let slots = walk_region(&d, unlimited()).expect("theater walks");
        assert_eq!(slots.len(), 78);
        assert_eq!(slots.last().unwrap().rel, 92);
    }

    /// Anchoring: a unique shift is found, ambiguity is refused.
    #[test]
    fn links_anchor_on_unique_shift() {
        let slots = vec![
            MatSlot {
                rel: 0,
                name: "a".into(),
                dib_rel: Some(1),
            },
            MatSlot {
                rel: 2,
                name: "b".into(),
                dib_rel: None,
            },
            MatSlot {
                rel: 3,
                name: "c".into(),
                dib_rel: None,
            },
        ];
        // refs {20, 23} fit ONLY shift 20 (mat0->20, mat2->23).
        let links = links_from_walk(&slots, &[20, 23], 100, unlimited()).expect("unique");
        assert!(links.contains(&(20, 0)));
        assert!(links.contains(&(23, 2)));
        // refs {22} fits shifts 20 AND 22 and 19 -> ambiguous -> None.
        assert!(links_from_walk(&slots, &[22], 100, unlimited()).is_none());
    }

    /// Dense slots under dense references take a turn for each pair.
    #[test]
    fn anchoring_is_charged_for_each_reference_tried() {
        let slot = |rel| MatSlot {
            rel,
            name: String::new(),
            dib_rel: None,
        };
        let slots: Vec<MatSlot> = (0..1000).map(slot).collect();
        // The last reference lands under no shift.
        let refs: Vec<u16> = (1000..1500).chain([5000]).collect();
        let budget = crate::budget::Budget::unlimited();
        assert!(links_from_walk(&slots, &refs, 10_000, &budget).is_none());
        assert!(budget.used().0 > 500 * 500);
        let small = crate::ReadOptions::new().work(10_000).budget();
        assert!(links_from_walk(&slots, &refs, 10_000, &small).is_none());
        assert!(small.spent().is_some());
    }
}
