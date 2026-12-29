//! The 2017 settings records (SKP_FORMAT §10.6–§10.10) decoded into the
//! typed structs of [`crate::settings`]. These are signature scans over
//! the archive bytes, like the extractors in [`crate::extract`]; the
//! text, dimension and font entities come from the continuous walk's map
//! when the caller has one.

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
use crate::carchive::{Child, Slot};
use crate::entity::Entity;
use crate::extract::{
    camera_at, f64le, le_bytes, mfc_str_at, mfc_str_end_at, u16le, u32le, viewpage_tag_before,
};
use crate::model::Error;
use crate::settings::*;
use crate::twin::Twin;
use crate::INCH;
use std::collections::{HashMap, HashSet};

/// Everything this module decodes.
#[derive(Default)]
pub(crate) struct Settings17 {
    pub camera: Option<Camera>,
    pub rendering: Option<RenderingOptions>,
    pub shadows: Option<ShadowInfo>,
    pub scenes: Vec<Scene>,
    pub selected_scene: Option<usize>,
    pub styles: Vec<Style>,
    pub active_style: Option<usize>,
    pub watermarks: Vec<Watermark>,
    pub fonts: Vec<Font>,
    pub texts: Vec<Text>,
    pub dimensions: Vec<Dimension>,
    pub radial_dimensions: Vec<RadialDimension>,
    pub axes: Option<Axes>,
    pub text_defaults: Option<TextDefaults>,
    pub dimension_defaults: Option<DimensionDefaults>,
    pub anti_aliased_textures: Option<bool>,
    pub style_modified: bool,
    /// Of each scene without a thumbnail whose release stores one: its
    /// index in `scenes` and its first thumbnail byte (§10.10).
    pub(crate) scene_flags: Vec<(usize, u8)>,
    /// Map slot → index into `fonts`, for resolving font references.
    pub(crate) font_index: std::collections::HashMap<usize, usize>,
    /// The grammar's: each saved style's record items, by its place in
    /// `styles`.
    pub(crate) style_items: Vec<Vec<crate::stream_file::StyleItem>>,
    /// The grammar's: the slot of each of `styles`.
    pub(crate) listed_styles: Vec<u32>,
    /// The grammar's: the slot of the record of each watermark, by the style
    /// that lists it, `None` for the current settings, and its place there.
    pub(crate) watermark_slots: Vec<((Option<usize>, usize), u32)>,
    /// The grammar's: the current style's record.
    pub(crate) current_style: Option<CurrentStyle17>,
    /// What the reader left out for the file's release (§14.4).
    pub(crate) diagnostics: Vec<crate::Diagnostic>,
}

/// The release whose layouts the file is read by: the one it names, and
/// release 2020 for a label past the stream releases. A header naming none
/// reads as release 2017.
fn stream_release(d: &[u8]) -> crate::Release {
    crate::header::parse_header(d)
        .and_then(|h| crate::Release::of_version(&h.version))
        .map_or(crate::Release::R2017, |r| match r.container() {
            crate::Container::Stream => r,
            _ => crate::Release::R2020,
        })
}

/// The `n` bytes of `d` at `off`, or `None` when fewer than `n` remain.
fn span(d: &[u8], off: usize, n: usize) -> Option<&[u8]> {
    d.get(off..)?.get(..n)
}

/// The current style's record (§10.8) as the grammar read it.
pub(crate) struct CurrentStyle17 {
    pub(crate) name: String,
    /// In hex, as [`crate::Style::guid`] is.
    pub(crate) guid: String,
    /// Its items as stored.
    pub(crate) held: Vec<crate::stream_file::StyleItem>,
    /// The display settings with the fields its items set.
    pub(crate) settings: RenderingOptions,
    /// Its items the settings do not name.
    pub(crate) items: Vec<crate::StyleItem>,
    pub(crate) strokes: Option<Strokes>,
}

/// Read the settings, charged to `budget`: the length of the file for each
/// scan over it, and what a record found holds. A record may lie over
/// another in a damaged file, so each pays for itself. Where the budget is
/// spent the scans end with what they have.
pub(crate) fn read(
    d: &[u8],
    map: Option<&[Slot]>,
    layer_slots: &[usize],
    budget: &Budget,
) -> Settings17 {
    let mut s = Settings17::default();
    let mut displayed = false;
    // Releases below 6 hold a shorter display-settings block with parts
    // missing (§14.4); the offsets here are release 2017's, so no display
    // settings are read from them. Of release 3 no camera is read either,
    // nor whether shadows are displayed.
    let release = stream_release(d);
    let rendering_known = release >= crate::Release::R6;
    if let Some((camera, ro, base)) = document_view(d, release, budget) {
        displayed = d.get(base.saturating_add(27)).is_some_and(|&b| b != 0);
        s.camera = Some(camera);
        if rendering_known {
            s.rendering = Some(ro);
        }
    }
    if !rendering_known {
        s.diagnostics
            .push(crate::Diagnostic::DisplaySettingsUnread {
                release: release.name().to_string(),
            });
    }
    let style_recs = style_records(d, budget);
    let bodies = watermark_bodies(d, budget);
    let (styles, active, current) = styles_of(&style_recs, &bodies, budget).unwrap_or_default();
    s.styles = styles;
    s.active_style = active;
    s.watermarks = current;
    let shadow = document_shadow(d, budget);
    let shadow_end = shadow.as_ref().map(|(_, end)| *end);
    s.shadows = shadow.map(|(mut sh, _)| {
        sh.displayed = displayed;
        sh
    });
    // After the current settings' style record (§10.11): the
    // unsaved-changes flag, the current view's watermark list (a count
    // and that many references), a u32, then anti-aliased textures
    // (Model Info ▸ Rendering).
    s.anti_aliased_textures = style_recs
        .last()
        .and_then(|r| ref_slots(d, r.end.saturating_add(4), budget))
        .and_then(|(_, end)| d.get(end.saturating_add(4)))
        .map(|&b| b != 0);
    let found = Scenes {
        d,
        release,
        style_recs: &style_recs,
        styles: &s.styles,
        displayed,
        map,
        layer_slots,
        budget,
    }
    .read();
    let last_scene_end = found.last().map(|(_, end, _)| *end);
    for (k, (_, _, flag)) in found.iter().enumerate() {
        s.scene_flags.extend(flag.map(|f| (k, f)));
    }
    s.scenes = found.into_iter().map(|(sc, _, _)| sc).collect();
    if !rendering_known {
        for scene in &mut s.scenes {
            scene.rendering = None;
        }
    }
    if let Some(map) = map {
        // The caller sees a spent budget.
        let _ = annotations(map, &mut s, budget);
    }
    if let Some(end) = shadow_end {
        document_tail(d, end, last_scene_end, map, &mut s, budget);
    }
    s
}

