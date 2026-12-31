//! The continuous single-archive walk of the model section (SKP_FORMAT §4s).
//!
//! **The entire `.skp` payload is ONE MFC `CArchive` from offset 0x50, with
//! one shared 1-based store map.** The per-run fresh-map walk of the
//! byte-scan fallback
//! ([`crate::walk`]) held on the minimal corpus only because each file's
//! single entity list sat near its own anchor; house.skp (47 definitions,
//! 58 groups) breaks it — its entity lists back-reference objects across
//! list boundaries. This walk starts a throwaway archive at the `CLayer`
//! new-class record, CALIBRATES the number of pre-model slots per file
//! (the composition of the pre-model region varies: box.skp's CLayer class
//! is slot 5, house.skp's is 31), then re-walks with the map pre-padded and
//! decodes the §4s model-section layout exactly:
//!
//! ```text
//! <count:u32> layer list          (count × CLayer)
//! <u16> <count:u32> definition list (count × CComponentDefinition;
//!                                  purged slots serialize as null tags)
//! CComponentDefinition ×N         trailing defs, back-to-back class-refs
//! <count:u32> ROOT entity list    (named groups, instances, loose geometry)
//! 00×4 u32 00 u32 00 <utf16 …>    the §4l root-record tail
//! ```
//!
//! Any structural surprise fails the whole attempt loudly (stage + offset)
//! and `Model::parse` takes the byte-scan fallback — the continuous walk
//! either follows the stream exactly or is not used at all.
//!
//! Port of `tools/contwalk.py` (frozen reference; zero desyncs on house.skp).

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

use std::collections::HashSet;

use crate::budget::Budget;
use crate::carchive::{CArchive, Child, Slot, Stall, OVER_LIMIT};
use crate::entity::Entity;

/// The `CLayer` new-class record: `FF FF <schema=2:u16> <namelen=6:u16>`
/// + the name — the model section's anchor (house.skp @0x1e4765).
const CLAYER_DECL: &[u8] = b"\xff\xff\x02\x00\x06\x00CLayer";

/// One decoded definition: its ACTUAL global map slot (what instance
/// def-refs carry — see `Entity::ComponentDef::decl_index` for the declared
/// one, which drifts past purged def-list slots) and its file span.
pub struct DefSpan {
    pub slot: usize,
    pub start: usize,
    pub end: usize,
    /// The slot ranges of the definition's own objects, when the reader
    /// knows them; empty for the range up to the next definition.
    pub members: Vec<(usize, usize)>,
    /// The slot of the definition's active section plane, when the reader
    /// knows it.
    pub active_slot: Option<usize>,
}

/// A completed continuous walk: the ONE global store map plus the section
/// structure needed to build a [`crate::Model`].
pub struct Continuous {
    /// Calibrated pre-model slot count (house: 30; house-plus: 33).
    pub base: usize,
    pub map: Vec<Slot>,
    /// Layer-LIST object slots, list order (per-definition Layer0 copies
    /// are separate map objects and not listed here).
    pub layer_slots: Vec<usize>,
    /// Definitions in serialization order (def list + trailing).
    pub defs: Vec<DefSpan>,
    /// The root entity list's elements.
    pub roots: Vec<Child>,
    /// File offset of the root list's count u32.
    pub root_list_at: usize,
    /// First map slot belonging to the root list's objects.
    pub root_slot_floor: usize,
    /// Offset just past the last root element (the §4l tail follows).
    pub end: usize,
    /// Global map slot the root tail's first pointer back-references: the
    /// root list's ACTIVE section plane (§4l), `None` when the pointer is
    /// null or an inline object.
    pub root_active_slot: Option<usize>,
    /// The slot ranges of the root list's objects, when the reader knows
    /// them; empty for the range from `root_slot_floor` to the end.
    pub root_members: Vec<(usize, usize)>,
    /// Context-directed pad-slot bindings taken (slot, class) — §4s
    /// calibration evidence, surfaced as diagnostics.
    pub bound: Vec<(usize, String)>,
}

