//! Byte-scan extractors for records that sit outside the geometry pointer graph:
//! materials, layers, scenes, guides, attribute dictionaries, component
//! definitions/instances, and embedded images. Each anchors on a robust on-disk
//! signature (usually a `FF FE FF <len>` UTF-16 string record) rather than a
//! full walk.
//!
//! Port of the `skpparse.*` scanners, `skpwalk.component_*`, and
//! `extract_images.extract_images`.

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
use crate::{AttrValue, Attribute, Definition, Guide, Image, Instance, Layer, Material, INCH};

// ---- shared low-level helpers ----

/// The `n` bytes of `d` at `off`, or `None` when fewer than `n` remain.
fn span(d: &[u8], off: usize, n: usize) -> Option<&[u8]> {
    d.get(off..)?.get(..n)
}

pub(crate) fn u16le(d: &[u8], off: usize) -> Option<u16> {
    le_bytes::<2>(d, off).map(u16::from_le_bytes)
}
pub(crate) fn u32le(d: &[u8], off: usize) -> Option<u32> {
    le_bytes::<4>(d, off).map(u32::from_le_bytes)
}
fn i32le(d: &[u8], off: usize) -> Option<i32> {
    u32le(d, off).map(|v| v as i32)
}
pub(crate) fn f64le(d: &[u8], off: usize) -> Option<f64> {
    le_bytes::<8>(d, off).map(f64::from_le_bytes)
}
/// The `N` bytes of `d` at `off`, or `None` when fewer than `N` remain.
pub(crate) fn le_bytes<const N: usize>(d: &[u8], off: usize) -> Option<[u8; N]> {
    d.get(off..)?.first_chunk::<N>().copied()
}

fn round_to(x: f64, ndigits: i32) -> f64 {
    let f = 10f64.powi(ndigits);
    (x * f).round() / f
}

/// The use-transparency rule shared by solid and textured materials: the
/// stored transparency applies only when the flag byte is set, else the
/// material is opaque. The result is the opacity, one minus it. Both call
/// sites still handle a MISSING f64/flag themselves (solid drops the
/// material as an invalid record; textured defaults to opaque) — this only holds the rule for when both bytes are present.
fn use_opacity(v: f64, flag: u8) -> f64 {
    if flag == 1 {
        round_to(1.0 - v, 4)
    } else {
        1.0
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len().saturating_mul(2));
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Strict UTF-16LE decode (skips on invalid, matching Python's try/except).
fn decode_strict(bytes: &[u8]) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units = bytes.as_chunks::<2>().0.iter();
    char::decode_utf16(units.map(|c| u16::from_le_bytes(*c)))
        .collect::<Result<String, _>>()
        .ok()
}

/// The `n` UTF-16 characters at `at`, charged before they are decoded: a
/// unit each, and the three bytes of text each takes at most. Records may
/// lie over each other in a damaged file, so the length of the file does
/// not bound what a scan decodes.
fn text_at(d: &[u8], at: usize, n: usize, budget: &Budget) -> Option<String> {
    let raw = span(d, at, n.checked_mul(2)?)?;
    budget.charge(n).ok()?;
    budget.reserve(n.checked_mul(3)?).ok()?;
    decode_strict(raw)
}

/// Approximates Python's `str.isprintable()` for the (ASCII-dominant) names we
/// filter: rejects control and separator characters, allows plain space.
pub(crate) fn is_printable(s: &str) -> bool {
    s.chars()
        .all(|c| c == ' ' || (!c.is_control() && !c.is_whitespace()))
}

/// All `FF FE FF <len:u8>` string-record markers as `(marker_start, len, end)`
/// where `end = marker_start + 4` (the start of the UTF-16 payload).
/// Non-overlapping, left-to-right (matches `re.finditer`).
///
/// The length of `d` is charged at once. The markers end where the budget
/// is spent, so a scan over them stops by itself.
fn str_markers<'a>(
    d: &'a [u8],
    budget: &'a Budget,
) -> impl Iterator<Item = (usize, usize, usize)> + 'a {
    let mut p = 0usize;
    let _ = budget.charge(d.len());
    std::iter::from_fn(move || {
        if budget.spent().is_some() {
            return None;
        }
        while let Some(&[a, b, c, len]) = d.get(p..).and_then(|t| t.first_chunk::<4>()) {
            let start = p;
            p = start.checked_add(1)?;
            if a == 0xFF && b == 0xFE && c == 0xFF {
                p = start.checked_add(4)?;
                return Some((start, usize::from(len), p));
            }
        }
        None
    })
}

// ---- materials ----