/// After the document shadow record (§10.9): a u16, the page count, the
/// pages, a reference to the selected page, the model axes (110 bytes),
/// 70 zero bytes, then the annotation defaults (§10.11): a font object,
/// the dimension defaults, a font reference, the text defaults, a font
/// reference.
fn document_tail(
    d: &[u8],
    shadow_end: usize,
    last_scene_end: Option<usize>,
    map: Option<&[Slot]>,
    s: &mut Settings17,
    budget: &Budget,
) -> Option<()> {
    let n = u32le(d, shadow_end.saturating_add(2))?;
    let after_pages = if n == 0 {
        shadow_end.saturating_add(6)
    } else {
        last_scene_end?
    };
    let (_, ax) = object_ref(d, after_pages)?;
    let v = |o: usize| -> Option<[f64; 3]> {
        Some([
            f64le(d, o)?,
            f64le(d, o.saturating_add(8))?,
            f64le(d, o.saturating_add(16))?,
        ])
    };
    let (x, y, z) = (
        v(ax.saturating_add(37))?,
        v(ax.saturating_add(61))?,
        v(ax.saturating_add(85))?,
    );
    let unit = |a: [f64; 3]| ((a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt() - 1.0).abs() < 1e-6;
    if !(unit(x) && unit(y) && unit(z)) {
        return None;
    }
    let origin = v(ax.saturating_add(13))?;
    s.axes = Some(Axes {
        twin: Twin::new(origin, m3(origin)),
        origin_m: m3(origin),
        x,
        y,
        z,
    });
    let b0 = ax.saturating_add(110).saturating_add(70);
    let (dim_font, b) = font_ref(d, b0, map, s, budget)?;
    let rgba = |o: usize| le_bytes::<4>(d, o);
    let dims = DimensionDefaults {
        font: dim_font,
        aligned: *d.get(b)? != 0,
        arrow: u32le(d, b.saturating_add(14))?,
        text_position: u32le(d, b.saturating_add(54))?,
        highlight_non_associated: *d.get(b.saturating_add(22))? != 0,
        radius_prefix: *d.get(b.saturating_add(27))? != 0,
        hide_foreshortened: *d.get(b.saturating_add(28))? != 0,
        hide_small: *d.get(b.saturating_add(37))? != 0,
        color: rgba(b.saturating_add(46))?,
    };
    let (font, t) = font_ref(d, b.saturating_add(61), map, s, budget)?;
    let (screen_font, _) = font_ref(d, t.saturating_add(22), map, s, budget)?;
    s.text_defaults = Some(TextDefaults {
        font,
        screen_font,
        arrow: u32le(d, t.saturating_add(9))?,
        leader_text_color: rgba(t.saturating_add(14))?,
        screen_text_color: rgba(t.saturating_add(18))?,
        leader: u32le(d, t)?,
    });
    s.dimension_defaults = Some(dims);
    Some(())
}

/// A font object reference at `at`: an inline CSkFont (added to the font
/// list) or a reference to one the map holds. Returns the font index and
/// the end offset.
fn font_ref(
    d: &[u8],
    at: usize,
    map: Option<&[Slot]>,
    s: &mut Settings17,
    budget: &Budget,
) -> Option<(Option<usize>, usize)> {
    let tag = u16le(d, at)?;
    let (new, body, slot) = match tag {
        0 => return Some((None, at.saturating_add(2))),
        0xFFFF => (
            true,
            at.saturating_add(6)
                .saturating_add(u16le(d, at.saturating_add(4))? as usize),
            None,
        ),
        0x7FFF => {
            let v = u32le(d, at.saturating_add(2))?;
            (
                v & 0x8000_0000 != 0,
                at.saturating_add(6),
                Some((v & 0x7FFF_FFFF) as usize),
            )
        }
        t => (
            t & 0x8000 != 0,
            at.saturating_add(2),
            Some((t & 0x7FFF) as usize),
        ),
    };
    if !new {
        let idx = slot
            .and_then(|sl| s.font_index.get(&sl).copied())
            .or_else(|| {
                let Some(Slot::Object(Entity::Font { name, .. })) = map.and_then(|m| m.get(slot?))
                else {
                    return None;
                };
                budget.charge(s.fonts.len()).ok()?;
                s.fonts.iter().position(|f| &f.family == name)
            });
        return Some((idx, body));
    }
    // inline: 3 zero bytes, the name, then bold, italic, u32 size, u8, f64
    let name = mfc_str_at(d, body.saturating_add(3), budget)?;
    let j = mfc_str_end_at(d, body.saturating_add(3))?;
    let t = span(d, j, 15)?;
    let &[bold, italic, s0, s1, s2, s3, model, ..] = t else {
        return None;
    };
    let height_in = f64::from_le_bytes(t.get(7..15)?.try_into().ok()?);
    s.fonts.push(Font {
        twin: Twin::new(height_in, height_in / INCH),
        family: name,
        bold: bold != 0,
        italic: italic != 0,
        size_pt: u32::from_le_bytes([s0, s1, s2, s3]),
        model_height: model != 0,
        height_m: height_in / INCH,
    });
    Some((Some(s.fonts.len().checked_sub(1)?), j.saturating_add(15)))
}

/// The camera of a file of `release`: the body at `body` and the tail at
/// `tail`. A tail shorter than release 6's holds no two-point-perspective
/// byte, 2D zoom or pan (§14.4), and such a camera reads as unzoomed.
fn camera_in(
    d: &[u8],
    body: usize,
    tail: usize,
    description: String,
    release: crate::Release,
) -> Option<Camera> {
    let mut camera = Camera::from_2017(d, body, tail, description)?;
    if release.camera_tail_len() < 33 {
        camera.two_point_perspective = false;
        camera.image_width = 0.0;
        camera.scale_2d = 1.0;
        camera.offset_2d = [0.0; 2];
    }
    Some(camera)
}

/// The document camera, its rendering options and the options block's
/// base offset (§10.6, §10.7). `None` for a release 3 file, which holds the
/// camera in place (§14.4): without its class name neither it nor the block
/// after it is found, and shadows read as not displayed.
fn document_view(
    d: &[u8],
    release: crate::Release,
    budget: &Budget,
) -> Option<(Camera, RenderingOptions, usize)> {
    budget.charge(d.len()).ok()?;
    let i = d.windows(7).position(|w| w == b"CCamera")?;
    let body = i.saturating_add(7);
    let after = body.saturating_add(137);
    let desc = mfc_str_at(d, after.saturating_add(2), budget)?;
    let tail = mfc_str_end_at(d, after.saturating_add(2))?;
    // The block follows the camera tail and its preamble, which before
    // release 2017 is the attribute pointer alone (§14, 2016). Releases 6 to
    // 2016 are still read at release 2017's offset, a byte late.
    let preamble = if release.camera_tail_len() < 33 { 2 } else { 3 };
    let base = tail
        .saturating_add(release.camera_tail_len())
        .saturating_add(preamble);
    Some((
        camera_in(d, body, tail, desc, release)?,
        RenderingOptions::from_2017(d, base)?,
        base,
    ))
}

/// The document's shadow record and its end, the first §10.9 record of the
/// file: three zero bytes, a plausible UNIX time, a byte, then two strings.
fn document_shadow(d: &[u8], budget: &Budget) -> Option<(ShadowInfo, usize)> {
    budget.charge(d.len()).ok()?;
    let mut i: usize = 0;
    while i.saturating_add(12) <= d.len() && budget.spent().is_none() {
        if le_bytes::<3>(d, i) == Some([0, 0, 0])
            && le_bytes::<3>(d, i.saturating_add(8)) == Some([0xff, 0xfe, 0xff])
            && u32le(d, i.saturating_add(3))
                .is_some_and(|t| (1_000_000_000..3_000_000_000).contains(&t))
        {
            let found = shadow_at(d, i, budget);
            if found.is_some() {
                return found;
            }
        }
        i = i.saturating_add(1);
    }
    None
}

/// The shadow record at `i` and its end (§10.9). `displayed` is not part
/// of the record; the caller sets it.
fn shadow_at(d: &[u8], i: usize, budget: &Budget) -> Option<(ShadowInfo, usize)> {
    let time = u32le(d, i.saturating_add(3))?;
    let city = mfc_str_at(d, i.saturating_add(8), budget)?;
    let j = mfc_str_end_at(d, i.saturating_add(8))?;
    let country = mfc_str_at(d, j, budget)?;
    let j = mfc_str_end_at(d, j)?;
    let longitude = f64le(d, j)?;
    let latitude = f64le(d, j.saturating_add(8))?;
    let tz_offset_h = f64le(d, j.saturating_add(16))?;
    if !(-181.0..=181.0).contains(&longitude) || !(-91.0..=91.0).contains(&latitude) {
        return None;
    }
    let k = j.saturating_add(48); // after the north vector
    let b = le_bytes::<14>(d, k)?;
    Some((
        ShadowInfo {
            time,
            city,
            country,
            longitude,
            latitude,
            tz_offset_h,
            displayed: false,
            on_faces: b[1] != 0,
            on_ground: b[2] != 0,
            from_edges: b[3] != 0,
            light: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            dark: u32::from_le_bytes([b[8], b[9], b[10], b[11]]),
            use_sun_for_shading: b[12] != 0,
            daylight_saving: d.get(i.saturating_add(7)).is_some_and(|x| *x != 0),
            north: [
                f64le(d, j.saturating_add(24))?,
                f64le(d, j.saturating_add(32))?,
                f64le(d, j.saturating_add(40))?,
            ],
            north_displayed: b[0] != 0,
        },
        k.saturating_add(14),
    ))
}

/// A CSkpStyle record (§10.8) as found in the file.
struct StyleRec {
    at: usize,
    end: usize,
    guid: String,
    name: String,
    description: String,
    settings: RenderingOptions,
    /// The item-5001 entries: an inline watermark, a back-reference, or the
    /// null that separates backgrounds from overlays.
    list: Vec<WmEntry>,
    /// Item 1013, a sketchy-edge style's strokes: the images written
    /// inline (a back-reference is not followed).
    strokes: Option<Strokes>,
}

enum WmEntry {
    Inline(Watermark),
    Back,
    Model,
}

/// Skip an object reference at `at` (§3.1): returns `(is_new_object,
/// body start)`; a new class record is skipped with its name.
fn object_ref(d: &[u8], at: usize) -> Option<(bool, usize)> {
    let tag = u16le(d, at)?;
    Some(match tag {
        0 => (false, at.saturating_add(2)),
        0xFFFF => {
            let n = u16le(d, at.saturating_add(4))? as usize;
            (true, at.saturating_add(6).saturating_add(n))
        }
        0x7FFF => {
            let v = u32le(d, at.saturating_add(2))?;
            (v & 0x8000_0000 != 0, at.saturating_add(6))
        }
        t => (t & 0x8000 != 0, at.saturating_add(2)),
    })
}

/// Every CWatermark body in the file, in order (§10.8): the pre-model
/// manager serializes each once; style lists refer back to them.
fn watermark_bodies(d: &[u8], budget: &Budget) -> Vec<(usize, Watermark)> {
    let mut out: Vec<(usize, Watermark)> = Vec::new();
    if budget.charge(d.len()).is_err() {
        return out;
    }
    let mut i: usize = 0;
    while i.saturating_add(8) <= d.len() && budget.spent().is_none() {
        if le_bytes::<7>(d, i) == Some([0, 0, 0, 0, 0xff, 0xfe, 0xff]) {
            if let Some((w, end)) = watermark_at(d, i, false, budget) {
                if budget.reserve_of::<(usize, Watermark)>(1).is_err() {
                    break;
                }
                out.push((i, w));
                i = end;
                continue;
            }
        }
        i = i.saturating_add(1);
    }
    // Watermarks of the same image share one image object (§10.8): a
    // watermark that refers back takes the bytes of the watermark before
    // it that was loaded from the same file.
    let mut last: HashMap<String, usize> = HashMap::new();
    for k in 0..out.len() {
        let Some((_, w)) = out.get(k) else {
            break;
        };
        let held = last.get(&w.source_file).copied();
        match (w.image_bytes.is_some(), held) {
            (true, Some(_)) => {
                if let Some(at) = last.get_mut(&w.source_file) {
                    *at = k;
                }
            }
            (true, None) => {
                let row = w
                    .source_file
                    .len()
                    .saturating_add(size_of::<(String, usize)>());
                if budget.reserve(row).is_err() {
                    break;
                }
                last.insert(w.source_file.clone(), k);
            }
            (false, Some(j)) => {
                let image = out.get(j).and_then(|(_, b)| b.image_bytes.as_deref());
                match copied(image, budget) {
                    Some(image) => {
                        if let Some((_, slot)) = out.get_mut(k) {
                            slot.image_bytes = image;
                        }
                    }
                    None => break,
                }
            }
            (false, None) => {}
        }
    }
    out
}

/// A copy of an image where the file holds it, charged first: `None` where
/// the budget is spent.
fn copied(bytes: Option<&[u8]>, budget: &Budget) -> Option<Option<Vec<u8>>> {
    let Some(bytes) = bytes else {
        return Some(None);
    };
    budget.copy(bytes.len()).ok()?;
    Some(Some(bytes.to_vec()))
}

/// A CWatermark body at `i` (§10.8) and its end.
fn watermark_at(
    d: &[u8],
    i: usize,
    background: bool,
    budget: &Budget,
) -> Option<(Watermark, usize)> {
    let source_file = mfc_str_at(d, i.saturating_add(4), budget)?;
    let j = mfc_str_end_at(d, i.saturating_add(4))?;
    let time = u32le(d, j)?;
    let position = u32le(d, j.saturating_add(4))?;
    let b = le_bytes::<5>(d, j.saturating_add(8))?;
    let blend = f64le(d, j.saturating_add(13))?;
    let scale = f64le(d, j.saturating_add(21))?;
    if source_file.is_empty()
        || !(1_000_000_000..3_000_000_000).contains(&time)
        || position > 8
        || b.iter().any(|&x| x > 1)
        || !(0.0..=1.0).contains(&blend)
        || !(0.0..=1.0).contains(&scale)
    {
        return None;
    }
    let name = mfc_str_at(d, j.saturating_add(29), budget)?;
    let k = mfc_str_end_at(d, j.saturating_add(29))?;
    let (new, body) = object_ref(d, k)?;
    // An inline CDib (§8.2): subtype u32, length u32, payload.
    let (end, image_bytes) = if new {
        let len = u32le(d, body.saturating_add(4))? as usize;
        let data = body.saturating_add(8);
        (
            data.saturating_add(len),
            copied(d.get(data..data.saturating_add(len)), budget)?,
        )
    } else {
        (body, None)
    };
    // The 2017 record keeps the aspect-ratio byte set while the wizard
    // hides the control; the flag only means anything for a stretched
    // watermark, as the 2026 conversion also decides (§10.8).
    let stretched = b[1] != 0;
    Some((
        Watermark {
            name,
            source_file,
            background,
            tiled: b[0] != 0,
            stretched,
            keep_aspect_ratio: stretched && b[2] != 0,
            position,
            mask: b[4] != 0,
            blend,
            scale,
            image_bytes,
            time,
        },
        end,
    ))
}

/// Every CSkpStyle record in the file, in order (§10.8).
fn style_records(d: &[u8], budget: &Budget) -> Vec<StyleRec> {
    let mut out = Vec::new();
    if budget.charge(d.len()).is_err() {
        return out;
    }
    let mut i: usize = 0;
    // Preamble: null attribute pointer + pid field (mask 0 on authored
    // files; third-party styles carry pids), then GUID, empty string,
    // u32 3, name.
    while budget.spent().is_none() {
        let Some(head) = le_bytes::<30>(d, i) else {
            break;
        };
        let k = (head[2] & 0x0f).count_ones() as usize;
        let at = |n: usize| i.saturating_add(n).saturating_add(k);
        if head[0] == 0
            && head[1] == 0
            && head[2] <= 0x0f
            && d.get(at(19)..at(27)) == Some(&[0xff, 0xfe, 0xff, 0x00, 0x03, 0x00, 0x00, 0x00][..])
            && d.get(at(27)..at(30)) == Some(&[0xff, 0xfe, 0xff][..])
        {
            if let Some(r) = style_at(d, i, budget) {
                if budget.reserve_of::<StyleRec>(1).is_err() {
                    break;
                }
                i = r.end;
                out.push(r);
                continue;
            }
        }
        i = i.saturating_add(1);
    }
    out
}

fn style_at(d: &[u8], i: usize, budget: &Budget) -> Option<StyleRec> {
    let k = (d.get(i.saturating_add(2))? & 0x0f).count_ones() as usize;
    budget.reserve(32).ok()?; // the digits
    let at = |n: usize| i.saturating_add(n).saturating_add(k);
    let guid: String = d
        .get(at(3)..at(19))?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let name = mfc_str_at(d, at(27), budget)?;
    let j = mfc_str_end_at(d, at(27))?;
    let description = mfc_str_at(d, j, budget)?;
    let mut j = mfc_str_end_at(d, j)?;
    let n = u32le(d, j)?;
    if !(10..200).contains(&n) {
        return None;
    }
    j = j.saturating_add(4);
    let mut settings = RenderingOptions::default();
    let mut list = Vec::new();
    let mut strokes = None;
    for _ in 0..n {
        let key = u32le(d, j)?;
        let count = u32le(d, j.saturating_add(4))? as usize;
        j = j.saturating_add(8);
        budget.charge(1).ok()?;
        if key == crate::stream_file::ITEM_STROKES {
            // Two f64 (the count is 2), u32, u8, u32, u32 variants, the
            // counted lengths, the counted images (§10.8).
            if count != 2 {
                return None;
            }
            let (dropout_length, fade_factor) = (f64le(d, j)?, f64le(d, j.saturating_add(8))?);
            let width = u32le(d, j.saturating_add(16))?;
            let halo = *d.get(j.saturating_add(20))? != 0;
            let halo_length = u32le(d, j.saturating_add(21))?;
            let variants = u32le(d, j.saturating_add(25))?;
            let nl = u32le(d, j.saturating_add(29))? as usize;
            if nl > 64 {
                return None;
            }
            j = j.saturating_add(33);
            budget.reserve_of::<u32>(nl).ok()?;
            let lengths = (0..nl)
                .map(|k| u32le(d, j.saturating_add(k.saturating_mul(4))))
                .collect::<Option<Vec<_>>>()?;
            j = j.saturating_add(nl.saturating_mul(4));
            let ni = u32le(d, j)? as usize;
            if ni > 4096 {
                return None;
            }
            j = j.saturating_add(4);
            let mut images = Vec::new();
            for _ in 0..ni {
                budget.charge(1).ok()?;
                let (inline, body) = object_ref(d, j)?;
                if inline {
                    let subtype = u32le(d, body)?;
                    let len = u32le(d, body.saturating_add(4))? as usize;
                    budget.reserve_of::<Vec<u8>>(1).ok()?;
                    let data = body.saturating_add(8);
                    images.push(copied(d.get(data..data.saturating_add(len)), budget)??);
                    j = data
                        .saturating_add(len)
                        .saturating_add(if subtype == 1 { 4 } else { 0 });
                } else {
                    j = body;
                }
            }
            strokes = Some(Strokes {
                dropout_length,
                fade_factor,
                width,
                halo,
                halo_length,
                variants,
                lengths,
                images,
            });
            continue;
        }
        if key == 5001 {
            let mut background = true;
            for _ in 0..count {
                budget.charge(1).ok()?;
                budget.reserve_of::<WmEntry>(1).ok()?;
                let (new, body) = object_ref(d, j)?;
                if u16le(d, j)? == 0 {
                    background = false;
                    list.push(WmEntry::Model);
                    j = body;
                } else if new {
                    let (w, end) = watermark_at(d, body, background, budget)?;
                    list.push(WmEntry::Inline(w));
                    j = end;
                } else {
                    list.push(WmEntry::Back);
                    j = body;
                }
            }
            continue;
        }
        for _ in 0..count {
            // The table of fields is looked through twice.
            budget.charge(2).ok()?;
            let ty = u32le(d, j)?;
            let (kind, size) = match ty {
                1 => (RoKind::Bool, 1),
                4 => (RoKind::U32, 4),
                5 => (RoKind::Rgba, 4),
                7 => (RoKind::F64, 8),
                _ => return None,
            };
            let raw = span(d, j.saturating_add(4), size)?;
            let v = match RO_FIELDS.iter().find(|f| f.item == Some(key)) {
                Some(f) if f.kind == RoKind::Rgba => RoValue::Rgba(raw.try_into().ok()?),
                _ => RoValue::decode(kind, raw)?,
            };
            settings.set_item(key, v);
            j = j.saturating_add(4).saturating_add(size);
        }
    }
    Some(StyleRec {
        at: i,
        end: j,
        guid,
        name,
        description,
        settings,
        list,
        strokes,
    })
}

/// The saved styles, the active style's index and the current settings'
/// watermarks. The last record holds the current settings (its GUID names
/// the active style); every other record is a saved style, listed once by
/// GUID.
///
/// `bodies` are in file order. `None` where the budget is spent.
#[allow(clippy::type_complexity)]
fn styles_of(
    recs: &[StyleRec],
    bodies: &[(usize, Watermark)],
    budget: &Budget,
) -> Option<(Vec<Style>, Option<usize>, Vec<Watermark>)> {
    let Some((current, saved)) = recs.split_last() else {
        return Some((Vec::new(), None, Vec::new()));
    };
    // The first body of each name and source file.
    let mut named: HashMap<(&str, &str), &Watermark> = HashMap::new();
    budget.charge(bodies.len()).ok()?;
    budget
        .reserve_of::<((&str, &str), &Watermark)>(bodies.len())
        .ok()?;
    for (_, b) in bodies {
        named.entry((&b.name, &b.source_file)).or_insert(b);
    }
    // Watermarks referenced rather than inlined resolve, in order, to the
    // watermark bodies outside the record itself.
    let resolve = |r: &StyleRec| -> Option<Vec<Watermark>> {
        let before = bodies.partition_point(|(at, _)| *at < r.at);
        let within = bodies
            .partition_point(|(at, _)| *at < r.end)
            .saturating_sub(before);
        let mut k = 0;
        let mut background = true;
        let mut out = Vec::new();
        for e in &r.list {
            budget.charge(1).ok()?;
            match e {
                WmEntry::Inline(w) => {
                    // A watermark sharing its image with another holds a
                    // reference; the bodies carry the resolved bytes.
                    let shared = match w.image_bytes {
                        None => named.get(&(w.name.as_str(), w.source_file.as_str())),
                        Some(_) => None,
                    };
                    let mut w = watermark_copy(w, budget)?;
                    if let Some(image) = shared.and_then(|b| b.image_bytes.as_ref()) {
                        budget.copy(image.len()).ok()?;
                        w.image_bytes = Some(image.clone());
                    }
                    out.push(w)
                }
                WmEntry::Model => background = false,
                WmEntry::Back => {
                    let at = if k < before {
                        k
                    } else {
                        k.saturating_add(within)
                    };
                    if let Some((_, w)) = bodies.get(at) {
                        let mut w = watermark_copy(w, budget)?;
                        w.background = background;
                        out.push(w);
                    }
                    k = k.saturating_add(1);
                }
            }
        }
        Some(out)
    };
    let mut styles: Vec<Style> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for r in saved {
        budget.charge(1).ok()?;
        budget.reserve_of::<&str>(1).ok()?;
        if !seen.insert(&r.guid) {
            continue;
        }
        budget.reserve_of::<Style>(1).ok()?;
        budget
            .copy(
                r.name
                    .len()
                    .saturating_add(r.description.len())
                    .saturating_add(r.guid.len()),
            )
            .ok()?;
        if let Some(st) = &r.strokes {
            budget.reserve_of::<u32>(st.lengths.len()).ok()?;
            budget.reserve_of::<Vec<u8>>(st.images.len()).ok()?;
            budget.copy(st.images.iter().map(Vec::len).sum()).ok()?;
        }
        styles.push(Style {
            name: r.name.clone(),
            description: r.description.clone(),
            guid: r.guid.clone(),
            settings: r.settings.clone(),
            watermarks: resolve(r)?,
            strokes: r.strokes.clone(),
            items: Vec::new(),
        });
    }
    budget.charge(styles.len()).ok()?;
    let active = styles.iter().position(|s| s.guid == current.guid);
    let current_wm = resolve(current)?;
    Some((styles, active, current_wm))
}

/// A copy of a watermark with its image, charged first.
fn watermark_copy(w: &Watermark, budget: &Budget) -> Option<Watermark> {
    let image = w.image_bytes.as_ref().map_or(0, Vec::len);
    budget.reserve_of::<Watermark>(1).ok()?;
    budget
        .copy(
            w.name
                .len()
                .saturating_add(w.source_file.len())
                .saturating_add(image),
        )
        .ok()?;
    Some(w.clone())
}

/// Read a reference list (`u32 n`, n object references) and return the
/// referenced entities' persistent ids (when a map is available) and the
/// end offset.
fn ref_list(
    d: &[u8],
    at: usize,
    map: Option<&[Slot]>,
    budget: &Budget,
) -> Option<(Vec<u32>, usize)> {
    let (slots, end) = ref_slots(d, at, budget)?;
    budget.reserve_of::<u32>(slots.len()).ok()?;
    let ids = slots
        .iter()
        .filter_map(|&slot| match map?.get(slot)? {
            Slot::Object(e) => e.pid(),
            _ => None,
        })
        .collect();
    Some((ids, end))
}

/// A counted list of object references as global map slots.
fn ref_slots(d: &[u8], at: usize, budget: &Budget) -> Option<(Vec<usize>, usize)> {
    let n = u32le(d, at)?;
    if n > 0xFFFF {
        return None;
    }
    budget.charge(n as usize).ok()?;
    budget.reserve_of::<usize>(n as usize).ok()?;
    let mut i = at.saturating_add(4);
    let mut slots = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let tag = u16le(d, i)?;
        let (slot, next) = if tag == 0x7FFF {
            (
                (u32le(d, i.saturating_add(2))? & 0x7FFF_FFFF) as usize,
                i.saturating_add(6),
            )
        } else {
            ((tag & 0x7FFF) as usize, i.saturating_add(2))
        };
        slots.push(slot);
        i = next;
    }
    Some((slots, i))
}