/// Why (and where) a continuous attempt died. `Model::parse` records it and
/// falls back to the byte-scan fallback walk.
pub struct WalkFail {
    pub stage: &'static str,
    pub at: usize,
    pub detail: String,
}

impl WalkFail {
    fn from_stall(stage: &'static str, st: Stall) -> Self {
        WalkFail {
            stage,
            at: st.pos,
            detail: st.class,
        }
    }
}

/// Attempt the continuous walk. `Err` = the anchor/calibration failed, the
/// walk died before the root list completed, or the list did not end at
/// the §4l root tail, or `budget` is spent. The caller asks `budget` which
/// it was: the failure does not say.
pub fn walk(d: &[u8], budget: &Budget) -> Result<Continuous, WalkFail> {
    budget.charge(d.len()).map_err(|_| WalkFail {
        stage: "anchor",
        at: 0,
        detail: OVER_LIMIT.into(),
    })?;
    let decl = find(d, CLAYER_DECL).ok_or(WalkFail {
        stage: "anchor",
        at: 0,
        detail: "no CLayer new-class record".into(),
    })?;
    if decl < 4 {
        return Err(WalkFail {
            stage: "anchor",
            at: decl,
            detail: "no room for the layer-list count".into(),
        });
    }
    let layer_count = u32le(d, decl.saturating_sub(4)).ok_or_else(|| WalkFail {
        stage: "anchor",
        at: decl,
        detail: "no room for the layer-list count".into(),
    })? as usize;
    if !(1..=4096).contains(&layer_count) {
        return Err(WalkFail {
            stage: "anchor",
            at: decl.saturating_sub(4),
            detail: format!("implausible layer count {layer_count}"),
        });
    }
    let mut ctx = crate::ctx::Ctx::of_within(d, budget);

    let base = calibrate(d, decl, &mut ctx, budget)?;
    // Each pre-model slot is a serialized object occupying at least one byte,
    // so a legitimate base cannot exceed the file length. Reject an
    // implausible base before pre-padding the map with it (a crafted
    // default-layer pointer could otherwise force a huge placeholder
    // allocation) — the byte-scan fallback serves the file instead.
    if base >= d.len() {
        return Err(WalkFail {
            stage: "calibration",
            at: decl,
            detail: format!(
                "implausible pre-model base {base} (file is {} bytes)",
                d.len()
            ),
        });
    }

    // ---- the real walk, map pre-padded to the calibrated base ----
    let mut ar = CArchive::new_continuous(d, decl, base, budget);
    ar.ctx = ctx;
    // Production models run one map slot per ~35–50 bytes of MODEL
    // SECTION (the pre-model region ahead of `decl` — thumbnails, embedded
    // textures — makes no slots here; `base` already counts it exactly);
    // sizing the map up front for the densest observed ratio spares the
    // final doubling's transient copy (the walk's memory peak: a 464 MB
    // house needed 13.4 M slots) and turns an impossible model into a
    // typed failure before any body is read.
    ar.reserve_slots(d.len().saturating_sub(decl) / 28)
        .map_err(|s| WalkFail::from_stall("allocation", s))?;

    let mut layer_slots = ar
        .counted(layer_count)
        .map_err(|s| WalkFail::from_stall("layer-list", s))?;
    for _ in 0..layer_count {
        match ar.read_object() {
            Ok(Child::Obj(i))
                if matches!(ar.map.get(i), Some(Slot::Object(Entity::Layer { .. }))) =>
            {
                layer_slots.push(i);
            }
            Ok(_) => {
                return Err(WalkFail {
                    stage: "layer-list",
                    at: ar.pos,
                    detail: "non-CLayer element".into(),
                });
            }
            Err(st) => return Err(WalkFail::from_stall("layer-list", st)),
        }
    }

    // Definition list header: an OBJECT POINTER to the DEFAULT LAYER
    // (house `20 00` = slot 32, curve `11 00` = slot 17 — always the first
    // layer-list object, at base + 2) + u32 count. The pointer doubles as
    // a calibration cross-check: a wrong base cannot satisfy it, so the
    // walk dies HERE instead of desyncing into a body. Purged def slots
    // serialize as null tags (house also holds one stray object back-ref);
    // only real CComponentDefinition objects are collected.
    let at = ar.pos;
    let w = ar.u2().map_err(|s| WalkFail::from_stall("def-list", s))?;
    let layer_ptr = if w == 0x7FFF {
        // the MFC big-object escape (giant maps)
        ar.u4().map_err(|s| WalkFail::from_stall("def-list", s))? as usize
    } else {
        w as usize
    };
    if (w & 0x8000) != 0 || layer_slots.first() != Some(&layer_ptr) {
        return Err(WalkFail {
            stage: "def-list",
            at,
            detail: format!(
                "default-layer pointer {layer_ptr} != Layer0 slot {:?} (base miscalibrated?)",
                layer_slots.first()
            ),
        });
    }
    let ndef = ar.u4().map_err(|s| WalkFail::from_stall("def-list", s))? as usize;
    if ndef > 100_000 {
        return Err(WalkFail {
            stage: "def-list",
            at: ar.pos,
            detail: format!("implausible definition count {ndef}"),
        });
    }
    let mut defs: Vec<DefSpan> = ar
        .counted(ndef)
        .map_err(|s| WalkFail::from_stall("def-list", s))?;
    // A definition listed again is still one: a span of its own would cut
    // short the slots of the one listed before it.
    let mut listed = HashSet::new();
    for _ in 0..ndef {
        let start = ar.pos;
        match ar.read_object() {
            Ok(Child::Obj(i))
                if matches!(
                    ar.map.get(i),
                    Some(Slot::Object(Entity::ComponentDef { .. }))
                ) =>
            {
                ar.grow::<usize>(1)
                    .map_err(|s| WalkFail::from_stall("definitions", s))?;
                if !listed.insert(i) {
                    continue;
                }
                let span = DefSpan {
                    slot: i,
                    start,
                    end: ar.pos,
                    members: Vec::new(),
                    active_slot: None,
                };
                ar.push_counted(&mut defs, span)
                    .map_err(|s| WalkFail::from_stall("definitions", s))?;
            }
            Ok(_) => {} // purged slot (null tag / stray back-ref)
            Err(st) => return Err(WalkFail::from_stall("definitions", st)),
        }
    }

    // Trailing definitions, back-to-back while the next tag is a class-ref
    // resolving to the CComponentDefinition class (house: `23 80`; the last
    // ones are the model-root groups Group#2/Group#1). The prototype
    // hardcoded tag 0x8023 — resolving through the map generalizes it to
    // house-plus (0x8026).
    while let Some(w) = u16le(d, ar.pos) {
        if (w & 0x8000) == 0 || w == 0xFFFF {
            break;
        }
        let idx = (w & 0x7FFF) as usize;
        if !matches!(ar.map.get(idx), Some(Slot::Class(n)) if n == "CComponentDefinition") {
            break;
        }
        let start = ar.pos;
        match ar.read_object() {
            Ok(Child::Obj(i))
                if matches!(
                    ar.map.get(i),
                    Some(Slot::Object(Entity::ComponentDef { .. }))
                ) =>
            {
                ar.grow::<DefSpan>(1)
                    .map_err(|s| WalkFail::from_stall("trailing-defs", s))?;
                defs.push(DefSpan {
                    slot: i,
                    start,
                    end: ar.pos,
                    members: Vec::new(),
                    active_slot: None,
                });
            }
            Ok(_) => {
                return Err(WalkFail {
                    stage: "trailing-defs",
                    at: start,
                    detail: "class-ref did not yield a definition".into(),
                });
            }
            Err(st) => return Err(WalkFail::from_stall("trailing-defs", st)),
        }
    }

    // The ROOT entity list — the model's own entities.
    let root_list_at = ar.pos;
    let rcount = ar.u4().map_err(|s| WalkFail::from_stall("root-list", s))? as usize;
    if rcount > 1_000_000 {
        return Err(WalkFail {
            stage: "root-list",
            at: root_list_at,
            detail: format!("implausible root count {rcount}"),
        });
    }
    let root_slot_floor = ar.map.len();
    let mut roots = ar
        .counted(rcount)
        .map_err(|s| WalkFail::from_stall("root-list", s))?;
    for _ in 0..rcount {
        ar.read_object()
            .and_then(|c| ar.push_counted(&mut roots, c))
            .map_err(|s| WalkFail::from_stall("root-list", s))?;
    }
    // The list is COUNTED, so a body reader that over- or under-consumes
    // can "finish" it on misread elements without a stall (feature-pack.skp
    // once lost five root annotations that way). Pin the end structurally:
    // the §4l root tail must start exactly here.
    if !is_root_tail(d, ar.pos) {
        return Err(WalkFail {
            stage: "root-tail",
            at: ar.pos,
            detail: format!(
                "root list does not end at the root tail: {:02x?}",
                d.get(ar.pos.min(d.len())..ar.pos.saturating_add(17).min(d.len()))
                    .unwrap_or_default()
            ),
        });
    }

    let bound = std::mem::take(&mut ar.bound);
    let root_active_slot = root_tail_back_ref(d, ar.pos);
    Ok(Continuous {
        base,
        map: std::mem::take(&mut ar.map),
        layer_slots,
        defs,
        roots,
        root_list_at,
        root_slot_floor,
        end: ar.pos,
        root_active_slot,
        root_members: Vec::new(),
        bound,
    })
}