/// All materials in file order, plus every shared-texture back-reference
/// as `(material index, referenced CDib global map slot)` — the caller
/// resolves those slots to owning materials once the §4s anchor is known
/// (the byte scan alone cannot place slots globally).
///
/// Offsets past the end of the file are only ever used for lookups, which
/// then find nothing, so they saturate.
pub(crate) fn materials(d: &[u8], budget: &Budget) -> (Vec<Material>, Vec<(usize, u16)>) {
    let n = d.len();
    let mut out = Vec::new();
    let mut shared_refs = Vec::new();
    for (_start, len, end) in str_markers(d, budget) {
        if len == 0 {
            continue;
        }
        let Some(name) = text_at(d, end, len, budget) else {
            continue;
        };
        if !is_printable(&name) {
            continue;
        }
        let Some(e) = len.checked_mul(2).and_then(|x| end.checked_add(x)) else {
            continue;
        };
        if span(d, e, 2) == Some(b"\x00\x00")
            && span(d, e.saturating_add(6), 4) == Some(b"\xff\xfe\xff\x00")
        {
            // solid: name + 00 00 + RGBA + empty texpath + 8B +
            // transparency:f64 + USE-TRANSPARENCY flag byte. The stored
            // f64 applies ONLY when the flag is set — materials routinely
            // carry stale 0.0/0.5 values with the flag off and render
            // fully opaque (byte-proven against .dae ground truth across
            // the corpus and two production models).
            let opacity = match (f64le(d, e.saturating_add(18)), d.get(e.saturating_add(26))) {
                (Some(v), Some(&flag)) => use_opacity(v, flag),
                _ => continue,
            };
            let Some(rgba) = le_bytes::<4>(d, e.saturating_add(2)) else {
                continue;
            };
            if budget.reserve_of::<Material>(1).is_err() {
                break;
            }
            out.push(Material::Solid {
                name,
                rgba,
                opacity,
                colorize_type: u32le(d, e.saturating_add(14)).unwrap_or(0),
            });
        } else if span(d, e, 6) == Some(b"\x01\x00\x00\x00\x03\x80") {
            // textured: name flag + CDib(0x8003) + image + applied size + filename.
            // The filename sits AFTER the inline image payload, whose length is
            // declared at e+10 (§4f / §4s CDib = subtype + len + payload) — so
            // skip it exactly instead of scanning a fixed window (a fixed 40 KB
            // window lost every texture bigger than it: house.skp's birch.jpg
            // is 1.7 MB, Wallpaper_Dog_Bone.jpg 56 KB).
            let mut tex = None;
            if let Some(je) = u32le(d, e.saturating_add(10))
                .and_then(|ln| e.checked_add(14)?.checked_add(ln as usize))
            {
                let win_end = je.saturating_add(512).min(n);
                if let Some(win) = d.get(je..win_end) {
                    for (_ws, wlen, wend) in str_markers(win, budget) {
                        if let Some(s) = text_at(win, wend, wlen, budget) {
                            let low = s.to_lowercase();
                            if [".jpg", ".jpeg", ".png", ".tif", ".bmp"]
                                .iter()
                                .any(|ext| low.ends_with(ext))
                            {
                                tex = Some(s);
                                break;
                            }
                        }
                    }
                }
            }
            // §4v: a subtype-1 (JPEG) payload is followed by a u32 (70/99
            // observed, TBD) BEFORE the applied-size f64 pair; a subtype-4
            // (PNG) payload is followed by w/h directly. The unconditional
            // +4 here used to report PNG applied sizes as 0×0.
            let asize = u32le(d, e.saturating_add(10)).and_then(|ln| {
                let mut je = e.checked_add(14)?.checked_add(ln as usize)?;
                if u32le(d, e.saturating_add(6)) == Some(1) {
                    je = je.checked_add(4)?;
                }
                match (f64le(d, je), f64le(d, je.checked_add(8)?)) {
                    (Some(w), Some(h)) => Some((w, h)),
                    _ => None,
                }
            });
            // Phase 3.5: the inline CDib payload starts at e+14 with the
            // declared length at e+10 — the exact bytes the standalone
            // image carver finds at the same offset.
            let image_bytes = u32le(d, e.saturating_add(10)).and_then(|ln| {
                let start = e.checked_add(14)?;
                let payload = span(d, start, ln as usize)?;
                if !(payload.starts_with(b"\x89PNG") || payload.starts_with(b"\xff\xd8\xff")) {
                    return None;
                }
                budget.copy(payload.len()).ok()?;
                Some(payload.to_vec())
            });
            // End of the filename record: the rich tail (§8.1) — average
            // colors and opacity — sits at fixed offsets from here.
            let ce = u32le(d, e.saturating_add(10)).and_then(|ln| {
                let mut je = e.checked_add(14)?.checked_add(ln as usize)?;
                if u32le(d, e.saturating_add(6)) == Some(1) {
                    je = je.checked_add(4)?;
                }
                let fe = je.checked_add(16)?; // past the applied-size f64 pair
                mfc_str_end_at(d, fe)
            });
            // §4v: the average RGBA sits right after the filename record —
            // the colour .dae exports use as the material's diffuse.
            let avg_rgba = ce.and_then(|ce| le_bytes::<4>(d, ce));
            // §8.2: the u32 after a JPEG payload is its quality setting.
            let jpeg_quality = u32le(d, e.saturating_add(10)).and_then(|ln| {
                (u32le(d, e.saturating_add(6)) == Some(1))
                    .then(|| u32le(d, e.checked_add(14)?.checked_add(ln as usize)?))
                    .flatten()
                    .filter(|q| *q <= 100)
            });
            let (colorized, texture_avg_rgba) = ce.map_or((false, None), |ce| textured_kind(d, ce));
            if budget.reserve_of::<Material>(1).is_err() {
                break;
            }
            out.push(Material::Textured {
                name,
                texture: tex,
                applied_size_in: asize,
                jpeg_quality,
                image_bytes,
                avg_rgba,
                colorized,
                texture_avg_rgba,
                colorize_type: ce
                    .and_then(|ce| u32le(d, ce.saturating_add(17)))
                    .unwrap_or(0),
                opacity: ce.map_or(1.0, |ce| textured_opacity(d, ce)),
            });
        } else if span(d, e, 4) == Some(b"\x01\x00\x00\x00")
            && d.get(e.saturating_add(5)).is_some_and(|&b| b & 0x80 == 0)
        {
            // textured, SHARED image (§4s addendum): the texture pointer is an
            // MFC back-ref u16 to an earlier material's CDib object instead of
            // an inline `03 80` — house.skp's "[Wood Floor Light]1" duplicate
            // refs slot 23, the original's dib. Layout: flag u32(1) + ref u16 +
            // f64 width + f64 height + filename + avg RGBA.
            let asize = match (
                f64le(d, e.saturating_add(6)),
                f64le(d, e.saturating_add(14)),
            ) {
                (Some(w), Some(h)) if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 => {
                    Some((w, h))
                }
                _ => continue,
            };
            let Some(fe) = e.checked_add(22) else {
                continue;
            };
            let tex = mfc_str_at(d, fe, budget).filter(|s| {
                let low = s.to_lowercase();
                [".jpg", ".jpeg", ".png", ".tif", ".bmp"]
                    .iter()
                    .any(|ext| low.ends_with(ext))
            });
            if tex.is_none() {
                continue; // not the back-ref texture shape after all
            }
            let ce = mfc_str_end_at(d, fe);
            let avg_rgba = ce.and_then(|ce| le_bytes::<4>(d, ce));
            // The back-ref word is the owning material's CDib global map
            // slot; the caller copies that material's bytes here.
            if let Some(r) = u16le(d, e.saturating_add(4)) {
                if budget.reserve_of::<(usize, u16)>(1).is_err() {
                    break;
                }
                shared_refs.push((out.len(), r));
            }
            if budget.reserve_of::<Material>(1).is_err() {
                break;
            }
            out.push(Material::Textured {
                name,
                texture: tex,
                applied_size_in: asize,
                jpeg_quality: None,
                image_bytes: None, // shared: bytes live on the referenced material
                avg_rgba,
                colorized: ce.is_some_and(|ce| textured_kind(d, ce).0),
                texture_avg_rgba: ce.and_then(|ce| textured_kind(d, ce).1),
                colorize_type: ce
                    .and_then(|ce| u32le(d, ce.saturating_add(17)))
                    .unwrap_or(0),
                opacity: ce.map_or(1.0, |ce| textured_opacity(d, ce)),
            });
        }
    }
    (out, shared_refs)
}