/// What a scan for scenes looks at.
struct Scenes<'a> {
    d: &'a [u8],
    release: crate::Release,
    /// In file order.
    style_recs: &'a [StyleRec],
    styles: &'a [Style],
    /// Whether the document shows its shadows.
    displayed: bool,
    map: Option<&'a [Slot]>,
    layer_slots: &'a [usize],
    budget: &'a Budget,
}

impl Scenes<'_> {
    /// Every CViewPage record (§10.10): the scene, its end and, without a
    /// thumbnail, the byte that says so.
    fn read(&self) -> Vec<(Scene, usize, Option<u8>)> {
        let (d, budget) = (self.d, self.budget);
        let mut out = Vec::new();
        let paid = budget
            .charge(d.len().saturating_add(self.layer_slots.len()))
            .and_then(|()| budget.reserve_of::<(usize, usize)>(self.layer_slots.len()));
        if paid.is_err() {
            return out;
        }
        // The layer-list objects, list order, are `RawModel::layers` (model.rs);
        // each definition's inline Layer0 copy is a separate map object.
        let mut layers: HashMap<usize, usize> = HashMap::new();
        for (at, slot) in self.layer_slots.iter().enumerate() {
            layers.entry(*slot).or_insert(at);
        }
        // A page preamble: null attribute pointer, pid mask, pid bytes (§5.1;
        // mask 0 on authored files, a pid on third-party models), then the
        // name string marker.
        let mut i: usize = 0;
        while budget.spent().is_none() {
            let Some(head) = le_bytes::<6>(d, i) else {
                break;
            };
            let k = (head[2] & 0x0f).count_ones() as usize;
            let at = |n: usize| i.saturating_add(n).saturating_add(k);
            if head[0] == 0
                && head[1] == 0
                && head[2] <= 0x0f
                && d.get(at(3)..at(6)) == Some(&[0xff, 0xfe, 0xff][..])
                && viewpage_tag_before(d, i)
            {
                if let Some((s, end, flag)) = scene_at(self, i, &layers) {
                    if budget.reserve_of::<(Scene, usize, Option<u8>)>(1).is_err() {
                        break;
                    }
                    out.push((s, end, flag));
                    i = end;
                    continue;
                }
            }
            i = i.saturating_add(1);
        }
        out
    }
}