/// Calibrate the pre-model slot count (§4s, revised twice):
///
/// - **Multi-layer files**: read the first layer with a throwaway
///   zero-pad archive; the 2nd list layer arrives as a class-ref to the
///   TRUE CLayer class slot (house `1f 80` = 31 → base 30).
/// - **Single-layer files**: the very next record is the definition-list
///   header, which OPENS with an object pointer to the DEFAULT LAYER —
///   always the slot right after the CLayer class, so
///   `base = pointer − 2` (curve `11 00` = 17 → base 15; house would be
///   `20 00` = 32 → 30, consistent).
///
/// Two earlier stall-driven heuristics are refuted and gone: calibrating
/// on the FIRST out-of-range class-ref (the frozen prototype) picks up the
/// attribute-container class in files whose first definition carries
/// attributes (old curve.skp → bogus base 4), and calibrating on the first
/// PLAIN-site stall picks up refs to classes declared INSIDE the throwaway
/// walk itself, whose true indexes are base-shifted — pin-*.skp/new
/// curve.skp's first such stall is the CVertex class at true slot 20 via
/// an edge's v1 (`14 80` @0x2fcd-era), overshooting base by exactly the
/// throwaway numbering delta (19 vs the true 15). The def-list layer
/// pointer is immune to both, and the main walk re-checks it after the
/// layer list, so a bad base dies loudly at the def-list header.
fn calibrate(
    d: &[u8],
    decl: usize,
    ctx: &mut Option<crate::ctx::Ctx>,
    budget: &Budget,
) -> Result<usize, WalkFail> {
    let mut ar = CArchive::new_continuous(d, decl, 0, budget);
    ar.ctx = ctx.take(); // lent, the class table being as long as the file states
    ar.calibrating = true;
    let first = ar.read_object();
    *ctx = ar.ctx.take();
    if let Err(s) = first {
        return Err(WalkFail::from_stall("calibration", s));
    }
    let Some(w) = u16le(d, ar.pos) else {
        return Err(WalkFail {
            stage: "calibration",
            at: ar.pos,
            detail: "stream ends after the first layer".into(),
        });
    };
    // Multi-layer: 2nd layer's class-ref names the CLayer class slot.
    if (w & 0x8000) != 0 && w != 0xFFFF {
        return ((w & 0x7FFF) as usize)
            .checked_sub(1)
            .ok_or_else(|| WalkFail {
                stage: "calibration",
                at: ar.pos,
                detail: "class-ref names no layer class slot".into(),
            });
    }
    // Single-layer: the def-list header's default-layer object pointer.
    let ptr = if w == 0x7FFF {
        match (
            u16le(d, ar.pos.saturating_add(2)),
            u16le(d, ar.pos.saturating_add(4)),
        ) {
            (Some(lo), Some(hi)) => (usize::from(hi) << 16) | usize::from(lo),
            _ => {
                return Err(WalkFail {
                    stage: "calibration",
                    at: ar.pos,
                    detail: "stream ends in the default-layer pointer".into(),
                })
            }
        }
    } else {
        w as usize
    };
    if (3..=1_000_000).contains(&ptr) {
        return Ok(ptr.saturating_sub(2));
    }
    Err(WalkFail {
        stage: "calibration",
        at: ar.pos,
        detail: format!("implausible default-layer pointer {ptr}"),
    })
}