/// Whether a textured record is colorized (type 2) and the average
/// color of its image (§8.1), `ce` = the end of the texture-filename
/// record: the material's color, a byte, the image's average color,
/// the empty string, then the type.
fn textured_kind(d: &[u8], ce: usize) -> (bool, Option<[u8; 4]>) {
    if span(d, ce.saturating_add(9), 4) != Some(b"\xff\xfe\xff\x00") {
        return (false, None);
    }
    let average = le_bytes::<4>(d, ce.saturating_add(5));
    (u32le(d, ce.saturating_add(13)) == Some(2), average)
}

/// Opacity from a textured record's rich tail (§8.1), `ce` = the end of
/// the texture-filename record: average RGBA + 1 byte + second average +
/// empty string + u32 + 4 bytes precede the transparency f64, and the
/// use-transparency flag byte follows it. Same semantics as solids — the
/// stored value applies ONLY when the flag is set (house.skp's
/// "[Translucent Glass Tinted]" stores 0.52 flag-on, the transparency
/// its .dae export carries as an `RGB_ZERO` transparent color, so it
/// shows at 0.48 opacity; every flag-off textured material across the
/// corpus and the theater benchmark reads opaque).
fn textured_opacity(d: &[u8], ce: usize) -> f64 {
    // the empty-string record anchors the fixed offsets; any other tail
    // shape is undecoded — read opaque rather than misaligned bytes.
    if span(d, ce.saturating_add(9), 4) != Some(b"\xff\xfe\xff\x00") {
        return 1.0;
    }
    match (
        f64le(d, ce.saturating_add(21)),
        d.get(ce.saturating_add(29)),
    ) {
        (Some(v), Some(&flag)) => use_opacity(v, flag),
        _ => 1.0,
    }
}