/// The scene at `i`. `layers` gives the place of a layer's slot in the list.
fn scene_at(
    of: &Scenes,
    i: usize,
    layers: &HashMap<usize, usize>,
) -> Option<(Scene, usize, Option<u8>)> {
    let &Scenes {
        d,
        release,
        style_recs,
        styles,
        displayed: doc_displayed,
        map,
        budget,
        ..
    } = of;
    let pre = i
        .saturating_add(3)
        .saturating_add((d.get(i.saturating_add(2))? & 0x0f).count_ones() as usize);
    let name = mfc_str_at(d, pre, budget)?;
    let j = mfc_str_end_at(d, pre)?;
    let description = mfc_str_at(d, j, budget)?;
    let mut j = mfc_str_end_at(d, j)?;
    let flags = u32le(d, j)?;
    if flags > 0xFFFF {
        return None;
    }
    j = j.saturating_add(4);
    let saved = SceneProperties(flags);
    let mut camera = None;
    if flags & 1 != 0 {
        if !camera_at(d, j) {
            return None;
        }
        let (_, body) = object_ref(d, j)?;
        let after = body.saturating_add(137);
        let desc = mfc_str_at(d, after.saturating_add(2), budget)?;
        let tail = mfc_str_end_at(d, after.saturating_add(2))?;
        camera = Some(camera_in(d, body, tail, desc, release)?);
        j = tail.saturating_add(release.camera_tail_len());
    }
    let mut rendering = None;
    let mut style = None;
    let mut scene_displayed = None;
    if flags & 2 != 0 {
        if le_bytes::<3>(d, j)? != [0, 0, 0] {
            return None;
        }
        budget.charge(RO_FIELDS.len()).ok()?;
        rendering = Some(RenderingOptions::from_2017(d, j.saturating_add(3))?);
        scene_displayed = d
            .get(j.saturating_add(3).saturating_add(27))
            .map(|&b| b != 0);
        // Three zero bytes and the 206-byte options block.
        j = j.saturating_add(209);
        let (new, body) = object_ref(d, j)?;
        if new {
            let k = style_recs.binary_search_by_key(&body, |r| r.at).ok()?;
            let r = style_recs.get(k)?;
            budget.copy(r.name.len()).ok()?;
            style = Some(r.name.clone());
            j = r.end;
        } else {
            if let [only] = styles {
                budget.copy(only.name.len()).ok()?;
                style = Some(only.name.clone());
            }
            j = body;
        }
    }
    let mut shadows = None;
    if flags & 4 != 0 {
        let (mut sh, end) = shadow_at(d, j, budget)?;
        sh.displayed = scene_displayed.unwrap_or(doc_displayed);
        shadows = Some(sh);
        j = end;
    }
    let mut axes = None;
    if flags & 8 != 0 {
        let v = |o: usize| -> Option<[f64; 3]> {
            Some([
                f64le(d, o)?,
                f64le(d, o.saturating_add(8))?,
                f64le(d, o.saturating_add(16))?,
            ])
        };
        let o = v(j.saturating_add(13))?;
        axes = Some(Axes {
            twin: Twin::new(o, m3(o)),
            origin_m: m3(o),
            x: v(j.saturating_add(37))?,
            y: v(j.saturating_add(61))?,
            z: v(j.saturating_add(85))?,
        });
        j = j.saturating_add(110);
    }
    let mut hidden_entities = Vec::new();
    let mut hidden_layers = Vec::new();
    let mut active_section_planes = Vec::new();
    if flags & 16 != 0 {
        let (ids, end) = ref_list(d, j, map, budget)?;
        hidden_entities = ids;
        j = end;
    }
    if flags & 32 != 0 {
        // Layers carry no pid on authored files: resolve by map slot.
        let (slots, end) = ref_slots(d, j, budget)?;
        budget.reserve_of::<usize>(slots.len()).ok()?;
        hidden_layers = slots
            .iter()
            .filter_map(|s| layers.get(s).copied())
            .collect();
        j = end;
    }
    if flags & 64 != 0 {
        let (ids, end) = ref_list(d, j, map, budget)?;
        active_section_planes = ids;
        j = end;
    }
    let anim = *d.get(j)?;
    if anim > 1 {
        return None;
    }
    // After the two f64 (§10.10): a nullable pointer to the scene's
    // matched photo, then the thumbnail flags: `01 01` is followed by a
    // u8 (1), the PNG length and the PNG; `01 00` and `00 00` by nothing
    // (the reference that follows the last scene is the document's
    // selected scene, not a thumbnail).
    let (match_photo, a) = photo_at(d, j.saturating_add(17), budget)?;
    let mut end = a.saturating_add(2);
    if span(d, a, 2)? == [1, 1] {
        end = a
            .saturating_add(7)
            .saturating_add(u32le(d, a.saturating_add(3))? as usize);
    }
    let (saved, stream_flags) = SceneProperties::of_stream_word(saved.0, release);
    Some((
        Scene {
            name,
            description,
            saved,
            stream_flags,
            camera,
            rendering,
            style,
            shadows,
            axes,
            hidden_entities,
            active_section_planes,
            hidden_layers,
            in_animation: anim != 0,
            thumbnail: None,
            match_photo,
        },
        end,
        // A scene with `01 01` holds its image.
        span(d, a, 2)
            .filter(|b| release.scene_has_thumbnail() && *b != [1, 1])
            .and_then(|b| b.first().copied()),
    ))
}