/// Per-slot-range back-reference resolution audit, mirroring the prototype's
/// validator: edge endpoint refs must land on vertices, edge-use refs on
/// edges/loops — all against the GLOBAL map (a back-ref `r` IS `map[r]`).
/// Returns `(satisfied, constraints)`.
pub fn resolve_range(map: &[Slot], lo: usize, hi: usize) -> (usize, usize) {
    let is = |r: usize, want: &str| -> bool {
        matches!(map.get(r), Some(Slot::Object(e)) if e.class_name() == want)
    };
    let (mut sat, mut con) = (0usize, 0usize);
    // A list that names an earlier definition again gives the one before it
    // a range that ends before it starts.
    let hi = hi.min(map.len());
    // `hi` is clamped to the map's length, so the range is always there.
    let Some(range) = map.get(lo.min(hi)..hi) else {
        return (sat, con);
    };
    for slot in range {
        match slot {
            Slot::Object(Entity::Edge { v0, v1, .. }) => {
                for c in [v0, v1] {
                    if let Child::Ref(r) = c {
                        con = con.saturating_add(1);
                        sat = sat.saturating_add(usize::from(is(*r, "CVertex")));
                    }
                }
            }
            Slot::Object(Entity::EdgeUse { edge, parent, .. }) => {
                if let Child::Ref(r) = edge {
                    con = con.saturating_add(1);
                    sat = sat.saturating_add(usize::from(is(*r, "CEdge")));
                }
                if let Child::Ref(r) = parent {
                    con = con.saturating_add(1);
                    sat = sat.saturating_add(usize::from(is(*r, "CLoop")));
                }
            }
            _ => {}
        }
    }
    (sat, con)
}