/// Decode the MFC utf16 string record at exactly `off`, if one is there.
pub(crate) fn mfc_str_at(d: &[u8], off: usize, budget: &Budget) -> Option<String> {
    let (len, chars_at) = crate::carchive::mfc_strlen(d, off)?;
    text_at(d, chars_at, len, budget)
}

/// End offset of the MFC utf16 string record at exactly `off` — one past
/// its last character byte, where the record's tail data starts.
pub(crate) fn mfc_str_end_at(d: &[u8], off: usize) -> Option<usize> {
    let (len, chars_at) = crate::carchive::mfc_strlen(d, off)?;
    chars_at.checked_add(len.checked_mul(2)?)
}

// ---- scenes ----

/// True when a CCamera object starts at `at` (§10.6): its new-class record
/// or a class reference, then a body whose up vector (the third f64
/// triple) is a finite unit vector.
pub(crate) fn camera_at(d: &[u8], at: usize) -> bool {
    let Some(tag) = u16le(d, at) else {
        return false;
    };
    let body = if tag == 0xFFFF {
        // schema u16, name length u16, name
        if span(d, at.saturating_add(4), 9) != Some(b"\x07\x00CCamera") {
            return false;
        }
        let Some(body) = at.checked_add(13) else {
            return false;
        };
        body
    } else if tag & 0x8000 != 0 {
        let Some(body) = at.checked_add(2) else {
            return false;
        };
        body
    } else {
        return false;
    };
    let up: Option<Vec<f64>> = (6usize..9)
        .map(|i| f64le(d, body.saturating_add(i.saturating_mul(8))))
        .collect();
    match up.as_deref() {
        Some(&[a, b, c]) if [a, b, c].iter().all(|x| x.is_finite()) => {
            ((a * a + b * b + c * c).sqrt() - 1.0).abs() < 1e-6
        }
        _ => false,
    }
}

/// True when the object tag in front of the 3-byte preamble at `pre` is
/// the `CViewPage` new-class record or a class reference (plain or
/// escalated).
pub(crate) fn viewpage_tag_before(d: &[u8], pre: usize) -> bool {
    if let Some(s) = pre.checked_sub(15) {
        if span(d, s, 2) == Some(b"\xff\xff")
            && span(d, s.saturating_add(4), 11) == Some(b"\x09\x00CViewPage")
        {
            return true;
        }
    }
    // `7F FF` + u32 class reference (§11): the u32's high bit marks a class
    if let Some(s) = pre.checked_sub(6) {
        if u16le(d, s) == Some(0x7FFF) {
            return u32le(d, s.saturating_add(2)).is_some_and(|t| t & 0x8000_0000 != 0);
        }
    }
    pre.checked_sub(2)
        .and_then(|s| u16le(d, s))
        .is_some_and(|t| t & 0x8000 != 0 && t != 0xFFFF)
}

// ---- layers ----