/// A scene's matched-photo pointer at `at` (§10.10): null, a reference
/// to a photo written before, or an inline `CBackgroundImage` — the
/// photo and the offset after it.
fn photo_at(d: &[u8], at: usize, budget: &Budget) -> Option<(Option<MatchPhoto>, usize)> {
    let (new, b) = object_ref(d, at)?;
    if !new {
        return Some((None, b));
    }
    // The preamble: a null attribute container and a persistent id.
    let (attrs, p) = object_ref(d, b)?;
    if attrs || u16le(d, b)? != 0 {
        return None;
    }
    let mask = *d.get(p)?;
    let p = p
        .saturating_add(1)
        .saturating_add((mask & 0x0F).count_ones() as usize);
    let path = mfc_str_at(d, p, budget)?;
    let q = mfc_str_end_at(d, p)?.saturating_add(4);
    // The image, an inline CDib: subtype, length, bytes, and a quality
    // after a JPEG.
    let (inline, r) = object_ref(d, q)?;
    let (image, r) = if inline {
        let subtype = u32le(d, r)?;
        let n = u32le(d, r.saturating_add(4))? as usize;
        let data = r.saturating_add(8);
        let bytes = copied(d.get(data..data.saturating_add(n)), budget)??;
        (
            bytes,
            data.saturating_add(n)
                .saturating_add(if subtype == 1 { 4 } else { 0 }),
        )
    } else {
        (Vec::new(), r)
    };
    let width = u32le(d, r)?;
    let height = u32le(d, r.saturating_add(4))?;
    let time = u32le(d, r.saturating_add(12))?;
    let scale = f64le(d, r.saturating_add(17))?;
    let n = u32le(d, r.saturating_add(25))? as usize;
    if n > 64 {
        return None;
    }
    budget.reserve_of::<[f64; 3]>(n).ok()?;
    let points = (0..n)
        .map(|k| {
            let o = r.saturating_add(29).saturating_add(k.saturating_mul(24));
            Some([
                f64le(d, o)?,
                f64le(d, o.saturating_add(8))?,
                f64le(d, o.saturating_add(16))?,
            ])
        })
        .collect::<Option<Vec<_>>>()?;
    let end = r
        .saturating_add(29)
        .saturating_add(n.saturating_mul(24))
        .saturating_add(36);
    d.get(end.saturating_sub(1))?;
    Some((
        Some(MatchPhoto {
            path,
            image,
            width,
            height,
            time,
            scale,
            points,
        }),
        end,
    ))
}