/// The §4l root tail's opening shape: a u32 (0 or 1 observed), two
/// nullable object pointers, `00`, u32, `00`, then the utf16 geo-location
/// city string (`FF FE FF`). On every corpus file the u32 is 0; the first
/// pointer is the root list's active section plane (a back-reference to
/// its map slot — null when no plane is active, and the slot of the
/// NEWER plane in section-plane-deactivated.skp, where the older one
/// stays placed but off); a third-party house stores 1 and, as the first
/// pointer, a new `CRelationship` object (preamble + three pointers).
fn is_root_tail(d: &[u8], at: usize) -> bool {
    let Some(n) = bytes_at::<4>(d, at).map(u32::from_le_bytes) else {
        return false;
    };
    if n > 1 {
        return false;
    }
    let Some(a) = pointer_end(d, at.saturating_add(4), true) else {
        return false;
    };
    let Some(b) = pointer_end(d, a, false) else {
        return false;
    };
    match d.get(b..b.saturating_add(9)) {
        Some(&[t0, _, _, _, _, t5, t6, t7, t8]) => {
            t0 == 0 && t5 == 0 && [t6, t7, t8] == [0xff, 0xfe, 0xff]
        }
        _ => false,
    }
}

/// The map slot the root tail's first pointer back-references (§4l): the
/// root list's active section plane. `None` for a null pointer, an inline
/// new object, or a tail that does not parse.
fn root_tail_back_ref(d: &[u8], at: usize) -> Option<usize> {
    let tag = u16le(d, at.saturating_add(4))?;
    match tag {
        0 | 0xFFFF => None,
        0x7FFF => {
            let v = u32::from_le_bytes(bytes_at::<4>(d, at.saturating_add(6))?);
            (v & 0x8000_0000 == 0).then_some(v as usize)
        }
        t if t & 0x8000 != 0 => None,
        t => Some(t as usize),
    }
}