pub(crate) fn layers(d: &[u8], budget: &Budget) -> Vec<Layer> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (start, len, end) in str_markers(d, budget) {
        if len == 0 {
            continue;
        }
        let Some(s) = text_at(d, end, len, budget) else {
            continue;
        };
        if let Some(display) = s.strip_prefix("Layer_") {
            if !seen.contains(display) && start >= 4 {
                // The name once more in `seen` and once in the layer.
                let row = display
                    .len()
                    .saturating_mul(2)
                    .saturating_add(size_of::<(String, Layer)>());
                if budget.reserve(row).is_err() {
                    break;
                }
                let Some(e) = len.checked_mul(2).and_then(|x| end.checked_add(x)) else {
                    continue;
                };
                seen.insert(display.to_string());
                // the u32 just before 'Layer_<name>' is the hidden flag (1=hidden).
                let hidden = start
                    .checked_sub(4)
                    .and_then(|at| u32le(d, at))
                    .unwrap_or(0);
                let rgba = le_bytes::<4>(d, e.saturating_add(2)).unwrap_or([0, 0, 0, 0]);
                out.push(Layer {
                    name: display.to_string(),
                    visible: hidden == 0,
                    rgba,
                });
            }
        }
    }
    out
}

// ---- guides ----

pub(crate) fn guides(d: &[u8], budget: &Budget) -> Vec<Guide> {
    let needle = b"CConstructionLine";
    let mut out = Vec::new();
    if budget.charge(d.len()).is_err() {
        return out;
    }
    let mut i = 0usize;
    while let Some(win) = span(d, i, needle.len()) {
        if win == needle {
            // skip preamble + drawbase
            let Some(p) = i.checked_add(needle.len()).and_then(|x| x.checked_add(15)) else {
                break;
            };
            let at = |k: usize| p.saturating_add(k);
            if let (Some(px), Some(py), Some(pz), Some(dx), Some(dy), Some(dz)) = (
                f64le(d, at(0)),
                f64le(d, at(8)),
                f64le(d, at(16)),
                f64le(d, at(24)),
                f64le(d, at(32)),
                f64le(d, at(40)),
            ) {
                let pt = [px, py, pz];
                let dr = [dx, dy, dz];
                let mag = (dr[0] * dr[0] + dr[1] * dr[1] + dr[2] * dr[2]).sqrt();
                if pt.iter().all(|x| x.abs() < 1e5) && (mag - 1.0).abs() < 1e-6 {
                    if budget.reserve_of::<Guide>(1).is_err() {
                        break;
                    }
                    let point_m = pt.map(|x| x / INCH);
                    out.push(Guide {
                        twin: crate::twin::Twin::new(pt, point_m),
                        def_index: None,
                        point_m,
                        direction: dr,
                        pid: 0,
                        bounds: [
                            f64le(d, at(48)).unwrap_or(-1e30),
                            f64le(d, at(56)).unwrap_or(1e30),
                        ],
                        // The drawing base before the point.
                        layer: u16le(d, p.saturating_sub(2)).unwrap_or(0),
                        material: u16le(d, p.saturating_sub(10)).filter(|m| *m != 0),
                        hidden: d.get(p.saturating_sub(8)).is_some_and(|b| *b != 0),
                        casts_shadows: d.get(p.saturating_sub(7)).is_none_or(|b| *b != 0),
                        receives_shadows: d.get(p.saturating_sub(6)).is_none_or(|b| *b != 0),
                        stipple: 0xFFFF,
                    });
                }
            }
        }
        i = i.saturating_add(1);
    }
    out
}

/// The solid materials of a stream-container file as `(name, file offset of the RGBA
/// bytes)`: the transparency f64 follows at +16 and its use flag at +24
/// (§8.1).
/// The detection is the one `materials` applies to the solid shape.
pub(crate) fn solid_material_sites(d: &[u8], budget: &Budget) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for (_start, len, end) in str_markers(d, budget) {
        if len == 0 {
            continue;
        }
        let Some(name) = text_at(d, end, len, budget) else {
            continue;
        };
        if !is_printable(&name) {
            continue;
        }
        let Some(e) = len.checked_mul(2).and_then(|x| end.checked_add(x)) else {
            continue;
        };
        if span(d, e, 2) == Some(b"\x00\x00")
            && span(d, e.saturating_add(6), 4) == Some(b"\xff\xfe\xff\x00")
        {
            // Once here and once in the caller's table.
            if budget.reserve_of::<(String, usize)>(2).is_err() {
                break;
            }
            out.push((name, e.saturating_add(2)));
        }
    }
    out
}

// ---- attributes ----