fn m3(v: [f64; 3]) -> [f64; 3] {
    [v[0] / INCH, v[1] / INCH, v[2] / INCH]
}

/// The meters of an anchor's point: an edge's anchor (kind 5) keeps its
/// first component, the parameter along the edge, as it is.
fn anchor_m(kind: u32, p: [f64; 3]) -> [f64; 3] {
    if kind == 5 {
        [p[0], p[1] / INCH, p[2] / INCH]
    } else {
        m3(p)
    }
}

/// Fonts, texts and dimensions from the continuous walk's map: a unit for
/// each slot, and the rows with the texts and paths copied into them.
pub(crate) fn annotations(map: &[Slot], s: &mut Settings17, budget: &Budget) -> Result<(), Error> {
    budget.charge(map.len())?;
    let mut font_index = HashMap::new();
    for (slot, e) in map.iter().enumerate() {
        if let Slot::Object(Entity::Font {
            name,
            bold,
            italic,
            size_pt,
            model_height,
            height_in,
        }) = e
        {
            // The slot is kept in two tables.
            budget.reserve_of::<(Font, [(usize, usize); 2])>(1)?;
            budget.copy(name.len())?;
            font_index.insert(slot, s.fonts.len());
            s.fonts.push(Font {
                twin: Twin::new(*height_in, height_in / INCH),
                family: name.clone(),
                bold: *bold,
                italic: *italic,
                size_pt: *size_pt,
                model_height: *model_height,
                height_m: height_in / INCH,
            });
        }
    }
    s.font_index = font_index.clone();
    let font_of = |c: &Child| match c {
        Child::Obj(i) => font_index.get(i).copied(),
        _ => None,
    };
    let pid_of = |c: &Child| match c {
        Child::Obj(slot) | Child::Ref(slot) => match map.get(*slot) {
            Some(Slot::Object(e)) => e.pid(),
            _ => None,
        },
        Child::Null => None,
    };
    // The placing instances, as persistent ids, as far as the file
    // resolves them: a step that names no entity the file holds ends the
    // path there (a malformed file), and a writer follows what it has.
    let path_of = |path: &[Child]| path.iter().map_while(pid_of).collect::<Vec<u32>>();
    let anchor = |kind: u32, p: [f64; 3], entity: &Child, path: &[Child]| Anchor {
        twin: Twin::new(p, anchor_m(kind, p)),
        path: path_of(path),
        second: None,
        second_path: Vec::new(),
        kind,
        point_m: anchor_m(kind, p),
        entity: match entity {
            Child::Obj(slot) => match map.get(*slot) {
                Some(Slot::Object(e)) => e.pid(),
                _ => None,
            },
            _ => None,
        },
    };
    let path_len = |path: &[Child]| path.len().saturating_mul(size_of::<u32>());
    for e in map {
        match e {
            Slot::Object(Entity::Text { pid, body: t }) => {
                budget.reserve_of::<Text>(1)?;
                budget.copy(
                    t.content
                        .len()
                        .saturating_add(path_len(&t.anchor_path))
                        .saturating_add(path_len(&t.anchor_second_path)),
                )?;
                let leader_kind = match t.leader {
                    1 => Leader::ViewBased,
                    2 => Leader::Pushpin,
                    _ => Leader::None,
                };
                s.texts.push(Text {
                    twin: if leader_kind == Leader::Pushpin {
                        Twin::new(t.leader_offset, m3(t.leader_offset))
                    } else {
                        Default::default()
                    },
                    pid: *pid,
                    def_index: None, // set by the caller from the map slot
                    content: t.content.clone(),
                    screen_position: t.screen_position,
                    anchor: Anchor {
                        second: pid_of(&t.anchor_second),
                        second_path: path_of(&t.anchor_second_path),
                        ..anchor(
                            t.anchor_kind,
                            t.anchor_point,
                            &t.anchor_entity,
                            &t.anchor_path,
                        )
                    },
                    leader_offset: if leader_kind == Leader::Pushpin {
                        m3(t.leader_offset)
                    } else {
                        t.leader_offset
                    },
                    leader: leader_kind,
                    view_direction: t.view_direction,
                    arrow: t.arrow,
                    font: font_of(&t.font),
                    layer: t.drawn.layer,
                    material: (t.drawn.material != 0).then_some(t.drawn.material),
                    hidden: t.drawn.hidden,
                    casts_shadows: t.drawn.casts_shadows,
                    receives_shadows: t.drawn.receives_shadows,
                    leader_hidden: t.leader_hidden,
                });
            }
            Slot::Object(Entity::RadialDimension { pid, body: rd }) => {
                budget.reserve_of::<RadialDimension>(1)?;
                budget.copy(rd.text_override.len())?;
                s.radial_dimensions.push(RadialDimension {
                    pid: *pid,
                    def_index: None, // set by the caller from the map slot
                    edge: match rd.edge {
                        Child::Obj(slot) => match map.get(slot) {
                            Some(Slot::Object(e)) => e.pid(),
                            _ => None,
                        },
                        _ => None,
                    },
                    diameter: rd.diameter,
                    leader: rd.leader,
                    arc: rd.arc.as_ref().map(crate::model::arc_of),
                    text_override: rd.text_override.clone(),
                    font: font_of(&rd.font),
                    aligned: rd.aligned,
                    arrow: rd.arrow,
                    layer: rd.drawn.layer,
                    material: (rd.drawn.material != 0).then_some(rd.drawn.material),
                    hidden: rd.drawn.hidden,
                    casts_shadows: rd.drawn.casts_shadows,
                    receives_shadows: rd.drawn.receives_shadows,
                });
            }
            Slot::Object(Entity::Dimension { pid, body: dm }) => {
                budget.reserve_of::<Dimension>(1)?;
                let paths = dm.paths.iter().chain(dm.seconds.iter().map(|(_, p)| p));
                let paths: usize = paths.map(|p| path_len(p)).sum();
                budget.copy(dm.text_override.len().saturating_add(paths))?;
                s.dimensions.push(Dimension {
                    twin: Twin::new(dm.offset, dm.offset / INCH),
                    pid: *pid,
                    def_index: None, // set by the caller from the map slot
                    text_override: dm.text_override.clone(),
                    start: Anchor {
                        second: pid_of(&dm.seconds[0].0),
                        second_path: path_of(&dm.seconds[0].1),
                        ..anchor(
                            dm.anchors[0].0,
                            dm.anchors[0].1,
                            &dm.anchors[0].2,
                            &dm.paths[0],
                        )
                    },
                    end: Anchor {
                        second: pid_of(&dm.seconds[1].0),
                        second_path: path_of(&dm.seconds[1].1),
                        ..anchor(
                            dm.anchors[1].0,
                            dm.anchors[1].1,
                            &dm.anchors[1].2,
                            &dm.paths[1],
                        )
                    },
                    normal: dm.normal,
                    x_axis: dm.x_axis,
                    offset_m: dm.offset / INCH,
                    text_position: dm.text_position,
                    aligned: dm.aligned,
                    variant: dm.variant,
                    undecoded: dm.zero,
                    font: font_of(&dm.font),
                    arrow: dm.arrow,
                    layer: dm.drawn.layer,
                    material: (dm.drawn.material != 0).then_some(dm.drawn.material),
                    hidden: dm.drawn.hidden,
                    casts_shadows: dm.drawn.casts_shadows,
                    receives_shadows: dm.drawn.receives_shadows,
                });
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod budget_tests {
    use super::*;
    use crate::budget::unlimited;

    fn text(d: &mut Vec<u8>, s: &str) {
        d.extend([0xff, 0xfe, 0xff, s.len() as u8]);
        d.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    }

    /// A watermark body with an image of its own, or a reference to one.
    fn body(name: &str, source: &str, image: Option<&[u8]>) -> Vec<u8> {
        let mut d = vec![0; 4];
        text(&mut d, source);
        d.extend(1_500_000_000u32.to_le_bytes());
        d.extend([0; 4 + 5 + 16]);
        text(&mut d, name);
        match image {
            Some(b) => {
                d.extend([0x01, 0x80, 4, 0, 0, 0]);
                d.extend((b.len() as u32).to_le_bytes());
                d.extend(b);
            }
            None => d.extend([7, 0]),
        }
        d
    }

    #[test]
    fn a_shared_image_is_the_last_one_of_its_source() {
        let d = [
            body("a", "x.png", None),
            body("b", "x.png", Some(&[1; 9])),
            body("c", "y.png", Some(&[2; 9])),
            body("d", "x.png", None),
            body("e", "x.png", Some(&[3; 9])),
            body("f", "x.png", None),
        ]
        .concat();
        let images: Vec<Option<u8>> = watermark_bodies(&d, unlimited())
            .iter()
            .map(|(_, w)| w.image_bytes.as_ref().map(|b| b[0]))
            .collect();
        assert_eq!(images, [None, Some(1), Some(2), Some(1), Some(3), Some(3)]);
    }

    #[test]
    fn a_shared_image_is_charged_each_time() {
        let mut d = body("a", "x.png", Some(&[1; 10_000]));
        for _ in 0..100 {
            d.extend(body("b", "x.png", None));
        }
        let budget = Budget::unlimited();
        assert_eq!(watermark_bodies(&d, &budget).len(), 101);
        assert!(budget.used().1 > 101 * 10_000);
        let small = crate::ReadOptions::new().memory(500_000).budget();
        watermark_bodies(&d, &small);
        assert!(small.spent().is_some());
    }

    /// The references of a style's list name, in order, the bodies that
    /// lie outside its record.
    #[test]
    fn a_reference_skips_the_bodies_within_its_own_record() {
        let mark = |at: usize, name: &str| {
            let d = body(name, "x.png", Some(&[1]));
            (at, watermark_at(&d, 0, false, unlimited()).unwrap().0)
        };
        let bodies = [mark(10, "a"), mark(50, "b"), mark(90, "c")];
        let rec = StyleRec {
            at: 40,
            end: 60,
            guid: String::new(),
            name: String::new(),
            description: String::new(),
            settings: RenderingOptions::default(),
            list: vec![WmEntry::Back, WmEntry::Model, WmEntry::Back, WmEntry::Back],
            strokes: None,
        };
        let (_, _, current) = styles_of(&[rec], &bodies, unlimited()).unwrap();
        let names: Vec<(&str, bool)> = current
            .iter()
            .map(|w| (w.name.as_str(), w.background))
            .collect();
        assert_eq!(names, [("a", true), ("c", false)]);
    }
}

#[cfg(test)]
mod release_label_tests {
    use super::*;

    /// The settings readers ask release layouts, which only a stream
    /// release has: a label of the archive container must not reach them.
    #[test]
    fn a_stream_file_labelled_past_the_stream_releases_reads_as_2020() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/2017/box.skp");
        let bytes = std::fs::read(path).unwrap();
        let utf16 = |s: &str| {
            s.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        };
        let was = utf16("{17.3.116}");
        let at = bytes.windows(was.len()).position(|w| w == was).unwrap();
        for label in ["{21.3.116}", "{25.0.634}", "{27.0.267}"] {
            let mut d = bytes.clone();
            d[at..at + was.len()].copy_from_slice(&utf16(label));
            assert_eq!(stream_release(&d), crate::Release::R2020, "{label}");
        }
    }
}