/// End offset of the MFC object pointer at `at`: null (`00 00`), a
/// back-reference (u16, or `7F FF` + u32), or — when `allow_new` — a new
/// object of an already-declared class (`0x8000 | slot`, or `7F FF` + u32
/// with the high bit set) or a `CRelationship` new-class declaration,
/// followed by a relationship body: 3-byte preamble + three pointers.
fn pointer_end(d: &[u8], at: usize, allow_new: bool) -> Option<usize> {
    let tag = u16le(d, at)?;
    let (new, body) = match tag {
        0 => return Some(at.saturating_add(2)),
        0xFFFF => {
            let len = u16le(d, at.saturating_add(4))? as usize;
            let name_at = at.saturating_add(6);
            if d.get(name_at..name_at.saturating_add(len))? != b"CRelationship" {
                return None;
            }
            (true, name_at.saturating_add(len))
        }
        0x7FFF => {
            let v = u32::from_le_bytes(bytes_at::<4>(d, at.saturating_add(2))?);
            (v & 0x8000_0000 != 0, at.saturating_add(6))
        }
        t => (t & 0x8000 != 0, at.saturating_add(2)),
    };
    if !new {
        return Some(body);
    }
    if !allow_new || d.get(body..body.saturating_add(3))? != [0, 0, 0] {
        return None;
    }
    let mut p = body.saturating_add(3);
    for _ in 0..3 {
        p = pointer_end(d, p, false)?;
    }
    Some(p)
}

fn find(d: &[u8], needle: &[u8]) -> Option<usize> {
    d.windows(needle.len()).position(|w| w == needle)
}

/// The `N` bytes at `off`, or none where the slice ends first.
fn bytes_at<const N: usize>(d: &[u8], off: usize) -> Option<[u8; N]> {
    d.get(off..)?.get(..N)?.try_into().ok()
}

fn u16le(d: &[u8], off: usize) -> Option<u16> {
    bytes_at::<2>(d, off).map(u16::from_le_bytes)
}

fn u32le(d: &[u8], off: usize) -> Option<u32> {
    bytes_at::<4>(d, off).map(u32::from_le_bytes)
}

#[cfg(test)]
mod budget_tests {
    use super::*;
    use crate::{ErrorKind, RawModel, ReadOptions, StreamDocument};

    fn corpus(name: &str) -> Vec<u8> {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/2017")
            .join(name);
        std::fs::read(path).unwrap()
    }

    /// The file with bytes after its last record, which the grammar refuses
    /// and the walk reads.
    fn refused(mut d: Vec<u8>) -> Vec<u8> {
        d.extend([0; 2048]);
        d
    }

    fn used(d: &[u8]) -> (u64, u64) {
        let budget = Budget::unlimited();
        let m = RawModel::parse_within(d, &budget).unwrap();
        let by_walk = |x: &crate::Diagnostic| matches!(x, crate::Diagnostic::ContinuousWalk { .. });
        assert!(m.diagnostics.iter().any(by_walk), "{:?}", m.diagnostics);
        budget.used()
    }

    /// Limits spread over what a read takes, the last one short of it by 1.
    fn below(whole: u64) -> impl Iterator<Item = u64> {
        (0..48).map(move |k| whole / 48 * k).chain([whole - 1])
    }