pub(crate) fn attributes(d: &[u8], budget: &Budget) -> Vec<Attribute> {
    let mut out = Vec::new();
    for (_start, len, end) in str_markers(d, budget) {
        if len == 0 {
            continue;
        }
        let Some(key) = text_at(d, end, len, budget) else {
            continue;
        };
        // skip C[A-Z]... class names (schema byte collides with a type tag)
        let is_class = {
            let mut c = key.chars();
            matches!((c.next(), c.next()), (Some('C'), Some(b)) if b.is_ascii_uppercase())
        };
        if !is_printable(&key) || is_class {
            continue;
        }
        let Some(e) = len.checked_mul(2).and_then(|x| end.checked_add(x)) else {
            continue;
        };
        let t = d.get(e).copied().unwrap_or(0);
        if matches!(t, 4 | 6 | 7) && budget.reserve_of::<Attribute>(1).is_err() {
            break;
        }
        let v = e.saturating_add(1);
        match t {
            0x04 => {
                if let Some(v) = i32le(d, v) {
                    if v.unsigned_abs() < 1_000_000 {
                        out.push(Attribute {
                            key,
                            value: AttrValue::Int(v),
                        });
                    }
                }
            }
            0x06 => {
                if let Some(v) = f64le(d, v) {
                    if !v.is_nan() && v.abs() < 1e6 {
                        out.push(Attribute {
                            key,
                            value: AttrValue::F64(v),
                        });
                    }
                }
            }
            0x07 => {
                if let Some(b) = d.get(v).copied() {
                    if b == 0 || b == 1 {
                        out.push(Attribute {
                            key,
                            value: AttrValue::Bool(b == 1),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    out
}

// ---- component definitions / instances / tree ----

struct RawDef {
    name: String,
    guid: String,
    off: usize,
}

fn component_definitions(d: &[u8], budget: &Budget) -> Vec<RawDef> {
    let mut out = Vec::new();
    for (start, len, end) in str_markers(d, budget) {
        if len == 0 {
            continue;
        }
        let Some(name) = text_at(d, end, len, budget) else {
            continue;
        };
        let Some(after) = len.checked_mul(2).and_then(|x| end.checked_add(x)) else {
            continue;
        };
        if is_printable(&name)
            && span(d, after, 8) == Some(b"\xff\xfe\xff\x00\xff\xfe\xff\x00")
            && start >= 18
        {
            // The row and the 32 digits of its GUID.
            let Some(guid) = start.checked_sub(18).and_then(|s| span(d, s, 16)) else {
                continue;
            };
            if budget
                .reserve(size_of::<RawDef>().saturating_add(32))
                .is_err()
            {
                break;
            }
            out.push(RawDef {
                name,
                guid: hex(guid),
                off: start,
            });
        }
    }
    out
}

struct RawInst {
    defref: u16,
    off: usize,
    translation_m: [f64; 3],
    transform: [f64; 13],
}

fn component_instances(d: &[u8], budget: &Budget) -> Vec<RawInst> {
    let n = d.len();
    let mut out = Vec::new();
    if budget.charge(n).is_err() {
        return out;
    }
    let mut o = 16usize;
    while o.saturating_add(104) < n {
        if o >= 14
            && span(d, o.saturating_add(96), 8) == Some(b"\x00\x00\x00\x00\x00\x00\xf0\x3f")
            && span(d, o.saturating_sub(12), 10)
                == Some(b"\x00\x00\x00\x01\x01\x00\x00\x00\x00\x00")
        {
            let defref = u16le(d, o.saturating_sub(2)).unwrap_or(0);
            if defref != 0 {
                let mut v = [0f64; 13];
                let mut ok = true;
                for (k, slot) in v.iter_mut().enumerate() {
                    match f64le(d, o.saturating_add(k.saturating_mul(8))) {
                        Some(x) => *slot = x,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                let rows_unit = ok
                    && v.as_chunks::<3>().0.iter().take(3).all(|&[a, b, c]| {
                        let m = (a * a + b * b + c * c).sqrt();
                        (m - 1.0).abs() < 1e-9
                    });
                if rows_unit {
                    if budget.reserve_of::<RawInst>(1).is_err() {
                        break;
                    }
                    let [.., tx, ty, tz, _] = v;
                    out.push(RawInst {
                        defref,
                        off: o,
                        translation_m: [
                            round_to(tx / INCH, 5),
                            round_to(ty / INCH, 5),
                            round_to(tz / INCH, 5),
                        ],
                        transform: v,
                    });
                    o = o.saturating_add(104);
                    continue;
                }
            }
        }
        o = o.saturating_add(1);
    }
    out
}

/// Structural instance→definition link (Phase 1.2). The file DECLARES each
/// definition's archive map index in the pre-list prelude
/// (`GeometryRun::def_index`), and an instance's def-ref u16 is exactly that
/// index. What remains is pairing each declared run with its definition
/// NAME: a definition record serializes as `… <entity list> … <name> …`, so
/// the name record follows its list — each framed run claims the first
/// name record after `run.start`, bracketed by the next framed run's start.
/// Returns `defref → index into defs` only when the pairing is COMPLETE
/// (every definition claimed by exactly one declared run, every instance
/// def-ref covered); a partial pairing means some list never surfaced
/// structurally, and guessing would mislink.
///
/// `defs` and `runs` are in file order, so the brackets do not overlap and
/// the record a run claims is found by halving.
fn structural_link(
    defs: &[RawDef],
    insts: &[RawInst],
    runs: &[crate::GeometryRun],
) -> Option<std::collections::HashMap<u16, usize>> {
    let declared: Vec<(usize, usize)> = runs // (start, def_index), file order
        .iter()
        .filter_map(|r| r.def_index.map(|i| (r.start, i)))
        .collect();
    if declared.len() < defs.len() {
        return None;
    }
    let mut link = std::collections::HashMap::new();
    let mut claimed = vec![false; defs.len()];
    for (k, &(start, idx)) in declared.iter().enumerate() {
        let upper = declared
            .get(k.saturating_add(1))
            .map_or(usize::MAX, |&(s, _)| s);
        let j = defs.partition_point(|x| x.off <= start);
        if defs.get(j).is_some_and(|x| x.off < upper) {
            if let Some(c) = claimed.get_mut(j) {
                *c = true;
            }
            // A def-ref is a u16: an index past it is no instance's target,
            // so it links nothing rather than a wrapped one.
            if let Ok(key) = u16::try_from(idx) {
                if link.insert(key, j).is_some() {
                    return None; // duplicate declared index — ambiguous
                }
            }
        }
    }
    if !claimed.iter().all(|&c| c) {
        return None;
    }
    if !insts.iter().all(|i| link.contains_key(&i.defref)) {
        return None;
    }
    Some(link)
}

/// Component hierarchy: definitions (name+guid) and instances linked to
/// their definition name. Primary: the structural declared-map-index link
/// (Phase 1.2). Fallback (RECORDED as `Diagnostic::HeuristicLinkage`): the
/// previously validated positional zip — instance def-refs sorted ascending
/// correspond to definitions in serialization (file-offset) order.
#[allow(clippy::type_complexity)]
pub(crate) fn component_tree(
    d: &[u8],
    runs: &[crate::GeometryRun],
    budget: &Budget,
) -> (
    Vec<Definition>,
    Vec<Instance>,
    Vec<(u32, usize)>,
    Vec<crate::Diagnostic>,
) {
    let mut defs = component_definitions(d, budget);
    defs.sort_by_key(|x| x.off);
    let insts = component_instances(d, budget);
    let mut diagnostics = Vec::new();
    // The rows below, each with its share of the tables that link them.
    // A definition's name is copied for each instance that has it.
    const LINK: usize = 4 * size_of::<(usize, usize)>();
    let texts: usize = defs.iter().fold(0usize, |acc, x| {
        acc.saturating_add(x.name.len().saturating_add(x.guid.len()))
    });
    let paid = budget
        .charge(
            runs.len()
                .saturating_add(defs.len())
                .saturating_add(insts.len()),
        )
        .and_then(|()| budget.copy(texts))
        .and_then(|()| budget.reserve(runs.len().saturating_mul(LINK)))
        .and_then(|()| {
            budget.reserve(
                defs.len()
                    .saturating_mul(LINK.saturating_add(size_of::<Definition>())),
            )
        })
        .and_then(|()| {
            budget.reserve(
                insts
                    .len()
                    .saturating_mul(LINK.saturating_add(size_of::<Instance>())),
            )
        });
    if paid.is_err() {
        return Default::default();
    }

    let link = match structural_link(&defs, &insts, runs) {
        Some(link) => link,
        None => {
            if !defs.is_empty() && !insts.is_empty() {
                diagnostics.push(crate::Diagnostic::HeuristicLinkage {
                    definitions: defs.len(),
                });
            }
            let mut drefs: Vec<u16> = insts.iter().map(|i| i.defref).collect();
            drefs.sort_unstable();
            drefs.dedup();
            if drefs.len() == defs.len() {
                drefs.iter().enumerate().map(|(k, &dr)| (dr, k)).collect()
            } else {
                std::collections::HashMap::new()
            }
        }
    };

    let definitions = defs
        .iter()
        .map(|x| Definition {
            name: x.name.clone(),
            guid: x.guid.clone(),
            kind: Default::default(),
            description: String::new(),
            source_path: String::new(),
            behavior: Default::default(),
            timestamp: 0,
            map_index: None, // byte-scan path: the global slot is unknown
            thumbnail: None,
            thumbnail_camera: None,
            flag: true,
            point_m: [0.0; 3],
            twin: Default::default(),
        })
        .collect();
    let instances = insts
        .iter()
        .map(|i| Instance {
            pid: 0,
            slot: None,
            definition: link.get(&i.defref).and_then(|&k| {
                let name = &defs.get(k)?.name;
                budget.copy(name.len()).ok()?;
                Some(name.clone())
            }),
            defref: i.defref as u32,
            offset: i.off,
            translation_m: i.translation_m,
            transform: i.transform,
            name: None,     // byte-scan path: instance names are unread
            is_group: None, // byte-scan path: CGroup/CComponentInstance alike
            material: None, // byte-scan path: the drawbase is unread
            hidden: None,
            layer: None,
            guid: String::new(),
            casts_shadows: None,
            receives_shadows: None,
            locked: None,
        })
        .collect();
    let mut definition_links: Vec<(u32, usize)> =
        link.into_iter().map(|(dr, k)| (dr as u32, k)).collect();
    definition_links.sort_unstable();
    (definitions, instances, definition_links, diagnostics)
}

// ---- embedded images (CDib carving) ----

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPG_MAGIC: &[u8] = b"\xff\xd8\xff";

pub(crate) fn images(d: &[u8], budget: &Budget) -> Vec<Image> {
    let n = d.len();
    let mut out = Vec::new();
    if budget.charge(n).is_err() {
        return out;
    }
    let mut m = 0usize;
    while m < n {
        let tail = d.get(m..).unwrap_or(&[]);
        let png = tail.starts_with(PNG_MAGIC);
        let (matched, mlen) = if png {
            (true, PNG_MAGIC.len())
        } else if tail.starts_with(JPG_MAGIC) {
            (true, JPG_MAGIC.len())
        } else {
            (false, 1)
        };
        if matched {
            if let Some(before) = m.checked_sub(8) {
                let fmt = u32le(d, before).unwrap_or(0);
                let length = u32le(d, before.saturating_add(4)).unwrap_or(0) as usize;
                if (fmt == 1 || fmt == 4) && (8..=n.saturating_sub(m)).contains(&length) {
                    // The row and the three letters of its kind.
                    if budget
                        .reserve(size_of::<Image>().saturating_add(3))
                        .is_err()
                    {
                        break;
                    }
                    let kind = if png { "png" } else { "jpg" };
                    out.push(Image {
                        kind: kind.to_string(),
                        bytes: length,
                    });
                }
            }
            m = m.saturating_add(mlen);
        } else {
            m = m.saturating_add(1);
        }
    }
    out
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    /// A textured material whose image is said to be `image` bytes long.
    fn textured(image: usize) -> Vec<u8> {
        let mut d = b"\xff\xfe\xff\x01m\x00\x01\x00\x00\x00\x03\x80".to_vec();
        d.extend(4u32.to_le_bytes());
        d.extend((image as u32).to_le_bytes());
        d.extend(b"\x89PNG");
        d
    }

    /// Records that lie in each other's image copy the rest of the file
    /// each: quadratic in memory, and charged.
    #[test]
    fn an_image_is_charged_each_time_it_is_copied() {
        let one = textured(0).len();
        let n = 200;
        let mut d = Vec::new();
        for k in 0..n {
            d.extend(textured((n - k) * one - (one - 4)));
        }
        let whole = Budget::unlimited();
        let (found, _) = materials(&d, &whole);
        let held = found.iter().map(|m| match m {
            Material::Textured {
                image_bytes: Some(b),
                ..
            } => b.len(),
            _ => 0,
        });
        let held: usize = held.sum();
        assert_eq!(found.len(), n);
        assert!(held > n * d.len() / 3, "{held}");
        assert!(whole.used().0 >= (held + d.len()) as u64);
        assert!(whole.used().1 >= held as u64);
        let budget = crate::ReadOptions::new().memory(held as u64 / 2).budget();
        assert!(materials(&d, &budget).0.len() < n);
        assert!(budget.spent().is_some());
    }

    /// Markers four bytes apart, each with the longest short name.
    #[test]
    fn overlapping_names_are_charged_each_time() {
        let d = b"\xff\xfe\xff\xfe".repeat(1000);
        let budget = Budget::unlimited();
        attributes(&d, &budget);
        assert!(budget.used().0 > 100 * d.len() as u64 / 2);
    }
}