    #[test]
    fn the_walk_stops_at_every_limit_below_its_cost() {
        for name in ["box.skp", "house.skp", "attributes.skp", "pin-four.skp"] {
            let d = corpus(name);
            let whole = Budget::unlimited();
            let walked = walk(&d, &whole).unwrap_or_else(|f| panic!("{name}: {}", f.detail));
            let (work, memory) = whole.used();
            // Every byte is scanned, and the model section is then read.
            assert!(work >= (d.len() + walked.end - walked.root_list_at) as u64);
            assert!(memory >= (walked.map.len() * size_of::<Slot>()) as u64);
            let none = || ReadOptions::new();
            let limits = (below(work).map(|n| none().work(n)))
                .chain(below(memory).map(|n| none().memory(n)));
            for o in limits {
                let budget = o.budget();
                assert!(walk(&d, &budget).is_err(), "{name} {o:?}");
                assert!(budget.spent().is_some(), "{name} {o:?}");
            }
            let at = none().work(work).memory(memory).budget();
            assert!(walk(&d, &at).is_ok(), "{name}: at its cost");
        }
    }

    #[test]
    fn a_fallback_read_under_its_memory_is_a_limit() {
        for name in ["house.skp", "pin-four.skp"] {
            let d = refused(corpus(name));
            let whole = used(&d).1;
            for n in below(whole) {
                let budget = ReadOptions::new().memory(n).budget();
                let e = RawModel::parse_within(&d, &budget).unwrap_err();
                assert_eq!(e.kind(), ErrorKind::Limit, "{name} {n}: {e}");
            }
            let open = Budget::unlimited();
            StreamDocument::open_within(&d, &open).unwrap();
            for n in below(open.used().1) {
                let budget = ReadOptions::new().memory(n).budget();
                let e = StreamDocument::open_within(&d, &budget).unwrap_err();
                assert_eq!(e.kind(), ErrorKind::Limit, "{name} {n}: {e}");
            }
        }
    }

    /// `house.skp` with references added to the end of its definition list,
    /// each to the first definition of the list (`true`) or to its last.
    fn listed_again(more: &[bool]) -> Vec<u8> {
        let d = corpus("house.skp");
        let walked = walk(&d, crate::budget::unlimited()).ok().unwrap();
        let count_at = walked.defs[0].start - 4;
        let n = u32le(&d, count_at).expect("house.skp holds the count") as usize;
        let (first, mut last) = (walked.defs[0].slot, 0);
        let mut end = count_at + 4;
        for _ in 0..n {
            // A definition, or two bytes for one that was purged.
            match walked.defs.iter().find(|s| s.start == end) {
                Some(s) => (end, last) = (s.end, s.slot),
                None => end += 2,
            }
        }
        assert!(last > first, "the list has two definitions");
        let mut out = d[..count_at].to_vec();
        out.extend(((n + more.len()) as u32).to_le_bytes());
        out.extend(&d[count_at + 4..end]);
        for &f in more {
            let slot = if f { first } else { last };
            out.extend(u16::try_from(slot).unwrap().to_le_bytes());
        }
        out.extend(&d[end..]);
        refused(out)
    }

    /// A reference in the definition list to an earlier definition gives
    /// the one before it a range of slots that ends before it starts.
    #[test]
    fn a_definition_listed_again_reads() {
        used(&listed_again(&[true]));
        used(&listed_again(&[true, false]));
    }

    /// The faces each definition reaches, by name, the first of a name.
    fn faces_of(d: &[u8]) -> Vec<(String, usize)> {
        let m = crate::Model::parse(d).unwrap();
        let mut seen = std::collections::HashSet::new();
        (m.definitions())
            .filter_map(|id| {
                let name = m.definition(id)?.name().to_string();
                let faces = m.faces(crate::Entities::Definition(id)).count();
                seen.insert(name.clone()).then_some((name, faces))
            })
            .collect()
    }

    /// `house.skp` with its first definition listed again directly after
    /// itself.
    fn first_listed_twice_in_a_row() -> Vec<u8> {
        let d = corpus("house.skp");
        let walked = walk(&d, crate::budget::unlimited()).ok().unwrap();
        let first = &walked.defs[0];
        let count_at = first.start - 4;
        let n = u32le(&d, count_at).expect("house.skp holds the count");
        let mut out = d[..count_at].to_vec();
        out.extend((n + 1).to_le_bytes());
        out.extend(&d[first.start..first.end]);
        out.extend(u16::try_from(first.slot).unwrap().to_le_bytes());
        out.extend(&d[first.end..]);
        refused(out)
    }

    /// A repeated listing takes no range of its own: the definition listed
    /// before it keeps its entities, as every other does.
    #[test]
    fn a_definition_before_a_repeated_listing_keeps_its_entities() {
        let whole = faces_of(&listed_again(&[]));
        assert!(whole[0].1 > 0, "the first definition has a mesh");
        assert_eq!(faces_of(&first_listed_twice_in_a_row()), whole);
    }

    /// What a repeated listing walks is a copy of what the definitions hold,
    /// so it takes no run: every face and edge the walk read is in a run a
    /// container reaches. (The diagnostic of the byte scan's placing cannot
    /// say so here: the walk's reads are never placed.)
    #[test]
    fn a_definition_listed_again_leaves_no_run_with_no_owner() {
        let inputs = [
            ("walk-listed-again.skp", listed_again(&[true])),
            ("walk-listed-twice.skp", listed_again(&[true, false])),
            ("walk-listed-in-a-row.skp", first_listed_twice_in_a_row()),
        ];
        for (name, d) in inputs {
            if let Some(dir) = std::env::var_os("SKPWRIGHT_OWNERLESS_OUT") {
                std::fs::write(std::path::PathBuf::from(dir).join(name), &d).unwrap();
            }
            let m = crate::Model::parse(&d).unwrap();
            let by_walk =
                |x: &crate::Diagnostic| matches!(x, crate::Diagnostic::ContinuousWalk { .. });
            assert!(m.diagnostics().iter().any(by_walk), "{:?}", m.diagnostics());
            let raw = RawModel::parse(&d).unwrap();
            let read = raw.geometry.iter().fold((0, 0), |(f, e), r| {
                (f + r.mesh.faces.len(), e + r.mesh.edges.len())
            });
            let definitions = m.definitions().map(crate::Entities::Definition);
            let reached = std::iter::once(crate::Entities::Root)
                .chain(definitions)
                .fold((0, 0), |(f, e), w| {
                    (f + m.faces(w).count(), e + m.edges(w).count())
                });
            assert_eq!(reached, read, "{name}");
        }
    }

    /// Two bytes list a definition again. The listing is passed over, so the
    /// model holds the same geometry, and each costs no more than what notes
    /// that it was seen.
    #[test]
    fn a_definition_listed_again_copies_nothing() {
        let pairs = |n: usize| [true, false].repeat(n);
        let (one, many) = (listed_again(&pairs(1)), listed_again(&pairs(51)));
        let (few, lots) = (used(&one), used(&many));
        let held = |d: &[u8]| {
            let m = RawModel::parse(d).unwrap();
            let runs = m.geometry.iter().map(|g| {
                let mesh = &g.mesh;
                (mesh.vertices.len(), mesh.edges.len(), mesh.faces.len())
            });
            (m.definitions.len(), runs.collect::<Vec<_>>())
        };
        assert_eq!(held(&many), held(&one));
        // 100 more listings of two bytes each.
        let more = 100;
        assert!(lots.1 >= few.1 + more * size_of::<usize>() as u64);
        assert!(lots.1 <= few.1 + more * 128, "{few:?} {lots:?}");
        let budget = ReadOptions::new().memory(lots.1 - 1).budget();
        let e = RawModel::parse_within(&many, &budget).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Limit);
        let budget = ReadOptions::new().memory(lots.1).budget();
        RawModel::parse_within(&many, &budget).unwrap();
    }
}
